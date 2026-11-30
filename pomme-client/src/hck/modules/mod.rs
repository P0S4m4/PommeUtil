use super::settings::SettingSpec;
use crate::app::input::InputKey;
use crate::hck::bindings::ObjectBindingOverride;

// TODO: pub?
mod combat;
mod exploit;
mod fun;
mod misc;
mod movement;
mod player;
mod render;
mod world;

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

    // WORLD
    FastBreak,
}
impl ModuleId {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::FullBright => "render.fullbright",
            Self::FastBreak => "world.fastbreak",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingId {
    RenderFullBrightStrength,

    WorldFastBreakInCreative,
    WorldFastBreakInCreativeSpeed,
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
    pub default_bind: Option<InputKey>,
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
