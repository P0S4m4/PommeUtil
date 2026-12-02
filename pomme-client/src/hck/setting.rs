use std::ops::RangeInclusive;

pub struct Setting<T> {
    value: T,
    default: T,
}
pub struct BoundedSetting<T> {
    setting: Setting<T>,
    range: RangeInclusive<T>,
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

    pub fn default(&self) -> &T {
        &self.default
    }
}
impl<T: Clone + PartialOrd> BoundedSetting<T> {
    pub fn new(default: T, range: RangeInclusive<T>) -> Self {
        Self {
            setting: Setting::new(default),
            range,
        }
    }

    pub fn get(&self) -> &T {
        self.setting.get()
    }

    pub fn default(&self) -> &T {
        self.setting.default()
    }

    pub fn range(&self) -> &RangeInclusive<T> {
        &self.range
    }

    pub fn set(&mut self, value: T) {
        self.setting.set(value);
    }

    pub fn reset(&mut self) {
        self.setting.reset();
    }
}
