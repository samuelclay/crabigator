//! Autocomplete suggestion parser
//!
//! Extracts Claude Code's end-of-turn autocomplete suggestions from the vt100
//! screen snapshot (`rows_formatted()`).
//!
//! Claude Code renders suggestions as dim text on the active `❯` input line:
//! 1. Current Claude Code (hardware cursor):
//!    `❯\u{a0}\x1b[2mRun it\x1b[0m`
//!    (spaces may be encoded as `\x1b[C` / `\x1b[nC` or split across dim runs)
//! 2. Older Claude Code (fake reverse-video cursor):
//!    `❯\u{a0}\x1b[7mR\x1b[2;27mun it\x1b[m` or `❯ \x1b[7mR\x1b[27m\x1b[2mun it\x1b[22m`
//!
//! Startup placeholders (`Try "..."`) and queued-message hints
//! (`Press up to edit queued messages`) use the same dim style and are ignored.

use regex::Regex;
use std::sync::OnceLock;

/// Tracks the current Claude Code autocomplete suggestion from screen snapshots.
pub struct SuggestionTracker {
    /// Current suggestion text (`None` if no suggestion is visible).
    current: Option<String>,
}

fn cuf_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\x1b\[(\d*)C").unwrap())
}

/// Replace vt100 cursor-forward sequences (`ESC[C`, `ESC[nC`) with literal spaces.
fn expand_cursor_forward(text: &str) -> String {
    cuf_regex()
        .replace_all(text, |caps: &regex::Captures| {
            let n: usize = caps
                .get(1)
                .and_then(|m| m.as_str().parse().ok())
                .unwrap_or(1);
            " ".repeat(n)
        })
        .into_owned()
}

/// Parse one CSI escape sequence starting at `bytes[0] == 0x1b && bytes[1] == b'['`.
/// Returns `(final_byte, params_slice, total_bytes_consumed)`.
fn parse_csi(s: &str) -> Option<(u8, &str, usize)> {
    let bytes = s.as_bytes();
    if bytes.len() < 3 || bytes[0] != 0x1b || bytes[1] != b'[' {
        return None;
    }
    let mut i = 2;
    while i < bytes.len() && (0x30..=0x3f).contains(&bytes[i]) {
        i += 1;
    }
    let param_end = i;
    while i < bytes.len() && (0x20..=0x2f).contains(&bytes[i]) {
        i += 1;
    }
    if i >= bytes.len() || !(0x40..=0x7e).contains(&bytes[i]) {
        return None;
    }
    Some((bytes[i], &s[2..param_end], i + 1))
}

/// Parse semicolon-separated numeric SGR parameters (empty means `[0]`).
fn parse_sgr_params(params: &str) -> Vec<u32> {
    if params.is_empty() {
        return vec![0];
    }
    params
        .split(';')
        .map(|part| part.parse::<u32>().unwrap_or(0))
        .collect()
}

/// Skip an OSC sequence (`ESC ] ... (BEL | ST)`), returning bytes consumed.
fn skip_osc(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    if bytes.len() < 2 || bytes[0] != 0x1b || bytes[1] != b']' {
        return None;
    }
    let mut i = 2;
    while i < bytes.len() {
        if bytes[i] == 0x07 {
            return Some(i + 1);
        }
        if bytes[i] == 0x1b && i + 1 < bytes.len() && bytes[i + 1] == b'\\' {
            return Some(i + 2);
        }
        i += 1;
    }
    Some(bytes.len())
}

/// Strip ANSI escape sequences from a line to inspect its plain text.
fn strip_ansi(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while !rest.is_empty() {
        if rest.starts_with("\x1b[") {
            if let Some((_, _, len)) = parse_csi(rest) {
                rest = &rest[len..];
                continue;
            }
        } else if rest.starts_with("\x1b]") {
            if let Some(len) = skip_osc(rest) {
                rest = &rest[len..];
                continue;
            }
        }
        let ch = rest.chars().next().unwrap();
        out.push(ch);
        rest = &rest[ch.len_utf8()..];
    }
    out
}

/// Check if a line is one of Claude Code's horizontal input-box dividers (`────...`).
fn is_divider_line(line: &str) -> bool {
    let plain = strip_ansi(line);
    let trimmed = plain.trim();
    trimmed.chars().count() >= 5 && trimmed.chars().all(|c| c == '─')
}

/// Match Claude Code's active column-0 `❯` prompt line and return the slice
/// immediately following `❯` plus its trailing space / NBSP.
///
/// Rejects indented lines (assistant prose) and prompts rendered with a
/// background color (submitted user messages in scrollback, e.g. `48;5;237`).
fn strip_active_prompt_prefix(line: &str) -> Option<&str> {
    let mut rest = line;
    let mut has_bg = false;

    loop {
        if rest.starts_with("\x1b[") {
            let (final_byte, params_str, len) = parse_csi(rest)?;
            if final_byte == b'm' {
                let params = parse_sgr_params(params_str);
                let mut i = 0;
                while i < params.len() {
                    match params[i] {
                        0 | 49 => has_bg = false,
                        40..=47 | 100..=107 => has_bg = true,
                        48 => {
                            has_bg = true;
                            if params.get(i + 1) == Some(&5) {
                                i += 2;
                            } else if params.get(i + 1) == Some(&2) {
                                i += 4;
                            }
                        }
                        38 => {
                            if params.get(i + 1) == Some(&5) {
                                i += 2;
                            } else if params.get(i + 1) == Some(&2) {
                                i += 4;
                            }
                        }
                        _ => {}
                    }
                    i += 1;
                }
            }
            rest = &rest[len..];
        } else if rest.starts_with("\x1b]") {
            let len = skip_osc(rest)?;
            rest = &rest[len..];
        } else {
            break;
        }
    }

    if has_bg {
        return None;
    }

    let after_chevron = rest.strip_prefix('❯')?;
    // Claude Code puts a non-breaking space (or regular space) right after `❯`.
    // Handle an SGR reset right between `❯` and its space as well.
    let mut after = after_chevron;
    let mut saw_space = false;
    loop {
        if let Some(next) = after
            .strip_prefix(' ')
            .or_else(|| after.strip_prefix('\u{a0}'))
        {
            saw_space = true;
            after = next;
        } else if !saw_space && after.starts_with("\x1b[") {
            let (_, _, len) = parse_csi(after)?;
            after = &after[len..];
        } else {
            break;
        }
    }

    if saw_space {
        Some(after)
    } else {
        None
    }
}

/// Extract dim autocomplete text from the remainder of a prompt or continuation line.
///
/// Supports:
/// - Plain dim text (`\x1b[2mRun it\x1b[0m`)
/// - Per-word dim spans separated by spaces (`\x1b[2mRun\x1b[0m \x1b[2mit\x1b[0m`)
/// - Legacy reverse-video first char + dim rest (`\x1b[7mR\x1b[2;27mun it\x1b[m`)
///
/// Returns `None` if normal (non-dim) user text appears before any dim text or
/// if no dim suggestion text is present.
fn extract_dim_suggestion_line(slice: &str, allow_reverse_first_char: bool) -> Option<String> {
    let mut rest = slice;
    let mut dim = false;
    let mut reverse = false;
    let mut first_reverse_char: Option<char> = None;
    let mut saw_dim = false;
    let mut out = String::new();
    let mut pending_spaces = String::new();
    let mut consecutive_dim_spaces: usize = 0;

    while !rest.is_empty() {
        if rest.starts_with("\x1b[") {
            let Some((final_byte, params_str, len)) = parse_csi(rest) else {
                break;
            };
            if final_byte == b'm' {
                let params = parse_sgr_params(params_str);
                let mut i = 0;
                while i < params.len() {
                    match params[i] {
                        0 => {
                            dim = false;
                            reverse = false;
                        }
                        2 => dim = true,
                        7 => reverse = true,
                        22 => dim = false,
                        27 => reverse = false,
                        38 | 48 => {
                            if params.get(i + 1) == Some(&5) {
                                i += 2;
                            } else if params.get(i + 1) == Some(&2) {
                                i += 4;
                            }
                        }
                        _ => {}
                    }
                    i += 1;
                }
            }
            rest = &rest[len..];
            continue;
        }
        if rest.starts_with("\x1b]") {
            let Some(len) = skip_osc(rest) else {
                break;
            };
            rest = &rest[len..];
            continue;
        }

        let ch = rest.chars().next().unwrap();
        rest = &rest[ch.len_utf8()..];

        if ch == '\r' || ch == '\n' {
            break;
        }

        if allow_reverse_first_char
            && !saw_dim
            && first_reverse_char.is_none()
            && out.is_empty()
            && reverse
            && !ch.is_control()
        {
            if ch == ' ' || ch == '\u{a0}' {
                // Empty reverse-video block cursor (`❯ \x1b[39;7m \x1b[27m`).
                return None;
            }
            first_reverse_char = Some(ch);
            continue;
        }

        if dim && !reverse {
            if ch == ' ' || ch == '\u{a0}' {
                if saw_dim || first_reverse_char.is_some() {
                    consecutive_dim_spaces += 1;
                    // A wide run of spaces separates the suggestion from a
                    // right-aligned hint on the same row.
                    if consecutive_dim_spaces >= 3 {
                        break;
                    }
                    pending_spaces.push(' ');
                }
                continue;
            }
            consecutive_dim_spaces = 0;
            if let Some(first) = first_reverse_char.take() {
                out.push(first);
            }
            if !pending_spaces.is_empty() {
                if pending_spaces.len() > 2 {
                    break;
                }
                out.push_str(&pending_spaces);
                pending_spaces.clear();
            }
            out.push(ch);
            saw_dim = true;
            continue;
        }

        // Non-dim character
        if ch == ' ' || ch == '\u{a0}' {
            if saw_dim {
                pending_spaces.push(' ');
                if pending_spaces.len() > 2 {
                    // Wide gap after dim text (e.g. trailing padding or right-aligned hint).
                    break;
                }
            } else if first_reverse_char.is_some() {
                // Reverse-video char followed by non-dim space is not a suggestion.
                return None;
            }
            continue;
        }

        // Visible non-dim text
        if !saw_dim {
            // User typed normal text on the prompt line.
            return None;
        }
        // If there was a space gap before non-dim text (e.g., an inline hint
        // on the right), keep the dim suggestion we already collected; if
        // non-dim text is immediately glued to dim text, treat as non-suggestion.
        if pending_spaces.is_empty() {
            return None;
        }
        break;
    }

    if !saw_dim {
        return None;
    }

    let trimmed = out.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Extract a wrapped continuation line inside the `────` input box.
/// Wrapped lines in Claude Code are indented by 2 spaces (`  \x1b[2m...`).
fn extract_wrapped_continuation(line: &str) -> Option<String> {
    let trimmed_start = line.trim_start_matches([' ', '\u{a0}']);
    let indent_chars = line[..line.len() - trimmed_start.len()].chars().count();
    if indent_chars == 0 || indent_chars > 4 {
        return None;
    }
    extract_dim_suggestion_line(trimmed_start, false)
}

/// Non-suggestion UI hints Claude Code renders in dim text on the `❯` prompt.
fn is_placeholder_hint(text: &str) -> bool {
    text.starts_with("Try \"")
        || text.starts_with("Try \u{201c}")
        || text.eq_ignore_ascii_case("Press up to edit queued messages")
}

impl Default for SuggestionTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl SuggestionTracker {
    pub fn new() -> Self {
        Self { current: None }
    }

    /// Clear the current suggestion (e.g., when state leaves ready/complete).
    /// Returns `true` if a suggestion was cleared.
    pub fn clear(&mut self) -> bool {
        self.current.take().is_some()
    }

    /// Get the current suggestion text.
    pub fn current(&self) -> Option<&str> {
        self.current.as_deref()
    }

    /// Parse suggestion from vt100 screen content (`rows_formatted` output).
    ///
    /// Returns `true` if the tracked suggestion changed (appeared, updated, or cleared).
    pub fn parse_screen(&mut self, screen: &str) -> bool {
        let normalized = expand_cursor_forward(screen);
        let lines: Vec<&str> = normalized.lines().collect();

        // Find the bottom-most active `❯` input prompt line.
        let active_prompt = lines
            .iter()
            .enumerate()
            .rev()
            .find_map(|(idx, line)| strip_active_prompt_prefix(line).map(|after| (idx, after)));

        let Some((prompt_idx, after_prompt)) = active_prompt else {
            // No active prompt visible (e.g., scrolled off during thinking): keep state.
            return false;
        };

        let mut extracted = extract_dim_suggestion_line(after_prompt, true);

        // If the suggestion wrapped onto following lines inside the `────` box,
        // join those continuation lines only when closed by a divider line.
        if let Some(ref mut suggestion) = extracted {
            let mut continuations = Vec::new();
            let mut closed_by_divider = false;
            for line in &lines[prompt_idx + 1..] {
                if is_divider_line(line) {
                    closed_by_divider = true;
                    break;
                }
                if let Some(part) = extract_wrapped_continuation(line) {
                    continuations.push(part);
                } else {
                    break;
                }
            }
            if closed_by_divider && !continuations.is_empty() {
                for part in continuations {
                    suggestion.push(' ');
                    suggestion.push_str(&part);
                }
            }
        }

        let next = extracted.filter(|text| !is_placeholder_hint(text));
        if self.current != next {
            self.current = next;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_hardware_cursor_dim_suggestion() {
        let mut tracker = SuggestionTracker::new();
        // Real vt100 rows_formatted() output captured from Claude Code v2.1.335
        let screen = "\x1b[38;5;244m────────────────────────────────────────\x1b[0m\n\
                      ❯\u{a0}\x1b[2mRun it\x1b[0m\n\
                      \x1b[38;5;244m────────────────────────────────────────\x1b[0m\n";
        assert!(tracker.parse_screen(screen));
        assert_eq!(tracker.current(), Some("Run it"));
        // Unchanged screen returns false
        assert!(!tracker.parse_screen(screen));
    }

    #[test]
    fn detects_cursor_forward_spaces_in_dim_suggestion() {
        let mut tracker = SuggestionTracker::new();
        let screen = "❯\u{a0}\x1b[2mcommit\x1b[Cand\x1b[Cpush\x1b[Cit\x1b[0m\n";
        assert!(tracker.parse_screen(screen));
        assert_eq!(tracker.current(), Some("commit and push it"));
    }

    #[test]
    fn detects_per_word_dim_spans() {
        let mut tracker = SuggestionTracker::new();
        let screen = "\x1b[39m❯\u{a0}\x1b[2mrun\x1b[0m \x1b[2mcargo\x1b[0m \x1b[2mtest\x1b[0m\n";
        assert!(tracker.parse_screen(screen));
        assert_eq!(tracker.current(), Some("run cargo test"));
    }

    #[test]
    fn detects_wrapped_multiline_suggestion_in_input_box() {
        let mut tracker = SuggestionTracker::new();
        let screen = concat!(
            "\x1b[38;5;244m────────────────────────────────────────\x1b[0m\n",
            "❯\u{a0}\x1b[2mRun cargo test and then commit\x1b[0m\n",
            "\x1b[2C\x1b[2mthe updated parser\x1b[0m\n",
            "\x1b[38;5;244m────────────────────────────────────────\x1b[0m\n",
        );
        assert!(tracker.parse_screen(screen));
        assert_eq!(
            tracker.current(),
            Some("Run cargo test and then commit the updated parser")
        );
    }

    #[test]
    fn detects_legacy_reverse_video_cursor_formats() {
        let mut tracker = SuggestionTracker::new();
        // Combined vt100 SGR with cursor-forward spaces
        let vt100_screen = "❯\u{a0}\x1b[7mR\x1b[2;27mun\x1b[Cthe\x1b[Ctests\x1b[0m";
        assert!(tracker.parse_screen(vt100_screen));
        assert_eq!(tracker.current(), Some("Run the tests"));

        // Separate raw SGR format
        let separate = "❯ \x1b[7mP\x1b[27m\x1b[2mush it\x1b[22m";
        assert!(tracker.parse_screen(separate));
        assert_eq!(tracker.current(), Some("Push it"));
    }

    #[test]
    fn skips_startup_try_placeholders() {
        let mut tracker = SuggestionTracker::new();
        // Real vt100 capture from Claude Code startup
        let screen = "❯\u{a0}\x1b[2mTry\x1b[C\"create\x1b[Ca\x1b[Cutil\x1b[Clogging.py\x1b[Cthat…\"\x1b[0m\n";
        assert!(!tracker.parse_screen(screen));
        assert_eq!(tracker.current(), None);

        // Legacy reverse-video Try placeholder is also skipped
        let legacy = "❯\u{a0}\x1b[7mT\x1b[2;27mry \"fix lint errors\"\x1b[m";
        assert!(!tracker.parse_screen(legacy));
        assert_eq!(tracker.current(), None);
    }

    #[test]
    fn skips_queued_messages_hint() {
        let mut tracker = SuggestionTracker::new();
        let screen = "\x1b[38;2;153;153;153m❯\u{a0}\x1b[39m\x1b[2mPress up to edit queued messages\x1b[22m\n";
        assert!(!tracker.parse_screen(screen));
        assert_eq!(tracker.current(), None);
    }

    #[test]
    fn clears_when_user_types_plain_text_or_accepts_with_tab() {
        let mut tracker = SuggestionTracker::new();
        assert!(tracker.parse_screen("❯\u{a0}\x1b[2mRun it\x1b[0m\n"));
        assert_eq!(tracker.current(), Some("Run it"));

        // Real capture after pressing Tab (no ANSI escape before text!)
        assert!(tracker.parse_screen("❯\u{a0}Run it\x1b[0m\n"));
        assert_eq!(tracker.current(), None);
    }

    #[test]
    fn clears_on_empty_prompt_and_legacy_empty_cursor() {
        let mut tracker = SuggestionTracker::new();
        assert!(tracker.parse_screen("❯\u{a0}\x1b[2mdelete it\x1b[0m\n"));
        assert_eq!(tracker.current(), Some("delete it"));

        assert!(tracker.parse_screen("❯\u{a0}\x1b[0m\n"));
        assert_eq!(tracker.current(), None);

        assert!(tracker.parse_screen("❯\u{a0}\x1b[2mpush it\x1b[0m\n"));
        assert!(tracker.parse_screen("❯ \x1b[39;7m \x1b[27m   \n"));
        assert_eq!(tracker.current(), None);
    }

    #[test]
    fn uses_bottom_active_prompt_over_history_and_prose() {
        let mut tracker = SuggestionTracker::new();
        // Real screen layout with previous submitted prompts, prose mentioning ❯,
        // and the active prompt box at the bottom.
        let screen = "\x1b[38;5;246;48;5;237m❯ \x1b[38;5;231mWrite a script\x1b[39m\x1b[0m\n\
                      \x1b[2C\x1b[38;5;153m❯\x1b[C\x1b[mprompt text\x1b[0m\n\
                      \x1b[38;5;244m────────────────────────────────────────\x1b[0m\n\
                      ❯\u{a0}\x1b[2mdelete it\x1b[0m\n\
                      \x1b[38;5;244m────────────────────────────────────────\x1b[0m\n";
        assert!(tracker.parse_screen(screen));
        assert_eq!(tracker.current(), Some("delete it"));
    }

    #[test]
    fn ignores_truecolor_parameter_two_in_typed_text() {
        let mut tracker = SuggestionTracker::new();
        // `38;2;255;255;255` has a `2` for RGB mode — must not be treated as dim!
        let screen = "❯ \x1b[38;2;255;255;255mhello world\x1b[0m\n";
        assert!(!tracker.parse_screen(screen));
        assert_eq!(tracker.current(), None);
    }

    #[test]
    fn ignores_right_aligned_hint_after_wide_gap() {
        let mut tracker = SuggestionTracker::new();
        let screen = "❯\u{a0}\x1b[2mRun it\x1b[0m\x1b[20C\x1b[2m↵ send\x1b[0m\n";
        assert!(tracker.parse_screen(screen));
        assert_eq!(tracker.current(), Some("Run it"));
    }

    #[test]
    fn preserves_suggestion_when_only_history_prompt_is_on_screen() {
        let mut tracker = SuggestionTracker::new();
        assert!(tracker.parse_screen("❯\u{a0}\x1b[2mRun it\x1b[0m\n"));
        assert_eq!(tracker.current(), Some("Run it"));

        // Screen with submitted history prompt (has background 48;5;237) and thinking output,
        // no active input prompt.
        let thinking = "\x1b[38;5;246;48;5;237m❯ \x1b[38;5;231mPrevious prompt\x1b[39m\x1b[0m\n\
                        \x1b[38;2;78;186;101m⏺\x1b[m Working on it...\x1b[0m\n";
        assert!(!tracker.parse_screen(thinking));
        assert_eq!(tracker.current(), Some("Run it"));
    }

    #[test]
    fn clear_returns_whether_suggestion_existed() {
        let mut tracker = SuggestionTracker::new();
        assert!(!tracker.clear());
        tracker.parse_screen("❯\u{a0}\x1b[2mRun it\x1b[0m\n");
        assert!(tracker.clear());
        assert_eq!(tracker.current(), None);
        assert!(!tracker.clear());
    }
}
