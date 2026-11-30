use super::HckUiState;
use super::keymap::{self, BindingHint};
use crate::hck::ModuleManager;
use crate::hck::objects::{ObjectId, ObjectKind, ObjectResolver, ObjectValue};
use crate::hck::settings::ChoiceId;
use crate::renderer::pipelines::menu_overlay::MenuElement;
use crate::ui::text::TextSpan;

const BG: [f32; 4] = [0.025, 0.032, 0.046, 0.94];
const STATUS_BG: [f32; 4] = [0.12, 0.16, 0.22, 0.98];
const MESSAGE_BG: [f32; 4] = [0.015, 0.020, 0.030, 0.98];

const SELECTION_BG: [f32; 4] = [0.14, 0.22, 0.32, 0.90];

const ACCENT: [f32; 4] = [0.43, 0.70, 1.0, 1.0];
const TEXT: [f32; 4] = [0.88, 0.91, 0.96, 1.0];
const MUTED: [f32; 4] = [0.56, 0.62, 0.71, 1.0];
const VALUE: [f32; 4] = [0.63, 0.84, 0.72, 1.0];

const FONT_RASTER_SIZE: f32 = 15.0;
const FONT_SCALE: f32 = 8.0;

const LINE_HEIGHT: f32 = 24.0;

const HEADER_HEIGHT: f32 = LINE_HEIGHT;
const ROW_HEIGHT: f32 = LINE_HEIGHT;
const STATUS_HEIGHT: f32 = LINE_HEIGHT;
const MESSAGE_HEIGHT: f32 = LINE_HEIGHT;

const HORIZONTAL_PADDING: f32 = 8.0;
const ACCENT_WIDTH: f32 = 2.0;
const SEPARATOR_HEIGHT: f32 = 1.0;

const UI_GAP: f32 = 1.0;
const HINT_ROW_GAP: f32 = 1.0;

const FONT_ADVANCE_RATIO: f32 = 0.6;

const PROMPT_INPUT: [f32; 4] = [0.96, 0.97, 0.99, 1.0];
const DIGIT: [f32; 4] = [0.88, 0.96, 0.90, 1.0];
const PROMPT_MINUS: [f32; 4] = [0.96, 0.31, 0.36, 1.0];
const PROMPT_POINT: [f32; 4] = [1.0, 0.66, 0.32, 1.0];
const PROMPT_CURSOR: [f32; 4] = ACCENT;
const PROMPT_ERROR: [f32; 4] = [1.0, 0.38, 0.40, 1.0];
const METADATA_SEPARATOR: [f32; 4] = [0.40, 0.83, 0.94, 1.0];

const PROMPT_COUNTER: [f32; 4] = MUTED;

#[derive(Clone, Copy)]
struct HintDisplay {
    key: &'static str,
    name: &'static str,
}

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

    let margin = 8.0;

    let prompt_segments = ui.prompt_segments();
    let prompt_suggestions = ui.prompt_suggestions();

    let prompt_active = prompt_segments.is_some();

    // Limit the combined prompt and candidate area to one third of the screen.
    let max_prompt_height = (screen_h / 3.0).max(MESSAGE_HEIGHT);

    let max_candidate_rows = if prompt_active {
        ((max_prompt_height - MESSAGE_HEIGHT - UI_GAP) / LINE_HEIGHT)
            .floor()
            .max(0.0) as usize
    } else {
        0
    };

    let visible_candidate_rows = prompt_suggestions.len().min(max_candidate_rows);

    let candidate_area_height = if visible_candidate_rows == 0 {
        0.0
    } else {
        UI_GAP + visible_candidate_rows as f32 * LINE_HEIGHT
    };

    let prompt_panel_height = MESSAGE_HEIGHT + candidate_area_height;
    let message_y = screen_h - prompt_panel_height;

    // Resolve and wrap all available bindings.
    let hint_items: Vec<HintDisplay> = if let Some(prompt_hints) = ui.prompt_hints() {
        prompt_hints
            .iter()
            .map(|hint| HintDisplay {
                key: hint.key,
                name: hint.name,
            })
            .collect()
    } else {
        ui.binding_hints(manager)
            .into_iter()
            .map(|binding| HintDisplay {
                key: keymap::key_label(binding.key),
                name: binding.name,
            })
            .collect()
    };

    let hint_rows = wrap_binding_hints(&hint_items, screen_w - margin * 2.0);

    let hint_height = if hint_rows.is_empty() {
        0.0
    } else {
        hint_rows.len() as f32 * LINE_HEIGHT
            + hint_rows.len().saturating_sub(1) as f32 * HINT_ROW_GAP
    };

    // One-pixel gap between every UI region.
    let hint_y = message_y - UI_GAP - hint_height;

    let status_y = if hint_rows.is_empty() {
        message_y - UI_GAP - STATUS_HEIGHT
    } else {
        hint_y - UI_GAP - STATUS_HEIGHT
    };

    let header_height = HEADER_HEIGHT;

    // Leave one pixel after the header.
    let canvas_y = header_height + UI_GAP;

    // Leave one pixel before the status bar.
    let canvas_bottom = status_y - UI_GAP;

    let row_height = ROW_HEIGHT;

    let available_height = (canvas_bottom - canvas_y).max(0.0);

    let visible_rows = (available_height / row_height).floor().max(1.0) as usize;

    let path = ui.navigation.path.clone();
    let children = ui.navigation.children(manager);
    let selected = ui.navigation.selected;

    let selected_index = selected
        .and_then(|id| children.iter().position(|child| *child == id))
        .unwrap_or(0);

    let visible_range = ui
        .navigation
        .visible_range(children.len(), selected_index, visible_rows);

    // -------------------------------------------------------------
    // Full-screen background
    // -------------------------------------------------------------

    elements.push(rect(0.0, 0.0, screen_w, screen_h, BG));

    // -------------------------------------------------------------
    // Header / namespace
    // -------------------------------------------------------------

    let breadcrumb = path
        .iter()
        .skip(1)
        .filter_map(|id| resolver.resolve(manager, *id).ok())
        .map(|view| view.name)
        .collect::<Vec<_>>()
        .join(" / ");

    push_spans(
        elements,
        margin,
        line_text_y(0.0),
        vec![
            make_span("HCK", ACCENT),
            make_span("  ", MUTED),
            make_span(breadcrumb, TEXT),
        ],
    );

    // Header separator.
    elements.push(rect(
        0.0,
        header_height - SEPARATOR_HEIGHT,
        screen_w,
        SEPARATOR_HEIGHT,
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

        let row_y = canvas_y + (index - ui.navigation.scroll) as f32 * row_height;

        let is_selected = selected == Some(id);

        if is_selected {
            elements.push(rect(0.0, row_y, screen_w, row_height, SELECTION_BG));

            // Left-side marker belongs to the selected row.
            elements.push(rect(0.0, row_y, ACCENT_WIDTH, row_height, ACCENT));
        }

        let prefix = if view.has_children { "> " } else { "  " };
        let suffix = "";

        push_text(
            elements,
            margin,
            line_text_y(row_y),
            format!("{prefix}{}{suffix}", view.name),
            FONT_SCALE,
            if is_selected { TEXT } else { MUTED },
        );

        if let Some(value) = format_value(&resolver, manager, id, view.kind, view.value) {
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

    elements.push(rect(0.0, status_y, screen_w, STATUS_HEIGHT, STATUS_BG));

    // Vertical accent belongs to the status bar.
    elements.push(rect(0.0, status_y, ACCENT_WIDTH, STATUS_HEIGHT, ACCENT));

    let position = if children.is_empty() {
        "0/0".to_owned()
    } else {
        format!("{}/{}", selected_index + 1, children.len())
    };

    let selected_name = selected
        .and_then(|id| resolver.resolve(manager, id).ok())
        .map_or("", |view| view.name);

    // JetBrains Mono is monospaced, so its width is predictable.
    // This lets us right-align the selected object and position
    // without adding dependencies or exposing renderer internals.
    let right_text = if selected_name.is_empty() {
        position
    } else {
        format!("{selected_name}   {position}")
    };

    let character_width = FONT_RASTER_SIZE * FONT_ADVANCE_RATIO;

    let right_width = right_text.chars().count() as f32 * character_width;

    let right_x = (screen_w - margin - right_width).max(margin + 80.0);

    // Left side: current mode.
    push_text(
        elements,
        margin,
        line_text_y(status_y),
        ui.mode_label().to_owned(),
        FONT_SCALE,
        [0.70, 0.84, 1.0, 1.0],
    );

    // Right side: selected object, followed by position.
    push_text(
        elements,
        right_x,
        line_text_y(status_y),
        right_text,
        FONT_SCALE,
        VALUE,
    );

    // -------------------------------------------------------------
    // Binding suggestions
    // -------------------------------------------------------------

    // -------------------------------------------------------------
    // Binding suggestions
    // -------------------------------------------------------------

    for (row_index, row) in hint_rows.iter().enumerate() {
        let row_y = hint_y + row_index as f32 * (LINE_HEIGHT + HINT_ROW_GAP);

        // Each hint line has its own background, leaving the one-pixel
        // separation between consecutive lines visible.
        elements.push(rect(0.0, row_y, screen_w, LINE_HEIGHT, STATUS_BG));

        let mut spans = Vec::new();

        for binding in row {
            spans.push(make_span(binding.key, ACCENT));

            spans.push(make_span(format!(" {}", binding.name), TEXT));

            spans.push(make_span("    ", MUTED));
        }

        push_spans(elements, margin, line_text_y(row_y), spans);
    }

    // -------------------------------------------------------------
    // Message bar / minibuffer position
    // -------------------------------------------------------------

    elements.push(rect(
        0.0,
        message_y,
        screen_w,
        prompt_panel_height,
        MESSAGE_BG,
    ));

    if let Some(message) = ui.cancelled_message() {
        let mut spans = Vec::new();

        if !message.is_empty() {
            spans.push(make_span(message.to_owned(), MUTED));
            spans.push(make_span("  ", MUTED));
        }

        spans.push(make_span("Alt+g", PROMPT_MINUS));

        push_spans(elements, margin, line_text_y(message_y), spans);
    } else if let Some(segments) = prompt_segments {
        let spans = segments
            .into_iter()
            .map(|segment| {
                let color = match segment.kind {
                    super::prompt::PromptSegmentKind::Name => TEXT,
                    super::prompt::PromptSegmentKind::Bracket => MUTED,

                    super::prompt::PromptSegmentKind::MetadataNumber => DIGIT,
                    super::prompt::PromptSegmentKind::MetadataText => TEXT,
                    super::prompt::PromptSegmentKind::MetadataSeparator => METADATA_SEPARATOR,

                    super::prompt::PromptSegmentKind::Input => TEXT,
                    super::prompt::PromptSegmentKind::Digit => DIGIT,
                    super::prompt::PromptSegmentKind::Minus => PROMPT_MINUS,
                    super::prompt::PromptSegmentKind::Point => PROMPT_POINT,
                    super::prompt::PromptSegmentKind::Cursor => PROMPT_CURSOR,
                    super::prompt::PromptSegmentKind::Error => PROMPT_ERROR,

                    super::prompt::PromptSegmentKind::SelectionCounter => PROMPT_COUNTER,
                };

                make_span(segment.text, color)
            })
            .collect();

        push_spans(elements, margin, line_text_y(message_y), spans);

        if visible_candidate_rows > 0 {
            let selected_position = prompt_suggestions
                .iter()
                .position(|candidate| candidate.selected);

            // Keep the selected candidate visible at the bottom of the viewport
            // when the list is longer than the available area.
            let first_candidate = selected_position
                .map(|position| {
                    position
                        .saturating_add(1)
                        .saturating_sub(visible_candidate_rows)
                })
                .unwrap_or(0);

            let candidate_y = message_y + MESSAGE_HEIGHT + UI_GAP;
            let candidate_height = visible_candidate_rows as f32 * LINE_HEIGHT;

            elements.push(MenuElement::ScissorPush {
                x: 0.0,
                y: candidate_y,
                w: screen_w,
                h: candidate_height,
            });

            for (row, candidate) in prompt_suggestions
                .iter()
                .skip(first_candidate)
                .take(visible_candidate_rows)
                .enumerate()
            {
                let row_y = candidate_y + row as f32 * LINE_HEIGHT;

                if candidate.selected {
                    elements.push(rect(0.0, row_y, screen_w, LINE_HEIGHT, SELECTION_BG));

                    elements.push(rect(0.0, row_y, ACCENT_WIDTH, LINE_HEIGHT, ACCENT));
                }

                push_text(
                    elements,
                    margin + 8.0,
                    line_text_y(row_y),
                    candidate.text.clone(),
                    FONT_SCALE,
                    if candidate.selected { TEXT } else { MUTED },
                );
            }

            elements.push(MenuElement::ScissorPop);
        }
    } else {
        let message = ui.message_line();

        if !message.is_empty() {
            push_text(
                elements,
                margin,
                line_text_y(message_y),
                message,
                FONT_SCALE,
                MUTED,
            );
        }
    }
}

fn rect(x: f32, y: f32, w: f32, h: f32, color: [f32; 4]) -> MenuElement {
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

    elements.push(MenuElement::McText {
        x: x.round(),
        y: y.round(),
        spans: vec![span],
        scale,
        centered: false,
        shadow: false,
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

        ObjectValue::Bool(value) => Some(if value { "[x]" } else { "[ ]" }.to_owned()),

        ObjectValue::Integer(value) => Some(value.to_string()),

        ObjectValue::Float(value) => Some(format_float(value)),

        ObjectValue::IntegerRange(value) => Some(format!("{}..{}", value.min(), value.max())),

        ObjectValue::FloatRange(value) => Some(format!(
            "{}..{}",
            format_float(value.min()),
            format_float(value.max()),
        )),

        ObjectValue::Choice(choice) => choice_name(resolver, manager, object, choice),

        ObjectValue::ChoiceList(values) => Some(format!("{} selected", values.len())),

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
                choice: current, ..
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

fn make_span(text: impl Into<String>, color: [f32; 4]) -> TextSpan {
    let mut span = TextSpan::new(text.into(), color);

    span.font = Some("hck:default".to_owned());

    span
}

fn push_spans(elements: &mut Vec<MenuElement>, x: f32, y: f32, spans: Vec<TextSpan>) {
    elements.push(MenuElement::McText {
        x: x.round(),
        y: y.round(),
        spans,
        scale: FONT_SCALE,
        centered: false,
        shadow: false,
    });
}

const FONT_CELL_HEIGHT: f32 = 8.0;
const FONT_ASCENT_RATIO: f32 = 0.73;
const FONT_DESCENT_RATIO: f32 = 0.18;
const FONT_BASELINE: f32 = 7.0;

fn line_text_y(line_top: f32) -> f32 {
    let ascent = FONT_RASTER_SIZE * FONT_ASCENT_RATIO;
    let descent = FONT_RASTER_SIZE * FONT_DESCENT_RATIO;

    let baseline = (LINE_HEIGHT - ascent - descent) * 0.5 + ascent;

    (line_top + baseline - FONT_BASELINE).round()
}
/// Wraps binding suggestions into multiple lines.
///
/// Width estimation uses JetBrains Mono's monospaced advance.
/// Every binding stays together on one line.
fn wrap_binding_hints(bindings: &[HintDisplay], max_width: f32) -> Vec<Vec<HintDisplay>> {
    if bindings.is_empty() {
        return Vec::new();
    }

    let character_width = FONT_RASTER_SIZE * FONT_ADVANCE_RATIO;
    let max_width = max_width.max(character_width);

    let mut rows: Vec<Vec<HintDisplay>> = Vec::new();
    let mut current_row = Vec::new();
    let mut current_width = 0.0_f32;

    for binding in bindings {
        let key_width = binding.key.chars().count();
        let name_width = binding.name.chars().count();

        // Key + space + name + four separator spaces.
        let character_count = key_width + 1 + name_width + 4;

        let item_width = character_count as f32 * character_width;

        if !current_row.is_empty() && current_width + item_width > max_width {
            rows.push(std::mem::take(&mut current_row));
            current_width = 0.0;
        }

        current_row.push(*binding);
        current_width += item_width;
    }

    if !current_row.is_empty() {
        rows.push(current_row);
    }

    rows
}
