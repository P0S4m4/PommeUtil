use std::ops::Range;

use winit::keyboard::KeyCode;

mod config;
mod string;

pub use config::{
    NumericBase, NumericPromptOptions, PromptConfig, PromptInputConfig, StringPromptOptions,
};
pub(super) use string::PromptSuggestion;
use string::StringInputState;

use crate::hck::ModuleManager;
use crate::hck::objects::{ObjectId, ObjectKind, ObjectResolver, ObjectValue};
use crate::hck::settings::{SettingKind, SettingValue, ValueRange};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptOpenError {
    UnknownObject,
    NotEditable,
    UnsupportedValue,
    InvalidConfig,
}

impl PromptOpenError {
    pub fn message(self) -> &'static str {
        match self {
            Self::UnknownObject => "Object no longer exists",
            Self::NotEditable => "Object is not editable",
            Self::UnsupportedValue => "Unsupported prompt value",
            Self::InvalidConfig => "Invalid prompt config",
        }
    }
}

enum PromptInputState {
    Numeric {
        number_base: NumericBase,
        settings_open: bool,
    },

    String(StringInputState),

    Boolean,
}

enum PromptInputInit {
    Numeric(NumericPromptOptions),
    String(StringPromptOptions),
    Boolean,
}

// =============================================================
// Prompt rendering data
// =============================================================

#[derive(Debug, Clone, Copy)]
pub(super) enum PromptSegmentKind {
    Name,
    Bracket,
    MetadataNumber,
    MetadataText,
    MetadataSeparator,

    Input,
    Digit,
    Minus,
    Point,
    Cursor,
    Error,

    SelectionCounter,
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

    input: String,
    cursor: usize,

    input_state: PromptInputState,

    error: Option<String>,
    show_hints: bool,
}

impl PromptState {
    pub fn open(
        manager: &ModuleManager,
        target: ObjectId,
        config: PromptConfig,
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

        let show_hints = config.show_hints;

        let numeric_kind = matches!(
            kind,
            SettingKind::Integer { .. }
                | SettingKind::Float { .. }
                | SettingKind::IntegerRange { .. }
                | SettingKind::FloatRange { .. }
        );

        let input_init = match config.input {
            PromptInputConfig::Auto if numeric_kind => {
                PromptInputInit::Numeric(NumericPromptOptions::default())
            }

            PromptInputConfig::Auto if matches!(kind, SettingKind::String { .. }) => {
                PromptInputInit::String(StringPromptOptions::default())
            }

            PromptInputConfig::Auto if matches!(kind, SettingKind::Bool { .. }) => {
                PromptInputInit::Boolean
            }

            PromptInputConfig::Numeric(options) if numeric_kind => {
                PromptInputInit::Numeric(options)
            }

            PromptInputConfig::String(options) if matches!(kind, SettingKind::String { .. }) => {
                PromptInputInit::String(options)
            }

            _ => return Err(PromptOpenError::InvalidConfig),
        };

        let numeric_base = match &input_init {
            PromptInputInit::Numeric(options) => options.number_base,
            _ => NumericBase::Decimal,
        };

        let input = match view.value {
            ObjectValue::Bool(value) => value.to_string(),

            ObjectValue::Integer(value) => format_integer_base(value, numeric_base),

            ObjectValue::Float(value) => format_float_base(value, numeric_base),

            ObjectValue::IntegerRange(value) => {
                format!(
                    "{}..{}",
                    format_integer_base(value.min(), numeric_base),
                    format_integer_base(value.max(), numeric_base),
                )
            }

            ObjectValue::FloatRange(value) => {
                format!(
                    "{}..{}",
                    format_float_base(value.min(), numeric_base),
                    format_float_base(value.max(), numeric_base),
                )
            }

            ObjectValue::String(value) => value.to_owned(),

            _ => return Err(PromptOpenError::UnsupportedValue),
        };

        let input_state = match input_init {
            PromptInputInit::Numeric(options) => PromptInputState::Numeric {
                number_base: options.number_base,
                settings_open: false,
            },

            PromptInputInit::String(options) => {
                if !options.accept_not_matched && options.match_list.is_empty() {
                    return Err(PromptOpenError::InvalidConfig);
                }

                PromptInputState::String(StringInputState::new(options, &input))
            }

            PromptInputInit::Boolean => PromptInputState::Boolean,
        };

        let cursor = input.len();

        Ok(Self {
            target,
            name: view.name,
            kind,
            input,
            cursor,
            input_state,
            error: None,
            show_hints,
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

    pub fn hints(&self) -> Vec<PromptHint> {
        if !self.show_hints {
            return Vec::new();
        }

        let mut hints = Vec::new();

        if let PromptInputState::String(input) = &self.input_state {
            if input.has_candidates() {
                hints.push(PromptHint {
                    key: "Ctrl+I",
                    name: "Previous",
                });

                hints.push(PromptHint {
                    key: "Ctrl+K",
                    name: "Next",
                });

                if input.is_input_selected() {
                    // Input is already selected; there is no reason to
                    // advertise selecting it again.
                }

                hints.push(PromptHint {
                    key: "Ctrl+J",
                    name: "Select input",
                });

                hints.push(PromptHint {
                    key: "Ctrl+L",
                    name: "First match",
                });

                hints.push(PromptHint {
                    key: "TAB",
                    name: "Complete",
                });
            }
        }

        if self.settings_open() {
            if self.is_numeric() {
                hints.push(PromptHint {
                    key: "D",
                    name: "Decimal",
                });

                hints.push(PromptHint {
                    key: "H",
                    name: "Hexadecimal",
                });
            }

            hints.push(PromptHint {
                key: "ESC",
                name: "Back",
            });

            hints.push(PromptHint {
                key: "Alt+S",
                name: "Close settings",
            });

            hints.push(PromptHint {
                key: "Alt+Shift+/",
                name: "Toggle hints",
            });

            return hints;
        }

        if self.is_numeric() {
            hints.push(PromptHint {
                key: "asdfghjkl;",
                name: "0-9",
            });

            if self.numeric_base() == NumericBase::Hexadecimal {
                hints.push(PromptHint {
                    key: "wer",
                    name: "a-c",
                });

                hints.push(PromptHint {
                    key: "iop",
                    name: "d-f",
                });
            }

            hints.push(PromptHint {
                key: "m",
                name: "Switch sign",
            });
        }

        if self.is_float() {
            hints.push(PromptHint {
                key: ".",
                name: "Set point",
            });
        }

        if self.is_range() {
            hints.push(PromptHint {
                key: "Shift+.",
                name: "Range separator",
            });
        }

        if matches!(self.kind, SettingKind::Bool { .. }) {
            hints.push(PromptHint {
                key: "F",
                name: "True",
            });

            hints.push(PromptHint {
                key: "J",
                name: "False",
            });
        }

        hints.push(PromptHint {
            key: "Alt+Q",
            name: "Backspace",
        });

        hints.push(PromptHint {
            key: "Alt+Shift+Q",
            name: "Clear input",
        });

        hints.push(PromptHint {
            key: "Alt+Space",
            name: "Submit",
        });

        if self.is_numeric() {
            hints.push(PromptHint {
                key: "Alt+S",
                name: "Settings",
            });
        }

        hints.push(PromptHint {
            key: "Alt+Shift+/",
            name: "Toggle hints",
        });

        hints
    }

    pub fn toggle_hints(&mut self) {
        self.show_hints = !self.show_hints;
    }

    // ---------------------------------------------------------
    // Input
    // ---------------------------------------------------------

    pub fn insert_text(&mut self, text: &str) {
        if !matches!(&self.input_state, PromptInputState::String(_)) {
            return;
        }

        let text: String = text
            .chars()
            .filter(|character| !character.is_control())
            .collect();

        if text.is_empty() {
            return;
        }

        self.input.insert_str(self.cursor, &text);
        self.cursor += text.len();

        self.refresh_string_matches();
        self.error = None;
    }

    fn autocomplete_selected(&mut self) {
        let completion = match &self.input_state {
            PromptInputState::String(input) => input.selected_candidate_text().map(str::to_owned),
            _ => None,
        };

        let Some(completion) = completion else {
            return;
        };

        self.input = completion;
        self.cursor = self.input.len();

        self.refresh_string_matches();
        self.error = None;
    }

    fn accepts_character(&self, character: char) -> bool {
        if character.is_control() {
            return false;
        }

        match self.kind {
            SettingKind::Integer { .. } => character.is_ascii_digit() || character == '-',

            SettingKind::Float { .. } => {
                character.is_ascii_digit() || character == '-' || character == '.'
            }

            SettingKind::IntegerRange { .. } | SettingKind::FloatRange { .. } => {
                character.is_ascii_digit() || character == '-' || character == '.'
            }

            SettingKind::Bool { .. } => character.is_ascii_alphabetic(),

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
        let Some((offset, character)) = self.input[self.cursor..].char_indices().next() else {
            return;
        };

        let start = self.cursor + offset;
        let end = start + character.len_utf8();

        self.input.replace_range(start..end, "");
        self.error = None;
    }

    fn move_cursor_left(&mut self) {
        if let Some((index, _)) = self.input[..self.cursor].char_indices().next_back() {
            self.cursor = index;
        }
    }

    fn move_cursor_right(&mut self) {
        if let Some((offset, character)) = self.input[self.cursor..].char_indices().next() {
            self.cursor += offset + character.len_utf8();
        }
    }

    // ---------------------------------------------------------
    // Numeric helpers
    // ---------------------------------------------------------

    fn is_integer(&self) -> bool {
        matches!(
            self.kind,
            SettingKind::Integer { .. } | SettingKind::IntegerRange { .. }
        )
    }

    fn is_float(&self) -> bool {
        matches!(
            self.kind,
            SettingKind::Float { .. } | SettingKind::FloatRange { .. }
        )
    }

    fn is_range(&self) -> bool {
        matches!(
            self.kind,
            SettingKind::IntegerRange { .. } | SettingKind::FloatRange { .. }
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
        ctrl: bool,
    ) -> bool {
        if alt {
            return false;
        }

        if ctrl {
            if let PromptInputState::String(input) = &mut self.input_state {
                return input.handle_control_key(key);
            }

            return false;
        }

        // The settings subgroup consumes its own keys.
        if self.settings_open() {
            if repeat {
                return true;
            }

            match key {
                KeyCode::Escape => {
                    // TODO; self.settings_open = false;
                }

                KeyCode::KeyD => {
                    self.set_numeric_base(NumericBase::Decimal);
                }

                KeyCode::KeyH => {
                    self.set_numeric_base(NumericBase::Hexadecimal);
                }

                _ => {}
            }

            return true;
        }

        // Tab completes the selected string candidate.
        // When the input itself is selected, Tab is consumed but does nothing.
        if key == KeyCode::Tab && matches!(&self.input_state, PromptInputState::String(_)) {
            if !repeat {
                self.autocomplete_selected();
            }

            return true;
        }

        // Numeric home-row input.
        if self.is_numeric()
            && let Some(character) = Self::numeric_input_character(key, self.numeric_base())
        {
            self.insert_numeric_character(character);
            return true;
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

            // Sign switch for both integer and float inputs.
            KeyCode::KeyM if self.is_numeric() => {
                if !repeat {
                    self.toggle_sign();
                }
                true
            }

            // Decimal point for floats.
            KeyCode::Period if !shift && self.is_float() => {
                if !repeat {
                    self.set_point();
                }
                true
            }

            // Range separator for integer and float ranges.
            KeyCode::Period if shift && self.is_range() => {
                if !repeat {
                    self.insert_range_separator();
                }
                true
            }

            // Boolean input.
            KeyCode::KeyF if matches!(self.kind, SettingKind::Bool { .. }) => {
                if !repeat {
                    self.set_boolean(true);
                }
                true
            }

            KeyCode::KeyJ if matches!(self.kind, SettingKind::Bool { .. }) => {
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
        // String selection has its own commit semantics.
        if let PromptInputState::String(input) = &self.input_state {
            // An empty original input retains the schema-default behavior.
            // An explicitly selected candidate can still be committed.
            if self.input.trim().is_empty() && input.is_input_selected() {
                return Ok(self.default_value());
            }

            return input.commit(&self.input).map(SettingValue::String);
        }

        if self.input.trim().is_empty() {
            return Ok(self.default_value());
        }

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
                let value = parse_integer_base(&self.input, self.numeric_base())?;

                Ok(SettingValue::Integer(value))
            }

            SettingKind::Float { .. } => {
                let value = parse_float_base(&self.input, self.numeric_base())?;

                Ok(SettingValue::Float(value))
            }

            SettingKind::IntegerRange { .. } => {
                let value = parse_integer_range(&self.input, self.numeric_base())?;

                Ok(SettingValue::IntegerRange(value))
            }

            SettingKind::FloatRange { .. } => {
                let value = parse_float_range(&self.input, self.numeric_base())?;

                Ok(SettingValue::FloatRange(value))
            }

            SettingKind::String { .. } => Err("String prompt state is missing"),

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

        if let PromptInputState::String(input) = &self.input_state {
            if input.should_show_counter() {
                push_prompt_segment(
                    &mut segments,
                    format!("{}  ", input.selection_counter()),
                    PromptSegmentKind::SelectionCounter,
                );
            }
        }

        push_prompt_segment(&mut segments, self.name, PromptSegmentKind::Name);

        push_prompt_segment(&mut segments, " [", PromptSegmentKind::Bracket);

        self.push_metadata(&mut segments);

        push_prompt_segment(&mut segments, "]: ", PromptSegmentKind::Bracket);

        let mut cursor_inserted = false;

        for (index, character) in self.input.char_indices() {
            if index == self.cursor {
                push_prompt_segment(&mut segments, "|", PromptSegmentKind::Cursor);

                cursor_inserted = true;
            }

            let kind = if self.is_numeric() {
                match character {
                    '-' => PromptSegmentKind::Minus,
                    '.' => PromptSegmentKind::Point,
                    '0'..='9' => PromptSegmentKind::Digit,
                    'a'..='f' if self.numeric_base() == NumericBase::Hexadecimal => {
                        PromptSegmentKind::Digit
                    }
                    _ => PromptSegmentKind::Input,
                }
            } else {
                PromptSegmentKind::Input
            };

            push_prompt_segment(&mut segments, character.to_string(), kind);
        }

        if !cursor_inserted {
            push_prompt_segment(&mut segments, "|", PromptSegmentKind::Cursor);
        }

        if let Some(error) = &self.error {
            push_prompt_segment(
                &mut segments,
                format!("  [{error}]"),
                PromptSegmentKind::Error,
            );
        }

        segments
    }

    fn set_numeric_base(&mut self, new_base: NumericBase) {
        let old_base = self.numeric_base();

        if !self.is_numeric() || old_base == new_base {
            return;
        }

        let converted = match self.kind {
            SettingKind::Integer { .. } => parse_integer_base(&self.input, old_base)
                .ok()
                .map(|value| format_integer_base(value, new_base)),

            SettingKind::Float { .. } => parse_float_base(&self.input, old_base)
                .ok()
                .map(|value| format_float_base(value, new_base)),

            SettingKind::IntegerRange { .. } => parse_integer_range(&self.input, old_base)
                .ok()
                .map(|value| {
                    format!(
                        "{}..{}",
                        format_integer_base(value.min(), new_base),
                        format_integer_base(value.max(), new_base),
                    )
                }),

            SettingKind::FloatRange { .. } => {
                parse_float_range(&self.input, old_base).ok().map(|value| {
                    format!(
                        "{}..{}",
                        format_float_base(value.min(), new_base),
                        format_float_base(value.max(), new_base),
                    )
                })
            }

            _ => None,
        };

        if let Some(converted) = converted {
            self.input = converted;
            self.cursor = self.input.len();
        }

        if let PromptInputState::Numeric { number_base, .. } = &mut self.input_state {
            *number_base = new_base;
        }

        self.error = None;
    }

    fn numeric_input_character(key: KeyCode, base: NumericBase) -> Option<char> {
        use KeyCode::*;

        match key {
            // 0-9 in both bases.
            KeyA => Some('0'),
            KeyS => Some('1'),
            KeyD => Some('2'),
            KeyF => Some('3'),
            KeyG => Some('4'),
            KeyH => Some('5'),
            KeyJ => Some('6'),
            KeyK => Some('7'),
            KeyL => Some('8'),
            Semicolon => Some('9'),

            // a-f in hexadecimal.
            KeyW if base == NumericBase::Hexadecimal => Some('a'),
            KeyE if base == NumericBase::Hexadecimal => Some('b'),
            KeyR if base == NumericBase::Hexadecimal => Some('c'),
            KeyI if base == NumericBase::Hexadecimal => Some('d'),
            KeyO if base == NumericBase::Hexadecimal => Some('e'),
            KeyP if base == NumericBase::Hexadecimal => Some('f'),

            _ => None,
        }
    }

    fn insert_numeric_character(&mut self, character: char) {
        self.input.insert(self.cursor, character);
        self.cursor += character.len_utf8();
        self.error = None;
    }

    fn default_value(&self) -> SettingValue {
        match self.kind {
            SettingKind::Bool { default } => SettingValue::Bool(default),

            SettingKind::Integer { default, .. } => SettingValue::Integer(default),

            SettingKind::Float { default, .. } => SettingValue::Float(default),

            SettingKind::IntegerRange { default, .. } => SettingValue::IntegerRange(default),

            SettingKind::FloatRange { default, .. } => SettingValue::FloatRange(default),

            SettingKind::String { default } => SettingValue::String(default.to_owned()),

            SettingKind::Choice { default, .. } => SettingValue::Choice(default),

            SettingKind::ChoiceList { default, .. } => SettingValue::ChoiceList(default.to_vec()),
        }
    }

    fn push_metadata(&self, segments: &mut Vec<PromptSegment>) {
        match self.kind {
            SettingKind::Integer { default, bounds } => {
                if let Some(bounds) = bounds {
                    push_metadata_number(
                        segments,
                        format_integer_base(bounds.max(), self.numeric_base()),
                    );
                    push_metadata_separator(segments, ">");
                    push_metadata_number(
                        segments,
                        format_integer_base(default, self.numeric_base()),
                    );
                    push_metadata_separator(segments, ">");
                    push_metadata_number(
                        segments,
                        format_integer_base(bounds.min(), self.numeric_base()),
                    );
                } else {
                    push_metadata_number(
                        segments,
                        format_integer_base(default, self.numeric_base()),
                    );
                }
            }

            SettingKind::Float { default, bounds } => {
                if let Some(bounds) = bounds {
                    push_metadata_number(
                        segments,
                        format_float_base(bounds.max(), self.numeric_base()),
                    );
                    push_metadata_separator(segments, ">");
                    push_metadata_number(segments, format_float_base(default, self.numeric_base()));
                    push_metadata_separator(segments, ">");
                    push_metadata_number(
                        segments,
                        format_float_base(bounds.min(), self.numeric_base()),
                    );
                } else {
                    push_metadata_number(segments, format_float_base(default, self.numeric_base()));
                }
            }

            SettingKind::IntegerRange { default, bounds } => {
                push_metadata_number(
                    segments,
                    format_integer_base(bounds.max(), self.numeric_base()),
                );
                push_metadata_separator(segments, ">");
                push_metadata_number(
                    segments,
                    format_integer_base(default.min(), self.numeric_base()),
                );
                push_metadata_text(segments, "..");
                push_metadata_number(
                    segments,
                    format_integer_base(default.max(), self.numeric_base()),
                );
                push_metadata_separator(segments, ">");
                push_metadata_number(
                    segments,
                    format_integer_base(bounds.min(), self.numeric_base()),
                );
            }

            SettingKind::FloatRange { default, bounds } => {
                push_metadata_number(
                    segments,
                    format_float_base(bounds.max(), self.numeric_base()),
                );
                push_metadata_separator(segments, ">");
                push_metadata_number(
                    segments,
                    format_float_base(default.min(), self.numeric_base()),
                );
                push_metadata_text(segments, "..");
                push_metadata_number(
                    segments,
                    format_float_base(default.max(), self.numeric_base()),
                );
                push_metadata_separator(segments, ">");
                push_metadata_number(
                    segments,
                    format_float_base(bounds.min(), self.numeric_base()),
                );
            }

            SettingKind::Bool { default } => {
                push_metadata_text(segments, default.to_string());
            }

            SettingKind::String { default } => {
                push_metadata_text(segments, default.to_owned());
            }

            SettingKind::Choice { default, choices } => {
                let name = choices
                    .iter()
                    .find(|choice| choice.id == default)
                    .map_or("?", |choice| choice.name);

                push_metadata_text(segments, name);
            }

            SettingKind::ChoiceList { default, .. } => {
                push_metadata_text(segments, format!("{} selected", default.len()));
            }
        }
    }

    fn numeric_base(&self) -> NumericBase {
        match &self.input_state {
            PromptInputState::Numeric { number_base, .. } => *number_base,
            _ => NumericBase::Decimal,
        }
    }

    fn is_numeric(&self) -> bool {
        matches!(&self.input_state, PromptInputState::Numeric { .. })
    }

    pub fn toggle_settings(&mut self) {
        if let PromptInputState::Numeric { settings_open, .. } = &mut self.input_state {
            *settings_open = !*settings_open;
        }
    }

    pub fn settings_open(&self) -> bool {
        matches!(
            &self.input_state,
            PromptInputState::Numeric {
                settings_open: true,
                ..
            }
        )
    }

    fn refresh_string_matches(&mut self) {
        if let PromptInputState::String(input) = &mut self.input_state {
            input.on_edit(&self.input);
        }
    }

    pub(super) fn suggestions(&self) -> Vec<PromptSuggestion> {
        match &self.input_state {
            PromptInputState::String(input) => input.suggestions(),
            _ => Vec::new(),
        }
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
                bounds.map_or_else(|| "unbounded".to_owned(), format_integer_range,),
            )
        }

        SettingKind::Float { default, bounds } => {
            format!(
                "default: {default}, range: {}",
                bounds.map_or_else(|| "unbounded".to_owned(), format_float_range,),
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

        SettingKind::ChoiceList { .. } => "default: choices".to_owned(),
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

fn parse_range<T>(input: &str) -> Result<ValueRange<T>, &'static str>
where
    T: std::str::FromStr + PartialOrd + Copy,
{
    let (min, max) = input.trim().split_once("..").ok_or("Expected min..max")?;

    if max.contains("..") {
        return Err("Invalid range");
    }

    let min = min.trim().parse::<T>().map_err(|_| "Invalid minimum")?;
    let max = max.trim().parse::<T>().map_err(|_| "Invalid maximum")?;

    ValueRange::try_new(min, max).map_err(|_| "Minimum exceeds maximum")
}

fn parse_integer_base(input: &str, base: NumericBase) -> Result<i64, &'static str> {
    i64::from_str_radix(input.trim(), base.radix()).map_err(|_| "Invalid integer")
}

fn format_integer_base(value: i64, base: NumericBase) -> String {
    match base {
        NumericBase::Decimal => value.to_string(),
        NumericBase::Hexadecimal => format!("{value:x}"),
    }
}

fn parse_float_base(input: &str, base: NumericBase) -> Result<f32, &'static str> {
    let input = input.trim();

    if base == NumericBase::Decimal {
        let value = input.parse::<f32>().map_err(|_| "Invalid number")?;

        return if value.is_finite() {
            Ok(value)
        } else {
            Err("Number must be finite")
        };
    }

    let (negative, input) = match input.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, input),
    };

    if input.starts_with('+') || input.is_empty() {
        return Err("Invalid hexadecimal number");
    }

    let (whole, fractional) = match input.split_once('.') {
        Some((whole, fractional)) if !fractional.contains('.') => (whole, fractional),
        Some(_) => return Err("Invalid hexadecimal number"),
        None => (input, ""),
    };

    if whole.is_empty() && fractional.is_empty() {
        return Err("Invalid hexadecimal number");
    }

    let whole = if whole.is_empty() {
        0_u64
    } else {
        u64::from_str_radix(whole, 16).map_err(|_| "Invalid hexadecimal number")?
    };

    let mut fraction = 0.0_f64;
    let mut place = 1.0_f64 / 16.0;

    for character in fractional.chars() {
        let digit = character.to_digit(16).ok_or("Invalid hexadecimal number")?;

        fraction += digit as f64 * place;
        place /= 16.0;
    }

    let sign = if negative { -1.0 } else { 1.0 };
    let value = ((whole as f64 + fraction) * sign) as f32;

    if value.is_finite() {
        Ok(value)
    } else {
        Err("Number must be finite")
    }
}

fn format_float_base(value: f32, base: NumericBase) -> String {
    if base == NumericBase::Decimal {
        let mut output = format!("{value:.3}");

        while output.ends_with('0') {
            output.pop();
        }

        if output.ends_with('.') {
            output.pop();
        }

        return output;
    }

    const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";

    let negative = value.is_sign_negative();
    let absolute = value.abs() as f64;
    let whole = absolute.trunc() as u64;
    let mut fraction = absolute.fract();

    let mut output = format!("{whole:x}");

    if fraction > 0.0 {
        output.push('.');

        for _ in 0..6 {
            fraction *= 16.0;

            let digit = (fraction.floor() as usize).min(15);
            output.push(HEX_DIGITS[digit] as char);

            fraction -= digit as f64;

            if fraction <= f64::EPSILON {
                break;
            }
        }

        while output.ends_with('0') {
            output.pop();
        }

        if output.ends_with('.') {
            output.pop();
        }
    }

    if negative {
        output.insert(0, '-');
    }

    output
}

fn parse_integer_range(input: &str, base: NumericBase) -> Result<ValueRange<i64>, &'static str> {
    let (min, max) = input.trim().split_once("..").ok_or("Expected min..max")?;

    if max.contains("..") {
        return Err("Invalid range");
    }

    let min = parse_integer_base(min, base)?;
    let max = parse_integer_base(max, base)?;

    ValueRange::try_new(min, max).map_err(|_| "Minimum exceeds maximum")
}

fn parse_float_range(input: &str, base: NumericBase) -> Result<ValueRange<f32>, &'static str> {
    let (min, max) = input.trim().split_once("..").ok_or("Expected min..max")?;

    if max.contains("..") {
        return Err("Invalid range");
    }

    let min = parse_float_base(min, base)?;
    let max = parse_float_base(max, base)?;

    ValueRange::try_new(min, max).map_err(|_| "Minimum exceeds maximum")
}

fn push_prompt_segment(
    segments: &mut Vec<PromptSegment>,
    text: impl Into<String>,
    kind: PromptSegmentKind,
) {
    segments.push(PromptSegment {
        text: text.into(),
        kind,
    });
}

fn push_metadata_number(segments: &mut Vec<PromptSegment>, value: impl Into<String>) {
    push_prompt_segment(segments, value, PromptSegmentKind::MetadataNumber);
}

fn push_metadata_text(segments: &mut Vec<PromptSegment>, value: impl Into<String>) {
    push_prompt_segment(segments, value, PromptSegmentKind::MetadataText);
}

fn push_metadata_separator(segments: &mut Vec<PromptSegment>, value: &str) {
    push_prompt_segment(segments, value, PromptSegmentKind::MetadataSeparator);
}
