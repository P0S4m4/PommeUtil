use winit::keyboard::KeyCode;

use super::super::{Bind as ModuleBind, State as ModuleState};
use super::Module;
use crate::app::input::InputKey;
use crate::hck::setting::BoundedSetting;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Leaf {
    Obj,
    Settings(LeafSettings),
}
pub struct Settings {
    multiplier: BoundedSetting<f32>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LeafSettings {
    Multiplier,
}

pub fn new() -> Module<Settings> {
    Module::new(
        ModuleState::new(
            true,
            Some(ModuleBind::toggle(InputKey::Keyboard(KeyCode::F6))),
        ),
        Settings {
            multiplier: BoundedSetting::new(1.0, 0.0..=1.0),
        },
    )
}
