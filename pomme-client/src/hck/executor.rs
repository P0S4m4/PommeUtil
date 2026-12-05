//! Typed execution for Hck binding actions.
//!
//! This layer owns Hck-local state transitions. Work that belongs to the
//! surrounding application (authentication, connecting, loading files, and
//! so on) is returned as a typed request rather than hidden behind a closure.

use crate::app::input::InputKey;
use winit::keyboard::KeyCode;

use super::bindings::{
    BindingAction, BindingOutcome, DirectAction, KeyChord, ResolvedAction,
};
use super::modules::{
    BindMode, ModuleBind, ModuleData, ModuleId, ModuleSettingError, SettingId, SettingValue,
};
use super::navigation::{NavigationError, NavigationState};
use super::objects::{
    ConfigTreeError, ObjectModel, ObjectPath, ObjectResolver, PathSegment, ResolveError,
    ResolvedObject, RootObject,
};
use super::prompts::{
    NumberKind, NumericRange, Prompt, PromptBuildError, PromptEngine,
    PromptId, PromptOutcome, PromptResult, PromptSnapshotKind, PromptStartError, PromptValue,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionError {
    MissingTarget,
    Resolve(ResolveError),
    WrongTarget,
    MissingModule(ModuleId),
    MissingSettingValue,
    NotBooleanSetting,
    UnsupportedSettingType,
    SettingMutation(ModuleSettingError),
    PromptBuild(PromptBuildError),
    PromptStart(PromptStartError),
    ConfigMutation(ConfigTreeError),
}

impl From<ResolveError> for ActionError {
    fn from(value: ResolveError) -> Self {
        Self::Resolve(value)
    }
}

impl From<ModuleSettingError> for ActionError {
    fn from(value: ModuleSettingError) -> Self {
        Self::SettingMutation(value)
    }
}

impl From<PromptBuildError> for ActionError {
    fn from(value: PromptBuildError) -> Self {
        Self::PromptBuild(value)
    }
}

impl From<PromptStartError> for ActionError {
    fn from(value: PromptStartError) -> Self {
        Self::PromptStart(value)
    }
}

impl From<ConfigTreeError> for ActionError {
    fn from(value: ConfigTreeError) -> Self {
        Self::ConfigMutation(value)
    }
}

/// Requests that require services owned by the Pomme application rather than
/// the Hck object model itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExternalActionRequest {
    AddAccount,
    AddServer,
    AddConfigNode,
    ConnectServer { target: ObjectPath },
    LoadConfig { target: ObjectPath },
    EditObject { target: ObjectPath },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActionOutcome {
    Applied { action: BindingAction },
    PromptStarted { id: PromptId },
    BindCaptureStarted { module: ModuleId, mode: BindMode },
    BindCaptured { module: ModuleId, bind: ModuleBind },
    External(ExternalActionRequest),
    Ignored,
    Failed(ActionError),
}

#[derive(Debug, Clone, PartialEq)]
pub enum PromptDispatchOutcome {
    Input(PromptOutcome),
    Applied { target: ObjectPath },
    Failed(ActionError),
}

/// Result of routing one keyboard event through prompt, bind capture, and the
/// ordinary binding engine.
#[derive(Debug, Clone, PartialEq)]
pub enum DispatchOutcome {
    Binding(BindingOutcome),
    Action(ActionOutcome),
    Prompt(PromptDispatchOutcome),
    Navigation { changed: bool },
    NavigationError(NavigationError),
    BindCaptureCancelled,
    PassThrough,
}

#[derive(Debug, Clone, Copy)]
struct PendingBindCapture {
    module: ModuleId,
    mode: BindMode,
}

/// Performs Hck-local actions and retains transient module-bind and setting-
/// prompt state between input events.
#[derive(Debug, Default)]
pub struct ActionExecutor {
    pending_bind: Option<PendingBindCapture>,
    pending_number_default: Option<(PromptId, SettingValue)>,
}

impl ActionExecutor {
    pub fn is_capturing_bind(&self) -> bool {
        self.pending_bind.is_some()
    }

    pub fn pending_bind_module(&self) -> Option<ModuleId> {
        self.pending_bind.map(|pending| pending.module)
    }

    /// When a setting-number prompt is submitted with an empty buffer, restore
    /// its typed setting default before the prompt engine validates the input.
    pub(super) fn fill_empty_number_prompt_default(&self, prompts: &mut PromptEngine) {
        let Some((prompt_id, default)) = self.pending_number_default else {
            return;
        };
        let Some(snapshot) = prompts.snapshot() else {
            return;
        };
        if snapshot.id != prompt_id
            || !matches!(snapshot.kind, PromptSnapshotKind::Number { ref input, .. } if input.is_empty())
        {
            return;
        }

        let default_text = setting_value_text(default);
        for character in default_text.chars() {
            let _ = prompts.handle_text(character);
        }
    }

    pub(super) fn clear_pending_number_default(&mut self) {
        self.pending_number_default = None;
    }

    pub fn execute(
        &mut self,
        resolved: ResolvedAction,
        objects: &mut ObjectModel,
        navigation: &mut NavigationState,
        prompts: &mut PromptEngine,
    ) -> ActionOutcome {
        let action = resolved.action;
        let result = (|| -> Result<ActionOutcome, ActionError> {
            match action {
            BindingAction::ZoomIn | BindingAction::ZoomToggle => {
                let levels = resolved
                    .universal_argument
                    .as_ref()
                    .map_or(1, |argument| argument.value);
                navigation.zoom_in(levels);
                Ok(ActionOutcome::Applied { action })
            }
            BindingAction::ZoomOut | BindingAction::ZoomToRoot => {
                let levels = resolved
                    .universal_argument
                    .as_ref()
                    .map_or(1, |argument| argument.value);
                navigation.zoom_out(levels);
                Ok(ActionOutcome::Applied { action })
            }
            BindingAction::ToggleModule => {
                let target = require_target(resolved.target.as_ref())?;
                let module = resolve_module_id(objects, target)?;
                let Some(instance) = objects.module_mut(module) else {
                    return Err(ActionError::MissingModule(module));
                };
                instance.toggle();
                Ok(ActionOutcome::Applied { action })
            }
            BindingAction::ResetModule => {
                let target = require_target(resolved.target.as_ref())?;
                let module = resolve_module_id(objects, target)?;
                let Some(instance) = objects.module_mut(module) else {
                    return Err(ActionError::MissingModule(module));
                };
                instance.reset();
                Ok(ActionOutcome::Applied { action })
            }
            BindingAction::SetModuleBindToggle | BindingAction::SetModuleBindHold => {
                let target = require_target(resolved.target.as_ref())?;
                let module = resolve_module_id(objects, target)?;
                let mode = if action == BindingAction::SetModuleBindToggle {
                    BindMode::Toggle
                } else {
                    BindMode::Hold
                };
                self.pending_bind = Some(PendingBindCapture { module, mode });
                Ok(ActionOutcome::BindCaptureStarted { module, mode })
            }
            BindingAction::ClearModuleBind => {
                let target = require_target(resolved.target.as_ref())?;
                let module = resolve_module_id(objects, target)?;
                let Some(instance) = objects.module_mut(module) else {
                    return Err(ActionError::MissingModule(module));
                };
                instance.set_bind(None);
                Ok(ActionOutcome::Applied { action })
            }
            BindingAction::ToggleSetting => {
                let target = require_target(resolved.target.as_ref())?;
                let (module, setting_path, current) = setting_value(objects, target)?;
                let SettingValue::Bool(current) = current else {
                    return Err(ActionError::NotBooleanSetting);
                };
                let Some(instance) = objects.module_mut(module) else {
                    return Err(ActionError::MissingModule(module));
                };
                instance.set_setting(&setting_path, SettingValue::Bool(!current))?;
                Ok(ActionOutcome::Applied { action })
            }
            BindingAction::EditSetting => {
                let target = require_target(resolved.target.as_ref())?;
                self.pending_number_default = None;
                let (id, number_default) = begin_setting_prompt(objects, prompts, target)?;
                self.pending_number_default = number_default.map(|default| (id, default));
                Ok(ActionOutcome::PromptStarted { id })
            }
            BindingAction::ResetSetting => {
                let target = require_target(resolved.target.as_ref())?;
                let (module, setting_path, _) = setting_value(objects, target)?;
                let Some(instance) = objects.module_mut(module) else {
                    return Err(ActionError::MissingModule(module));
                };
                instance.reset_setting(&setting_path)?;
                Ok(ActionOutcome::Applied { action })
            }
            BindingAction::ResetSettingGroup => {
                let target = require_target(resolved.target.as_ref())?;
                let (module, setting_path) = setting_group(objects, target)?;
                let Some(instance) = objects.module_mut(module) else {
                    return Err(ActionError::MissingModule(module));
                };
                instance.reset_setting_group(&setting_path)?;
                Ok(ActionOutcome::Applied { action })
            }
            BindingAction::ResetObject => {
                let target = require_target(resolved.target.as_ref())?;
                reset_object(objects, target)?;
                Ok(ActionOutcome::Applied { action })
            }
            BindingAction::RemoveObject => {
                let target = require_target(resolved.target.as_ref())?;
                remove_object(objects, target)?;
                navigation.reconcile(objects);
                Ok(ActionOutcome::Applied { action })
            }
            BindingAction::AddCollectionEntry => {
                let target = require_target(resolved.target.as_ref())?;
                Ok(ActionOutcome::External(add_collection_request(target)?))
            }
            BindingAction::AddAccount => Ok(ActionOutcome::External(
                ExternalActionRequest::AddAccount,
            )),
            BindingAction::AddServer => Ok(ActionOutcome::External(
                ExternalActionRequest::AddServer,
            )),
            BindingAction::AddConfigNode => Ok(ActionOutcome::External(
                ExternalActionRequest::AddConfigNode,
            )),
            BindingAction::ConnectServer => {
                let target = require_target(resolved.target.as_ref())?;
                ensure_target_kind(objects, target, TargetKind::Server)?;
                Ok(ActionOutcome::External(
                    ExternalActionRequest::ConnectServer {
                        target: target.clone(),
                    },
                ))
            }
            BindingAction::LoadConfig => {
                let target = require_target(resolved.target.as_ref())?;
                ensure_target_kind(objects, target, TargetKind::Config)?;
                Ok(ActionOutcome::External(ExternalActionRequest::LoadConfig {
                    target: target.clone(),
                }))
            }
            BindingAction::EditObject => {
                let target = require_target(resolved.target.as_ref())?;
                ObjectResolver.resolve(objects, target)?;
                Ok(ActionOutcome::External(ExternalActionRequest::EditObject {
                    target: target.clone(),
                }))
            }
            }
        })();

        match result {
            Ok(outcome) => outcome,
            Err(error) => ActionOutcome::Failed(error),
        }
    }

    /// Complete a pending module-bind capture using the application's typed
    /// physical input identifier. This supports keyboard, mouse, and gamepad
    /// keys without teaching Hck how to decode platform events.
    pub fn capture_input(
        &mut self,
        input: InputKey,
        objects: &mut ObjectModel,
    ) -> ActionOutcome {
        let Some(pending) = self.pending_bind.take() else {
            return ActionOutcome::Ignored;
        };
        let Some(module) = objects.module_mut(pending.module) else {
            return ActionOutcome::Failed(ActionError::MissingModule(pending.module));
        };
        let bind = ModuleBind::new(input, pending.mode);
        module.set_bind(Some(bind));
        ActionOutcome::BindCaptured {
            module: pending.module,
            bind,
        }
    }

    pub fn cancel_bind_capture(&mut self) -> bool {
        self.pending_bind.take().is_some()
    }

    pub fn handle_prompt_outcome(
        &mut self,
        outcome: PromptOutcome,
        objects: &mut ObjectModel,
    ) -> PromptDispatchOutcome {
        match outcome {
            PromptOutcome::Committed(result) => {
                self.clear_pending_number_default();
                match apply_prompt_result(objects, result) {
                    Ok(target) => PromptDispatchOutcome::Applied { target },
                    Err(error) => PromptDispatchOutcome::Failed(error),
                }
            }
            cancelled @ PromptOutcome::Cancelled { .. } => {
                self.clear_pending_number_default();
                PromptDispatchOutcome::Input(cancelled)
            }
            other => PromptDispatchOutcome::Input(other),
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum TargetKind {
    Server,
    Config,
}

fn require_target(target: Option<&ObjectPath>) -> Result<&ObjectPath, ActionError> {
    target.ok_or(ActionError::MissingTarget)
}

fn resolve_module_id(
    objects: &ObjectModel,
    target: &ObjectPath,
) -> Result<ModuleId, ActionError> {
    match ObjectResolver.resolve(objects, target)? {
        ResolvedObject::Module { definition, .. } => Ok(definition.id),
        _ => Err(ActionError::WrongTarget),
    }
}

fn module_setting_path(target: &ObjectPath) -> Result<(ModuleId, Vec<SettingId>), ActionError> {
    let mut module = None;
    let mut settings = Vec::new();
    for segment in target.segments() {
        match segment {
            PathSegment::Module(id) => module = Some(*id),
            PathSegment::Setting(id) if module.is_some() => settings.push(*id),
            _ => {}
        }
    }
    let module = module.ok_or(ActionError::WrongTarget)?;
    if settings.is_empty() {
        return Err(ActionError::WrongTarget);
    }
    Ok((module, settings))
}

fn setting_value(
    objects: &ObjectModel,
    target: &ObjectPath,
) -> Result<(ModuleId, Vec<SettingId>, SettingValue), ActionError> {
    let (module, path) = module_setting_path(target)?;
    let value = match ObjectResolver.resolve(objects, target)? {
        ResolvedObject::Setting { module: resolved_module, instance, definition }
            if resolved_module == module && definition.value_kind.is_some() =>
        {
            instance
                .setting_value(&path)
                .ok_or(ActionError::MissingSettingValue)?
        }
        _ => return Err(ActionError::WrongTarget),
    };
    Ok((module, path, value))
}

fn setting_group(
    objects: &ObjectModel,
    target: &ObjectPath,
) -> Result<(ModuleId, Vec<SettingId>), ActionError> {
    let (module, path) = module_setting_path(target)?;
    match ObjectResolver.resolve(objects, target)? {
        ResolvedObject::Setting { module: resolved_module, definition, .. }
            if resolved_module == module && !definition.children.is_empty() =>
        {
            Ok((module, path))
        }
        _ => Err(ActionError::WrongTarget),
    }
}

fn begin_setting_prompt(
    objects: &ObjectModel,
    prompts: &mut PromptEngine,
    target: &ObjectPath,
) -> Result<(PromptId, Option<SettingValue>), ActionError> {
    let (label, value, range, default) = match ObjectResolver.resolve(objects, target)? {
        ResolvedObject::Setting { module, instance, definition }
            if definition.value_kind.is_some() =>
        {
            let path = module_setting_path(target)?.1;
            let value = instance
                .setting_value(&path)
                .ok_or(ActionError::MissingSettingValue)?;
            let (range, default) = setting_numeric_metadata(module, instance.data(), &path, value)?;
            (definition.name.to_owned(), value, range, default)
        }
        _ => return Err(ActionError::WrongTarget),
    };
    let (prompt, number_default) = match value {
        SettingValue::Bool(value) => (Prompt::boolean(label, value), None),
        number => {
            let kind = number_kind(number).ok_or(ActionError::UnsupportedSettingType)?;
            let max = range.map_or_else(|| "∞".to_owned(), |range| setting_value_text(range.max()));
            let min = range.map_or_else(|| "−∞".to_owned(), |range| setting_value_text(range.min()));
            let label = format!("[N][{max}>{}>{min}]", setting_value_text(default));
            (Prompt::number(label, kind, number, range)?, Some(default))
        }
    };
    let id = prompts.begin(prompt, Some(target.clone()))?;
    Ok((id, number_default))
}

fn number_kind(value: SettingValue) -> Option<NumberKind> {
    Some(match value {
        SettingValue::U8(_) => NumberKind::U8,
        SettingValue::U16(_) => NumberKind::U16,
        SettingValue::U32(_) => NumberKind::U32,
        SettingValue::U64(_) => NumberKind::U64,
        SettingValue::U128(_) => NumberKind::U128,
        SettingValue::Usize(_) => NumberKind::Usize,
        SettingValue::I8(_) => NumberKind::I8,
        SettingValue::I16(_) => NumberKind::I16,
        SettingValue::I32(_) => NumberKind::I32,
        SettingValue::I64(_) => NumberKind::I64,
        SettingValue::I128(_) => NumberKind::I128,
        SettingValue::Isize(_) => NumberKind::Isize,
        SettingValue::F32(_) => NumberKind::F32,
        SettingValue::F64(_) => NumberKind::F64,
        SettingValue::Bool(_) => return None,
    })
}

fn setting_numeric_metadata(
    module: ModuleId,
    data: &ModuleData,
    path: &[SettingId],
    current: SettingValue,
) -> Result<(Option<NumericRange>, SettingValue), ActionError> {
    match (module, data, path) {
        (
            ModuleId::FullBright,
            ModuleData::FullBright(fullbright),
            [group, setting],
        ) if *group == super::modules::render::fullbright::LIGHTMAP_GROUP
            && *setting == super::modules::render::fullbright::MULTIPLIER_SETTING =>
        {
            let range = fullbright.multiplier_range();
            let range = NumericRange::new(
                SettingValue::F32(*range.start()),
                SettingValue::F32(*range.end()),
            )?;
            Ok((Some(range), SettingValue::F32(fullbright.multiplier_default())))
        }
        _ => Ok((None, current)),
    }
}

fn setting_value_text(value: SettingValue) -> String {
    match value {
        SettingValue::Bool(value) => value.to_string(),
        SettingValue::U8(value) => value.to_string(),
        SettingValue::U16(value) => value.to_string(),
        SettingValue::U32(value) => value.to_string(),
        SettingValue::U64(value) => value.to_string(),
        SettingValue::U128(value) => value.to_string(),
        SettingValue::Usize(value) => value.to_string(),
        SettingValue::I8(value) => value.to_string(),
        SettingValue::I16(value) => value.to_string(),
        SettingValue::I32(value) => value.to_string(),
        SettingValue::I64(value) => value.to_string(),
        SettingValue::I128(value) => value.to_string(),
        SettingValue::Isize(value) => value.to_string(),
        SettingValue::F32(value) => format_float(value),
        SettingValue::F64(value) => format_float(value),
    }
}

fn format_float(value: impl std::fmt::Display) -> String {
    let mut result = format!("{value}");
    if result.contains('.') {
        while result.ends_with('0') {
            result.pop();
        }
        if result.ends_with('.') {
            result.pop();
        }
    }
    result
}

fn apply_prompt_result(
    objects: &mut ObjectModel,
    result: PromptResult,
) -> Result<ObjectPath, ActionError> {
    let target = result.target.ok_or(ActionError::MissingTarget)?;
    let value = match result.value {
        PromptValue::Bool(value) => SettingValue::Bool(value),
        PromptValue::Number(value) => value,
        PromptValue::String(_) | PromptValue::Choice(_) => {
            return Err(ActionError::UnsupportedSettingType);
        }
    };
    let (module, path) = module_setting_path(&target)?;
    match ObjectResolver.resolve(objects, &target)? {
        ResolvedObject::Setting { module: resolved_module, definition, .. }
            if resolved_module == module && definition.value_kind.is_some() => {}
        _ => return Err(ActionError::WrongTarget),
    }
    let Some(instance) = objects.module_mut(module) else {
        return Err(ActionError::MissingModule(module));
    };
    instance.set_setting(&path, value)?;
    Ok(target)
}

fn reset_object(objects: &mut ObjectModel, target: &ObjectPath) -> Result<(), ActionError> {
    match ObjectResolver.resolve(objects, target)? {
        ResolvedObject::Module { definition, .. } => {
            let Some(instance) = objects.module_mut(definition.id) else {
                return Err(ActionError::MissingModule(definition.id));
            };
            instance.reset();
            Ok(())
        }
        ResolvedObject::Setting { module, definition, .. } => {
            let path = module_setting_path(target)?.1;
            let Some(instance) = objects.module_mut(module) else {
                return Err(ActionError::MissingModule(module));
            };
            if !definition.children.is_empty() {
                instance.reset_setting_group(&path)?;
            } else {
                instance.reset_setting(&path)?;
            }
            Ok(())
        }
        _ => Err(ActionError::WrongTarget),
    }
}

fn remove_object(objects: &mut ObjectModel, target: &ObjectPath) -> Result<(), ActionError> {
    match ObjectResolver.resolve(objects, target)? {
        ResolvedObject::Account(_) => {
            let Some(PathSegment::Account(id)) = target.last() else {
                return Err(ActionError::WrongTarget);
            };
            objects.remove_account(id).ok_or(ActionError::WrongTarget)?;
            Ok(())
        }
        ResolvedObject::Server(_) => {
            let Some(PathSegment::Server(id)) = target.last() else {
                return Err(ActionError::WrongTarget);
            };
            objects.remove_server(id).ok_or(ActionError::WrongTarget)?;
            Ok(())
        }
        ResolvedObject::ConfigGroup { .. } | ResolvedObject::Config(_) => {
            let Some(PathSegment::ConfigNode(id)) = target.last() else {
                return Err(ActionError::WrongTarget);
            };
            objects.configs_mut().remove(id)?;
            Ok(())
        }
        _ => Err(ActionError::WrongTarget),
    }
}

fn ensure_target_kind(
    objects: &ObjectModel,
    target: &ObjectPath,
    expected: TargetKind,
) -> Result<(), ActionError> {
    let resolved = ObjectResolver.resolve(objects, target)?;
    let valid = matches!(
        (expected, resolved),
        (TargetKind::Server, ResolvedObject::Server(_))
            | (TargetKind::Config, ResolvedObject::Config(_))
    );
    if valid { Ok(()) } else { Err(ActionError::WrongTarget) }
}

fn add_collection_request(target: &ObjectPath) -> Result<ExternalActionRequest, ActionError> {
    match target.last() {
        Some(PathSegment::Root(RootObject::AltManager)) => Ok(ExternalActionRequest::AddAccount),
        Some(PathSegment::Root(RootObject::Servers)) => Ok(ExternalActionRequest::AddServer),
        Some(PathSegment::Root(RootObject::Configs)) => Ok(ExternalActionRequest::AddConfigNode),
        _ => Err(ActionError::WrongTarget),
    }
}

/// Applies a global IJKL navigation action using its optional universal count.
pub fn apply_direct_navigation(
    action: DirectAction,
    universal_count: Option<u32>,
    objects: &ObjectModel,
    navigation: &mut NavigationState,
) -> Result<bool, NavigationError> {
    let count = universal_count.unwrap_or(1);
    if count == 0 {
        return Ok(false);
    }

    let collapse = matches!(
        action,
        DirectAction::CollapseUp
            | DirectAction::CollapseLeft
            | DirectAction::CollapseDown
            | DirectAction::CollapseRight
    );

    let changed = match action {
        DirectAction::MoveUp | DirectAction::CollapseUp
        | DirectAction::MoveDown | DirectAction::CollapseDown => {
            let steps = isize::try_from(count).unwrap_or(isize::MAX);
            let moving_up = matches!(action, DirectAction::MoveUp | DirectAction::CollapseUp);
            let delta = if moving_up { -steps } else { steps };
            navigation.move_vertical(objects, delta)?
        }
        DirectAction::MoveLeft | DirectAction::CollapseLeft => {
            let mut changed = false;
            for _ in 0..count {
                if !navigation.move_parent(objects)? {
                    break;
                }
                changed = true;
            }
            changed
        }
        DirectAction::MoveRight | DirectAction::CollapseRight => {
            let mut changed = false;
            for _ in 0..count {
                if !navigation.enter_selected(objects)? {
                    break;
                }
                changed = true;
            }
            changed
        }
    };

    if collapse {
        Ok(collapse_current_menu(objects, navigation)? || changed)
    } else {
        Ok(changed)
    }
}

/// Collapse the selected branch or, when the selection is a leaf, the
/// nearest visible expanded ancestor. Selection moves to the collapsed node
/// so it remains visible in the projected tree.
fn collapse_current_menu(
    objects: &ObjectModel,
    navigation: &mut NavigationState,
) -> Result<bool, NavigationError> {
    let rows = navigation.visible_rows(objects)?;
    let mut path = navigation.selected_path().clone();

    loop {
        if &path != navigation.viewport_root()
            && let Some(index) = rows.iter().position(|row| row.path == path)
        {
            let depth = rows[index].depth;
            let is_expanded = rows
                .get(index + 1)
                .is_some_and(|next| next.depth > depth);
            if is_expanded {
                navigation.select(objects, path)?;
                return navigation.toggle_expanded(objects);
            }
        }

        let Some(parent) = path.parent() else {
            return Ok(false);
        };
        if !parent.is_at_or_below(navigation.viewport_root()) {
            return Ok(false);
        }
        path = parent;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hck::modules::render::fullbright::{LIGHTMAP_GROUP, MULTIPLIER_SETTING};
    use crate::hck::objects::{Account, Server};
    use crate::hck::prompts::PromptSnapshotKind;
    use std::time::Instant;

    fn module_path() -> ObjectPath {
        ObjectPath::from_segments(vec![
            PathSegment::Root(RootObject::Modules),
            PathSegment::ModuleCategory(crate::hck::modules::ModuleCategory::Render),
            PathSegment::Module(ModuleId::FullBright),
        ])
    }

    fn multiplier_path() -> ObjectPath {
        module_path()
            .child(PathSegment::Setting(LIGHTMAP_GROUP))
            .child(PathSegment::Setting(MULTIPLIER_SETTING))
    }

    fn action(action: BindingAction, target: Option<ObjectPath>) -> ResolvedAction {
        ResolvedAction {
            action,
            target,
            universal_argument: None,
        }
    }

    fn execute(hck: &mut crate::hck::Hck, action: ResolvedAction) -> ActionOutcome {
        hck.execute_binding_action(action)
    }

    #[test]
    fn module_toggle_and_reset_are_executed_in_the_model() {
        let mut hck = crate::hck::Hck::new();
        assert_eq!(
            execute(&mut hck, action(BindingAction::ToggleModule, Some(module_path()))),
            ActionOutcome::Applied { action: BindingAction::ToggleModule },
        );
        assert!(hck.objects().module(ModuleId::FullBright).unwrap().enabled());

        assert_eq!(
            execute(&mut hck, action(BindingAction::ResetModule, Some(module_path()))),
            ActionOutcome::Applied { action: BindingAction::ResetModule },
        );
        assert!(!hck.objects().module(ModuleId::FullBright).unwrap().enabled());
    }

    #[test]
    fn edit_setting_prompt_commits_back_to_the_captured_setting() {
        let mut hck = crate::hck::Hck::new();
        let target = multiplier_path();
        let result = execute(&mut hck, action(BindingAction::EditSetting, Some(target.clone())));
        assert!(matches!(result, ActionOutcome::PromptStarted { .. }));
        let snapshot = hck.prompts().snapshot().unwrap();
        assert_eq!(snapshot.label, "[N][1>1>0]");
        assert!(matches!(
            snapshot.kind,
            PromptSnapshotKind::Number { ref input, range: Some(_), .. } if input == "1"
        ));

        hck.handle_prompt_key(KeyChord::plain(KeyCode::Home));
        hck.handle_prompt_key(KeyChord::plain(KeyCode::Delete));
        hck.handle_prompt_text('a');
        hck.handle_prompt_text('.');
        hck.handle_prompt_text('h');
        assert_eq!(
            hck.handle_prompt_key(KeyChord::plain(KeyCode::Enter)),
            PromptDispatchOutcome::Input(PromptOutcome::Ignored),
        );
        assert!(hck.prompts().is_active());
        assert_eq!(
            hck.handle_prompt_key(KeyChord::alt(KeyCode::Space)),
            PromptDispatchOutcome::Applied { target },
        );
        let instance = hck.objects().module(ModuleId::FullBright).unwrap();
        assert_eq!(instance.setting_value(&[LIGHTMAP_GROUP, MULTIPLIER_SETTING]), Some(SettingValue::F32(0.5)));
    }

    #[test]
    fn empty_number_prompt_uses_setting_default() {
        let mut hck = crate::hck::Hck::new();
        let target = multiplier_path();
        hck.objects_mut()
            .module_mut(ModuleId::FullBright)
            .unwrap()
            .set_setting(
                &[LIGHTMAP_GROUP, MULTIPLIER_SETTING],
                SettingValue::F32(0.75),
            )
            .unwrap();

        assert!(matches!(
            execute(&mut hck, action(BindingAction::EditSetting, Some(target.clone()))),
            ActionOutcome::PromptStarted { .. }
        ));
        hck.handle_prompt_key(KeyChord::plain(KeyCode::Home));
        for _ in 0..4 {
            hck.handle_prompt_key(KeyChord::plain(KeyCode::Delete));
        }
        assert!(matches!(
            hck.prompts().snapshot().unwrap().kind,
            PromptSnapshotKind::Number { ref input, .. } if input.is_empty()
        ));

        assert_eq!(
            hck.handle_prompt_key(KeyChord::plain(KeyCode::Enter)),
            PromptDispatchOutcome::Input(PromptOutcome::Ignored),
        );
        assert!(matches!(
            hck.prompts().snapshot().unwrap().kind,
            PromptSnapshotKind::Number { ref input, .. } if input.is_empty()
        ));

        assert_eq!(
            hck.handle_prompt_key(KeyChord::alt(KeyCode::Space)),
            PromptDispatchOutcome::Applied { target },
        );
        let instance = hck.objects().module(ModuleId::FullBright).unwrap();
        assert_eq!(
            instance.setting_value(&[LIGHTMAP_GROUP, MULTIPLIER_SETTING]),
            Some(SettingValue::F32(1.0)),
        );
    }

    #[test]
    fn bind_capture_uses_typed_physical_input() {
        let mut hck = crate::hck::Hck::new();
        assert_eq!(
            execute(&mut hck, action(BindingAction::SetModuleBindHold, Some(module_path()))),
            ActionOutcome::BindCaptureStarted { module: ModuleId::FullBright, mode: BindMode::Hold },
        );
        assert!(hck.is_capturing_module_bind());
        let input = InputKey::Keyboard(KeyCode::KeyX);
        assert!(matches!(hck.capture_module_bind(input), ActionOutcome::BindCaptured { .. }));
        let bind = hck.objects().module(ModuleId::FullBright).unwrap().bind().unwrap();
        assert_eq!(bind.input(), input);
        assert_eq!(bind.mode(), BindMode::Hold);
        assert!(!hck.is_capturing_module_bind());
    }

    #[test]
    fn remove_server_reconciles_selection_to_its_collection() {
        let mut hck = crate::hck::Hck::new();
        let id = hck.objects_mut().add_server(Server::new("Test", "localhost"));
        let target = ObjectPath::from_segments(vec![
            PathSegment::Root(RootObject::Servers),
            PathSegment::Server(id),
        ]);
        {
            let crate::hck::Hck { objects, navigation, .. } = &mut hck;
            navigation.select(objects, target.clone()).unwrap();
        }
        assert_eq!(
            execute(&mut hck, action(BindingAction::RemoveObject, Some(target))),
            ActionOutcome::Applied { action: BindingAction::RemoveObject },
        );
        assert!(hck.objects().server(id).is_none());
        assert_eq!(
            hck.navigation().selected_path(),
            &ObjectPath::root().child(PathSegment::Root(RootObject::Servers)),
        );
    }

    #[test]
    fn add_server_is_returned_as_an_application_request() {
        let mut hck = crate::hck::Hck::new();
        assert_eq!(
            execute(&mut hck, action(BindingAction::AddServer, None)),
            ActionOutcome::External(ExternalActionRequest::AddServer),
        );
    }

    #[test]
    fn dispatch_routes_prompt_keys_before_normal_bindings() {
        let mut hck = crate::hck::Hck::new();
        execute(&mut hck, action(BindingAction::EditSetting, Some(multiplier_path())));
        let outcome = hck.dispatch_key(KeyChord::plain(KeyCode::Escape), false, Instant::now());
        assert!(matches!(outcome, crate::hck::executor::DispatchOutcome::Prompt(PromptDispatchOutcome::Input(PromptOutcome::Cancelled { .. }))));
        assert!(!hck.prompts().is_active());
    }

    #[test]
    fn account_remove_uses_the_typed_path_not_display_text() {
        let mut hck = crate::hck::Hck::new();
        let id = hck.objects_mut().add_account(Account::new("Example", "player"));
        let target = ObjectPath::from_segments(vec![
            PathSegment::Root(RootObject::AltManager),
            PathSegment::Account(id),
        ]);
        assert!(matches!(
            execute(&mut hck, action(BindingAction::RemoveObject, Some(target))),
            ActionOutcome::Applied { action: BindingAction::RemoveObject }
        ));
        assert!(hck.objects().account(id).is_none());
    }

    #[test]
    fn unified_dispatch_executes_contextual_module_actions() {
        let mut hck = crate::hck::Hck::new();
        {
            let crate::hck::Hck { objects, navigation, .. } = &mut hck;
            navigation.select(objects, module_path()).unwrap();
        }
        let now = Instant::now();
        assert_eq!(
            hck.dispatch_key(KeyChord::plain(KeyCode::Space), false, now),
            crate::hck::executor::DispatchOutcome::Binding(BindingOutcome::Pending),
        );
        assert_eq!(
            hck.dispatch_key(KeyChord::plain(KeyCode::KeyT), false, now),
            crate::hck::executor::DispatchOutcome::Action(ActionOutcome::Applied {
                action: BindingAction::ToggleModule,
            }),
        );
        assert!(hck.objects().module(ModuleId::FullBright).unwrap().enabled());
    }

    #[test]
    fn direct_ijk_l_dispatch_moves_the_object_selection() {
        let mut hck = crate::hck::Hck::new();
        assert_eq!(
            hck.dispatch_key(
                KeyChord::plain(KeyCode::KeyK),
                false,
                Instant::now(),
            ),
            crate::hck::executor::DispatchOutcome::Navigation { changed: true },
        );
        assert_eq!(
            hck.navigation().selected_path(),
            &ObjectPath::root().child(PathSegment::Root(RootObject::Configs)),
        );
    }

    #[test]
    fn shift_navigation_collapses_the_current_expanded_branch() {
        let model = ObjectModel::new();
        let modules = ObjectPath::root().child(PathSegment::Root(RootObject::Modules));
        let mut navigation = NavigationState::new();

        navigation.select(&model, modules.clone()).unwrap();
        navigation.toggle_expanded(&model).unwrap();
        apply_direct_navigation(
            DirectAction::CollapseDown,
            None,
            &model,
            &mut navigation,
        )
        .unwrap();

        let rows = navigation.visible_rows(&model).unwrap();
        assert!(!rows.iter().any(|row| {
            row.path != modules && row.path.is_at_or_below(&modules)
        }));
    }

    #[test]
    fn toggle_setting_rejects_non_boolean_native_values() {
        let mut hck = crate::hck::Hck::new();
        assert_eq!(
            execute(&mut hck, action(BindingAction::ToggleSetting, Some(multiplier_path()))),
            ActionOutcome::Failed(ActionError::NotBooleanSetting),
        );
    }
}
