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

/// One active editing session.
///
/// The ObjectId is the actual target. `input` is only a temporary
/// text-editing buffer; the committed setting remains a SettingValue.
pub struct PromptState {
    target: ObjectId,
    name: &'static str,
    kind: SettingKind,

    input: String,
    cursor: usize,

    error: Option<String>,
}

impl PromptState {
    pub fn open(
        manager: &ModuleManager,
        target: ObjectId,
    ) -> Result<Self, PromptOpenError> {
        let view = ObjectResolver
            .resolve(manager, target)
            .map_err(|_| PromptOpenError::UnknownObject)?;

        if !view.editable {
            return Err(PromptOpenError::NotEditable);
        }

        let ObjectKind::Setting {
            value_kind: Some(kind),
        } = view.kind
        else {
            return Err(PromptOpenError::UnsupportedValue);
        };

        let input = match view.value {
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

        let cursor = input.len();

        Ok(Self {
            target,
            name: view.name,
            kind,
            input,
            cursor,
            error: None,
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

    pub fn insert_text(&mut self, text: &str) {
        let text: String = text
            .chars()
            .filter(|character| !character.is_control())
            .collect();

        if text.is_empty() {
            return;
        }

        self.input.insert_str(self.cursor, &text);
        self.cursor += text.len();
        self.error = None;
    }

    pub fn handle_key(&mut self, key: KeyCode) {
        match key {
            KeyCode::Backspace => {
                if self.cursor > 0 {
                    let previous = self.input[..self.cursor]
                        .char_indices()
                        .next_back()
                        .map(|(index, _)| index)
                        .unwrap_or(0);

                    self.input.replace_range(previous..self.cursor, "");
                    self.cursor = previous;
                    self.error = None;
                }
            }

            KeyCode::Delete => {
                if let Some((offset, character)) =
                    self.input[self.cursor..].char_indices().next()
                {
                    let start = self.cursor + offset;
                    let end = start + character.len_utf8();

                    self.input.replace_range(start..end, "");
                    self.error = None;
                }
            }

            KeyCode::ArrowLeft => {
                if let Some((index, _)) =
                    self.input[..self.cursor].char_indices().next_back()
                {
                    self.cursor = index;
                }
            }

            KeyCode::ArrowRight => {
                if let Some((offset, character)) =
                    self.input[self.cursor..].char_indices().next()
                {
                    self.cursor += offset + character.len_utf8();
                }
            }

            KeyCode::Home => {
                self.cursor = 0;
            }

            KeyCode::End => {
                self.cursor = self.input.len();
            }

            _ => {}
        }
    }

    /// Alt+Q: erase the previous word.
    pub fn erase_previous_word(&mut self) {
        let mut start = self.cursor;

        while start > 0 {
            let character = self.input[..start].chars().next_back().unwrap();
            if !character.is_whitespace() {
                break;
            }
            start -= character.len_utf8();
        }

        while start > 0 {
            let character = self.input[..start].chars().next_back().unwrap();
            if character.is_whitespace() {
                break;
            }
            start -= character.len_utf8();
        }

        if start != self.cursor {
            self.input.replace_range(start..self.cursor, "");
            self.cursor = start;
            self.error = None;
        }
    }

    /// Converts the temporary input into the actual typed setting value.
    pub fn parse_value(&self) -> Result<SettingValue, &'static str> {
        match self.kind {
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

    /// Produces the minibuffer line, with a visible insertion cursor.
    pub fn display_line(&self) -> String {
        let mut line = format!(
            "{}: {}|{}",
            self.name,
            &self.input[..self.cursor],
            &self.input[self.cursor..],
        );

        if let Some(error) = &self.error {
            line.push_str("  [");
            line.push_str(error);
            line.push(']');
        }

        line
    }
}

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

    ValueRange::try_new(min, max).map_err(|_| "Minimum exceeds maximum")
}
