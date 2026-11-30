use std::collections::HashMap;

use winit::event::ElementState;
use winit::keyboard::KeyCode;

use crate::app::input::InputKey;
use crate::renderer::pipelines::lightmap::LightmapInfo;

pub mod modules;
pub mod objects;
pub(crate) mod settings;
pub mod ui;
pub(crate) mod bindings;

use modules::ModuleId;
use settings::{SettingError, SettingValue, SettingsStore};

/// Mutable state of one registered module.
pub struct ModuleState {
    enabled: bool,
    bind: Option<InputKey>,
    settings: SettingsStore,
}

impl ModuleState {
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn bind(&self) -> Option<&InputKey> {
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

        Ok(Self { states })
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
    pub fn set_bind(&mut self, id: ModuleId, bind: Option<InputKey>) -> bool {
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
        state: ElementState,
        repeat: bool,
    ) -> bool {
        // Resolve the binding before mutating the manager.
        let module_id = modules::iter().find_map(|module| {
            let module_state = self.states.get(&module.id)?;

            let matches = module_state.bind.as_ref() == Some(&InputKey::Keyboard(key));

            matches.then_some(module.id)
        });

        let Some(module_id) = module_id else {
            return false;
        };

        if state.is_pressed() && !repeat {
            self.toggle(module_id);
        }

        true
    }
}

impl Default for ModuleManager {
    fn default() -> Self {
        Self::try_new().expect("Invalid static module registry")
    }
}
