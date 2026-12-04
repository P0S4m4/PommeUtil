//! Read-only presentation metadata produced from a resolved object.

use crate::hck::modules::{ModuleBind, SettingValue, SettingValueKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectKind {
    Root,
    Manager,
    Collection,
    Proxy,
    ModuleCategory,
    Module,
    SettingGroup,
    Setting,
    Account,
    ConfigGroup,
    Config,
    Server,
}

/// A lightweight view of an object for navigation and rendering.
///
/// Labels and descriptions borrow from the authoritative object/schema.
/// `value` is a small typed snapshot; it never becomes the backing storage.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ObjectView<'a> {
    pub kind: ObjectKind,
    pub label: &'a str,
    pub description: &'a str,
    pub value_kind: Option<SettingValueKind>,
    pub value: Option<SettingValue>,
    /// The module's optional gameplay bind, including Toggle/Hold semantics.
    pub module_bind: Option<ModuleBind>,
    pub has_children: bool,
}

impl<'a> ObjectView<'a> {
    pub(crate) const fn new(
        kind: ObjectKind,
        label: &'a str,
        description: &'a str,
        value_kind: Option<SettingValueKind>,
        has_children: bool,
    ) -> Self {
        Self {
            kind,
            label,
            description,
            value_kind,
            value: None,
            module_bind: None,
            has_children,
        }
    }

    pub(crate) const fn with_value(mut self, value: Option<SettingValue>) -> Self {
        self.value = value;
        self
    }

    pub(crate) const fn with_module_bind(mut self, bind: Option<ModuleBind>) -> Self {
        self.module_bind = bind;
        self
    }
}
