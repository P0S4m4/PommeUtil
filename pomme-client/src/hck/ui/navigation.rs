use winit::keyboard::KeyCode;

use super::keymap;
use super::prompt::{PromptConfig, PromptHint, PromptOpenError, PromptSegment, PromptState, PromptSuggestion};
use crate::hck::ModuleManager;
use crate::hck::bindings::ObjectAction;
use crate::hck::objects::{ObjectId, ObjectKind, ObjectOperations, ObjectResolver, ObjectValue};
use crate::hck::settings::{SettingKind, SettingValue};

/// State of the HCK interface.
pub struct HckUiState {
    open: bool,
    pub(super) navigation: NavigationState,
    message: String,
    /// The object whose bindings are being entered after SPC.
    binding_target: Option<ObjectId>,
    /// Actual keys pressed to reach the current binding group.
    binding_sequence: Vec<KeyCode>,
    /// Universal argument currently being constructed.
    universal_argument: Option<keymap::UniversalArgument>,
    /// Completed argument waiting for the next action.
    pending_argument: Option<u32>,
    prompt: Option<PromptState>,
    /// Last interaction display preserved after Alt+G cancellation.
    cancelled_message: Option<String>,
}

impl Default for HckUiState {
    fn default() -> Self {
        Self {
            open: false,
            navigation: NavigationState::default(),
            message: String::new(),
            binding_target: None,
            binding_sequence: Vec::new(),
            universal_argument: None,
            pending_argument: None,
            prompt: None,
            cancelled_message: None,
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
        self.handle_key_with_text(key, repeat, alt, shift, false, None, manager)
    }
    pub fn handle_key_with_text(
        &mut self,
        key: KeyCode,
        repeat: bool,
        alt: bool,
        shift: bool,
        ctrl: bool,
        text: Option<&str>,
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

        self.cancelled_message = None;

        // -------------------------------------------------------------
        // Global cancel: Alt+G
        // -------------------------------------------------------------

        if alt && key == keymap::GLOBAL_CANCEL.key && !repeat {
            // Second Alt+G: clear the preserved cancellation message.
            if self.cancelled_message.is_some() {
                self.cancel_interaction();
                return false;
            }

            let has_active_interaction = self.prompt.is_some()
                || self.binding_target.is_some()
                || !self.binding_sequence.is_empty()
                || self.universal_argument.is_some()
                || self.pending_argument.is_some();

            if has_active_interaction {
                // Capture exactly what was visible before cancelling.
                let visible_message = self.message_line();

                self.cancel_interaction();

                self.cancelled_message = Some(visible_message);
            } else {
                // Only an ordinary message was visible: flush it immediately.
                self.cancel_interaction();
            }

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

            // Alt+Q: backspace.
            // Alt+Shift+Q: clear the entire input.
            if alt && key == keymap::PROMPT_ERASE_LAST.key && !repeat {
                let prompt = self.prompt.as_mut().unwrap();

                if shift {
                    prompt.clear_input();
                } else {
                    prompt.backspace();
                }

                return false;
            }

            // Shift+/ toggles prompt hints.
            if !alt && shift && key == keymap::PROMPT_SHOW_BINDINGS.key && !repeat {
                self.prompt.as_mut().unwrap().toggle_hints();
                return false;
            }

            let prompt = self.prompt.as_mut().unwrap();

            // Handle physical shortcuts before inserting ordinary text.
            let handled = prompt.handle_key(key, repeat, alt, shift, ctrl);

            if !handled && !alt && !ctrl {
                if let Some(text) = text {
                    prompt.insert_text(text);
                }
            }

            // A prompt is modal: never forward its keys to navigation.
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
        // Active object binding context
        // -------------------------------------------------------------

        if let Some(target) = self.binding_target {
            // Actions must only execute on the initial key press.
            if repeat {
                return false;
            }

            // Clear the prefix before executing the action.
            self.binding_target = None;
            self.binding_sequence.clear();

            // Resolve the object again in case its state changed.
            let view = match ObjectResolver.resolve(manager, target) {
                Ok(view) => view,
                Err(_) => {
                    self.pending_argument = None;
                    self.message = "Object is no longer available".to_owned();
                    return false;
                }
            };

            // Use the exact same effective bindings exposed to the renderer.
            let binding = match ObjectResolver
                .bindings(manager, target)
                .ok()
                .and_then(|bindings| bindings.into_iter().find(|binding| binding.key == key))
            {
                Some(binding) => binding,

                None => {
                    self.pending_argument = None;
                    self.message = format!(
                        "No binding for '{}' on {}",
                        keymap::key_label(key),
                        view.name,
                    );
                    return false;
                }
            };

            self.execute_object_action(target, binding.action, manager);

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

            // SPC enters the selected object's binding context.
            KeyCode::Space if !repeat => {
                if let Some(target) = self.navigation.selected {
                    self.binding_target = Some(target);
                    self.binding_sequence.clear();
                    self.binding_sequence.push(KeyCode::Space);
                    self.message.clear();
                } else {
                    self.message = "Nothing selected".to_owned();
                }
            }

            _ => {}
        }

        self.navigation.reconcile(manager);

        false
    }

    /// Returns the bindings relevant to the current interaction.
    ///
    /// For an object prefix, these are the object's effective bindings.
    /// For universal argument entry, these are global navigation bindings.
    pub(super) fn binding_hints(&self, manager: &ModuleManager) -> Vec<keymap::BindingHint> {
        if let Some(target) = self.binding_target {
            return ObjectResolver
                .bindings(manager, target)
                .unwrap_or_default()
                .into_iter()
                .map(|binding| keymap::BindingHint {
                    key: binding.key,
                    name: binding.name,
                })
                .collect();
        }

        if self.universal_argument.is_some() {
            return keymap::ROOT_BINDING_HINTS.to_vec();
        }

        Vec::new()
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
        self.binding_target = None;
        self.binding_sequence.clear();

        self.universal_argument = None;
        self.pending_argument = None;
        self.prompt = None;

        self.message.clear();
        self.cancelled_message = None;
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

    pub(super) fn prompt_hints(&self) -> Option<Vec<PromptHint>> {
        self.prompt.as_ref().map(PromptState::hints)
    }

    pub(super) fn prompt_segments(&self) -> Option<Vec<PromptSegment>> {
        self.prompt.as_ref().map(PromptState::display_segments)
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

    pub(super) fn cancelled_message(&self) -> Option<&str> {
        self.cancelled_message.as_deref()
    }

    pub(super) fn prompt_suggestions(&self) -> Vec<PromptSuggestion> {
        self.prompt
            .as_ref()
            .map(PromptState::suggestions)
            .unwrap_or_default()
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
            let _ = ObjectOperations::select(manager, selected);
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

        let _ = ObjectOperations::toggle(manager, selected);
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
    pub fn open_prompt(
        &mut self,
        manager: &ModuleManager,
        target: ObjectId,
        config: PromptConfig,
    ) -> Result<(), PromptOpenError> {
        let prompt = PromptState::open(manager, target, config)?;

        self.prompt = Some(prompt);
        self.message.clear();

        Ok(())
    }

    fn execute_object_action(
        &mut self,
        target: ObjectId,
        action: ObjectAction,
        manager: &mut ModuleManager,
    ) {
        let name = ObjectResolver
            .resolve(manager, target)
            .map(|view| view.name)
            .unwrap_or("Object");

        match action {
            ObjectAction::Toggle => {
                let repetitions = self.pending_argument.take().unwrap_or(1);

                if repetitions % 2 == 0 {
                    self.message = "No change (even argument)".to_owned();
                    return;
                }

                match ObjectOperations::toggle(manager, target) {
                    Ok(()) => {
                        let enabled = ObjectResolver.resolve(manager, target).ok().and_then(
                            |view| match view.value {
                                ObjectValue::Bool(value) | ObjectValue::ChoiceSelected(value) => {
                                    Some(value)
                                }
                                _ => None,
                            },
                        );

                        self.message = match enabled {
                            Some(true) => format!("{name} enabled"),
                            Some(false) => format!("{name} disabled"),
                            None => format!("{name} toggled"),
                        };
                    }

                    Err(error) => {
                        self.message = format!("{error:?}");
                    }
                }
            }

            ObjectAction::Edit => {
                self.pending_argument = None;

                match self.open_prompt(manager, target, PromptConfig::default()) {
                    Ok(()) => {}

                    Err(error) => {
                        self.message = error.message().to_owned();
                    }
                }
            }

            ObjectAction::Reset => {
                self.pending_argument = None;

                match ObjectOperations::reset(manager, target) {
                    Ok(()) => {
                        self.message = format!("{name} reset");
                    }

                    Err(error) => {
                        self.message = format!("{error:?}");
                    }
                }
            }

            ObjectAction::Select => {
                self.pending_argument = None;

                match ObjectOperations::select(manager, target) {
                    Ok(()) => {
                        self.message = format!("{name} selected");
                    }

                    Err(error) => {
                        self.message = format!("{error:?}");
                    }
                }
            }
        }
    }
}
