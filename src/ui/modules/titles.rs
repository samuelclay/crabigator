//! Title history module — previous session titles newest-first, matching the
//! web dashboard's `Title history` module.

use crate::terminal::escape::{color, fg, RESET};
use crate::ui::pr_cells::truncate_to_width;
use crate::ui::utils::strip_ansi_len;

use super::picker::pad_module_row;

pub(crate) fn titles_natural_rows(title_history: &[String]) -> u16 {
    if title_history.is_empty() {
        2
    } else {
        1 + (title_history.len() as u16).min(8)
    }
}

pub(crate) fn render_titles_rows(
    width: u16,
    data_rows: u16,
    title_history: &[String],
) -> Vec<String> {
    let inner = width.saturating_sub(2) as usize;
    let data_rows = data_rows as usize;
    let mut out = Vec::with_capacity(data_rows);
    if data_rows == 0 {
        return out;
    }

    let left_hdr = format!("{}Titles{}", fg(color::LIGHT_BLUE), RESET);
    let right_hdr = if title_history.is_empty() {
        format!("{}none{}", fg(color::DARK_GRAY), RESET)
    } else {
        let word = if title_history.len() == 1 {
            "title"
        } else {
            "titles"
        };
        format!("{}{} {word}{}", fg(color::GRAY), title_history.len(), RESET)
    };
    let gap = inner.saturating_sub(strip_ansi_len(&left_hdr) + strip_ansi_len(&right_hdr));
    out.push(pad_module_row(
        &format!("{left_hdr}{:gap$}{right_hdr}", ""),
        inner,
    ));

    let available = data_rows.saturating_sub(1);
    if available == 0 {
        return out;
    }

    if title_history.is_empty() {
        out.push(pad_module_row(
            &format!(
                "{}{}{}",
                fg(color::DARK_GRAY),
                truncate_to_width("No session titles yet", inner),
                RESET
            ),
            inner,
        ));
        while out.len() < data_rows {
            out.push(format!(" {:inner$} ", ""));
        }
        return out;
    }

    for idx in 0..available {
        let Some(title) = title_history.iter().rev().nth(idx) else {
            out.push(format!(" {:inner$} ", ""));
            continue;
        };
        let (glyph, tint) = if idx == 0 {
            ("▸ ", color::LIGHT_BLUE)
        } else {
            ("· ", color::GRAY)
        };
        let text = truncate_to_width(title.trim(), inner.saturating_sub(2));
        let styled = format!("{}{glyph}{text}{}", fg(tint), RESET);
        out.push(pad_module_row(&styled, inner));
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_titles_newest_first() {
        let titles = vec![
            "Initial setup".to_string(),
            "Add rotatable modules".to_string(),
        ];
        let rows = render_titles_rows(40, 4, &titles);
        assert_eq!(rows.len(), 4);
        assert!(rows[0].contains("2 titles"));
        assert!(rows[1].contains("▸ Add rotatable modules"));
        assert!(rows[2].contains("· Initial setup"));
        for row in &rows {
            assert_eq!(strip_ansi_len(row), 40);
        }
    }
}
