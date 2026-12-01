//! Linked issues module — GitHub issues and Linear tickets mentioned in the
//! session, with clickable OSC 8 links and live state badges.

use crate::issues::{IssueSource, TrackedIssue};
use crate::terminal::escape::{color, fg, hyperlink, BOLD, RESET, RESET_BOLD};
use crate::ui::pr_cells::truncate_to_width;
use crate::ui::utils::strip_ansi_len;

use super::picker::pad_module_row;

pub(crate) fn issues_natural_rows(issues: &[TrackedIssue]) -> u16 {
    if issues.is_empty() {
        2
    } else {
        1 + (issues.len() as u16).min(8)
    }
}

pub(crate) fn render_issues_rows(
    width: u16,
    data_rows: u16,
    issues: &[TrackedIssue],
) -> Vec<String> {
    let inner = width.saturating_sub(2) as usize;
    let data_rows = data_rows as usize;
    let mut out = Vec::with_capacity(data_rows);
    if data_rows == 0 {
        return out;
    }

    let left_hdr = format!("{}Issues{}", fg(color::PURPLE), RESET);
    let right_hdr = if issues.is_empty() {
        format!("{}none{}", fg(color::DARK_GRAY), RESET)
    } else {
        let word = if issues.len() == 1 { "issue" } else { "issues" };
        format!("{}{} {word}{}", fg(color::GRAY), issues.len(), RESET)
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

    if issues.is_empty() {
        out.push(pad_module_row(
            &format!(
                "{}{}{}",
                fg(color::DARK_GRAY),
                truncate_to_width("No GitHub or Linear issues mentioned yet", inner),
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
        let Some(issue) = issues.get(idx) else {
            out.push(format!(" {:inner$} ", ""));
            continue;
        };

        let (glyph, key_color) = match issue.source {
            IssueSource::GitHub => ("●", color::LIGHT_GREEN),
            IssueSource::Linear => ("◈", color::LIGHT_BLUE),
        };
        let key_bold = format!("{BOLD}{}{RESET_BOLD}", issue.short_key);
        let key_linked = hyperlink(&issue.url, &key_bold);
        let prefix = format!("{}{glyph} {key_linked}{} ", fg(key_color), RESET);
        let prefix_w = strip_ansi_len(&prefix);

        let state_styled = if issue.state.is_empty() {
            String::new()
        } else {
            let st_color = issue_state_color(&issue.state);
            format!("{}{}{}", fg(st_color), issue.state, RESET)
        };
        let state_w = strip_ansi_len(&state_styled);
        let show_state = state_w > 0 && inner >= prefix_w + state_w + 8;
        let right = if show_state {
            state_styled
        } else {
            String::new()
        };
        let right_w = strip_ansi_len(&right);
        let title_budget = inner.saturating_sub(prefix_w + right_w + usize::from(right_w > 0));
        let title_source = if issue.title.is_empty() {
            issue.scope.as_str()
        } else {
            issue.title.as_str()
        };
        let title = truncate_to_width(title_source, title_budget);
        let title_linked = if title.is_empty() {
            String::new()
        } else {
            hyperlink(&issue.url, &title)
        };
        let left = format!("{prefix}{title_linked}");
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

fn issue_state_color(state: &str) -> u8 {
    let lower = state.to_ascii_lowercase();
    if lower.contains("done") || lower.contains("closed") || lower.contains("completed") {
        color::PURPLE
    } else if lower.contains("progress") || lower.contains("review") {
        color::YELLOW
    } else if lower.contains("cancel") || lower.contains("duplicate") {
        color::RED
    } else if lower.contains("open") {
        color::GREEN
    } else {
        color::GRAY
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_github_and_linear_issues_with_state_and_links() {
        let issues = vec![
            TrackedIssue {
                source: IssueSource::Linear,
                key: "ENG-123".into(),
                short_key: "ENG-123".into(),
                scope: "tavus".into(),
                title: "Fix scroll jitter".into(),
                state: "In Progress".into(),
                url: "https://linear.app/tavus/issue/ENG-123".into(),
                mentioned_at: 2_000,
                enriched: true,
            },
            TrackedIssue {
                source: IssueSource::GitHub,
                key: "owner/repo#42".into(),
                short_key: "#42".into(),
                scope: "owner/repo".into(),
                title: "Add module switcher".into(),
                state: "OPEN".into(),
                url: "https://github.com/owner/repo/issues/42".into(),
                mentioned_at: 1_000,
                enriched: true,
            },
        ];
        let rows = render_issues_rows(52, 4, &issues);
        assert_eq!(rows.len(), 4);
        assert!(rows[0].contains("2 issues"));
        assert!(rows[1].contains("ENG-123"));
        assert!(rows[1].contains("In Progress"));
        assert!(rows[2].contains("#42"));
        assert!(rows[2].contains("OPEN"));
        for row in &rows {
            assert_eq!(strip_ansi_len(row), 52);
        }
    }
}
