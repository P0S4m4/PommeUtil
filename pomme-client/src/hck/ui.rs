//! Read-only rendering of the Hck object environment.
//!
//! This module translates the typed object tree and prompt snapshots into
//! Pomme's existing menu-overlay primitives. It owns no domain state.

use std::time::Instant;

use crate::hck::modules::SettingValue;
use crate::hck::objects::{ObjectResolver, ObjectView};
use crate::hck::prompts::PromptSnapshotKind;
use crate::hck::Hck;
use crate::renderer::pipelines::menu_overlay::MenuElement;

const TEXT_SCALE: f32 = 11.0;
const TOP_HEIGHT: f32 = 22.0;
const ROW_HEIGHT: f32 = 18.0;
const FOOTER_HEIGHT: f32 = 38.0;
const LEFT: f32 = 8.0;

const BACKGROUND: [f32; 4] = [0.015, 0.020, 0.028, 0.86];
const BAR: [f32; 4] = [0.035, 0.045, 0.060, 0.98];
const SELECTED: [f32; 4] = [0.16, 0.29, 0.38, 0.96];
const TEXT: [f32; 4] = [0.82, 0.85, 0.89, 1.0];
const MUTED: [f32; 4] = [0.52, 0.58, 0.65, 1.0];
const ACCENT: [f32; 4] = [0.55, 0.78, 0.91, 1.0];
const WARNING: [f32; 4] = [1.0, 0.62, 0.28, 1.0];

/// Build overlay elements for the current Hck state.
///
/// Coordinates are physical screen pixels. Hck intentionally uses a fixed
/// compact scale instead of inheriting Minecraft's configurable GUI scale.
pub fn build(hck: &Hck, width: f32, height: f32) -> Vec<MenuElement> {
    if !hck.is_open() || width <= 0.0 || height <= 0.0 {
        return Vec::new();
    }

    let mut elements = Vec::new();
    rect(&mut elements, 0.0, 0.0, width, height, BACKGROUND);
    rect(&mut elements, 0.0, 0.0, width, TOP_HEIGHT, BAR);
    text(&mut elements, LEFT, 5.0, "HCK", ACCENT);
    text(
        &mut elements,
        (width - 92.0).max(LEFT),
        5.0,
        "ALT+TAB CLOSE",
        MUTED,
    );

    let rows = hck
        .navigation()
        .visible_rows(hck.objects())
        .unwrap_or_default();
    let selected_index = rows
        .iter()
        .position(|row| row.path == *hck.navigation().selected_path())
        .unwrap_or(0);
    let body_top = TOP_HEIGHT + 1.0;
    let body_bottom = (height - FOOTER_HEIGHT).max(body_top);
    let row_capacity = ((body_bottom - body_top) / ROW_HEIGHT).floor() as usize;
    let first_row = if row_capacity == 0 || selected_index < row_capacity {
        0
    } else {
        selected_index + 1 - row_capacity
    };

    elements.push(MenuElement::ScissorPush {
        x: 1.0,
        y: body_top,
        w: (width - 2.0).max(0.0),
        h: (body_bottom - body_top).max(0.0),
    });

    let resolver = ObjectResolver;
    for (screen_index, row) in rows
        .iter()
        .enumerate()
        .skip(first_row)
        .take(row_capacity)
    {
        let Some(view) = resolver.view(hck.objects(), &row.path).ok() else {
            continue;
        };
        let y = body_top + (screen_index - first_row) as f32 * ROW_HEIGHT;
        let selected = screen_index == selected_index;
        if selected {
            rect(
                &mut elements,
                1.0,
                y,
                (width - 2.0).max(0.0),
                ROW_HEIGHT - 1.0,
                SELECTED,
            );
        }

        let marker = if view.has_children { ">" } else { " " };
        let indent = row.depth as f32 * 13.0;
        text(
            &mut elements,
            LEFT + indent,
            y + 3.0,
            marker,
            if selected { ACCENT } else { MUTED },
        );
        let label = row_label(&view);
        text(
            &mut elements,
            LEFT + indent + 12.0,
            y + 3.0,
            &label,
            if selected { TEXT } else { MUTED },
        );
    }
    elements.push(MenuElement::ScissorPop);

    rect(
        &mut elements,
        0.0,
        height - FOOTER_HEIGHT,
        width,
        18.0,
        BAR,
    );
    rect(
        &mut elements,
        0.0,
        height - 19.0,
        width,
        19.0,
        BAR,
    );

    let breadcrumb = selected_breadcrumb(hck);
    let position = if rows.is_empty() {
        "0/0".to_owned()
    } else {
        format!("{}/{}", selected_index + 1, rows.len())
    };
    text(
        &mut elements,
        LEFT,
        height - 13.0,
        &format!("{position}  {breadcrumb}"),
        TEXT,
    );

    if hck.is_capturing_module_bind() {
        push_prompt_line(
            &mut elements,
            width,
            height,
            "[BIND] Press a key, mouse button, or controller button",
            WARNING,
        );
    } else if let Some(prompt) = hck.prompts().snapshot() {
        push_prompt(&mut elements, width, height, &prompt.label, &prompt.kind, prompt.error);
    } else {
        let hints = hck.binding_hints(Instant::now());
        let hint_text = hints.map_or_else(
            || "I/K MOVE   J PARENT   L ENTER   SPC ACTIONS   ALT+G CANCEL".to_owned(),
            |snapshot| {
                let entries = snapshot
                    .entries
                    .iter()
                    .map(|entry| format!("{} {}", entry.key.label(), entry.description))
                    .collect::<Vec<_>>()
                    .join("   ");
                if let Some(argument) = snapshot.universal_argument {
                    format!("{argument}   {entries}")
                } else {
                    entries
                }
            },
        );
        text(&mut elements, LEFT, height - 31.0, &hint_text, MUTED);
    }

    elements
}

fn row_label(view: &ObjectView<'_>) -> String {
    let mut label = view.label.to_owned();
    if let Some(value) = view.value {
        label.push_str("  ");
        label.push_str(&value_text(value));
    }
    if let Some(bind) = view.module_bind {
        let mode = match bind.mode() {
            crate::hck::modules::BindMode::Toggle => "toggle",
            crate::hck::modules::BindMode::Hold => "hold",
        };
        label.push_str(&format!("  [{mode} bind]"));
    }
    label
}

fn value_text(value: SettingValue) -> String {
    match value {
        SettingValue::Bool(value) => (if value { "ON" } else { "OFF" }).to_owned(),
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
        SettingValue::F32(value) => value.to_string(),
        SettingValue::F64(value) => value.to_string(),
    }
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

fn push_prompt(
    elements: &mut Vec<MenuElement>,
    width: f32,
    height: f32,
    label: &str,
    kind: &PromptSnapshotKind,
    error: Option<crate::hck::prompts::PromptError>,
) {
    let row_count = match kind {
        PromptSnapshotKind::String { suggestions, .. } => suggestions.len().min(6),
        PromptSnapshotKind::Choice { options, .. } => options.len().min(6),
        _ => 0,
    };
    let panel_height = (row_count as f32 + 1.0) * ROW_HEIGHT + if error.is_some() { ROW_HEIGHT } else { 0.0 };
    let y = (height - FOOTER_HEIGHT - panel_height - 4.0).max(TOP_HEIGHT + 2.0);
    rect(elements, 1.0, y, (width - 2.0).max(0.0), panel_height, BAR);

    let mut row = 0usize;
    match kind {
        PromptSnapshotKind::Boolean { value } => {
            text(elements, LEFT, y + 3.0, &format!("[B][CFM] {label}: {value}"), TEXT);
        }
        PromptSnapshotKind::Number { input, cursor, .. } => {
            let input = with_cursor(input, *cursor);
            text(elements, LEFT, y + 3.0, &format!("[N][CFM] {label}: {input}"), TEXT);
        }
        PromptSnapshotKind::String {
            input,
            cursor,
            selected_index,
            suggestion_count,
            suggestions,
        } => {
            let input = with_cursor(input, *cursor);
            text(
                elements,
                LEFT,
                y + 3.0,
                &format!("[S][CFM][{selected_index}/{suggestion_count}] {label}: {input}"),
                TEXT,
            );
            row = 1;
            for (index, suggestion) in suggestions.iter().take(6).enumerate() {
                let selected = *selected_index == index + 1;
                let item_y = y + row as f32 * ROW_HEIGHT;
                if selected {
                    rect(elements, 1.0, item_y, (width - 2.0).max(0.0), ROW_HEIGHT - 1.0, SELECTED);
                }
                text(
                    elements,
                    LEFT + 12.0,
                    item_y + 3.0,
                    &format!("{}{}", if selected { "> " } else { "  " }, suggestion.value),
                    if selected { ACCENT } else { MUTED },
                );
                row += 1;
            }
        }
        PromptSnapshotKind::Choice {
            selected_index,
            options,
            ..
        } => {
            text(
                elements,
                LEFT,
                y + 3.0,
                &format!("[C][CFM][{}/{}] {label}", selected_index + 1, options.len()),
                TEXT,
            );
            row = 1;
            for (index, option) in options.iter().take(6).enumerate() {
                let selected = *selected_index == index;
                let item_y = y + row as f32 * ROW_HEIGHT;
                if selected {
                    rect(elements, 1.0, item_y, (width - 2.0).max(0.0), ROW_HEIGHT - 1.0, SELECTED);
                }
                text(
                    elements,
                    LEFT + 12.0,
                    item_y + 3.0,
                    &format!("{}{}", if selected { "> " } else { "  " }, option.label()),
                    if selected { ACCENT } else { MUTED },
                );
                row += 1;
            }
        }
    }

    if let Some(error) = error {
        text(
            elements,
            LEFT,
            y + (row as f32) * ROW_HEIGHT + 3.0,
            &format!("{error:?}"),
            WARNING,
        );
    }
}

fn push_prompt_line(
    elements: &mut Vec<MenuElement>,
    width: f32,
    height: f32,
    label: &str,
    color: [f32; 4],
) {
    rect(
        elements,
        1.0,
        height - FOOTER_HEIGHT - ROW_HEIGHT,
        (width - 2.0).max(0.0),
        ROW_HEIGHT,
        BAR,
    );
    text(elements, LEFT, height - FOOTER_HEIGHT - ROW_HEIGHT + 3.0, label, color);
}

fn with_cursor(input: &str, cursor: usize) -> String {
    let mut result = String::with_capacity(input.len() + 1);
    let mut inserted = false;
    for (index, character) in input.chars().enumerate() {
        if index == cursor {
            result.push('|');
            inserted = true;
        }
        result.push(character);
    }
    if !inserted {
        result.push('|');
    }
    result
}

fn rect(elements: &mut Vec<MenuElement>, x: f32, y: f32, w: f32, h: f32, color: [f32; 4]) {
    elements.push(MenuElement::Rect {
        x,
        y,
        w,
        h,
        corner_radius: 0.0,
        color,
    });
}

fn text(elements: &mut Vec<MenuElement>, x: f32, y: f32, value: &str, color: [f32; 4]) {
    elements.push(MenuElement::TextFlat {
        x,
        y,
        text: value.to_owned(),
        scale: TEXT_SCALE,
        color,
    });
}
