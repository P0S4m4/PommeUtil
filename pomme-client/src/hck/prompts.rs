//! Typed prompt state for editing values in the Hck object environment.
//!
//! Prompts own transient input buffers and validate values before returning a
//! result. They never mutate the object model directly; the caller applies a
//! committed result to its captured, typed target path.

use std::cmp::Ordering;

use winit::keyboard::KeyCode;

use super::bindings::{KeyChord, KeyModifiers};
use super::modules::SettingValue;
use super::objects::ObjectPath;

/// Stable identity for one prompt session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PromptId(u64);

impl PromptId {
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Identifier for an option in a typed choice prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ChoiceId(u16);

impl ChoiceId {
    pub const fn new(value: u16) -> Self {
        Self(value)
    }

    pub const fn get(self) -> u16 {
        self.0
    }
}

/// The numeric representation expected by a number prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumberKind {
    U8,
    U16,
    U32,
    U64,
    U128,
    Usize,
    I8,
    I16,
    I32,
    I64,
    I128,
    Isize,
    F32,
    F64,
}

impl NumberKind {
    fn matches(self, value: SettingValue) -> bool {
        Self::from_value(value) == Some(self)
    }

    fn from_value(value: SettingValue) -> Option<Self> {
        match value {
            SettingValue::U8(_) => Some(Self::U8),
            SettingValue::U16(_) => Some(Self::U16),
            SettingValue::U32(_) => Some(Self::U32),
            SettingValue::U64(_) => Some(Self::U64),
            SettingValue::U128(_) => Some(Self::U128),
            SettingValue::Usize(_) => Some(Self::Usize),
            SettingValue::I8(_) => Some(Self::I8),
            SettingValue::I16(_) => Some(Self::I16),
            SettingValue::I32(_) => Some(Self::I32),
            SettingValue::I64(_) => Some(Self::I64),
            SettingValue::I128(_) => Some(Self::I128),
            SettingValue::Isize(_) => Some(Self::Isize),
            SettingValue::F32(_) => Some(Self::F32),
            SettingValue::F64(_) => Some(Self::F64),
            SettingValue::Bool(_) => None,
        }
    }

    fn format(self, value: SettingValue) -> String {
        match (self, value) {
            (Self::U8, SettingValue::U8(value)) => value.to_string(),
            (Self::U16, SettingValue::U16(value)) => value.to_string(),
            (Self::U32, SettingValue::U32(value)) => value.to_string(),
            (Self::U64, SettingValue::U64(value)) => value.to_string(),
            (Self::U128, SettingValue::U128(value)) => value.to_string(),
            (Self::Usize, SettingValue::Usize(value)) => value.to_string(),
            (Self::I8, SettingValue::I8(value)) => value.to_string(),
            (Self::I16, SettingValue::I16(value)) => value.to_string(),
            (Self::I32, SettingValue::I32(value)) => value.to_string(),
            (Self::I64, SettingValue::I64(value)) => value.to_string(),
            (Self::I128, SettingValue::I128(value)) => value.to_string(),
            (Self::Isize, SettingValue::Isize(value)) => value.to_string(),
            (Self::F32, SettingValue::F32(value)) => value.to_string(),
            (Self::F64, SettingValue::F64(value)) => value.to_string(),
            _ => String::new(),
        }
    }

    fn parse(self, input: &str) -> Result<SettingValue, PromptError> {
        macro_rules! parse_number {
            ($ty:ty, $variant:ident) => {
                input
                    .parse::<$ty>()
                    .map(SettingValue::$variant)
                    .map_err(|_| PromptError::InvalidNumber)
            };
        }

        match self {
            Self::U8 => parse_number!(u8, U8),
            Self::U16 => parse_number!(u16, U16),
            Self::U32 => parse_number!(u32, U32),
            Self::U64 => parse_number!(u64, U64),
            Self::U128 => parse_number!(u128, U128),
            Self::Usize => parse_number!(usize, Usize),
            Self::I8 => parse_number!(i8, I8),
            Self::I16 => parse_number!(i16, I16),
            Self::I32 => parse_number!(i32, I32),
            Self::I64 => parse_number!(i64, I64),
            Self::I128 => parse_number!(i128, I128),
            Self::Isize => parse_number!(isize, Isize),
            Self::F32 => {
                let value = input
                    .parse::<f32>()
                    .map_err(|_| PromptError::InvalidNumber)?;
                if !value.is_finite() {
                    return Err(PromptError::InvalidNumber);
                }
                Ok(SettingValue::F32(value))
            }
            Self::F64 => {
                let value = input
                    .parse::<f64>()
                    .map_err(|_| PromptError::InvalidNumber)?;
                if !value.is_finite() {
                    return Err(PromptError::InvalidNumber);
                }
                Ok(SettingValue::F64(value))
            }
        }
    }
}

/// Inclusive numeric bounds. Both endpoints must have the same concrete
/// numeric variant; no implicit casts are performed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NumericRange {
    min: SettingValue,
    max: SettingValue,
}

impl NumericRange {
    pub fn new(min: SettingValue, max: SettingValue) -> Result<Self, PromptBuildError> {
        let min_kind = NumberKind::from_value(min).ok_or(PromptBuildError::TypeMismatch)?;
        let max_kind = NumberKind::from_value(max).ok_or(PromptBuildError::TypeMismatch)?;
        if min_kind != max_kind {
            return Err(PromptBuildError::TypeMismatch);
        }
        match compare_numbers(min, max) {
            Some(Ordering::Greater) | None => Err(PromptBuildError::InvalidRange),
            Some(_) => Ok(Self { min, max }),
        }
    }

    pub const fn min(self) -> SettingValue {
        self.min
    }

    pub const fn max(self) -> SettingValue {
        self.max
    }

    pub fn contains(self, value: SettingValue) -> bool {
        matches!(compare_numbers(value, self.min), Some(Ordering::Greater | Ordering::Equal))
            && matches!(compare_numbers(value, self.max), Some(Ordering::Less | Ordering::Equal))
    }
}

fn compare_numbers(left: SettingValue, right: SettingValue) -> Option<Ordering> {
    macro_rules! compare_pair {
        ($left:expr, $right:expr) => {
            Some($left.partial_cmp(&$right)?)
        };
    }

    match (left, right) {
        (SettingValue::U8(a), SettingValue::U8(b)) => compare_pair!(a, b),
        (SettingValue::U16(a), SettingValue::U16(b)) => compare_pair!(a, b),
        (SettingValue::U32(a), SettingValue::U32(b)) => compare_pair!(a, b),
        (SettingValue::U64(a), SettingValue::U64(b)) => compare_pair!(a, b),
        (SettingValue::U128(a), SettingValue::U128(b)) => compare_pair!(a, b),
        (SettingValue::Usize(a), SettingValue::Usize(b)) => compare_pair!(a, b),
        (SettingValue::I8(a), SettingValue::I8(b)) => compare_pair!(a, b),
        (SettingValue::I16(a), SettingValue::I16(b)) => compare_pair!(a, b),
        (SettingValue::I32(a), SettingValue::I32(b)) => compare_pair!(a, b),
        (SettingValue::I64(a), SettingValue::I64(b)) => compare_pair!(a, b),
        (SettingValue::I128(a), SettingValue::I128(b)) => compare_pair!(a, b),
        (SettingValue::Isize(a), SettingValue::Isize(b)) => compare_pair!(a, b),
        (SettingValue::F32(a), SettingValue::F32(b)) => compare_pair!(a, b),
        (SettingValue::F64(a), SettingValue::F64(b)) => compare_pair!(a, b),
        _ => None,
    }
}

/// Validation rules for free-form string input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StringRules {
    allow_empty: bool,
    max_chars: Option<usize>,
}

impl Default for StringRules {
    fn default() -> Self {
        Self {
            allow_empty: true,
            max_chars: None,
        }
    }
}

impl StringRules {
    pub const fn new(allow_empty: bool, max_chars: Option<usize>) -> Self {
        Self {
            allow_empty,
            max_chars,
        }
    }

    pub const fn allow_empty(self) -> bool {
        self.allow_empty
    }

    pub const fn max_chars(self) -> Option<usize> {
        self.max_chars
    }

    fn validate(self, value: &str) -> Result<(), PromptError> {
        if !self.allow_empty && value.is_empty() {
            return Err(PromptError::EmptyString);
        }
        if self.max_chars.is_some_and(|max| value.chars().count() > max) {
            return Err(PromptError::TooLong);
        }
        Ok(())
    }
}

/// One option in a choice prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChoiceOption {
    id: ChoiceId,
    label: String,
    description: Option<String>,
}

impl ChoiceOption {
    pub fn new(id: ChoiceId, label: impl Into<String>) -> Self {
        Self {
            id,
            label: label.into(),
            description: None,
        }
    }

    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub const fn id(&self) -> ChoiceId {
        self.id
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptBuildError {
    TypeMismatch,
    InvalidRange,
    InitialOutOfRange,
    InvalidInitialNumber,
    EmptyChoices,
    DuplicateChoice(ChoiceId),
    UnknownInitialChoice(ChoiceId),
}

/// Errors reported when committing an active prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptError {
    InvalidNumber,
    OutOfRange,
    EmptyString,
    TooLong,
    NoSuggestionSelected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptStartError {
    AlreadyActive,
    IdExhausted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptUpdateError {
    NoActivePrompt,
    StalePrompt,
    NotAStringPrompt,
}

/// A prompt definition and its initial edit buffer.
#[derive(Debug, Clone)]
pub struct Prompt {
    label: String,
    kind: PromptKind,
}

impl Prompt {
    pub fn boolean(label: impl Into<String>, initial: bool) -> Self {
        Self {
            label: label.into(),
            kind: PromptKind::Boolean { value: initial },
        }
    }

    pub fn number(
        label: impl Into<String>,
        kind: NumberKind,
        initial: SettingValue,
        range: Option<NumericRange>,
    ) -> Result<Self, PromptBuildError> {
        if !kind.matches(initial) {
            return Err(PromptBuildError::TypeMismatch);
        }
        if let Some(range) = range {
            if !kind.matches(range.min) || !kind.matches(range.max) {
                return Err(PromptBuildError::TypeMismatch);
            }
            if !range.contains(initial) {
                return Err(PromptBuildError::InitialOutOfRange);
            }
        }
        let input = kind.format(initial);
        if kind.parse(&input).is_err() {
            return Err(PromptBuildError::InvalidInitialNumber);
        }
        Ok(Self {
            label: label.into(),
            kind: PromptKind::Number(NumberPrompt {
                kind,
                range,
                buffer: input.chars().collect(),
                cursor: input.chars().count(),
            }),
        })
    }

    pub fn string(
        label: impl Into<String>,
        initial: impl Into<String>,
        rules: StringRules,
    ) -> Self {
        let initial = initial.into();
        let cursor = initial.chars().count();
        Self {
            label: label.into(),
            kind: PromptKind::String(StringPrompt {
                buffer: initial.chars().collect(),
                cursor,
                suggestions: Vec::new(),
                selected: 0,
                rules,
            }),
        }
    }

    pub fn choice(
        label: impl Into<String>,
        options: Vec<ChoiceOption>,
        initial: ChoiceId,
    ) -> Result<Self, PromptBuildError> {
        if options.is_empty() {
            return Err(PromptBuildError::EmptyChoices);
        }
        for (index, option) in options.iter().enumerate() {
            if options[..index].iter().any(|previous| previous.id == option.id) {
                return Err(PromptBuildError::DuplicateChoice(option.id));
            }
        }
        let Some(selected) = options.iter().position(|option| option.id == initial) else {
            return Err(PromptBuildError::UnknownInitialChoice(initial));
        };
        Ok(Self {
            label: label.into(),
            kind: PromptKind::Choice(ChoicePrompt { options, selected }),
        })
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    fn set_suggestions(&mut self, suggestions: Vec<String>) -> Result<(), PromptUpdateError> {
        let PromptKind::String(prompt) = &mut self.kind else {
            return Err(PromptUpdateError::NotAStringPrompt);
        };
        prompt.suggestions = suggestions;
        prompt.selected = prompt.selected.min(prompt.suggestions.len());
        Ok(())
    }

    fn handle_text(&mut self, character: char) -> Result<bool, PromptError> {
        if character.is_control() {
            return Ok(false);
        }
        match &mut self.kind {
            PromptKind::Number(prompt) if is_number_input(character) => {
                prompt.insert(character);
                Ok(true)
            }
            PromptKind::String(prompt) => {
                if prompt.rules.max_chars().is_some_and(|max| {
                    prompt.buffer.len() >= max
                }) {
                    return Err(PromptError::TooLong);
                }
                prompt.insert(character);
                Ok(true)
            }
            PromptKind::Boolean { .. } | PromptKind::Choice(_) | PromptKind::Number(_) => Ok(false),
        }
    }

    fn handle_key(&mut self, chord: KeyChord) -> KeyEffect {
        if chord == KeyChord::plain(KeyCode::Enter) {
            return KeyEffect::Commit;
        }
        if chord == KeyChord::plain(KeyCode::Escape)
            || chord == KeyChord::alt(KeyCode::KeyG)
        {
            return KeyEffect::Cancel;
        }

        match &mut self.kind {
            PromptKind::Boolean { value } => {
                if chord == KeyChord::plain(KeyCode::KeyT)
                    || chord == KeyChord::plain(KeyCode::ArrowRight)
                {
                    *value = true;
                    KeyEffect::Pending
                } else if chord == KeyChord::plain(KeyCode::KeyF)
                    || chord == KeyChord::plain(KeyCode::ArrowLeft)
                {
                    *value = false;
                    KeyEffect::Pending
                } else if chord == KeyChord::plain(KeyCode::Space) {
                    *value = !*value;
                    KeyEffect::Pending
                } else {
                    KeyEffect::Ignored
                }
            }
            PromptKind::Number(prompt) => {
                if is_backspace(chord) {
                    prompt.backspace();
                    KeyEffect::Pending
                } else if chord == KeyChord::plain(KeyCode::Delete) {
                    prompt.delete();
                    KeyEffect::Pending
                } else if chord == KeyChord::plain(KeyCode::ArrowLeft) {
                    prompt.move_left();
                    KeyEffect::Pending
                } else if chord == KeyChord::plain(KeyCode::ArrowRight) {
                    prompt.move_right();
                    KeyEffect::Pending
                } else if chord == KeyChord::plain(KeyCode::Home) {
                    prompt.cursor = 0;
                    KeyEffect::Pending
                } else if chord == KeyChord::plain(KeyCode::End) {
                    prompt.cursor = prompt.buffer.len();
                    KeyEffect::Pending
                } else {
                    KeyEffect::Ignored
                }
            }
            PromptKind::String(prompt) => {
                if is_backspace(chord) {
                    prompt.backspace();
                    KeyEffect::Pending
                } else if chord == KeyChord::plain(KeyCode::Delete) {
                    prompt.delete();
                    KeyEffect::Pending
                } else if chord == KeyChord::plain(KeyCode::ArrowLeft) {
                    prompt.move_left();
                    KeyEffect::Pending
                } else if chord == KeyChord::plain(KeyCode::ArrowRight) {
                    prompt.move_right();
                    KeyEffect::Pending
                } else if chord == KeyChord::plain(KeyCode::Home) {
                    prompt.cursor = 0;
                    KeyEffect::Pending
                } else if chord == KeyChord::plain(KeyCode::End) {
                    prompt.cursor = prompt.buffer.len();
                    KeyEffect::Pending
                } else if chord == KeyChord::plain(KeyCode::ArrowDown)
                    || chord == KeyChord::plain(KeyCode::Tab)
                {
                    prompt.select_next();
                    KeyEffect::Pending
                } else if chord == KeyChord::plain(KeyCode::ArrowUp) {
                    prompt.select_previous();
                    KeyEffect::Pending
                } else if chord == KeyChord::alt(KeyCode::Space) {
                    match prompt.accept_selected_suggestion() {
                        Ok(()) => KeyEffect::Pending,
                        Err(error) => KeyEffect::Rejected(error),
                    }
                } else {
                    KeyEffect::Ignored
                }
            }
            PromptKind::Choice(prompt) => {
                if chord == KeyChord::plain(KeyCode::ArrowDown)
                    || chord == KeyChord::plain(KeyCode::KeyJ)
                {
                    prompt.selected = (prompt.selected + 1).min(prompt.options.len() - 1);
                    KeyEffect::Pending
                } else if chord == KeyChord::plain(KeyCode::ArrowUp)
                    || chord == KeyChord::plain(KeyCode::KeyK)
                {
                    prompt.selected = prompt.selected.saturating_sub(1);
                    KeyEffect::Pending
                } else {
                    KeyEffect::Ignored
                }
            }
        }
    }

    fn commit_value(&self) -> Result<PromptValue, PromptError> {
        match &self.kind {
            PromptKind::Boolean { value } => Ok(PromptValue::Bool(*value)),
            PromptKind::Number(prompt) => {
                let value = prompt.kind.parse(&prompt.text())?;
                if prompt.range.is_some_and(|range| !range.contains(value)) {
                    return Err(PromptError::OutOfRange);
                }
                Ok(PromptValue::Number(value))
            }
            PromptKind::String(prompt) => {
                let value = prompt.selected_value();
                prompt.rules.validate(&value)?;
                Ok(PromptValue::String(value))
            }
            PromptKind::Choice(prompt) => {
                let option = &prompt.options[prompt.selected];
                Ok(PromptValue::Choice(option.id))
            }
        }
    }

    fn snapshot(&self, id: PromptId, target: Option<ObjectPath>, error: Option<PromptError>) -> PromptSnapshot {
        let kind = match &self.kind {
            PromptKind::Boolean { value } => PromptSnapshotKind::Boolean { value: *value },
            PromptKind::Number(prompt) => PromptSnapshotKind::Number {
                input: prompt.text(),
                cursor: prompt.cursor,
                number_kind: prompt.kind,
                range: prompt.range,
            },
            PromptKind::String(prompt) => PromptSnapshotKind::String {
                input: prompt.text(),
                cursor: prompt.cursor,
                selected_index: prompt.selected,
                suggestion_count: prompt.suggestions.len(),
                suggestions: prompt
                    .suggestions
                    .iter()
                    .enumerate()
                    .map(|(index, value)| PromptSuggestion {
                        value: value.clone(),
                        selected: prompt.selected == index + 1,
                    })
                    .collect(),
            },
            PromptKind::Choice(prompt) => PromptSnapshotKind::Choice {
                selected_index: prompt.selected,
                selected: prompt.options[prompt.selected].id,
                options: prompt.options.clone(),
            },
        };
        PromptSnapshot {
            id,
            label: self.label.clone(),
            target,
            kind,
            error,
        }
    }
}

#[derive(Debug, Clone)]
enum PromptKind {
    Boolean { value: bool },
    Number(NumberPrompt),
    String(StringPrompt),
    Choice(ChoicePrompt),
}

#[derive(Debug, Clone)]
struct NumberPrompt {
    kind: NumberKind,
    range: Option<NumericRange>,
    buffer: Vec<char>,
    cursor: usize,
}

impl NumberPrompt {
    fn text(&self) -> String {
        self.buffer.iter().collect()
    }

    fn insert(&mut self, character: char) {
        self.buffer.insert(self.cursor, character);
        self.cursor += 1;
    }

    fn backspace(&mut self) {
        if self.cursor > 0 {
            self.buffer.remove(self.cursor - 1);
            self.cursor -= 1;
        }
    }

    fn delete(&mut self) {
        if self.cursor < self.buffer.len() {
            self.buffer.remove(self.cursor);
        }
    }

    fn move_left(&mut self) {
        self.cursor = self.cursor.saturating_sub(1);
    }

    fn move_right(&mut self) {
        self.cursor = (self.cursor + 1).min(self.buffer.len());
    }
}

#[derive(Debug, Clone)]
struct StringPrompt {
    buffer: Vec<char>,
    cursor: usize,
    suggestions: Vec<String>,
    /// Zero means the raw input itself. Values 1..=N select suggestions 0..N-1.
    selected: usize,
    rules: StringRules,
}

impl StringPrompt {
    fn text(&self) -> String {
        self.buffer.iter().collect()
    }

    fn selected_value(&self) -> String {
        if self.selected == 0 {
            self.text()
        } else {
            self.suggestions[self.selected - 1].clone()
        }
    }

    fn insert(&mut self, character: char) {
        self.buffer.insert(self.cursor, character);
        self.cursor += 1;
        self.selected = 0;
    }

    fn backspace(&mut self) {
        if self.cursor > 0 {
            self.buffer.remove(self.cursor - 1);
            self.cursor -= 1;
            self.selected = 0;
        }
    }

    fn delete(&mut self) {
        if self.cursor < self.buffer.len() {
            self.buffer.remove(self.cursor);
            self.selected = 0;
        }
    }

    fn move_left(&mut self) {
        self.cursor = self.cursor.saturating_sub(1);
    }

    fn move_right(&mut self) {
        self.cursor = (self.cursor + 1).min(self.buffer.len());
    }

    fn select_next(&mut self) {
        self.selected = (self.selected + 1).min(self.suggestions.len());
    }

    fn select_previous(&mut self) {
        self.selected = self.selected.saturating_sub(1);
    }

    fn accept_selected_suggestion(&mut self) -> Result<(), PromptError> {
        if self.selected == 0 {
            return Err(PromptError::NoSuggestionSelected);
        }
        let value = &self.suggestions[self.selected - 1];
        self.rules.validate(value)?;
        self.buffer = value.chars().collect();
        self.cursor = self.buffer.len();
        self.selected = 0;
        Ok(())
    }
}

#[derive(Debug, Clone)]
struct ChoicePrompt {
    options: Vec<ChoiceOption>,
    selected: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PromptValue {
    Bool(bool),
    Number(SettingValue),
    String(String),
    Choice(ChoiceId),
}

/// Successful prompt result. The target is the path captured when the prompt
/// was opened; consumers must re-resolve it before applying the value.
#[derive(Debug, Clone, PartialEq)]
pub struct PromptResult {
    pub id: PromptId,
    pub target: Option<ObjectPath>,
    pub value: PromptValue,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PromptOutcome {
    Pending,
    Ignored,
    Committed(PromptResult),
    Cancelled {
        id: PromptId,
        target: Option<ObjectPath>,
    },
    Rejected(PromptError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptSuggestion {
    pub value: String,
    pub selected: bool,
}

/// Renderer-facing snapshot; it contains values, never mutable prompt state.
#[derive(Debug, Clone, PartialEq)]
pub struct PromptSnapshot {
    pub id: PromptId,
    pub label: String,
    pub target: Option<ObjectPath>,
    pub kind: PromptSnapshotKind,
    pub error: Option<PromptError>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PromptSnapshotKind {
    Boolean {
        value: bool,
    },
    Number {
        input: String,
        cursor: usize,
        number_kind: NumberKind,
        range: Option<NumericRange>,
    },
    String {
        input: String,
        cursor: usize,
        /// Zero is raw input; 1..=suggestion_count are completion candidates.
        selected_index: usize,
        suggestion_count: usize,
        suggestions: Vec<PromptSuggestion>,
    },
    Choice {
        selected_index: usize,
        selected: ChoiceId,
        options: Vec<ChoiceOption>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyEffect {
    Pending,
    Ignored,
    Rejected(PromptError),
    Commit,
    Cancel,
}

#[derive(Debug)]
struct PromptSession {
    id: PromptId,
    target: Option<ObjectPath>,
    prompt: Prompt,
    error: Option<PromptError>,
}

/// Owns at most one active prompt and its edit/selection state.
#[derive(Debug)]
pub struct PromptEngine {
    active: Option<PromptSession>,
    next_id: u64,
}

impl Default for PromptEngine {
    fn default() -> Self {
        Self {
            active: None,
            next_id: 1,
        }
    }
}

impl PromptEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_active(&self) -> bool {
        self.active.is_some()
    }

    pub fn active_id(&self) -> Option<PromptId> {
        self.active.as_ref().map(|session| session.id)
    }

    pub fn begin(
        &mut self,
        prompt: Prompt,
        target: Option<ObjectPath>,
    ) -> Result<PromptId, PromptStartError> {
        if self.active.is_some() {
            return Err(PromptStartError::AlreadyActive);
        }
        let id = PromptId(self.next_id);
        self.next_id = self.next_id.checked_add(1).ok_or(PromptStartError::IdExhausted)?;
        self.active = Some(PromptSession {
            id,
            target,
            prompt,
            error: None,
        });
        Ok(id)
    }

    pub fn snapshot(&self) -> Option<PromptSnapshot> {
        let session = self.active.as_ref()?;
        Some(session.prompt.snapshot(
            session.id,
            session.target.clone(),
            session.error,
        ))
    }

    /// Replace the completion candidates for the current string prompt.
    /// Selection is kept if still valid, otherwise clamped to raw input or the
    /// last remaining suggestion.
    pub fn set_suggestions(
        &mut self,
        id: PromptId,
        suggestions: Vec<String>,
    ) -> Result<(), PromptUpdateError> {
        let session = self.active.as_mut().ok_or(PromptUpdateError::NoActivePrompt)?;
        if session.id != id {
            return Err(PromptUpdateError::StalePrompt);
        }
        session.prompt.set_suggestions(suggestions)?;
        session.error = None;
        Ok(())
    }

    /// Supply a Unicode text-input character. Physical key events should be
    /// routed separately through `handle_key`.
    pub fn handle_text(&mut self, character: char) -> PromptOutcome {
        let Some(session) = self.active.as_mut() else {
            return PromptOutcome::Ignored;
        };
        match session.prompt.handle_text(character) {
            Ok(true) => {
                session.error = None;
                PromptOutcome::Pending
            }
            Ok(false) => PromptOutcome::Ignored,
            Err(error) => {
                session.error = Some(error);
                PromptOutcome::Rejected(error)
            }
        }
    }

    /// Handle a non-repeating key-down event. Text is supplied separately so
    /// input remains independent of the keyboard layout and text composer.
    pub fn handle_key(&mut self, chord: KeyChord) -> PromptOutcome {
        let effect = {
            let Some(session) = self.active.as_mut() else {
                return PromptOutcome::Ignored;
            };
            session.prompt.handle_key(chord)
        };

        match effect {
            KeyEffect::Pending => {
                if let Some(session) = self.active.as_mut() {
                    session.error = None;
                }
                PromptOutcome::Pending
            }
            KeyEffect::Ignored => PromptOutcome::Ignored,
            KeyEffect::Rejected(error) => {
                if let Some(session) = self.active.as_mut() {
                    session.error = Some(error);
                }
                PromptOutcome::Rejected(error)
            }
            KeyEffect::Commit => self.commit(),
            KeyEffect::Cancel => self.cancel(),
        }
    }

    pub fn cancel(&mut self) -> PromptOutcome {
        let Some(session) = self.active.take() else {
            return PromptOutcome::Ignored;
        };
        PromptOutcome::Cancelled {
            id: session.id,
            target: session.target,
        }
    }

    fn commit(&mut self) -> PromptOutcome {
        let Some(session) = self.active.as_mut() else {
            return PromptOutcome::Ignored;
        };
        let value = match session.prompt.commit_value() {
            Ok(value) => value,
            Err(error) => {
                session.error = Some(error);
                return PromptOutcome::Rejected(error);
            }
        };
        let session = self.active.take().expect("active prompt was just validated");
        PromptOutcome::Committed(PromptResult {
            id: session.id,
            target: session.target,
            value,
        })
    }
}

fn is_number_input(character: char) -> bool {
    character.is_ascii_digit() || matches!(character, '-' | '+' | '.' | 'e' | 'E')
}

fn is_backspace(chord: KeyChord) -> bool {
    chord == KeyChord::plain(KeyCode::Backspace)
        || chord == KeyChord::new(
            KeyCode::KeyQ,
            KeyModifiers {
                ctrl: false,
                alt: true,
                shift: false,
            },
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn key(key: KeyCode) -> KeyChord {
        KeyChord::plain(key)
    }

    fn text(engine: &mut PromptEngine, value: &str) {
        for character in value.chars() {
            assert_eq!(engine.handle_text(character), PromptOutcome::Pending);
        }
    }

    #[test]
    fn boolean_prompt_changes_value_and_commits() {
        let mut engine = PromptEngine::new();
        engine
            .begin(Prompt::boolean("Enabled", false), None)
            .unwrap();
        assert_eq!(
            engine.handle_key(key(KeyCode::KeyT)),
            PromptOutcome::Pending
        );
        assert_eq!(
            engine.handle_key(key(KeyCode::Enter)),
            PromptOutcome::Committed(PromptResult {
                id: PromptId(1),
                target: None,
                value: PromptValue::Bool(true),
            })
        );
        assert!(!engine.is_active());
    }

    #[test]
    fn numeric_prompt_preserves_native_type_and_rejects_out_of_range() {
        let range = NumericRange::new(SettingValue::F32(0.0), SettingValue::F32(1.0)).unwrap();
        let prompt = Prompt::number(
            "Multiplier",
            NumberKind::F32,
            SettingValue::F32(0.5),
            Some(range),
        )
        .unwrap();
        let mut engine = PromptEngine::new();
        engine.begin(prompt, None).unwrap();

        engine.handle_key(key(KeyCode::Home));
        for _ in 0..3 {
            engine.handle_key(key(KeyCode::Delete));
        }
        text(&mut engine, "1.5");
        assert_eq!(
            engine.handle_key(key(KeyCode::Enter)),
            PromptOutcome::Rejected(PromptError::OutOfRange)
        );
        assert!(matches!(
            engine.snapshot().unwrap().kind,
            PromptSnapshotKind::Number { ref input, .. } if input == "1.5"
        ));

        engine.handle_key(key(KeyCode::Home));
        for _ in 0..3 {
            engine.handle_key(key(KeyCode::Delete));
        }
        text(&mut engine, "0.75");
        assert_eq!(
            engine.handle_key(key(KeyCode::Enter)),
            PromptOutcome::Committed(PromptResult {
                id: PromptId(1),
                target: None,
                value: PromptValue::Number(SettingValue::F32(0.75)),
            })
        );
    }

    #[test]
    fn numeric_prompt_rejects_variant_mismatch_and_non_finite_values() {
        let range = NumericRange::new(SettingValue::F32(0.0), SettingValue::F32(2.0)).unwrap();
        assert_eq!(
            Prompt::number("Value", NumberKind::F32, SettingValue::F64(1.0), Some(range))
                .unwrap_err(),
            PromptBuildError::TypeMismatch
        );

        let mut engine = PromptEngine::new();
        engine
            .begin(
                Prompt::number("Value", NumberKind::F32, SettingValue::F32(1.0), None)
                    .unwrap(),
                None,
            )
            .unwrap();
        engine.handle_key(key(KeyCode::Home));
        engine.handle_key(key(KeyCode::Delete));
        text(&mut engine, "1e999");
        assert_eq!(
            engine.handle_key(key(KeyCode::Enter)),
            PromptOutcome::Rejected(PromptError::InvalidNumber)
        );
    }

    #[test]
    fn string_raw_input_is_selection_zero_and_suggestions_are_one_based() {
        let mut engine = PromptEngine::new();
        let id = engine
            .begin(
                Prompt::string("Select player", "Ste", StringRules::new(false, Some(32))),
                None,
            )
            .unwrap();
        engine
            .set_suggestions(
                id,
                vec!["Steve".into(), "Stephen".into(), "Steveman".into()],
            )
            .unwrap();

        let snapshot = engine.snapshot().unwrap();
        match snapshot.kind {
            PromptSnapshotKind::String {
                selected_index,
                suggestion_count,
                suggestions,
                ..
            } => {
                assert_eq!(selected_index, 0);
                assert_eq!(suggestion_count, 3);
                assert!(!suggestions[0].selected);
            }
            other => panic!("unexpected prompt snapshot: {other:?}"),
        }

        engine.handle_key(key(KeyCode::ArrowDown));
        let snapshot = engine.snapshot().unwrap();
        match snapshot.kind {
            PromptSnapshotKind::String {
                selected_index,
                suggestions,
                ..
            } => {
                assert_eq!(selected_index, 1);
                assert!(suggestions[0].selected);
            }
            other => panic!("unexpected prompt snapshot: {other:?}"),
        }

        assert_eq!(
            engine.handle_key(key(KeyCode::Enter)),
            PromptOutcome::Committed(PromptResult {
                id,
                target: None,
                value: PromptValue::String("Steve".into()),
            })
        );
    }

    #[test]
    fn string_prompt_can_commit_raw_input_when_no_candidate_is_selected() {
        let mut engine = PromptEngine::new();
        let id = engine
            .begin(
                Prompt::string("Player", "Ste", StringRules::default()),
                None,
            )
            .unwrap();
        engine
            .set_suggestions(id, vec!["Steve".into(), "Stephen".into()])
            .unwrap();
        assert_eq!(
            engine.handle_key(key(KeyCode::Enter)),
            PromptOutcome::Committed(PromptResult {
                id,
                target: None,
                value: PromptValue::String("Ste".into()),
            })
        );
    }

    #[test]
    fn string_prompt_alt_q_backspaces_and_alt_space_accepts_completion() {
        let mut engine = PromptEngine::new();
        let id = engine
            .begin(
                Prompt::string("Player", "Ste", StringRules::default()),
                None,
            )
            .unwrap();
        engine
            .set_suggestions(id, vec!["Steve".into(), "Stephen".into()])
            .unwrap();
        engine.handle_key(key(KeyCode::ArrowDown));
        assert_eq!(
            engine.handle_key(KeyChord::alt(KeyCode::Space)),
            PromptOutcome::Pending
        );
        assert!(matches!(
            engine.snapshot().unwrap().kind,
            PromptSnapshotKind::String { ref input, selected_index: 0, .. } if input == "Steve"
        ));

        engine.handle_key(key(KeyCode::End));
        assert_eq!(
            engine.handle_key(KeyChord::alt(KeyCode::KeyQ)),
            PromptOutcome::Pending
        );
        assert!(matches!(
            engine.snapshot().unwrap().kind,
            PromptSnapshotKind::String { ref input, .. } if input == "Stev"
        ));
    }

    #[test]
    fn string_cursor_editing_counts_unicode_scalar_values() {
        let mut engine = PromptEngine::new();
        engine
            .begin(Prompt::string("Name", "猫a", StringRules::default()), None)
            .unwrap();
        engine.handle_key(key(KeyCode::Home));
        engine.handle_text('犬');
        engine.handle_key(key(KeyCode::ArrowRight));
        engine.handle_key(key(KeyCode::Delete));
        assert!(matches!(
            engine.snapshot().unwrap().kind,
            PromptSnapshotKind::String { ref input, cursor: 2, .. } if input == "犬猫"
        ));
    }

    #[test]
    fn choice_prompt_navigates_and_returns_choice_identity() {
        let options = vec![
            ChoiceOption::new(ChoiceId::new(10), "Toggle"),
            ChoiceOption::new(ChoiceId::new(20), "Hold"),
        ];
        let mut engine = PromptEngine::new();
        engine
            .begin(
                Prompt::choice("Bind mode", options, ChoiceId::new(10)).unwrap(),
                None,
            )
            .unwrap();
        engine.handle_key(key(KeyCode::ArrowDown));
        assert_eq!(
            engine.handle_key(key(KeyCode::Enter)),
            PromptOutcome::Committed(PromptResult {
                id: PromptId(1),
                target: None,
                value: PromptValue::Choice(ChoiceId::new(20)),
            })
        );
    }

    #[test]
    fn prompt_cancellation_returns_captured_target_without_committing() {
        let target = ObjectPath::root();
        let mut engine = PromptEngine::new();
        let id = engine
            .begin(Prompt::string("Name", "old", StringRules::default()), Some(target.clone()))
            .unwrap();
        text(&mut engine, "new");
        assert_eq!(
            engine.handle_key(key(KeyCode::Escape)),
            PromptOutcome::Cancelled {
                id,
                target: Some(target),
            }
        );
        assert!(!engine.is_active());
    }

    #[test]
    fn prompt_engine_rejects_parallel_sessions_and_stale_suggestion_updates() {
        let mut engine = PromptEngine::new();
        let id = engine
            .begin(Prompt::string("Name", "", StringRules::default()), None)
            .unwrap();
        assert_eq!(
            engine.begin(Prompt::boolean("Enabled", false), None),
            Err(PromptStartError::AlreadyActive)
        );
        assert_eq!(
            engine.set_suggestions(PromptId(id.get() + 1), vec![]),
            Err(PromptUpdateError::StalePrompt)
        );
    }

    #[test]
    fn invalid_empty_string_remains_open_for_correction() {
        let mut engine = PromptEngine::new();
        engine
            .begin(
                Prompt::string("Name", "", StringRules::new(false, None)),
                None,
            )
            .unwrap();
        assert_eq!(
            engine.handle_key(key(KeyCode::Enter)),
            PromptOutcome::Rejected(PromptError::EmptyString)
        );
        assert!(engine.is_active());
        engine.handle_text('x');
        assert!(matches!(
            engine.handle_key(key(KeyCode::Enter)),
            PromptOutcome::Committed(PromptResult { value: PromptValue::String(value), .. }) if value == "x"
        ));
    }

}
