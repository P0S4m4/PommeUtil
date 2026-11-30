use crate::hck::bindings::ObjectBindingOverride;
use crate::hck::{
    modules::SettingId,
    settings::{ChoiceId, SettingKind, ValueRange},
};

use super::ObjectId;

#[derive(Debug, Clone, Copy)]
pub enum ObjectKind {
    Root,
    ModuleGroup,
    Module,
    Setting {
        value_kind: Option<SettingKind>,
    },
    Choice,
}

#[derive(Debug, Clone, Copy)]
pub enum ObjectValue<'a> {
    None,

    Bool(bool),
    Integer(i64),
    Float(f32),

    IntegerRange(ValueRange<i64>),
    FloatRange(ValueRange<f32>),

    Choice(ChoiceId),
    ChoiceList(&'a [ChoiceId]),

    String(&'a str),

    ChoiceSelected(bool),
}

#[derive(Debug, Clone, Copy)]
pub struct ObjectView<'a> {
    pub id: ObjectId,
    pub parent: Option<ObjectId>,

    pub name: &'static str,
    pub description: &'static str,

    pub kind: ObjectKind,
    pub value: ObjectValue<'a>,

    pub has_children: bool,
    pub editable: bool,
    pub toggleable: bool,
    pub selectable: bool,

    pub binding_overrides: &'static [ObjectBindingOverride],
}

impl<'a> ObjectView<'a> {
    pub fn empty(
        id: ObjectId,
        parent: Option<ObjectId>,
        name: &'static str,
        description: &'static str,
        kind: ObjectKind,
        has_children: bool,
    ) -> Self {
        Self {
            id,
            parent,
            name,
            description,
            kind,
            value: ObjectValue::None,
            has_children,
            editable: false,
            toggleable: false,
            selectable: false,
            binding_overrides: &[],
        }
    }
}
