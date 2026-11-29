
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

pub(super) const PROMPT_BACKSPACE: KeyChord =
    KeyChord::new(KeyCode::KeyQ, true, false);

pub(super) const PROMPT_CLEAR: KeyChord =
    KeyChord::new(KeyCode::KeyQ, true, true);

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
    operator: UniversalOperator,
    value: u32,
}

#[derive(Debug, Default)]
pub(super) struct UniversalArgument {
    terms: Vec<UniversalTerm>,
    next_operator: Option<UniversalOperator>,
}

impl UniversalArgument {
    /// Alt+A selects addition.
    /// Alt+Shift+A selects multiplication.
    pub fn stack(&mut self, shift: bool) {
        self.next_operator = Some(if shift {
            UniversalOperator::Multiply
        } else {
            UniversalOperator::Add
        });
    }

    /// Returns true when an operator is waiting for its operand.
    pub fn awaiting_digit(&self) -> bool {
        self.next_operator.is_some()
    }

    /// Adds one digit as the operand of the selected operator.
    ///
    /// A second digit requires another operator chord. This prevents
    /// navigation keys from being accidentally consumed as more digits.
    pub fn push_digit(&mut self, digit: u32) -> Result<(), ()> {
        if digit > 9 {
            return Err(());
        }

        let operator = self.next_operator.take().ok_or(())?;

        self.terms.push(UniversalTerm {
            operator,
            value: digit,
        });

        Ok(())
    }

    /// Evaluates all terms from left to right.
    ///
    /// The first operator determines the initial accumulator:
    /// addition starts at 0, multiplication starts at 1.
    pub fn evaluate(&self) -> Option<u32> {
        let first = self.terms.first()?;

        let mut value = match first.operator {
            UniversalOperator::Add => 0,
            UniversalOperator::Multiply => 1,
        };

        value = apply_operator(first.operator, value, first.value)?;

        for term in self.terms.iter().skip(1) {
            value = apply_operator(term.operator, value, term.value)?;
        }

        Some(value)
    }

    pub fn finish(self) -> Result<u32, ()> {
        if self.terms.is_empty() {
            return Ok(1);
        }

        // An operator without a following operand is ignored.
        self.evaluate().ok_or(())
    }

    /// Formats the expression without spaces around operators.
    ///
    /// Examples:
    /// C-u 3*5+3
    /// C-u 3*_
    /// C-u +_
    pub fn display(&self) -> String {
        let mut output = String::from("C-u");

        for (index, term) in self.terms.iter().enumerate() {
            if index == 0 {
                output.push(' ');
            } else {
                output.push(match term.operator {
                    UniversalOperator::Add => '+',
                    UniversalOperator::Multiply => '*',
                });
            }

            output.push_str(&term.value.to_string());
        }

        if let Some(operator) = self.next_operator {
            if self.terms.is_empty() {
                output.push(' ');
            }

            output.push(match operator {
                UniversalOperator::Add => '+',
                UniversalOperator::Multiply => '*',
            });

            output.push('_');
        } else if self.terms.is_empty() {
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
    fn addition_as_first_operation() {
        let mut arg = UniversalArgument::default();

        arg.stack(false);
        arg.push_digit(3).unwrap();

        assert_eq!(arg.finish(), Ok(3));
    }

    #[test]
    fn multiplication_as_first_operation() {
        let mut arg = UniversalArgument::default();

        arg.stack(true);
        arg.push_digit(3).unwrap();

        assert_eq!(arg.finish(), Ok(3));
    }

    #[test]
    fn repeated_multiplication() {
        let mut arg = UniversalArgument::default();

        arg.stack(true);
        arg.push_digit(3).unwrap();

        arg.stack(true);
        arg.push_digit(3).unwrap();

        assert_eq!(arg.finish(), Ok(9));
    }

    #[test]
    fn multiplication_then_addition() {
        let mut arg = UniversalArgument::default();

        arg.stack(true);
        arg.push_digit(3).unwrap();

        arg.stack(false);
        arg.push_digit(3).unwrap();

        assert_eq!(arg.finish(), Ok(6));
    }

    #[test]
    fn addition_then_multiplication_is_left_to_right() {
        let mut arg = UniversalArgument::default();

        arg.stack(false);
        arg.push_digit(3).unwrap();

        arg.stack(true);
        arg.push_digit(5).unwrap();

        arg.stack(false);
        arg.push_digit(3).unwrap();

        assert_eq!(arg.finish(), Ok(24));
    }

    #[test]
    fn each_operand_is_one_digit() {
        let mut arg = UniversalArgument::default();

        arg.stack(true);
        arg.push_digit(6).unwrap();

        assert!(arg.push_digit(7).is_err());
        assert_eq!(arg.finish(), Ok(6));
    }

    #[test]
    fn expression_formatting() {
        let mut arg = UniversalArgument::default();

        arg.stack(true);
        arg.push_digit(3).unwrap();

        arg.stack(true);
        arg.push_digit(5).unwrap();

        arg.stack(false);
        arg.push_digit(3).unwrap();

        assert_eq!(arg.display(), "C-u 3*5+3");
        assert_eq!(arg.finish(), Ok(18));
    }

    #[test]
    fn incomplete_operator_is_not_applied() {
        let mut arg = UniversalArgument::default();

        arg.stack(true);
        arg.push_digit(3).unwrap();

        arg.stack(false);

        assert_eq!(arg.finish(), Ok(3));
    }

    #[test]
    fn digit_mapping() {
        assert_eq!(universal_digit(KeyCode::KeyA), Some(0));
        assert_eq!(universal_digit(KeyCode::KeyJ), Some(6));
        assert_eq!(universal_digit(KeyCode::KeyK), Some(7));
        assert_eq!(universal_digit(KeyCode::Semicolon), Some(9));
    }
}
