use winit::keyboard::KeyCode;

use super::super::{Module, ModuleBind, ModuleHooks, ModuleId};
use crate::app::input::InputKey;

pub const ID: ModuleId = ModuleId::Zoom;
pub const NAME: &str = "Zoom";
pub const DESC: &str = "Zooms the camera while the bind is held.";

pub(crate) const ZOOM_FACTOR: f32 = 4.0;

pub const MODULE: Module = Module {
    id: ID,
    name: NAME,
    desc: DESC,
    default_bind: Some(ModuleBind::hold(InputKey::Keyboard(KeyCode::KeyZ))),
    settings: &[],
    hooks: ModuleHooks { lightmap: None },
    binding_overrides: &[],
};
