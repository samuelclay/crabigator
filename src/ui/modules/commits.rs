//! Commit history module — recent commits with short hash, subject, and age,
//! matching the web dashboard's `Commits` module.

use crate::git::GitState;
use crate::terminal::escape::{color, fg, hyperlink, RESET};
use crate::ui::pr_cells::truncate_to_width;
use crate::ui::time::format_elapsed_age;
use crate::ui::utils::strip_ansi_len;

use super::picker::pad_module_row;

pub(crate) fn commits_natural_rows(git_state: &GitState) -> u16 {
    if git_state.recent_commits.is_empty() {
        1
    } else {
        1 + (git_state.recent_commits.len() as u16).min(8)
    }
}

pub(crate) fn render_commits_rows(
    width: u16,
    data_rows: u16,
    git_state: &GitState,
) -> Vec<String> {
    let inner = width.saturating_sub(2) as usize;
    let data_rows = data_rows as usize;
    let mut out = Vec::with_capacity(data_rows);
    if data_rows == 0 {
        return out;
    }

    // Row 1: branch + ahead/behind + commit count
    let count = git_state.recent_commits.len();
    let count_word = if count == 1 { "commit" } else { "commits" };
    let right = if git_state.loading {
        format!("{}...{}", fg(color::GRAY), RESET)
    } else if !git_state.is_repo {
        format!("{}no repo{}", fg(color::DARK_GRAY), RESET)
    } else {
        format!("{}{count} {count_word}{}", fg(color::GRAY), RESET)
    };
    let right_w = strip_ansi_len(&right);

    let mut sync = String::new();
    if git_state.ahead > 0 {
        sync.push_str(&format!(" {}↑{}{}", fg(color::CYAN), git_state.ahead, RESET));
    }
    if git_state.behind > 0 {
        sync.push_str(&format!(
            " {}↓{}{}",
            fg(color::YELLOW),
            git_state.behind,
            RESET
        ));
    }
    let sync_w = strip_ansi_len(&sync);

    let branch_name = if git_state.branch.is_empty() {
        "HEAD"
    } else {
        git_state.branch.as_str()
    };
    let branch_budget = inner.saturating_sub(right_w + sync_w + 1);
    let left = format!(
        "{}{}{}{sync}",
        fg(color::LIGHT_GREEN),
        truncate_to_width(branch_name, branch_budget),
        RESET,
    );
    let left_w = strip_ansi_len(&left);
    let gap = inner.saturating_sub(left_w + right_w);
    out.push(pad_module_row(&format!("{left}{:gap$}{right}", ""), inner));

    let available = data_rows.saturating_sub(1);
    if available == 0 {
        return out;
    }

    if git_state.recent_commits.is_empty() {
        let msg = if git_state.loading {
            ""
        } else if !git_state.is_repo {
            "Not in a git repository"
        } else {
            "No commits yet"
        };
        if !msg.is_empty() {
            out.push(pad_module_row(
                &format!(
                    "{}{}{}",
                    fg(color::DARK_GRAY),
                    truncate_to_width(msg, inner),
                    RESET
                ),
                inner,
            ));
        }
        while out.len() < data_rows {
            out.push(format!(" {:inner$} ", ""));
        }
        return out;
    }

    for idx in 0..available {
        let Some(commit) = git_state.recent_commits.get(idx) else {
            out.push(format!(" {:inner$} ", ""));
            continue;
        };

        let sha = if !commit.short_hash.is_empty() {
            commit.short_hash.as_str()
        } else {
            &commit.hash[..commit.hash.len().min(7)]
        };
        let full_hash = if !commit.hash.is_empty() {
            commit.hash.as_str()
        } else {
            sha
        };
        let sha_linked = if !git_state.repo_owner.is_empty()
            && !git_state.repo_name.is_empty()
            && !full_hash.is_empty()
        {
            let url = format!(
                "https://github.com/{}/{}/commit/{}",
                git_state.repo_owner, git_state.repo_name, full_hash
            );
            hyperlink(&url, sha)
        } else {
            sha.to_string()
        };
        let sha_styled = format!("{}{sha_linked}{} ", fg(color::YELLOW), RESET);
        let sha_w = strip_ansi_len(&sha_styled);

        let age = if commit.timestamp > 0 {
            format_elapsed_age(Some(commit.timestamp as f64)).unwrap_or_default()
        } else {
            String::new()
        };
        let age_styled = if age.is_empty() {
            String::new()
        } else {
            format!("{}{age}{}", fg(color::GRAY), RESET)
        };
        let age_w = strip_ansi_len(&age_styled);
        let gap_min = usize::from(age_w > 0);
        let subj_budget = inner.saturating_sub(sha_w + age_w + gap_min);
        let subject = truncate_to_width(commit.subject.trim(), subj_budget);
        let left = format!("{sha_styled}{subject}");
        let left_w = strip_ansi_len(&left);
        let pad = inner.saturating_sub(left_w + age_w);
        let content = if age_styled.is_empty() {
            left
        } else {
            format!("{left}{:pad$}{age_styled}", "")
        };
        out.push(pad_module_row(&content, inner));
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::GitCommit;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn renders_branch_ahead_behind_and_commits_with_age() {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let git = GitState {
            is_repo: true,
            repo_owner: "samuelclay".into(),
            repo_name: "crabigator".into(),
            branch: "feat/modules".into(),
            ahead: 2,
            behind: 1,
            recent_commits: vec![
                GitCommit {
                    hash: "a1b2c3d4e5".into(),
                    short_hash: "a1b2c3d".into(),
                    timestamp: now - 300,
                    subject: "Add rotatable CLI modules".into(),
                },
                GitCommit {
                    hash: "f0e9d8c7b6".into(),
                    short_hash: "f0e9d8c".into(),
                    timestamp: now - 3600,
                    subject: "Clean up layout math".into(),
                },
                GitCommit {
                    hash: "109b71cb00".into(),
                    short_hash: "109b71cb".into(),
                    timestamp: now - (623 * 3600 + 15 * 60),
                    subject: "Sync upstream changes".into(),
                },
            ],
            ..GitState::default()
        };

        let rows = render_commits_rows(52, 4, &git);
        assert_eq!(rows.len(), 4);
        assert!(rows[0].contains("feat/modules"));
        assert!(rows[0].contains("↑2"));
        assert!(rows[0].contains("↓1"));
        assert!(rows[1].contains("https://github.com/samuelclay/crabigator/commit/a1b2c3d4e5"));
        assert!(rows[1].contains("a1b2c3d"));
        assert!(rows[1].contains("5m ago"));
        assert!(rows[2].contains("https://github.com/samuelclay/crabigator/commit/f0e9d8c7b6"));
        assert!(rows[2].contains("f0e9d8c"));
        assert!(rows[2].contains("1h ago"));
        assert!(rows[3].contains("25d ago"));
        for row in &rows {
            assert_eq!(strip_ansi_len(row), 52);
        }
    }
}
