//! Translation from Pomme/winit input state to Hck's physical key chords.

use crate::app::input::{self, InputState};
use crate::hck::bindings::{KeyChord, KeyModifiers};
use winit::event::KeyEvent;
use winit::keyboard::KeyCode;

/// Alt+Tab opens and closes the Hck overlay.
pub const TOGGLE_CHORD: KeyChord = KeyChord::alt(KeyCode::Tab);

/// Convert a winit key event to Hck's physical chord representation.
///
/// Text is intentionally not decoded here; prompts receive text separately so
/// keyboard layout and IME input remain independent from physical bindings.
pub fn key_chord(event: &KeyEvent, input: &InputState) -> Option<KeyChord> {
    let key = input::key_code(event)?;
    let modifiers = input.key_mods();

    Some(KeyChord::new(
        key,
        KeyModifiers {
            ctrl: modifiers.ctrl,
            alt: modifiers.alt,
            shift: modifiers.shift,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_toggle_is_alt_tab() {
        assert_eq!(TOGGLE_CHORD, KeyChord::alt(KeyCode::Tab));
    }
}
