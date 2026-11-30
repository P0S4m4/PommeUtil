use winit::keyboard::KeyCode;

use crate::hck::objects::ObjectKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectAction {
    Toggle,
    Edit,
    Reset,
    Select,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObjectBinding {
    pub key: KeyCode,
    pub name: &'static str,
    pub action: ObjectAction,
}

impl ObjectBinding {
    pub const fn new(
        key: KeyCode,
        name: &'static str,
        action: ObjectAction,
    ) -> Self {
        Self { key, name, action }
    }
}

/// Changes to the default bindings of one particular object.
///
/// Set replaces an inherited binding with the same key.
/// Remove removes an inherited binding.
#[derive(Debug, Clone, Copy)]
pub enum ObjectBindingOverride {
    Set(ObjectBinding),
    Remove(KeyCode),
}

// =============================================================
// Type defaults
// =============================================================

const MODULE_DEFAULTS: &[ObjectBinding] = &[
    ObjectBinding::new(
        KeyCode::KeyT,
        "Toggle",
        ObjectAction::Toggle,
    ),
    ObjectBinding::new(
        KeyCode::KeyR,
        "Reset settings",
        ObjectAction::Reset,
    ),
];

const EDITABLE_SETTING_DEFAULTS: &[ObjectBinding] = &[
    ObjectBinding::new(
        KeyCode::KeyE,
        "Edit",
        ObjectAction::Edit,
    ),
    ObjectBinding::new(
        KeyCode::KeyR,
        "Reset value",
        ObjectAction::Reset,
    ),
];

const TOGGLEABLE_SETTING_DEFAULTS: &[ObjectBinding] = &[
    ObjectBinding::new(
        KeyCode::KeyT,
        "Toggle",
        ObjectAction::Toggle,
    ),
    ObjectBinding::new(
        KeyCode::KeyR,
        "Reset value",
        ObjectAction::Reset,
    ),
];

const VALUE_SETTING_DEFAULTS: &[ObjectBinding] = &[
    ObjectBinding::new(
        KeyCode::KeyR,
        "Reset value",
        ObjectAction::Reset,
    ),
];

// =============================================================
// Binding composition
// =============================================================

/// Produces the final binding set for an object.
///
/// Composition order:
/// 1. Type defaults.
/// 2. Object-specific overrides.
///
/// Later overrides win for the same key.
pub fn compose_object_bindings(
    kind: ObjectKind,
    editable: bool,
    toggleable: bool,
    overrides: &[ObjectBindingOverride],
) -> Vec<ObjectBinding> {
    let defaults = match kind {
        ObjectKind::Module => MODULE_DEFAULTS,

        ObjectKind::Setting {
            value_kind: Some(_),
        } if toggleable => TOGGLEABLE_SETTING_DEFAULTS,

        ObjectKind::Setting {
            value_kind: Some(_),
        } if editable => EDITABLE_SETTING_DEFAULTS,

        ObjectKind::Setting {
            value_kind: Some(_),
        } => VALUE_SETTING_DEFAULTS,

        _ => &[],
    };

    let mut result = defaults.to_vec();

    for override_ in overrides {
        match *override_ {
            ObjectBindingOverride::Set(binding) => {
                if let Some(existing) = result
                    .iter_mut()
                    .find(|existing| existing.key == binding.key)
                {
                    *existing = binding;
                } else {
                    result.push(binding);
                }
            }

            ObjectBindingOverride::Remove(key) => {
                result.retain(|binding| binding.key != key);
            }
        }
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hck::settings::SettingKind;

    fn find(
        bindings: &[ObjectBinding],
        key: KeyCode,
    ) -> Option<ObjectBinding> {
        bindings.iter().find(|binding| binding.key == key).copied()
    }

    #[test]
    fn module_has_toggle_and_reset_defaults() {
        let bindings = compose_object_bindings(
            ObjectKind::Module,
            false,
            true,
            &[],
        );

        assert_eq!(
            find(&bindings, KeyCode::KeyT).unwrap().action,
            ObjectAction::Toggle,
        );

        assert_eq!(
            find(&bindings, KeyCode::KeyR).unwrap().action,
            ObjectAction::Reset,
        );

        assert_eq!(bindings.len(), 2);
    }

    #[test]
    fn editable_setting_has_edit_and_reset_defaults() {
        let bindings = compose_object_bindings(
            ObjectKind::Setting {
                value_kind: Some(SettingKind::Float {
                    default: 1.0,
                    bounds: None,
                }),
            },
            true,
            false,
            &[],
        );

        assert_eq!(
            find(&bindings, KeyCode::KeyE).unwrap().action,
            ObjectAction::Edit,
        );

        assert_eq!(
            find(&bindings, KeyCode::KeyR).unwrap().action,
            ObjectAction::Reset,
        );

        assert_eq!(bindings.len(), 2);
    }

    #[test]
    fn boolean_setting_has_toggle_and_reset_defaults() {
        let bindings = compose_object_bindings(
            ObjectKind::Setting {
                value_kind: Some(SettingKind::Bool { default: false }),
            },
            false,
            true,
            &[],
        );

        assert_eq!(
            find(&bindings, KeyCode::KeyT).unwrap().action,
            ObjectAction::Toggle,
        );

        assert_eq!(
            find(&bindings, KeyCode::KeyR).unwrap().action,
            ObjectAction::Reset,
        );

        assert_eq!(bindings.len(), 2);
    }

    #[test]
    fn value_setting_that_is_not_editable_still_has_reset() {
        let bindings = compose_object_bindings(
            ObjectKind::Setting {
                value_kind: Some(SettingKind::Choice {
                    default: crate::hck::settings::ChoiceId(0),
                    choices: &[],
                }),
            },
            false,
            false,
            &[],
        );

        assert_eq!(bindings.len(), 1);
        assert_eq!(
            find(&bindings, KeyCode::KeyR).unwrap().action,
            ObjectAction::Reset,
        );
    }

    #[test]
    fn namespace_has_no_default_bindings() {
        let bindings = compose_object_bindings(
            ObjectKind::Setting { value_kind: None },
            false,
            false,
            &[],
        );

        assert!(bindings.is_empty());
    }

    #[test]
    fn override_replaces_inherited_binding() {
        static OVERRIDES: &[ObjectBindingOverride] = &[
            ObjectBindingOverride::Set(ObjectBinding::new(
                KeyCode::KeyT,
                "Custom action",
                ObjectAction::Reset,
            )),
        ];

        let bindings = compose_object_bindings(
            ObjectKind::Module,
            false,
            true,
            OVERRIDES,
        );

        let toggle = find(&bindings, KeyCode::KeyT).unwrap();

        assert_eq!(toggle.name, "Custom action");
        assert_eq!(toggle.action, ObjectAction::Reset);
        assert_eq!(bindings.len(), 2);
    }

    #[test]
    fn override_removes_inherited_binding() {
        static OVERRIDES: &[ObjectBindingOverride] = &[
            ObjectBindingOverride::Remove(KeyCode::KeyT),
        ];

        let bindings = compose_object_bindings(
            ObjectKind::Module,
            false,
            true,
            OVERRIDES,
        );

        assert!(find(&bindings, KeyCode::KeyT).is_none());
        assert!(find(&bindings, KeyCode::KeyR).is_some());
        assert_eq!(bindings.len(), 1);
    }
}
