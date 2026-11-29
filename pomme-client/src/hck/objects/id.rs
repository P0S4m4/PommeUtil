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
    /// Root of the entire HCK environment.
    HckRoot,

    /// Top-level managers.
    ModulesRoot,
    AccountsRoot,
    ServersRoot,

    ModuleGroup(ModuleGroupId),
    Module(ModuleId),

    Setting {
        module: ModuleId,
        setting: SettingId,
    },

    Choice {
        module: ModuleId,
        setting: SettingId,
        choice: ChoiceId,
    },
}
