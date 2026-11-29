use crate::hck::{
    ModuleManager,
    settings::{SettingError, SettingValue},
};

use super::{ObjectId, ObjectResolveError, ObjectResolver};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectOperationError {
    Resolve(ObjectResolveError),
    NotEditable(ObjectId),
    NotToggleable(ObjectId),
    NotSelectable(ObjectId),
    Setting(SettingError),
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
        let allowed = view.editable
            || (view.toggleable && matches!(&value, SettingValue::Bool(_)));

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

    pub fn toggle(
        manager: &mut ModuleManager,
        id: ObjectId,
    ) -> Result<(), ObjectOperationError> {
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
                    .set_setting(
                        module,
                        setting,
                        SettingValue::Bool(!current),
                    )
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
                    .set_setting(
                        module,
                        setting,
                        SettingValue::ChoiceList(values),
                    )
                    .map_err(ObjectOperationError::Setting)
            }

            _ => Err(ObjectOperationError::NotToggleable(id)),
        }
    }

    pub fn select(
        manager: &mut ModuleManager,
        id: ObjectId,
    ) -> Result<(), ObjectOperationError> {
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
}
