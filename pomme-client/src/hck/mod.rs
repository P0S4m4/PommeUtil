//! PommeUtil's keyboard-driven object environment.
//!
//! The object model is deliberately independent of Pomme's renderer and input
//! plumbing. The overlay can inspect and navigate it without owning domain data.

pub mod bindings;
pub mod executor;
pub mod input;
pub mod ui;
pub mod modules;
pub mod navigation;
pub mod objects;
pub mod prompts;
pub mod inventory;

use std::collections::VecDeque;
use std::time::Instant;

use bindings::{BindingEngine, BindingHintSnapshot, BindingOutcome, KeyChord};
pub use executor::{
    ActionError, ActionOutcome, DispatchOutcome, ExternalActionRequest, PromptDispatchOutcome,
};
use executor::{ActionExecutor, apply_direct_navigation};
use navigation::NavigationState;
use objects::ObjectModel;
use prompts::{PromptEngine, PromptOutcome};

/// Owns Hck's object data, navigation, binding state, and active prompt.
///
/// Rendering and Pomme input integration are layered on top of this state.
/// The binding and prompt engines emit typed requests; the action executor
/// applies Hck-local changes and reports app-owned work to the caller.
pub struct Hck {
    objects: ObjectModel,
    navigation: NavigationState,
    bindings: BindingEngine,
    prompts: PromptEngine,
    executor: ActionExecutor,
    open: bool,
    pending_external: VecDeque<ExternalActionRequest>,
    message: String,
    cancelled_message: Option<String>,
    cancelled_prompt: Option<crate::hck::prompts::PromptSnapshot>,
    cancelled_message_is_bind_capture: bool,
    suppress_next_prompt_text: bool,
}

impl Default for Hck {
    fn default() -> Self {
        Self::new()
    }
}

impl Hck {
    pub fn new() -> Self {
        Self {
            objects: ObjectModel::new(),
            navigation: NavigationState::new(),
            bindings: BindingEngine::new(),
            prompts: PromptEngine::new(),
            executor: ActionExecutor::default(),
            open: false,
            pending_external: VecDeque::new(),
            message: String::new(),
            cancelled_message: None,
            cancelled_prompt: None,
            cancelled_message_is_bind_capture: false,
            suppress_next_prompt_text: false,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn open(&mut self) {
        self.open = true;
        self.bindings.begin_idle(Instant::now());
    }

    /// Close the overlay and discard transient input interactions.
    pub fn close(&mut self) {
        self.open = false;
        let _ = self.prompts.cancel();
        self.executor.clear_pending_number_default();
        let _ = self.bindings.cancel();
        self.executor.cancel_bind_capture();
        self.message.clear();
        self.cancelled_message = None;
        self.cancelled_prompt = None;
        self.cancelled_message_is_bind_capture = false;
        self.suppress_next_prompt_text = false;
    }

    pub fn toggle_open(&mut self) {
        if self.open {
            self.close();
        } else {
            self.open();
        }
    }

    /// Drain requests that need application-owned services.
    pub fn take_external_requests(&mut self) -> Vec<ExternalActionRequest> {
        self.pending_external.drain(..).collect()
    }

    /// Take inventory give requests without consuming other application requests.
    pub fn take_pending_give_items(&mut self) -> Vec<pomme_item::ItemStack> {
        let mut stacks = Vec::new();
        self.pending_external.retain(|request| {
            if let ExternalActionRequest::GiveItemToSelectedSlot { stack } = request {
                stacks.push(stack.clone());
                false
            } else {
                true
            }
        });
        stacks
    }

    pub fn objects(&self) -> &ObjectModel {
        &self.objects
    }

    pub fn objects_mut(&mut self) -> &mut ObjectModel {
        &mut self.objects
    }

    pub fn navigation(&self) -> &NavigationState {
        &self.navigation
    }

    pub fn navigation_mut(&mut self) -> &mut NavigationState {
        &mut self.navigation
    }

    pub fn bindings(&self) -> &BindingEngine {
        &self.bindings
    }

    pub fn bindings_mut(&mut self) -> &mut BindingEngine {
        &mut self.bindings
    }

    /// Set the ordinary message shown in the minibuffer when no interaction
    /// is active. It remains visible until explicitly cleared or Alt+g flushes it.
    pub fn set_message(&mut self, message: impl Into<String>) {
        self.message = message.into();
        self.cancelled_message = None;
        self.cancelled_prompt = None;
        self.cancelled_message_is_bind_capture = false;
    }

    pub fn clear_message(&mut self) {
        self.message.clear();
        self.cancelled_message = None;
        self.cancelled_prompt = None;
        self.cancelled_message_is_bind_capture = false;
    }

    /// Content for the bottom minibuffer row. Interactive input takes
    /// precedence over ordinary messages; cancelled input is preserved with
    /// an `Alt+g` suffix until the next key or a second `Alt+g`.
    pub fn message_line(&self) -> String {
        if let Some(message) = &self.cancelled_message {
            return format!("{message}  Alt+g");
        }
        self.interaction_message()
            .unwrap_or_else(|| self.message.clone())
    }

    /// Return the preserved message body without the orange cancellation hint.
    pub fn cancelled_message(&self) -> Option<&str> {
        self.cancelled_message.as_deref()
    }

    pub fn cancelled_prompt(&self) -> Option<&crate::hck::prompts::PromptSnapshot> {
        self.cancelled_prompt.as_ref()
    }

    pub fn cancelled_message_is_bind_capture(&self) -> bool {
        self.cancelled_message_is_bind_capture
    }

    fn interaction_message(&self) -> Option<String> {
        if let Some(snapshot) = self.prompts.snapshot() {
            return Some(prompt_message(&snapshot));
        }

        if self.executor.is_capturing_bind() {
            return Some("Press a key, mouse button, or controller button".to_owned());
        }

        let mut parts = self
            .bindings
            .sequence()
            .iter()
            .map(|chord| chord.label())
            .collect::<Vec<_>>();
        if let Some(argument) = self.bindings.universal_argument() {
            parts.push(argument.display());
        }

        (!parts.is_empty()).then(|| parts.join(" "))
    }

    /// The single active typed prompt, if any. A committed setting prompt is
    /// revalidated and applied to its captured object path by `handle_prompt_key`.
    pub fn prompts(&self) -> &PromptEngine {
        &self.prompts
    }

    pub fn prompts_mut(&mut self) -> &mut PromptEngine {
        &mut self.prompts
    }

    /// Feed a key-down event through the binding engine using the current
    /// object selection. Use `dispatch_key` to execute resulting Hck actions.
    pub fn handle_binding_key(
        &mut self,
        chord: KeyChord,
        repeat: bool,
        now: Instant,
    ) -> BindingOutcome {
        let selected = self.navigation.selected_path().clone();
        self.bindings
            .handle_key(chord, repeat, &self.objects, &selected, now)
    }

    /// Return the current hint rows once the binding engine's idle timeout
    /// has elapsed.
    pub fn binding_hints(&self, now: Instant) -> Option<BindingHintSnapshot> {
        if self.prompts.is_active() || self.executor.is_capturing_bind() {
            return None;
        }
        self.bindings.hints(now)
    }

    /// Execute an action emitted by the binding engine.
    pub fn execute_binding_action(&mut self, action: bindings::ResolvedAction) -> ActionOutcome {
        self.executor.execute(
            action,
            &mut self.objects,
            &mut self.navigation,
            &mut self.prompts,
        )
    }

    /// Whether Hck is waiting for a physical input to assign to a module.
    pub fn is_capturing_module_bind(&self) -> bool {
        self.executor.is_capturing_bind()
    }

    /// Capture a keyboard, mouse, or gamepad input supplied by the application.
    pub fn capture_module_bind(&mut self, input: crate::app::input::InputKey) -> ActionOutcome {
        self.executor.capture_input(input, &mut self.objects)
    }

    pub fn cancel_module_bind_capture(&mut self) -> bool {
        self.executor.cancel_bind_capture()
    }

    /// Forward a physical key to the active prompt and apply a committed value
    /// to the setting path captured when that prompt opened.
    pub fn handle_prompt_key(&mut self, chord: KeyChord) -> PromptDispatchOutcome {
        let confirm = KeyChord::alt(winit::keyboard::KeyCode::Space);
        if chord == KeyChord::plain(winit::keyboard::KeyCode::Enter) {
            return PromptDispatchOutcome::Input(PromptOutcome::Ignored);
        }
        if chord == confirm {
            self.executor
                .fill_empty_number_prompt_default(&mut self.prompts);
        }
        let prompt_chord = if chord == confirm {
            KeyChord::plain(winit::keyboard::KeyCode::Enter)
        } else {
            chord
        };
        let outcome = self.prompts.handle_key(prompt_chord);
        let dispatch = self.executor.handle_prompt_outcome(
            outcome,
            &mut self.objects,
            &mut self.prompts,
        );
        if let PromptDispatchOutcome::External(request) = &dispatch {
            self.pending_external.push_back(request.clone());
        }
        if let PromptDispatchOutcome::Failed(error) = &dispatch {
            self.message = format!("{error:?}");
        }
        if !self.prompts.is_active() {
            self.executor.clear_pending_number_default();
            self.bindings.begin_idle(Instant::now());
        }
        dispatch
    }

    /// Forward one Unicode text-input character to the active prompt.
    pub fn handle_prompt_text(&mut self, character: char) -> PromptOutcome {
        // The text attached to the key that opened a prompt is not prompt input.
        if std::mem::take(&mut self.suppress_next_prompt_text) {
            return PromptOutcome::Ignored;
        }

        let character = match self.prompts.snapshot().map(|snapshot| snapshot.kind) {
            Some(crate::hck::prompts::PromptSnapshotKind::Number { .. }) => {
                let Some(character) = numeric_prompt_character(character) else {
                    return PromptOutcome::Ignored;
                };
                character
            }
            _ => character,
        };

        let outcome = self.prompts.handle_text(character);
        if matches!(outcome, PromptOutcome::Pending) {
            self.executor.update_give_item_suggestions(&mut self.prompts);
        }
        outcome
    }

    /// Unified Hck key dispatcher. Prompts and bind capture take precedence
    /// over normal bindings; direct IJKL actions update object navigation.
    pub fn dispatch_key(&mut self, chord: KeyChord, repeat: bool, now: Instant) -> DispatchOutcome {
        let cancel_chord = KeyChord::alt(winit::keyboard::KeyCode::KeyG);
        if chord == cancel_chord && !repeat {
            // A second Alt+g clears the preserved cancellation line.
            if self.cancelled_message.take().is_some() {
                self.message.clear();
                self.cancelled_prompt = None;
                self.cancelled_message_is_bind_capture = false;
                return DispatchOutcome::PassThrough;
            }

            let cancelled_prompt = self.prompts.snapshot();
            let was_capturing_bind = self.executor.is_capturing_bind();
            let previous = self.interaction_message();
            self.message.clear();
            self.cancelled_message = previous;
            self.cancelled_prompt = cancelled_prompt;
            self.cancelled_message_is_bind_capture = was_capturing_bind;

            if self.prompts.is_active() {
                let outcome = self.prompts.cancel();
                self.executor.clear_pending_number_default();
                let _ = self.bindings.cancel();
                self.executor.cancel_bind_capture();
                return DispatchOutcome::Prompt(PromptDispatchOutcome::Input(outcome));
            }

            if self.executor.is_capturing_bind() {
                self.executor.cancel_bind_capture();
                let _ = self.bindings.cancel();
                return DispatchOutcome::BindCaptureCancelled;
            }

            return DispatchOutcome::Binding(self.bindings.cancel());
        }

        // Any subsequent input acknowledges and clears the previous
        // cancellation line before starting a new interaction.
        self.cancelled_message = None;
        self.cancelled_prompt = None;
        self.cancelled_message_is_bind_capture = false;
        self.suppress_next_prompt_text = false;

        if self.prompts.is_active() {
            return DispatchOutcome::Prompt(self.handle_prompt_key(chord));
        }

        if self.executor.is_capturing_bind() {
            if chord == KeyChord::plain(winit::keyboard::KeyCode::Escape) {
                self.executor.cancel_bind_capture();
                self.message.clear();
                return DispatchOutcome::BindCaptureCancelled;
            }
            if repeat || chord.modifiers != bindings::KeyModifiers::NONE {
                return DispatchOutcome::Binding(BindingOutcome::Pending);
            }
            let outcome = self.executor.capture_input(
                crate::app::input::InputKey::Keyboard(chord.key),
                &mut self.objects,
            );
            self.message.clear();
            return DispatchOutcome::Action(outcome);
        }

        let outcome = self.handle_binding_key(chord, repeat, now);
        match outcome {
            BindingOutcome::Pending => {
                self.message.clear();
                DispatchOutcome::Binding(BindingOutcome::Pending)
            }
            BindingOutcome::Action(action) => {
                let outcome = self.execute_binding_action(action);
                if matches!(&outcome, ActionOutcome::PromptStarted { .. }) {
                    self.suppress_next_prompt_text = true;
                }
                if let ActionOutcome::External(request) = &outcome {
                    self.pending_external.push_back(request.clone());
                }
                self.message = match &outcome {
                    ActionOutcome::Failed(error) => format!("{error:?}"),
                    _ => String::new(),
                };
                DispatchOutcome::Action(outcome)
            }
            BindingOutcome::PassThrough {
                direct_action: Some(action),
                universal_argument,
            } => match apply_direct_navigation(
                action,
                universal_argument.map(|argument| argument.value),
                &self.objects,
                &mut self.navigation,
            ) {
                Ok(changed) => DispatchOutcome::Navigation { changed },
                Err(error) => DispatchOutcome::NavigationError(error),
            },
            BindingOutcome::PassThrough { direct_action: None, .. } => {
                DispatchOutcome::PassThrough
            }
            BindingOutcome::Unbound { key, group } => {
                self.message = format!("No binding for {} in {group}", key.label());
                DispatchOutcome::Binding(BindingOutcome::Unbound { key, group })
            }
            BindingOutcome::InvalidArgument(error) => {
                self.message = format!("Invalid universal argument: {error:?}");
                DispatchOutcome::Binding(BindingOutcome::InvalidArgument(error))
            }
            BindingOutcome::StaleTarget => {
                self.message = "Object is no longer available".to_owned();
                DispatchOutcome::Binding(BindingOutcome::StaleTarget)
            }
            BindingOutcome::BuildError(error) => {
                self.message = format!("Binding error: {error:?}");
                DispatchOutcome::Binding(BindingOutcome::BuildError(error))
            }
            other => DispatchOutcome::Binding(other),
        }
    }

    /// Reconcile selection, viewport, and expansion state after the object
    /// model changes (for example, when a server or account is removed).
    pub fn reconcile_navigation(&mut self) {
        self.navigation.reconcile(&self.objects);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use objects::{ObjectPath, PathSegment, RootObject};

    #[test]
    fn new_environment_starts_at_alt_manager() {
        let hck = Hck::new();
        let expected = ObjectPath::root().child(PathSegment::Root(RootObject::AltManager));

        assert_eq!(hck.navigation().selected_path(), &expected);
    }

    #[test]
    fn binding_engine_is_owned_by_hck() {
        let hck = Hck::new();
        assert!(!hck.bindings().is_in_group());
    }

    #[test]
    fn prompt_engine_is_owned_by_hck() {
        let hck = Hck::new();
        assert!(!hck.prompts().is_active());
    }

    #[test]
    fn prompt_trigger_text_is_skipped_once() {
        let mut hck = Hck::new();
        let target = ObjectPath::from_segments(vec![
            PathSegment::Root(RootObject::Modules),
            PathSegment::ModuleCategory(crate::hck::modules::ModuleCategory::Render),
            PathSegment::Module(crate::hck::modules::ModuleId::FullBright),
            PathSegment::Setting(crate::hck::modules::render::fullbright::LIGHTMAP_GROUP),
            PathSegment::Setting(crate::hck::modules::render::fullbright::MULTIPLIER_SETTING),
        ]);
        {
            let Hck { objects, navigation, .. } = &mut hck;
            navigation.select(objects, target).unwrap();
        }

        let start = Instant::now();
        assert_eq!(
            hck.dispatch_key(KeyChord::plain(winit::keyboard::KeyCode::Space), false, start),
            DispatchOutcome::Binding(BindingOutcome::Pending),
        );
        assert!(matches!(
            hck.dispatch_key(
                KeyChord::plain(winit::keyboard::KeyCode::KeyE),
                false,
                start + std::time::Duration::from_millis(1),
            ),
            DispatchOutcome::Action(ActionOutcome::PromptStarted { .. }),
        ));

        // The same KeyE event is forwarded to text input after dispatch.
        assert_eq!(hck.handle_prompt_text('e'), PromptOutcome::Ignored);
        let snapshot = hck.prompts().snapshot().unwrap();
        let crate::hck::prompts::PromptSnapshotKind::Number { input, .. } = &snapshot.kind else {
            panic!("expected number prompt");
        };
        assert_eq!(input, "1");
        assert_eq!(hck.handle_prompt_text('h'), PromptOutcome::Pending);
    }

    #[test]
    fn number_prompt_uses_home_row_digits_and_ignores_digit_keys() {
        let mut hck = Hck::new();
        hck.prompts_mut()
            .begin(
                crate::hck::prompts::Prompt::number(
                    "[N][1>1>0]",
                    crate::hck::prompts::NumberKind::F32,
                    crate::hck::modules::SettingValue::F32(1.0),
                    None,
                )
                .unwrap(),
                None,
            )
            .unwrap();

        assert_eq!(hck.handle_prompt_text('1'), PromptOutcome::Ignored);
        hck.handle_prompt_key(KeyChord::plain(winit::keyboard::KeyCode::Backspace));
        for character in "s.kh".chars() {
            assert_eq!(hck.handle_prompt_text(character), PromptOutcome::Pending);
        }
        assert!(matches!(
            hck.prompts().snapshot().unwrap().kind,
            crate::hck::prompts::PromptSnapshotKind::Number { ref input, .. } if input == "1.75"
        ));
    }

    #[test]
    fn alt_g_cancels_prompt_and_preserves_its_minibuffer_line() {
        let mut hck = Hck::new();
        hck.prompts_mut()
            .begin(
                crate::hck::prompts::Prompt::string(
                    "Player",
                    "Steve",
                    crate::hck::prompts::StringRules::default(),
                ),
                None,
            )
            .unwrap();

        hck.dispatch_key(
            KeyChord::alt(winit::keyboard::KeyCode::KeyG),
            false,
            Instant::now(),
        );

        assert!(!hck.prompts().is_active());
        assert_eq!(hck.message_line(), "[S][CFM] Player: Steve|  Alt+g");
    }

    #[test]
    fn alt_g_flushes_an_ordinary_message() {
        let mut hck = Hck::new();
        hck.set_message("Setting updated");
        hck.dispatch_key(
            KeyChord::alt(winit::keyboard::KeyCode::KeyG),
            false,
            Instant::now(),
        );
        assert!(hck.message_line().is_empty());
    }

    #[test]
    fn binding_prefix_is_shown_and_preserved_when_cancelled() {
        let mut hck = Hck::new();
        let now = Instant::now();
        hck.dispatch_key(KeyChord::plain(winit::keyboard::KeyCode::Space), false, now);
        assert_eq!(hck.message_line(), "SPC");
        hck.dispatch_key(
            KeyChord::alt(winit::keyboard::KeyCode::KeyG),
            false,
            now,
        );
        assert_eq!(hck.message_line(), "SPC  Alt+g");
    }
    fn start_inventory_prompt(hck: &mut Hck, special: bool) {
        let start = Instant::now();
        let give_key = if special {
            KeyChord::shift(winit::keyboard::KeyCode::KeyI)
        } else {
            KeyChord::plain(winit::keyboard::KeyCode::KeyI)
        };
        let sequence = [
            KeyChord::alt(winit::keyboard::KeyCode::Space),
            KeyChord::plain(winit::keyboard::KeyCode::KeyV),
            KeyChord::plain(winit::keyboard::KeyCode::KeyI),
            give_key,
        ];
        for (index, chord) in sequence.into_iter().enumerate() {
            hck.dispatch_key(
                chord,
                false,
                start + std::time::Duration::from_millis(index as u64),
            );
        }
        // Ignore the text event associated with the key that opened the prompt.
        assert_eq!(hck.handle_prompt_text('i'), PromptOutcome::Ignored);
    }

    fn choose_barrier_and_open_count_prompt(hck: &mut Hck) {
        for character in "barri".chars() {
            assert_eq!(hck.handle_prompt_text(character), PromptOutcome::Pending);
        }
        let snapshot = hck.prompts().snapshot().unwrap();
        let crate::hck::prompts::PromptSnapshotKind::String { suggestions, .. } = snapshot.kind else {
            panic!("expected item suggestions");
        };
        assert_eq!(suggestions.first().map(|entry| entry.value.as_str()), Some("barrier"));
        assert!(suggestions.first().is_some_and(|entry| entry.selected));
        assert!(matches!(
            hck.handle_prompt_key(KeyChord::alt(winit::keyboard::KeyCode::Space)),
            PromptDispatchOutcome::PromptStarted { .. },
        ));
    }

    #[test]
    fn give_item_uses_registry_suggestions_and_defaults_to_one() {
        let mut hck = Hck::new();
        start_inventory_prompt(&mut hck, false);
        choose_barrier_and_open_count_prompt(&mut hck);

        let snapshot = hck.prompts().snapshot().unwrap();
        assert_eq!(snapshot.label, "[N][255>1>0]");
        assert!(matches!(
            snapshot.kind,
            crate::hck::prompts::PromptSnapshotKind::Number { ref input, .. } if input.is_empty()
        ));

        assert!(matches!(
            hck.handle_prompt_key(KeyChord::alt(winit::keyboard::KeyCode::Space)),
            PromptDispatchOutcome::External(ExternalActionRequest::GiveItemToSelectedSlot {
                stack: pomme_item::ItemStack::Present(ref data),
            }) if data.kind == pomme_registry::builtin::ItemKind::Barrier && data.count == 1
        ));
    }

    #[test]
    fn give_item_accepts_a_home_row_stack_count() {
        let mut hck = Hck::new();
        start_inventory_prompt(&mut hck, false);
        choose_barrier_and_open_count_prompt(&mut hck);

        assert_eq!(hck.handle_prompt_text('j'), PromptOutcome::Pending);
        assert_eq!(hck.handle_prompt_text('g'), PromptOutcome::Pending);
        assert!(matches!(
            hck.handle_prompt_key(KeyChord::alt(winit::keyboard::KeyCode::Space)),
            PromptDispatchOutcome::External(ExternalActionRequest::GiveItemToSelectedSlot {
                stack: pomme_item::ItemStack::Present(ref data),
            }) if data.kind == pomme_registry::builtin::ItemKind::Barrier && data.count == 64
        ));
    }

    #[test]
    fn give_special_item_uses_the_predefined_stack_catalog() {
        let mut hck = Hck::new();
        start_inventory_prompt(&mut hck, true);
        for character in "test_block_start".chars() {
            assert_eq!(hck.handle_prompt_text(character), PromptOutcome::Pending);
        }
        assert!(matches!(
            hck.handle_prompt_key(KeyChord::alt(winit::keyboard::KeyCode::Space)),
            PromptDispatchOutcome::PromptStarted { .. },
        ));
        assert!(matches!(
            hck.handle_prompt_key(KeyChord::alt(winit::keyboard::KeyCode::Space)),
            PromptDispatchOutcome::External(ExternalActionRequest::GiveItemToSelectedSlot {
                stack: pomme_item::ItemStack::Present(ref data),
            }) if data.kind == pomme_registry::builtin::ItemKind::TestBlock
                && data.count == 1
                && data.component::<pomme_item::components::BlockItemStateProperties>()
                    .is_some_and(|state| state.properties == vec![("mode".to_owned(), "start".to_owned())])
        ));
    }

    #[test]
    fn taking_give_items_preserves_other_external_requests() {
        let mut hck = Hck::new();
        let stack = pomme_item::ItemStack::new(pomme_registry::builtin::ItemKind::Barrier, 1);
        hck.pending_external
            .push_back(ExternalActionRequest::AddServer);
        hck.pending_external
            .push_back(ExternalActionRequest::GiveItemToSelectedSlot {
                stack: stack.clone(),
            });

        assert_eq!(hck.take_pending_give_items(), vec![stack]);
        assert_eq!(
            hck.take_external_requests(),
            vec![ExternalActionRequest::AddServer],
        );
    }

}

/// Number prompts use the same home-row digit layout as universal arguments:
/// a s d f g h j k l ; map to 0..=9. Literal digit characters are ignored.
fn numeric_prompt_character(character: char) -> Option<char> {
    let mapped = match character.to_ascii_lowercase() {
        'a' => Some('0'),
        's' => Some('1'),
        'd' => Some('2'),
        'f' => Some('3'),
        'g' => Some('4'),
        'h' => Some('5'),
        'j' => Some('6'),
        'k' => Some('7'),
        'l' => Some('8'),
        ';' => Some('9'),
        '-' | '+' | '.' | 'e' => Some(character),
        _ => None,
    };
    mapped
}

fn prompt_message(snapshot: &crate::hck::prompts::PromptSnapshot) -> String {
    let mut line = match &snapshot.kind {
        crate::hck::prompts::PromptSnapshotKind::Boolean { value } => {
            format!("[B] {}: {value}", snapshot.label)
        }
        crate::hck::prompts::PromptSnapshotKind::Number { input, cursor, .. } => {
            format!("[N] {}: {}", snapshot.label, prompt_input_with_cursor(input, *cursor))
        }
        crate::hck::prompts::PromptSnapshotKind::String {
            input,
            cursor,
            selected_index,
            suggestion_count,
            ..
        } => {
            let counter = if *suggestion_count > 0 {
                format!("[{selected_index}/{suggestion_count}]")
            } else {
                String::new()
            };
            format!(
                "[S][CFM]{counter} {}: {}",
                snapshot.label,
                prompt_input_with_cursor(input, *cursor)
            )
        }
        crate::hck::prompts::PromptSnapshotKind::Choice {
            selected_index,
            options,
            ..
        } => {
            format!("[C][{}/{}] {}", *selected_index + 1, options.len(), snapshot.label)
        }
    };
    if let Some(error) = snapshot.error {
        line.push_str(&format!("  ({error:?})"));
    }
    line
}

fn prompt_input_with_cursor(input: &str, cursor: usize) -> String {
    let mut output = String::with_capacity(input.len() + 1);
    let mut inserted = false;
    for (index, character) in input.chars().enumerate() {
        if index == cursor {
            output.push('|');
            inserted = true;
        }
        output.push(character);
    }
    if !inserted {
        output.push('|');
    }
    output
}
