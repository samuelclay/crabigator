//! Recap history module — newest-first turn recaps with age, matching the web
//! dashboard's `#N  headline  age` format.

use crate::recap::{has_recap_content, RecapState, RecapStatus, TurnRecap};
use crate::terminal::escape::{color, fg, RESET};
use crate::ui::pr_cells::truncate_to_width;
use crate::ui::time::format_elapsed_age;
use crate::ui::utils::strip_ansi_len;

use super::picker::pad_module_row;

/// Collect deduplicated, valid recaps newest-first (combining `history` and
/// `state.latest`, mirroring `moduleRecapEntries` on the web dashboard).
pub(crate) fn collect_recap_entries<'a>(
    history: &'a [TurnRecap],
    state: &'a RecapState,
) -> Vec<&'a TurnRecap> {
    let mut entries: Vec<&'a TurnRecap> = Vec::new();
    for entry in history.iter().chain(state.latest.iter()) {
        if !has_recap_content(&entry.headline) {
            continue;
        }
        if let Some(pos) = entries.iter().position(|prev| {
            (entry.prompt_count > 0 && prev.prompt_count == entry.prompt_count)
                || (entry.generated_at > 0 && prev.generated_at == entry.generated_at)
        }) {
            entries[pos] = entry;
        } else {
            entries.push(entry);
        }
    }
    entries.sort_by(|a, b| {
        b.generated_at
            .cmp(&a.generated_at)
            .then_with(|| b.prompt_count.cmp(&a.prompt_count))
    });
    entries
}

pub(crate) fn recaps_natural_rows(history: &[TurnRecap], state: &RecapState) -> u16 {
    let count = collect_recap_entries(history, state).len();
    if count == 0 {
        1
    } else {
        (count as u16).min(8)
    }
}

pub(crate) fn render_recaps_rows(
    width: u16,
    data_rows: u16,
    history: &[TurnRecap],
    state: &RecapState,
) -> Vec<String> {
    let inner = width.saturating_sub(2) as usize;
    let data_rows = data_rows as usize;
    let mut out = Vec::with_capacity(data_rows);
    if data_rows == 0 {
        return out;
    }

    let entries = collect_recap_entries(history, state);
    if entries.is_empty() {
        let msg = match &state.status {
            RecapStatus::Updating => "Generating recap…",
            RecapStatus::Disabled => "Recaps disabled",
            RecapStatus::MissingKey => "Run `crabigator key` for recaps",
            RecapStatus::Failed(_) => "Recap unavailable",
            RecapStatus::Waiting | RecapStatus::Ready => "Waiting for first turn recap",
        };
        let label = format!(
            "{}{}{}",
            fg(color::DARK_GRAY),
            truncate_to_width(msg, inner),
            RESET
        );
        out.push(pad_module_row(&label, inner));
        for _ in 1..data_rows {
            out.push(format!(" {:inner$} ", ""));
        }
        return out;
    }

    for row_idx in 0..data_rows {
        let Some(entry) = entries.get(row_idx) else {
            out.push(format!(" {:inner$} ", ""));
            continue;
        };

        let prefix = if entry.prompt_count > 0 {
            format!("{}#{}{} ", fg(color::CYAN), entry.prompt_count, RESET)
        } else {
            format!("{}✦{} ", fg(color::CYAN), RESET)
        };
        let prefix_w = strip_ansi_len(&prefix);

        let ts_secs = normalize_secs(entry.generated_at);
        let age = ts_secs
            .and_then(|s| format_elapsed_age(Some(s)))
            .unwrap_or_default();
        let age_styled = if age.is_empty() {
            String::new()
        } else {
            format!("{}{age}{}", fg(color::GRAY), RESET)
        };
        let age_w = strip_ansi_len(&age_styled);

        let delta_styled = format_delta(entry);
        let delta_w = strip_ansi_len(&delta_styled);

        // Include delta only when the column has comfortable room for the headline.
        let show_delta = delta_w > 0 && inner >= prefix_w + age_w + delta_w + 26;
        let right = match (show_delta, age_w > 0) {
            (true, true) => format!("{delta_styled}  {age_styled}"),
            (true, false) => delta_styled,
            (false, true) => age_styled,
            (false, false) => String::new(),
        };
        let right_w = strip_ansi_len(&right);
        let gap_min = usize::from(right_w > 0);
        let headline_budget = inner.saturating_sub(prefix_w + right_w + gap_min);
        let headline = truncate_to_width(entry.headline.trim(), headline_budget);
        let headline_styled = if row_idx == 0 {
            headline
        } else {
            format!("{}{headline}{}", fg(color::GRAY), RESET)
        };
        let left = format!("{prefix}{headline_styled}");
        let left_w = strip_ansi_len(&left);
        let pad = inner.saturating_sub(left_w + right_w);
        let content = if right.is_empty() {
            left
        } else {
            format!("{left}{:pad$}{right}", "")
        };
        out.push(pad_module_row(&content, inner));
    }

    out
}

fn normalize_secs(generated_at: u64) -> Option<f64> {
    if generated_at == 0 {
        return None;
    }
    if generated_at >= 100_000_000_000 {
        Some(generated_at as f64 / 1000.0)
    } else {
        Some(generated_at as f64)
    }
}

fn format_delta(entry: &TurnRecap) -> String {
    let add = entry.line_delta.additions;
    let del = entry.line_delta.deletions;
    if add == 0 && del == 0 {
        return String::new();
    }
    let mut parts = Vec::new();
    if add != 0 {
        let sign = if add > 0 { "+" } else { "" };
        parts.push(format!("{}{sign}{add}{}", fg(color::GREEN), RESET));
    }
    if del != 0 {
        let sign = if del > 0 { "-" } else { "+" };
        parts.push(format!("{}{sign}{}{}", fg(color::RED), del.abs(), RESET));
    }
    parts.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recap::{RecapVariant, TurnLineDelta};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn sample_recap(n: u32, headline: &str, age_secs: u64) -> TurnRecap {
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        TurnRecap {
            prompt_count: n,
            generated_at: now_ms.saturating_sub(age_secs * 1000),
            title: None,
            variant: RecapVariant::Brief,
            headline: headline.to_string(),
            bullets: Vec::new(),
            next_prompt_notes: Vec::new(),
            artifacts: Vec::new(),
            line_delta: TurnLineDelta {
                additions: 12,
                deletions: 4,
            },
            pr_notes: Vec::new(),
            slack_threads: Vec::new(),
        }
    }

    #[test]
    fn renders_newest_first_with_prompt_number_and_age() {
        let history = vec![
            sample_recap(1, "Investigated layout split", 600),
            sample_recap(2, "Added rotatable middle modules", 120),
        ];
        let state = RecapState {
            enabled: true,
            status: RecapStatus::Ready,
            latest: Some(history[1].clone()),
            ..RecapState::default()
        };
        let rows = render_recaps_rows(60, 4, &history, &state);
        assert_eq!(rows.len(), 4);
        assert!(rows[0].contains("#2"));
        assert!(rows[0].contains("Added rotatable middle modules"));
        assert!(rows[0].contains("2m ago"));
        assert!(rows[1].contains("#1"));
        assert!(rows[1].contains("10m ago"));
        for row in &rows {
            assert_eq!(strip_ansi_len(row), 60);
        }
    }
}
