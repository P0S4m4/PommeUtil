use std::collections::HashMap;

use winit::event::ElementState;
use winit::keyboard::KeyCode;

use crate::app::input::InputKey;
use crate::renderer::pipelines::lightmap::LightmapInfo;

pub(crate) mod bindings;
pub mod modules;
pub mod objects;
pub(crate) mod settings;
pub mod ui;

use modules::ModuleId;
use settings::{SettingError, SettingValue, SettingsStore};

/// Mutable state of one registered module.
pub struct ModuleState {
    enabled: bool,
    bind: Option<modules::ModuleBind>,
    settings: SettingsStore,
}

impl ModuleState {
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn bind(&self) -> Option<&modules::ModuleBind> {
        self.bind.as_ref()
    }

    pub fn settings(&self) -> &SettingsStore {
        &self.settings
    }

    pub fn settings_mut(&mut self) -> &mut SettingsStore {
        &mut self.settings
    }
}

/// Errors encountered while constructing the static module registry.
#[derive(Debug)]
pub enum ModuleInitError {
    DuplicateModule(ModuleId),
    InvalidSettings(SettingError),
    //InvalidSettings(()),
}

/// Owns all runtime module states.
pub struct ModuleManager {
    states: HashMap<ModuleId, ModuleState>,

    /// Modules activated by hold-style keyboard bindings.
    held_modules: HashMap<KeyCode, ModuleId>,
}

impl ModuleManager {
    /// Initializes all registered modules and their default settings.
    pub fn try_new() -> Result<Self, ModuleInitError> {
        let mut states = HashMap::with_capacity(modules::iter().count());

        for module in modules::iter() {
            if states.contains_key(&module.id) {
                return Err(ModuleInitError::DuplicateModule(module.id));
            }

            let settings = SettingsStore::from_specs(module.settings)
                .map_err(ModuleInitError::InvalidSettings)?;

            states.insert(
                module.id,
                ModuleState {
                    enabled: false,
                    bind: module.default_bind.clone(),
                    settings,
                },
            );
        }

        Ok(Self {
            states,
            held_modules: HashMap::new(),
        })
    }

    pub fn state(&self, id: ModuleId) -> Option<&ModuleState> {
        self.states.get(&id)
    }

    pub fn state_mut(&mut self, id: ModuleId) -> Option<&mut ModuleState> {
        self.states.get_mut(&id)
    }

    pub fn is_enabled(&self, id: ModuleId) -> bool {
        self.states.get(&id).is_some_and(ModuleState::is_enabled)
    }

    pub fn set_enabled(&mut self, id: ModuleId, enabled: bool) {
        if let Some(state) = self.states.get_mut(&id) {
            state.enabled = enabled;
        }
    }

    /// Toggles a module and returns its new state.
    ///
    /// Returns false if the module is not registered.
    pub fn toggle(&mut self, id: ModuleId) -> bool {
        let Some(state) = self.states.get_mut(&id) else {
            return false;
        };

        state.enabled = !state.enabled;
        state.enabled
    }

    /// Changes the runtime key binding.
    pub fn set_bind(&mut self, id: ModuleId, bind: Option<modules::ModuleBind>) -> bool {
        let Some(state) = self.states.get_mut(&id) else {
            return false;
        };

        state.bind = bind;
        true
    }

    pub fn settings(&self, id: ModuleId) -> Option<&SettingsStore> {
        self.states.get(&id).map(|state| &state.settings)
    }

    pub fn settings_mut(&mut self, id: ModuleId) -> Option<&mut SettingsStore> {
        self.states.get_mut(&id).map(|state| &mut state.settings)
    }

    /// Changes a setting belonging to a particular module.
    pub fn set_setting(
        &mut self,
        module: ModuleId,
        setting: modules::SettingId,
        value: SettingValue,
    ) -> Result<(), SettingError> {
        let store = self
            .settings_mut(module)
            .ok_or(SettingError::UnknownSetting(setting))?;

        store.set(setting, value)
    }

    /// Executes the lightmap hooks of all enabled modules.
    pub fn apply_lightmap_hooks(&self, info: &mut LightmapInfo) {
        for module in modules::iter() {
            let Some(state) = self.states.get(&module.id) else {
                continue;
            };

            if !state.enabled {
                continue;
            }

            if let Some(hook) = module.hooks.lightmap {
                hook(info, &state.settings);
            }
        }
    }

    /// Handles keyboard events against the modules' current bindings.
    ///
    /// Returns true if a registered module owns this key.
    /// Only the initial press toggles the module.
    pub fn handle_keyboard_event(
        &mut self,
        key: KeyCode,
        event_state: ElementState,
        repeat: bool,
    ) -> bool {
        // Always handle tracked releases before looking at current bindings.
        if !event_state.is_pressed() {
            if let Some(module_id) = self.held_modules.remove(&key) {
                self.set_enabled(module_id, false);
                return true;
            }

            return false;
        }

        let Some((module_id, bind)) = modules::iter().find_map(|module| {
            let state = self.states.get(&module.id)?;
            let bind = state.bind.as_ref()?;

            (bind.key == InputKey::Keyboard(key)).then_some((module.id, *bind))
        }) else {
            return false;
        };

        // Consume repeated presses, but don't retrigger the action.
        if repeat {
            return true;
        }

        if bind.is_toggle {
            self.toggle(module_id);
        } else {
            self.set_enabled(module_id, true);
            self.held_modules.insert(key, module_id);
        }

        true
    }

    /// Disables every module currently activated through a held key.
    pub fn release_all_holds(&mut self) {
        let held = std::mem::take(&mut self.held_modules);

        for module_id in held.into_values() {
            self.set_enabled(module_id, false);
        }
    }
}

impl Default for ModuleManager {
    fn default() -> Self {
        Self::try_new().expect("Invalid static module registry")
    }
}
