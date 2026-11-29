
use winit::keyboard::KeyCode;

#[derive(Debug, Clone, Copy)]
pub(super) enum BindingAction {
    ToggleSelected,
    EditSelected,
}

#[derive(Debug, Clone, Copy)]
pub(super) enum BindingTarget {
    Action(BindingAction),
    Group(&'static BindingGroup),
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Binding {
    pub key: KeyCode,
    pub name: &'static str,
    pub target: BindingTarget,
}

#[derive(Debug)]
pub(super) struct BindingGroup {
    pub name: &'static str,
    pub bindings: &'static [Binding],
}

// -----------------------------------------------------------------
// Space leader
// -----------------------------------------------------------------

static LOCAL_BINDINGS: &[Binding] = &[
    Binding {
        key: KeyCode::KeyT,
        name: "Toggle",
        target: BindingTarget::Action(BindingAction::ToggleSelected),
    },
    Binding {
        key: KeyCode::KeyE,
        name: "Edit",
        target: BindingTarget::Action(BindingAction::EditSelected),
    },
];

pub(super) static LOCAL_GROUP: BindingGroup = BindingGroup {
    name: "Local",
    bindings: LOCAL_BINDINGS,
};

// -----------------------------------------------------------------
// Normal mode bindings
// -----------------------------------------------------------------

pub(super) static NORMAL_BINDINGS: &[Binding] = &[
    Binding {
        key: KeyCode::Space,
        name: "Local",
        target: BindingTarget::Group(&LOCAL_GROUP),
    },
];

// -----------------------------------------------------------------
// Key chords reserved for the prompt system.
//
// They are declared now so that navigation, prompts and command
// completion will eventually share the same key conventions.
// -----------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct KeyChord {
    pub key: KeyCode,
    pub alt: bool,
    pub shift: bool,
}

impl KeyChord {
    pub const fn new(
        key: KeyCode,
        alt: bool,
        shift: bool,
    ) -> Self {
        Self { key, alt, shift }
    }
}

/// Cancel the current interaction, prompt or binding sequence.
pub(super) const GLOBAL_CANCEL: KeyChord =
    KeyChord::new(KeyCode::KeyG, true, false);

/// Remove the last character from prompt input.
pub(super) const PROMPT_ERASE_LAST: KeyChord =
    KeyChord::new(KeyCode::KeyQ, true, false);

/// Submit the current prompt.
pub(super) const PROMPT_SUBMIT: KeyChord =
    KeyChord::new(KeyCode::Space, true, false);

/// Paste from clipboard into prompt input.
pub(super) const PROMPT_PASTE: KeyChord =
    KeyChord::new(KeyCode::KeyI, true, false);

/// Enter the prompt options binding group.
pub(super) const PROMPT_OPTIONS: KeyChord =
    KeyChord::new(KeyCode::KeyO, true, false);

/// Display prompt binding hints.
pub(super) const PROMPT_SHOW_BINDINGS: KeyChord =
    KeyChord::new(KeyCode::Slash, false, true);

/// Boolean prompt: true.
pub(super) const PROMPT_BOOL_TRUE: KeyChord =
    KeyChord::new(KeyCode::KeyF, false, false);

/// Boolean prompt: false.
pub(super) const PROMPT_BOOL_FALSE: KeyChord =
    KeyChord::new(KeyCode::KeyJ, false, false);
