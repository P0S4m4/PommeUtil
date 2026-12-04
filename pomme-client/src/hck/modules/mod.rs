//! Compile-time module identities and their static object-tree definitions.
//!
//! Runtime module state and module hooks are added by the module-system phase.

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
///
/// Add variants here as modules are brought into the new registry. A module's
/// identity is not its display name or its current position in a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModuleId {
    FullBright,
}

/// Identity of one setting node within a module's setting tree.
///
/// IDs are scoped to their immediate parent. A full setting identity is the
/// module ID plus the sequence of `SettingId`s in its `ObjectPath`. This lets
/// sibling groups reuse local numeric IDs without making full paths ambiguous.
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

/// The broad kind of value represented by a setting node.
///
/// A setting node may have both a value and children. For example, a compound
/// setting can expose a value on its own and still contain nested options.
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
/// `value_kind == None` means the node is a namespace/group with no value of
/// its own. `children` may be non-empty whether or not the node has a value,
/// so nested settings are supported at arbitrary depth.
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

/// Static information needed to expose a compiled-in module as an object.
#[derive(Debug, Clone, Copy)]
pub struct ModuleDefinition {
    pub id: ModuleId,
    pub category: ModuleCategory,
    pub name: &'static str,
    pub description: &'static str,
    pub settings: &'static [SettingDefinition],
}

impl ModuleDefinition {
    pub const fn new(
        id: ModuleId,
        category: ModuleCategory,
        name: &'static str,
        description: &'static str,
        settings: &'static [SettingDefinition],
    ) -> Self {
        Self {
            id,
            category,
            name,
            description,
            settings,
        }
    }
}

/// The compile-time module catalog used by the initial object tree.
///
/// Runtime state, enabled flags, binds, and module-specific hooks are not part
/// of this phase. They will be joined to these stable identities later.
pub const MODULES: &[ModuleDefinition] = &[ModuleDefinition::new(
    ModuleId::FullBright,
    ModuleCategory::Render,
    "FullBright",
    "Removes darkness from the world lightmap.",
    &[],
)];

pub fn definition(id: ModuleId) -> Option<&'static ModuleDefinition> {
    MODULES.iter().find(|module| module.id == id)
}
