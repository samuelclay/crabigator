//! AskUserQuestion screen parser
//!
//! Claude Code's AskUserQuestion dialog changes pages, ticks checkboxes and
//! shows a final "Review your answers" page without sending any hook event.
//! This parser reads the dialog from the terminal screen so the dashboard can
//! mirror what the terminal shows: which question is on screen, which options
//! are ticked on a multi-select page, any custom text typed into the "Type
//! something" row, where the cursor is, and the review page.
//!
//! The dialog looks like this on a multi-select page:
//!
//! ```text
//! ←  ☒ Crust  ☐ Toppings  ✔ Submit  →
//! Which toppings?
//! ❯ 1. [✔] Cheese
//!   Classic
//!   2. [ ] Pepperoni
//!   Spicy
//!   5. [ ] Type something
//!      Submit
//! ────────────────────────────────
//!   6. Chat about this
//! Enter to select · ↑/↓ to navigate · Esc to cancel
//! ```
//!
//! and like this once every question has an answer:
//!
//! ```text
//! ←  ☒ Crust  ☒ Toppings  ✔ Submit  →
//! Review your answers
//!  ● Which crust?
//!    → Thick
//! Ready to submit your answers?
//! ❯ 1. Submit answers
//!   2. Cancel
//! ```
//!
//! A call with one single-select question has no tab strip, only its
//! header under the divider. Picking a row answers it, so it has no review
//! page either:
//!
//! ```text
//! ────────────────────────────────
//!  ☐ Crust
//! Which crust?
//!   1. Thin
//!      Crispy
//! ❯ 2. Thick
//!      Doughy
//!   3. Type something.
//! ────────────────────────────────
//!   4. Chat about this
//! Enter to select · ↑/↓ to navigate · Esc to cancel
//! ```
//!
//! Grok's question card is parsed from the same `parse` entry. It uses radio
//! `(○)`/`(●)`, checkboxes `[ ]`/`[x]`, a `z` free-text row, and a `[N/M]`
//! footer instead of Claude's tab strip.
//!
//! So are Codex's two question views. `request_user_input` shows a page
//! that ends in a "None of the above" row, which takes notes (Tab) but no
//! typed answer:
//!
//! ```text
//!   Question 1/2 (2 unanswered)
//!   Which crust?
//!
//!   › 1. Thin               Crispy
//!     2. Thick              Doughy
//!     3. None of the above  Optionally, add details in notes (tab)
//!
//!   tab to add notes | enter to submit answer | ←/→ to navigate questions | esc to interrupt
//! ```
//!
//! `request_user_input_async` questions wait under the composer behind
//! "⇧← to answer" while Codex keeps working. ⇧← opens them in place of the
//! composer, with an "Other" row for a typed answer, or only a text field
//! when the question has no options:
//!
//! ```text
//! • Queued follow-up inputs
//!
//!   1 of 2
//!   Which pizza size?
//!
//!   › 1. Small
//!     2. Medium
//!     3. Other
//!
//!   enter submit   ⌃] skip   ⇧→ main prompt   ⇧← next question
//! ```

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

use super::permission_prompt::strip_ansi_codes;
use crate::platforms::{Question, QuestionOption};

/// Placeholder shown on the free-text row before the user types anything.
const TYPE_SOMETHING: &str = "Type something";
/// Claude Code v2.1.353+ free-text row placeholder.
const TYPE_SOMETHING_ELSE: &str = "Type something else";
/// Grok's free-text row placeholder.
const TYPE_YOUR_ANSWER: &str = "Type your answer here";
/// Codex's last rows before anything is typed: the async view's "Other"
/// row and text field, and the sync view's notes-only row.
const CODEX_PLACEHOLDERS: &[&str] = &["Other", "Type your answer", "None of the above"];

/// One numbered row of a question page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenRow {
    /// The row number Claude Code shows (1-indexed).
    pub number: u32,
    /// `Some(ticked)` on a multi-select page, `None` on a single-select page.
    pub checked: Option<bool>,
    /// The row label as shown; custom text once the user types on the free-text row.
    pub label: String,
    /// Whether the terminal cursor (❯) is on this row.
    pub cursor: bool,
}

impl ScreenRow {
    /// Whether this row still shows the "Type something" placeholder.
    pub fn is_placeholder(&self) -> bool {
        let label = self.label.trim_end_matches('.').trim();
        label == "Write-in"
            || label == TYPE_SOMETHING
            || label == TYPE_SOMETHING_ELSE
            || label == "Type your own answer"
            || label.eq_ignore_ascii_case(TYPE_YOUR_ANSWER)
            || CODEX_PLACEHOLDERS.contains(&label)
    }
}

/// One answered question on the review page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewAnswer {
    pub question: String,
    pub answer: String,
}

/// What the AskUserQuestion dialog is showing right now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum QuestionScreen {
    /// One question page.
    Page {
        /// The question text as shown (wrapped lines joined with spaces).
        question: String,
        /// The numbered rows, including the free-text row.
        rows: Vec<ScreenRow>,
        /// `Some(cursor_on_it)` when the page has a Submit (or Next) row,
        /// which multi-select pages show below "Type something".
        submit_row: Option<bool>,
        /// 0-based page from Grok's `[N/M]` footer, Codex's "Question N/M"
        /// header, or the tab Claude's strip highlights; 0 on Claude's
        /// one-question dialog. A strip without colors gives no page.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        page_index: Option<usize>,
    },
    /// The "Review your answers" page shown before the answers are sent.
    Review { answers: Vec<ReviewAnswer> },
}

fn row_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\s*(❯)?\s*(\d+)\.\s+(?:\[([ ✔✓x])\]\s*)?(.*)$").unwrap())
}

/// Legacy Claude tab strip at the top of the dialog:
/// `←  ☐ Crust  ☐ Toppings  ✔ Submit  →`.
fn is_legacy_tab_header(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed.starts_with('←') && trimmed.contains("✔ Submit")
}

/// Split a tab strip tail on runs of 2 or more spaces so multi-word headers
/// like `Old IP` and answered markers like `Backup ✔` stay intact.
fn split_double_spaces(s: &str) -> Vec<String> {
    let mut tabs = Vec::new();
    let mut cur = String::new();
    let mut spaces = 0usize;
    for ch in s.trim().chars() {
        if ch == ' ' {
            spaces += 1;
        } else {
            if spaces >= 2 && !cur.is_empty() {
                tabs.push(std::mem::take(&mut cur));
            } else if spaces == 1 && !cur.is_empty() {
                cur.push(' ');
            }
            spaces = 0;
            cur.push(ch);
        }
    }
    if !cur.is_empty() {
        tabs.push(cur);
    }
    tabs
}

/// New Claude Code (v2.1.353+) multi-question tab strip right under a divider:
/// `  Ask  Backup ✔   Old IP   Submit`.
fn is_ask_tab_header(lines: &[&str], idx: usize) -> bool {
    let trimmed = lines[idx].trim();
    let Some(rest) = trimmed.strip_prefix("Ask ") else {
        return false;
    };
    if rest.trim_start().starts_with('·') {
        return false;
    }
    if idx > 0 && !is_divider(lines[idx - 1]) {
        return false;
    }
    let tabs = split_double_spaces(rest);
    tabs.len() >= 2 && tabs.last().map(String::as_str) == Some("Submit")
}

fn is_new_single_question_chip(line: &str) -> bool {
    line.trim()
        .strip_prefix("Ask ·")
        .is_some_and(|label| label.starts_with(' ') && !label.trim().is_empty())
}

/// The one-question dialog's header: either the legacy `☐ Crust` chip or the
/// new `Ask · Crust` chip right under the divider.
fn is_single_question_header(lines: &[&str], idx: usize) -> bool {
    let trimmed = lines[idx].trim();
    let is_legacy_chip = trimmed
        .strip_prefix(['☐', '☒'])
        .is_some_and(|label| label.starts_with(' ') && !label.trim().is_empty())
        && !trimmed.contains('←');
    (is_legacy_chip || is_new_single_question_chip(trimmed))
        && idx > 0
        && is_divider(lines[idx - 1])
}

fn is_divider(line: &str) -> bool {
    let trimmed = line.trim();
    !trimmed.is_empty() && trimmed.chars().all(|c| c == '─' || c == '━')
}

fn is_antigravity_browse_footer(line: &str) -> bool {
    (line == "↑/↓ Navigate" || line.starts_with("↑/↓ Navigate ·"))
        && !line.contains("esc Cancel")
}

fn is_antigravity_write_in_footer(line: &str) -> bool {
    !line.contains("esc Cancel")
        && line.strip_prefix("enter Submit").is_some_and(|rest| {
            rest == " ·"
                || rest == " All ·"
                || rest.starts_with(" · e")
                || rest.starts_with(" All · e")
        })
}

fn is_antigravity_trailing_line(line: &str) -> bool {
    if is_divider(line)
        || matches!(line, "esc" | "esc t" | "esc to")
        || line.starts_with("esc to ")
        || line.contains("task(s)")
        || line.contains("/tasks")
        || line.contains("Δ +")
        || line.contains("Δ -")
        || line.contains("Δ 0")
    {
        return true;
    }
    if line.ends_with(" ago") && line.bytes().next().is_some_and(|b| b.is_ascii_digit()) {
        return true;
    }
    const PREFIXES: &[&str] = &[
        "auto · ",
        "plan · ",
        "accept-edits · ",
        "normal · ",
        "default · ",
        "yolo · ",
        "ask · ",
        "← Back",
        "→ Next",
        "space Toggle",
        "enter Select",
        "enter Write-in",
        "enter Submit",
        "esc Skip",
        "esc Back",
        "· ← Back",
        "· → Next",
        "· space Toggle",
        "· enter Select",
        "· enter Write-in",
        "· enter Submit",
        "· esc Skip",
        "· esc Back",
    ];
    PREFIXES.iter().any(|prefix| line.starts_with(prefix))
}

fn has_antigravity_trailing_lines(after_footer: &[&str]) -> bool {
    let mut count = 0;
    for line in after_footer.iter().copied().filter(|s| !s.is_empty()) {
        count += 1;
        if count > 4 || !is_antigravity_trailing_line(line) {
            return false;
        }
    }
    true
}

fn parse_antigravity_header(line: &str) -> Option<(usize, &str)> {
    if let Some(rest) = line.strip_prefix("Question:") {
        return Some((0, rest.trim()));
    }
    let rest = line.strip_prefix("Question ")?;
    let (pages, question) = rest.split_once(':')?;
    let (n, total) = pages.trim().split_once('/')?;
    let n = n.trim().parse::<usize>().ok()?;
    let total = total.trim().parse::<usize>().ok()?;
    (n >= 1 && n <= total).then_some((n - 1, question.trim()))
}

/// Whether Antigravity's question dialog is currently showing its free-text
/// write-in editor instead of the option list.
pub fn antigravity_question_write_in(screen: &str) -> bool {
    let plain = strip_ansi_codes(screen);
    let lines: Vec<_> = plain.lines().map(str::trim).collect();
    let Some(footer) = lines
        .iter()
        .rposition(|s| is_antigravity_browse_footer(s) || is_antigravity_write_in_footer(s))
    else {
        return false;
    };
    is_antigravity_write_in_footer(lines[footer])
        && has_antigravity_trailing_lines(&lines[footer + 1..])
}

fn parse_antigravity(screen: &str) -> Option<QuestionScreen> {
    let plain = strip_ansi_codes(screen);
    let lines: Vec<_> = plain.lines().map(str::trim).collect();
    let footer = lines
        .iter()
        .rposition(|s| is_antigravity_browse_footer(s) || is_antigravity_write_in_footer(s))?;
    if !has_antigravity_trailing_lines(&lines[footer + 1..]) {
        return None;
    }
    let search_start = lines[..footer]
        .iter()
        .rposition(|s| is_divider(s))
        .map_or(0, |i| i + 1);
    let (body_start, page_index, mut question) = lines[search_start..footer]
        .iter()
        .enumerate()
        .rev()
        .find_map(|(offset, s)| {
            let (page, text) = parse_antigravity_header(s)?;
            Some((search_start + offset + 1, Some(page), text.to_owned()))
        })
        .unwrap_or((search_start, None, String::new()));
    let mut runs: Vec<Vec<ScreenRow>> = Vec::new();
    for line in &lines[body_start..footer] {
        if *line == "Your answer:" {
            break;
        }
        let (cursor, text) = line
            .strip_prefix("> ")
            .or_else(|| line.strip_prefix("❯ "))
            .or_else(|| line.strip_prefix("› "))
            .or_else(|| line.strip_prefix("▸ "))
            .map_or((false, *line), |row| (true, row));
        let Some((number, label)) = text
            .split_once(". ")
            .and_then(|(n, s)| Some((n.parse::<u32>().ok()?, s)))
        else {
            if page_index.is_some() && runs.is_empty() && !line.is_empty() {
                if !question.is_empty() {
                    question.push(' ');
                }
                question.push_str(line);
            }
            continue;
        };
        if number == 0 || number > 50 {
            continue;
        }
        let (checked, label) = if let Some(s) = label
            .strip_prefix("[x] ")
            .or_else(|| label.strip_prefix("[X] "))
            .or_else(|| label.strip_prefix("[✓] "))
            .or_else(|| label.strip_prefix("[✔] "))
        {
            (Some(true), s)
        } else if let Some(s) = label.strip_prefix("[ ] ") {
            (Some(false), s)
        } else if let Some(s) = label
            .strip_prefix("✓ ")
            .or_else(|| label.strip_prefix("✔ "))
        {
            (Some(true), s)
        } else {
            (None, label)
        };
        let row = ScreenRow {
            number,
            checked,
            label: label.to_owned(),
            cursor,
        };
        if let Some(run) = runs
            .iter_mut()
            .rev()
            .find(|r| r.last().is_some_and(|prev| number == prev.number + 1))
        {
            run.push(row);
        } else {
            runs.push(vec![row]);
        }
    }
    let mut rows = runs
        .into_iter()
        .enumerate()
        .max_by_key(|(idx, r)| (r.len(), r.iter().any(|row| row.cursor), *idx))
        .map(|(_, r)| r)
        .unwrap_or_default();
    if is_antigravity_write_in_footer(lines[footer]) {
        if let (Some(i), Some(row)) = (
            lines[body_start..footer]
                .iter()
                .rposition(|s| *s == "Your answer:"),
            rows.last_mut(),
        ) {
            row.label = lines[body_start + i + 1..footer]
                .iter()
                .copied()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
        }
    }
    (!rows.is_empty()).then_some(QuestionScreen::Page {
        question,
        rows,
        page_index,
        submit_row: None,
    })
}

/// Claude Code v2.1.353+'s lowercase key-hint footer:
/// `↑/↓ to navigate · ←/→ to switch · enter to select · esc to cancel`
/// (also `space to toggle` on multi-select, `enter to confirm` on Next/Submit/text).
fn is_new_claude_footer(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed.starts_with("↑/↓ to navigate")
        && (trimmed.contains("enter to select")
            || trimmed.contains("space to toggle")
            || trimmed.contains("enter to confirm")
            || trimmed.contains("←/→ to switch")
            || trimmed.contains("esc to cancel"))
}

/// The dialog's key hints, its last line.
fn is_footer(line: &str) -> bool {
    line.trim().starts_with("Enter to select") || is_new_claude_footer(line)
}

impl QuestionScreen {
    /// Parse the dialog from the terminal screen. Returns `None` when no
    /// AskUserQuestion dialog is visible.
    pub fn parse(screen_content: &str) -> Option<Self> {
        parse_claude(screen_content)
            .or_else(|| parse_opencode(screen_content))
            .or_else(|| parse_grok(screen_content))
            .or_else(|| parse_codex(screen_content))
            .or_else(|| parse_antigravity(screen_content))
    }

    /// The question on a Codex page, for when Codex's log has not named it:
    /// every row but the last for sync/async prompts (where the last row is
    /// "None of the above", "Other", or a text field), or every row for the
    /// startup update prompt.
    pub fn codex_question(&self, view: CodexQuestionView) -> Option<Question> {
        let QuestionScreen::Page { question, rows, .. } = self else {
            return None;
        };
        let option_rows = if view == CodexQuestionView::Update {
            rows.as_slice()
        } else {
            &rows[..rows.len().saturating_sub(1)]
        };
        let options = option_rows
            .iter()
            .map(|row| QuestionOption {
                preview: None,
                label: row.label.clone(),
                description: None,
            })
            .collect();
        Some(Question {
            question: question.clone(),
            header: (view == CodexQuestionView::Update).then(|| "Codex update".to_string()),
            options,
            allows_other: matches!(view, CodexQuestionView::Sync | CodexQuestionView::Update)
                .then_some(false),
            ..Default::default()
        })
    }
}

/// Which of Codex's question views is on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodexQuestionView {
    /// `request_user_input`'s page, headed "Question 1/2 (2 unanswered)".
    Sync,
    /// `request_user_input`'s confirmation when submitting with skipped questions.
    Confirm,
    /// `request_user_input_async`'s view, opened from the composer with ⇧←.
    Async,
    /// Startup update dialog, headed "Update available · X → Y".
    Update,
}

/// Which Codex question view is on screen. Its footer must be the last
/// line Codex drew: an answered view is replaced by a summary, so a footer
/// higher up is not a live question.
pub fn codex_question_view(screen_content: &str) -> Option<CodexQuestionView> {
    let stripped = strip_ansi_codes(screen_content);
    let lines: Vec<&str> = stripped.lines().collect();
    codex_view_footer(&lines).map(|(view, _)| view)
}

/// How many questions Codex's sync view still reports as unanswered.
pub fn codex_sync_unanswered(screen_content: &str) -> Option<usize> {
    let stripped = strip_ansi_codes(screen_content);
    let lines: Vec<&str> = stripped.lines().collect();
    let (CodexQuestionView::Sync, footer) = codex_view_footer(&lines)? else {
        return None;
    };
    let header = lines[..footer]
        .iter()
        .rposition(|line| codex_sync_page(line).is_some())?;
    Some(codex_unanswered_count(lines[header]).unwrap_or(0))
}

/// Whether Codex's sync view currently has its notes editor open.
pub fn codex_sync_notes_open(screen_content: &str) -> bool {
    let stripped = strip_ansi_codes(screen_content);
    let lines: Vec<&str> = stripped.lines().collect();
    let Some((CodexQuestionView::Sync, footer)) = codex_view_footer(&lines) else {
        return false;
    };
    lines[footer].trim().contains("tab or esc to clear notes")
}

fn codex_unanswered_count(line: &str) -> Option<usize> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"\((\d+) unanswered\)").unwrap());
    re.captures(line.trim())?[1].parse().ok()
}

fn codex_view_footer(lines: &[&str]) -> Option<(CodexQuestionView, usize)> {
    let footer = lines.iter().rposition(|line| !line.trim().is_empty())?;
    let text = lines[footer].trim();
    if text.starts_with("enter submit") {
        return Some((CodexQuestionView::Async, footer));
    }
    if text == "Press enter to confirm or esc to go back" {
        let has_confirm = lines[..footer]
            .iter()
            .rev()
            .take(15)
            .any(|line| line.trim() == "Submit with unanswered questions?");
        return has_confirm.then_some((CodexQuestionView::Confirm, footer));
    }
    if text.starts_with("enter continue") && text.contains("esc skip") {
        let has_update = lines[..footer]
            .iter()
            .rev()
            .take(25)
            .any(|line| line.trim().starts_with("Update available"));
        return has_update.then_some((CodexQuestionView::Update, footer));
    }
    if !text.contains("enter to submit answer") && !text.contains("enter to submit all") {
        return None;
    }
    let has_header = lines[..footer]
        .iter()
        .rev()
        .take(40)
        .any(|line| codex_sync_page(line).is_some());
    has_header.then_some((CodexQuestionView::Sync, footer))
}

/// Whether Codex shows async questions waiting under the composer:
///
/// ```text
/// • Queued follow-up inputs
///   ? 2 questions · 12s
///     ⇧← to answer
/// ```
pub fn codex_questions_waiting(screen_content: &str) -> bool {
    let stripped = strip_ansi_codes(screen_content);
    let recent: Vec<&str> = stripped
        .lines()
        .rev()
        .filter(|line| !line.trim().is_empty())
        .take(12)
        .collect();
    recent.windows(2).any(|pair| {
        let (hint, count) = (pair[0].trim(), pair[1].trim());
        hint == "⇧← to answer" && count.starts_with("? ") && count.contains("question")
    })
}

/// 0-based page from the sync view's "Question 2/3 (1 unanswered)" header.
fn codex_sync_page(line: &str) -> Option<usize> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"^Question (\d+)/\d+\b").unwrap());
    let n: usize = re.captures(line.trim())?[1].parse().ok()?;
    n.checked_sub(1)
}

/// A numbered Codex row: `› 1. Thin               Crispy`. The sync view
/// puts a description after a run of spaces; keep only the label.
fn parse_codex_row(line: &str) -> Option<ScreenRow> {
    let mut row = parse_codex_raw_row(line)?;
    if let Some((label, _)) = row.label.split_once("  ") {
        row.label = label.trim().to_string();
    }
    Some(row)
}

/// A numbered Codex row keeping its full trimmed text intact.
fn parse_codex_raw_row(line: &str) -> Option<ScreenRow> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"^\s*(›)?\s*(\d+)\.\s+(.*)$").unwrap());
    let caps = re.captures(line)?;
    Some(ScreenRow {
        number: caps[2].parse().ok()?,
        checked: None,
        label: caps[3].trim().to_string(),
        cursor: caps.get(1).is_some(),
    })
}

/// Parse whichever Codex question view is on screen.
fn parse_codex(screen_content: &str) -> Option<QuestionScreen> {
    let stripped = strip_ansi_codes(screen_content);
    let lines: Vec<&str> = stripped.lines().collect();
    let (view, footer) = codex_view_footer(&lines)?;
    match view {
        CodexQuestionView::Sync => parse_codex_sync(&lines[..footer]),
        CodexQuestionView::Confirm => parse_codex_confirm(&lines[..footer]),
        CodexQuestionView::Async => parse_codex_async(&lines[..footer]),
        CodexQuestionView::Update => parse_codex_update(&lines[..footer]),
    }
}

/// Codex's startup update prompt: "Update available · X → Y", optional release
/// notes line, and numbered choices (which may wrap onto continuation lines).
fn parse_codex_update(lines: &[&str]) -> Option<QuestionScreen> {
    let header = lines
        .iter()
        .rposition(|line| line.trim().starts_with("Update available"))?;
    let mut question_lines = vec![lines[header].trim()];
    let mut in_question = true;
    let mut rows: Vec<ScreenRow> = Vec::new();
    let mut rows_done = false;
    for line in &lines[header + 1..] {
        let trimmed = line.trim();
        if let Some(row) = parse_codex_raw_row(line) {
            in_question = false;
            if !rows_done {
                rows.push(row);
            }
            continue;
        }
        if trimmed.is_empty() {
            in_question = false;
            if !rows.is_empty() {
                rows_done = true;
            }
            continue;
        }
        if !rows.is_empty() {
            if !rows_done {
                if let Some(last) = rows.last_mut() {
                    if !last.label.ends_with('/') {
                        last.label.push(' ');
                    }
                    last.label.push_str(trimmed);
                }
            }
        } else if in_question {
            if trimmed.starts_with("Release notes:") {
                in_question = false;
            } else {
                question_lines.push(trimmed);
            }
        }
    }
    if rows.is_empty() {
        return None;
    }
    Some(QuestionScreen::Page {
        question: question_lines.join(" "),
        rows,
        submit_row: None,
        page_index: Some(0),
    })
}

/// The confirmation screen Codex shows when submitting with unanswered questions.
fn parse_codex_confirm(lines: &[&str]) -> Option<QuestionScreen> {
    let heading = lines
        .iter()
        .rposition(|line| line.trim() == "Submit with unanswered questions?")?;
    let summary = lines[heading + 1..]
        .iter()
        .map(|l| l.trim())
        .find(|l| !l.is_empty() && !l.starts_with('›') && !l.starts_with("1."))
        .unwrap_or("Some questions are unanswered");
    Some(QuestionScreen::Review {
        answers: vec![ReviewAnswer {
            question: "Submit with unanswered questions?".to_string(),
            answer: summary.to_string(),
        }],
    })
}

/// The sync page: header, question, then rows. A notes line (`› text`
/// without a number) may follow the rows.
fn parse_codex_sync(lines: &[&str]) -> Option<QuestionScreen> {
    let header = lines
        .iter()
        .rposition(|line| codex_sync_page(line).is_some())?;
    let page_index = codex_sync_page(lines[header]);
    let mut question_lines = Vec::new();
    let mut rows = Vec::new();
    for line in &lines[header + 1..] {
        if let Some(row) = parse_codex_row(line) {
            rows.push(row);
        } else if rows.is_empty() && !line.trim().is_empty() {
            question_lines.push(line.trim());
        }
    }
    if rows.is_empty() {
        return None;
    }
    Some(QuestionScreen::Page {
        question: question_lines.join(" "),
        rows,
        submit_row: None,
        page_index,
    })
}

/// The async view, read upward from its footer: the rows (or the text
/// field of a question without options), then the question, which may sit
/// under an "N of M" counter.
fn parse_codex_async(lines: &[&str]) -> Option<QuestionScreen> {
    fn block_above<'a>(lines: &[&'a str], end: &mut usize) -> Vec<&'a str> {
        while *end > 0 && lines[*end - 1].trim().is_empty() {
            *end -= 1;
        }
        let mut block = Vec::new();
        while *end > 0 && !lines[*end - 1].trim().is_empty() {
            *end -= 1;
            block.push(lines[*end].trim());
        }
        block.reverse();
        block
    }

    let mut end = lines.len();
    let answer = block_above(lines, &mut end);
    let mut rows: Vec<ScreenRow> = answer.iter().filter_map(|l| parse_codex_row(l)).collect();
    if rows.is_empty() {
        // A question without options: the whole block is its text field.
        rows.push(ScreenRow {
            number: 1,
            checked: None,
            label: answer.join(" "),
            cursor: true,
        });
    }

    // The question is the end of the block above, after any "N of M"
    // counter or "• Queued follow-up inputs" heading.
    let is_counter = |line: &str| {
        line.split_once(" of ")
            .is_some_and(|(n, m)| n.parse::<u32>().is_ok() && m.parse::<u32>().is_ok())
    };
    let block = block_above(lines, &mut end);
    let start = block
        .iter()
        .rposition(|line| is_counter(line) || line.starts_with('•'))
        .map_or(0, |heading| heading + 1);
    let question = &block[start..];
    if question.is_empty() {
        return None;
    }
    Some(QuestionScreen::Page {
        question: question.join(" "),
        rows,
        submit_row: None,
        // Answered questions leave the view, so its counter counts only
        // the ones left. Match the question by its text instead.
        page_index: None,
    })
}

#[derive(Clone, Copy)]
enum ClaudeHeader {
    LegacyTabs,
    AskTabs,
    SingleQuestion,
}

/// Whether a body's numbered rows are the Submit/Cancel pair of a review page.
fn is_submit_review_body(body: &[&str]) -> bool {
    let mut rows = Vec::new();
    for line in body {
        if is_divider(line) || is_footer(line) {
            break;
        }
        if let Some(caps) = row_regex().captures(line) {
            if let (Ok(number), Some(label)) = (caps[2].parse::<u32>(), caps.get(4)) {
                rows.push((number, label.as_str().trim()));
            }
        }
    }
    matches!(rows.as_slice(), [(1, "Submit answers"), (2, "Cancel")])
}

fn parse_claude(screen_content: &str) -> Option<QuestionScreen> {
    let stripped = strip_ansi_codes(screen_content);
    let lines: Vec<&str> = stripped.lines().collect();

    // The dialog is the last header on screen; earlier ones are scrollback.
    let header = (0..lines.len()).rev().find_map(|i| {
        if is_legacy_tab_header(lines[i]) {
            Some((i, ClaudeHeader::LegacyTabs))
        } else if is_ask_tab_header(&lines, i) {
            Some((i, ClaudeHeader::AskTabs))
        } else {
            is_single_question_header(&lines, i).then_some((i, ClaudeHeader::SingleQuestion))
        }
    });
    let Some((header_idx, kind)) = header else {
        return parse_without_header(&lines);
    };
    let body: Vec<&str> = lines[header_idx + 1..]
        .iter()
        .take_while(|line| !line.trim().starts_with('━'))
        .copied()
        .collect();

    match kind {
        ClaudeHeader::SingleQuestion => {
            // Without the tab strip, only the key hints below set the dialog
            // apart from other `☐` or `Ask ·` lines.
            if !body.iter().any(|line| is_footer(line)) {
                return None;
            }
            parse_page(&body, Some(0))
        }
        ClaudeHeader::LegacyTabs => {
            if body.iter().any(|line| line.trim() == "Review your answers") {
                return Some(QuestionScreen::Review {
                    answers: parse_review_answers(&body),
                });
            }
            let page_index = screen_content
                .lines()
                .nth(header_idx)
                .and_then(highlighted_tab);
            parse_page(&body, page_index)
        }
        ClaudeHeader::AskTabs => {
            if !body.iter().any(|line| is_footer(line)) {
                return None;
            }
            if body.iter().any(|line| line.trim() == "Review your answers")
                || is_submit_review_body(&body)
            {
                return Some(QuestionScreen::Review {
                    answers: parse_review_answers(&body),
                });
            }
            let page_index = screen_content
                .lines()
                .nth(header_idx)
                .and_then(highlighted_tab_ask);
            parse_page(&body, page_index)
        }
    }
}

/// A dialog taller than the screen pushes its header off the top, and
/// sometimes the question with it. What is left still ends the way only
/// this dialog does, so read the rows that remain:
///
/// ```text
///   3. [ ] Olives
///   4. [ ] Type something
///      Next
/// ──────────────────────────────
///   5. Chat about this
///
/// Enter to select · Tab/Arrow keys to navigate · Esc to cancel
/// ```
///
/// The review page ends in its own two rows instead. With no tab strip
/// there is no page number: the caller matches the question by its text
/// or its rows.
fn parse_without_header(lines: &[&str]) -> Option<QuestionScreen> {
    let shown: Vec<usize> = (0..lines.len())
        .filter(|&i| !lines[i].trim().is_empty())
        .collect();
    // A divider above the rows would be the top of a dialog that fits,
    // and that one has a header.
    let cut_off_above = |end: usize| !lines[..end].iter().any(|line| is_divider(line));
    let text = |i: usize| lines[i].trim().trim_start_matches('❯').trim();

    match shown.as_slice() {
        [.., divider, chat, footer]
            if is_footer(lines[*footer])
                && text(*chat).ends_with(". Chat about this")
                && is_divider(lines[*divider])
                && cut_off_above(*divider) =>
        {
            // A lone chip left at the top is the one-question dialog's
            // header, whose divider scrolled off.
            let is_chip = |line: &str| line.trim().starts_with(['☐', '☒']);
            match shown.first() {
                Some(&chip) if is_chip(lines[chip]) => {
                    parse_page(&lines[chip + 1..*divider], Some(0))
                }
                _ => parse_page(&lines[..*divider], None),
            }
        }
        [.., ask, submit, cancel]
            if text(*ask) == "Ready to submit your answers?"
                && text(*submit) == "1. Submit answers"
                && text(*cancel) == "2. Cancel"
                && cut_off_above(*ask) =>
        {
            Some(QuestionScreen::Review {
                answers: parse_review_answers(&lines[..*ask]),
            })
        }
        [.., footer] if is_new_claude_footer(lines[*footer]) && cut_off_above(*footer) => {
            let body = &lines[..*footer];
            if is_submit_review_body(body) {
                return Some(QuestionScreen::Review {
                    answers: parse_review_answers(body),
                });
            }
            match shown.first() {
                Some(&chip) if is_new_single_question_chip(lines[chip]) => {
                    parse_page(&lines[chip + 1..*footer], Some(0))
                }
                _ => parse_page(body, None),
            }
        }
        _ => None,
    }
}

/// Which tab Claude Code v2.1.353+'s `Ask  <Tab1>   <Tab2>   Submit` strip
/// highlights via reverse video (`ESC[7m`) or background color.
/// Expands cursor-forward (`ESC[nC`) as unstyled gap spaces because `vt100`
/// emits `ESC[2C` for blank gap cells even before resetting reverse video.
fn highlighted_tab_ask(raw_line: &str) -> Option<usize> {
    static CSI: OnceLock<Regex> = OnceLock::new();
    let csi = CSI.get_or_init(|| Regex::new(r"\x1b\[([0-9;:?]*)([A-Za-z])").unwrap());
    let (mut background, mut reverse) = (false, false);
    let mut cells: Vec<(char, bool)> = Vec::new();
    let mut start = 0;
    for caps in csi.captures_iter(raw_line) {
        let sequence = caps.get(0)?;
        let lit = background || reverse;
        cells.extend(raw_line[start..sequence.start()].chars().map(|c| (c, lit)));
        start = sequence.end();
        match &caps[2] {
            "m" => apply_sgr(&caps[1], &mut background, &mut reverse),
            "C" => {
                let n: usize = caps[1].parse().unwrap_or(1);
                cells.extend(std::iter::repeat_n((' ', false), n));
            }
            _ => {}
        }
    }
    let lit = background || reverse;
    cells.extend(raw_line[start..].chars().map(|c| (c, lit)));

    let first_non_space = cells.iter().position(|(c, _)| !c.is_whitespace())?;
    let rest = &cells[first_non_space..];
    if rest.len() < 4
        || rest[0].0 != 'A'
        || rest[1].0 != 's'
        || rest[2].0 != 'k'
        || !rest[3].0.is_whitespace()
    {
        return None;
    }
    let mut rest = &rest[3..];
    while let Some((c, _)) = rest.first() {
        if c.is_whitespace() {
            rest = &rest[1..];
        } else {
            break;
        }
    }

    let mut tabs: Vec<bool> = Vec::new();
    let mut cur_has_text = false;
    let mut cur_lit = false;
    let mut spaces = 0usize;
    for &(ch, cell_lit) in rest {
        if ch.is_whitespace() {
            spaces += 1;
        } else {
            if spaces >= 2 && cur_has_text {
                tabs.push(cur_lit);
                cur_lit = false;
            }
            spaces = 0;
            cur_has_text = true;
            cur_lit |= cell_lit;
        }
    }
    if cur_has_text {
        tabs.push(cur_lit);
    }

    let mut lit_iter = tabs.iter().enumerate().filter(|(_, lit)| **lit);
    let (index, _) = lit_iter.next()?;
    lit_iter.next().is_none().then_some(index)
}

/// Which tab the strip highlights. Claude draws the current tab on a
/// background color: `←  ☒ Crust ESC[48;2;177;185;249m ☐ Sauce ESC[49m ☐ Size  ✔ Submit  →`.
/// Returns how many tabs come before it, so Submit reads as one past the
/// last question. `None` unless exactly one tab stands out, as when a
/// theme colors every tab or the screen has no colors.
fn highlighted_tab(raw_line: &str) -> Option<usize> {
    static CSI: OnceLock<Regex> = OnceLock::new();
    let csi = CSI.get_or_init(|| Regex::new(r"\x1b\[([0-9;:?]*)([A-Za-z])").unwrap());
    let (mut background, mut reverse) = (false, false);
    let mut tabs: Vec<bool> = Vec::new();
    let mut note_tabs = |text: &str, lit: bool| {
        let marks = text.chars().filter(|c| matches!(c, '☐' | '☒' | '✔'));
        tabs.extend(marks.map(|_| lit));
    };
    let mut start = 0;
    for caps in csi.captures_iter(raw_line) {
        let sequence = caps.get(0)?;
        note_tabs(&raw_line[start..sequence.start()], background || reverse);
        start = sequence.end();
        if &caps[2] == "m" {
            apply_sgr(&caps[1], &mut background, &mut reverse);
        }
    }
    note_tabs(&raw_line[start..], background || reverse);

    let mut lit = tabs.iter().enumerate().filter(|(_, lit)| **lit);
    let (index, _) = lit.next()?;
    lit.next().is_none().then_some(index)
}

/// Track whether an SGR sequence leaves a background color or reverse
/// video on.
fn apply_sgr(params: &str, background: &mut bool, reverse: &mut bool) {
    let mut params = params.split(';');
    while let Some(param) = params.next() {
        let code: u16 = param.split(':').next().unwrap_or("").parse().unwrap_or(0);
        match code {
            0 => (*background, *reverse) = (false, false),
            7 => *reverse = true,
            27 => *reverse = false,
            40..=47 | 100..=107 => *background = true,
            49 => *background = false,
            38 | 48 | 58 => {
                *background |= code == 48;
                // Skip the color's own arguments, `5;n` or `2;r;g;b`,
                // unless they came joined by colons.
                if !param.contains(':') {
                    match params.next() {
                        Some("5") => {
                            params.next();
                        }
                        Some("2") => {
                            params.nth(2);
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
}

/// A question line without the dim `│` Claude draws before each line of a
/// long question.
fn question_line(trimmed: &str) -> &str {
    trimmed.strip_prefix('│').map_or(trimmed, str::trim_start)
}

/// Read the review page: either legacy `● question` / `→ answer` lines,
/// or Claude Code v2.1.353+'s `<Header>:  <Answer>` summary lines.
fn parse_review_answers(body: &[&str]) -> Vec<ReviewAnswer> {
    let mut answers: Vec<ReviewAnswer> = Vec::new();
    let has_bullets = body
        .iter()
        .any(|line| question_line(line.trim()).starts_with('●'));
    if has_bullets {
        // A wrapped line continues whichever half of the entry came last.
        let mut wrapping_answer = false;

        for line in body {
            let trimmed = question_line(line.trim());
            if trimmed.is_empty() || trimmed == "Review your answers" {
                continue;
            }
            if trimmed.starts_with("Ready to submit") || row_regex().is_match(line) {
                break;
            }
            if let Some(rest) = trimmed.strip_prefix('●') {
                answers.push(ReviewAnswer {
                    question: rest.trim().to_string(),
                    answer: String::new(),
                });
                wrapping_answer = false;
            } else if let Some(rest) = trimmed.strip_prefix('→') {
                if let Some(entry) = answers.last_mut() {
                    entry.answer = rest.trim().to_string();
                    wrapping_answer = true;
                }
            } else if let Some(entry) = answers.last_mut() {
                let wrapped = if wrapping_answer {
                    &mut entry.answer
                } else {
                    &mut entry.question
                };
                wrapped.push(' ');
                wrapped.push_str(trimmed);
            }
        }
        return answers;
    }

    for line in body {
        if is_divider(line) || is_footer(line) || row_regex().is_match(line) {
            break;
        }
        let trimmed = question_line(line.trim());
        if trimmed.is_empty()
            || trimmed == "Review your answers"
            || trimmed.starts_with("Ready to submit")
        {
            continue;
        }
        if let Some((header, rest)) = trimmed.split_once(":  ") {
            answers.push(ReviewAnswer {
                question: header.trim().to_string(),
                answer: rest.trim().to_string(),
            });
        } else if let Some(header) = trimmed.strip_suffix(':') {
            answers.push(ReviewAnswer {
                question: header.trim().to_string(),
                answer: String::new(),
            });
        } else if let Some(entry) = answers.last_mut() {
            if !entry.answer.is_empty() {
                entry.answer.push(' ');
            }
            entry.answer.push_str(trimmed);
        }
    }
    answers
}

/// Strip a trailing checkmark (` ✔` or ` ✓`) Claude or opencode appends
/// to the chosen option on a single-select question page.
fn strip_trailing_check(s: &str) -> Option<&str> {
    let rest = s.strip_suffix(['✔', '✓'])?;
    if rest.is_empty() || !rest.ends_with(char::is_whitespace) {
        return None;
    }
    Some(rest.trim_end())
}

fn parse_page(body: &[&str], page_index: Option<usize>) -> Option<QuestionScreen> {
    // Preview pages put a bordered drawing beside the choices, with notes
    // below it. Only the left column belongs to the question's numbered rows.
    let has_preview = body.iter().any(|row| row.contains("n to add notes"));
    let preview_column = body.iter().enumerate().find_map(|(index, line)| {
        if !has_preview {
            return None;
        }
        if !row_regex().is_match(line) {
            return None;
        }
        let start = line.find('┌')?;
        Some((index, unicode_width::UnicodeWidthStr::width(&line[..start])))
    });
    let mut question_lines: Vec<&str> = Vec::new();
    let mut rows: Vec<ScreenRow> = Vec::new();
    let mut submit_row: Option<bool> = None;
    // Lines under the latest row: its description or its wrapped label.
    let mut below_row: Vec<&str> = Vec::new();

    for (index, &line) in body.iter().enumerate() {
        let line = if let Some((_, width)) = preview_column.filter(|(first, _)| index >= *first) {
            let mut used = 0;
            let end = line
                .char_indices()
                .find_map(|(byte, c)| {
                    used += unicode_width::UnicodeWidthChar::width(c).unwrap_or(0);
                    (used > width).then_some(byte)
                })
                .unwrap_or(line.len());
            &line[..end]
        } else {
            line
        };
        let trimmed = line.trim();
        // The rows end at the divider above "Chat about this" and the footer.
        if is_divider(line) || is_footer(line) {
            break;
        }
        if let Some(caps) = row_regex().captures(line) {
            let Ok(number) = caps[2].parse::<u32>() else {
                continue;
            };
            let raw_label = caps[4].trim();
            let (checked, label) = match caps.get(3) {
                Some(m) => (Some(m.as_str() != " "), raw_label.to_string()),
                None => match strip_trailing_check(raw_label) {
                    Some(clean) => (Some(true), clean.to_string()),
                    None => (None, raw_label.to_string()),
                },
            };
            rows.push(ScreenRow {
                number,
                checked,
                label,
                cursor: caps.get(1).is_some(),
            });
            below_row.clear();
            continue;
        }
        // The last row reads "Next" until the final question, then "Submit".
        let without_cursor = trimmed.trim_start_matches('❯').trim();
        if (without_cursor == "Submit" || without_cursor == "Next") && !rows.is_empty() {
            submit_row = Some(trimmed.starts_with('❯'));
            continue;
        }
        let question = question_line(trimmed);
        if rows.is_empty() && !question.is_empty() {
            question_lines.push(question);
        } else if !trimmed.is_empty() {
            below_row.push(trimmed);
        }
    }

    // The free-text row comes last and has no description, so lines under
    // it continue a typed answer too long for one line.
    let last = rows.last_mut()?;
    if preview_column.is_none() && !last.is_placeholder() {
        for line in below_row {
            last.label.push(' ');
            last.label.push_str(line);
        }
        if last.checked.is_none() {
            if let Some(clean) = strip_trailing_check(&last.label) {
                last.checked = Some(true);
                last.label = clean.to_string();
            }
        }
    }

    Some(QuestionScreen::Page {
        question: question_lines.join(" "),
        rows,
        submit_row,
        page_index,
    })
}

fn grok_option_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^([1-9a-fA-FzZ])\s+(\((?:○|●)\)|\[(?:[xX ])\])\s+(.*)$").unwrap()
    })
}

fn grok_footer_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\[(\d+)/\d+\]").unwrap())
}

fn card_text(line: &str) -> String {
    strip_ansi_codes(line)
        .trim()
        .trim_start_matches('┃')
        .trim()
        .to_string()
}

/// 0-based page from Grok's `[N/M] ↑/↓ navigate · ←/→ question` footer.
/// A single-question card has the same footer without `[N/M]`.
fn grok_footer_page(line: &str) -> Option<usize> {
    if !line.contains("navigate") {
        return None;
    }
    if let Some(caps) = grok_footer_regex().captures(line) {
        let n: usize = caps[1].parse().ok()?;
        return (n >= 1).then_some(n - 1);
    }
    Some(0)
}

fn grok_key_number(key: &str) -> Option<u32> {
    key.chars().next().and_then(|c| match c {
        '1'..='9' | 'a'..='f' | 'A'..='F' => c.to_digit(16),
        _ => None,
    })
}

fn grok_option_label(rest: &str) -> String {
    let rest = rest.trim();
    if let Some(custom) = rest.strip_prefix('❯') {
        return custom.trim().to_string();
    }
    match rest.split_once("  ") {
        Some((label, _)) => label.trim().to_string(),
        None => rest.to_string(),
    }
}

fn parse_grok_option(text: &str, cursor: bool) -> Option<ScreenRow> {
    let caps = grok_option_regex().captures(text)?;
    let key = &caps[1];
    let mark = &caps[2];
    let checked = match mark {
        "(●)" | "[x]" | "[X]" => Some(true),
        "(○)" | "[ ]" => Some(false),
        _ => None,
    };
    Some(ScreenRow {
        number: grok_key_number(key).unwrap_or(0),
        checked,
        label: grok_option_label(&caps[3]),
        cursor,
    })
}

fn is_grok_card_noise(text: &str) -> bool {
    text.starts_with('◆')
        || text.starts_with("Tab:")
        || text.starts_with("Waiting on answers")
        || text.starts_with("Shift+x")
        || text.starts_with("Esc:")
}

/// Grok's question card: radio `(○)`/`(●)`, checkboxes `[ ]`/`[x]`,
/// free-text `z`, and a `[N/M]` page footer.
fn parse_grok(screen_content: &str) -> Option<QuestionScreen> {
    let lines: Vec<&str> = screen_content.lines().collect();
    let texts: Vec<String> = lines.iter().copied().map(card_text).collect();

    let (footer_idx, page_index) = texts
        .iter()
        .enumerate()
        .rev()
        .find_map(|(i, text)| grok_footer_page(text).map(|page| (i, page)))?;

    let mut rows = Vec::new();
    let mut row_bgs: Vec<Option<String>> = Vec::new();
    let mut idx = 0;
    for i in (0..footer_idx).rev() {
        idx = i;
        let text = &texts[i];
        if text.is_empty() {
            if !rows.is_empty() {
                break;
            }
            continue;
        }
        if let Some(row) = parse_grok_option(text, lines[i].contains("\x1b[7m")) {
            let token = text.split_whitespace().next().unwrap_or("");
            row_bgs.push(row_highlight_bg(lines[i], token));
            rows.push(row);
            continue;
        }
        if !rows.is_empty() {
            break;
        }
    }
    rows.reverse();
    row_bgs.reverse();
    if rows.is_empty() {
        return None;
    }
    if !rows.iter().any(|r| r.cursor) {
        if let Some(unique) = unique_bg_index(&row_bgs) {
            rows[unique].cursor = true;
        }
    }

    let mut question_parts = Vec::new();
    for i in (0..=idx).rev() {
        let text = &texts[i];
        if text.is_empty() {
            if !question_parts.is_empty() {
                break;
            }
            continue;
        }
        if parse_grok_option(text, false).is_some()
            || grok_footer_page(text).is_some()
            || is_grok_card_noise(text)
        {
            break;
        }
        question_parts.push(text.as_str());
    }
    question_parts.reverse();

    // `z` parses as number 0. Give it the next row number, and treat a
    // filled free-text row as the cursor: Grok uses reverse-video only
    // while walking options, not while typing.
    let has_cursor = rows.iter().any(|r| r.cursor);
    let mut next = rows.iter().map(|r| r.number).max().unwrap_or(0);
    for row in &mut rows {
        if row.number != 0 {
            continue;
        }
        if !has_cursor && row.checked == Some(true) && !row.is_placeholder() {
            row.cursor = true;
        }
        next += 1;
        row.number = next;
    }

    Some(QuestionScreen::Page {
        question: question_parts.join(" "),
        rows,
        submit_row: None,
        page_index: Some(page_index),
    })
}

/// Extract the active SGR background color string (`48;2;...`, `48;5;...`,
/// `40`..`47`, `100`..`107`, or `None`) at the first occurrence of `token`
/// after an optional `┃` border on `raw_line`.
fn row_highlight_bg(raw_line: &str, token: &str) -> Option<String> {
    if token.is_empty() {
        return None;
    }
    let bgs = token_backgrounds(raw_line, true);
    bgs.into_iter()
        .find(|(word, _)| word == token || word.starts_with(token))
        .and_then(|(_, bg)| bg)
}

/// Walk `raw_line` tracking the active SGR background color, returning
/// `(visible_word, bg)` for each whitespace-delimited token (after `┃` when
/// `after_bar` is true).
fn token_backgrounds(raw_line: &str, after_bar: bool) -> Vec<(String, Option<String>)> {
    static CSI: OnceLock<Regex> = OnceLock::new();
    let csi = CSI.get_or_init(|| Regex::new(r"\x1b\[([0-9;:?]*)([A-Za-z])").unwrap());
    let mut bg: Option<String> = None;
    let mut seen_bar = !after_bar;
    let mut out = Vec::new();
    let mut cur_word = String::new();
    let mut cur_bg: Option<String> = None;

    let mut push_chunk = |text: &str, current_bg: &Option<String>| {
        for ch in text.chars() {
            if !seen_bar {
                if ch == '┃' {
                    seen_bar = true;
                }
                continue;
            }
            if ch.is_whitespace() {
                if !cur_word.is_empty() {
                    out.push((std::mem::take(&mut cur_word), cur_bg.take()));
                }
            } else {
                if cur_word.is_empty() {
                    cur_bg = current_bg.clone();
                }
                cur_word.push(ch);
            }
        }
    };

    let mut start = 0;
    for caps in csi.captures_iter(raw_line) {
        let m = caps.get(0).unwrap();
        push_chunk(&raw_line[start..m.start()], &bg);
        start = m.end();
        if &caps[2] == "m" {
            update_bg_sgr(&caps[1], &mut bg);
        }
    }
    push_chunk(&raw_line[start..], &bg);
    if !cur_word.is_empty() {
        out.push((cur_word, cur_bg));
    }
    out
}

fn update_bg_sgr(params: &str, bg: &mut Option<String>) {
    let mut parts = params.split(';');
    while let Some(param) = parts.next() {
        let code: u16 = param.split(':').next().unwrap_or("").parse().unwrap_or(0);
        match code {
            0 | 49 => *bg = None,
            40..=47 | 100..=107 => *bg = Some(code.to_string()),
            38 | 58 => {
                if !param.contains(':') {
                    match parts.next() {
                        Some("5") => {
                            parts.next();
                        }
                        Some("2") => {
                            parts.nth(2);
                        }
                        _ => {}
                    }
                }
            }
            48 => {
                if param.contains(':') {
                    *bg = Some(param.to_string());
                } else {
                    match parts.next() {
                        Some("5") => {
                            if let Some(n) = parts.next() {
                                *bg = Some(format!("48;5;{n}"));
                            }
                        }
                        Some("2") => {
                            if let (Some(r), Some(g), Some(b)) =
                                (parts.next(), parts.next(), parts.next())
                            {
                                *bg = Some(format!("48;2;{r};{g};{b}"));
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
}

/// Split a tab strip line after `┃` into tab entries separated by 2+ spaces,
/// recording the SGR background color active at each tab's first visible char.
fn tab_backgrounds(raw_line: &str) -> Vec<(String, Option<String>)> {
    static CSI: OnceLock<Regex> = OnceLock::new();
    let csi = CSI.get_or_init(|| Regex::new(r"\x1b\[([0-9;:?]*)([A-Za-z])").unwrap());
    let mut bg: Option<String> = None;
    let mut seen_bar = false;
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut cur_bg: Option<String> = None;
    let mut spaces = 0usize;

    let mut push_chunk = |text: &str, current_bg: &Option<String>| {
        for ch in text.chars() {
            if !seen_bar {
                if ch == '┃' {
                    seen_bar = true;
                }
                continue;
            }
            if ch.is_whitespace() {
                if !cur.is_empty() {
                    spaces += 1;
                    if spaces >= 2 {
                        out.push((std::mem::take(&mut cur), cur_bg.take()));
                        spaces = 0;
                    }
                }
            } else {
                if cur.is_empty() {
                    cur_bg = current_bg.clone();
                } else if spaces == 1 {
                    cur.push(' ');
                }
                spaces = 0;
                cur.push(ch);
            }
        }
    };

    let mut start = 0;
    for caps in csi.captures_iter(raw_line) {
        let m = caps.get(0).unwrap();
        push_chunk(&raw_line[start..m.start()], &bg);
        start = m.end();
        if &caps[2] == "m" {
            update_bg_sgr(&caps[1], &mut bg);
        }
    }
    push_chunk(&raw_line[start..], &bg);
    if !cur.is_empty() {
        out.push((cur, cur_bg));
    }
    out
}
/// If exactly one entry has a background color distinct from all other entries,
/// return its index.
fn unique_bg_index(bgs: &[Option<String>]) -> Option<usize> {
    if bgs.len() < 2 {
        return None;
    }
    let mut unique = bgs
        .iter()
        .enumerate()
        .filter(|(i, bg)| bg.is_some() && bgs.iter().enumerate().all(|(j, other)| *i == j || other != *bg));
    let (idx, _) = unique.next()?;
    unique.next().is_none().then_some(idx)
}

fn is_opencode_footer(text: &str) -> bool {
    text.ends_with("esc dismiss")
        && (text.contains("enter confirm")
            || text.contains("enter toggle")
            || text.contains("enter submit"))
}

/// Parse opencode's native `question` card:
///
/// ```text
///   ┃   Crust   Toppings   Size   Confirm
///   ┃
///   ┃  Which crust?
///   ┃
///   ┃  1. Thin
///   ┃     Thin crust
///   ┃  2. Thick ✓
///   ┃     Thick crust
///   ┃  4. Type your own answer
///   ┃
///   ┃  ⇆ tab  ↑↓ select  enter confirm  esc dismiss
/// ```
fn parse_opencode(screen_content: &str) -> Option<QuestionScreen> {
    let lines: Vec<&str> = screen_content.lines().collect();
    let texts: Vec<String> = lines.iter().copied().map(card_text).collect();

    let footer_idx = texts
        .iter()
        .enumerate()
        .rev()
        .find_map(|(i, text)| {
            (lines[i].contains('┃') && is_opencode_footer(text)).then_some(i)
        })?;
    // Ignore stale cards in scrollback: at most one status/chrome line follows.
    if texts[footer_idx + 1..]
        .iter()
        .filter(|t| !t.is_empty())
        .count()
        > 1
    {
        return None;
    }

    // Walk up while lines stay inside the `┃` card.
    let mut start_idx = footer_idx;
    while start_idx > 0 && lines[start_idx - 1].contains('┃') {
        start_idx -= 1;
    }
    let card_lines = &lines[start_idx..footer_idx];
    let card_texts = &texts[start_idx..footer_idx];

    if card_texts.iter().any(|t| t == "Review") && texts[footer_idx].contains("enter submit") {
        let review_idx = card_texts.iter().position(|t| t == "Review")?;
        let answers = card_texts[review_idx + 1..]
            .iter()
            .filter_map(|line| {
                let (q, a) = line.split_once(": ")?;
                Some(ReviewAnswer {
                    question: q.trim().to_string(),
                    answer: a.trim().to_string(),
                })
            })
            .collect();
        return Some(QuestionScreen::Review { answers });
    }

    // Parse numbered rows (`1. Thin`, `2. Thick ✓`, `1. [✓] Cheese`) and keep
    // the raw line for cursor-highlight detection plus any line immediately below
    // the free-text row (which holds a saved or in-progress custom answer).
    let mut rows: Vec<ScreenRow> = Vec::new();
    let mut row_bgs: Vec<Option<String>> = Vec::new();
    let mut first_row_idx: Option<usize> = None;
    let mut below_last_row: Vec<&str> = Vec::new();

    for (i, text) in card_texts.iter().enumerate() {
        if let Some(caps) = row_regex().captures(text) {
            if let Ok(number) = caps[2].parse::<u32>() {
                if first_row_idx.is_none() {
                    first_row_idx = Some(i);
                }
                let raw_label = caps[4].trim();
                let (checked, label) = match caps.get(3) {
                    Some(m) => (Some(m.as_str() != " "), raw_label.to_string()),
                    None => match strip_trailing_check(raw_label) {
                        Some(clean) => (Some(true), clean.to_string()),
                        None => (None, raw_label.to_string()),
                    },
                };
                let token = format!("{number}.");
                row_bgs.push(row_highlight_bg(card_lines[i], &token));
                rows.push(ScreenRow {
                    number,
                    checked,
                    label,
                    cursor: false,
                });
                below_last_row.clear();
                continue;
            }
        }
        if !rows.is_empty() && !text.is_empty() {
            below_last_row.push(text.as_str());
        }
    }
    let first_row_idx = first_row_idx?;
    if rows.is_empty() {
        return None;
    }
    if let Some(unique) = unique_bg_index(&row_bgs) {
        rows[unique].cursor = true;
    }

    // When opencode holds a saved custom answer, the last row reads
    // `4. Type your own answer ✓` and the line beneath it holds the typed text.
    if let Some(last) = rows.last_mut() {
        if last.is_placeholder() && !below_last_row.is_empty() {
            let typed = below_last_row.join(" ");
            if !typed.eq_ignore_ascii_case("Type your own answer") {
                last.label = typed;
            }
        }
    }

    // Check for a tab strip above the question (e.g. `Crust   Toppings   Size   Confirm`).
    let mut page_index = None;
    let mut q_start = 0;
    if let Some(first_non_empty) = card_texts[..first_row_idx]
        .iter()
        .position(|t| !t.is_empty())
    {
        let tabs = tab_backgrounds(card_lines[first_non_empty]);
        let tab_bgs: Vec<Option<String>> = tabs.iter().map(|(_, bg)| bg.clone()).collect();
        if let Some(active_tab) = unique_bg_index(&tab_bgs) {
            page_index = Some(active_tab);
            q_start = first_non_empty + 1;
        } else if card_texts[first_non_empty].ends_with("Confirm")
            && card_texts[first_non_empty + 1..first_row_idx]
                .iter()
                .any(|t| !t.is_empty())
        {
            q_start = first_non_empty + 1;
        }
    }

    let question = card_texts[q_start..first_row_idx]
        .iter()
        .filter(|t| !t.is_empty())
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(" ");
    let question = question
        .strip_suffix(" (select all that apply)")
        .unwrap_or(&question)
        .to_string();

    Some(QuestionScreen::Page {
        question,
        rows,
        submit_row: None,
        page_index,
    })
}

/// Whether Grok's question card currently has the `z` custom-answer text
/// input open for editing (`Enter:submit  │  Esc:back` below the card).
pub fn grok_question_editing(screen_content: &str) -> bool {
    let stripped = strip_ansi_codes(screen_content);
    stripped
        .lines()
        .rev()
        .filter(|l| !l.trim().is_empty())
        .take(5)
        .any(|l| l.contains("Esc:back"))
}

/// Whether opencode's custom-answer text editor is currently open under the
/// `"Type your own answer"` row.
pub fn opencode_question_write_in(screen_content: &str) -> bool {
    let lines: Vec<&str> = screen_content.lines().collect();
    let texts: Vec<String> = lines.iter().copied().map(card_text).collect();
    let Some(footer_idx) = texts
        .iter()
        .enumerate()
        .rev()
        .find_map(|(i, text)| (lines[i].contains('┃') && is_opencode_footer(text)).then_some(i))
    else {
        return false;
    };
    let mut start_idx = footer_idx;
    while start_idx > 0 && lines[start_idx - 1].contains('┃') {
        start_idx -= 1;
    }
    let card_lines = &lines[start_idx..footer_idx];
    let card_texts = &texts[start_idx..footer_idx];
    let Some(type_idx) = card_texts
        .iter()
        .rposition(|t| t.contains("Type your own answer"))
    else {
        return false;
    };
    let Some((rel_idx, line)) = card_texts[type_idx + 1..]
        .iter()
        .enumerate()
        .find(|(_, t)| !t.is_empty())
    else {
        return false;
    };
    if line == "Type your own answer" {
        return true;
    }
    // When re-editing a saved custom answer, opencode renders the input in
    // bright foreground instead of the muted description gray (`38;2;128;128;128`).
    let raw_input = card_lines[type_idx + 1 + rel_idx];
    raw_input.contains("\x1b[38;2;238;238;238m")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mirrors_antigravity_checkbox_cursor_and_write_in() {
        let screen = "Question 2/2: Which fruits?\n  1. [ ] pear\n> 2. [x] lime\n  3. Write-in...\n↑/↓ Navigate · space Toggle · enter Submit · esc Skip\nesc to cancel";
        let Some(QuestionScreen::Page {
            rows, page_index, ..
        }) = QuestionScreen::parse(screen)
        else {
            panic!("expected question")
        };
        assert_eq!(page_index, Some(1));
        assert_eq!(rows[1].checked, Some(true));
        assert!(rows[1].cursor && rows[2].is_placeholder());
        assert!(QuestionScreen::parse(&format!("{screen}\nYou chose lime.\n> ")).is_none());
    }

    #[test]
    fn follows_preview_then_long_second_and_plain_third_pages() {
        for (screen, expected_question, expected_options) in [
            (include_str!("testdata/claude_preview_page.txt"), "How should the 'Choose music' library browser be organized?", vec!["Tabs + action buttons", "Pick, then choose mode"]),
            (include_str!("testdata/claude_second_page.txt"), "When the music selection runs out (end of the album, playlist or artist), what should happen?", vec!["Repeat the selection", "Stop", "Keep going library-wide", "Type something."]),
            (include_str!("testdata/claude_third_page.txt"), "When you start Listen on a story, should music start by itself?", vec!["No, I'll tap play", "Optional setting, off", "Always resume if it was on", "Type something."]),
        ] {
            let QuestionScreen::Page { question, rows, .. } = QuestionScreen::parse(screen).unwrap() else { panic!("expected page"); };
            assert_eq!(question, expected_question);
            assert_eq!(rows.iter().map(|r| r.label.as_str()).collect::<Vec<_>>(), expected_options);
            assert!(rows[0].cursor);
        }
    }

    const MULTI_PAGE: &str = "\
❯ Use the AskUserQuestion tool right now.
────────────────────────────────────────
←  ☒ Toppings  ✔ Submit  →
Which toppings do you want on the pizza?
  1. [✔] Cheese
  Classic mozzarella
  2. [ ] Pepperoni
  Spicy slices
  3. [✔] Mushrooms
  Fresh button mushrooms
  4. [ ] Olives
  Black olives
❯ 5. [✔] extra garlic
     Submit
────────────────────────────────────────
  6. Chat about this
Enter to select · ↑/↓ to navigate · ctrl+g to edit in VS Code · Esc to cancel
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
 Streaming 53730e0c » ? « Ask │ e2e ✓ Clean
";

    const SINGLE_PAGE: &str = "\
←  ☐ Crust  ☐ Toppings  ✔ Submit  →
Which crust?
❯ 1. Thin
     Crispy
  2. Thick
     Doughy
  3. Stuffed
     Cheese inside
  4. Type something.
────────────────────────────────────────
  5. Chat about this
Enter to select · Tab/Arrow keys to navigate · Esc to cancel
";

    const REVIEW_PAGE: &str = "\
←  ☒ Crust  ☒ Toppings  ✔ Submit  →
Review your answers
 ● Which crust?
   → Thick
 ● The dormant skip trims ~10%, so credits still run out around Sep 16. How do you want to get to
the Sep 30 renewal?
   → Give individual users a budget so that it lasts to the end of the month
Ready to submit your answers?
❯ 1. Submit answers
  2. Cancel
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
";

    #[test]
    fn parses_multi_select_page() {
        let screen = QuestionScreen::parse(MULTI_PAGE).expect("dialog");
        let QuestionScreen::Page {
            question,
            rows,
            submit_row,
            page_index,
        } = screen
        else {
            panic!("expected a page");
        };
        assert_eq!(page_index, None);
        assert_eq!(question, "Which toppings do you want on the pizza?");
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[0].checked, Some(true));
        assert_eq!(rows[1].checked, Some(false));
        assert_eq!(rows[2].label, "Mushrooms");
        assert!(rows[4].cursor);
        assert_eq!(rows[4].label, "extra garlic");
        assert!(!rows[4].is_placeholder());
        assert_eq!(submit_row, Some(false));
        assert!(rows[..4].iter().all(|r| !r.cursor));
    }

    #[test]
    fn parses_cursor_on_submit_row() {
        let screen = MULTI_PAGE
            .replace("❯ 5. [✔] extra garlic", "  5. [ ] Type something")
            .replace("     Submit", "❯    Submit");
        let QuestionScreen::Page {
            rows,
            submit_row,
            page_index,
            ..
        } = QuestionScreen::parse(&screen).expect("dialog")
        else {
            panic!("expected a page");
        };
        assert_eq!(submit_row, Some(true));
        assert_eq!(page_index, None);
        assert!(rows.iter().all(|r| !r.cursor));
        assert!(rows[4].is_placeholder());
        assert_eq!(rows[4].checked, Some(false));
    }

    #[test]
    fn parses_next_row_before_the_last_question() {
        let screen = MULTI_PAGE
            .replace("☒ Toppings  ✔ Submit", "☐ Toppings  ☐ Crust  ✔ Submit")
            .replace("     Submit", "❯    Next")
            .replace("❯ 5. [✔] extra garlic", "  5. [ ] Type something");
        let QuestionScreen::Page { submit_row, .. } =
            QuestionScreen::parse(&screen).expect("dialog")
        else {
            panic!("expected a page");
        };
        assert_eq!(submit_row, Some(true));
    }

    #[test]
    fn parses_single_select_page() {
        let QuestionScreen::Page {
            question,
            rows,
            submit_row,
            page_index,
        } = QuestionScreen::parse(SINGLE_PAGE).expect("dialog")
        else {
            panic!("expected a page");
        };
        assert_eq!(page_index, None);
        assert_eq!(question, "Which crust?");
        assert_eq!(rows.len(), 4);
        assert!(rows.iter().all(|r| r.checked.is_none()));
        assert!(rows[0].cursor);
        assert_eq!(rows[3].label, "Type something.");
        assert!(rows[3].is_placeholder());
        assert_eq!(submit_row, None);
    }

    /// Real screens of a one-question dialog (Claude Code 2.1.301), with
    /// the terminal's escape codes, after Down moved the cursor.
    const ONE_QUESTION_ON_THIN: &str = include_str!("testdata/one_question_cursor_on_thin.txt");
    const ONE_QUESTION_ON_THICK: &str = include_str!("testdata/one_question_cursor_on_thick.txt");
    const ONE_QUESTION_ON_TYPE_SOMETHING: &str =
        include_str!("testdata/one_question_cursor_on_type_something.txt");

    #[test]
    fn follows_the_cursor_on_a_one_question_dialog() {
        for (screen, cursor_index) in [
            (ONE_QUESTION_ON_THIN, 0),
            (ONE_QUESTION_ON_THICK, 1),
            (ONE_QUESTION_ON_TYPE_SOMETHING, 3),
        ] {
            let Some(QuestionScreen::Page {
                question,
                rows,
                submit_row,
                page_index,
            }) = QuestionScreen::parse(screen)
            else {
                panic!(
                    "expected a page with the cursor on row {}",
                    cursor_index + 1
                );
            };
            assert_eq!(question, "Which crust?");
            assert_eq!(page_index, Some(0), "one question is always page 0");
            assert_eq!(submit_row, None);
            let labels: Vec<&str> = rows.iter().map(|r| r.label.as_str()).collect();
            assert_eq!(labels, ["Thin", "Thick", "Stuffed", "Type something."]);
            assert!(rows.iter().all(|r| r.checked.is_none()));
            assert!(rows[3].is_placeholder());
            let cursors: Vec<usize> = (0..rows.len()).filter(|&i| rows[i].cursor).collect();
            assert_eq!(cursors, [cursor_index]);
        }
    }

    /// Real screens (Claude Code 2.1.314): Claude draws a dim `│` before
    /// each line of a question longer than about 80 characters.
    const LONG_QUESTION: &str = include_str!("testdata/long_question_bar.txt");
    const LONG_QUESTION_NARROW_TYPED: &str =
        include_str!("testdata/long_question_bar_narrow_typed.txt");
    const REVIEW_LONG_QUESTIONS: &str = include_str!("testdata/review_long_questions.txt");
    const TOPPINGS: &str = "Which toppings should go on the large pizza for Friday's team lunch, \
        keeping in mind that two people are vegetarian? (pick all that apply)";

    #[test]
    fn reads_long_questions_without_their_bar() {
        for screen in [LONG_QUESTION, LONG_QUESTION_NARROW_TYPED] {
            let Some(QuestionScreen::Page {
                question,
                rows,
                page_index,
                ..
            }) = QuestionScreen::parse(screen)
            else {
                panic!("expected a page");
            };
            assert_eq!(question, TOPPINGS);
            assert_eq!(page_index, Some(1), "the strip highlights Toppings");
            assert_eq!(rows.len(), 5);
        }
    }

    #[test]
    fn joins_a_typed_answer_that_wraps() {
        let Some(QuestionScreen::Page {
            rows, submit_row, ..
        }) = QuestionScreen::parse(LONG_QUESTION_NARROW_TYPED)
        else {
            panic!("expected a page");
        };
        let checked: Vec<u32> = rows
            .iter()
            .filter(|r| r.checked == Some(true))
            .map(|r| r.number)
            .collect();
        assert_eq!(checked, [1, 3, 5]);
        assert!(rows[4].cursor);
        assert_eq!(
            rows[4].label,
            "basil leaves added after the bake and a drizzle of hot honey on the pepperoni half only"
        );
        // A wrapped option label stays out of its row; only the typed row grows.
        assert_eq!(
            rows[2].label,
            "Roasted red peppers and caramelized onions on half"
        );
        assert_eq!(submit_row, Some(false));
    }

    #[test]
    fn reads_review_answers_without_their_bar() {
        let Some(QuestionScreen::Review { answers }) = QuestionScreen::parse(REVIEW_LONG_QUESTIONS)
        else {
            panic!("expected the review page");
        };
        let questions: Vec<&str> = answers.iter().map(|a| a.question.as_str()).collect();
        assert_eq!(questions[0], "Which crust?");
        assert_eq!(questions[1], TOPPINGS);
        assert!(questions[2].starts_with("The oven at the office runs hot"));
        assert!(questions[2].ends_with("given that the meeting might start ten minutes late?"));
        assert_eq!(questions[3], "Which sides?");
        assert_eq!(answers[3].answer, "Garlic knots, Caesar salad");
    }

    #[test]
    fn finds_the_highlighted_tab() {
        let strip = |crust: &str, sauce: &str, submit: &str| {
            format!("←  {crust} ☒ Crust \x1b[m {sauce} ☐ Sauce \x1b[m {submit} ✔ Submit \x1b[m →")
        };
        let truecolor = "\x1b[38;2;0;0;0;48;2;177;185;249m";
        assert_eq!(highlighted_tab(&strip("", truecolor, "")), Some(1));
        assert_eq!(
            highlighted_tab(&strip("\x1b[38;5;16;48;5;153m", "", "")),
            Some(0)
        );
        assert_eq!(
            highlighted_tab(&strip("", "", "\x1b[7m")),
            Some(2),
            "Submit"
        );
        assert_eq!(
            highlighted_tab(&strip("", "\x1b[48:2::177:185:249m", "")),
            Some(1)
        );
        // A foreground color alone, or every tab colored, names no tab.
        assert_eq!(highlighted_tab(&strip("", "\x1b[38;5;153m", "")), None);
        assert_eq!(
            highlighted_tab(&strip("\x1b[44m", "\x1b[44m", "\x1b[44m")),
            None
        );
        assert_eq!(highlighted_tab("←  ☒ Crust  ☐ Sauce  ✔ Submit  →"), None);
    }

    #[test]
    fn needs_the_key_hints_to_read_a_lone_header() {
        // A todo list draws `☐` lines too, and a permission menu numbers its rows.
        let todo = "\
────────────────────────────────────────
 ☐ Write the parser
  1. Yes
  2. No
";
        assert_eq!(QuestionScreen::parse(todo), None);
        let without_footer = ONE_QUESTION_ON_THICK.replace("Enter", "Press");
        assert_eq!(QuestionScreen::parse(&without_footer), None);
    }

    #[test]
    fn reads_a_one_question_dialog_whose_divider_scrolled_off() {
        let from_chip = &ONE_QUESTION_ON_THICK[ONE_QUESTION_ON_THICK.find('☐').unwrap()..];
        assert_eq!(
            QuestionScreen::parse(from_chip),
            QuestionScreen::parse(ONE_QUESTION_ON_THICK)
        );
    }

    #[test]
    fn reads_a_page_taller_than_the_screen() {
        // The tab strip scrolled off the top; the question is still there.
        let screen = include_str!("testdata/page_taller_than_screen.txt");
        let Some(QuestionScreen::Page {
            question,
            rows,
            submit_row,
            page_index,
        }) = QuestionScreen::parse(screen)
        else {
            panic!("expected a page");
        };
        assert_eq!(question, "Which toppings do you want on your pizza?");
        assert_eq!(page_index, None);
        assert_eq!(submit_row, Some(false));
        let ticked: Vec<u32> = rows
            .iter()
            .filter(|row| row.checked == Some(true))
            .map(|row| row.number)
            .collect();
        assert_eq!(ticked, [1, 2]);
        assert_eq!(rows.len(), 5);
        assert!(rows[0].cursor);

        // Cut off further, the question goes too and the first rows with it.
        let stripped = strip_ansi_codes(screen);
        let from_olives = stripped.find("3. [ ] Olives").unwrap();
        let Some(QuestionScreen::Page { rows, .. }) =
            QuestionScreen::parse(&format!("  {}", &stripped[from_olives..]))
        else {
            panic!("expected a page");
        };
        let numbers: Vec<u32> = rows.iter().map(|row| row.number).collect();
        assert_eq!(numbers, [3, 4, 5]);
    }

    #[test]
    fn reads_a_review_page_taller_than_the_screen() {
        let screen = "\
   → Thin
 ● What size pizza do you want?
   → Small

Ready to submit your answers?

❯ 1. Submit answers
  2. Cancel
";
        assert_eq!(
            QuestionScreen::parse(screen),
            Some(QuestionScreen::Review {
                answers: vec![ReviewAnswer {
                    question: "What size pizza do you want?".to_string(),
                    answer: "Small".to_string(),
                }]
            })
        );
    }

    #[test]
    fn needs_the_whole_ending_to_read_a_page_without_its_header() {
        // A permission menu numbers its rows and ends in key hints too.
        let permission = "\
 Do you want to proceed?
 ❯ 1. Yes
   2. No

 Esc to cancel · Tab to amend
";
        assert_eq!(QuestionScreen::parse(permission), None);
        // A dialog that fits has its header; without one this is something else.
        let fits = "\
──────────────────────────────
Which crust?

❯ 1. Thin
  2. Type something.
──────────────────────────────
  3. Chat about this

Enter to select · Tab/Arrow keys to navigate · Esc to cancel
";
        assert_eq!(QuestionScreen::parse(fits), None);
    }

    #[test]
    fn parses_review_page() {
        let QuestionScreen::Review { answers } =
            QuestionScreen::parse(REVIEW_PAGE).expect("dialog")
        else {
            panic!("expected the review page");
        };
        assert_eq!(answers.len(), 2);
        assert_eq!(answers[0].question, "Which crust?");
        assert_eq!(answers[0].answer, "Thick");
        assert!(answers[1].question.ends_with("get to the Sep 30 renewal?"));
        assert!(answers[1].answer.starts_with("Give individual users"));
    }

    #[test]
    fn ignores_screens_without_the_dialog() {
        assert_eq!(QuestionScreen::parse("❯ \n  ⏵⏵ auto mode on\n"), None);
        assert_eq!(
            QuestionScreen::parse("Do you want to proceed?\n❯ 1. Yes\n  2. No\n"),
            None
        );
    }

    #[test]
    fn uses_the_last_dialog_on_screen() {
        let screen = format!("{SINGLE_PAGE}\n⏺ User answered\n{MULTI_PAGE}");
        let QuestionScreen::Page { question, .. } = QuestionScreen::parse(&screen).expect("dialog")
        else {
            panic!("expected a page");
        };
        assert_eq!(question, "Which toppings do you want on the pizza?");
    }

    #[test]
    fn strips_ansi_before_parsing() {
        let screen = "\x1b[36m←\x1b[m  ☐ Crust  \x1b[1m✔ Submit\x1b[m  →\nWhich crust?\n\x1b[36m❯\x1b[m 1. Thin\n  2. Thick\n";
        let QuestionScreen::Page { rows, .. } = QuestionScreen::parse(screen).expect("dialog")
        else {
            panic!("expected a page");
        };
        assert_eq!(rows.len(), 2);
        assert!(rows[0].cursor);
    }

    const GROK_RADIO: &str = "\
┃
┃  Which pizza crust do you want?
┃
┃  1 (○) Thin (crispy)            Thin (crispy)
┃  \x1b[7m2 (●) Thick (doughy)         \x1b[m  Thick (doughy)
┃  3 (○) Stuffed (cheese inside)  Stuffed (cheese inside)
┃  z (○) Type your answer here
┃
┃  [1/4] ↑/↓ navigate · ←/→ question · y copy                   Enter:select
";

    const GROK_CHECKBOX: &str = "\
┃
┃  Which toppings do you want?
┃
┃  1 [x] Cheese     Cheese
┃  \x1b[7m2 [x] Pepperoni\x1b[m  Pepperoni
┃  3 [ ] Mushrooms  Mushrooms
┃  4 [ ] Olives     Olives
┃  z [ ] Type your answer here
┃
┃  [2/4] ↑/↓ navigate · ←/→ question · y copy                   Enter:select
";

    const GROK_CUSTOM: &str = "\
┃
┃  When should we bake it?
┃
┃  1 (○) Now            Now
┃  2 (○) Later tonight  Later tonight
┃  3 (○) Never          Never
┃  z (●) ❯ extra garlic
┃
┃  [3/4] ↑/↓ navigate · ←/→ question · y copy                   Enter:edit
";

    fn grok_page(screen: &str) -> (String, Vec<ScreenRow>, Option<usize>) {
        let QuestionScreen::Page {
            question,
            rows,
            submit_row,
            page_index,
        } = QuestionScreen::parse(screen).expect("grok card")
        else {
            panic!("expected a page");
        };
        assert_eq!(submit_row, None);
        (question, rows, page_index)
    }

    #[test]
    fn parses_grok_radio_page() {
        let (question, rows, page_index) = grok_page(GROK_RADIO);
        assert_eq!(question, "Which pizza crust do you want?");
        assert_eq!(page_index, Some(0));
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].checked, Some(false));
        assert_eq!(rows[1].checked, Some(true));
        assert!(rows[1].cursor);
        assert_eq!(rows[1].label, "Thick (doughy)");
        assert!(rows[3].is_placeholder());
        assert_eq!(rows[3].number, 4);
        assert!(rows.iter().enumerate().all(|(i, r)| r.cursor == (i == 1)));
    }

    #[test]
    fn parses_grok_checkbox_page() {
        let (question, rows, page_index) = grok_page(GROK_CHECKBOX);
        assert_eq!(question, "Which toppings do you want?");
        assert_eq!(page_index, Some(1));
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[0].checked, Some(true));
        assert_eq!(rows[1].checked, Some(true));
        assert!(rows[1].cursor);
        assert_eq!(rows[2].checked, Some(false));
        assert_eq!(rows[3].label, "Olives");
        assert!(rows[4].is_placeholder());
    }

    #[test]
    fn parses_grok_custom_text() {
        let (question, rows, page_index) = grok_page(GROK_CUSTOM);
        assert_eq!(question, "When should we bake it?");
        assert_eq!(page_index, Some(2));
        assert_eq!(rows[3].label, "extra garlic");
        assert_eq!(rows[3].checked, Some(true));
        assert!(rows[3].cursor);
        assert!(!rows[3].is_placeholder());
    }

    #[test]
    fn grok_parse_ignores_screens_without_a_card() {
        assert_eq!(QuestionScreen::parse("Which pizza crust?\n1. Thin\n"), None);
    }

    const GROK_SINGLE: &str = "\
┃
┃  What is your favorite color?
┃
┃  1 (○) Red    Red
┃  2 (○) Blue   Blue
┃  3 (○) Green  Green
┃  z (●) ❯ periwinkle
┃
┃  ↑/↓ navigate · y copy                                  Enter:edit
";

    /// The last page of a two-question `request_user_input` call.
    const CODEX_SYNC_LAST: &str = "\
  Question 2/2 (1 unanswered)
  Which cheese?

  › 1. Mozzarella         Classic
    2. Cheddar            Sharp
    3. None of the above  Optionally, add details in notes (tab)

  tab to add notes | enter to submit all | ←/→ to navigate questions | esc to interrupt
";

    /// Notes open on the first page.
    const CODEX_SYNC_NOTES: &str = "\
  Question 1/2 (2 unanswered)
  Which crust?

    1. Thin               Crispy
    2. Thick              Doughy
  › 3. None of the above  Optionally, add details in notes (tab)

  › gluten free please

  tab or esc to clear notes | enter to submit answer
";

    /// `request_user_input_async` questions opened with ⇧←.
    const CODEX_ASYNC: &str = "\
• Working (22s • esc to interrupt) · 1 background terminal running · /ps to view · /stop to close

• Queued follow-up inputs

  1 of 2
  Which pizza size?

  › 1. Small
    2. Medium
    3. Large
    4. Other

  enter submit   ⌃] skip   ⇧→ main prompt   ⇧← next question


";

    /// An async question without options.
    const CODEX_ASYNC_TEXT: &str = "\
• Queued follow-up inputs

  2 of 2

  Any delivery notes?

  Type your answer

  enter submit   ⌃] skip   ⇧→ prev question
";

    fn codex_page(screen: &str) -> (String, Vec<ScreenRow>, Option<usize>) {
        let QuestionScreen::Page {
            question,
            rows,
            page_index,
            ..
        } = QuestionScreen::parse(screen).expect("codex question")
        else {
            panic!("expected a page");
        };
        (question, rows, page_index)
    }

    #[test]
    fn parses_codex_sync_pages() {
        assert_eq!(
            codex_question_view(CODEX_SYNC_LAST),
            Some(CodexQuestionView::Sync)
        );
        let (question, rows, page_index) = codex_page(CODEX_SYNC_LAST);
        assert_eq!(question, "Which cheese?");
        assert_eq!(page_index, Some(1));
        let labels: Vec<&str> = rows.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(labels, ["Mozzarella", "Cheddar", "None of the above"]);
        assert!(rows[0].cursor && !rows[1].cursor);
        assert!(rows[2].is_placeholder());

        // The notes line is not a row, and its › is not the row cursor.
        let (question, rows, page_index) = codex_page(CODEX_SYNC_NOTES);
        assert_eq!(question, "Which crust?");
        assert_eq!(page_index, Some(0));
        assert_eq!(rows.len(), 3);
        assert!(rows[2].cursor && !rows[0].cursor);
    }

    #[test]
    fn parses_codex_async_pages() {
        assert_eq!(
            codex_question_view(CODEX_ASYNC),
            Some(CodexQuestionView::Async)
        );
        let (question, rows, page_index) = codex_page(CODEX_ASYNC);
        assert_eq!(question, "Which pizza size?");
        assert_eq!(page_index, None, "the counter skips answered questions");
        assert_eq!(rows.len(), 4);
        assert!(rows[0].cursor);
        assert!(rows[3].is_placeholder());

        let typed = CODEX_ASYNC
            .replace("  › 1. Small", "    1. Small")
            .replace("    4. Other", "  › 4. extra large");
        let (_, rows, _) = codex_page(&typed);
        assert_eq!(rows[3].label, "extra large");
        assert!(rows[3].cursor && !rows[3].is_placeholder());

        let (question, rows, _) = codex_page(CODEX_ASYNC_TEXT);
        assert_eq!(question, "Any delivery notes?");
        assert_eq!(rows.len(), 1);
        assert!(rows[0].cursor && rows[0].is_placeholder());
        let (_, rows, _) =
            codex_page(&CODEX_ASYNC_TEXT.replace("Type your answer", "ring the bell"));
        assert_eq!(rows[0].label, "ring the bell");
    }

    #[test]
    fn reads_the_question_from_a_codex_page_without_a_log_entry() {
        let page = QuestionScreen::parse(CODEX_ASYNC).unwrap();
        let question = page.codex_question(CodexQuestionView::Async).unwrap();
        assert_eq!(question.question, "Which pizza size?");
        let labels: Vec<&str> = question.options.iter().map(|o| o.label.as_str()).collect();
        assert_eq!(labels, ["Small", "Medium", "Large"]);
        assert_eq!(question.allows_other, None);

        let page = QuestionScreen::parse(CODEX_SYNC_LAST).unwrap();
        let question = page.codex_question(CodexQuestionView::Sync).unwrap();
        assert_eq!(question.options.len(), 2);
        assert_eq!(question.allows_other, Some(false));
    }

    #[test]
    fn sees_codex_questions_waiting_under_the_composer() {
        let waiting = "\
• Working (21s • esc to interrupt) · 1 background terminal running · /ps to view · /stop to close

• Queued follow-up inputs
  ? 2 questions · 12s
    ⇧← to answer

› Ask Codex to do anything

  GPT-6-Astra high · ~/scratch · ← for agents
";
        assert!(codex_questions_waiting(waiting));
        assert_eq!(codex_question_view(waiting), None);
        assert_eq!(QuestionScreen::parse(waiting), None);
        assert!(!codex_questions_waiting("› Ask Codex to do anything\n"));
    }

    #[test]
    fn ignores_answered_codex_questions() {
        let answered = "\
  Question 1/1 (1 unanswered)
• Questions 2/2 answered
  • Which cheese?
    answer: Cheddar

• Working (5s • esc to interrupt)

› Ask Codex to do anything
";
        assert_eq!(codex_question_view(answered), None);
        assert_eq!(QuestionScreen::parse(answered), None);
    }

    #[test]
    fn parses_grok_single_question_without_page_counter() {
        let (question, rows, page_index) = grok_page(GROK_SINGLE);
        assert_eq!(question, "What is your favorite color?");
        assert_eq!(page_index, Some(0));
        assert_eq!(rows[3].label, "periwinkle");
        assert_eq!(rows[3].checked, Some(true));
        assert!(rows[3].cursor);
        assert!(!rows[3].is_placeholder());
    }

    #[test]
    fn parses_claude_selected_single_choice_and_custom_answer() {
        let selected = "\
←  ☒ Crust  ☐ Toppings  ☐ Size  ✔ Submit  →
Which crust?
  1. Thin
     Thin crust
❯ 2. Thick ✔
     Thick crust
  3. Stuffed
     Stuffed crust
  4. Type something.
────────────────────────────────────────
  5. Chat about this
Enter to select · Tab/Arrow keys to navigate · Esc to cancel
";
        let QuestionScreen::Page { rows, .. } = QuestionScreen::parse(selected).unwrap() else {
            panic!("expected page");
        };
        assert_eq!(rows[1].label, "Thick");
        assert_eq!(rows[1].checked, Some(true));
        assert!(rows[1].cursor);
        assert_eq!(rows[0].checked, None);

        let custom = selected
            .replace("❯ 2. Thick ✔", "  2. Thick")
            .replace("  1. Thin", "❯ 1. Thin")
            .replace("  4. Type something.", "  4. Sourdough ✔");
        let QuestionScreen::Page { rows, .. } = QuestionScreen::parse(&custom).unwrap() else {
            panic!("expected page");
        };
        assert_eq!(rows[3].label, "Sourdough");
        assert_eq!(rows[3].checked, Some(true));
        assert!(!rows[3].is_placeholder());
    }

    #[test]
    fn parses_antigravity_selected_single_choice_and_write_in() {
        let screen = "\
Question 1/3: Which crust?
  1. Thin
> 2. ✓ Thick
  3. Stuffed
  4. Write-in...
  ↑/↓ Navigate · → Next · enter Select · esc Skip
esc to cancel
";
        let QuestionScreen::Page {
            rows, page_index, ..
        } = QuestionScreen::parse(screen).unwrap()
        else {
            panic!("expected page");
        };
        assert_eq!(page_index, Some(0));
        assert_eq!(rows[1].label, "Thick");
        assert_eq!(rows[1].checked, Some(true));
        assert!(rows[1].cursor);

        let write_in = screen
            .replace("> 2. ✓ Thick", "  2. Thick")
            .replace("  4. Write-in...", "> 4. ✓ Sourdough");
        let QuestionScreen::Page { rows, .. } = QuestionScreen::parse(&write_in).unwrap() else {
            panic!("expected page");
        };
        assert_eq!(rows[3].label, "Sourdough");
        assert_eq!(rows[3].checked, Some(true));
        assert!(!rows[3].is_placeholder());
    }

    #[test]
    fn parses_antigravity_truncated_footers_extra_status_and_headers() {
        let q2_narrow = "\
Question 2/3: Which drink?
> 1. Coffee
  2. Tea
  3. Write-in...
  ↑/↓ Navigate · ← Back · → Next · enter Select · es
esc to cancelauto · Gemini 4 Neon · xhigh
";
        let QuestionScreen::Page {
            page_index, rows, ..
        } = QuestionScreen::parse(q2_narrow).unwrap()
        else {
            panic!("expected narrow Q2 page");
        };
        assert_eq!(page_index, Some(1));
        assert_eq!(rows[0].label, "Coffee");
        assert!(rows[0].cursor);

        let q3_multi_narrow = "\
Question 3/3: Which snacks?
> 1. [x] Chips
  2. [ ] Pretzels
  3. Write-in...
  ↑/↓ Navigate · ← Back · space Toggle · enter Submit All · esc Sk
esc to cancelauto · Gemini 4 Neon · xhigh
1h28m ago Δ +2975 -194
";
        let QuestionScreen::Page {
            page_index, rows, ..
        } = QuestionScreen::parse(q3_multi_narrow).unwrap()
        else {
            panic!("expected narrow Q3 multi-select page");
        };
        assert_eq!(page_index, Some(2));
        assert_eq!(rows[0].checked, Some(true));
        assert_eq!(rows[1].checked, Some(false));

        let wrapped_header = "\
Question 2/3:
Which drink do you prefer?
  1. Coffee
> 2. Tea
  3. Write-in...
  ↑/↓ Navigate · ← Back · → Next · enter Select · esc Skip
  1 task(s) · /tasks
auto · Gemini 4 Neon · xhigh
";
        let QuestionScreen::Page {
            question,
            page_index,
            rows,
            ..
        } = QuestionScreen::parse(wrapped_header).unwrap()
        else {
            panic!("expected wrapped header page");
        };
        assert_eq!(page_index, Some(1));
        assert_eq!(question, "Which drink do you prefer?");
        assert!(rows[1].cursor);

        let single_header = "\
Question: Deploy now?
> 1. Yes
  2. No
  3. Write-in...
  ↑/↓ Navigate · enter Select · esc Skip
esc to cancel
";
        let QuestionScreen::Page {
            question,
            page_index,
            ..
        } = QuestionScreen::parse(single_header).unwrap()
        else {
            panic!("expected single question page");
        };
        assert_eq!(page_index, Some(0));
        assert_eq!(question, "Deploy now?");

        let write_in_truncated = "\
Question 2/3: Which drink?
  1. Coffee
  2. Tea
> 3. Write-in...
Your answer:
Oat latte
  enter Submit · esc Ba
esc to cancelauto · Gemini 4 Neon · xhigh
1h28m ago Δ +10 -2


";
        assert!(antigravity_question_write_in(write_in_truncated));
        let QuestionScreen::Page { rows, .. } = QuestionScreen::parse(write_in_truncated).unwrap()
        else {
            panic!("expected write-in page");
        };
        assert_eq!(rows[2].label, "Oat latte");

        let last_write_in = "\
Question 3/3: Pick snacks
  1. [ ] Chips
  2. [ ] Pretzels
> 3. Write-in...
  Your answer:
  Trail mix
  enter Submit All · esc Back
esc to cancelauto · Gemini 4 Neon · xhigh
";
        assert!(antigravity_question_write_in(last_write_in));
        let QuestionScreen::Page {
            page_index, rows, ..
        } = QuestionScreen::parse(last_write_in).unwrap()
        else {
            panic!("expected final write-in page");
        };
        assert_eq!(page_index, Some(2));
        assert_eq!(rows[2].label, "Trail mix");

        let stale_shortcuts = "\
Question 1/3: Which drink?
> 1. Coffee
  2. Tea
  ↑/↓ Navigate · → Next · enter Select · esc Skip
────────────────────────────────────────
>
────────────────────────────────────────
? for shortcutsauto · Gemini 4 Neon · xhigh
";
        assert!(QuestionScreen::parse(stale_shortcuts).is_none());
        assert!(!antigravity_question_write_in(stale_shortcuts));
    }

    #[test]
    fn parses_antigravity_scrolled_off_header_and_resolves_question() {
        let scrolled_off = "\
     continuation of option 1 with 1995. year note
> 2. Tea — hot herbal blend
     1. nested bullet inside option 2
  3. Sparkling water
  4. Write-in...
  ↑/↓ Navigate · ← Back · → Next · enter Select · es
esc to cancelauto · Gemini 4 Neon · xhigh
";
        let parsed = QuestionScreen::parse(scrolled_off).unwrap();
        let QuestionScreen::Page {
            page_index, rows, ..
        } = &parsed
        else {
            panic!("expected page");
        };
        assert_eq!(*page_index, None);
        assert_eq!(
            rows.iter()
                .map(|r| (r.number, r.label.as_str(), r.cursor))
                .collect::<Vec<_>>(),
            vec![
                (2, "Tea — hot herbal blend", true),
                (3, "Sparkling water", false),
                (4, "Write-in...", false),
            ]
        );

        let opt = |label: &str| QuestionOption {
            label: label.to_owned(),
            description: None,
            preview: None,
        };
        let prompt = crate::platforms::ActivePrompt::Question {
            questions: vec![
                Question {
                    question: "Which color?".into(),
                    header: Some("Color".into()),
                    options: vec![opt("Red"), opt("Blue"), opt("Green")],
                    multi_select: false,
                    allows_other: Some(true),
                },
                Question {
                    question: "Which drink?".into(),
                    header: Some("Drink".into()),
                    options: vec![
                        opt("Coffee"),
                        opt("Tea — hot herbal blend from Oregon"),
                        opt("Sparkling water"),
                    ],
                    multi_select: false,
                    allows_other: Some(true),
                },
            ],
        };
        let event = crate::cloud::SessionEventBuilder::prompt(
            Some(&prompt),
            None,
            Some(&parsed),
            Some("antigravity"),
        );
        let value = serde_json::to_value(event).unwrap();
        assert_eq!(value["prompt"]["current_question"], 1);
    }

    #[test]
    fn parses_grok_rgb_background_cursor() {
        let screen = "\
  \x1b[48;2;36;36;36m┃  Which crust?\x1b[48;2;20;20;20m
  \x1b[48;2;36;36;36m┃  \x1b[38;2;200;200;200m1 (○) Thin    Thin crust\x1b[48;2;20;20;20m
  \x1b[48;2;36;36;36m┃  \x1b[48;2;54;54;54m2 (●) Thick   Thick crust\x1b[48;2;20;20;20m
  \x1b[48;2;36;36;36m┃  \x1b[38;2;200;200;200mz (○) Type your answer here\x1b[48;2;20;20;20m
  \x1b[48;2;36;36;36m┃  [1/3] ↑/↓ navigate · ←/→ question · y copy    Enter:select\x1b[48;2;20;20;20m
";
        let (_, rows, page_index) = grok_page(screen);
        assert_eq!(page_index, Some(0));
        assert!(rows[1].cursor);
        assert!(!rows[0].cursor);
        assert_eq!(rows[1].checked, Some(true));
    }

    #[test]
    fn parses_opencode_single_multi_custom_and_confirm() {
        let single = "\
  \x1b[48;2;20;20;20m┃  \x1b[48;2;157;124;216m \x1b[38;2;10;10;10mMain Crust \x1b[48;2;20;20;20m  Toppings   Size   Confirm
  \x1b[48;2;20;20;20m┃
  \x1b[48;2;20;20;20m┃  Which crust?
  \x1b[48;2;20;20;20m┃
  \x1b[48;2;20;20;20m┃  \x1b[48;2;30;30;30m1. Thin\x1b[48;2;20;20;20m
  \x1b[48;2;20;20;20m┃     Thin crust
  \x1b[48;2;20;20;20m┃  2. Thick ✓
  \x1b[48;2;20;20;20m┃     Thick crust
  \x1b[48;2;20;20;20m┃  3. Type your own answer
  \x1b[48;2;20;20;20m┃
  \x1b[48;2;20;20;20m┃  ⇆ tab  ↑↓ select  enter confirm  esc dismiss
";
        let QuestionScreen::Page {
            question,
            rows,
            page_index,
            ..
        } = QuestionScreen::parse(single).unwrap()
        else {
            panic!("expected opencode page");
        };
        assert_eq!(question, "Which crust?");
        assert_eq!(page_index, Some(0));
        assert!(rows[0].cursor && !rows[1].cursor);
        assert_eq!(rows[1].label, "Thick");
        assert_eq!(rows[1].checked, Some(true));
        assert!(rows[2].is_placeholder());

        let custom = single
            .replace("2. Thick ✓", "2. Thick")
            .replace("3. Type your own answer", "3. Type your own answer ✓\n  \x1b[48;2;20;20;20m┃     Giant");
        let QuestionScreen::Page { rows, .. } = QuestionScreen::parse(&custom).unwrap() else {
            panic!("expected opencode custom page");
        };
        assert_eq!(rows[2].label, "Giant");
        assert_eq!(rows[2].checked, Some(true));
        assert!(!rows[2].is_placeholder());

        let multi = "\
  \x1b[48;2;20;20;20m┃   Crust  \x1b[48;2;157;124;216m Toppings \x1b[48;2;20;20;20m  Size   Confirm
  \x1b[48;2;20;20;20m┃  Which toppings? (select all that apply)
  \x1b[48;2;20;20;20m┃  \x1b[48;2;30;30;30m1. [✓] Cheese\x1b[48;2;20;20;20m
  \x1b[48;2;20;20;20m┃  2. [ ] Pepperoni
  \x1b[48;2;20;20;20m┃  ⇆ tab  ↑↓ select  enter toggle  esc dismiss
";
        let QuestionScreen::Page {
            question,
            rows,
            page_index,
            ..
        } = QuestionScreen::parse(multi).unwrap()
        else {
            panic!("expected opencode multi page");
        };
        assert_eq!(question, "Which toppings?");
        assert_eq!(page_index, Some(1));
        assert_eq!(rows[0].checked, Some(true));
        assert_eq!(rows[1].checked, Some(false));

        let confirm = "\
  ┃   Crust   Toppings   Size   Confirm
  ┃  Review
  ┃  Crust: Thick
  ┃  Toppings: Cheese
  ┃  Size: (not answered)
  ┃  ⇆ tab  enter submit  esc dismiss
";
        let QuestionScreen::Review { answers } = QuestionScreen::parse(confirm).unwrap() else {
            panic!("expected opencode review page");
        };
        assert_eq!(answers.len(), 3);
        assert_eq!(answers[0].question, "Crust");
        assert_eq!(answers[0].answer, "Thick");
        assert_eq!(answers[2].answer, "(not answered)");
    }

    #[test]
    fn parses_claude_review_with_unanswered_questions_without_leaking_choices() {
        let screen = "\
←  ☒ Crust  ☐ Toppings  ☐ Size  ✔ Submit  →
Review your answers
⚠ Some questions are unanswered
 ● Which crust?
   → Thick
❯ 1. Submit answers
  2. Cancel
";
        let QuestionScreen::Review { answers } = QuestionScreen::parse(screen).unwrap() else {
            panic!("expected review page");
        };
        assert_eq!(answers.len(), 1);
        assert_eq!(answers[0].question, "Which crust?");
        assert_eq!(answers[0].answer, "Thick");
    }

    #[test]
    fn detects_grok_edit_mode_from_footer() {
        assert!(grok_question_editing("┃ z (●) ❯ Sourdough\nEnter:submit │ Esc:back\n"));
        assert!(!grok_question_editing("┃ z (●) ❯ Sourdough\nTab:next answer │ Esc:unselect\n"));
    }

    #[test]
    fn parses_codex_unanswered_count_and_confirm_screen() {
        assert_eq!(codex_sync_unanswered(CODEX_SYNC_LAST), Some(1));
        assert!(codex_sync_notes_open(CODEX_SYNC_NOTES));
        assert!(!codex_sync_notes_open(CODEX_SYNC_LAST));

        let confirm = "\
  Submit with unanswered questions?
  1 unanswered question
  › 1. Proceed  Submit with 1 unanswered question
    2. Go back  Return to the first unanswered question
  Press enter to confirm or esc to go back
";
        assert_eq!(codex_question_view(confirm), Some(CodexQuestionView::Confirm));
        let QuestionScreen::Review { answers } = QuestionScreen::parse(confirm).unwrap() else {
            panic!("expected codex confirm review");
        };
        assert_eq!(answers[0].question, "Submit with unanswered questions?");
        assert_eq!(answers[0].answer, "1 unanswered question");
    }

    #[test]
    fn parses_codex_startup_update_prompt_with_wrapped_command() {
        let screen = "\n  Update available · 0.176.0 → 0.177.1\n  Release notes: https://github.com/openai/codex/releases/latest\n \n› 1. Update now (runs `sh -c 's=$(curl -fsSL https://chatgpt.com/codex/install.sh) && CODEX_NON_INTERACTIVE=1 eval      \n     \"$s\"'`)                                                                                                            \n  2. Skip\n  3. Skip until next version\n \n  enter continue · esc skip\n";
        assert_eq!(codex_question_view(screen), Some(CodexQuestionView::Update));
        let parsed = QuestionScreen::parse(screen).expect("update prompt parsed");
        let QuestionScreen::Page {
            question,
            rows,
            submit_row,
            page_index,
        } = &parsed
        else {
            panic!("expected update page");
        };
        assert_eq!(question, "Update available · 0.176.0 → 0.177.1");
        assert_eq!(*submit_row, None);
        assert_eq!(*page_index, Some(0));
        assert_eq!(rows.len(), 3);
        assert!(rows[0].cursor && !rows[1].cursor && !rows[2].cursor);
        assert_eq!(
            rows[0].label,
            "Update now (runs `sh -c 's=$(curl -fsSL https://chatgpt.com/codex/install.sh) && CODEX_NON_INTERACTIVE=1 eval \"$s\"'`)"
        );
        assert_eq!(rows[1].label, "Skip");
        assert_eq!(rows[2].label, "Skip until next version");

        // Keeps all 3 options (unlike Sync/Async which strip the last row).
        let q = parsed
            .codex_question(CodexQuestionView::Update)
            .expect("codex update question");
        assert_eq!(q.header.as_deref(), Some("Codex update"));
        assert_eq!(q.question, "Update available · 0.176.0 → 0.177.1");
        assert_eq!(q.allows_other, Some(false));
        let labels: Vec<&str> = q.options.iter().map(|o| o.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "Update now (runs `sh -c 's=$(curl -fsSL https://chatgpt.com/codex/install.sh) && CODEX_NON_INTERACTIVE=1 eval \"$s\"'`)",
                "Skip",
                "Skip until next version",
            ]
        );

        // Moving cursor to Skip updates cursor_row cleanly.
        let moved = screen
            .replace("› 1. Update now", "  1. Update now")
            .replace("  2. Skip", "› 2. Skip");
        let QuestionScreen::Page { rows, .. } = QuestionScreen::parse(&moved).unwrap() else {
            panic!("expected moved page");
        };
        assert!(!rows[0].cursor && rows[1].cursor && !rows[2].cursor);

        // Post-skip welcome banner must not match as a live update prompt.
        let after_skip = "\
╭───────────────────────────────────────────────────────────────────╮
│ ✨ Update available! 0.176.0 -> 0.177.1                           │
│ Run sh -c '...' to update.                                        │
╰───────────────────────────────────────────────────────────────────╯

  >_ OpenAI Codex (v0.176.0)
› Ask Codex to do anything
  ← for agents · ? for shortcuts
";
        assert_eq!(codex_question_view(after_skip), None);
        assert_eq!(QuestionScreen::parse(after_skip), None);
    }

    #[test]
    fn parses_claude_v2_1_354_multi_question_pages_and_submit_review() {
        // Real vt100 capture of Q1 (note ESC[2C inside reverse-video gap before Toppings).
        let q1 = concat!(
            "──────────────────────────────────────────────────────────────────────────────\x1b[0m\n",
            "  \x1b[1mAsk \x1b[7m Crust \x1b[2C\x1b[mToppings   Submit\x1b[0m\n",
            "\x1b[0m\n",
            "  Which crust?\x1b[0m\n",
            "  \x1b[38;5;153m❯ \x1b[38;5;248m1. \x1b[38;5;153mThin\x1b[0m\n",
            "       \x1b[38;5;248mCrispy\x1b[0m\n",
            "    \x1b[38;5;248m2. \x1b[mThick\x1b[0m\n",
            "       \x1b[38;5;248mDoughy\x1b[0m\n",
            "    \x1b[38;5;248m3. Type something else\x1b[0m\n",
            "\x1b[0m\n",
            "  \x1b[38;5;248m↑/↓ to navigate · ←/→ to switch · enter to select · esc to cancel\x1b[0m\n",
        );
        let QuestionScreen::Page {
            question,
            rows,
            submit_row,
            page_index,
        } = QuestionScreen::parse(q1).expect("Q1 parsed")
        else {
            panic!("expected Q1 page");
        };
        assert_eq!(question, "Which crust?");
        assert_eq!(page_index, Some(0));
        assert_eq!(submit_row, None);
        assert_eq!(rows.len(), 3);
        assert!(rows[0].cursor && rows[0].label == "Thin");
        assert!(rows[2].is_placeholder());

        // Real capture of Q2 (multi-select, multi-word header + checkmark, custom text + Next).
        let q2 = concat!(
            "──────────────────────────────────────────────────────────────────────────────\x1b[0m\n",
            "  \x1b[1mAsk \x1b[m Backup ✔  \x1b[1;7m Old IP ✔ \x1b[m  Submit\x1b[0m\n",
            "\x1b[0m\n",
            "  \x1b[2m│ \x1b[mThe other servers' firewalls still allow all traffic from the old IP.\x1b[0m\n",
            "  \x1b[2m│ \x1b[mHow should I handle that?\x1b[0m\n",
            "    \x1b[38;5;248m1. \x1b[38;5;114m[✔]\x1b[m PR to remove it (Recommended)\x1b[0m\n",
            "    \x1b[38;5;248m2. \x1b[m[ ] Keep the IP reserved\x1b[0m\n",
            "    \x1b[38;5;248m3. \x1b[38;5;114m[✔] \x1b[mextra notes\x1b[0m\n",
            "  \x1b[38;5;153m❯    \x1b[1mNext\x1b[0m\n",
            "\x1b[0m\n",
            "  \x1b[38;5;248m↑/↓ to navigate · enter to confirm · esc to cancel\x1b[0m\n",
        );
        let QuestionScreen::Page {
            question,
            rows,
            submit_row,
            page_index,
        } = QuestionScreen::parse(q2).expect("Q2 parsed")
        else {
            panic!("expected Q2 page");
        };
        assert_eq!(
            question,
            "The other servers' firewalls still allow all traffic from the old IP. How should I handle that?"
        );
        assert_eq!(page_index, Some(1));
        assert_eq!(submit_row, Some(true));
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].checked, Some(true));
        assert_eq!(rows[1].checked, Some(false));
        assert_eq!(rows[2].checked, Some(true));
        assert_eq!(rows[2].label, "extra notes");
        assert!(!rows[2].is_placeholder());

        // Real capture of Review/Submit page (including unanswered question).
        let review = concat!(
            "──────────────────────────────────────────────────────────────────────────────\x1b[0m\n",
            "  \x1b[1mAsk \x1b[m Backup ✔   Old IP  \x1b[1;7m Submit \x1b[0m\n",
            "\x1b[0m\n",
            "  \x1b[1mBackup:  \x1b[mRun one now (Recommended)\x1b[0m\n",
            "  \x1b[1mOld IP:  \x1b[38;5;248;22mNot answered\x1b[0m\n",
            "\x1b[0m\n",
            "  \x1b[38;5;153m❯ \x1b[38;5;248m1. \x1b[38;5;153mSubmit answers\x1b[0m\n",
            "    \x1b[38;5;248m2. \x1b[mCancel\x1b[0m\n",
            "\x1b[0m\n",
            "  \x1b[38;5;248m↑/↓ to navigate · ←/→ to switch · enter to select · esc to cancel\x1b[0m\n",
        );
        let QuestionScreen::Review { answers } =
            QuestionScreen::parse(review).expect("Review parsed")
        else {
            panic!("expected review page");
        };
        assert_eq!(
            answers,
            vec![
                ReviewAnswer {
                    question: "Backup".to_string(),
                    answer: "Run one now (Recommended)".to_string(),
                },
                ReviewAnswer {
                    question: "Old IP".to_string(),
                    answer: "Not answered".to_string(),
                },
            ]
        );
    }

    #[test]
    fn parses_claude_v2_1_354_single_question_and_cutoff_dialogs() {
        let single = concat!(
            "──────────────────────────────────────────────────────────────────────────────\x1b[0m\n",
            "  \x1b[1mAsk \x1b[38;5;248;22m· \x1b[mCrust\x1b[0m\n",
            "\x1b[0m\n",
            "  Which crust?\x1b[0m\n",
            "  \x1b[38;5;153m❯ \x1b[38;5;248m1. \x1b[38;5;153mThin\x1b[0m\n",
            "    \x1b[38;5;248m2. \x1b[mThick\x1b[0m\n",
            "    \x1b[38;5;248m3. Type something else\x1b[0m\n",
            "\x1b[0m\n",
            "  \x1b[38;5;248m↑/↓ to navigate · enter to select · esc to cancel\x1b[0m\n",
        );
        let QuestionScreen::Page {
            question,
            rows,
            page_index,
            ..
        } = QuestionScreen::parse(single).expect("single question parsed")
        else {
            panic!("expected single question page");
        };
        assert_eq!(question, "Which crust?");
        assert_eq!(page_index, Some(0));
        assert_eq!(rows.len(), 3);
        assert!(rows[2].is_placeholder());

        // Single-question dialog whose top divider scrolled off the screen.
        let cutoff_single = single.split_once('\n').unwrap().1;
        let QuestionScreen::Page {
            question,
            page_index,
            ..
        } = QuestionScreen::parse(cutoff_single).expect("cut-off single parsed")
        else {
            panic!("expected cut-off single page");
        };
        assert_eq!(question, "Which crust?");
        assert_eq!(page_index, Some(0));

        // Tall multi-question page whose header scrolled off completely.
        let cutoff_multi = "\
    2. [ ] Pepperoni
    3. [ ] Type something else
  ❯    Next

  ↑/↓ to navigate · enter to confirm · esc to cancel
";
        let QuestionScreen::Page {
            rows,
            submit_row,
            page_index,
            ..
        } = QuestionScreen::parse(cutoff_multi).expect("cut-off multi parsed")
        else {
            panic!("expected cut-off multi page");
        };
        assert_eq!(page_index, None);
        assert_eq!(submit_row, Some(true));
        assert_eq!(rows.len(), 2);
        assert!(rows[1].is_placeholder());
    }
}
