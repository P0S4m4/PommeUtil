
use crate::hck::{
    ModuleManager,
    objects::{
        ObjectId,
        ObjectKind,
        ObjectResolver,
        ObjectValue,
    },
    settings::ChoiceId,
};

use crate::renderer::pipelines::menu_overlay::MenuElement;

use super::HckUiState;

const COLOR_BACKGROUND: [f32; 4] = [0.025, 0.030, 0.045, 0.94];
const COLOR_DIM: [f32; 4] = [0.0, 0.0, 0.0, 0.28];
const COLOR_HEADER: [f32; 4] = [0.20, 0.55, 0.90, 1.0];
const COLOR_TEXT: [f32; 4] = [0.92, 0.93, 0.97, 1.0];
const COLOR_MUTED: [f32; 4] = [0.58, 0.62, 0.70, 1.0];
const COLOR_VALUE: [f32; 4] = [0.60, 0.85, 0.72, 1.0];
const COLOR_SELECTED: [f32; 4] = [0.16, 0.30, 0.46, 0.92];

/// Appends the HCK interface to Pomme's in-game MenuElement list.
pub fn build(
    elements: &mut Vec<MenuElement>,
    screen_w: f32,
    screen_h: f32,
    gui_scale: f32,
    manager: &ModuleManager,
    ui: &mut HckUiState,
) {
    if !ui.is_open() {
        return;
    }

    let resolver = ObjectResolver;

    ui.navigation.reconcile(manager);

    let path = ui.navigation.path.clone();
    let children = ui.navigation.children(manager);
    let selected = ui.navigation.selected;

    let selected_index = selected
        .and_then(|id| children.iter().position(|child| *child == id))
        .unwrap_or(0);

    let scale = gui_scale.max(0.5);
    let margin = 16.0 * scale;

    let panel_w = (screen_w * 0.72)
        .min(560.0 * scale)
        .min((screen_w - margin * 2.0).max(1.0));

    let panel_h = (screen_h * 0.80)
        .min(440.0 * scale)
        .min((screen_h - margin * 2.0).max(1.0));

    let panel_x = (screen_w - panel_w) * 0.5;
    let panel_y = (screen_h - panel_h) * 0.5;

    let pad = 14.0 * scale;
    let row_h = 18.0 * scale;

    let rows_y = panel_y + 58.0 * scale;
    let footer_h = 30.0 * scale;
    let footer_y = panel_y + panel_h - footer_h;

    let visible_rows = ((footer_y - rows_y) / row_h)
        .floor()
        .max(1.0) as usize;

    let visible_range = ui.navigation.visible_range(
        children.len(),
        selected_index,
        visible_rows,
    );

    // Blurred and dimmed background.
    elements.push(MenuElement::BlurBackground);

    elements.push(MenuElement::Rect {
        x: 0.0,
        y: 0.0,
        w: screen_w,
        h: screen_h,
        corner_radius: 0.0,
        color: COLOR_DIM,
    });

    // Main panel.
    elements.push(MenuElement::Rect {
        x: panel_x,
        y: panel_y,
        w: panel_w,
        h: panel_h,
        corner_radius: 6.0 * scale,
        color: COLOR_BACKGROUND,
    });

    // Header.
    elements.push(MenuElement::Text {
        x: panel_x + pad,
        y: panel_y + 12.0 * scale,
        text: "HCK".to_owned(),
        scale: 12.0 * scale,
        color: COLOR_HEADER,
        centered: false,
    });

    elements.push(MenuElement::Text {
        x: panel_x + panel_w - pad,
        y: panel_y + 14.0 * scale,
        text: "F8  Close".to_owned(),
        scale: 7.0 * scale,
        color: COLOR_MUTED,
        centered: false,
    });

    // Current namespace breadcrumb.
    let breadcrumb = path
        .iter()
        .filter_map(|id| resolver.resolve(manager, *id).ok())
        .map(|view| view.name)
        .collect::<Vec<_>>()
        .join(" / ");

    elements.push(MenuElement::Text {
        x: panel_x + pad,
        y: panel_y + 36.0 * scale,
        text: breadcrumb,
        scale: 8.0 * scale,
        color: COLOR_MUTED,
        centered: false,
    });

    // Current namespace children.
    elements.push(MenuElement::ScissorPush {
        x: panel_x,
        y: rows_y,
        w: panel_w,
        h: (footer_y - rows_y).max(0.0),
    });

    for index in visible_range {
        let id = children[index];

        let Ok(view) = resolver.resolve(manager, id) else {
            continue;
        };

        let row_y = rows_y + (index - ui.navigation.scroll) as f32 * row_h;
        let is_selected = selected == Some(id);

        if is_selected {
            elements.push(MenuElement::Rect {
                x: panel_x + 5.0 * scale,
                y: row_y,
                w: panel_w - 10.0 * scale,
                h: row_h,
                corner_radius: 3.0 * scale,
                color: COLOR_SELECTED,
            });
        }

        let name = if view.has_children {
            format!("{}  ›", view.name)
        } else {
            view.name.to_owned()
        };

        let name_color = if is_selected {
            COLOR_TEXT
        } else {
            COLOR_MUTED
        };

        elements.push(MenuElement::Text {
            x: panel_x + pad,
            y: row_y + 4.0 * scale,
            text: name,
            scale: 8.0 * scale,
            color: name_color,
            centered: false,
        });

        if let Some(value) = format_value(
            &resolver,
            manager,
            id,
            view.kind,
            view.value,
        ) {
            elements.push(MenuElement::Text {
                x: panel_x + panel_w * 0.68,
                y: row_y + 4.0 * scale,
                text: value,
                scale: 8.0 * scale,
                color: COLOR_VALUE,
                centered: false,
            });
        }
    }

    elements.push(MenuElement::ScissorPop);

    // Footer/status bar.
    elements.push(MenuElement::Rect {
        x: panel_x,
        y: footer_y,
        w: panel_w,
        h: footer_h,
        corner_radius: 0.0,
        color: [0.0, 0.0, 0.0, 0.20],
    });

    let selected_position = if children.is_empty() {
        "0/0".to_owned()
    } else {
        format!("{}/{}", selected_index + 1, children.len())
    };

    let status = format!(
        "NORMAL  {selected_position}   j/k Select   h Back   l/Enter Open   Space Toggle   Esc Close"
    );

    elements.push(MenuElement::Text {
        x: panel_x + pad,
        y: footer_y + 10.0 * scale,
        text: status,
        scale: 7.0 * scale,
        color: COLOR_MUTED,
        centered: false,
    });
}

/// Converts an actual object value into its display representation.
///
/// This is a presentation operation only. It does not store text.
fn format_value(
    resolver: &ObjectResolver,
    manager: &ModuleManager,
    object: ObjectId,
    kind: ObjectKind,
    value: ObjectValue<'_>,
) -> Option<String> {
    if matches!(kind, ObjectKind::Module) {
        return match value {
            ObjectValue::Bool(true) => Some("ON".to_owned()),
            ObjectValue::Bool(false) => Some("OFF".to_owned()),
            _ => None,
        };
    }

    match value {
        ObjectValue::None => None,

        ObjectValue::Bool(value) => {
            Some(if value { "[x]" } else { "[ ]" }.to_owned())
        }

        ObjectValue::Integer(value) => Some(value.to_string()),

        ObjectValue::Float(value) => Some(format_float(value)),

        ObjectValue::IntegerRange(value) => {
            Some(format!("{}..{}", value.min(), value.max()))
        }

        ObjectValue::FloatRange(value) => Some(format!(
            "{}..{}",
            format_float(value.min()),
            format_float(value.max()),
        )),

        ObjectValue::Choice(choice) => {
            choice_name(resolver, manager, object, choice)
        }

        ObjectValue::ChoiceList(values) => {
            Some(format!("{} selected", values.len()))
        }

        ObjectValue::String(value) => {
            Some(value.to_owned())
        }

        ObjectValue::ChoiceSelected(selected) => {
            Some(if selected { "[x]" } else { "[ ]" }.to_owned())
        }
    }
}

/// Resolves the display name of a selected enum choice.
fn choice_name(
    resolver: &ObjectResolver,
    manager: &ModuleManager,
    setting: ObjectId,
    choice: ChoiceId,
) -> Option<String> {
    let children = resolver.children(manager, setting).ok()?;

    children.into_iter().find_map(|id| {
        match id {
            ObjectId::Choice {
                choice: current,
                ..
            } if current == choice => {
                resolver
                    .resolve(manager, id)
                    .ok()
                    .map(|view| view.name.to_owned())
            }

            _ => None,
        }
    })
}

fn format_float(value: f32) -> String {
    let mut result = format!("{value:.3}");

    while result.ends_with('0') {
        result.pop();
    }

    if result.ends_with('.') {
        result.pop();
    }

    result
}
