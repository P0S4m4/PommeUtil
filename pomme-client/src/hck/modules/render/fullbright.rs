use crate::hck::modules::{Module, ModuleHooks, ModuleId, SettingId};
use crate::hck::settings::{SettingKind, SettingSpec, SettingsStore, ValueRange};
use crate::renderer::pipelines::lightmap::LightmapInfo;

pub const ID: ModuleId = ModuleId::FullBright;
pub const NAME: &'static str = "FullBright";
pub const DESC: &'static str = "Removes darkness from the world lightmap.";

pub const MODULE: Module = Module {
    id: ID,
    name: NAME,
    desc: DESC,
    default_bind: None,
    settings: SETTINGS,
    hooks: ModuleHooks {
        lightmap: Some(on_lightmap),
    },
    binding_overrides: &[],
};

pub const SETTINGS: &[SettingSpec] = &[SettingSpec {
    id: SettingId::RenderFullBrightStrength,
    name: "Strength",
    desc: "Intensity of the night-vision light contribution.",
    value: Some(SettingKind::Float {
        default: 1.0,
        bounds: Some(ValueRange::from_static(0.0, 1.0)),
    }),
    children: &[],
    visible_when: None,
    enabled_when: None,
    binding_overrides: &[],
}];

pub(super) fn on_lightmap(info: &mut LightmapInfo, settings: &SettingsStore) {
    if let Some(strength) = settings.get_float(SettingId::RenderFullBrightStrength) {
        info.night_vision_color[3] = strength;
    }
}
