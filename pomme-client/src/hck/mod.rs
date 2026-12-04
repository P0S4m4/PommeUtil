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
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn open(&mut self) {
        self.open = true;
    }

    /// Close the overlay and discard transient input interactions.
    pub fn close(&mut self) {
        self.open = false;
        let _ = self.prompts.cancel();
        let _ = self.bindings.cancel();
        self.executor.cancel_bind_capture();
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
        let outcome = self.prompts.handle_key(chord);
        self.executor.handle_prompt_outcome(outcome, &mut self.objects)
    }

    /// Forward one Unicode text-input character to the active prompt.
    pub fn handle_prompt_text(&mut self, character: char) -> PromptOutcome {
        self.prompts.handle_text(character)
    }

    /// Unified Hck key dispatcher. Prompts and bind capture take precedence
    /// over normal bindings; direct IJKL actions update object navigation.
    pub fn dispatch_key(&mut self, chord: KeyChord, repeat: bool, now: Instant) -> DispatchOutcome {
        if self.prompts.is_active() {
            return DispatchOutcome::Prompt(self.handle_prompt_key(chord));
        }

        if self.executor.is_capturing_bind() {
            if chord == KeyChord::plain(winit::keyboard::KeyCode::Escape)
                || chord == KeyChord::alt(winit::keyboard::KeyCode::KeyG)
            {
                self.executor.cancel_bind_capture();
                return DispatchOutcome::BindCaptureCancelled;
            }
            if repeat || chord.modifiers != bindings::KeyModifiers::NONE {
                return DispatchOutcome::Binding(BindingOutcome::Pending);
            }
            return DispatchOutcome::Action(
                self.executor.capture_input(
                    crate::app::input::InputKey::Keyboard(chord.key),
                    &mut self.objects,
                ),
            );
        }

        let outcome = self.handle_binding_key(chord, repeat, now);
        match outcome {
            BindingOutcome::Action(action) => {
                let outcome = self.execute_binding_action(action);
                if let ActionOutcome::External(request) = &outcome {
                    self.pending_external.push_back(request.clone());
                }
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
}
