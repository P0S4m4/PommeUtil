use super::settings::SettingSpec;
use crate::app::input::InputKey;
use crate::hck::bindings::ObjectBindingOverride;

pub(crate) mod combat;
pub(crate) mod exploit;
pub(crate) mod fun;
pub(crate) mod misc;
pub(crate) mod movement;
pub(crate) mod player;
pub(crate) mod render;
pub(crate) mod world;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModuleBind {
    pub key: InputKey,
    pub is_toggle: bool,
}

impl ModuleBind {
    /// Activate/deactivate on each initial key press.
    pub const fn toggle(key: InputKey) -> Self {
        Self {
            key,
            is_toggle: true,
        }
    }

    /// Enable while the key is held, disable on release.
    pub const fn hold(key: InputKey) -> Self {
        Self {
            key,
            is_toggle: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModuleGroupId {
    Combat,
    Exploit,
    Fun,
    Misc,
    Movement,
    Player,
    Render,
    World,
}
impl ModuleGroupId {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Combat => "Combat",
            Self::Exploit => "Exploit",
            Self::Fun => "Fun",
            Self::Misc => "Misc",
            Self::Movement => "Movement",
            Self::Player => "Player",
            Self::Render => "Render",
            Self::World => "World",
        }
    }
}

pub struct ModuleGroup {
    pub id: ModuleGroupId,
    pub modules: &'static [Module],
    pub binding_overrides: &'static [ObjectBindingOverride],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModuleId {
    // RENDER
    FullBright,
    Zoom,

    // WORLD
    FastBreak,
}
impl ModuleId {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::FullBright => "render.fullbright",
            Self::Zoom => "render.zoom",
            Self::FastBreak => "world.fastbreak",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingId {
    RenderFullBrightStrength,

    WorldFastBreakInCreative,
    WorldFastBreakInCreativeDelay,
    WorldFastBreakInSurvival,
}

#[derive(Clone, Copy)]
pub struct ModuleHooks {
    pub lightmap: Option<render::LightmapHook>,
}

pub struct Module {
    pub id: ModuleId,
    pub name: &'static str,
    pub desc: &'static str,
    pub default_bind: Option<ModuleBind>,
    pub settings: &'static [SettingSpec],
    pub hooks: ModuleHooks,

    // HCK object binding overrides.
    pub binding_overrides: &'static [ObjectBindingOverride],
}

pub const GROUPS: &[ModuleGroup] = &[
    ModuleGroup {
        id: ModuleGroupId::Combat,
        modules: combat::MODULES,
        binding_overrides: &[],
    },
    ModuleGroup {
        id: ModuleGroupId::Exploit,
        modules: exploit::MODULES,
        binding_overrides: &[],
    },
    ModuleGroup {
        id: ModuleGroupId::Fun,
        modules: fun::MODULES,
        binding_overrides: &[],
    },
    ModuleGroup {
        id: ModuleGroupId::Misc,
        modules: movement::MODULES,
        binding_overrides: &[],
    },
    ModuleGroup {
        id: ModuleGroupId::Movement,
        modules: movement::MODULES,
        binding_overrides: &[],
    },
    ModuleGroup {
        id: ModuleGroupId::Player,
        modules: player::MODULES,
        binding_overrides: &[],
    },
    ModuleGroup {
        id: ModuleGroupId::Render,
        modules: render::MODULES,
        binding_overrides: &[],
    },
    ModuleGroup {
        id: ModuleGroupId::World,
        modules: world::MODULES,
        binding_overrides: &[],
    },
];

// TODO: own iter for each module group?
pub fn iter() -> impl Iterator<Item = &'static Module> {
    GROUPS.iter().flat_map(|group| group.modules.iter())
}
pub fn find(id: ModuleId) -> Option<&'static Module> {
    iter().find(|module| module.id == id)
}
