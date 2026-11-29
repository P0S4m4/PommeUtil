use std::ops::Range;

use winit::keyboard::KeyCode;

use crate::hck::{
    ModuleManager,
    objects::{ObjectId, ObjectKind, ObjectResolver, ObjectValue},
    settings::{SettingKind, SettingValue, ValueRange},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptOpenError {
    UnknownObject,
    NotEditable,
    UnsupportedValue,
}

impl PromptOpenError {
    pub fn message(self) -> &'static str {
        match self {
            Self::UnknownObject => "Object no longer exists",
            Self::NotEditable => "Object is not editable",
            Self::UnsupportedValue => "Unsupported prompt value",
        }
    }
}

// =============================================================
// Prompt rendering data
// =============================================================

#[derive(Debug, Clone, Copy)]
pub(super) enum PromptSegmentKind {
    Label,
    Input,
    Digit,
    Minus,
    Point,
    Cursor,
    Error,
}

#[derive(Debug, Clone)]
pub(super) struct PromptSegment {
    pub text: String,
    pub kind: PromptSegmentKind,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct PromptHint {
    pub key: &'static str,
    pub name: &'static str,
}

// =============================================================
// Prompt hints
// =============================================================

const COMMON_HINTS: &[PromptHint] = &[
    PromptHint {
        key: "Alt+Q",
        name: "Backspace",
    },
    PromptHint {
        key: "Alt+Shift+Q",
        name: "Clear input",
    },
    PromptHint {
        key: "Alt+Space",
        name: "Submit",
    },
    PromptHint {
        key: "Shift+/",
        name: "Toggle hints",
    },
];

const INTEGER_HINTS: &[PromptHint] = &[
    PromptHint {
        key: "m",
        name: "Switch sign",
    },
    PromptHint {
        key: "Alt+Q",
        name: "Backspace",
    },
    PromptHint {
        key: "Alt+Shift+Q",
        name: "Clear input",
    },
    PromptHint {
        key: "Alt+Space",
        name: "Submit",
    },
    PromptHint {
        key: "Shift+/",
        name: "Toggle hints",
    },
];

const FLOAT_HINTS: &[PromptHint] = &[
    PromptHint {
        key: "m",
        name: "Switch sign",
    },
    PromptHint {
        key: ".",
        name: "Set point",
    },
    PromptHint {
        key: "Alt+Q",
        name: "Backspace",
    },
    PromptHint {
        key: "Alt+Shift+Q",
        name: "Clear input",
    },
    PromptHint {
        key: "Alt+Space",
        name: "Submit",
    },
    PromptHint {
        key: "Shift+/",
        name: "Toggle hints",
    },
];

const FLOAT_RANGE_HINTS: &[PromptHint] = &[
    PromptHint {
        key: "m",
        name: "Switch sign",
    },
    PromptHint {
        key: ".",
        name: "Set point",
    },
    PromptHint {
        key: "Shift+.",
        name: "Range separator",
    },
    PromptHint {
        key: "Alt+Q",
        name: "Backspace",
    },
    PromptHint {
        key: "Alt+Shift+Q",
        name: "Clear input",
    },
    PromptHint {
        key: "Alt+Space",
        name: "Submit",
    },
    PromptHint {
        key: "Shift+/",
        name: "Toggle hints",
    },
];

const BOOL_HINTS: &[PromptHint] = &[
    PromptHint {
        key: "F",
        name: "True",
    },
    PromptHint {
        key: "J",
        name: "False",
    },
    PromptHint {
        key: "Alt+Space",
        name: "Submit",
    },
    PromptHint {
        key: "Shift+/",
        name: "Toggle hints",
    },
];

// =============================================================
// Prompt state
// =============================================================

/// One active editing session.
///
/// The target remains a typed ObjectId. The input String is only
/// a temporary editor buffer; committed values remain SettingValues.
pub struct PromptState {
    target: ObjectId,
    name: &'static str,
    kind: SettingKind,
    metadata: String,

    input: String,
    cursor: usize,

    error: Option<String>,
    show_hints: bool,
}

impl PromptState {
    pub fn open(
        manager: &ModuleManager,
        target: ObjectId,
    ) -> Result<Self, PromptOpenError> {
        let view = ObjectResolver
            .resolve(manager, target)
            .map_err(|_| PromptOpenError::UnknownObject)?;

        let ObjectKind::Setting {
            value_kind: Some(kind),
        } = view.kind
        else {
            return Err(PromptOpenError::UnsupportedValue);
        };

        // Boolean settings are normally toggleable rather than editable.
        // We still allow opening them as a prompt so F/J can select a value.
        let is_boolean = matches!(kind, SettingKind::Bool { .. });

        if !view.editable && !(is_boolean && view.toggleable) {
            return Err(PromptOpenError::NotEditable);
        }

        let input = match view.value {
            ObjectValue::Bool(value) => value.to_string(),

            ObjectValue::Integer(value) => value.to_string(),

            ObjectValue::Float(value) => value.to_string(),

            ObjectValue::IntegerRange(value) => {
                format!("{}..{}", value.min(), value.max())
            }

            ObjectValue::FloatRange(value) => {
                format!("{}..{}", value.min(), value.max())
            }

            ObjectValue::String(value) => value.to_owned(),

            _ => return Err(PromptOpenError::UnsupportedValue),
        };

        let metadata = describe_kind(kind);
        let cursor = input.len();

        Ok(Self {
            target,
            name: view.name,
            kind,
            metadata,
            input,
            cursor,
            error: None,
            show_hints: true,
        })
    }

    pub fn target(&self) -> ObjectId {
        self.target
    }

    pub fn name(&self) -> &'static str {
        self.name
    }

    pub fn set_error(&mut self, error: impl Into<String>) {
        self.error = Some(error.into());
    }

    pub fn hints(&self) -> &'static [PromptHint] {
        if !self.show_hints {
            return &[];
        }

        match self.kind {
            SettingKind::Bool { .. } => BOOL_HINTS,

            SettingKind::Integer { .. }
            | SettingKind::IntegerRange { .. } => INTEGER_HINTS,

            SettingKind::Float { .. } => FLOAT_HINTS,

            SettingKind::FloatRange { .. } => FLOAT_RANGE_HINTS,

            SettingKind::String { .. } => COMMON_HINTS,

            SettingKind::Choice { .. }
            | SettingKind::ChoiceList { .. } => COMMON_HINTS,
        }
    }

    pub fn toggle_hints(&mut self) {
        self.show_hints = !self.show_hints;
    }

    // ---------------------------------------------------------
    // Input
    // ---------------------------------------------------------

    pub fn insert_text(&mut self, text: &str) {
        let text: String = text
            .chars()
            .filter(|character| self.accepts_character(*character))
            .collect();

        if text.is_empty() {
            return;
        }

        self.input.insert_str(self.cursor, &text);
        self.cursor += text.len();
        self.error = None;
    }

    fn accepts_character(&self, character: char) -> bool {
        if character.is_control() {
            return false;
        }

        match self.kind {
            SettingKind::Integer { .. } => {
                character.is_ascii_digit() || character == '-'
            }

            SettingKind::Float { .. } => {
                character.is_ascii_digit()
                    || character == '-'
                    || character == '.'
            }

            SettingKind::IntegerRange { .. }
            | SettingKind::FloatRange { .. } => {
                character.is_ascii_digit()
                    || character == '-'
                    || character == '.'
            }

            SettingKind::Bool { .. } => {
                character.is_ascii_alphabetic()
            }

            SettingKind::String { .. } => true,

            _ => false,
        }
    }

    pub fn backspace(&mut self) {
        if self.cursor == 0 {
            return;
        }

        let previous = self.input[..self.cursor]
            .char_indices()
            .next_back()
            .map(|(index, _)| index)
            .unwrap_or(0);

        self.input.replace_range(previous..self.cursor, "");
        self.cursor = previous;
        self.error = None;
    }

    pub fn clear_input(&mut self) {
        self.input.clear();
        self.cursor = 0;
        self.error = None;
    }

    fn delete_forward(&mut self) {
        let Some((offset, character)) =
            self.input[self.cursor..].char_indices().next()
        else {
            return;
        };

        let start = self.cursor + offset;
        let end = start + character.len_utf8();

        self.input.replace_range(start..end, "");
        self.error = None;
    }

    fn move_cursor_left(&mut self) {
        if let Some((index, _)) =
            self.input[..self.cursor].char_indices().next_back()
        {
            self.cursor = index;
        }
    }

    fn move_cursor_right(&mut self) {
        if let Some((offset, character)) =
            self.input[self.cursor..].char_indices().next()
        {
            self.cursor += offset + character.len_utf8();
        }
    }

    // ---------------------------------------------------------
    // Numeric helpers
    // ---------------------------------------------------------

    fn is_integer(&self) -> bool {
        matches!(
            self.kind,
            SettingKind::Integer { .. }
                | SettingKind::IntegerRange { .. }
        )
    }

    fn is_float(&self) -> bool {
        matches!(
            self.kind,
            SettingKind::Float { .. }
                | SettingKind::FloatRange { .. }
        )
    }

    fn is_range(&self) -> bool {
        matches!(
            self.kind,
            SettingKind::IntegerRange { .. }
                | SettingKind::FloatRange { .. }
        )
    }

    fn active_numeric_segment(&self) -> Range<usize> {
        if self.is_range()
            && let Some(separator) = self.input.find("..")
        {
            let right_start = separator + 2;

            if self.cursor > separator {
                return right_start..self.input.len();
            }

            return 0..separator;
        }

        0..self.input.len()
    }

    /// Switches the sign of the currently edited number.
    ///
    /// For ranges, this affects the endpoint containing the cursor.
    pub fn toggle_sign(&mut self) {
        if !self.is_integer() && !self.is_float() {
            return;
        }

        let segment = self.active_numeric_segment();

        if self.input[segment.clone()].starts_with('-') {
            self.input.remove(segment.start);

            if self.cursor > segment.start {
                self.cursor -= 1;
            }
        } else {
            self.input.insert(segment.start, '-');

            if self.cursor < segment.start {
                self.cursor = segment.start + 1;
            } else {
                self.cursor += 1;
            }
        }

        self.error = None;
    }

    /// Inserts a decimal point into the numeric segment under the cursor.
    ///
    /// Repeated presses do not create multiple decimal points.
    pub fn set_point(&mut self) {
        if !self.is_float() {
            return;
        }

        let segment = self.active_numeric_segment();

        if self.input[segment.clone()].contains('.') {
            return;
        }

        let position = self.cursor.clamp(segment.start, segment.end);

        self.input.insert(position, '.');
        self.cursor = position + 1;
        self.error = None;
    }

    /// Inserts the `..` separator when reconstructing a float range.
    pub fn insert_range_separator(&mut self) {
        if !matches!(self.kind, SettingKind::FloatRange { .. }) {
            return;
        }

        if self.input.contains("..") {
            return;
        }

        self.input.insert_str(self.cursor, "..");
        self.cursor += 2;
        self.error = None;
    }

    fn set_boolean(&mut self, value: bool) {
        self.input = value.to_string();
        self.cursor = self.input.len();
        self.error = None;
    }

    // ---------------------------------------------------------
    // Key handling
    // ---------------------------------------------------------

    /// Handles prompt-local physical key bindings.
    ///
    /// Returns true when the key must not be inserted as text.
    pub fn handle_key(
        &mut self,
        key: KeyCode,
        repeat: bool,
        alt: bool,
        shift: bool,
    ) -> bool {
        if alt {
            return false;
        }

        match key {
            KeyCode::ArrowLeft => {
                self.move_cursor_left();
                true
            }

            KeyCode::ArrowRight => {
                self.move_cursor_right();
                true
            }

            KeyCode::Home => {
                self.cursor = 0;
                true
            }

            KeyCode::End => {
                self.cursor = self.input.len();
                true
            }

            KeyCode::Delete => {
                self.delete_forward();
                true
            }

            // Numeric sign binding.
            KeyCode::KeyM if !shift && (self.is_integer() || self.is_float()) => {
                if !repeat {
                    self.toggle_sign();
                }
                true
            }

            // Decimal point.
            KeyCode::Period if !shift && self.is_float() => {
                if !repeat {
                    self.set_point();
                }
                true
            }

            // Float range separator. Shift+. inserts two dots.
            KeyCode::Period
                if shift
                    && matches!(self.kind, SettingKind::FloatRange { .. }) =>
            {
                if !repeat {
                    self.insert_range_separator();
                }
                true
            }

            // Boolean choices.
            KeyCode::KeyF
                if !shift && matches!(self.kind, SettingKind::Bool { .. }) =>
            {
                if !repeat {
                    self.set_boolean(true);
                }
                true
            }

            KeyCode::KeyJ
                if !shift && matches!(self.kind, SettingKind::Bool { .. }) =>
            {
                if !repeat {
                    self.set_boolean(false);
                }
                true
            }

            _ => false,
        }
    }

    // ---------------------------------------------------------
    // Parsing and validation
    // ---------------------------------------------------------

    pub fn parse_value(&self) -> Result<SettingValue, &'static str> {
        match self.kind {
            SettingKind::Bool { .. } => {
                let value = self
                    .input
                    .trim()
                    .parse::<bool>()
                    .map_err(|_| "Expected true or false")?;

                Ok(SettingValue::Bool(value))
            }

            SettingKind::Integer { .. } => {
                let value = self
                    .input
                    .trim()
                    .parse::<i64>()
                    .map_err(|_| "Invalid integer")?;

                Ok(SettingValue::Integer(value))
            }

            SettingKind::Float { .. } => {
                let value = self
                    .input
                    .trim()
                    .parse::<f32>()
                    .map_err(|_| "Invalid number")?;

                if !value.is_finite() {
                    return Err("Number must be finite");
                }

                Ok(SettingValue::Float(value))
            }

            SettingKind::IntegerRange { .. } => {
                let value = parse_range::<i64>(&self.input)?;
                Ok(SettingValue::IntegerRange(value))
            }

            SettingKind::FloatRange { .. } => {
                let value = parse_range::<f32>(&self.input)?;

                if !value.min().is_finite() || !value.max().is_finite() {
                    return Err("Range values must be finite");
                }

                Ok(SettingValue::FloatRange(value))
            }

            SettingKind::String { .. } => {
                Ok(SettingValue::String(self.input.clone()))
            }

            _ => Err("This setting does not use a text prompt"),
        }
    }

    // ---------------------------------------------------------
    // Rendering
    // ---------------------------------------------------------

    pub fn display_line(&self) -> String {
        self.display_segments()
            .into_iter()
            .map(|segment| segment.text)
            .collect()
    }

    pub(super) fn display_segments(&self) -> Vec<PromptSegment> {
        let mut segments = Vec::new();

        segments.push(PromptSegment {
            text: format!("{} [{}]: ", self.name, self.metadata),
            kind: PromptSegmentKind::Label,
        });

        let mut cursor_inserted = false;

        for (index, character) in self.input.char_indices() {
            if index == self.cursor {
                segments.push(PromptSegment {
                    text: "|".to_owned(),
                    kind: PromptSegmentKind::Cursor,
                });

                cursor_inserted = true;
            }

            let kind = if self.is_integer() || self.is_float() {
                match character {
                    '-' => PromptSegmentKind::Minus,
                    '.' => PromptSegmentKind::Point,
                    character if character.is_ascii_digit() => {
                        PromptSegmentKind::Digit
                    }
                    _ => PromptSegmentKind::Input,
                }
            } else {
                PromptSegmentKind::Input
            };

            segments.push(PromptSegment {
                text: character.to_string(),
                kind,
            });
        }

        if !cursor_inserted {
            segments.push(PromptSegment {
                text: "|".to_owned(),
                kind: PromptSegmentKind::Cursor,
            });
        }

        if let Some(error) = &self.error {
            segments.push(PromptSegment {
                text: format!("  [{error}]"),
                kind: PromptSegmentKind::Error,
            });
        }

        segments
    }
}

// =============================================================
// Metadata
// =============================================================

fn describe_kind(kind: SettingKind) -> String {
    match kind {
        SettingKind::Bool { default } => {
            format!("default: {default}")
        }

        SettingKind::Integer { default, bounds } => {
            format!(
                "default: {default}, range: {}",
                bounds.map_or_else(
                    || "unbounded".to_owned(),
                    format_integer_range,
                ),
            )
        }

        SettingKind::Float { default, bounds } => {
            format!(
                "default: {default}, range: {}",
                bounds.map_or_else(
                    || "unbounded".to_owned(),
                    format_float_range,
                ),
            )
        }

        SettingKind::IntegerRange { default, bounds } => {
            format!(
                "default: {}..{}, range: {}..{}",
                default.min(),
                default.max(),
                bounds.min(),
                bounds.max(),
            )
        }

        SettingKind::FloatRange { default, bounds } => {
            format!(
                "default: {}..{}, range: {}..{}",
                default.min(),
                default.max(),
                bounds.min(),
                bounds.max(),
            )
        }

        SettingKind::String { default } => {
            format!("default: {default:?}")
        }

        SettingKind::Choice { default, .. } => {
            format!("default: {default:?}")
        }

        SettingKind::ChoiceList { .. } => {
            "default: choices".to_owned()
        }
    }
}

fn format_integer_range(range: ValueRange<i64>) -> String {
    format!("{}..{}", range.min(), range.max())
}

fn format_float_range(range: ValueRange<f32>) -> String {
    format!("{}..{}", range.min(), range.max())
}

// =============================================================
// Range parser
// =============================================================

fn parse_range<T>(
    input: &str,
) -> Result<ValueRange<T>, &'static str>
where
    T: std::str::FromStr + PartialOrd + Copy,
{
    let (min, max) = input
        .trim()
        .split_once("..")
        .ok_or("Expected min..max")?;

    if max.contains("..") {
        return Err("Invalid range");
    }

    let min = min.trim().parse::<T>().map_err(|_| "Invalid minimum")?;
    let max = max.trim().parse::<T>().map_err(|_| "Invalid maximum")?;

    ValueRange::try_new(min, max)
        .map_err(|_| "Minimum exceeds maximum")
}
