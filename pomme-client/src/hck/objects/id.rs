use crate::hck::{
    modules::{ModuleGroupId, ModuleId, SettingId},
    settings::ChoiceId,
};

/// A typed reference to an object in the active object tree.
///
/// These are identities, not references to the actual objects.
/// The resolver obtains the current object from ModuleManager.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ObjectId {
    /// Root of the Modules tab.
    ModulesRoot,

    ModuleGroup(ModuleGroupId),

    Module(ModuleId),

    Setting {
        module: ModuleId,
        setting: SettingId,
    },

    /// A choice belonging to an Enum or ChoiceList setting.
    Choice {
        module: ModuleId,
        setting: SettingId,
        choice: ChoiceId,
    },
}
