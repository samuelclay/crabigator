//! Title & topline history module — chronological timeline of session titles
//! (blue) and AI-generated toplines (amber/gold), newest first, matching the
//! web, iOS, and Android `Titles` module.

use crate::cloud::ToplineHistoryEntry;
use crate::terminal::escape::{color, fg, RESET};
use crate::ui::pr_cells::truncate_to_width;
use crate::ui::utils::strip_ansi_len;

use super::picker::pad_module_row;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EntrySource {
    Title,
    Topline,
}

struct TimelineEntry<'a> {
    source: EntrySource,
    text: &'a str,
    timestamp: u64,
    order: usize,
}

fn merged_timeline<'a>(
    title_history: &'a [String],
    title_timestamps: &[u64],
    topline_history: &'a [ToplineHistoryEntry],
) -> Vec<TimelineEntry<'a>> {
    let mut entries = Vec::with_capacity(title_history.len() + topline_history.len());
    for (idx, title) in title_history.iter().enumerate() {
        let text = title.trim();
        if text.is_empty() {
            continue;
        }
        let timestamp = title_timestamps.get(idx).copied().unwrap_or(0);
        entries.push(TimelineEntry {
            source: EntrySource::Title,
            text,
            timestamp,
            order: idx,
        });
    }
    let base = title_history.len();
    for (idx, topline) in topline_history.iter().enumerate() {
        let text = topline.text.trim();
        if text.is_empty() {
            continue;
        }
        entries.push(TimelineEntry {
            source: EntrySource::Topline,
            text,
            timestamp: topline.updated_at,
            order: base + idx,
        });
    }
    entries.sort_by(|a, b| {
        b.timestamp
            .cmp(&a.timestamp)
            .then_with(|| b.order.cmp(&a.order))
    });
    entries
}

pub(crate) fn titles_natural_rows(
    title_history: &[String],
    topline_history: &[ToplineHistoryEntry],
) -> u16 {
    let count = title_history.len() + topline_history.len();
    if count == 0 {
        2
    } else {
        1 + (count as u16).min(8)
    }
}

pub(crate) fn render_titles_rows(
    width: u16,
    data_rows: u16,
    title_history: &[String],
    title_timestamps: &[u64],
    topline_history: &[ToplineHistoryEntry],
) -> Vec<String> {
    let inner = width.saturating_sub(2) as usize;
    let data_rows = data_rows as usize;
    let mut out = Vec::with_capacity(data_rows);
    if data_rows == 0 {
        return out;
    }

    let timeline = merged_timeline(title_history, title_timestamps, topline_history);
    let title_count = timeline
        .iter()
        .filter(|e| e.source == EntrySource::Title)
        .count();
    let topline_count = timeline
        .iter()
        .filter(|e| e.source == EntrySource::Topline)
        .count();

    let left_hdr = format!("{}Titles{}", fg(color::LIGHT_BLUE), RESET);
    let right_hdr = match (title_count, topline_count) {
        (0, 0) => format!("{}none{}", fg(color::DARK_GRAY), RESET),
        (t, 0) => {
            let word = if t == 1 { "title" } else { "titles" };
            format!("{}{t} {word}{}", fg(color::GRAY), RESET)
        }
        (0, tl) => {
            let word = if tl == 1 { "topline" } else { "toplines" };
            format!("{}{tl} {word}{}", fg(color::YELLOW), RESET)
        }
        (t, tl) => {
            let tw = if t == 1 { "title" } else { "titles" };
            let tlw = if tl == 1 { "topline" } else { "toplines" };
            let long = format!(
                "{}{t} {tw}{} {}·{} {}{tl} {tlw}{}",
                fg(color::LIGHT_BLUE),
                RESET,
                fg(color::DARK_GRAY),
                RESET,
                fg(color::YELLOW),
                RESET,
            );
            if strip_ansi_len(&left_hdr) + 1 + strip_ansi_len(&long) <= inner {
                long
            } else {
                format!(
                    "{}{t}t{} {}·{} {}{tl}tl{}",
                    fg(color::LIGHT_BLUE),
                    RESET,
                    fg(color::DARK_GRAY),
                    RESET,
                    fg(color::YELLOW),
                    RESET,
                )
            }
        }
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

    if timeline.is_empty() {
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
        let Some(entry) = timeline.get(idx) else {
            out.push(format!(" {:inner$} ", ""));
            continue;
        };
        let (glyph, tint) = match entry.source {
            EntrySource::Title => (if idx == 0 { "▸ " } else { "· " }, color::LIGHT_BLUE),
            EntrySource::Topline => ("✦ ", color::YELLOW),
        };
        let text = truncate_to_width(entry.text, inner.saturating_sub(2));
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
        let rows = render_titles_rows(40, 4, &titles, &[], &[]);
        assert_eq!(rows.len(), 4);
        assert!(rows[0].contains("2 titles"));
        assert!(rows[1].contains("▸ Add rotatable modules"));
        assert!(rows[2].contains("· Initial setup"));
        for row in &rows {
            assert_eq!(strip_ansi_len(row), 40);
        }
    }

    #[test]
    fn interleaves_titles_and_toplines_newest_first_in_distinct_colors() {
        let titles = vec!["Initial setup".to_string(), "Ship module".to_string()];
        let timestamps = vec![1000, 1300];
        let toplines = vec![
            ToplineHistoryEntry {
                text: "Fixing iOS alerts".to_string(),
                kind: "working".to_string(),
                needs_you: false,
                updated_at: 1150,
            },
            ToplineHistoryEntry {
                text: "Ready to deploy".to_string(),
                kind: "ready".to_string(),
                needs_you: false,
                updated_at: 1400,
            },
        ];
        let rows = render_titles_rows(44, 5, &titles, &timestamps, &toplines);
        assert_eq!(rows.len(), 5);
        assert!(rows[0].contains("2 titles") && rows[0].contains("2 toplines"));
        assert!(rows[1].contains("✦ Ready to deploy"));
        assert!(rows[1].contains(&fg(color::YELLOW)));
        assert!(rows[2].contains("· Ship module"));
        assert!(rows[2].contains(&fg(color::LIGHT_BLUE)));
        assert!(rows[3].contains("✦ Fixing iOS alerts"));
        assert!(rows[4].contains("· Initial setup"));
        for row in &rows {
            assert_eq!(strip_ansi_len(row), 44);
        }
    }
}
