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
use crate::ui::text::TextSpan;

use super::HckUiState;

const BG: [f32; 4] = [0.025, 0.032, 0.046, 0.94];
const STATUS_BG: [f32; 4] = [0.12, 0.16, 0.22, 0.98];
const MESSAGE_BG: [f32; 4] = [0.015, 0.020, 0.030, 0.98];

const SELECTION_BG: [f32; 4] = [0.14, 0.22, 0.32, 0.90];

const ACCENT: [f32; 4] = [0.43, 0.70, 1.0, 1.0];
const TEXT: [f32; 4] = [0.88, 0.91, 0.96, 1.0];
const MUTED: [f32; 4] = [0.56, 0.62, 0.71, 1.0];
const VALUE: [f32; 4] = [0.63, 0.84, 0.72, 1.0];

const SCALE: f32 = 1.0;
const FONT_RASTER_SIZE: f32 = 12.0;
const FONT_SCALE: f32 = 8.0;

const LINE_HEIGHT: f32 = 24.0;
const HEADER_HEIGHT: f32 = LINE_HEIGHT;
const ROW_HEIGHT: f32 = LINE_HEIGHT;
const STATUS_HEIGHT: f32 = LINE_HEIGHT;
const MESSAGE_HEIGHT: f32 = LINE_HEIGHT;

/// Builds the full-screen HCK overlay.
///
/// `gui_scale` is intentionally ignored. HCK uses its own UI scale.
pub fn build(
    elements: &mut Vec<MenuElement>,
    screen_w: f32,
    screen_h: f32,
    _gui_scale: f32,
    manager: &ModuleManager,
    ui: &mut HckUiState,
) {
    if !ui.is_open() || screen_w <= 0.0 || screen_h <= 0.0 {
        return;
    }

    let resolver = ObjectResolver;

    ui.navigation.reconcile(manager);

    let margin = line_text_y(0.0);

    // The two bottom rows are reserved independently of Pomme's GUI scale.
    let message_y = screen_h - MESSAGE_HEIGHT;
let status_y = message_y - STATUS_HEIGHT;

let header_height = HEADER_HEIGHT;
    let canvas_y = header_height;
    let canvas_bottom = status_y;

    let row_height = line_text_y(ROW_HEIGHT);
    let available_height = (canvas_bottom - canvas_y).max(0.0);

    let visible_rows = (available_height / row_height)
        .floor()
        .max(1.0) as usize;

    let path = ui.navigation.path.clone();
    let children = ui.navigation.children(manager);
    let selected = ui.navigation.selected;

    let selected_index = selected
        .and_then(|id| children.iter().position(|child| *child == id))
        .unwrap_or(0);

    let visible_range = ui.navigation.visible_range(
        children.len(),
        selected_index,
        visible_rows,
    );

    // -------------------------------------------------------------
    // Full-screen background
    // -------------------------------------------------------------

    elements.push(rect(
        0.0,
        0.0,
        screen_w,
        screen_h,
        BG,
    ));

    // -------------------------------------------------------------
    // Header / namespace
    // -------------------------------------------------------------

    let breadcrumb = path
        .iter()
        .filter_map(|id| resolver.resolve(manager, *id).ok())
        .map(|view| view.name)
        .collect::<Vec<_>>()
        .join(" / ");

push_spans(
    elements,
    margin,
    8.0,
    vec![
        make_span("HCK", ACCENT),
        make_span("  ", MUTED),
        make_span(breadcrumb, TEXT),
    ],
);

    // Header separator.
    elements.push(rect(
        0.0,
        header_height - SCALE,
        screen_w,
        SCALE,
        STATUS_BG,
    ));

    // -------------------------------------------------------------
    // Main canvas
    // -------------------------------------------------------------

    elements.push(MenuElement::ScissorPush {
        x: 0.0,
        y: canvas_y,
        w: screen_w,
        h: available_height,
    });

    for index in visible_range {
        let id = children[index];

        let Ok(view) = resolver.resolve(manager, id) else {
            continue;
        };

        let row_y = canvas_y
            + (index - ui.navigation.scroll) as f32 * row_height;

        let is_selected = selected == Some(id);

        if is_selected {
            elements.push(rect(
                0.0,
                row_y,
                screen_w,
                row_height,
                SELECTION_BG,
            ));

            // Left-side marker belongs to the selected row.
            elements.push(rect(
                0.0,
                row_y,
                line_text_y(0.0),
                row_height,
                ACCENT,
            ));
        }

        let prefix = if is_selected { "> " } else { "  " };
        let suffix = if view.has_children { "  >" } else { "" };

        push_text(
            elements,
            margin,
            line_text_y(row_y),
            format!("{prefix}{}{suffix}", view.name),
            FONT_SCALE,
            if is_selected { TEXT } else { MUTED },
        );

        if let Some(value) = format_value(
            &resolver,
            manager,
            id,
            view.kind,
            view.value,
        ) {
            push_text(
                elements,
                screen_w * 0.72,
                line_text_y(row_y),
                value,
                FONT_SCALE,
                VALUE,
            );
        }
    }

    elements.push(MenuElement::ScissorPop);

    // -------------------------------------------------------------
    // Status bar / modeline
    // -------------------------------------------------------------

    elements.push(rect(
        0.0,
        status_y,
        screen_w,
        STATUS_HEIGHT,
        STATUS_BG,
    ));

    // Vertical accent belongs to the status bar.
    elements.push(rect(
        0.0,
        status_y,
        line_text_y(0.0),
        STATUS_HEIGHT,
        ACCENT,
    ));

    let position = if children.is_empty() {
        "0/0".to_owned()
    } else {
        format!("{}/{}", selected_index + 1, children.len())
    };

    let selected_name = selected
        .and_then(|id| resolver.resolve(manager, id).ok())
        .map_or("", |view| view.name);

push_spans(
    elements,
    margin,
    status_y + 4.0,
    vec![
        make_span(
            "NORMAL",
            [0.70, 0.84, 1.0, 1.0],
        ),
        make_span("  ", TEXT),
        make_span("Modules", TEXT),
        make_span(
            format!("  {selected_name}"),
            MUTED,
        ),
        make_span(
            format!("  {position}"),
            VALUE,
        ),
    ],
);

    // -------------------------------------------------------------
    // Message bar / minibuffer position
    // -------------------------------------------------------------

    elements.push(rect(
        0.0,
        message_y,
        screen_w,
        MESSAGE_HEIGHT,
        MESSAGE_BG,
    ));

    // No prompt marker and no cursor unless an actual prompt is active.
    if !ui.message().is_empty() {
        push_text(
            elements,
            margin,
            line_text_y(message_y),
            ui.message().to_owned(),
            FONT_RASTER_SIZE,
            MUTED,
        );
    }
}

fn rect(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    color: [f32; 4],
) -> MenuElement {
    MenuElement::Rect {
        x,
        y,
        w,
        h,
        corner_radius: 0.0,
        color,
    }
}

/// Renders all HCK text using its dedicated font.
///
/// This requires the `ttf-fonts` Cargo feature and a loaded
/// `hck:default` font resource.
fn push_text(
    elements: &mut Vec<MenuElement>,
    x: f32,
    y: f32,
    text: String,
    scale: f32,
    color: [f32; 4],
) {
    let mut span = TextSpan::new(text, color);

    span.font = Some("hck:default".to_owned());

    // TextSpans normally draws Minecraft-style shadows. We don't want them.
    span.shadow_color = Some([0.0, 0.0, 0.0, 0.0]);

    elements.push(MenuElement::TextSpans {
        x,
        y,
        spans: vec![span],
        scale,
        centered: false,
    });
}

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

        ObjectValue::String(value) => Some(value.to_owned()),

        ObjectValue::ChoiceSelected(selected) => {
            Some(if selected { "[x]" } else { "[ ]" }.to_owned())
        }
    }
}

fn choice_name(
    resolver: &ObjectResolver,
    manager: &ModuleManager,
    setting: ObjectId,
    choice: ChoiceId,
) -> Option<String> {
    resolver
        .children(manager, setting)
        .ok()?
        .into_iter()
        .find_map(|id| match id {
            ObjectId::Choice {
                choice: current,
                ..
            } if current == choice => resolver
                .resolve(manager, id)
                .ok()
                .map(|view| view.name.to_owned()),

            _ => None,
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

fn make_span(
    text: impl Into<String>,
    color: [f32; 4],
) -> TextSpan {
    let mut span = TextSpan::new(text.into(), color);

    span.font = Some("hck:default".to_owned());
    span.shadow_color = Some([0.0, 0.0, 0.0, 0.0]);

    span
}

fn push_spans(
    elements: &mut Vec<MenuElement>,
    x: f32,
    y: f32,
    spans: Vec<TextSpan>,
) {
    elements.push(MenuElement::TextSpans {
        x,
        y,
        spans,
        scale: FONT_SCALE,
        centered: false,
    });
}

fn line_text_y(line_top: f32) -> f32 {
    (line_top + (LINE_HEIGHT - FONT_RASTER_SIZE) * 0.5).round()
}
