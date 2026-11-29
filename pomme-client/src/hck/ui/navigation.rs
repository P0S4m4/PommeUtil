use winit::keyboard::KeyCode;

use super::keymap::{self, Binding, BindingAction, BindingGroup, BindingTarget};
use super::prompt::PromptState;
use crate::hck::ModuleManager;
use crate::hck::objects::{ObjectId, ObjectOperations, ObjectResolver};
use crate::hck::settings::SettingValue;

/// State of the HCK interface.
pub struct HckUiState {
    open: bool,
    pub(super) navigation: NavigationState,
    message: String,
    /// Nested keybinding groups currently being entered.
    binding_groups: Vec<&'static BindingGroup>,
    /// Actual keys pressed to reach the current binding group.
    binding_sequence: Vec<KeyCode>,
    /// Universal argument currently being constructed.
    universal_argument: Option<keymap::UniversalArgument>,
    /// Completed argument waiting for the next action.
    pending_argument: Option<u32>,
    prompt: Option<PromptState>,
}

impl Default for HckUiState {
    fn default() -> Self {
        Self {
            open: false,
            navigation: NavigationState::default(),
            message: String::new(),
            binding_groups: Vec::new(),
            binding_sequence: Vec::new(),
            universal_argument: None,
            pending_argument: None,
            prompt: None,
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
        } else {
            self.cancel_interaction();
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
        alt: bool,
        shift: bool,
        manager: &mut ModuleManager,
    ) -> bool {
        if !self.open {
            return false;
        }

        // Modifier-only events aren't binding candidates.
        //
        // This fixes "No binding for Alt" when the user presses Alt
        // before entering an Alt+G or Alt+A chord.
        if keymap::is_modifier_key(key) {
            return false;
        }

        // -------------------------------------------------------------
        // Global cancel: Alt+G
        // -------------------------------------------------------------

        if alt && key == keymap::GLOBAL_CANCEL.key && !repeat {
            self.cancel_interaction();
            return false;
        }

        // -------------------------------------------------------------
        // Active prompt
        // -------------------------------------------------------------

        if self.prompt.is_some() {
            // Escape cancels the prompt, but leaves HCK open.
            if key == KeyCode::Escape && !repeat {
                self.prompt = None;
                self.message.clear();
                return false;
            }

            // Alt+Space submits the current value.
            if alt && !shift && key == keymap::PROMPT_SUBMIT.key && !repeat {
                self.submit_prompt(manager);
                return false;
            }

            // Alt+Q erases the previous word.
            if alt && !shift && key == keymap::PROMPT_ERASE_LAST.key && !repeat {
                if let Some(prompt) = &mut self.prompt {
                    prompt.erase_previous_word();
                }
                return false;
            }

            // Other Alt shortcuts do not enter the prompt buffer.
            if !alt {
                if let Some(prompt) = &mut self.prompt {
                    prompt.handle_key(key);
                }
            }

            // A prompt is modal: never pass its keys to navigation or bindings.
            return false;
        }

        // -------------------------------------------------------------
        // Close interface
        // -------------------------------------------------------------

        if key == KeyCode::Escape && !repeat {
            self.cancel_interaction();
            self.open = false;
            return true;
        }

        // -------------------------------------------------------------
        // Universal argument: Alt+A / Alt+Shift+A
        // -------------------------------------------------------------

        if alt && key == KeyCode::KeyA && !repeat {
            self.start_universal_argument(shift);
            return false;
        }

        // -------------------------------------------------------------
        // Universal argument numeric input
        // -------------------------------------------------------------

        if self.universal_argument.is_some() {
            // Do not let key-repeat events turn the digit key into a command.
            if repeat {
                return false;
            }

            // Alt+A was already handled above. Other Alt chords are ignored
            // while an argument is being entered.
            if alt {
                return false;
            }

            let awaiting_digit = self
                .universal_argument
                .as_ref()
                .is_some_and(keymap::UniversalArgument::awaiting_digit);

            if awaiting_digit {
                if let Some(digit) = keymap::universal_digit(key) {
                    let result = self.universal_argument.as_mut().unwrap().push_digit(digit);

                    if result.is_err() {
                        self.universal_argument = None;
                        self.pending_argument = None;
                        self.message = "Invalid universal argument".to_owned();
                    }

                    return false;
                }
            }

            // The argument is complete. Process this same key as the command.
            if !self.finish_universal_argument() {
                return false;
            }
        }

        // -------------------------------------------------------------
        // Active nested binding group
        // -------------------------------------------------------------

        if let Some(group) = self.binding_group() {
            if repeat {
                return false;
            }

            let binding = group.bindings.iter().find(|binding| binding.key == key);

            match binding {
                Some(binding) => {
                    if !self.binding_available(binding, manager) {
                        self.binding_groups.clear();
                        self.binding_sequence.clear();

                        self.message = "Binding unavailable for this object".to_owned();

                        return false;
                    }

                    match binding.target {
                        BindingTarget::Group(child) => {
                            self.binding_sequence.push(key);
                            self.binding_groups.push(child);

                            self.message.clear();
                        }

                        BindingTarget::Action(action) => {
                            self.binding_groups.clear();
                            self.binding_sequence.clear();

                            self.execute_binding_action(action, manager);
                        }
                    }
                }

                None => {
                    self.binding_groups.clear();
                    self.binding_sequence.clear();

                    self.pending_argument = None;
                    self.message = format!("No binding for {}", keymap::key_label(key),);
                }
            }

            self.navigation.reconcile(manager);
            return false;
        }

        // -------------------------------------------------------------
        // Normal mode
        // -------------------------------------------------------------

        let argument = self.pending_argument.unwrap_or(1);

        match key {
            // IJKL:
            // I = Up
            // J = Parent
            // K = Down
            // L = Enter
            KeyCode::KeyI | KeyCode::ArrowUp => {
                self.pending_argument = None;

                self.navigation.move_selection_by(-1, argument, manager);
            }

            KeyCode::KeyK | KeyCode::ArrowDown => {
                self.pending_argument = None;

                self.navigation.move_selection_by(1, argument, manager);
            }

            KeyCode::KeyJ | KeyCode::ArrowLeft if !repeat => {
                self.pending_argument = None;

                for _ in 0..argument.min(self.navigation.path.len() as u32) {
                    self.navigation.go_parent(manager);
                }
            }

            KeyCode::KeyL | KeyCode::ArrowRight | KeyCode::Enter | KeyCode::NumpadEnter
                if !repeat =>
            {
                self.pending_argument = None;

                let selected = self.navigation.selected;

                // Entering an object is performed once. A numeric
                // prefix is reserved for the command execution layer
                // when we introduce typed commands.
                self.navigation.activate(manager);

                match selected {
                    Some(ObjectId::AccountsRoot) => {
                        self.message = "Alt Manager is not implemented yet".to_owned();
                    }

                    Some(ObjectId::ServersRoot) => {
                        self.message = "Server manager is not implemented yet".to_owned();
                    }

                    _ => {}
                }
            }

            // Space enters the root's local binding group.
            KeyCode::Space if !repeat => {
                if let Some(binding) = keymap::NORMAL_BINDINGS
                    .iter()
                    .find(|binding| binding.key == KeyCode::Space)
                {
                    self.activate_binding(binding.key, binding.target, manager);
                }
            }

            _ => {}
        }

        self.navigation.reconcile(manager);

        false
    }

    pub(super) fn binding_group(&self) -> Option<&'static BindingGroup> {
        self.binding_groups.last().copied()
    }

    /// Returns the bindings relevant to the current selection.
    ///
    /// Actions that cannot currently operate on the selected object
    /// are omitted from the suggestions.
    pub(super) fn binding_hints(&self, manager: &ModuleManager) -> Vec<&'static Binding> {
        let bindings = if let Some(group) = self.binding_group() {
            group.bindings
        } else if self.universal_argument.is_some() {
            // Universal argument mode exposes the root binding group.
            keymap::ROOT_GROUP.bindings
        } else {
            return Vec::new();
        };

        bindings
            .iter()
            .filter(|binding| self.binding_available(binding, manager))
            .collect()
    }

    fn activate_binding(
        &mut self,
        key: KeyCode,
        target: BindingTarget,
        manager: &mut ModuleManager,
    ) {
        match target {
            BindingTarget::Group(group) => {
                self.binding_sequence.push(key);
                self.binding_groups.push(group);
                self.message.clear();
            }

            BindingTarget::Action(action) => {
                self.binding_groups.clear();
                self.binding_sequence.clear();

                self.execute_binding_action(action, manager);
            }
        }
    }

    fn execute_binding_action(&mut self, action: BindingAction, manager: &mut ModuleManager) {
        match action {
            BindingAction::ToggleSelected => {
                let selected = self.navigation.selected;

                let repetitions = self.pending_argument.take().unwrap_or(1);

                // Toggling the same Boolean/object repeatedly is equivalent
                // to one toggle for odd counts and no change for even counts.
                if repetitions % 2 == 1 {
                    self.navigation.toggle_selected(manager);
                }

                if let Some(ObjectId::Module(module)) = selected {
                    let module_name = crate::hck::modules::find(module)
                        .map(|module| module.name)
                        .unwrap_or("Module");

                    let status = if repetitions % 2 == 0 {
                        "unchanged"
                    } else if manager.is_enabled(module) {
                        "enabled"
                    } else {
                        "disabled"
                    };

                    self.message = format!("{module_name} {status}");
                } else {
                    self.message = if repetitions % 2 == 0 {
                        "No change (even argument)".to_owned()
                    } else {
                        "Value toggled".to_owned()
                    };
                }
            }

            BindingAction::EditSelected => {
                self.pending_argument = None;

                let Some(target) = self.navigation.selected else {
                    self.message = "Nothing selected".to_owned();
                    return;
                };

                match PromptState::open(manager, target) {
                    Ok(prompt) => {
                        self.prompt = Some(prompt);
                        self.message.clear();
                    }

                    Err(error) => {
                        self.message = error.message().to_owned();
                    }
                }
            }
        }
    }

    /// Returns the content of the bottom message/input row.
    ///
    /// Temporary interaction state takes priority over ordinary messages.
    pub fn message_line(&self) -> String {
        if let Some(prompt) = &self.prompt {
            return prompt.display_line();
        }

        let mut line = self
            .binding_sequence
            .iter()
            .map(|key| keymap::key_label(*key))
            .collect::<Vec<_>>()
            .join(" ");

        if let Some(argument) = &self.universal_argument {
            if !line.is_empty() {
                line.push(' ');
            }

            line.push_str(&argument.display());
            return line;
        }

        if let Some(argument) = self.pending_argument {
            if !line.is_empty() {
                line.push_str(&format!(" C-u {argument}"));
            } else {
                line = format!("C-u {argument}");
            }

            return line;
        }

        if !line.is_empty() {
            return line;
        }

        self.message.clone()
    }

fn cancel_interaction(&mut self) {
    self.binding_groups.clear();
    self.binding_sequence.clear();

    self.universal_argument = None;
    self.pending_argument = None;
    self.prompt = None;

    self.message.clear();
}

    fn start_universal_argument(&mut self, shift: bool) {
        if self.universal_argument.is_none() {
            self.pending_argument = None;
            self.universal_argument = Some(keymap::UniversalArgument::default());
        }

        if let Some(argument) = &mut self.universal_argument {
            argument.stack(shift);
        }

        self.message.clear();
    }

    fn finish_universal_argument(&mut self) -> bool {
        let Some(argument) = self.universal_argument.take() else {
            return true;
        };

        match argument.finish() {
            Ok(value) => {
                self.pending_argument = Some(value);
                true
            }

            Err(()) => {
                self.pending_argument = None;
                self.message = "Universal argument overflow".to_owned();
                false
            }
        }
    }

    pub fn handle_text(&mut self, text: &str) {
        if let Some(prompt) = &mut self.prompt {
            prompt.insert_text(text);
        }
    }

    pub fn mode_label(&self) -> &'static str {
        if self.prompt.is_some() {
            "PROMPT"
        } else {
            "NORMAL"
        }
    }

    fn submit_prompt(&mut self, manager: &mut ModuleManager) {
        let Some(mut prompt) = self.prompt.take() else {
            return;
        };

        let value = match prompt.parse_value() {
            Ok(value) => value,
            Err(error) => {
                prompt.set_error(error);
                self.prompt = Some(prompt);
                return;
            }
        };

        let name = prompt.name();

        match ObjectOperations::set_value(manager, prompt.target(), value) {
            Ok(()) => {
                self.message = format!("{name} updated");
                self.navigation.reconcile(manager);
            }

            Err(error) => {
                prompt.set_error(format!("Rejected: {error:?}"));
                self.prompt = Some(prompt);
            }
        }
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
            path: vec![ObjectId::HckRoot],
            selected: None,
            scroll: 0,
        }
    }
}

impl NavigationState {
    pub(super) fn current(&self) -> ObjectId {
        self.path.last().copied().unwrap_or(ObjectId::HckRoot)
    }

    pub(super) fn children(&self, manager: &ModuleManager) -> Vec<ObjectId> {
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

    pub fn move_selection(&mut self, direction: i32, manager: &ModuleManager) {
        self.move_selection_by(direction, 1, manager);
    }

    pub fn move_selection_by(&mut self, direction: i32, amount: u32, manager: &ModuleManager) {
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

        let amount = amount as usize;

        let next = if direction < 0 {
            current.saturating_sub(amount)
        } else {
            current.saturating_add(amount).min(children.len() - 1)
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
                let _ = manager.set_setting(module, setting, SettingValue::Choice(choice));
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

            ObjectId::Setting { module, setting } => {
                let current = manager
                    .settings(module)
                    .and_then(|store| store.get(setting))
                    .and_then(|value| match value {
                        SettingValue::Bool(value) => Some(*value),
                        _ => None,
                    });

                if let Some(current) = current {
                    let _ = manager.set_setting(module, setting, SettingValue::Bool(!current));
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
                        SettingValue::ChoiceList(values) => Some(values.clone()),
                        _ => None,
                    });

                if let Some(mut values) = current {
                    if values.contains(&choice) {
                        values.retain(|value| *value != choice);
                    } else {
                        values.push(choice);
                    }

                    let _ = manager.set_setting(module, setting, SettingValue::ChoiceList(values));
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

impl HckUiState {
    fn binding_available(&self, binding: &Binding, manager: &ModuleManager) -> bool {
        let selected = self
            .navigation
            .selected
            .and_then(|id| ObjectResolver.resolve(manager, id).ok());

        match binding.target {
            BindingTarget::Group(_) => true,

            BindingTarget::Action(BindingAction::ToggleSelected) => {
                selected.is_some_and(|view| view.toggleable)
            }

            BindingTarget::Action(BindingAction::EditSelected) => {
                selected.is_some_and(|view| view.editable)
            }
        }
    }
}
