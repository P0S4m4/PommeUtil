use winit::keyboard::KeyCode;

use super::{Module, ModuleHooks};
use crate::app::input::InputKey;
use crate::renderer::pipelines::lightmap::LightmapInfo;
use crate::hck::settings::SettingsStore;

mod fullbright;

//
// HOOKS:
//
pub type LightmapHook = fn(&mut LightmapInfo, &SettingsStore);

pub const MODULES: &[Module] = &[Module {
    id: fullbright::ID,
    name: fullbright::NAME,
    desc: fullbright::DESC,
    default_bind: Some(InputKey::Keyboard(KeyCode::F6)),
    settings: fullbright::SETTINGS,
    hooks: ModuleHooks {
        lightmap: Some(fullbright::on_lightmap),
    },
}];
