//! Keyboard-only Settings checklist for a rotatable middle status-bar slot.
//!
//! Mirrors Flow's picker: toggles which modules participate in shortcut
//! cycling, toggles whether the column is visible, and persists on Save.

use crossterm::event::{KeyCode, KeyEvent};

use crate::config::{MiddleModule, MiddleSlotPreferences};
use crate::terminal::escape::{bg, color, fg, BOLD, RESET};
use crate::ui::pr_cells::truncate_to_width;
use crate::ui::utils::strip_ansi_len;

pub enum PickerAction {
    Edit,
    Cancel,
    Save(MiddleSlotPreferences),
}

pub struct ModulePicker {
    pub draft: MiddleSlotPreferences,
    row: usize,
    pub error: bool,
}

impl ModulePicker {
    pub fn new(draft: MiddleSlotPreferences) -> Self {
        Self {
            draft,
            row: 0,
            error: false,
        }
    }

    fn toggle_module(&mut self, idx: usize) {
        let module = MiddleModule::ALL[idx];
        if self.draft.disabled.contains(&module) {
            self.draft.disabled.retain(|m| *m != module);
        } else {
            self.draft.disabled.push(module);
        }
    }

    pub fn key(&mut self, key: KeyEvent) -> PickerAction {
        let modules = MiddleModule::ALL.len();
        // Rows: 0..modules = checkboxes, modules = Show column, modules + 1 = Save
        let count = modules + 2;
        match key.code {
            KeyCode::Esc => return PickerAction::Cancel,
            KeyCode::Up | KeyCode::BackTab => self.row = (self.row + count - 1) % count,
            KeyCode::Down | KeyCode::Tab => self.row = (self.row + 1) % count,
            KeyCode::Home => self.row = 0,
            KeyCode::End => self.row = count - 1,
            KeyCode::Enter if self.row == modules + 1 => {
                return PickerAction::Save(self.draft.clone());
            }
            KeyCode::Char(' ') | KeyCode::Enter | KeyCode::Left | KeyCode::Right
                if self.row < modules =>
            {
                self.toggle_module(self.row);
            }
            KeyCode::Char(' ') | KeyCode::Enter | KeyCode::Left | KeyCode::Right
                if self.row == modules =>
            {
                self.draft.enabled = !self.draft.enabled;
            }
            _ => {}
        }
        PickerAction::Edit
    }

    pub fn render_rows(&self, width: u16, data_rows: u16, slot_title: &str) -> Vec<String> {
        let data_rows = data_rows as usize;
        let inner = width.saturating_sub(2) as usize;
        if data_rows == 0 {
            return Vec::new();
        }

        let mut items: Vec<String> = MiddleModule::ALL
            .iter()
            .map(|m| {
                let checked = !self.draft.disabled.contains(m);
                let mark = if checked { "x" } else { " " };
                format!("[{mark}] {}", m.display_name())
            })
            .collect();
        items.push(format!(
            "Show {slot_title}: {}",
            if self.draft.enabled { "on" } else { "off" }
        ));
        items.push(if self.error {
            "Save (retry)".to_string()
        } else {
            "Save".to_string()
        });

        let show_footer = data_rows >= 4;
        let list_rows = if show_footer {
            data_rows.saturating_sub(1)
        } else {
            data_rows
        };

        let start = if items.len() <= list_rows || self.row < list_rows / 2 {
            0
        } else {
            (self.row - list_rows / 2).min(items.len().saturating_sub(list_rows))
        };

        let mut out = Vec::with_capacity(data_rows);
        for offset in 0..list_rows {
            let idx = start + offset;
            if let Some(label) = items.get(idx) {
                let selected = idx == self.row;
                let prefix = if selected { "▸ " } else { "  " };
                let text = truncate_to_width(&format!("{prefix}{label}"), inner);
                let styled = if selected {
                    let pad = inner.saturating_sub(strip_ansi_len(&text));
                    format!("{}{}{}{text}{:pad$}{}", bg(color::BG_DARK), fg(color::CYAN), BOLD, "", RESET)
                } else if idx == items.len() - 1 {
                    let tone = if self.error { color::RED } else { color::GREEN };
                    format!("{}{text}{}", fg(tone), RESET)
                } else if idx < MiddleModule::ALL.len()
                    && self.draft.disabled.contains(&MiddleModule::ALL[idx])
                {
                    format!("{}{text}{}", fg(color::DARK_GRAY), RESET)
                } else {
                    format!("{}{text}{}", fg(color::GRAY), RESET)
                };
                out.push(pad_module_row(&styled, inner));
            } else {
                out.push(format!(" {:inner$} ", ""));
            }
        }

        if show_footer {
            let hint = truncate_to_width("↑↓ move · Space toggle · Enter save · Esc", inner);
            let styled = format!("{}{hint}{}", fg(color::DARK_GRAY), RESET);
            out.push(pad_module_row(&styled, inner));
        }

        out
    }
}

pub(super) fn pad_module_row(content: &str, inner_width: usize) -> String {
    let content_len = strip_ansi_len(content);
    let pad = inner_width.saturating_sub(content_len);
    let mut line = String::with_capacity(content.len() + pad + 2);
    line.push(' ');
    line.push_str(content);
    for _ in 0..pad {
        line.push(' ');
    }
    line.push(' ');
    line
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyModifiers;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn picker_toggles_modules_and_saves_draft() {
        let mut picker = ModulePicker::new(MiddleSlotPreferences::for_right());
        // Toggle first module (Files) off
        assert!(matches!(picker.key(key(KeyCode::Char(' '))), PickerAction::Edit));
        assert!(picker.draft.disabled.contains(&MiddleModule::Files));
        // Jump to Save and confirm
        assert!(matches!(picker.key(key(KeyCode::End)), PickerAction::Edit));
        match picker.key(key(KeyCode::Enter)) {
            PickerAction::Save(saved) => {
                assert!(saved.disabled.contains(&MiddleModule::Files));
                assert!(saved.enabled);
            }
            _ => panic!("expected Save action"),
        }
    }

    #[test]
    fn picker_renders_exact_row_count() {
        let picker = ModulePicker::new(MiddleSlotPreferences::for_left());
        let rows = picker.render_rows(36, 5, "left");
        assert_eq!(rows.len(), 5);
        for row in &rows {
            assert_eq!(strip_ansi_len(row), 36);
        }
    }
}
