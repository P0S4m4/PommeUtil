use super::ObjectId;
use super::view::{ObjectKind, ObjectValue, ObjectView};
use crate::hck::ModuleManager;
use crate::hck::bindings::{ObjectBinding, compose_object_bindings};
use crate::hck::modules::{self, ModuleGroupId, ModuleId, SettingId};
use crate::hck::settings::{
    Choice, ChoiceId, SettingKind, SettingSpec, SettingValue, SettingsStore,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectResolveError {
    UnknownModule(ModuleId),
    UnknownGroup(ModuleGroupId),

    UnknownSetting {
        module: ModuleId,
        setting: SettingId,
    },

    UnknownChoice {
        module: ModuleId,
        setting: SettingId,
        choice: ChoiceId,
    },

    NotAChoiceSetting {
        module: ModuleId,
        setting: SettingId,
    },

    HiddenSetting {
        module: ModuleId,
        setting: SettingId,
    },

    ModuleWithoutGroup(ModuleId),
}

#[derive(Debug, Default, Clone, Copy)]
pub struct ObjectResolver;

impl ObjectResolver {
    /// Returns the direct children of an object.
    ///
    /// The returned IDs are typed references. They do not contain
    /// copies of the underlying module or setting data.
    pub fn children(
        &self,
        manager: &ModuleManager,
        parent: ObjectId,
    ) -> Result<Vec<ObjectId>, ObjectResolveError> {
        let mut result = Vec::new();

        match parent {
            ObjectId::HckRoot => {
                result.extend([
                    ObjectId::ModulesRoot,
                    ObjectId::AccountsRoot,
                    ObjectId::ServersRoot,
                ]);
            }

            ObjectId::ModulesRoot => {
                result.extend(
                    modules::GROUPS
                        .iter()
                        .map(|group| ObjectId::ModuleGroup(group.id)),
                );
            }

            ObjectId::AccountsRoot | ObjectId::ServersRoot => {
                // Their managers will provide children later.
            }

            ObjectId::ModuleGroup(group_id) => {
                let group = find_group(group_id)?;

                result.extend(
                    group
                        .modules
                        .iter()
                        .map(|module| ObjectId::Module(module.id)),
                );
            }

            ObjectId::Module(module_id) => {
                let settings = manager
                    .settings(module_id)
                    .ok_or(ObjectResolveError::UnknownModule(module_id))?;

                append_setting_children(&mut result, module_id, settings, settings.specs());
            }

            ObjectId::Setting { module, setting } => {
                let settings = get_settings(manager, module)?;
                let spec = get_setting_spec(settings, module, setting)?;

                if !settings.is_visible(setting) {
                    return Err(ObjectResolveError::HiddenSetting { module, setting });
                }

                // Enum and multi-select choices are also objects.
                if let Some(kind) = spec.value {
                    if let Some(choices) = choices_for(kind) {
                        result.extend(choices.iter().map(|choice| ObjectId::Choice {
                            module,
                            setting,
                            choice: choice.id,
                        }));
                    }
                }

                // A setting may have its own value and children.
                append_setting_children(&mut result, module, settings, spec.children);
            }

            ObjectId::Choice { .. } => {
                // Choice objects are leaves.
            }
        }

        Ok(result)
    }

    /// Returns the parent of an object.
    ///
    /// The root of the active tab has no parent.
    pub fn parent(
        &self,
        manager: &ModuleManager,
        id: ObjectId,
    ) -> Result<Option<ObjectId>, ObjectResolveError> {
        match id {
            ObjectId::HckRoot => Ok(None),

            ObjectId::ModulesRoot | ObjectId::AccountsRoot | ObjectId::ServersRoot => {
                Ok(Some(ObjectId::HckRoot))
            }

            ObjectId::ModuleGroup(group_id) => {
                find_group(group_id)?;
                Ok(Some(ObjectId::ModulesRoot))
            }

            ObjectId::Module(module_id) => {
                let module =
                    modules::find(module_id).ok_or(ObjectResolveError::UnknownModule(module_id))?;

                let group = modules::GROUPS
                    .iter()
                    .find(|group| group.modules.iter().any(|item| item.id == module.id))
                    .ok_or(ObjectResolveError::ModuleWithoutGroup(module_id))?;

                Ok(Some(ObjectId::ModuleGroup(group.id)))
            }

            ObjectId::Setting { module, setting } => {
                let settings = get_settings(manager, module)?;
                let spec = get_setting_spec(settings, module, setting)?;

                if !settings.is_visible(setting) {
                    return Err(ObjectResolveError::HiddenSetting { module, setting });
                }

                let parent = find_setting_parent(settings.specs(), setting);

                Ok(Some(match parent {
                    Some(parent_setting) => ObjectId::Setting {
                        module,
                        setting: parent_setting,
                    },

                    None => ObjectId::Module(module),
                }))
            }

            ObjectId::Choice {
                module,
                setting,
                choice,
            } => {
                let settings = get_settings(manager, module)?;
                let spec = get_setting_spec(settings, module, setting)?;

                if !settings.is_visible(setting) {
                    return Err(ObjectResolveError::HiddenSetting { module, setting });
                }

                let kind = spec
                    .value
                    .ok_or(ObjectResolveError::NotAChoiceSetting { module, setting })?;

                if find_choice(kind, choice).is_none() {
                    return Err(ObjectResolveError::UnknownChoice {
                        module,
                        setting,
                        choice,
                    });
                }

                Ok(Some(ObjectId::Setting { module, setting }))
            }
        }
    }

    /// Resolves an ObjectId into its current presentation data.
    ///
    /// Values are borrowed from ModuleManager. This method never
    /// clones or modifies the underlying configuration.
    pub fn resolve<'a>(
        &self,
        manager: &'a ModuleManager,
        id: ObjectId,
    ) -> Result<ObjectView<'a>, ObjectResolveError> {
        let parent = self.parent(manager, id)?;

        let children = self.children(manager, id)?;
        let has_children = match id {
            ObjectId::HckRoot | ObjectId::AccountsRoot | ObjectId::ServersRoot => true,

            _ => !children.is_empty(),
        };

        let view = match id {
            ObjectId::HckRoot => ObjectView::empty(
                id,
                parent,
                "Home",
                "HCK application root.",
                ObjectKind::Root,
                has_children,
            ),

            ObjectId::ModulesRoot => ObjectView::empty(
                id,
                parent,
                "Modules",
                "Browse registered modules.",
                ObjectKind::Root,
                has_children,
            ),

            ObjectId::AccountsRoot => ObjectView::empty(
                id,
                parent,
                "Alt Manager",
                "Manage Minecraft accounts.",
                ObjectKind::Root,
                has_children,
            ),

            ObjectId::ServersRoot => ObjectView::empty(
                id,
                parent,
                "Servers",
                "Manage multiplayer servers.",
                ObjectKind::Root,
                has_children,
            ),

            ObjectId::ModuleGroup(group_id) => {
                let group = find_group(group_id)?;

                let mut view = ObjectView::empty(
                    id,
                    parent,
                    group_id.as_str(),
                    "",
                    ObjectKind::ModuleGroup,
                    has_children,
                );

                view.binding_overrides = group.binding_overrides;
                view
            }

            ObjectId::Module(module_id) => {
                let module =
                    modules::find(module_id).ok_or(ObjectResolveError::UnknownModule(module_id))?;

                ObjectView {
                    id,
                    parent,
                    name: module.name,
                    description: module.desc,
                    kind: ObjectKind::Module,
                    value: ObjectValue::Bool(manager.is_enabled(module_id)),
                    has_children,
                    editable: false,
                    toggleable: true,
                    selectable: false,
                    binding_overrides: module.binding_overrides,
                }
            }

            ObjectId::Setting { module, setting } => {
                let settings = get_settings(manager, module)?;
                let spec = get_setting_spec(settings, module, setting)?;

                if !settings.is_visible(setting) {
                    return Err(ObjectResolveError::HiddenSetting { module, setting });
                }

                let value = settings
                    .get(setting)
                    .map(setting_value)
                    .unwrap_or(ObjectValue::None);

                let value_kind = spec.value;

                let can_change = settings.is_enabled(setting);

                let toggleable = can_change && matches!(value_kind, Some(SettingKind::Bool { .. }));

                let editable = value_kind.is_some()
                    && settings.is_enabled(setting)
                    && !toggleable
                    && !matches!(
                        value_kind,
                        Some(SettingKind::Choice { .. } | SettingKind::ChoiceList { .. })
                    );

                ObjectView {
                    id,
                    parent,
                    name: spec.name,
                    description: spec.desc,
                    kind: ObjectKind::Setting { value_kind },
                    value,
                    has_children,
                    editable,
                    toggleable,
                    selectable: false,
                    binding_overrides: spec.binding_overrides,
                }
            }

            ObjectId::Choice {
                module,
                setting,
                choice,
            } => {
                let settings = get_settings(manager, module)?;
                let spec = get_setting_spec(settings, module, setting)?;

                if !settings.is_visible(setting) {
                    return Err(ObjectResolveError::HiddenSetting { module, setting });
                }

                let kind = spec
                    .value
                    .ok_or(ObjectResolveError::NotAChoiceSetting { module, setting })?;

                let choice_info =
                    find_choice(kind, choice).ok_or(ObjectResolveError::UnknownChoice {
                        module,
                        setting,
                        choice,
                    })?;

                let selected = match settings.get(setting) {
                    Some(SettingValue::Choice(current)) => *current == choice,

                    Some(SettingValue::ChoiceList(current)) => current.contains(&choice),

                    _ => false,
                };

                let is_single_choice = matches!(kind, SettingKind::Choice { .. });

                ObjectView {
                    id,
                    parent,
                    name: choice_info.name,
                    description: "",
                    kind: ObjectKind::Choice,
                    value: ObjectValue::ChoiceSelected(selected),
                    has_children: false,
                    editable: false,
                    toggleable: settings.is_enabled(setting) && !is_single_choice,
                    selectable: settings.is_enabled(setting) && is_single_choice,
                    binding_overrides: choice_info.binding_overrides,
                }
            }
        };

        Ok(view)
    }

    /// Returns the full path from the active tab root to an object.
    ///
    /// Example:
    /// ModulesRoot / Render / FullBright / Strength
    pub fn path_to(
        &self,
        manager: &ModuleManager,
        id: ObjectId,
    ) -> Result<Vec<ObjectId>, ObjectResolveError> {
        let mut path = vec![id];
        let mut current = id;

        // Validate the requested object before walking its parents.
        self.resolve(manager, current)?;

        while let Some(parent) = self.parent(manager, current)? {
            path.push(parent);
            current = parent;
        }

        path.reverse();

        Ok(path)
    }

    /// Resolves the effective HCK bindings for an object.
    ///
    /// The returned bindings already include type defaults and
    /// object-specific overrides.
    pub fn bindings(
        &self,
        manager: &ModuleManager,
        id: ObjectId,
    ) -> Result<Vec<ObjectBinding>, ObjectResolveError> {
        let view = self.resolve(manager, id)?;

        Ok(compose_object_bindings(
            view.kind,
            view.editable,
            view.toggleable,
            view.binding_overrides,
        ))
    }
}

/// Finds a group by its identity.
fn find_group(id: ModuleGroupId) -> Result<&'static modules::ModuleGroup, ObjectResolveError> {
    modules::GROUPS
        .iter()
        .find(|group| group.id == id)
        .ok_or(ObjectResolveError::UnknownGroup(id))
}

/// Gets the settings belonging to a registered module.
fn get_settings<'a>(
    manager: &'a ModuleManager,
    module: ModuleId,
) -> Result<&'a SettingsStore, ObjectResolveError> {
    manager
        .settings(module)
        .ok_or(ObjectResolveError::UnknownModule(module))
}

/// Finds a setting definition inside a module.
fn get_setting_spec(
    settings: &SettingsStore,
    module: ModuleId,
    setting: SettingId,
) -> Result<&'static SettingSpec, ObjectResolveError> {
    settings
        .spec(setting)
        .ok_or(ObjectResolveError::UnknownSetting { module, setting })
}

/// Converts a stored setting value into a borrowed presentation value.
fn setting_value<'a>(value: &'a SettingValue) -> ObjectValue<'a> {
    match value {
        SettingValue::Bool(value) => ObjectValue::Bool(*value),
        SettingValue::Integer(value) => ObjectValue::Integer(*value),
        SettingValue::Float(value) => ObjectValue::Float(*value),

        SettingValue::IntegerRange(value) => ObjectValue::IntegerRange(*value),

        SettingValue::FloatRange(value) => ObjectValue::FloatRange(*value),

        SettingValue::Choice(value) => ObjectValue::Choice(*value),

        SettingValue::ChoiceList(values) => ObjectValue::ChoiceList(values),

        SettingValue::String(value) => ObjectValue::String(value.as_str()),
    }
}

/// Returns the choices belonging to a single-choice or multi-choice setting.
fn choices_for(kind: SettingKind) -> Option<&'static [Choice]> {
    match kind {
        SettingKind::Choice { choices, .. } | SettingKind::ChoiceList { choices, .. } => {
            Some(choices)
        }

        _ => None,
    }
}

/// Finds one choice by its typed identity.
fn find_choice(kind: SettingKind, id: ChoiceId) -> Option<&'static Choice> {
    choices_for(kind)?.iter().find(|choice| choice.id == id)
}

/// Adds visible setting definitions to the output list.
fn append_setting_children(
    result: &mut Vec<ObjectId>,
    module: ModuleId,
    settings: &SettingsStore,
    specs: &'static [SettingSpec],
) {
    for spec in specs {
        if settings.is_visible(spec.id) {
            result.push(ObjectId::Setting {
                module,
                setting: spec.id,
            });
        }
    }
}

/// Finds the immediate parent of a setting in the schema tree.
///
/// Returns None for a top-level setting.
fn find_setting_parent(specs: &'static [SettingSpec], target: SettingId) -> Option<SettingId> {
    for spec in specs {
        // Is the target a direct child?
        if spec.children.iter().any(|child| child.id == target) {
            return Some(spec.id);
        }

        // Otherwise, search deeper.
        if let Some(parent) = find_setting_parent(spec.children, target) {
            return Some(parent);
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_render_module_tree() {
        let manager = ModuleManager::default();
        let resolver = ObjectResolver;

        let render = ObjectId::ModuleGroup(ModuleGroupId::Render);
        let fullbright = ObjectId::Module(ModuleId::FullBright);

        // Root contains the Render group.
        let groups = resolver.children(&manager, ObjectId::ModulesRoot).unwrap();

        assert!(groups.contains(&render));

        // Render contains FullBright.
        let modules = resolver.children(&manager, render).unwrap();

        assert!(modules.contains(&fullbright));

        // FullBright belongs to Render.
        assert_eq!(resolver.parent(&manager, fullbright).unwrap(), Some(render),);

        // Verify the complete object path.
        assert_eq!(
            resolver.path_to(&manager, fullbright).unwrap(),
            vec![ObjectId::ModulesRoot, render, fullbright,],
        );

        // Resolve its actual runtime state.
        let view = resolver.resolve(&manager, fullbright).unwrap();

        assert_eq!(view.name, "FullBright");
        assert!(view.toggleable);
        assert!(matches!(view.value, ObjectValue::Bool(false)));
    }

    #[test]
    fn resolves_module_and_setting_default_bindings() {
        use winit::keyboard::KeyCode;

        use crate::hck::bindings::ObjectAction;

        let manager = ModuleManager::default();
        let resolver = ObjectResolver;

        let module = ObjectId::Module(ModuleId::FullBright);

        let module_bindings = resolver.bindings(&manager, module).unwrap();

        assert!(module_bindings.iter().any(|binding| {
            binding.key == KeyCode::KeyT && binding.action == ObjectAction::Toggle
        }));

        assert!(module_bindings.iter().any(|binding| {
            binding.key == KeyCode::KeyR && binding.action == ObjectAction::Reset
        }));

        let strength = ObjectId::Setting {
            module: ModuleId::FullBright,
            setting: SettingId::RenderFullBrightStrength,
        };

        let setting_bindings = resolver.bindings(&manager, strength).unwrap();

        assert!(setting_bindings.iter().any(|binding| {
            binding.key == KeyCode::KeyE && binding.action == ObjectAction::Edit
        }));

        assert!(setting_bindings.iter().any(|binding| {
            binding.key == KeyCode::KeyR && binding.action == ObjectAction::Reset
        }));

        assert!(
            !setting_bindings
                .iter()
                .any(|binding| { binding.key == KeyCode::KeyT })
        );
    }
}

#[cfg(test)]
mod root_tests {
    use super::*;

    #[test]
    fn hck_root_lists_manager_objects() {
        let manager = ModuleManager::default();
        let resolver = ObjectResolver;

        let children = resolver.children(&manager, ObjectId::HckRoot).unwrap();

        assert_eq!(
            children,
            vec![
                ObjectId::ModulesRoot,
                ObjectId::AccountsRoot,
                ObjectId::ServersRoot,
            ]
        );

        assert_eq!(
            resolver.parent(&manager, ObjectId::ModulesRoot).unwrap(),
            Some(ObjectId::HckRoot),
        );

        let accounts = resolver.resolve(&manager, ObjectId::AccountsRoot).unwrap();

        assert_eq!(accounts.name, "Alt Manager");
        assert!(accounts.has_children);
    }
}
