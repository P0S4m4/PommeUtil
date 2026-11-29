
use winit::keyboard::KeyCode;

use crate::hck::{
    ModuleManager,
    modules::SettingId,
    objects::{ObjectId, ObjectResolver},
    settings::SettingValue,
};

/// State of the HCK interface.
pub struct HckUiState {
    open: bool,
    pub(super) navigation: NavigationState,

    message: String,
}

impl Default for HckUiState {
    fn default() -> Self {
        Self {
            open: false,
            navigation: NavigationState::default(),
            message: "Test".to_owned(),
        }
    }
}

impl HckUiState {
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Opens or closes the interface.
    pub fn set_open(&mut self, open: bool, manager: &ModuleManager) {
        self.open = open;

        if open {
            self.navigation.reconcile(manager);
        }
    }

    /// Processes a pressed keyboard key.
    ///
    /// Returns true when the interface was closed.
    ///
    /// Navigation keys support OS key repeat. Actions such as
    /// toggling and activation only execute on the initial press.
    pub fn handle_key(
        &mut self,
        key: KeyCode,
        repeat: bool,
        manager: &mut ModuleManager,
    ) -> bool {
        if !self.open {
            return false;
        }

        match key {
            KeyCode::Escape if !repeat => {
                self.open = false;
                return true;
            }

            KeyCode::KeyJ | KeyCode::ArrowDown => {
                self.navigation.move_selection(1, manager);
            }

            KeyCode::KeyK | KeyCode::ArrowUp => {
                self.navigation.move_selection(-1, manager);
            }

            KeyCode::KeyH | KeyCode::ArrowLeft | KeyCode::Backspace
                if !repeat =>
            {
                self.navigation.go_parent(manager);
            }

            KeyCode::KeyL
            | KeyCode::ArrowRight
            | KeyCode::Enter
            | KeyCode::NumpadEnter
                if !repeat =>
            {
                self.navigation.activate(manager);
            }

            KeyCode::Space if !repeat => {
                self.navigation.toggle_selected(manager);
            }

            _ => {}
        }

        self.navigation.reconcile(manager);

        false
    }
}

/// Navigation state for one object tree.
pub(super) struct NavigationState {
    /// Open namespace path, beginning with ModulesRoot.
    pub(super) path: Vec<ObjectId>,

    /// Selected direct child of the current namespace.
    pub(super) selected: Option<ObjectId>,

    /// First visible row in the current namespace.
    pub(super) scroll: usize,
}

impl Default for NavigationState {
    fn default() -> Self {
        Self {
            path: vec![ObjectId::ModulesRoot],
            selected: None,
            scroll: 0,
        }
    }
}

impl NavigationState {
    pub(super) fn current(&self) -> ObjectId {
        self.path
            .last()
            .copied()
            .unwrap_or(ObjectId::ModulesRoot)
    }

    pub(super) fn children(
        &self,
        manager: &ModuleManager,
    ) -> Vec<ObjectId> {
        ObjectResolver
            .children(manager, self.current())
            .unwrap_or_default()
    }

    /// Repairs the current selection and path after the object tree changes.
    ///
    /// This is important for conditional settings: the currently open
    /// namespace might become hidden when a parent setting changes.
    pub(super) fn reconcile(&mut self, manager: &ModuleManager) {
        if self.path.is_empty() {
            self.path.push(ObjectId::ModulesRoot);
        }

        while self.path.len() > 1 {
            let current = self.current();

            if ObjectResolver.resolve(manager, current).is_ok() {
                break;
            }

            self.path.pop();
            self.scroll = 0;
        }

        let children = self.children(manager);

        if !self.selected.is_some_and(|id| children.contains(&id)) {
            self.selected = children.first().copied();
            self.scroll = 0;
        }
    }

    pub fn move_selection(
        &mut self,
        direction: i32,
        manager: &ModuleManager,
    ) {
        self.reconcile(manager);

        let children = self.children(manager);

        if children.is_empty() {
            self.selected = None;
            self.scroll = 0;
            return;
        }

        let current = self
            .selected
            .and_then(|id| children.iter().position(|child| *child == id))
            .unwrap_or(0);

        let next = if direction < 0 {
            current.saturating_sub(1)
        } else {
            (current + 1).min(children.len() - 1)
        };

        self.selected = Some(children[next]);
    }

    /// Enters an object or selects a single-choice entry.
    pub fn activate(&mut self, manager: &mut ModuleManager) {
        self.reconcile(manager);

        let Some(selected) = self.selected else {
            return;
        };

        let Ok(view) = ObjectResolver.resolve(manager, selected) else {
            return;
        };

        // Single-choice enum values are selected with Enter.
        if view.selectable {
            if let ObjectId::Choice {
                module,
                setting,
                choice,
            } = selected
            {
                let _ = manager.set_setting(
                    module,
                    setting,
                    SettingValue::Choice(choice),
                );
            }

            return;
        }

        // Otherwise enter the selected namespace.
        if view.has_children {
            self.path.push(selected);
            self.selected = None;
            self.scroll = 0;
            self.reconcile(manager);
        }
    }

    /// Goes to the containing namespace.
    pub fn go_parent(&mut self, manager: &ModuleManager) {
        if self.path.len() <= 1 {
            return;
        }

        let child = self.path.pop().unwrap();

        // Keep the namespace we just left selected in its parent.
        self.selected = Some(child);
        self.scroll = 0;

        self.reconcile(manager);
    }

    /// Toggles modules, boolean settings and multi-choice entries.
    pub fn toggle_selected(&mut self, manager: &mut ModuleManager) {
        self.reconcile(manager);

        let Some(selected) = self.selected else {
            return;
        };

        let Ok(view) = ObjectResolver.resolve(manager, selected) else {
            return;
        };

        if !view.toggleable {
            return;
        }

        match selected {
            ObjectId::Module(module) => {
                manager.toggle(module);
            }

            ObjectId::Setting {
                module,
                setting,
            } => {
                let current = manager
                    .settings(module)
                    .and_then(|store| store.get(setting))
                    .and_then(|value| match value {
                        SettingValue::Bool(value) => Some(*value),
                        _ => None,
                    });

                if let Some(current) = current {
                    let _ = manager.set_setting(
                        module,
                        setting,
                        SettingValue::Bool(!current),
                    );
                }
            }

            ObjectId::Choice {
                module,
                setting,
                choice,
            } => {
                let current = manager
                    .settings(module)
                    .and_then(|store| store.get(setting))
                    .and_then(|value| match value {
                        SettingValue::ChoiceList(values) => {
                            Some(values.clone())
                        }
                        _ => None,
                    });

                if let Some(mut values) = current {
                    if values.contains(&choice) {
                        values.retain(|value| *value != choice);
                    } else {
                        values.push(choice);
                    }

                    let _ = manager.set_setting(
                        module,
                        setting,
                        SettingValue::ChoiceList(values),
                    );
                }
            }

            _ => {}
        }
    }

    /// Calculates the visible row range and keeps selection in view.
    pub(super) fn visible_range(
        &mut self,
        item_count: usize,
        selected_index: usize,
        visible_rows: usize,
    ) -> std::ops::Range<usize> {
        let visible_rows = visible_rows.max(1);
        let max_scroll = item_count.saturating_sub(visible_rows);

        self.scroll = self.scroll.min(max_scroll);

        if selected_index < self.scroll {
            self.scroll = selected_index;
        } else if selected_index >= self.scroll + visible_rows {
            self.scroll = selected_index + 1 - visible_rows;
        }

        self.scroll = self.scroll.min(max_scroll);

        self.scroll..(self.scroll + visible_rows).min(item_count)
    }
}

impl HckUiState {
    pub fn message(&self) -> &str {
        &self.message
    }

    pub fn set_message(&mut self, message: impl Into<String>) {
        self.message = message.into();
    }

    pub fn clear_message(&mut self) {
        self.message.clear();
    }
}
