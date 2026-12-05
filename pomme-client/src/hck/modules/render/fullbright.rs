//! FullBright module state and its native settings.

use crate::hck::modules::{
    ModuleCategory, ModuleData, ModuleDefinition, ModuleId, SettingDefinition, SettingId,
    SettingValueKind,
};
use crate::hck::modules::settings::BoundedSetting;

pub const ID: ModuleId = ModuleId::FullBright;

pub const LIGHTMAP_GROUP: SettingId = SettingId::new(0);
pub const MULTIPLIER_SETTING: SettingId = SettingId::new(0);

static LIGHTMAP_SETTINGS: &[SettingDefinition] = &[SettingDefinition::value(
    MULTIPLIER_SETTING,
    "Multiplier",
    "Scales the FullBright lightmap contribution.",
    SettingValueKind::Number,
)];

static SETTINGS: &[SettingDefinition] = &[SettingDefinition::group(
    LIGHTMAP_GROUP,
    "Lightmap",
    "Lightmap-related settings.",
    LIGHTMAP_SETTINGS,
)];

/// FullBright-specific configuration.
///
/// This is deliberately a concrete Rust struct. The object tree only exposes
/// the setting through a typed accessor; it does not store a parallel map of
/// string keys and dynamically typed values.
#[derive(Debug, Clone)]
pub struct FullBright {
    lightmap: LightmapSettings,
}

#[derive(Debug, Clone)]
struct LightmapSettings {
    multiplier: BoundedSetting<f32>,
}

impl Default for FullBright {
    fn default() -> Self {
        Self {
            lightmap: LightmapSettings {
                multiplier: BoundedSetting::new(1.0, 0.0..=1.0)
                    .expect("FullBright multiplier defaults must be valid"),
            },
        }
    }
}

impl FullBright {
    pub fn multiplier(&self) -> f32 {
        *self.lightmap.multiplier.get()
    }

    pub fn multiplier_default(&self) -> f32 {
        *self.lightmap.multiplier.default_value()
    }

    pub fn multiplier_range(&self) -> &std::ops::RangeInclusive<f32> {
        self.lightmap.multiplier.range()
    }

    pub(crate) fn setting_value(&self, path: &[SettingId]) -> Option<super::super::SettingValue> {
        match path {
            [group, setting]
                if *group == LIGHTMAP_GROUP && *setting == MULTIPLIER_SETTING =>
            {
                Some(super::super::SettingValue::F32(self.multiplier()))
            }
            _ => None,
        }
    }

    pub(crate) fn set_setting(
        &mut self,
        path: &[SettingId],
        value: super::super::SettingValue,
    ) -> Result<(), super::super::ModuleSettingError> {
        match (path, value) {
            ([group, setting], super::super::SettingValue::F32(value))
                if *group == LIGHTMAP_GROUP && *setting == MULTIPLIER_SETTING =>
            {
                self.lightmap
                    .multiplier
                    .set(value)
                    .map_err(super::super::ModuleSettingError::from)
            }
            ([group, setting], _) if *group == LIGHTMAP_GROUP && *setting == MULTIPLIER_SETTING => {
                Err(super::super::ModuleSettingError::TypeMismatch)
            }
            _ => Err(super::super::ModuleSettingError::UnknownSetting),
        }
    }

    pub(crate) fn reset_setting(
        &mut self,
        path: &[SettingId],
    ) -> Result<(), super::super::ModuleSettingError> {
        match path {
            [group, setting]
                if *group == LIGHTMAP_GROUP && *setting == MULTIPLIER_SETTING =>
            {
                self.lightmap.multiplier.reset();
                Ok(())
            }
            _ => Err(super::super::ModuleSettingError::UnknownSetting),
        }
    }

    pub(crate) fn reset_group(
        &mut self,
        path: &[SettingId],
    ) -> Result<(), super::super::ModuleSettingError> {
        match path {
            [group] if *group == LIGHTMAP_GROUP => {
                self.lightmap.multiplier.reset();
                Ok(())
            }
            [] => {
                *self = Self::default();
                Ok(())
            }
            _ => Err(super::super::ModuleSettingError::UnknownSetting),
        }
    }
}

pub fn create_data() -> ModuleData {
    ModuleData::FullBright(FullBright::default())
}

pub const DEFINITION: ModuleDefinition = ModuleDefinition::with_defaults(
    ID,
    ModuleCategory::Render,
    "FullBright",
    "Removes darkness from the world lightmap.",
    SETTINGS,
    false,
    None,
    create_data,
);
