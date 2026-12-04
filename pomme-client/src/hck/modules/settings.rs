//! Small typed setting wrappers used by compiled-in modules.
//!
//! Values remain their native Rust types. These wrappers only add a stored
//! default and, when requested, validation against an inclusive range.

use std::ops::RangeInclusive;

/// Errors returned by a bounded setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingError {
    /// The lower bound is greater than the upper bound, or the comparison is
    /// unordered (for example, because a floating-point bound is NaN).
    InvalidRange,
    /// The default or assigned value is outside the configured range.
    OutOfRange,
    /// A partial comparison could not order the value and both bounds.
    Unordered,
}

/// A value with a resettable default.
#[derive(Debug, Clone, PartialEq)]
pub struct Setting<T> {
    value: T,
    default: T,
}

impl<T: Clone> Setting<T> {
    pub fn new(default: T) -> Self {
        Self {
            value: default.clone(),
            default,
        }
    }

    pub fn get(&self) -> &T {
        &self.value
    }

    pub fn set(&mut self, value: T) {
        self.value = value;
    }

    pub fn reset(&mut self) {
        self.value.clone_from(&self.default);
    }

    pub fn default_value(&self) -> &T {
        &self.default
    }
}

/// A resettable value constrained to an inclusive range.
///
/// `PartialOrd` is intentional: the wrapper works for floating-point values,
/// but rejects unordered values such as NaN when constructing or assigning.
#[derive(Debug, Clone, PartialEq)]
pub struct BoundedSetting<T> {
    setting: Setting<T>,
    range: RangeInclusive<T>,
}

impl<T: Clone + PartialOrd> BoundedSetting<T> {
    pub fn new(default: T, range: RangeInclusive<T>) -> Result<Self, SettingError> {
        let min = range.start();
        let max = range.end();

        match min.partial_cmp(max) {
            Some(std::cmp::Ordering::Greater) => return Err(SettingError::InvalidRange),
            None => return Err(SettingError::Unordered),
            _ => {}
        }

        if !in_range(&default, min, max)? {
            return Err(SettingError::OutOfRange);
        }

        Ok(Self {
            setting: Setting::new(default),
            range,
        })
    }

    pub fn get(&self) -> &T {
        self.setting.get()
    }

    pub fn default_value(&self) -> &T {
        self.setting.default_value()
    }

    pub fn range(&self) -> &RangeInclusive<T> {
        &self.range
    }

    /// Assigns a value only when it is inside the inclusive range.
    pub fn set(&mut self, value: T) -> Result<(), SettingError> {
        if !in_range(&value, self.range.start(), self.range.end())? {
            return Err(SettingError::OutOfRange);
        }

        self.setting.set(value);
        Ok(())
    }

    pub fn reset(&mut self) {
        self.setting.reset();
    }
}

fn in_range<T: PartialOrd>(value: &T, min: &T, max: &T) -> Result<bool, SettingError> {
    let lower = value.partial_cmp(min).ok_or(SettingError::Unordered)?;
    let upper = value.partial_cmp(max).ok_or(SettingError::Unordered)?;

    Ok(lower != std::cmp::Ordering::Less && upper != std::cmp::Ordering::Greater)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_setting_accepts_endpoints_and_rejects_outside_values() {
        let mut setting = BoundedSetting::new(0.5_f32, 0.0..=1.0).unwrap();

        assert!(setting.set(0.0).is_ok());
        assert!(setting.set(1.0).is_ok());
        assert_eq!(setting.set(1.1), Err(SettingError::OutOfRange));
        assert_eq!(*setting.get(), 1.0);
    }

    #[test]
    fn bounded_setting_rejects_nan() {
        assert_eq!(
            BoundedSetting::new(f32::NAN, 0.0..=1.0).unwrap_err(),
            SettingError::Unordered,
        );

        let mut setting = BoundedSetting::new(0.5_f32, 0.0..=1.0).unwrap();
        assert_eq!(setting.set(f32::NAN), Err(SettingError::Unordered));
        assert_eq!(*setting.get(), 0.5);
    }

    #[test]
    fn reset_restores_the_original_default() {
        let mut setting = BoundedSetting::new(0.75_f32, 0.0..=1.0).unwrap();
        setting.set(0.25).unwrap();
        setting.reset();
        assert_eq!(*setting.get(), 0.75);
    }
}
