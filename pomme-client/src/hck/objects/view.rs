//! Read-only presentation metadata produced from a resolved object.

use crate::hck::modules::SettingValueKind;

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
/// The view borrows labels from the authoritative object or static schema. It
/// does not own or duplicate domain data.
#[derive(Debug, Clone, Copy)]
pub struct ObjectView<'a> {
    pub kind: ObjectKind,
    pub label: &'a str,
    pub description: &'a str,
    pub value_kind: Option<SettingValueKind>,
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
            has_children,
        }
    }
}
