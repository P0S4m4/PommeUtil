//! Read-only rendering of the Hck object environment.
//!
//! Domain state stays in Hck's typed object model. This module only projects
//! that state into Pomme's existing menu-overlay primitives.

use std::time::Instant;

use crate::hck::modules::{BindMode, SettingValue};
use crate::hck::objects::{ObjectKind, ObjectResolver, ObjectView};
use crate::hck::prompts::{PromptError, PromptSnapshotKind, PromptSuggestion};
use crate::hck::Hck;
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

// Keep the same raster size, draw scale, line metrics, and integer placement as
// archive/v1. Text is drawn through McText using hck:default, not the blurred
// scaled Pomme UI atlas used by MenuElement::TextFlat.
const FONT_RASTER_SIZE: f32 = 15.0;
const FONT_SCALE: f32 = 8.0;
const FONT_ADVANCE_RATIO: f32 = 0.6;
const LINE_HEIGHT: f32 = 24.0;
const HEADER_HEIGHT: f32 = LINE_HEIGHT;
const ROW_HEIGHT: f32 = LINE_HEIGHT;
const STATUS_HEIGHT: f32 = LINE_HEIGHT;
const MESSAGE_HEIGHT: f32 = LINE_HEIGHT;
const HORIZONTAL_PADDING: f32 = 8.0;
const ACCENT_WIDTH: f32 = 2.0;
const SEPARATOR_HEIGHT: f32 = 1.0;
const UI_GAP: f32 = 1.0;

const DIGIT: [f32; 4] = [0.88, 0.96, 0.90, 1.0];
const PROMPT_MINUS: [f32; 4] = [0.96, 0.31, 0.36, 1.0];
const PROMPT_INPUT: [f32; 4] = TEXT;
const PROMPT_POINT: [f32; 4] = [1.0, 0.66, 0.32, 1.0];
const PROMPT_CURSOR: [f32; 4] = ACCENT;
const PROMPT_ERROR: [f32; 4] = [1.0, 0.38, 0.40, 1.0];
const PROMPT_COUNTER: [f32; 4] = MUTED;

#[derive(Clone)]
struct HintDisplay {
    key: String,
    name: String,
}

/// Builds the full-screen Hck overlay. Hck uses its own scale and ignores the
/// Minecraft GUI scale, as the archived overlay did.
pub fn build(hck: &Hck, screen_w: f32, screen_h: f32) -> Vec<MenuElement> {
    if !hck.is_open() || screen_w <= 0.0 || screen_h <= 0.0 {
        return Vec::new();
    }

    let resolver = ObjectResolver;
    let rows = hck
        .navigation()
        .visible_rows(hck.objects())
        .unwrap_or_default();
    let selected_path = hck.navigation().selected_path();
    let selected = rows
        .iter()
        .position(|row| row.path == *selected_path)
        .unwrap_or(0);
    let selected_view = resolver.view(hck.objects(), selected_path).ok();

    let prompt = hck.prompts().snapshot();
    let cancelled_prompt = hck.cancelled_prompt();
    let binding_capture = hck.is_capturing_module_bind();
    let prompt_active = prompt.is_some();
    let prompt_suggestions = prompt
        .as_ref()
        .map(|snapshot| prompt_suggestions(&snapshot.kind))
        .unwrap_or_default();

    // Keep the minibuffer and completion list within one third of the screen.
    let max_prompt_height = (screen_h / 3.0).max(MESSAGE_HEIGHT);
    let has_prompt_error = prompt
        .as_ref()
        .or(cancelled_prompt)
        .is_some_and(|snapshot| snapshot.error.is_some());
    let error_height = if has_prompt_error { LINE_HEIGHT } else { 0.0 };
    let max_candidate_rows = if prompt_active {
        ((max_prompt_height - MESSAGE_HEIGHT - UI_GAP - error_height) / LINE_HEIGHT)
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
    let prompt_panel_height = if prompt_active || cancelled_prompt.is_some() {
        MESSAGE_HEIGHT + candidate_area_height + error_height
    } else {
        MESSAGE_HEIGHT
    };
    let message_y = screen_h - prompt_panel_height;

    // Prompt hints remain opt-in in archive/v1. In this Hck implementation
    // prompts do not yet expose a toggle, so only binding/capture hints render.
    let hint_items = if prompt_active {
        Vec::new()
    } else if binding_capture {
        vec![HintDisplay {
            key: "Alt+g".to_owned(),
            name: "Cancel bind capture".to_owned(),
        }]
    } else {
        hck.binding_hints(Instant::now())
            .map(|snapshot| {
                let mut hints = Vec::new();
                hints.extend(snapshot.entries.into_iter().map(|entry| HintDisplay {
                    key: entry.key.label(),
                    name: entry.description.to_owned(),
                }));
                hints
            })
            .unwrap_or_default()
    };
    // Keep the hint panel to roughly two-thirds of the screen. Bindings that
    // do not fit move to a separate row instead of stretching across the UI.
    let hint_panel_width = screen_w * (2.0 / 3.0);
    let hint_key_width = hint_items
        .iter()
        .map(|hint| hint.key.chars().count())
        .max()
        .unwrap_or(0);
    let hint_rows = wrap_binding_hints(
        &hint_items,
        hint_panel_width - HORIZONTAL_PADDING * 2.0,
        hint_key_width,
    );
    let hint_height = hint_rows.len() as f32 * LINE_HEIGHT;
    let hint_y = message_y - UI_GAP - hint_height;
    let status_y = if hint_rows.is_empty() {
        message_y - UI_GAP - STATUS_HEIGHT
    } else {
        hint_y - UI_GAP - STATUS_HEIGHT
    };

    let canvas_y = HEADER_HEIGHT + UI_GAP;
    let canvas_bottom = status_y - UI_GAP;
    let canvas_height = (canvas_bottom - canvas_y).max(0.0);
    let visible_rows = (canvas_height / ROW_HEIGHT).floor().max(1.0) as usize;
    let visible_range = visible_range(rows.len(), selected, visible_rows);

    let mut elements = Vec::new();
    elements.push(rect(0.0, 0.0, screen_w, screen_h, BG));

    // Header / breadcrumb: path is kept at the top of the overlay.
    let breadcrumb = selected_breadcrumb(hck);
    let path_chars = ((screen_w - HORIZONTAL_PADDING * 2.0) / (FONT_RASTER_SIZE * FONT_ADVANCE_RATIO))
        .floor()
        .max(1.0) as usize;
    let mut header_spans = vec![make_span("HCK", ACCENT), make_span("  ", MUTED)];
    header_spans.push(make_span(fit_from_right(&breadcrumb, path_chars.saturating_sub(5)), TEXT));
    push_spans(
        &mut elements,
        HORIZONTAL_PADDING,
        line_text_y(0.0),
        header_spans,
    );
    elements.push(rect(
        0.0,
        HEADER_HEIGHT - SEPARATOR_HEIGHT,
        screen_w,
        SEPARATOR_HEIGHT,
        STATUS_BG,
    ));

    // Main object canvas.
    elements.push(MenuElement::ScissorPush {
        x: 0.0,
        y: canvas_y,
        w: screen_w,
        h: canvas_height,
    });
    for index in visible_range.clone() {
        let row = &rows[index];
        let Ok(view) = resolver.view(hck.objects(), &row.path) else {
            continue;
        };
        let row_y = canvas_y + (index - (visible_range.start)) as f32 * ROW_HEIGHT;
        let is_selected = index == selected;
        if is_selected {
            elements.push(rect(0.0, row_y, screen_w, ROW_HEIGHT, SELECTION_BG));
            elements.push(rect(0.0, row_y, ACCENT_WIDTH, ROW_HEIGHT, ACCENT));
        }

        let is_open = rows
            .get(index + 1)
            .is_some_and(|next| next.depth > row.depth);
        let prefix = if view.has_children {
            if is_open { "v " } else { "> " }
        } else {
            "  "
        };
        let indent = row.depth as f32 * 16.0;
        push_text(
            &mut elements,
            HORIZONTAL_PADDING + indent,
            line_text_y(row_y),
            format!("{prefix}{}", view.label),
            FONT_SCALE,
            if is_selected { TEXT } else { MUTED },
        );

        if let Some(value) = format_value(&view) {
            let value_max_chars = ((screen_w * 0.28 - HORIZONTAL_PADDING)
                / (FONT_RASTER_SIZE * FONT_ADVANCE_RATIO))
                .floor()
                .max(1.0) as usize;
            let value = fit_from_right(&value, value_max_chars);
            push_text(
                &mut elements,
                screen_w * 0.72,
                line_text_y(row_y),
                value,
                FONT_SCALE,
                VALUE,
            );
        }
    }
    elements.push(MenuElement::ScissorPop);

    // Status/modeline: current mode on the left, selected object and position
    // on the right, in that order.
    elements.push(rect(0.0, status_y, screen_w, STATUS_HEIGHT, STATUS_BG));
    elements.push(rect(0.0, status_y, ACCENT_WIDTH, STATUS_HEIGHT, ACCENT));
    let position = if rows.is_empty() {
        "0/0".to_owned()
    } else {
        format!("{}/{}", selected + 1, rows.len())
    };
    let selected_name = selected_view.map_or("", |view| view.label);
    let right_text = if selected_name.is_empty() {
        position
    } else {
        format!("{selected_name}   {position}")
    };
    let max_right_chars = ((screen_w - HORIZONTAL_PADDING * 2.0 - 80.0)
        / (FONT_RASTER_SIZE * FONT_ADVANCE_RATIO))
        .floor()
        .max(1.0) as usize;
    let right_text = fit_from_right(&right_text, max_right_chars);
    let right_width = right_text.chars().count() as f32 * FONT_RASTER_SIZE * FONT_ADVANCE_RATIO;
    push_text(
        &mut elements,
        HORIZONTAL_PADDING,
        line_text_y(status_y),
        if prompt_active {
            "PROMPT".to_owned()
        } else if binding_capture {
            "BIND".to_owned()
        } else {
            "NORMAL".to_owned()
        },
        FONT_SCALE,
        [0.70, 0.84, 1.0, 1.0],
    );
    push_text(
        &mut elements,
        (screen_w - HORIZONTAL_PADDING - right_width).max(HORIZONTAL_PADDING + 80.0),
        line_text_y(status_y),
        right_text,
        FONT_SCALE,
        VALUE,
    );

    // Hint text is wrapped within two-thirds of the screen, while each row's
    // background spans the full overlay width. Rows touch without a pixel gap.
    for (row_index, row) in hint_rows.iter().enumerate() {
        let row_y = hint_y + row_index as f32 * LINE_HEIGHT;
        elements.push(rect(0.0, row_y, screen_w, LINE_HEIGHT, STATUS_BG));
        let mut spans = Vec::new();
        for (key, name) in row {
            spans.push(make_span(format!("{key:<hint_key_width$}"), ACCENT));
            if !name.is_empty() {
                spans.push(make_span(format!(" {name}"), TEXT));
            }
            spans.push(make_span("    ", MUTED));
        }
        push_spans(&mut elements, HORIZONTAL_PADDING, line_text_y(row_y), spans);
    }

    // Minibuffer / message row and optional completion list.
    elements.push(rect(0.0, message_y, screen_w, prompt_panel_height, MESSAGE_BG));
    if let Some(snapshot) = prompt {
        push_prompt_line(
            &mut elements,
            screen_w,
            message_y,
            &snapshot.label,
            &snapshot.kind,
            false,
        );
        if visible_candidate_rows > 0 {
            let first_candidate = selected_suggestion_position(&prompt_suggestions)
                .map(|position| position.saturating_add(1).saturating_sub(visible_candidate_rows))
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
                    &mut elements,
                    HORIZONTAL_PADDING + 8.0,
                    line_text_y(row_y),
                    candidate.value.clone(),
                    FONT_SCALE,
                    if candidate.selected { TEXT } else { MUTED },
                );
            }
            elements.push(MenuElement::ScissorPop);
        }
        if let Some(error) = snapshot.error {
            push_text(
                &mut elements,
                HORIZONTAL_PADDING,
                line_text_y(message_y + MESSAGE_HEIGHT + candidate_area_height),
                prompt_error_text(error),
                FONT_SCALE,
                PROMPT_ERROR,
            );
        }
    } else if let Some(snapshot) = hck.cancelled_prompt() {
        push_prompt_line(
            &mut elements,
            screen_w,
            message_y,
            &snapshot.label,
            &snapshot.kind,
            true,
        );
        if let Some(error) = snapshot.error {
            push_text(
                &mut elements,
                HORIZONTAL_PADDING,
                line_text_y(message_y + MESSAGE_HEIGHT),
                prompt_error_text(error),
                FONT_SCALE,
                PROMPT_ERROR,
            );
        }
    } else if let Some(message) = hck.cancelled_message() {
        let color = if hck.cancelled_message_is_bind_capture() { TEXT } else { MUTED };
        push_spans(
            &mut elements,
            HORIZONTAL_PADDING,
            line_text_y(message_y),
            vec![
                make_span(message, color),
                make_span("  ", color),
                make_span("Alt+g", PROMPT_POINT),
            ],
        );
    } else {
        let message = hck.message_line();
        if !message.is_empty() {
            let color = if binding_capture { TEXT } else { MUTED };
            push_text(
                &mut elements,
                HORIZONTAL_PADDING,
                line_text_y(message_y),
                message,
                FONT_SCALE,
                color,
            );
        }
    }

    elements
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

/// Draw Hck text with its dedicated font, at integral coordinates and scale.
fn push_text(
    elements: &mut Vec<MenuElement>,
    x: f32,
    y: f32,
    text: String,
    scale: f32,
    color: [f32; 4],
) {
    push_spans_scaled(elements, x, y, vec![make_span(text, color)], scale);
}

fn make_span(text: impl Into<String>, color: [f32; 4]) -> TextSpan {
    let mut span = TextSpan::new(text.into(), color);
    span.font = Some("hck:default".to_owned());
    span
}

fn push_spans(elements: &mut Vec<MenuElement>, x: f32, y: f32, spans: Vec<TextSpan>) {
    push_spans_scaled(elements, x, y, spans, FONT_SCALE);
}

fn push_spans_scaled(
    elements: &mut Vec<MenuElement>,
    x: f32,
    y: f32,
    spans: Vec<TextSpan>,
    scale: f32,
) {
    elements.push(MenuElement::McText {
        x: x.round(),
        y: y.round(),
        spans,
        scale,
        centered: false,
        shadow: false,
    });
}

fn line_text_y(line_top: f32) -> f32 {
    const FONT_BASELINE: f32 = 7.0;
    const FONT_ASCENT_RATIO: f32 = 0.73;
    const FONT_DESCENT_RATIO: f32 = 0.18;
    let ascent = FONT_RASTER_SIZE * FONT_ASCENT_RATIO;
    let descent = FONT_RASTER_SIZE * FONT_DESCENT_RATIO;
    let baseline = (LINE_HEIGHT - ascent - descent) * 0.5 + ascent;
    (line_top + baseline - FONT_BASELINE).round()
}

fn visible_range(item_count: usize, selected_index: usize, visible_rows: usize) -> std::ops::Range<usize> {
    let visible_rows = visible_rows.max(1);
    let max_scroll = item_count.saturating_sub(visible_rows);
    let scroll = selected_index.saturating_sub(visible_rows.saturating_sub(1)).min(max_scroll);
    scroll..(scroll + visible_rows).min(item_count)
}

fn selected_breadcrumb(hck: &Hck) -> String {
    let path = hck.navigation().selected_path();
    let resolver = ObjectResolver;
    (1..=path.len())
        .filter_map(|depth| path.prefix(depth))
        .filter_map(|prefix| resolver.view(hck.objects(), &prefix).ok())
        .map(|view| view.label.to_owned())
        .collect::<Vec<_>>()
        .join(" / ")
}

fn fit_from_right(value: &str, max_chars: usize) -> String {
    let count = value.chars().count();
    if count <= max_chars {
        return value.to_owned();
    }
    if max_chars <= 1 {
        return "…".to_owned();
    }
    let tail: String = value.chars().skip(count - (max_chars - 1)).collect();
    format!("…{tail}")
}

fn format_value(view: &ObjectView<'_>) -> Option<String> {
    let value = view.value?;
    let mut formatted = if view.kind == ObjectKind::Module {
        match value {
            SettingValue::Bool(true) => "ON".to_owned(),
            SettingValue::Bool(false) => "OFF".to_owned(),
            _ => return None,
        }
    } else {
        match value {
            SettingValue::Bool(value) => if value { "[x]" } else { "[ ]" }.to_owned(),
            SettingValue::U8(value) => value.to_string(),
            SettingValue::U16(value) => value.to_string(),
            SettingValue::U32(value) => value.to_string(),
            SettingValue::U64(value) => value.to_string(),
            SettingValue::U128(value) => value.to_string(),
            SettingValue::Usize(value) => value.to_string(),
            SettingValue::I8(value) => value.to_string(),
            SettingValue::I16(value) => value.to_string(),
            SettingValue::I32(value) => value.to_string(),
            SettingValue::I64(value) => value.to_string(),
            SettingValue::I128(value) => value.to_string(),
            SettingValue::Isize(value) => value.to_string(),
            SettingValue::F32(value) => format_float(value),
            SettingValue::F64(value) => format_float(value),
        }
    };
    if let Some(bind) = view.module_bind {
        let mode = match bind.mode() {
            BindMode::Toggle => "TOGGLE",
            BindMode::Hold => "HOLD",
        };
        formatted.push_str(&format!("  [{mode}]"));
    }
    Some(formatted)
}

fn format_float(value: impl std::fmt::Display) -> String {
    let mut result = format!("{value}");
    if result.contains('.') {
        while result.ends_with('0') {
            result.pop();
        }
        if result.ends_with('.') {
            result.pop();
        }
    }
    result
}

fn wrap_binding_hints(
    bindings: &[HintDisplay],
    max_width: f32,
    key_width: usize,
) -> Vec<Vec<(String, String)>> {
    if bindings.is_empty() {
        return Vec::new();
    }
    let char_width = FONT_RASTER_SIZE * FONT_ADVANCE_RATIO;
    let max_chars = (max_width.max(char_width) / char_width).floor() as usize;
    let key_column_width = key_width + 1;
    let mut rows = Vec::new();
    let mut current = Vec::new();
    let mut current_chars = 0usize;
    for binding in bindings {
        let characters = key_column_width + binding.name.chars().count() + 4;
        if !current.is_empty() && current_chars + characters > max_chars {
            rows.push(std::mem::take(&mut current));
            current_chars = 0;
        }
        current.push((binding.key.clone(), binding.name.clone()));
        current_chars += characters;
    }
    if !current.is_empty() {
        rows.push(current);
    }
    rows
}

fn prompt_suggestions(kind: &PromptSnapshotKind) -> Vec<PromptSuggestion> {
    match kind {
        PromptSnapshotKind::String { suggestions, .. } => suggestions.clone(),
        PromptSnapshotKind::Choice { options, selected_index, .. } => options
            .iter()
            .enumerate()
            .map(|(index, option)| PromptSuggestion {
                value: option.label().to_owned(),
                selected: index == *selected_index,
            })
            .collect(),
        PromptSnapshotKind::Boolean { .. } | PromptSnapshotKind::Number { .. } => Vec::new(),
    }
}

fn selected_suggestion_position(suggestions: &[PromptSuggestion]) -> Option<usize> {
    suggestions.iter().position(|suggestion| suggestion.selected)
}

fn push_prompt_line(
    elements: &mut Vec<MenuElement>,
    width: f32,
    y: f32,
    label: &str,
    kind: &PromptSnapshotKind,
    cancelled: bool,
) {
    let mut spans = Vec::new();
    match kind {
        PromptSnapshotKind::Boolean { value } => {
            spans.push(make_span("[B] ", MUTED));
            spans.push(make_span(format!("{label}: {}", if *value { "ON" } else { "OFF" }), TEXT));
        }
        PromptSnapshotKind::Number { input, cursor, .. } => {
            if label.starts_with("[N][") {
                spans.push(make_span(label, MUTED));
            } else {
                spans.push(make_span("[N] ", MUTED));
                spans.push(make_span(label, TEXT));
            }
            spans.push(make_span(": ", TEXT));
            spans.extend(input_spans(input, *cursor, true));
        }
        PromptSnapshotKind::String { input, cursor, selected_index, suggestion_count, .. } => {
            if *selected_index == 0 {
                elements.push(rect(0.0, y, width, MESSAGE_HEIGHT, SELECTION_BG));
                elements.push(rect(0.0, y, ACCENT_WIDTH, MESSAGE_HEIGHT, ACCENT));
            }
            spans.push(make_span("[S][CFM]", MUTED));
            if *suggestion_count > 0 {
                spans.push(make_span(format!("[{selected_index}/{suggestion_count}]"), PROMPT_COUNTER));
            }
            spans.push(make_span(format!(" {label}: "), TEXT));
            spans.extend(input_spans(input, *cursor, false));
        }
        PromptSnapshotKind::Choice { selected_index, options, .. } => {
            spans.push(make_span("[C]", MUTED));
            if !options.is_empty() {
                spans.push(make_span(format!("[{}/{}]", selected_index + 1, options.len()), PROMPT_COUNTER));
            }
            spans.push(make_span(format!(" {label}"), TEXT));
        }
    }
    if cancelled {
        spans.push(make_span("  ", MUTED));
        spans.push(make_span("Alt+g", PROMPT_POINT));
    }
    push_spans(elements, HORIZONTAL_PADDING, line_text_y(y), spans);
}

fn input_spans(input: &str, cursor: usize, numeric: bool) -> Vec<TextSpan> {
    let mut spans = Vec::new();
    let mut inserted = false;
    for (index, ch) in input.chars().enumerate() {
        if index == cursor {
            spans.push(make_span("|", PROMPT_CURSOR));
            inserted = true;
        }
        let color = if numeric {
            match ch {
                '-' => PROMPT_MINUS,
                '.' => PROMPT_POINT,
                '0'..='9' => DIGIT,
                _ => PROMPT_INPUT,
            }
        } else {
            PROMPT_INPUT
        };
        spans.push(make_span(ch.to_string(), color));
    }
    if !inserted {
        spans.push(make_span("|", PROMPT_CURSOR));
    }
    spans
}

fn prompt_error_text(error: PromptError) -> String {
    format!("{error:?}")
}
