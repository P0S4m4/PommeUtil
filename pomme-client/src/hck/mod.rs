use std::collections::HashSet;

use winit::event::ElementState;
use winit::keyboard::KeyCode;

use crate::app::input::InputKey;
use crate::renderer::pipelines::lightmap::LightmapInfo;

pub mod modules;

use modules::ModuleId;

#[derive(Default)]
pub struct ModuleManager {
    enabled: HashSet<ModuleId>,
}

impl ModuleManager {
    pub fn is_enabled(&self, id: ModuleId) -> bool {
        self.enabled.contains(&id)
    }

    pub fn set_enabled(&mut self, id: ModuleId, enabled: bool) {
        if modules::find(id).is_none() {
            return;
        }

        if enabled {
            self.enabled.insert(id);
        } else {
            self.enabled.remove(&id);
        }
    }

    pub fn toggle(&mut self, id: ModuleId) -> bool {
        let enabled = !self.is_enabled(id);

        self.set_enabled(id, enabled);

        enabled
    }

    /// Executes the lightmap hooks of all enabled modules.
    pub fn apply_lightmap_hooks(&self, info: &mut LightmapInfo) {
        for module in modules::iter() {
            if !self.is_enabled(module.id) {
                continue;
            }

            if let Some(hook) = module.hooks.lightmap {
                hook(info);
            }
        }
    }

    /// Handles a keyboard event against registered module default binds.
    ///
    /// Returns `true` when a module owns this key, meaning the event
    /// should not be forwarded to Pomme's normal input handling.
    ///
    /// A module is toggled only on the initial key press, never on
    /// release or keyboard repeat.
    pub fn handle_keyboard_event(
        &mut self,
        key: KeyCode,
        state: ElementState,
        repeat: bool,
    ) -> bool {
        let module_id = modules::iter()
            .find(|module| module.default_bind == Some(InputKey::Keyboard(key)))
            .map(|module| module.id);

        let Some(module_id) = module_id else {
            return false;
        };

        if state.is_pressed() && !repeat {
            self.toggle(module_id);
        }

        true
    }
}
