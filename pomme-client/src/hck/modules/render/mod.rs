use winit::keyboard::KeyCode;

use super::{Module, ModuleHooks};
use crate::app::input::InputKey;
use crate::hck::settings::SettingsStore;
use crate::renderer::pipelines::lightmap::LightmapInfo;

pub(crate) mod fullbright;
pub(crate) mod zoom;

//
// HOOKS:
//
pub type LightmapHook = fn(&mut LightmapInfo, &SettingsStore);

pub const MODULES: &[Module] = &[
    fullbright::MODULE,
    zoom::MODULE,
];
