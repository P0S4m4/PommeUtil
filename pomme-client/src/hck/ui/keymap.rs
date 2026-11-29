
use winit::keyboard::KeyCode;

// =============================================================
// Binding definitions
// =============================================================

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

// =============================================================
// Local leader: Space
// =============================================================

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

// =============================================================
// Root binding group
// =============================================================

pub(super) static NORMAL_BINDINGS: &[Binding] = &[
    Binding {
        key: KeyCode::Space,
        name: "Local",
        target: BindingTarget::Group(&LOCAL_GROUP),
    },
];

pub(super) static ROOT_GROUP: BindingGroup = BindingGroup {
    name: "Root",
    bindings: NORMAL_BINDINGS,
};

// =============================================================
// Key labels
// =============================================================

pub(super) fn key_label(key: KeyCode) -> &'static str {
    use KeyCode::*;

    match key {
        Space => "SPC",
        Enter | NumpadEnter => "RET",
        Escape => "ESC",
        Tab => "TAB",
        Backspace => "BS",
        Semicolon => ";",

        KeyA => "a",
        KeyB => "b",
        KeyC => "c",
        KeyD => "d",
        KeyE => "e",
        KeyF => "f",
        KeyG => "g",
        KeyH => "h",
        KeyI => "i",
        KeyJ => "j",
        KeyK => "k",
        KeyL => "l",
        KeyM => "m",
        KeyN => "n",
        KeyO => "o",
        KeyP => "p",
        KeyQ => "q",
        KeyR => "r",
        KeyS => "s",
        KeyT => "t",
        KeyU => "u",
        KeyV => "v",
        KeyW => "w",
        KeyX => "x",
        KeyY => "y",
        KeyZ => "z",

        ArrowUp => "UP",
        ArrowDown => "DOWN",
        ArrowLeft => "LEFT",
        ArrowRight => "RIGHT",

        F1 => "F1",
        F2 => "F2",
        F3 => "F3",
        F4 => "F4",
        F5 => "F5",
        F6 => "F6",
        F7 => "F7",
        F8 => "F8",
        F9 => "F9",
        F10 => "F10",
        F11 => "F11",
        F12 => "F12",

        _ => "?",
    }
}

pub(super) fn is_modifier_key(key: KeyCode) -> bool {
    matches!(
        key,
        KeyCode::AltLeft
            | KeyCode::AltRight
            | KeyCode::ShiftLeft
            | KeyCode::ShiftRight
            | KeyCode::ControlLeft
            | KeyCode::ControlRight
            | KeyCode::SuperLeft
            | KeyCode::SuperRight
    )
}

// =============================================================
// Key chords reserved for prompt system
// =============================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct KeyChord {
    pub key: KeyCode,
    pub alt: bool,
    pub shift: bool,
}

impl KeyChord {
    pub const fn new(key: KeyCode, alt: bool, shift: bool) -> Self {
        Self { key, alt, shift }
    }
}

pub(super) const GLOBAL_CANCEL: KeyChord =
    KeyChord::new(KeyCode::KeyG, true, false);

pub(super) const PROMPT_ERASE_LAST: KeyChord =
    KeyChord::new(KeyCode::KeyQ, true, false);

pub(super) const PROMPT_SUBMIT: KeyChord =
    KeyChord::new(KeyCode::Space, true, false);

pub(super) const PROMPT_PASTE: KeyChord =
    KeyChord::new(KeyCode::KeyI, true, false);

pub(super) const PROMPT_OPTIONS: KeyChord =
    KeyChord::new(KeyCode::KeyO, true, false);

pub(super) const PROMPT_SHOW_BINDINGS: KeyChord =
    KeyChord::new(KeyCode::Slash, false, true);

pub(super) const PROMPT_BOOL_TRUE: KeyChord =
    KeyChord::new(KeyCode::KeyF, false, false);

pub(super) const PROMPT_BOOL_FALSE: KeyChord =
    KeyChord::new(KeyCode::KeyJ, false, false);

// =============================================================
// Universal argument
// =============================================================

const MAX_UNIVERSAL_ARGUMENT: u32 = 1_000_000;

#[derive(Debug, Clone, Copy)]
enum UniversalOperator {
    Add,
    Multiply,
}

#[derive(Debug, Clone, Copy)]
struct UniversalTerm {
    operator: Option<UniversalOperator>,
    value: u32,
}

#[derive(Debug, Default)]
pub(super) struct UniversalArgument {
    terms: Vec<UniversalTerm>,
    next_operator: Option<UniversalOperator>,
    current: Option<u32>,
}

impl UniversalArgument {
    /// Alt+A selects multiplication for the next operand.
    /// Alt+Shift+A selects addition for the next operand.
    pub fn stack(&mut self, shift: bool) {
        let operator = if shift {
            UniversalOperator::Add
        } else {
            UniversalOperator::Multiply
        };

        if let Some(value) = self.current.take() {
            self.terms.push(UniversalTerm {
                operator: self.next_operator.take(),
                value,
            });
        }

        if !self.terms.is_empty() || self.current.is_none() {
            self.next_operator = Some(operator);
        }
    }

    pub fn push_digit(&mut self, digit: u32) -> Result<(), ()> {
        let current = self.current.unwrap_or(0);

        let next = current
            .checked_mul(10)
            .and_then(|value| value.checked_add(digit))
            .filter(|value| *value <= MAX_UNIVERSAL_ARGUMENT)
            .ok_or(())?;

        self.current = Some(next);
        Ok(())
    }

    pub fn evaluate(&self) -> Option<u32> {
        let mut value = self.terms.first()?.value;

        for term in self.terms.iter().skip(1) {
            value = apply_operator(term.operator?, value, term.value)?;
        }

        if let Some(current) = self.current {
            if let Some(operator) = self.next_operator {
                value = apply_operator(operator, value, current)?;
            } else if self.terms.is_empty() {
                value = current;
            }
        }

        Some(value)
    }

    pub fn finish(mut self) -> Result<u32, ()> {
        if let Some(value) = self.current.take() {
            self.terms.push(UniversalTerm {
                operator: self.next_operator.take(),
                value,
            });
        }

        if self.terms.is_empty() {
            return Ok(1);
        }

        self.evaluate().ok_or(())
    }

    pub fn display(&self) -> String {
        let mut output = String::from("C-u");

        for (index, term) in self.terms.iter().enumerate() {
            if index > 0 {
                output.push_str(match term.operator {
                    Some(UniversalOperator::Add) => " + ",
                    Some(UniversalOperator::Multiply) => " * ",
                    None => " ? ",
                });
            } else {
                output.push(' ');
            }

            output.push_str(&term.value.to_string());
        }

        if let Some(current) = self.current {
            if self.terms.is_empty() {
                output.push(' ');
            } else {
                output.push_str(match self.next_operator {
                    Some(UniversalOperator::Add) => " + ",
                    Some(UniversalOperator::Multiply) => " * ",
                    None => " ? ",
                });
            }

            output.push_str(&current.to_string());

            if !self.terms.is_empty() {
                if let Some(result) = self.evaluate() {
                    output.push_str(&format!(" = {result}"));
                }
            }
        } else if !self.terms.is_empty() {
            output.push_str(match self.next_operator {
                Some(UniversalOperator::Add) => " + _",
                Some(UniversalOperator::Multiply) => " * _",
                None => " ? _",
            });
        } else {
            output.push_str(" _");
        }

        output
    }
}

pub(super) fn universal_digit(key: KeyCode) -> Option<u32> {
    use KeyCode::*;

    match key {
        KeyA => Some(0),
        KeyS => Some(1),
        KeyD => Some(2),
        KeyF => Some(3),
        KeyG => Some(4),
        KeyH => Some(5),
        KeyJ => Some(6),
        KeyK => Some(7),
        KeyL => Some(8),
        Semicolon => Some(9),
        _ => None,
    }
}

fn apply_operator(
    operator: UniversalOperator,
    left: u32,
    right: u32,
) -> Option<u32> {
    match operator {
        UniversalOperator::Add => left.checked_add(right),
        UniversalOperator::Multiply => left.checked_mul(right),
    }
    .filter(|value| *value <= MAX_UNIVERSAL_ARGUMENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn universal_argument_addition() {
        let mut arg = UniversalArgument::default();
        arg.push_digit(6).unwrap();
        arg.stack(true);
        arg.push_digit(6).unwrap();

        assert_eq!(arg.finish(), Ok(12));
    }

    #[test]
    fn universal_argument_multiplication() {
        let mut arg = UniversalArgument::default();
        arg.push_digit(6).unwrap();
        arg.stack(false);
        arg.push_digit(6).unwrap();

        assert_eq!(arg.finish(), Ok(36));
    }
}
