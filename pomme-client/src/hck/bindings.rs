//! Emacs-style key binding groups for the Hck object environment.
//!
//! The engine owns only transient input state. It resolves actions to typed
//! object paths; a later command executor performs the actual mutations.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use winit::keyboard::KeyCode;

use crate::hck::modules::{ModuleId, SettingValueKind};
use crate::hck::objects::{
    ObjectModel, ObjectPath, ObjectResolver, PathSegment, ResolveError, ResolvedObject,
};

use super::objects::RootObject;

/// Time without another key press before the current binding hints appear.
pub const HINT_DELAY: Duration = Duration::from_secs(1);

/// Modifier state used by Hck bindings.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct KeyModifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

impl KeyModifiers {
    pub const NONE: Self = Self {
        ctrl: false,
        alt: false,
        shift: false,
    };

    pub const SHIFT: Self = Self {
        ctrl: false,
        alt: false,
        shift: true,
    };

    pub const ALT: Self = Self {
        ctrl: false,
        alt: true,
        shift: false,
    };

    pub const ALT_SHIFT: Self = Self {
        ctrl: false,
        alt: true,
        shift: true,
    };
}

/// One physical key together with its exact modifier state.
///
/// The binding layer deliberately uses physical `KeyCode`s. It does not
/// depend on the active keyboard layout or on text-input events.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeyChord {
    pub key: KeyCode,
    pub modifiers: KeyModifiers,
}

impl KeyChord {
    pub const fn new(key: KeyCode, modifiers: KeyModifiers) -> Self {
        Self { key, modifiers }
    }

    pub const fn plain(key: KeyCode) -> Self {
        Self::new(key, KeyModifiers::NONE)
    }

    pub const fn shift(key: KeyCode) -> Self {
        Self::new(key, KeyModifiers::SHIFT)
    }

    pub const fn alt(key: KeyCode) -> Self {
        Self::new(key, KeyModifiers::ALT)
    }

    pub const fn alt_shift(key: KeyCode) -> Self {
        Self::new(key, KeyModifiers::ALT_SHIFT)
    }

    /// Human-readable key label for hint rows and diagnostic messages.
    pub fn label(self) -> String {
        let mut result = String::new();
        if self.modifiers.ctrl {
            result.push_str("CTRL+");
        }
        if self.modifiers.alt {
            result.push_str("ALT+");
        }
        if self.modifiers.shift {
            result.push_str("SHIFT+");
        }
        result.push_str(key_label(self.key));
        result
    }
}

fn key_label(key: KeyCode) -> &'static str {
    match key {
        KeyCode::Space => "SPC",
        KeyCode::KeyA => "a",
        KeyCode::KeyB => "b",
        KeyCode::KeyC => "c",
        KeyCode::KeyD => "d",
        KeyCode::KeyE => "e",
        KeyCode::KeyF => "f",
        KeyCode::KeyG => "g",
        KeyCode::KeyH => "h",
        KeyCode::KeyI => "i",
        KeyCode::KeyJ => "j",
        KeyCode::KeyK => "k",
        KeyCode::KeyL => "l",
        KeyCode::KeyM => "m",
        KeyCode::KeyN => "n",
        KeyCode::KeyO => "o",
        KeyCode::KeyP => "p",
        KeyCode::KeyQ => "q",
        KeyCode::KeyR => "r",
        KeyCode::KeyS => "s",
        KeyCode::KeyT => "t",
        KeyCode::KeyU => "u",
        KeyCode::KeyV => "v",
        KeyCode::KeyW => "w",
        KeyCode::KeyX => "x",
        KeyCode::KeyY => "y",
        KeyCode::KeyZ => "z",
        KeyCode::Semicolon => ";",
        KeyCode::Escape => "ESC",
        KeyCode::Enter => "ENTER",
        KeyCode::Backspace => "BS",
        KeyCode::Tab => "TAB",
        KeyCode::ArrowUp => "UP",
        KeyCode::ArrowDown => "DOWN",
        KeyCode::ArrowLeft => "LEFT",
        KeyCode::ArrowRight => "RIGHT",
        _ => "KEY",
    }
}

/// An action identifier is a typed command request, not an executable
/// closure. The selected target and optional universal argument accompany it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BindingAction {
    /// Zoom into the selected object.
    ZoomIn,
    /// Zoom out through the saved viewport history.
    ZoomOut,
    /// Compatibility actions retained for existing callers.
    ZoomToggle,
    ZoomToRoot,

    ToggleModule,
    ResetModule,
    SetModuleBindToggle,
    SetModuleBindHold,
    ClearModuleBind,

    ToggleSetting,
    EditSetting,
    ResetSetting,
    ResetSettingGroup,
    ResetObject,

    AddCollectionEntry,
    AddAccount,
    AddServer,
    AddConfigNode,
    LoadConfig,
    ConnectServer,
    EditObject,
    RemoveObject,
    GiveItem,
    GiveSpecialItem,
}

/// One node in a binding tree: either an action or another group.
#[derive(Debug, Clone, Copy)]
pub enum BindingTarget {
    Action(BindingAction),
    Group(&'static BindingGroup),
}

/// Static keymap group. Its entries are ordered for predictable hint display.
#[derive(Debug)]
pub struct BindingGroup {
    pub name: &'static str,
    pub entries: &'static [BindingEntry],
}

impl BindingGroup {
    pub const fn new(name: &'static str, entries: &'static [BindingEntry]) -> Self {
        Self { name, entries }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindingValidationError {
    DuplicateKey { group: &'static str, key: KeyChord },
    RecursiveGroup { group: &'static str },
}

impl BindingGroup {
    /// Validate this static group and every nested group it references.
    pub fn validate(&'static self) -> Result<(), BindingValidationError> {
        fn visit(
            group: &'static BindingGroup,
            visited: &mut HashSet<usize>,
            active: &mut HashSet<usize>,
        ) -> Result<(), BindingValidationError> {
            let identity = group as *const BindingGroup as usize;
            if active.contains(&identity) {
                return Err(BindingValidationError::RecursiveGroup { group: group.name });
            }
            if !visited.insert(identity) {
                return Ok(());
            }

            active.insert(identity);
            let mut seen = HashSet::with_capacity(group.entries.len());
            for entry in group.entries {
                if !seen.insert(entry.key) {
                    return Err(BindingValidationError::DuplicateKey {
                        group: group.name,
                        key: entry.key,
                    });
                }
                if let BindingTarget::Group(child) = entry.target {
                    visit(child, visited, active)?;
                }
            }
            active.remove(&identity);
            Ok(())
        }

        visit(self, &mut HashSet::new(), &mut HashSet::new())
    }
}

/// One static binding entry.
#[derive(Debug, Clone, Copy)]
pub struct BindingEntry {
    pub key: KeyChord,
    pub description: &'static str,
    pub target: BindingTarget,
}

impl BindingEntry {
    pub const fn action(
        key: KeyChord,
        description: &'static str,
        action: BindingAction,
    ) -> Self {
        Self {
            key,
            description,
            target: BindingTarget::Action(action),
        }
    }

    pub const fn group(
        key: KeyChord,
        description: &'static str,
        group: &'static BindingGroup,
    ) -> Self {
        Self {
            key,
            description,
            target: BindingTarget::Group(group),
        }
    }
}

static INVENTORY_ENTRIES: &[BindingEntry] = &[
    BindingEntry::action(
        KeyChord::plain(KeyCode::KeyI),
        "Give item",
        BindingAction::GiveItem,
    ),
    BindingEntry::action(
        KeyChord::shift(KeyCode::KeyI),
        "Give special item",
        BindingAction::GiveSpecialItem,
    ),
];

static INVENTORY_GROUP: BindingGroup =
    BindingGroup::new("Inventory", INVENTORY_ENTRIES);

static GLOBAL_VIEW_ENTRIES: &[BindingEntry] = &[
    BindingEntry::action(
        KeyChord::plain(KeyCode::KeyZ),
        "Zoom in",
        BindingAction::ZoomIn,
    ),
    BindingEntry::group(
        KeyChord::plain(KeyCode::KeyI),
        "Inventory",
        &INVENTORY_GROUP,
    ),
];

static GLOBAL_VIEW_GROUP: BindingGroup =
    BindingGroup::new("View", GLOBAL_VIEW_ENTRIES);

/// The group entered by `ALT+SPC`.
pub static GLOBAL_BINDINGS: BindingGroup = BindingGroup::new(
    "Global",
    &[
        BindingEntry::action(
            KeyChord::plain(KeyCode::KeyZ),
            "Zoom in",
            BindingAction::ZoomIn,
        ),
        BindingEntry::action(
            KeyChord::shift(KeyCode::KeyZ),
            "Zoom out",
            BindingAction::ZoomOut,
        ),
        BindingEntry::group(
            KeyChord::plain(KeyCode::KeyV),
            "View commands",
            &GLOBAL_VIEW_GROUP,
        ),
    ],
);

static MODULE_BINDING_ENTRIES: &[BindingEntry] = &[
    BindingEntry::action(
        KeyChord::plain(KeyCode::KeyT),
        "Toggle module",
        BindingAction::ToggleModule,
    ),
    BindingEntry::action(
        KeyChord::plain(KeyCode::KeyR),
        "Reset module",
        BindingAction::ResetModule,
    ),
    BindingEntry::group(
        KeyChord::plain(KeyCode::KeyB),
        "Change module bind",
        &MODULE_BIND_OPTIONS_GROUP,
    ),
];

static MODULE_BIND_OPTIONS_GROUP_ENTRIES: &[BindingEntry] = &[
    BindingEntry::action(
        KeyChord::plain(KeyCode::KeyT),
        "Set toggle bind",
        BindingAction::SetModuleBindToggle,
    ),
    BindingEntry::action(
        KeyChord::plain(KeyCode::KeyH),
        "Set hold bind",
        BindingAction::SetModuleBindHold,
    ),
    BindingEntry::action(
        KeyChord::plain(KeyCode::KeyC),
        "Clear module bind",
        BindingAction::ClearModuleBind,
    ),
];

static MODULE_BIND_OPTIONS_GROUP: BindingGroup =
    BindingGroup::new("Module bind", MODULE_BIND_OPTIONS_GROUP_ENTRIES);

static MODULE_BINDING_GROUP: BindingGroup =
    BindingGroup::new("Module", MODULE_BINDING_ENTRIES);

static BOOL_SETTING_ENTRIES: &[BindingEntry] = &[
    BindingEntry::action(
        KeyChord::plain(KeyCode::KeyT),
        "Toggle setting",
        BindingAction::ToggleSetting,
    ),
    BindingEntry::action(
        KeyChord::plain(KeyCode::KeyE),
        "Edit setting",
        BindingAction::EditSetting,
    ),
];

static VALUE_SETTING_ENTRIES: &[BindingEntry] = &[BindingEntry::action(
    KeyChord::plain(KeyCode::KeyE),
    "Edit setting",
    BindingAction::EditSetting,
)];

static SETTING_GROUP_ENTRIES: &[BindingEntry] = &[BindingEntry::action(
    KeyChord::plain(KeyCode::KeyR),
    "Reset settings group",
    BindingAction::ResetSettingGroup,
)];

static SETTING_RESET_ENTRIES: &[BindingEntry] = &[BindingEntry::action(
    KeyChord::plain(KeyCode::KeyR),
    "Reset setting",
    BindingAction::ResetSetting,
)];

static RESET_CAPABILITY_ENTRIES: &[BindingEntry] = &[BindingEntry::action(
    KeyChord::plain(KeyCode::KeyR),
    "Reset selected object",
    BindingAction::ResetObject,
)];

static COLLECTION_SETTING_ENTRIES: &[BindingEntry] = &[BindingEntry::action(
    KeyChord::plain(KeyCode::KeyA),
    "Add collection entry",
    BindingAction::AddCollectionEntry,
)];

static ACCOUNT_COLLECTION_ENTRIES: &[BindingEntry] = &[BindingEntry::action(
    KeyChord::plain(KeyCode::KeyA),
    "Add account",
    BindingAction::AddAccount,
)];

static SERVER_COLLECTION_ENTRIES: &[BindingEntry] = &[BindingEntry::action(
    KeyChord::plain(KeyCode::KeyA),
    "Add server",
    BindingAction::AddServer,
)];

static CONFIG_COLLECTION_ENTRIES: &[BindingEntry] = &[BindingEntry::action(
    KeyChord::plain(KeyCode::KeyA),
    "Add configuration or group",
    BindingAction::AddConfigNode,
)];

static ACCOUNT_ENTRIES: &[BindingEntry] = &[
    BindingEntry::action(
        KeyChord::plain(KeyCode::KeyE),
        "Edit account",
        BindingAction::EditObject,
    ),
    BindingEntry::action(
        KeyChord::plain(KeyCode::KeyD),
        "Remove account",
        BindingAction::RemoveObject,
    ),
];

static SERVER_ENTRIES: &[BindingEntry] = &[
    BindingEntry::action(
        KeyChord::plain(KeyCode::KeyC),
        "Connect to server",
        BindingAction::ConnectServer,
    ),
    BindingEntry::action(
        KeyChord::plain(KeyCode::KeyE),
        "Edit server",
        BindingAction::EditObject,
    ),
    BindingEntry::action(
        KeyChord::plain(KeyCode::KeyD),
        "Remove server",
        BindingAction::RemoveObject,
    ),
];

static CONFIG_GROUP_ENTRIES: &[BindingEntry] = &[
    BindingEntry::action(
        KeyChord::plain(KeyCode::KeyA),
        "Add config or group",
        BindingAction::AddConfigNode,
    ),
    BindingEntry::action(
        KeyChord::plain(KeyCode::KeyD),
        "Remove config group",
        BindingAction::RemoveObject,
    ),
];

static CONFIG_ENTRIES: &[BindingEntry] = &[
    BindingEntry::action(
        KeyChord::plain(KeyCode::KeyL),
        "Load configuration",
        BindingAction::LoadConfig,
    ),
    BindingEntry::action(
        KeyChord::plain(KeyCode::KeyD),
        "Remove configuration",
        BindingAction::RemoveObject,
    ),
];

/// Where an effective contextual binding came from. Earlier layers have
/// higher precedence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BindingLayerKind {
    ModuleSpecific,
    ObjectType,
    Capability,
    Generic,
    StaticGroup,
}

#[derive(Debug, Clone, Copy)]
pub struct EffectiveBinding {
    pub key: KeyChord,
    pub description: &'static str,
    pub target: BindingTarget,
    pub layer: BindingLayerKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BindingConflict {
    pub key: KeyChord,
    pub winner: BindingLayerKind,
    pub shadowed: BindingLayerKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindingBuildError {
    Resolve(ResolveError),
    DuplicateKeyInLayer {
        key: KeyChord,
        layer: BindingLayerKind,
    },
}

impl From<ResolveError> for BindingBuildError {
    fn from(value: ResolveError) -> Self {
        Self::Resolve(value)
    }
}

#[derive(Debug, Clone, Default)]
pub struct ContextBindings {
    entries: Vec<EffectiveBinding>,
    conflicts: Vec<BindingConflict>,
}

impl ContextBindings {
    pub fn entries(&self) -> &[EffectiveBinding] {
        &self.entries
    }

    pub fn conflicts(&self) -> &[BindingConflict] {
        &self.conflicts
    }

    pub fn find(&self, key: KeyChord) -> Option<&EffectiveBinding> {
        self.entries.iter().find(|entry| entry.key == key)
    }

    /// Build the effective `SPC` group for the currently selected object.
    /// Layers are applied from most-specific to least-specific.
    pub fn for_selection(
        model: &ObjectModel,
        selected: &ObjectPath,
    ) -> Result<Self, BindingBuildError> {
        let object = ObjectResolver.resolve(model, selected)?;
        let mut layers: Vec<(BindingLayerKind, &'static [BindingEntry])> = Vec::new();

        match object {
            ResolvedObject::Module { definition, .. } => {
                layers.push((BindingLayerKind::ModuleSpecific, module_specific_bindings(definition.id)));
                layers.push((BindingLayerKind::ObjectType, MODULE_BINDING_GROUP.entries));
                // This is a fallback capability. The module's own `r` entry
                // deliberately shadows it, preserving module-level semantics.
                layers.push((BindingLayerKind::Capability, RESET_CAPABILITY_ENTRIES));
            }
            ResolvedObject::Setting { definition, .. } => {
                if definition.value_kind == Some(SettingValueKind::Bool) {
                    layers.push((BindingLayerKind::ObjectType, BOOL_SETTING_ENTRIES));
                } else if definition.value_kind.is_some() {
                    layers.push((BindingLayerKind::ObjectType, VALUE_SETTING_ENTRIES));
                }

                if !definition.children.is_empty() {
                    layers.push((BindingLayerKind::Capability, SETTING_GROUP_ENTRIES));
                } else if definition.value_kind.is_some() {
                    layers.push((BindingLayerKind::Capability, SETTING_RESET_ENTRIES));
                }

                if definition.value_kind == Some(SettingValueKind::Collection) {
                    layers.push((BindingLayerKind::Generic, COLLECTION_SETTING_ENTRIES));
                }
            }
            ResolvedObject::RootObject(RootObject::AltManager) => {
                layers.push((BindingLayerKind::ObjectType, ACCOUNT_COLLECTION_ENTRIES));
            }
            ResolvedObject::RootObject(RootObject::Servers) => {
                layers.push((BindingLayerKind::ObjectType, SERVER_COLLECTION_ENTRIES));
            }
            ResolvedObject::RootObject(RootObject::Configs) => {
                layers.push((BindingLayerKind::ObjectType, CONFIG_COLLECTION_ENTRIES));
            }
            ResolvedObject::Account(_) => {
                layers.push((BindingLayerKind::ObjectType, ACCOUNT_ENTRIES));
            }
            ResolvedObject::Server(_) => {
                layers.push((BindingLayerKind::ObjectType, SERVER_ENTRIES));
            }
            ResolvedObject::ConfigGroup { .. } => {
                layers.push((BindingLayerKind::ObjectType, CONFIG_GROUP_ENTRIES));
            }
            ResolvedObject::Config(_) => {
                layers.push((BindingLayerKind::ObjectType, CONFIG_ENTRIES));
            }
            ResolvedObject::Root
            | ResolvedObject::RootObject(_)
            | ResolvedObject::ModuleCategory(_) => {}
        }

        Self::compose(&layers)
    }

    fn compose(
        layers: &[(BindingLayerKind, &'static [BindingEntry])],
    ) -> Result<Self, BindingBuildError> {
        let mut result = Self::default();
        let mut winners = HashMap::<KeyChord, BindingLayerKind>::new();

        for (layer, entries) in layers {
            let mut seen_in_layer = HashSet::with_capacity(entries.len());
            for entry in *entries {
                if !seen_in_layer.insert(entry.key) {
                    return Err(BindingBuildError::DuplicateKeyInLayer {
                        key: entry.key,
                        layer: *layer,
                    });
                }

                if let Some(winner) = winners.get(&entry.key).copied() {
                    result.conflicts.push(BindingConflict {
                        key: entry.key,
                        winner,
                        shadowed: *layer,
                    });
                } else {
                    winners.insert(entry.key, *layer);
                    result.entries.push(EffectiveBinding {
                        key: entry.key,
                        description: entry.description,
                        target: entry.target,
                        layer: *layer,
                    });
                }
            }
        }

        Ok(result)
    }
}

/// Optional contextual bindings supplied by a particular module definition.
/// The initial compiled-in modules use the shared Module bindings only.
fn module_specific_bindings(module: ModuleId) -> &'static [BindingEntry] {
    match module {
        ModuleId::FullBright => &[],
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UniversalArgumentValue {
    pub value: u32,
    pub expression: String,
}

impl UniversalArgumentValue {
    pub fn display(&self) -> String {
        format!("C-u {}", self.expression)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UniversalOperator {
    Add,
    Multiply,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UniversalArgumentError {
    ExpectedDigit,
    ExpectedOperator,
    Overflow,
}

/// Input under construction. The first Add starts at zero; the first Multiply
/// starts at one. Subsequent operators are applied left-to-right, matching the
/// displayed accumulator expression (for example `3*5+3` evaluates to 18).
#[derive(Debug, Clone, Default)]
pub struct UniversalArgument {
    terms: Vec<(UniversalOperator, u32)>,
    pending_operator: Option<UniversalOperator>,
}

impl UniversalArgument {
    fn begin(operator: UniversalOperator) -> Self {
        Self {
            terms: Vec::new(),
            pending_operator: Some(operator),
        }
    }

    fn begin_operator(&mut self, operator: UniversalOperator) -> Result<(), UniversalArgumentError> {
        if self.pending_operator.is_some() || self.terms.is_empty() {
            return Err(UniversalArgumentError::ExpectedOperator);
        }
        self.pending_operator = Some(operator);
        Ok(())
    }

    fn push_digit(&mut self, digit: u32) -> Result<(), UniversalArgumentError> {
        let operator = self
            .pending_operator
            .take()
            .ok_or(UniversalArgumentError::ExpectedOperator)?;
        if digit > 9 {
            return Err(UniversalArgumentError::ExpectedDigit);
        }
        self.terms.push((operator, digit));
        Ok(())
    }

    pub fn is_complete(&self) -> bool {
        !self.terms.is_empty() && self.pending_operator.is_none()
    }

    pub fn awaiting_digit(&self) -> bool {
        self.pending_operator.is_some()
    }

    pub fn expression(&self) -> String {
        let mut expression = String::new();
        for (index, (operator, digit)) in self.terms.iter().enumerate() {
            if index > 0 {
                expression.push(match operator {
                    UniversalOperator::Add => '+',
                    UniversalOperator::Multiply => '*',
                });
            }
            expression.push_str(&digit.to_string());
        }
        expression
    }

    /// Minibuffer representation of the universal argument being entered.
    pub fn display(&self) -> String {
        let expression = self.expression();
        let mut display = String::from("C-u");
        if !expression.is_empty() {
            display.push(' ');
            display.push_str(&expression);
        }
        if let Some(operator) = self.pending_operator {
            if self.terms.is_empty() {
                display.push(' ');
            }
            display.push(match operator {
                UniversalOperator::Add => '+',
                UniversalOperator::Multiply => '*',
            });
            display.push('_');
        }
        display
    }

    pub fn value(&self) -> Result<u32, UniversalArgumentError> {
        if !self.is_complete() {
            return Err(UniversalArgumentError::ExpectedDigit);
        }

        let mut result = match self.terms[0].0 {
            UniversalOperator::Add => 0_u32,
            UniversalOperator::Multiply => 1_u32,
        };

        for (operator, operand) in &self.terms {
            result = match operator {
                UniversalOperator::Add => result.checked_add(*operand),
                UniversalOperator::Multiply => result.checked_mul(*operand),
            }
            .ok_or(UniversalArgumentError::Overflow)?;
        }

        Ok(result)
    }

    pub fn finish(&self) -> Result<UniversalArgumentValue, UniversalArgumentError> {
        Ok(UniversalArgumentValue {
            value: self.value()?,
            expression: self.expression(),
        })
    }
}

/// Direct keys that remain available independently of the selected object.
/// Cursor movement and tree visibility are separate operations: `I/K` move
/// through visible rows, `J/L` close or open the selected node, and the Shift
/// layer navigates the hierarchy or applies recursive visibility changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirectAction {
    MoveUp,
    MoveDown,
    CollapseSelected,
    ExpandSelected,
    MoveParent,
    CollapseSubtree,
    MoveChild,
    ExpandSubtree,
}

pub fn direct_action(chord: KeyChord) -> Option<DirectAction> {
    if chord.modifiers == KeyModifiers::NONE {
        return match chord.key {
            KeyCode::KeyI => Some(DirectAction::MoveUp),
            KeyCode::KeyJ => Some(DirectAction::CollapseSelected),
            KeyCode::KeyK => Some(DirectAction::MoveDown),
            KeyCode::KeyL => Some(DirectAction::ExpandSelected),
            _ => None,
        };
    }

    if chord.modifiers == KeyModifiers::SHIFT {
        return match chord.key {
            KeyCode::KeyI => Some(DirectAction::MoveParent),
            KeyCode::KeyJ => Some(DirectAction::CollapseSubtree),
            KeyCode::KeyK => Some(DirectAction::MoveChild),
            KeyCode::KeyL => Some(DirectAction::ExpandSubtree),
            _ => None,
        };
    }

    None
}

/// One action returned by the binding engine. A contextual action carries the
/// path captured when `SPC` was pressed; global actions have no object target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedAction {
    pub action: BindingAction,
    pub target: Option<ObjectPath>,
    pub universal_argument: Option<UniversalArgumentValue>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BindingOutcome {
    Pending,
    Action(ResolvedAction),
    PassThrough {
        direct_action: Option<DirectAction>,
        universal_argument: Option<UniversalArgumentValue>,
    },
    Unbound {
        key: KeyChord,
        group: String,
    },
    GlobalCancel {
        had_interaction: bool,
        sequence: Vec<KeyChord>,
        discarded_argument: Option<String>,
    },
    InvalidArgument(UniversalArgumentError),
    StaleTarget,
    BuildError(BindingBuildError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BindingHint {
    pub key: KeyChord,
    pub description: &'static str,
    pub is_group: bool,
    pub layer: BindingLayerKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BindingHintSnapshot {
    pub group: String,
    pub sequence: Vec<KeyChord>,
    pub entries: Vec<BindingHint>,
    pub universal_argument: Option<String>,
}

#[derive(Debug, Clone)]
struct ActiveGroup {
    name: String,
    entries: Vec<EffectiveBinding>,
    target: Option<ObjectPath>,
}

/// Transient input state for the two Emacs-like binding roots.
///
/// `ALT+SPC` always enters the same global group. `SPC` snapshots bindings for
/// the selected object; changing navigation while a sequence is pending does
/// not redirect the action to another object.
#[derive(Debug, Clone, Default)]
pub struct BindingEngine {
    groups: Vec<ActiveGroup>,
    sequence: Vec<KeyChord>,
    universal_argument: Option<UniversalArgument>,
    last_activity: Option<Instant>,
    hints_visible: Cell<bool>,
}

impl BindingEngine {
    pub fn new() -> Self {
        Self::default()
    }

    /// Reset the binding chain and start a fresh idle delay.
    pub fn begin_idle(&mut self, now: Instant) {
        self.reset_transient();
        self.last_activity = Some(now);
    }

    pub fn is_in_group(&self) -> bool {
        !self.groups.is_empty()
    }

    pub fn sequence(&self) -> &[KeyChord] {
        &self.sequence
    }

    pub fn universal_argument(&self) -> Option<&UniversalArgument> {
        self.universal_argument.as_ref()
    }

    /// Process one key-down event. The caller should not send key-up events;
    /// navigation repeat policy is handled by the caller and `repeat` is
    /// ignored while a binding sequence is pending.
    pub fn handle_key(
        &mut self,
        chord: KeyChord,
        repeat: bool,
        model: &ObjectModel,
        selected: &ObjectPath,
        now: Instant,
    ) -> BindingOutcome {
        let cancel_chord = KeyChord::alt(KeyCode::KeyG);
        if chord == cancel_chord && !repeat {
            return self.cancel();
        }

        if repeat {
            if self.universal_argument.is_some() {
                return BindingOutcome::Pending;
            }
            if let Some(action) = direct_action(chord) {
                self.reset_transient();
                return BindingOutcome::PassThrough {
                    direct_action: Some(action),
                    universal_argument: None,
                };
            }
            if self.is_in_group() {
                return BindingOutcome::Pending;
            }
            return BindingOutcome::PassThrough {
                direct_action: None,
                universal_argument: None,
            };
        }

        // Universal arguments are accepted before entering either root and
        // inside nested subgroups. They are deliberately not a binding in
        // either root group itself.
        let can_edit_argument = self.groups.is_empty() || self.groups.len() >= 2;
        if can_edit_argument {
            if let Some(operator) = universal_operator(chord) {
                if self.universal_argument.is_none() {
                    if self.groups.is_empty() {
                        self.hints_visible.set(false);
                    }
                    self.universal_argument = Some(UniversalArgument::begin(operator));
                } else if let Some(argument) = self.universal_argument.as_mut()
                    && let Err(error) = argument.begin_operator(operator)
                {
                    self.reset_transient();
                    return BindingOutcome::InvalidArgument(error);
                }
                self.last_activity = Some(now);
                return BindingOutcome::Pending;
            }

            let awaiting_digit = self
                .universal_argument
                .as_ref()
                .is_some_and(UniversalArgument::awaiting_digit);
            if awaiting_digit {
                let Some(digit) = universal_digit(chord) else {
                    self.reset_transient();
                    return BindingOutcome::InvalidArgument(
                        UniversalArgumentError::ExpectedDigit,
                    );
                };
                let result = self
                    .universal_argument
                    .as_mut()
                    .expect("argument was checked above")
                    .push_digit(digit);
                if let Err(error) = result {
                    self.reset_transient();
                    return BindingOutcome::InvalidArgument(error);
                }
                self.last_activity = Some(now);
                return BindingOutcome::Pending;
            }
        } else if self
            .universal_argument
            .as_ref()
            .is_some_and(UniversalArgument::awaiting_digit)
        {
            self.reset_transient();
            return BindingOutcome::InvalidArgument(UniversalArgumentError::ExpectedDigit);
        }

        // IJKL and Shift+IJKL remain available as NORMAL-mode navigation
        // keys, but an explicit binding in the active prefix group takes
        // precedence. Otherwise a group entry such as `i` would be swallowed
        // by the global MoveUp/MoveParent mapping before it can be resolved.
        let has_active_binding = self.groups.last().is_some_and(|active| {
            active.entries.iter().any(|entry| entry.key == chord)
        });
        if !has_active_binding {
            if let Some(action) = direct_action(chord) {
                let argument = match self.take_argument() {
                    Ok(argument) => argument,
                    Err(error) => {
                        self.reset_transient();
                        return BindingOutcome::InvalidArgument(error);
                    }
                };
                self.reset_transient();
                return BindingOutcome::PassThrough {
                    direct_action: Some(action),
                    universal_argument: argument,
                };
            }
        }

        if let Some(active) = self.groups.last().cloned() {
            // Contextual targets are revalidated before any action executes.
            if active
                .target
                .as_ref()
                .is_some_and(|target| ObjectResolver.resolve(model, target).is_err())
            {
                self.reset_transient();
                return BindingOutcome::StaleTarget;
            }

            let Some(binding) = active.entries.iter().find(|entry| entry.key == chord).copied()
            else {
                self.reset_transient();
                return BindingOutcome::Unbound {
                    key: chord,
                    group: active.name,
                };
            };

            match binding.target {
                BindingTarget::Group(group) => {
                    self.sequence.push(chord);
                    self.groups.push(ActiveGroup {
                        name: group.name.to_owned(),
                        entries: static_entries(group.entries),
                        target: active.target,
                    });
                    self.last_activity = Some(now);
                    BindingOutcome::Pending
                }
                BindingTarget::Action(action) => {
                    let argument = match self.take_argument() {
                        Ok(argument) => argument,
                        Err(error) => {
                            self.reset_transient();
                            return BindingOutcome::InvalidArgument(error);
                        }
                    };
                    let target = active.target;
                    self.reset_transient();
                    BindingOutcome::Action(ResolvedAction {
                        action,
                        target,
                        universal_argument: argument,
                    })
                }
            }
        } else {
            // No group is active: recognize the two roots before direct keys.
            if chord == KeyChord::alt(KeyCode::Space) {
                self.hints_visible.set(false);
                self.sequence.clear();
                self.sequence.push(chord);
                self.groups.push(ActiveGroup {
                    name: GLOBAL_BINDINGS.name.to_owned(),
                    entries: static_entries(GLOBAL_BINDINGS.entries),
                    target: None,
                });
                self.last_activity = Some(now);
                return BindingOutcome::Pending;
            }

            if chord == KeyChord::plain(KeyCode::Space) {
                self.hints_visible.set(false);
                self.sequence.clear();
                self.sequence.push(chord);
                let contextual = match ContextBindings::for_selection(model, selected) {
                    Ok(bindings) => bindings,
                    Err(error) => {
                        self.reset_transient();
                        return BindingOutcome::BuildError(error);
                    }
                };
                self.groups.push(ActiveGroup {
                    name: "Context".to_owned(),
                    entries: contextual.entries,
                    target: Some(selected.clone()),
                });
                self.last_activity = Some(now);
                return BindingOutcome::Pending;
            }

            // Keep a completed argument alive until an applicable navigation
            // key or binding action consumes it.
            if self.universal_argument.is_some() {
                self.last_activity = Some(now);
            }
            BindingOutcome::PassThrough {
                direct_action: None,
                universal_argument: None,
            }
        }
    }

    /// Return binding hints after the configured idle delay.
    ///
    /// While a binding group is active, show only that group's entries.
    /// At the root, show root bindings when a completed universal argument is
    /// being prepared for the next root action.
    pub fn hints(&self, now: Instant) -> Option<BindingHintSnapshot> {
        if !self.hints_visible.get() {
            let last_activity = self.last_activity?;
            if now.saturating_duration_since(last_activity) < HINT_DELAY {
                return None;
            }
        }

        if let Some(group) = self.groups.last() {
            self.hints_visible.set(true);
            return Some(BindingHintSnapshot {
                group: group.name.clone(),
                sequence: self.sequence.clone(),
                entries: group
                    .entries
                    .iter()
                    .map(|entry| BindingHint {
                        key: entry.key,
                        description: entry.description,
                        is_group: matches!(entry.target, BindingTarget::Group(_)),
                        layer: entry.layer,
                    })
                    .collect(),
                universal_argument: self
                    .universal_argument
                    .as_ref()
                    .filter(|argument| argument.is_complete())
                    .map(|argument| format!("C-u {}", argument.expression())),
            });
        }

        // A completed universal argument is itself a root-level interaction.
        // Keep root hints available while the user is deciding which root
        // action should consume it, without showing hints during ordinary idle.
        let argument = self.universal_argument.as_ref()?;
        if !argument.is_complete() {
            return None;
        }

        self.hints_visible.set(true);
        Some(BindingHintSnapshot {
            group: "Root".to_owned(),
            sequence: self.sequence.clone(),
            entries: root_binding_hints(),
            universal_argument: Some(format!("C-u {}", argument.expression())),
        })
    }

    /// Cancel the current sequence and discard any unfinished argument.
    pub fn cancel(&mut self) -> BindingOutcome {
        let had_interaction = self.is_in_group() || self.universal_argument.is_some();
        let sequence = std::mem::take(&mut self.sequence);
        let discarded_argument = self.universal_argument.as_ref().map(|argument| {
            if argument.is_complete() {
                format!("C-u {}", argument.expression())
            } else {
                format!("C-u {}…", argument.expression())
            }
        });
        self.reset_transient();
        BindingOutcome::GlobalCancel {
            had_interaction,
            sequence,
            discarded_argument,
        }
    }

    fn take_argument(
        &mut self,
    ) -> Result<Option<UniversalArgumentValue>, UniversalArgumentError> {
        match self.universal_argument.take() {
            Some(argument) => Ok(Some(argument.finish()?)),
            None => Ok(None),
        }
    }

    fn reset_transient(&mut self) {
        self.groups.clear();
        self.sequence.clear();
        self.universal_argument = None;
        self.last_activity = Some(Instant::now());
        self.hints_visible.set(false);
    }
}

fn root_binding_hints() -> Vec<BindingHint> {
    vec![
        BindingHint {
            key: KeyChord::plain(KeyCode::KeyI),
            description: "Move up",
            is_group: false,
            layer: BindingLayerKind::StaticGroup,
        },
        BindingHint {
            key: KeyChord::plain(KeyCode::KeyJ),
            description: "Collapse selected",
            is_group: false,
            layer: BindingLayerKind::StaticGroup,
        },
        BindingHint {
            key: KeyChord::plain(KeyCode::KeyK),
            description: "Move down",
            is_group: false,
            layer: BindingLayerKind::StaticGroup,
        },
        BindingHint {
            key: KeyChord::plain(KeyCode::KeyL),
            description: "Expand selected",
            is_group: false,
            layer: BindingLayerKind::StaticGroup,
        },
        BindingHint {
            key: KeyChord::shift(KeyCode::KeyI),
            description: "Move to parent",
            is_group: false,
            layer: BindingLayerKind::StaticGroup,
        },
        BindingHint {
            key: KeyChord::shift(KeyCode::KeyJ),
            description: "Collapse subtree",
            is_group: false,
            layer: BindingLayerKind::StaticGroup,
        },
        BindingHint {
            key: KeyChord::shift(KeyCode::KeyK),
            description: "Move to child",
            is_group: false,
            layer: BindingLayerKind::StaticGroup,
        },
        BindingHint {
            key: KeyChord::shift(KeyCode::KeyL),
            description: "Expand subtree",
            is_group: false,
            layer: BindingLayerKind::StaticGroup,
        },
        BindingHint {
            key: KeyChord::plain(KeyCode::Space),
            description: "Context bindings",
            is_group: true,
            layer: BindingLayerKind::StaticGroup,
        },
        BindingHint {
            key: KeyChord::alt(KeyCode::Space),
            description: "Global bindings",
            is_group: true,
            layer: BindingLayerKind::StaticGroup,
        },
    ]
}

fn static_entries(entries: &'static [BindingEntry]) -> Vec<EffectiveBinding> {
    entries
        .iter()
        .map(|entry| EffectiveBinding {
            key: entry.key,
            description: entry.description,
            target: entry.target,
            layer: BindingLayerKind::StaticGroup,
        })
        .collect()
}

fn universal_operator(chord: KeyChord) -> Option<UniversalOperator> {
    if chord == KeyChord::alt(KeyCode::KeyA) {
        Some(UniversalOperator::Add)
    } else if chord == KeyChord::alt_shift(KeyCode::KeyA) {
        Some(UniversalOperator::Multiply)
    } else {
        None
    }
}

/// `a s d f g h j k l ;` map to `0..=9`.
fn universal_digit(chord: KeyChord) -> Option<u32> {
    if chord.modifiers != KeyModifiers::NONE {
        return None;
    }
    match chord.key {
        KeyCode::KeyA => Some(0),
        KeyCode::KeyS => Some(1),
        KeyCode::KeyD => Some(2),
        KeyCode::KeyF => Some(3),
        KeyCode::KeyG => Some(4),
        KeyCode::KeyH => Some(5),
        KeyCode::KeyJ => Some(6),
        KeyCode::KeyK => Some(7),
        KeyCode::KeyL => Some(8),
        KeyCode::Semicolon => Some(9),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hck::modules::{
        ModuleCategory,
        render::fullbright::{LIGHTMAP_GROUP, MULTIPLIER_SETTING},
    };
    use crate::hck::objects::RootObject;

    fn fullbright_path() -> ObjectPath {
        ObjectPath::from_segments(vec![
            PathSegment::Root(RootObject::Modules),
            PathSegment::ModuleCategory(ModuleCategory::Render),
            PathSegment::Module(ModuleId::FullBright),
        ])
    }

    fn multiplier_path() -> ObjectPath {
        fullbright_path()
            .child(PathSegment::Setting(LIGHTMAP_GROUP))
            .child(PathSegment::Setting(MULTIPLIER_SETTING))
    }

    fn send(
        engine: &mut BindingEngine,
        model: &ObjectModel,
        selected: &ObjectPath,
        chord: KeyChord,
        now: Instant,
    ) -> BindingOutcome {
        engine.handle_key(chord, false, model, selected, now)
    }

    #[test]
    fn ijkl_separate_cursor_motion_from_tree_visibility() {
        assert_eq!(direct_action(KeyChord::plain(KeyCode::KeyI)), Some(DirectAction::MoveUp));
        assert_eq!(direct_action(KeyChord::plain(KeyCode::KeyJ)), Some(DirectAction::CollapseSelected));
        assert_eq!(direct_action(KeyChord::plain(KeyCode::KeyK)), Some(DirectAction::MoveDown));
        assert_eq!(direct_action(KeyChord::plain(KeyCode::KeyL)), Some(DirectAction::ExpandSelected));

        assert_eq!(direct_action(KeyChord::shift(KeyCode::KeyI)), Some(DirectAction::MoveParent));
        assert_eq!(direct_action(KeyChord::shift(KeyCode::KeyJ)), Some(DirectAction::CollapseSubtree));
        assert_eq!(direct_action(KeyChord::shift(KeyCode::KeyK)), Some(DirectAction::MoveChild));
        assert_eq!(direct_action(KeyChord::shift(KeyCode::KeyL)), Some(DirectAction::ExpandSubtree));
    }

    #[test]
    fn binding_hints_stay_visible_until_the_chain_resets() {
        let model = ObjectModel::new();
        let selected = ObjectPath::root().child(PathSegment::Root(RootObject::AltManager));
        let mut engine = BindingEngine::new();
        let start = Instant::now();

        assert_eq!(
            send(&mut engine, &model, &selected, KeyChord::plain(KeyCode::Space), start),
            BindingOutcome::Pending
        );
        assert!(engine.hints(start + HINT_DELAY).is_some());

        engine.last_activity = Some(start + HINT_DELAY + Duration::from_secs(2));
        assert!(engine.hints(start + HINT_DELAY + Duration::from_secs(2)).is_some());

        engine.reset_transient();
        let reset_at = engine.last_activity.unwrap();
        assert!(engine.hints(reset_at + HINT_DELAY - Duration::from_millis(1)).is_none());
        assert!(engine.hints(reset_at + HINT_DELAY).is_none());
    }

    #[test]
    fn incomplete_universal_argument_does_not_latch_hint_visibility() {
        let model = ObjectModel::new();
        let selected = ObjectPath::root().child(PathSegment::Root(RootObject::AltManager));
        let mut engine = BindingEngine::new();
        let start = Instant::now();

        send(&mut engine, &model, &selected, KeyChord::alt(KeyCode::KeyA), start);
        assert!(engine.hints(start + Duration::from_secs(2)).is_none());
        assert!(!engine.hints_visible.get());

        let digit_at = start + Duration::from_secs(2) + Duration::from_millis(1);
        send(&mut engine, &model, &selected, KeyChord::plain(KeyCode::KeyA), digit_at);
        assert!(engine.hints(digit_at + HINT_DELAY - Duration::from_millis(1)).is_none());
        let hints = engine.hints(digit_at + HINT_DELAY).unwrap();
        assert_eq!(hints.group, "Root");
        assert_eq!(hints.universal_argument.as_deref(), Some("C-u 0"));
    }

    #[test]
    fn hints_stay_hidden_until_a_root_binding_group_is_entered() {
        let model = ObjectModel::new();
        let selected = fullbright_path();
        let mut engine = BindingEngine::new();
        let now = Instant::now();
        engine.begin_idle(now);

        assert!(engine.hints(now + Duration::from_secs(10)).is_none());

        send(
            &mut engine,
            &model,
            &selected,
            KeyChord::alt(KeyCode::Space),
            now + Duration::from_secs(10),
        );
        assert!(engine.hints(now + Duration::from_secs(10) + HINT_DELAY - Duration::from_millis(1)).is_none());

        let hints = engine
            .hints(now + Duration::from_secs(10) + HINT_DELAY)
            .unwrap();
        assert_eq!(hints.group, GLOBAL_BINDINGS.name);
        assert!(hints.entries.iter().any(|entry| entry.key == KeyChord::plain(KeyCode::KeyZ)));
        assert!(!hints.entries.iter().any(|entry| entry.key == KeyChord::plain(KeyCode::KeyI)));
        assert!(!hints.entries.iter().any(|entry| entry.key == KeyChord::shift(KeyCode::KeyL)));
        assert!(!hints.entries.iter().any(|entry| entry.key == KeyChord::plain(KeyCode::Space)));
        assert!(!hints.entries.iter().any(|entry| entry.key == KeyChord::alt(KeyCode::Space)));

        engine.cancel();
        let reset_at = engine.last_activity.unwrap();
        assert!(engine.hints(reset_at + HINT_DELAY).is_none());
    }

    #[test]
    fn global_alt_space_root_is_path_independent() {
        let model = ObjectModel::new();
        let selected = fullbright_path();
        let mut engine = BindingEngine::new();
        let now = Instant::now();

        assert_eq!(
            send(
                &mut engine,
                &model,
                &selected,
                KeyChord::alt(KeyCode::Space),
                now,
            ),
            BindingOutcome::Pending,
        );
        assert_eq!(engine.sequence(), &[KeyChord::alt(KeyCode::Space)]);
        assert_eq!(
            send(
                &mut engine,
                &model,
                &selected,
                KeyChord::shift(KeyCode::KeyZ),
                now + Duration::from_millis(1),
            ),
            BindingOutcome::Action(ResolvedAction {
                action: BindingAction::ZoomOut,
                target: None,
                universal_argument: None,
            }),
        );
    }

    #[test]
    fn explicit_nested_group_bindings_take_precedence_over_ijkl_navigation() {
        let model = ObjectModel::new();
        let selected = fullbright_path();
        let mut engine = BindingEngine::new();
        let now = Instant::now();

        assert_eq!(
            send(
                &mut engine,
                &model,
                &selected,
                KeyChord::alt(KeyCode::Space),
                now,
            ),
            BindingOutcome::Pending,
        );
        assert_eq!(
            send(
                &mut engine,
                &model,
                &selected,
                KeyChord::plain(KeyCode::KeyV),
                now + Duration::from_millis(1),
            ),
            BindingOutcome::Pending,
        );
        assert_eq!(
            send(
                &mut engine,
                &model,
                &selected,
                KeyChord::plain(KeyCode::KeyI),
                now + Duration::from_millis(2),
            ),
            BindingOutcome::Pending,
        );

        assert_eq!(
            engine.sequence(),
            &[
                KeyChord::alt(KeyCode::Space),
                KeyChord::plain(KeyCode::KeyV),
                KeyChord::plain(KeyCode::KeyI),
            ],
        );
        assert_eq!(engine.groups.last().unwrap().name, "Inventory");

        assert_eq!(
            send(
                &mut engine,
                &model,
                &selected,
                KeyChord::plain(KeyCode::KeyI),
                now + Duration::from_millis(3),
            ),
            BindingOutcome::Action(ResolvedAction {
                action: BindingAction::GiveItem,
                target: None,
                universal_argument: None,
            }),
        );
    }

    #[test]
    fn contextual_module_bindings_resolve_for_the_selected_module() {
        let model = ObjectModel::new();
        let selected = fullbright_path();
        let mut engine = BindingEngine::new();
        let now = Instant::now();

        assert_eq!(
            send(&mut engine, &model, &selected, KeyChord::plain(KeyCode::Space), now),
            BindingOutcome::Pending,
        );
        assert_eq!(engine.sequence(), &[KeyChord::plain(KeyCode::Space)]);
        assert_eq!(
            send(
                &mut engine,
                &model,
                &selected,
                KeyChord::plain(KeyCode::KeyT),
                now + Duration::from_millis(1),
            ),
            BindingOutcome::Action(ResolvedAction {
                action: BindingAction::ToggleModule,
                target: Some(selected),
                universal_argument: None,
            }),
        );
    }

    #[test]
    fn nested_module_bind_group_is_resolved() {
        let model = ObjectModel::new();
        let selected = fullbright_path();
        let mut engine = BindingEngine::new();
        let now = Instant::now();

        send(&mut engine, &model, &selected, KeyChord::plain(KeyCode::Space), now);
        send(
            &mut engine,
            &model,
            &selected,
            KeyChord::plain(KeyCode::KeyB),
            now + Duration::from_millis(1),
        );
        assert_eq!(
            engine.sequence(),
            &[KeyChord::plain(KeyCode::Space), KeyChord::plain(KeyCode::KeyB)],
        );
        assert_eq!(
            send(
                &mut engine,
                &model,
                &selected,
                KeyChord::plain(KeyCode::KeyH),
                now + Duration::from_millis(2),
            ),
            BindingOutcome::Action(ResolvedAction {
                action: BindingAction::SetModuleBindHold,
                target: Some(selected),
                universal_argument: None,
            }),
        );
    }

    #[test]
    fn nested_setting_bindings_keep_the_full_typed_path() {
        let model = ObjectModel::new();
        let selected = multiplier_path();
        let mut engine = BindingEngine::new();
        let now = Instant::now();

        send(&mut engine, &model, &selected, KeyChord::plain(KeyCode::Space), now);
        assert_eq!(
            send(
                &mut engine,
                &model,
                &selected,
                KeyChord::plain(KeyCode::KeyE),
                now + Duration::from_millis(1),
            ),
            BindingOutcome::Action(ResolvedAction {
                action: BindingAction::EditSetting,
                target: Some(selected),
                universal_argument: None,
            }),
        );
    }

    #[test]
    fn home_row_universal_argument_accumulates_left_to_right() {
        let mut argument = UniversalArgument::begin(UniversalOperator::Add);
        argument.push_digit(3).unwrap();
        argument.begin_operator(UniversalOperator::Multiply).unwrap();
        argument.push_digit(5).unwrap();
        argument.begin_operator(UniversalOperator::Add).unwrap();
        argument.push_digit(3).unwrap();

        assert_eq!(argument.expression(), "3*5+3");
        assert_eq!(argument.value(), Ok(18));

        let mut multiply = UniversalArgument::begin(UniversalOperator::Multiply);
        multiply.push_digit(6).unwrap();
        multiply.begin_operator(UniversalOperator::Multiply).unwrap();
        multiply.push_digit(6).unwrap();
        assert_eq!(multiply.expression(), "6*6");
        assert_eq!(multiply.value(), Ok(36));
    }

    #[test]
    fn universal_argument_is_attached_to_the_next_direct_navigation_key() {
        let model = ObjectModel::new();
        let selected = fullbright_path();
        let mut engine = BindingEngine::new();
        let now = Instant::now();

        send(&mut engine, &model, &selected, KeyChord::alt(KeyCode::KeyA), now);
        send(
            &mut engine,
            &model,
            &selected,
            KeyChord::plain(KeyCode::KeyJ),
            now + Duration::from_millis(1),
        );
        assert_eq!(
            send(
                &mut engine,
                &model,
                &selected,
                KeyChord::plain(KeyCode::KeyI),
                now + Duration::from_millis(2),
            ),
            BindingOutcome::PassThrough {
                direct_action: Some(DirectAction::MoveUp),
                universal_argument: Some(UniversalArgumentValue {
                    value: 6,
                    expression: "6".to_owned(),
                }),
            },
        );
    }

    #[test]
    fn universal_argument_survives_root_prefix_until_action_dispatch() {
        let model = ObjectModel::new();
        let selected = fullbright_path();
        let mut engine = BindingEngine::new();
        let now = Instant::now();

        send(&mut engine, &model, &selected, KeyChord::alt(KeyCode::KeyA), now);
        send(
            &mut engine,
            &model,
            &selected,
            KeyChord::plain(KeyCode::KeyJ),
            now + Duration::from_millis(1),
        );
        send(
            &mut engine,
            &model,
            &selected,
            KeyChord::alt(KeyCode::Space),
            now + Duration::from_millis(2),
        );

        assert_eq!(
            send(
                &mut engine,
                &model,
                &selected,
                KeyChord::plain(KeyCode::KeyZ),
                now + Duration::from_millis(3),
            ),
            BindingOutcome::Action(ResolvedAction {
                action: BindingAction::ZoomIn,
                target: None,
                universal_argument: Some(UniversalArgumentValue {
                    value: 6,
                    expression: "6".to_owned(),
                }),
            }),
        );
    }

    #[test]
    fn hints_show_root_group_after_a_completed_universal_argument() {
        let model = ObjectModel::new();
        let selected = fullbright_path();
        let mut engine = BindingEngine::new();
        let now = Instant::now();

        send(&mut engine, &model, &selected, KeyChord::alt(KeyCode::KeyA), now);
        send(
            &mut engine,
            &model,
            &selected,
            KeyChord::plain(KeyCode::KeyJ),
            now + Duration::from_millis(1),
        );

        assert!(engine.hints(now + HINT_DELAY + Duration::from_millis(1)).is_none());
        let hints = engine
            .hints(now + HINT_DELAY + Duration::from_millis(2))
            .unwrap();
        assert_eq!(hints.group, "Root");
        assert_eq!(hints.universal_argument.as_deref(), Some("C-u 6"));
        assert!(hints.entries.iter().any(|entry| entry.key == KeyChord::plain(KeyCode::KeyI)));
        assert!(hints.entries.iter().any(|entry| entry.key == KeyChord::shift(KeyCode::KeyL)));
        assert!(hints.entries.iter().any(|entry| entry.key == KeyChord::plain(KeyCode::Space)));
        assert!(hints.entries.iter().any(|entry| entry.key == KeyChord::alt(KeyCode::Space)));
        assert!(!hints.entries.iter().any(|entry| entry.key == KeyChord::plain(KeyCode::KeyZ)));

        let group_at = now + HINT_DELAY + Duration::from_millis(3);
        send(
            &mut engine,
            &model,
            &selected,
            KeyChord::alt(KeyCode::Space),
            group_at,
        );
        let group_hints = engine.hints(group_at + HINT_DELAY).unwrap();
        assert_eq!(group_hints.group, GLOBAL_BINDINGS.name);
        assert_eq!(group_hints.universal_argument.as_deref(), Some("C-u 6"));
        assert!(group_hints.entries.iter().any(|entry| entry.key == KeyChord::plain(KeyCode::KeyZ)));
        assert!(!group_hints.entries.iter().any(|entry| entry.key == KeyChord::plain(KeyCode::KeyI)));

        engine.cancel();
        let reset_at = engine.last_activity.unwrap();
        assert!(engine.hints(reset_at + HINT_DELAY).is_none());
    }

    #[test]
    fn universal_argument_can_be_entered_inside_a_nested_group() {
        let model = ObjectModel::new();
        let selected = fullbright_path();
        let mut engine = BindingEngine::new();
        let now = Instant::now();

        send(&mut engine, &model, &selected, KeyChord::plain(KeyCode::Space), now);
        send(
            &mut engine,
            &model,
            &selected,
            KeyChord::plain(KeyCode::KeyB),
            now + Duration::from_millis(1),
        );
        send(
            &mut engine,
            &model,
            &selected,
            KeyChord::alt(KeyCode::KeyA),
            now + Duration::from_millis(2),
        );
        send(
            &mut engine,
            &model,
            &selected,
            KeyChord::plain(KeyCode::KeyJ),
            now + Duration::from_millis(3),
        );

        assert_eq!(
            send(
                &mut engine,
                &model,
                &selected,
                KeyChord::plain(KeyCode::KeyH),
                now + Duration::from_millis(4),
            ),
            BindingOutcome::Action(ResolvedAction {
                action: BindingAction::SetModuleBindHold,
                target: Some(selected),
                universal_argument: Some(UniversalArgumentValue {
                    value: 6,
                    expression: "6".to_owned(),
                }),
            }),
        );
    }

    #[test]
    fn global_movement_works_inside_nested_groups_and_consumes_argument() {
        let model = ObjectModel::new();
        let selected = fullbright_path();
        let mut engine = BindingEngine::new();
        let now = Instant::now();

        send(&mut engine, &model, &selected, KeyChord::plain(KeyCode::Space), now);
        send(
            &mut engine,
            &model,
            &selected,
            KeyChord::plain(KeyCode::KeyB),
            now + Duration::from_millis(1),
        );
        send(
            &mut engine,
            &model,
            &selected,
            KeyChord::alt(KeyCode::KeyA),
            now + Duration::from_millis(2),
        );
        send(
            &mut engine,
            &model,
            &selected,
            KeyChord::plain(KeyCode::KeyJ),
            now + Duration::from_millis(3),
        );

        assert_eq!(
            send(
                &mut engine,
                &model,
                &selected,
                KeyChord::plain(KeyCode::KeyI),
                now + Duration::from_millis(4),
            ),
            BindingOutcome::PassThrough {
                direct_action: Some(DirectAction::MoveUp),
                universal_argument: Some(UniversalArgumentValue {
                    value: 6,
                    expression: "6".to_owned(),
                }),
            },
        );
        assert!(!engine.is_in_group());
    }

    #[test]
    fn cancel_clears_group_and_universal_argument() {
        let model = ObjectModel::new();
        let selected = fullbright_path();
        let mut engine = BindingEngine::new();
        let now = Instant::now();

        send(&mut engine, &model, &selected, KeyChord::plain(KeyCode::Space), now);
        send(
            &mut engine,
            &model,
            &selected,
            KeyChord::plain(KeyCode::KeyB),
            now + Duration::from_millis(1),
        );
        let result = send(
            &mut engine,
            &model,
            &selected,
            KeyChord::alt(KeyCode::KeyG),
            now + Duration::from_millis(2),
        );

        assert!(matches!(
            result,
            BindingOutcome::GlobalCancel {
                had_interaction: true,
                ..
            }
        ));
        assert!(!engine.is_in_group());
        assert!(engine.sequence().is_empty());
    }

    #[test]
    fn changing_selection_during_a_sequence_does_not_redirect_its_action() {
        let mut model = ObjectModel::new();
        let selected = fullbright_path();
        let account = model.add_account(crate::hck::objects::Account::new("Other", "other"));
        let other_selected = ObjectPath::from_segments(vec![
            PathSegment::Root(RootObject::AltManager),
            PathSegment::Account(account),
        ]);
        let mut engine = BindingEngine::new();
        let now = Instant::now();

        send(&mut engine, &model, &selected, KeyChord::plain(KeyCode::Space), now);
        assert_eq!(
            send(
                &mut engine,
                &model,
                &other_selected,
                KeyChord::plain(KeyCode::KeyT),
                now + Duration::from_millis(1),
            ),
            BindingOutcome::Action(ResolvedAction {
                action: BindingAction::ToggleModule,
                target: Some(selected),
                universal_argument: None,
            }),
        );
    }

    #[test]
    fn contextual_target_is_captured_and_revalidated() {
        let mut model = ObjectModel::new();
        let server = model.add_server(crate::hck::objects::Server::new("A", "localhost"));
        let server_path = ObjectPath::from_segments(vec![
            PathSegment::Root(RootObject::Servers),
            PathSegment::Server(server),
        ]);
        let mut engine = BindingEngine::new();
        let now = Instant::now();

        send(
            &mut engine,
            &model,
            &server_path,
            KeyChord::plain(KeyCode::Space),
            now,
        );
        model.remove_server(server).unwrap();
        assert_eq!(
            send(
                &mut engine,
                &model,
                &server_path,
                KeyChord::plain(KeyCode::KeyC),
                now + Duration::from_millis(1),
            ),
            BindingOutcome::StaleTarget,
        );
    }

    #[test]
    fn collection_roots_expose_add_actions() {
        let model = ObjectModel::new();
        let cases = [
            (
                ObjectPath::root().child(PathSegment::Root(RootObject::AltManager)),
                BindingAction::AddAccount,
            ),
            (
                ObjectPath::root().child(PathSegment::Root(RootObject::Servers)),
                BindingAction::AddServer,
            ),
            (
                ObjectPath::root().child(PathSegment::Root(RootObject::Configs)),
                BindingAction::AddConfigNode,
            ),
        ];

        for (path, expected) in cases {
            let bindings = ContextBindings::for_selection(&model, &path).unwrap();
            assert!(matches!(
                bindings.find(KeyChord::plain(KeyCode::KeyA)).unwrap().target,
                BindingTarget::Action(action) if action == expected,
            ));
        }
    }

    #[test]
    fn static_binding_groups_validate_recursively() {
        GLOBAL_BINDINGS.validate().unwrap();
        MODULE_BINDING_GROUP.validate().unwrap();
        MODULE_BIND_OPTIONS_GROUP.validate().unwrap();
    }

    #[test]
    fn contextual_layer_precedence_is_deterministic_and_reported() {
        let model = ObjectModel::new();
        let bindings = ContextBindings::for_selection(&model, &fullbright_path()).unwrap();
        let reset = bindings.find(KeyChord::plain(KeyCode::KeyR)).unwrap();

        assert!(matches!(
            reset.target,
            BindingTarget::Action(BindingAction::ResetModule),
        ));
        assert!(bindings.conflicts().iter().any(|conflict| {
            conflict.key == KeyChord::plain(KeyCode::KeyR)
                && conflict.winner == BindingLayerKind::ObjectType
                && conflict.shadowed == BindingLayerKind::Capability
        }));
    }

    #[test]
    fn direct_tree_keys_are_independent_of_selected_object() {
        assert_eq!(
            direct_action(KeyChord::plain(KeyCode::KeyI)),
            Some(DirectAction::MoveUp),
        );
        assert_eq!(
            direct_action(KeyChord::plain(KeyCode::KeyL)),
            Some(DirectAction::ExpandSelected),
        );
    }
}
