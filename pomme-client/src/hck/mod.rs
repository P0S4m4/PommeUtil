//! PommeUtil's keyboard-driven object environment.
//!
//! The object model is deliberately independent of Pomme's renderer and input
//! plumbing. The overlay can inspect and navigate it without owning domain data.

pub mod bindings;
pub mod modules;
pub mod navigation;
pub mod objects;
pub mod prompts;

use std::time::Instant;

use bindings::{BindingEngine, BindingHintSnapshot, BindingOutcome, KeyChord};
use navigation::NavigationState;
use objects::ObjectModel;
use prompts::PromptEngine;

/// Owns Hck's object data, navigation, binding state, and active prompt.
///
/// Rendering and Pomme input integration are layered on top of this state.
/// The binding and prompt engines emit typed requests; they do not mutate
/// objects or execute commands themselves.
pub struct Hck {
    objects: ObjectModel,
    navigation: NavigationState,
    bindings: BindingEngine,
    prompts: PromptEngine,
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
        }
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

    /// The single active typed prompt, if any. Prompt results are returned to
    /// the caller and are not applied to the object model automatically.
    pub fn prompts(&self) -> &PromptEngine {
        &self.prompts
    }

    pub fn prompts_mut(&mut self) -> &mut PromptEngine {
        &mut self.prompts
    }

    /// Feed a key-down event through the binding engine using the current
    /// object selection. The returned action is a typed request; this method
    /// does not execute it.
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
        self.bindings.hints(now)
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
