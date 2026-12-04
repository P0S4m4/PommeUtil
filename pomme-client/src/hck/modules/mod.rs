//! Compiled-in module definitions and their runtime instances.
//!
//! Modules are never loaded as shared libraries. The registry is initialized
//! from the static descriptor list below, preserving descriptor order while
//! keeping each module's settings in its own strongly typed Rust structure.

use std::collections::HashSet;

use crate::app::input::InputKey;
use winit::keyboard::KeyCode;

pub mod render;
pub mod settings;

/// A top-level module category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModuleCategory {
    Combat,
    Render,
    World,
    Misc,
    Movement,
    Fun,
    Exploit,
}

impl ModuleCategory {
    pub const ALL: [Self; 7] = [
        Self::Combat,
        Self::Render,
        Self::World,
        Self::Misc,
        Self::Movement,
        Self::Fun,
        Self::Exploit,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Combat => "Combat",
            Self::Render => "Render",
            Self::World => "World",
            Self::Misc => "Misc",
            Self::Movement => "Movement",
            Self::Fun => "Fun",
            Self::Exploit => "Exploit",
        }
    }
}

/// Compile-time identity of a module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModuleId {
    FullBright,
}

/// Identity of one setting node within its immediate parent.
///
/// A full setting identity consists of the module ID and every SettingId
/// segment from the module to the setting. IDs can therefore be reused below
/// different parents, but siblings must remain unique.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SettingId(u16);

impl SettingId {
    pub const fn new(value: u16) -> Self {
        Self(value)
    }

    pub const fn get(self) -> u16 {
        self.0
    }
}

/// Broad presentation type for a setting value.
///
/// The actual stored field retains its concrete Rust type. This enum is only
/// schema metadata for object presentation and prompt selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingValueKind {
    Bool,
    Number,
    String,
    Choice,
    Collection,
}

/// Static definition of one setting object.
///
/// A definition may be a group, a value, or a value that also has children.
/// This allows nested settings at arbitrary depth without flattening their
/// identities into string paths.
#[derive(Debug, Clone, Copy)]
pub struct SettingDefinition {
    pub id: SettingId,
    pub name: &'static str,
    pub description: &'static str,
    pub value_kind: Option<SettingValueKind>,
    pub children: &'static [SettingDefinition],
}

impl SettingDefinition {
    pub const fn group(
        id: SettingId,
        name: &'static str,
        description: &'static str,
        children: &'static [SettingDefinition],
    ) -> Self {
        Self {
            id,
            name,
            description,
            value_kind: None,
            children,
        }
    }

    pub const fn value(
        id: SettingId,
        name: &'static str,
        description: &'static str,
        value_kind: SettingValueKind,
    ) -> Self {
        Self {
            id,
            name,
            description,
            value_kind: Some(value_kind),
            children: &[],
        }
    }

    pub const fn value_with_children(
        id: SettingId,
        name: &'static str,
        description: &'static str,
        value_kind: SettingValueKind,
        children: &'static [SettingDefinition],
    ) -> Self {
        Self {
            id,
            name,
            description,
            value_kind: Some(value_kind),
            children,
        }
    }
}

/// Whether a module's assigned input toggles it or holds it active.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BindMode {
    Toggle,
    Hold,
}

/// An optional in-game module binding.
///
/// The input is Pomme's existing typed physical-input identifier. BindMode is
/// stored with the binding so a binding can be changed without changing the
/// module's identity or implementation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModuleBind {
    input: InputKey,
    mode: BindMode,
}

impl ModuleBind {
    pub const fn new(input: InputKey, mode: BindMode) -> Self {
        Self { input, mode }
    }

    pub const fn input(self) -> InputKey {
        self.input
    }

    pub const fn mode(self) -> BindMode {
        self.mode
    }
}

/// Mutable properties shared by every module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModuleCommon {
    enabled: bool,
    bind: Option<ModuleBind>,
}

impl ModuleCommon {
    pub const fn new(enabled: bool, bind: Option<ModuleBind>) -> Self {
        Self { enabled, bind }
    }

    pub const fn enabled(&self) -> bool {
        self.enabled
    }

    pub const fn bind(&self) -> Option<ModuleBind> {
        self.bind
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    pub fn toggle(&mut self) -> bool {
        self.enabled = !self.enabled;
        self.enabled
    }

    pub fn set_bind(&mut self, bind: Option<ModuleBind>) {
        self.bind = bind;
    }
}

/// Typed values passed across the object-setting API.
///
/// These are transport values only. Each ModuleData variant writes them into
/// its concrete native field after checking the expected variant.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SettingValue {
    Bool(bool),
    U8(u8),
    U16(u16),
    U32(u32),
    U64(u64),
    U128(u128),
    Usize(usize),
    I8(i8),
    I16(i16),
    I32(i32),
    I64(i64),
    I128(i128),
    Isize(isize),
    F32(f32),
    F64(f64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModuleSettingError {
    UnknownSetting,
    TypeMismatch,
    OutOfRange,
    InvalidRange,
    Unordered,
}

impl From<settings::SettingError> for ModuleSettingError {
    fn from(value: settings::SettingError) -> Self {
        match value {
            settings::SettingError::InvalidRange => Self::InvalidRange,
            settings::SettingError::OutOfRange => Self::OutOfRange,
            settings::SettingError::Unordered => Self::Unordered,
        }
    }
}

/// The concrete module-specific settings/state for one compiled-in module.
///
/// Adding a module requires adding a variant here. This deliberately makes
/// dispatch exhaustive and avoids dynamic trait-object module loading.
#[derive(Debug, Clone)]
pub enum ModuleData {
    FullBright(render::fullbright::FullBright),
}

impl ModuleData {
    pub const fn id(&self) -> ModuleId {
        match self {
            Self::FullBright(_) => ModuleId::FullBright,
        }
    }

    pub fn setting_value(&self, path: &[SettingId]) -> Option<SettingValue> {
        match self {
            Self::FullBright(module) => module.setting_value(path),
        }
    }

    pub fn set_setting(
        &mut self,
        path: &[SettingId],
        value: SettingValue,
    ) -> Result<(), ModuleSettingError> {
        match self {
            Self::FullBright(module) => module.set_setting(path, value),
        }
    }

    pub fn reset_setting(&mut self, path: &[SettingId]) -> Result<(), ModuleSettingError> {
        match self {
            Self::FullBright(module) => module.reset_setting(path),
        }
    }

    /// Resets the setting group identified by `path`, including all values
    /// below it. An empty path resets every module-specific setting.
    pub fn reset_group(&mut self, path: &[SettingId]) -> Result<(), ModuleSettingError> {
        match self {
            Self::FullBright(module) => module.reset_group(path),
        }
    }

    pub fn reset_all(&mut self) {
        match self {
            Self::FullBright(module) => *module = render::fullbright::FullBright::default(),
        }
    }
}

pub type ModuleFactory = fn() -> ModuleData;

/// Modifier state carried to optional module-specific keyboard handlers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ModuleModifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

/// Normalized keyboard event forwarded to a module-specific handler.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModuleKeyEvent {
    pub key: KeyCode,
    pub pressed: bool,
    pub repeat: bool,
    pub modifiers: ModuleModifiers,
}

/// How a module-specific handler treated a keyboard event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModuleInputDisposition {
    /// This module did not act on the event; another module may inspect it.
    Ignored,
    /// The module acted, but the event need not be withheld from Pomme.
    Handled,
    /// The module acted and requests that the event be consumed.
    Consume,
}

pub type ModuleKeyboardHandler =
    fn(&mut ModuleData, ModuleKeyEvent) -> ModuleInputDisposition;

/// Compile-time metadata and constructor for one module.
#[derive(Debug, Clone, Copy)]
pub struct ModuleDefinition {
    pub id: ModuleId,
    pub category: ModuleCategory,
    pub name: &'static str,
    pub description: &'static str,
    pub default_enabled: bool,
    pub default_bind: Option<ModuleBind>,
    pub settings: &'static [SettingDefinition],
    pub create_data: ModuleFactory,
    pub keyboard_handler: Option<ModuleKeyboardHandler>,
}

impl ModuleDefinition {
    pub const fn new(
        id: ModuleId,
        category: ModuleCategory,
        name: &'static str,
        description: &'static str,
        settings: &'static [SettingDefinition],
        create_data: ModuleFactory,
    ) -> Self {
        Self::with_defaults(
            id,
            category,
            name,
            description,
            settings,
            false,
            None,
            create_data,
        )
    }

    pub const fn with_defaults(
        id: ModuleId,
        category: ModuleCategory,
        name: &'static str,
        description: &'static str,
        settings: &'static [SettingDefinition],
        default_enabled: bool,
        default_bind: Option<ModuleBind>,
        create_data: ModuleFactory,
    ) -> Self {
        Self {
            id,
            category,
            name,
            description,
            default_enabled,
            default_bind,
            settings,
            create_data,
            keyboard_handler: None,
        }
    }

    pub const fn with_keyboard_handler(
        mut self,
        handler: ModuleKeyboardHandler,
    ) -> Self {
        self.keyboard_handler = Some(handler);
        self
    }
}

/// One initialized module. Its common state is stored once and its concrete
/// settings live in the ModuleData enum variant.
#[derive(Debug, Clone)]
pub struct ModuleInstance {
    definition: &'static ModuleDefinition,
    common: ModuleCommon,
    data: ModuleData,
}

impl ModuleInstance {
    fn from_definition(definition: &'static ModuleDefinition) -> Result<Self, ModuleRegistryError> {
        let data = (definition.create_data)();
        let actual = data.id();
        if actual != definition.id {
            return Err(ModuleRegistryError::FactoryIdentityMismatch {
                expected: definition.id,
                actual,
            });
        }

        Ok(Self {
            definition,
            common: ModuleCommon::new(definition.default_enabled, definition.default_bind),
            data,
        })
    }

    pub const fn id(&self) -> ModuleId {
        self.definition.id
    }

    pub const fn definition(&self) -> &'static ModuleDefinition {
        self.definition
    }

    pub const fn common(&self) -> &ModuleCommon {
        &self.common
    }

    pub const fn enabled(&self) -> bool {
        self.common.enabled()
    }

    pub const fn bind(&self) -> Option<ModuleBind> {
        self.common.bind()
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.common.set_enabled(enabled);
    }

    pub fn toggle(&mut self) -> bool {
        self.common.toggle()
    }

    pub fn set_bind(&mut self, bind: Option<ModuleBind>) {
        self.common.set_bind(bind);
    }

    pub fn common_mut(&mut self) -> &mut ModuleCommon {
        &mut self.common
    }

    pub const fn data(&self) -> &ModuleData {
        &self.data
    }

    pub fn data_mut(&mut self) -> &mut ModuleData {
        &mut self.data
    }

    pub fn setting_value(&self, path: &[SettingId]) -> Option<SettingValue> {
        self.data.setting_value(path)
    }

    pub fn set_setting(
        &mut self,
        path: &[SettingId],
        value: SettingValue,
    ) -> Result<(), ModuleSettingError> {
        self.data.set_setting(path, value)
    }

    pub fn reset_setting(&mut self, path: &[SettingId]) -> Result<(), ModuleSettingError> {
        self.data.reset_setting(path)
    }

    pub fn reset_setting_group(&mut self, path: &[SettingId]) -> Result<(), ModuleSettingError> {
        self.data.reset_group(path)
    }

    /// Restore only module-specific settings, leaving enabled state and bind
    /// untouched.
    pub fn reset_settings(&mut self) {
        self.data.reset_all();
    }

    /// Restore all user-configurable state, including enabled state and bind.
    pub fn reset(&mut self) {
        self.common = ModuleCommon::new(
            self.definition.default_enabled,
            self.definition.default_bind,
        );
        self.data.reset_all();
    }

    /// Invoke this module's optional keyboard hook. The caller is responsible
    /// for filtering disabled modules and deciding whether the event should
    /// continue to other modules or Pomme.
    pub fn handle_keyboard_event(
        &mut self,
        event: ModuleKeyEvent,
    ) -> ModuleInputDisposition {
        match self.definition.keyboard_handler {
            Some(handler) => handler(&mut self.data, event),
            None => ModuleInputDisposition::Ignored,
        }
    }

    pub fn has_keyboard_handler(&self) -> bool {
        self.definition.keyboard_handler.is_some()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModuleRegistryError {
    DuplicateModule(ModuleId),
    FactoryIdentityMismatch { expected: ModuleId, actual: ModuleId },
    SettingDefinitionMismatch { module: ModuleId, setting: SettingId },
}

/// Ordered collection of initialized compiled-in modules.
///
/// A Vec is intentional: module counts are small, descriptor order is the UI
/// order, and linear lookup avoids a second index that could drift out of sync.
#[derive(Debug, Clone, Default)]
pub struct ModuleRegistry {
    instances: Vec<ModuleInstance>,
}

impl ModuleRegistry {
    pub fn from_definitions(
        definitions: &'static [ModuleDefinition],
    ) -> Result<Self, ModuleRegistryError> {
        let mut seen = HashSet::with_capacity(definitions.len());
        let mut instances = Vec::with_capacity(definitions.len());

        for definition in definitions {
            if !seen.insert(definition.id) {
                return Err(ModuleRegistryError::DuplicateModule(definition.id));
            }
            let instance = ModuleInstance::from_definition(definition)?;
            validate_setting_backing(
                definition.id,
                instance.data(),
                definition.settings,
                &mut Vec::new(),
            )?;
            instances.push(instance);
        }

        Ok(Self { instances })
    }

    pub fn get(&self, id: ModuleId) -> Option<&ModuleInstance> {
        self.instances.iter().find(|instance| instance.id() == id)
    }

    pub fn get_mut(&mut self, id: ModuleId) -> Option<&mut ModuleInstance> {
        self.instances
            .iter_mut()
            .find(|instance| instance.id() == id)
    }

    pub fn iter(&self) -> impl Iterator<Item = &ModuleInstance> {
        self.instances.iter()
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut ModuleInstance> {
        self.instances.iter_mut()
    }

    pub fn len(&self) -> usize {
        self.instances.len()
    }

    pub fn is_empty(&self) -> bool {
        self.instances.is_empty()
    }
}


fn validate_setting_backing(
    module: ModuleId,
    data: &ModuleData,
    definitions: &'static [SettingDefinition],
    path: &mut Vec<SettingId>,
) -> Result<(), ModuleRegistryError> {
    for definition in definitions {
        path.push(definition.id);

        if let Some(kind) = definition.value_kind {
            let value = data.setting_value(path);
            let matches_kind = matches!(
                (kind, value),
                (SettingValueKind::Bool, Some(SettingValue::Bool(_)))
                    | (
                        SettingValueKind::Number,
                        Some(
                            SettingValue::U8(_)
                                | SettingValue::U16(_)
                                | SettingValue::U32(_)
                                | SettingValue::U64(_)
                                | SettingValue::U128(_)
                                | SettingValue::Usize(_)
                                | SettingValue::I8(_)
                                | SettingValue::I16(_)
                                | SettingValue::I32(_)
                                | SettingValue::I64(_)
                                | SettingValue::I128(_)
                                | SettingValue::Isize(_)
                                | SettingValue::F32(_)
                                | SettingValue::F64(_)
                        ),
                    )
            );

            if !matches_kind {
                return Err(ModuleRegistryError::SettingDefinitionMismatch {
                    module,
                    setting: definition.id,
                });
            }
        }

        validate_setting_backing(module, data, definition.children, path)?;
        path.pop();
    }

    Ok(())
}

/// The compile-time registry. The array order is also the default display
/// order within each category.
pub static MODULES: &[ModuleDefinition] = &[render::fullbright::DEFINITION];

pub fn definition(id: ModuleId) -> Option<&'static ModuleDefinition> {
    MODULES.iter().find(|module| module.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hck::modules::render::fullbright::{
        LIGHTMAP_GROUP, MULTIPLIER_SETTING,
    };
    use winit::keyboard::KeyCode;

    fn fullbright_path() -> [SettingId; 2] {
        [LIGHTMAP_GROUP, MULTIPLIER_SETTING]
    }

    #[test]
    fn registry_initializes_every_compiled_module_in_descriptor_order() {
        let registry = ModuleRegistry::from_definitions(MODULES).unwrap();
        assert_eq!(registry.len(), MODULES.len());
        assert_eq!(
            registry.iter().map(ModuleInstance::id).collect::<Vec<_>>(),
            vec![ModuleId::FullBright],
        );
    }

    #[test]
    fn module_common_state_is_shared_and_resettable() {
        let mut registry = ModuleRegistry::from_definitions(MODULES).unwrap();
        let module = registry.get_mut(ModuleId::FullBright).unwrap();

        assert!(!module.common().enabled());
        assert_eq!(module.common().bind(), None);
        assert!(module.common_mut().toggle());
        module.common_mut().set_bind(Some(ModuleBind::new(
            InputKey::Keyboard(KeyCode::F6),
            BindMode::Hold,
        )));
        assert_eq!(module.bind().unwrap().mode(), BindMode::Hold);

        module.reset();
        assert!(!module.enabled());
        assert_eq!(module.bind(), None);
    }

    #[test]
    fn nested_settings_use_native_values_and_validate_ranges() {
        let mut registry = ModuleRegistry::from_definitions(MODULES).unwrap();
        let module = registry.get_mut(ModuleId::FullBright).unwrap();
        let path = fullbright_path();

        assert_eq!(module.setting_value(&path), Some(SettingValue::F32(1.0)));
        module.set_setting(&path, SettingValue::F32(0.5)).unwrap();
        assert_eq!(module.setting_value(&path), Some(SettingValue::F32(0.5)));

        assert_eq!(
            module.set_setting(&path, SettingValue::F32(1.5)),
            Err(ModuleSettingError::OutOfRange),
        );
        assert_eq!(module.setting_value(&path), Some(SettingValue::F32(0.5)));

        assert_eq!(
            module.set_setting(&path, SettingValue::Bool(true)),
            Err(ModuleSettingError::TypeMismatch),
        );
    }

    #[test]
    fn resetting_a_nested_group_only_resets_its_children() {
        let mut registry = ModuleRegistry::from_definitions(MODULES).unwrap();
        let module = registry.get_mut(ModuleId::FullBright).unwrap();
        let path = fullbright_path();

        module.set_setting(&path, SettingValue::F32(0.25)).unwrap();
        module.set_enabled(true);
        module.reset_setting_group(&[LIGHTMAP_GROUP]).unwrap();
        assert_eq!(module.setting_value(&path), Some(SettingValue::F32(1.0)));
        assert!(module.enabled(), "resetting a settings group must not disable its module");
    }

    fn consume_i_key(_: &mut ModuleData, event: ModuleKeyEvent) -> ModuleInputDisposition {
        if event.key == KeyCode::KeyI && event.pressed {
            ModuleInputDisposition::Consume
        } else {
            ModuleInputDisposition::Ignored
        }
    }

    const HOOKED_DEFINITION: ModuleDefinition =
        render::fullbright::DEFINITION.with_keyboard_handler(consume_i_key);
    static HOOKED_MODULES: &[ModuleDefinition] = &[HOOKED_DEFINITION];

    #[test]
    fn optional_module_keyboard_hook_receives_normalized_events() {
        let mut registry = ModuleRegistry::from_definitions(HOOKED_MODULES).unwrap();
        let module = registry.get_mut(ModuleId::FullBright).unwrap();
        assert!(module.has_keyboard_handler());

        let result = module.handle_keyboard_event(ModuleKeyEvent {
            key: KeyCode::KeyI,
            pressed: true,
            repeat: false,
            modifiers: ModuleModifiers::default(),
        });
        assert_eq!(result, ModuleInputDisposition::Consume);
    }

    #[test]
    fn duplicate_descriptors_are_rejected() {
        static DUPLICATE: &[ModuleDefinition] = &[
            render::fullbright::DEFINITION,
            render::fullbright::DEFINITION,
        ];

        assert_eq!(
            ModuleRegistry::from_definitions(DUPLICATE).unwrap_err(),
            ModuleRegistryError::DuplicateModule(ModuleId::FullBright),
        );
    }
}
