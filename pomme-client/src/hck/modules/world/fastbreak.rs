use crate::hck::modules::{
    Module,
    ModuleHooks,
    ModuleId,
    SettingId,
};
use crate::hck::settings::{
    SettingKind,
    SettingSpec,
    ValueRange,
};
use crate::player::interaction::DESTROY_COOLDOWN;

pub const ID: ModuleId = ModuleId::FastBreak;
pub const NAME: &str = "FastBreak";
pub const DESC: &str = "Reduces the delay between instant block breaks.";

const CREATIVE_SPEED_SETTINGS: &[SettingSpec] = &[
    SettingSpec {
        id: SettingId::WorldFastBreakInCreativeSpeed,
        name: "Delay",
        desc: "Cooldown after an instant creative block break, in ticks.",
        value: Some(SettingKind::Integer {
            default: 0,
            bounds: Some(ValueRange::from_static(
                0,
                DESTROY_COOLDOWN as i64,
            )),
        }),
        children: &[],
        visible_when: None,
        enabled_when: None,
        binding_overrides: &[],
    },
];

pub const SETTINGS: &[SettingSpec] = &[
    SettingSpec {
        id: SettingId::WorldFastBreakInCreative,
        name: "inCreative",
        desc: "Enable FastBreak while in creative mode.",
        value: Some(SettingKind::Bool {
            default: false,
        }),
        children: CREATIVE_SPEED_SETTINGS,
        visible_when: None,
        enabled_when: None,
        binding_overrides: &[],
    },
    SettingSpec {
        id: SettingId::WorldFastBreakInSurvival,
        name: "inSurvival",
        desc: "Enable FastBreak while in survival mode.",
        value: Some(SettingKind::Bool {
            default: false,
        }),
        children: &[],
        visible_when: None,
        enabled_when: None,
        binding_overrides: &[],
    },
];

pub const MODULES: &[Module] = &[
    Module {
        id: ID,
        name: NAME,
        desc: DESC,
        default_bind: None,
        settings: SETTINGS,
        hooks: ModuleHooks {
            lightmap: None,
        },
        binding_overrides: &[],
    },
];
