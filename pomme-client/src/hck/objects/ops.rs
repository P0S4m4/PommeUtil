use super::{ObjectId, ObjectKind, ObjectResolveError, ObjectResolver};
use crate::hck::ModuleManager;
use crate::hck::settings::{SettingError, SettingValue};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectOperationError {
    Resolve(ObjectResolveError),
    NotEditable(ObjectId),
    NotToggleable(ObjectId),
    NotSelectable(ObjectId),
    Setting(SettingError),
    NotResettable(ObjectId),
}

pub struct ObjectOperations;

impl ObjectOperations {
    pub fn set_value(
        manager: &mut ModuleManager,
        id: ObjectId,
        value: SettingValue,
    ) -> Result<(), ObjectOperationError> {
        let view = ObjectResolver
            .resolve(manager, id)
            .map_err(ObjectOperationError::Resolve)?;

        // Boolean prompts are toggleable rather than editable.
        let allowed = view.editable || (view.toggleable && matches!(&value, SettingValue::Bool(_)));

        if !allowed {
            return Err(ObjectOperationError::NotEditable(id));
        }

        let ObjectId::Setting { module, setting } = id else {
            return Err(ObjectOperationError::NotEditable(id));
        };

        manager
            .set_setting(module, setting, value)
            .map_err(ObjectOperationError::Setting)
    }

    pub fn toggle(manager: &mut ModuleManager, id: ObjectId) -> Result<(), ObjectOperationError> {
        let view = ObjectResolver
            .resolve(manager, id)
            .map_err(ObjectOperationError::Resolve)?;

        if !view.toggleable {
            return Err(ObjectOperationError::NotToggleable(id));
        }

        match id {
            ObjectId::Module(module) => {
                manager.toggle(module);
                Ok(())
            }

            ObjectId::Setting { module, setting } => {
                let current = manager
                    .settings(module)
                    .and_then(|store| store.get(setting))
                    .and_then(|value| match value {
                        SettingValue::Bool(value) => Some(*value),
                        _ => None,
                    })
                    .ok_or(ObjectOperationError::NotToggleable(id))?;

                manager
                    .set_setting(module, setting, SettingValue::Bool(!current))
                    .map_err(ObjectOperationError::Setting)
            }

            ObjectId::Choice {
                module,
                setting,
                choice,
            } => {
                let Some(SettingValue::ChoiceList(mut values)) = manager
                    .settings(module)
                    .and_then(|store| store.get(setting))
                    .cloned()
                else {
                    return Err(ObjectOperationError::NotToggleable(id));
                };

                if values.contains(&choice) {
                    values.retain(|value| *value != choice);
                } else {
                    values.push(choice);
                }

                manager
                    .set_setting(module, setting, SettingValue::ChoiceList(values))
                    .map_err(ObjectOperationError::Setting)
            }

            _ => Err(ObjectOperationError::NotToggleable(id)),
        }
    }

    pub fn select(manager: &mut ModuleManager, id: ObjectId) -> Result<(), ObjectOperationError> {
        let view = ObjectResolver
            .resolve(manager, id)
            .map_err(ObjectOperationError::Resolve)?;

        if !view.selectable {
            return Err(ObjectOperationError::NotSelectable(id));
        }

        let ObjectId::Choice {
            module,
            setting,
            choice,
        } = id
        else {
            return Err(ObjectOperationError::NotSelectable(id));
        };

        manager
            .set_setting(module, setting, SettingValue::Choice(choice))
            .map_err(ObjectOperationError::Setting)
    }

    /// Resets a module's settings or one individual setting.
    ///
    /// Module enabled state is not affected.
    pub fn reset(manager: &mut ModuleManager, id: ObjectId) -> Result<(), ObjectOperationError> {
        let view = ObjectResolver
            .resolve(manager, id)
            .map_err(ObjectOperationError::Resolve)?;

        match id {
            ObjectId::Module(module) => manager
                .settings_mut(module)
                .ok_or(ObjectOperationError::NotResettable(id))?
                .reset_all()
                .map_err(ObjectOperationError::Setting),

            ObjectId::Setting { module, setting } => {
                if !matches!(
                    view.kind,
                    ObjectKind::Setting {
                        value_kind: Some(_)
                    }
                ) {
                    return Err(ObjectOperationError::NotResettable(id));
                }

                manager
                    .settings_mut(module)
                    .ok_or(ObjectOperationError::NotResettable(id))?
                    .reset(setting)
                    .map_err(ObjectOperationError::Setting)
            }

            _ => Err(ObjectOperationError::NotResettable(id)),
        }
    }
}
