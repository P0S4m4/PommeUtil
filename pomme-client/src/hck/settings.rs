use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use super::modules::SettingId;
use crate::hck::bindings::ObjectBindingOverride;

/// Identity of a choice within its setting.
///
/// The displayed name is not stored as the selected value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ChoiceId(pub u16);

/// Static description of an available choice.
#[derive(Debug, Clone, Copy)]
pub struct Choice {
    pub id: ChoiceId,
    pub name: &'static str,
    pub binding_overrides: &'static [ObjectBindingOverride],
}

impl Choice {
    pub const fn new(id: ChoiceId, name: &'static str) -> Self {
        Self {
            id,
            name,
            binding_overrides: &[],
        }
    }

    pub const fn with_binding_overrides(
        mut self,
        overrides: &'static [ObjectBindingOverride],
    ) -> Self {
        self.binding_overrides = overrides;
        self
    }
}

/// A validated inclusive range.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ValueRange<T> {
    min: T,
    max: T,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeError {
    Reversed,
    Unordered,
}

impl<T: PartialOrd + Copy> ValueRange<T> {
    /// Creates a range from user-provided values.
    ///
    /// This is the constructor that prompts should use.
    pub fn try_new(min: T, max: T) -> Result<Self, RangeError> {
        match min.partial_cmp(&max) {
            Some(Ordering::Greater) => Err(RangeError::Reversed),
            None => Err(RangeError::Unordered),
            _ => Ok(Self { min, max }),
        }
    }

    /// Creates a range for a static schema declaration.
    ///
    /// The module schema is checked when ModuleManager initializes.
    pub const fn from_static(min: T, max: T) -> Self {
        Self { min, max }
    }

    pub const fn min(&self) -> T {
        self.min
    }

    pub const fn max(&self) -> T {
        self.max
    }

    pub fn is_valid(&self) -> bool {
        matches!(
            self.min.partial_cmp(&self.max),
            Some(Ordering::Less | Ordering::Equal)
        )
    }

    pub fn contains(&self, value: T) -> bool {
        matches!(
            self.min.partial_cmp(&value),
            Some(Ordering::Less | Ordering::Equal)
        ) && matches!(
            value.partial_cmp(&self.max),
            Some(Ordering::Less | Ordering::Equal)
        )
    }
}

/// Available setting types and their defaults.
///
/// `None` in SettingSpec.value means the object is a namespace
/// without its own value.
#[derive(Debug, Clone, Copy)]
pub enum SettingKind {
    Bool {
        default: bool,
    },

    Integer {
        default: i64,
        bounds: Option<ValueRange<i64>>,
    },

    Float {
        default: f32,
        bounds: Option<ValueRange<f32>>,
    },

    IntegerRange {
        default: ValueRange<i64>,
        bounds: ValueRange<i64>,
    },

    FloatRange {
        default: ValueRange<f32>,
        bounds: ValueRange<f32>,
    },

    Choice {
        default: ChoiceId,
        choices: &'static [Choice],
    },

    ChoiceList {
        default: &'static [ChoiceId],
        choices: &'static [Choice],
    },

    String {
        default: &'static str,
    },
}

/// A condition used to determine whether a setting is visible
/// or editable in the current configuration.
pub type SettingPredicate = fn(&SettingsStore) -> bool;

/// Static definition of one setting or namespace.
#[derive(Clone, Copy)]
pub struct SettingSpec {
    pub id: SettingId,
    pub name: &'static str,
    pub desc: &'static str,

    /// None means that this object has no value of its own.
    /// It can still contain child settings.
    pub value: Option<SettingKind>,

    pub children: &'static [SettingSpec],

    pub visible_when: Option<SettingPredicate>,
    pub enabled_when: Option<SettingPredicate>,

    pub binding_overrides: &'static [ObjectBindingOverride],
}

/// Actual runtime setting values.
///
/// Labels and paths are not stored here.
#[derive(Debug, Clone, PartialEq)]
pub enum SettingValue {
    Bool(bool),
    Integer(i64),
    Float(f32),

    IntegerRange(ValueRange<i64>),
    FloatRange(ValueRange<f32>),

    Choice(ChoiceId),
    ChoiceList(Vec<ChoiceId>),

    String(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingError {
    UnknownSetting(SettingId),
    DuplicateSetting(SettingId),
    NotAValue(SettingId),
    TypeMismatch(SettingId),
    OutOfBounds(SettingId),
    InvalidRange(SettingId),
    InvalidChoice(SettingId),
    Disabled(SettingId),
    InvalidDefault(SettingId),
}

/// Runtime values belonging to one module.
pub struct SettingsStore {
    specs: &'static [SettingSpec],
    values: HashMap<SettingId, SettingValue>,
}

impl SettingsStore {
    /// Builds a store and initializes every setting from its schema.
    pub(crate) fn from_specs(specs: &'static [SettingSpec]) -> Result<Self, SettingError> {
        let mut store = Self {
            specs,
            values: HashMap::new(),
        };

        let mut seen = HashSet::new();
        store.initialize(specs, &mut seen)?;

        Ok(store)
    }

    fn initialize(
        &mut self,
        specs: &'static [SettingSpec],
        seen: &mut HashSet<SettingId>,
    ) -> Result<(), SettingError> {
        for spec in specs {
            if !seen.insert(spec.id) {
                return Err(SettingError::DuplicateSetting(spec.id));
            }

            if let Some(kind) = spec.value {
                let value = kind
                    .default_value(spec.id)
                    .map_err(|_| SettingError::InvalidDefault(spec.id))?;

                self.values.insert(spec.id, value);
            }

            self.initialize(spec.children, seen)?;
        }

        Ok(())
    }

    /// Returns the static definition of a setting.
    pub fn spec(&self, id: SettingId) -> Option<&'static SettingSpec> {
        find_spec(self.specs, id)
    }

    /// Returns the static root settings.
    pub fn specs(&self) -> &'static [SettingSpec] {
        self.specs
    }

    /// Returns the stored value.
    pub fn get(&self, id: SettingId) -> Option<&SettingValue> {
        self.values.get(&id)
    }

    pub fn get_bool(&self, id: SettingId) -> Option<bool> {
        match self.get(id)? {
            SettingValue::Bool(value) => Some(*value),
            _ => None,
        }
    }

    pub fn get_integer(&self, id: SettingId) -> Option<i64> {
        match self.get(id)? {
            SettingValue::Integer(value) => Some(*value),
            _ => None,
        }
    }

    pub fn get_float(&self, id: SettingId) -> Option<f32> {
        match self.get(id)? {
            SettingValue::Float(value) => Some(*value),
            _ => None,
        }
    }

    pub fn get_integer_range(&self, id: SettingId) -> Option<ValueRange<i64>> {
        match self.get(id)? {
            SettingValue::IntegerRange(value) => Some(*value),
            _ => None,
        }
    }

    pub fn get_float_range(&self, id: SettingId) -> Option<ValueRange<f32>> {
        match self.get(id)? {
            SettingValue::FloatRange(value) => Some(*value),
            _ => None,
        }
    }

    pub fn get_choice(&self, id: SettingId) -> Option<ChoiceId> {
        match self.get(id)? {
            SettingValue::Choice(value) => Some(*value),
            _ => None,
        }
    }

    pub fn get_choice_list(&self, id: SettingId) -> Option<&[ChoiceId]> {
        match self.get(id)? {
            SettingValue::ChoiceList(value) => Some(value),
            _ => None,
        }
    }

    pub fn get_string(&self, id: SettingId) -> Option<&str> {
        match self.get(id)? {
            SettingValue::String(value) => Some(value),
            _ => None,
        }
    }

    /// Changes a value only after validating it against its schema.
    pub fn set(&mut self, id: SettingId, value: SettingValue) -> Result<(), SettingError> {
        let spec = self.spec(id).ok_or(SettingError::UnknownSetting(id))?;

        let kind = spec.value.ok_or(SettingError::NotAValue(id))?;

        if !self.is_enabled(id) {
            return Err(SettingError::Disabled(id));
        }

        validate_value(id, kind, &value)?;

        self.values.insert(id, value);

        Ok(())
    }

    /// Whether this setting should currently appear in the object tree.
    pub fn is_visible(&self, id: SettingId) -> bool {
        self.spec(id)
            .is_some_and(|spec| spec.visible_when.map_or(true, |condition| condition(self)))
    }

    /// Whether this setting can currently be modified.
    pub fn is_enabled(&self, id: SettingId) -> bool {
        self.spec(id)
            .is_some_and(|spec| spec.enabled_when.map_or(true, |condition| condition(self)))
    }

    /// Resets one setting to its schema default.
    ///
    /// Reset is intentionally allowed even if the setting's
    /// enabled_when predicate currently returns false.
    pub fn reset(&mut self, id: SettingId) -> Result<(), SettingError> {
        let kind = self
            .spec(id)
            .ok_or(SettingError::UnknownSetting(id))?
            .value
            .ok_or(SettingError::NotAValue(id))?;

        let value = kind.default_value(id)?;
        self.values.insert(id, value);

        Ok(())
    }

    /// Resets every value-bearing setting to its schema default.
    ///
    /// This is used by the module-level Reset settings action.
    pub fn reset_all(&mut self) -> Result<(), SettingError> {
        let mut defaults = Vec::new();

        collect_default_values(self.specs, &mut defaults)?;

        for (id, value) in defaults {
            self.values.insert(id, value);
        }

        Ok(())
    }
}
fn collect_default_values(
    specs: &'static [SettingSpec],
    result: &mut Vec<(SettingId, SettingValue)>,
) -> Result<(), SettingError> {
    for spec in specs {
        if let Some(kind) = spec.value {
            let value = kind.default_value(spec.id)?;
            result.push((spec.id, value));
        }

        collect_default_values(spec.children, result)?;
    }

    Ok(())
}

impl SettingKind {
    fn default_value(self, id: SettingId) -> Result<SettingValue, SettingError> {
        let value = match self {
            Self::Bool { default } => SettingValue::Bool(default),

            Self::Integer { default, .. } => SettingValue::Integer(default),

            Self::Float { default, .. } => SettingValue::Float(default),

            Self::IntegerRange { default, .. } => SettingValue::IntegerRange(default),

            Self::FloatRange { default, .. } => SettingValue::FloatRange(default),

            Self::Choice { default, .. } => SettingValue::Choice(default),

            Self::ChoiceList { default, .. } => SettingValue::ChoiceList(default.to_vec()),

            Self::String { default } => SettingValue::String(default.to_owned()),
        };

        validate_value(id, self, &value).map_err(|_| SettingError::InvalidDefault(id))?;

        Ok(value)
    }
}

fn validate_value(
    id: SettingId,
    kind: SettingKind,
    value: &SettingValue,
) -> Result<(), SettingError> {
    let valid = match (kind, value) {
        (SettingKind::Bool { .. }, SettingValue::Bool(_)) => true,

        (SettingKind::Integer { bounds, .. }, SettingValue::Integer(value)) => {
            bounds.map_or(true, |bounds| bounds.contains(*value))
        }

        (SettingKind::Float { bounds, .. }, SettingValue::Float(value)) => {
            value.is_finite() && bounds.map_or(true, |bounds| bounds.contains(*value))
        }

        (SettingKind::IntegerRange { bounds, .. }, SettingValue::IntegerRange(value)) => {
            if !value.is_valid() {
                return Err(SettingError::InvalidRange(id));
            }

            bounds.is_valid() && bounds.contains(value.min()) && bounds.contains(value.max())
        }

        (SettingKind::FloatRange { bounds, .. }, SettingValue::FloatRange(value)) => {
            if !value.is_valid() {
                return Err(SettingError::InvalidRange(id));
            }

            bounds.is_valid() && bounds.contains(value.min()) && bounds.contains(value.max())
        }

        (SettingKind::Choice { choices, .. }, SettingValue::Choice(value)) => {
            choices.iter().any(|choice| choice.id == *value)
        }

        (SettingKind::ChoiceList { choices, .. }, SettingValue::ChoiceList(values)) => {
            let mut seen = HashSet::new();

            values.iter().all(|value| {
                choices.iter().any(|choice| choice.id == *value) && seen.insert(*value)
            })
        }

        (SettingKind::String { .. }, SettingValue::String(_)) => true,

        _ => return Err(SettingError::TypeMismatch(id)),
    };

    if valid {
        Ok(())
    } else {
        match kind {
            SettingKind::Choice { .. } | SettingKind::ChoiceList { .. } => {
                Err(SettingError::InvalidChoice(id))
            }
            _ => Err(SettingError::OutOfBounds(id)),
        }
    }
}

fn find_spec(specs: &'static [SettingSpec], id: SettingId) -> Option<&'static SettingSpec> {
    for spec in specs {
        if spec.id == id {
            return Some(spec);
        }

        if let Some(found) = find_spec(spec.children, id) {
            return Some(found);
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_reject_reversed_values() {
        assert_eq!(
            ValueRange::try_new(15_i64, 8_i64),
            Err(RangeError::Reversed),
        );

        assert_eq!(ValueRange::try_new(8_i64, 15_i64).unwrap().min(), 8,);
    }

    #[test]
    fn ranges_reject_nan() {
        assert_eq!(
            ValueRange::try_new(f32::NAN, 1.0),
            Err(RangeError::Unordered),
        );
    }
}
