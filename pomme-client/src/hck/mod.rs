//! PommeUtil's keyboard-driven object environment.
//!
//! The object model is deliberately independent of Pomme's renderer and input
//! plumbing. The overlay can inspect and navigate it without owning domain data.

pub mod modules;
pub mod navigation;
pub mod objects;

use navigation::NavigationState;
use objects::ObjectModel;

/// Owns Hck's current object data and path-based UI navigation state.
///
/// Rendering, keyboard dispatch, prompts, and Pomme integration are layered on
/// top of this state in later phases. Keeping the model and navigation together
/// gives those layers one application-level owner without coupling either one
/// to the renderer or Pomme's `App` type.
pub struct Hck {
    objects: ObjectModel,
    navigation: NavigationState,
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
}
