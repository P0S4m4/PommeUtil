use winit::keyboard::KeyCode;

use super::{Module, ModuleHooks};
use crate::app::input::InputKey;
use crate::renderer::pipelines::lightmap::LightmapInfo;

mod fullbright;

//
// HOOKS:
//
pub type LightmapHook = fn(&mut LightmapInfo);

pub const MODULES: &[Module] = &[Module {
    id: fullbright::ID,
    name: fullbright::NAME,
    desc: fullbright::DESC,

    default_bind: None,

    hooks: ModuleHooks {
        lightmap: Some(fullbright::on_lightmap),
    },
}];
