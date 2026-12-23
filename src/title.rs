//! Session title helpers.
//!
//! Native OSC titles, recap-generated titles, and provider markers for
//! Claude, Codex, opencode, Grok, and Antigravity.

use crate::platforms::PlatformKind;
use crate::pr::SessionPr;

/// Marker prefixed to Codex session titles.
pub const CODEX_TITLE_MARKER: &str = "⟁  ";
/// Marker prefixed to Claude session titles.
pub const CLAUDE_TITLE_MARKER: &str = "ᛝ  ";
/// Marker prefixed to opencode session titles.
pub const OPENCODE_TITLE_MARKER: &str = "▣  ";
/// Marker prefixed to Grok session titles.
pub const GROK_TITLE_MARKER: &str = "↯  ";
/// Marker prefixed to Antigravity session titles.
pub const ANTIGRAVITY_TITLE_MARKER: &str = "⋀  ";

pub(crate) const fn provider_title_marker(platform: PlatformKind) -> &'static str {
    match platform {
        PlatformKind::Claude => CLAUDE_TITLE_MARKER,
        PlatformKind::Codex => CODEX_TITLE_MARKER,
        PlatformKind::Opencode => OPENCODE_TITLE_MARKER,
        PlatformKind::Grok => GROK_TITLE_MARKER,
        PlatformKind::Antigravity => ANTIGRAVITY_TITLE_MARKER,
    }
}

/// Fallback status-bar title shown until the assistant or recap supplies one,
/// carrying the agent's single-character marker (matching Claude's `ᛝ  Claude Code`).
pub(crate) const fn default_platform_title(platform: PlatformKind) -> &'static str {
    match platform {
        PlatformKind::Claude => "ᛝ  Claude Code",
        PlatformKind::Codex => "⟁  Codex",
        PlatformKind::Opencode => "▣  opencode",
        PlatformKind::Grok => "↯  Grok",
        PlatformKind::Antigravity => "⋀  Antigravity",
    }
}

/// Word budget for a generated title.
const MAX_TITLE_WORDS: usize = 6;

/// Normalize the recap model's title into a clean, bounded single line.
pub(crate) fn clean_generated_title(text: &str) -> String {
    for raw in text.lines() {
        let line = raw
            .trim()
            .trim_matches(|c: char| c == '"' || c == '\'' || c == '`')
            .trim_end_matches(['.', '!', ',', ':', ';'])
            .trim();
        if line.is_empty() {
            continue;
        }
        return line
            .split_whitespace()
            .take(MAX_TITLE_WORDS)
            .collect::<Vec<_>>()
            .join(" ");
    }
    String::new()
}

/// Remove a provider marker while accepting one- and two-space variants.
pub(crate) fn strip_provider_title_marker(title: &str) -> &str {
    for marker in [
        CODEX_TITLE_MARKER,
        CLAUDE_TITLE_MARKER,
        OPENCODE_TITLE_MARKER,
        GROK_TITLE_MARKER,
        ANTIGRAVITY_TITLE_MARKER,
        "⟁ ",
        "ᛝ ",
        "▣ ",
        "↯ ",
        "⋀ ",
        "✦  ",
        "✦ ",
        "✧  ",
        "✧ ",
    ] {
        if let Some(title) = title.strip_prefix(marker) {
            return title;
        }
    }
    title
}

/// Identify the provider encoded by a current or legacy title marker.
pub(crate) fn marked_title_platform(title: &str) -> Option<PlatformKind> {
    if title.starts_with('✧') {
        return Some(PlatformKind::Antigravity);
    }
    [
        PlatformKind::Codex,
        PlatformKind::Claude,
        PlatformKind::Grok,
        PlatformKind::Opencode,
        PlatformKind::Antigravity,
    ]
    .into_iter()
    .find(|platform| title.starts_with(provider_title_marker(*platform).trim_end()))
}

/// Build a marker from the platforms that actually appear, in a stable
/// order: Claude, Codex, Grok, opencode, Antigravity. One platform returns its
/// usual marker; several concatenate the symbols and a trailing double space.
pub(crate) fn combined_provider_title_marker(
    platforms: impl IntoIterator<Item = PlatformKind>,
) -> String {
    let order = [
        PlatformKind::Claude,
        PlatformKind::Codex,
        PlatformKind::Grok,
        PlatformKind::Opencode,
        PlatformKind::Antigravity,
    ];
    let mut seen = [false; 5];
    for platform in platforms {
        if let Some(index) = order.iter().position(|item| *item == platform) {
            seen[index] = true;
        }
    }
    let mut symbols = String::new();
    for (index, platform) in order.iter().enumerate() {
        if seen[index] {
            symbols.push_str(provider_title_marker(*platform).trim());
        }
    }
    if symbols.is_empty() {
        String::new()
    } else {
        format!("{symbols}  ")
    }
}

/// Prefix one normalized title with its provider marker.
pub(crate) fn mark_provider_title(platform: PlatformKind, title: &str) -> String {
    format!(
        "{}{}",
        provider_title_marker(platform),
        strip_provider_title_marker(title)
    )
}

/// Choose the title shown by Crabigator without allowing generated recap
/// titles to replace Claude Code's native OSC title.
pub(crate) fn display_title(
    platform: PlatformKind,
    native_title: Option<&str>,
    recap_title: Option<&str>,
) -> Option<String> {
    let native_title = native_title
        .map(strip_provider_title_marker)
        .filter(|title| !title.is_empty());
    let recap_title = recap_title
        .map(strip_provider_title_marker)
        .filter(|title| !title.is_empty());
    let title = match platform {
        PlatformKind::Claude => native_title,
        PlatformKind::Codex => recap_title.or(native_title).map(codex_conversation_title),
        // opencode titles its sessions natively. Antigravity's OSC title leads
        // with `Antigravity CLI · ` (and optional `⚑ N needs you · `), and
        // Grok's OSC title is a live status line (`Running: grep - prompt - grok`);
        // keep only the conversation title so the board does not bounce.
        PlatformKind::Opencode => native_title.or(recap_title),
        PlatformKind::Antigravity => antigravity_stable_osc_title(native_title).or(recap_title),
        PlatformKind::Grok => grok_stable_osc_title(native_title).or(recap_title),
    };
    title.map(|title| mark_provider_title(platform, title))
}

fn grok_osc_is_status(text: &str) -> bool {
    let text = text.trim();
    let lower = text.to_ascii_lowercase();
    lower.starts_with("waiting for response")
        || lower.starts_with("thinking")
        || lower.starts_with("responding")
        || lower.starts_with("preparing ")
        || lower.starts_with("running:")
        || lower.starts_with("writing edit")
        || lower.starts_with("updating todo")
}

/// Pull the stable prompt out of a Grok OSC title, or `None` when the title
/// is only a live status (`Thinking`, `Running: grep`, …).
pub(crate) fn grok_stable_osc_title(native: Option<&str>) -> Option<&str> {
    let text = native?.trim();
    if text.is_empty() {
        return None;
    }
    let text = text
        .strip_suffix(" - grok")
        .or_else(|| text.strip_suffix(" - Grok"))
        .unwrap_or(text)
        .trim();
    let text = text.strip_prefix("- ").unwrap_or(text).trim();
    if text.is_empty() || matches!(text, "Grok" | "grok" | "Grok Build" | "grok build") {
        return None;
    }
    if let Some((status, prompt)) = text.rsplit_once(" - ") {
        let prompt = prompt.trim();
        if !prompt.is_empty() && grok_osc_is_status(status) {
            return Some(prompt);
        }
    }
    if grok_osc_is_status(text) {
        return None;
    }
    Some(text)
}

/// Pull the conversation title out of an Antigravity CLI OSC title, or `None`
/// when the title is only the bare app name or a live status
/// (`Antigravity CLI`, `⚑ 1 needs you · Antigravity CLI`, …).
pub(crate) fn antigravity_stable_osc_title(native: Option<&str>) -> Option<&str> {
    let text = strip_provider_title_marker(native?).trim();
    if text.is_empty() {
        return None;
    }
    let text = if let Some((first, after_first)) = text.split_once('·') {
        if first.trim().eq_ignore_ascii_case("Antigravity CLI") {
            after_first.trim()
        } else if let Some((second, after_second)) = after_first.split_once('·') {
            if second.trim().eq_ignore_ascii_case("Antigravity CLI") {
                after_second.trim()
            } else {
                text
            }
        } else if after_first.trim().eq_ignore_ascii_case("Antigravity CLI") {
            return None;
        } else {
            text
        }
    } else {
        text
    };
    if text.is_empty()
        || text.eq_ignore_ascii_case("Antigravity CLI")
        || text.eq_ignore_ascii_case("Antigravity")
    {
        return None;
    }
    Some(text)
}

/// Codex blinks a status prefix while it waits. It is not part of the thread name.
fn codex_conversation_title(title: &str) -> &str {
    title
        .strip_prefix("[ ! ] Action Required | ")
        .or_else(|| title.strip_prefix("[ . ] Action Required | "))
        .unwrap_or(title)
}

/// Strip the provider marker and any platform-specific OSC chrome (such as
/// Antigravity's `Antigravity CLI · ` prefix) to obtain the plain title text.
pub(crate) fn plain_session_title(platform: PlatformKind, title: &str) -> &str {
    match platform {
        PlatformKind::Codex => codex_conversation_title(strip_provider_title_marker(title).trim()),
        PlatformKind::Antigravity => antigravity_stable_osc_title(Some(title)).unwrap_or(""),
        _ => strip_provider_title_marker(title).trim(),
    }
}

/// Normalize a stored or mirrored session title (from an older running session
/// or cloud record) while keeping its provider marker intact.
pub(crate) fn clean_stored_session_title(platform: PlatformKind, title: &str) -> String {
    match platform {
        PlatformKind::Codex => {
            let raw = strip_provider_title_marker(title);
            let clean = codex_conversation_title(raw);
            if clean == raw {
                title.to_owned()
            } else if raw == title {
                clean.to_owned()
            } else {
                mark_provider_title(platform, clean)
            }
        }
        PlatformKind::Antigravity => antigravity_stable_osc_title(Some(title))
            .map(|plain| mark_provider_title(platform, plain))
            .unwrap_or_default(),
        _ => title.to_string(),
    }
}

/// The two title levels shown for one session: the assistant's own title
/// and a primary PR. The changes widget shows the session title with the
/// PR underneath. The identity chip sits alone on the right edge.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct SessionTitleHierarchy<'a> {
    pub(crate) official_pr: Option<&'a SessionPr>,
    pub(crate) generated_title: Option<&'a str>,
}

impl SessionTitleHierarchy<'_> {
    pub(crate) fn row_count(self) -> u16 {
        u16::from(self.official_pr.is_some()) + u16::from(self.generated_title.is_some())
    }
}

/// Choose the most recently mentioned enriched primary PR. The refresh time
/// and PR number make the result deterministic when mention times tie.
fn pick_official_pr(prs: &[SessionPr]) -> Option<&SessionPr> {
    prs.iter()
        .filter(|pr| pr.primary && !pr.dismissed && !pr.title.trim().is_empty())
        .max_by_key(|pr| (pr.last_mentioned_at, pr.refreshed_at, pr.number))
}

/// Build the display hierarchy while avoiding a repeated subtitle when the
/// generated title already matches the PR title.
pub(crate) fn session_title_hierarchy<'a>(
    prs: &'a [SessionPr],
    generated_title: Option<&'a str>,
) -> SessionTitleHierarchy<'a> {
    let official_pr = pick_official_pr(prs);
    let generated_title = generated_title
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .filter(|title| {
            official_pr
                .is_none_or(|pr| strip_provider_title_marker(title).trim() != pr.title.trim())
        });
    SessionTitleHierarchy {
        official_pr,
        generated_title,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_title_bounds_words_and_strips_decoration() {
        assert_eq!(
            clean_generated_title("\"Refactor The Title Rendering Path Now Please\"."),
            "Refactor The Title Rendering Path Now"
        );
        assert_eq!(
            clean_generated_title("```\nFix Branch Truncation\n```"),
            "Fix Branch Truncation"
        );
        assert_eq!(
            clean_generated_title("Add Dashboard Auth Flow"),
            "Add Dashboard Auth Flow"
        );
    }

    #[test]
    fn codex_action_status_is_not_a_conversation_title() {
        for flag in ["!", "."] {
            let name = format!("[ {flag} ] Action Required | Run tests | crabigator");
            let marked = format!("⟁  {name}");
            assert_eq!(
                display_title(PlatformKind::Codex, Some(&marked), None).as_deref(),
                Some("⟁  Run tests | crabigator")
            );
            assert_eq!(
                clean_stored_session_title(PlatformKind::Codex, &marked),
                "⟁  Run tests | crabigator"
            );
            assert_eq!(
                plain_session_title(PlatformKind::Codex, &marked),
                "Run tests | crabigator"
            );
        }
        assert_eq!(
            plain_session_title(PlatformKind::Codex, "Review Action Required | docs"),
            "Review Action Required | docs"
        );
    }

    #[test]
    fn provider_markers_distinguish_codex_and_claude_titles() {
        assert_eq!(
            display_title(
                PlatformKind::Codex,
                Some("crabigator"),
                Some("Track Slack Threads")
            )
            .as_deref(),
            Some("⟁  Track Slack Threads")
        );
        assert_eq!(
            display_title(PlatformKind::Codex, Some("Codex CLI"), None).as_deref(),
            Some("⟁  Codex CLI")
        );
        assert_eq!(
            display_title(PlatformKind::Codex, Some("Codex CLI"), Some("⟁  ")).as_deref(),
            Some("⟁  Codex CLI")
        );
        assert_eq!(
            display_title(
                PlatformKind::Claude,
                Some("Native Claude Title"),
                Some("Ignored Recap Title")
            )
            .as_deref(),
            Some("ᛝ  Native Claude Title")
        );
    }

    #[test]
    fn provider_marker_stripping_accepts_both_providers_and_spacing() {
        assert_eq!(strip_provider_title_marker("⟁ Old Title"), "Old Title");
        assert_eq!(strip_provider_title_marker("⟁  New Title"), "New Title");
        assert_eq!(strip_provider_title_marker("ᛝ Old Title"), "Old Title");
        assert_eq!(strip_provider_title_marker("ᛝ  New Title"), "New Title");
        assert_eq!(
            marked_title_platform("⟁ Existing Title"),
            Some(PlatformKind::Codex)
        );
        assert_eq!(
            marked_title_platform("ᛝ  Existing Title"),
            Some(PlatformKind::Claude)
        );
        assert_eq!(
            strip_provider_title_marker("⟁Native Title"),
            "⟁Native Title"
        );
        assert_eq!(strip_provider_title_marker("Native Title"), "Native Title");
        assert_eq!(strip_provider_title_marker("↯  Grok Title"), "Grok Title");
        assert_eq!(strip_provider_title_marker("✦  Grok Title"), "Grok Title");
        assert_eq!(
            marked_title_platform("↯ Existing Title"),
            Some(PlatformKind::Grok)
        );
        assert_eq!(
            strip_provider_title_marker("⋀  Antigravity Title"),
            "Antigravity Title"
        );
        assert_eq!(
            strip_provider_title_marker("⋀ Antigravity Title"),
            "Antigravity Title"
        );
        assert_eq!(
            strip_provider_title_marker("✧  Legacy Antigravity Title"),
            "Legacy Antigravity Title"
        );
        assert_eq!(
            marked_title_platform("⋀ Existing Title"),
            Some(PlatformKind::Antigravity)
        );
        assert_eq!(
            marked_title_platform("✧ Legacy Title"),
            Some(PlatformKind::Antigravity)
        );
    }

    #[test]
    fn antigravity_uses_logical_and_marker() {
        assert_eq!(
            display_title(
                PlatformKind::Antigravity,
                Some("Add Antigravity support"),
                Some("Ignored Recap")
            )
            .as_deref(),
            Some("⋀  Add Antigravity support")
        );
        assert_eq!(
            display_title(PlatformKind::Antigravity, None, Some("Recap Title")).as_deref(),
            Some("⋀  Recap Title")
        );
    }

    #[test]
    fn antigravity_strips_cli_prefix_and_status_banner() {
        assert_eq!(
            antigravity_stable_osc_title(Some(
                "Antigravity CLI · Investigate NewsBlur Reddit RSS Feeds"
            )),
            Some("Investigate NewsBlur Reddit RSS Feeds")
        );
        assert_eq!(
            antigravity_stable_osc_title(Some(
                "⋀  ⚑ 1 needs you · Antigravity CLI · Cross-Platform Notification Syncing Fix"
            )),
            Some("Cross-Platform Notification Syncing Fix")
        );
        assert_eq!(
            antigravity_stable_osc_title(Some("Antigravity CLI · Redesign · Phase 2")),
            Some("Redesign · Phase 2")
        );
        assert_eq!(
            antigravity_stable_osc_title(Some("Fix Antigravity CLI rendering bug")),
            Some("Fix Antigravity CLI rendering bug")
        );
        assert_eq!(
            antigravity_stable_osc_title(Some("Fix Antigravity CLI · rendering bug")),
            Some("Fix Antigravity CLI · rendering bug")
        );
        assert_eq!(antigravity_stable_osc_title(Some("Antigravity CLI")), None);
        assert_eq!(
            antigravity_stable_osc_title(Some("⚑ 1 needs you · Antigravity CLI")),
            None
        );
        assert_eq!(
            display_title(
                PlatformKind::Antigravity,
                Some("Antigravity CLI · Redesigning App Style Presets"),
                Some("Ignored Recap")
            )
            .as_deref(),
            Some("⋀  Redesigning App Style Presets")
        );
        assert_eq!(
            display_title(
                PlatformKind::Antigravity,
                Some("⚑ 1 needs you · Antigravity CLI"),
                Some("Recap Fallback")
            )
            .as_deref(),
            Some("⋀  Recap Fallback")
        );
        assert_eq!(
            clean_stored_session_title(
                PlatformKind::Antigravity,
                "⋀  Antigravity CLI · Mobile Homepage Copy Variants"
            ),
            "⋀  Mobile Homepage Copy Variants"
        );
        assert_eq!(
            plain_session_title(
                PlatformKind::Antigravity,
                "⋀  ⚑ 1 needs you · Antigravity CLI · Mobile Homepage Copy Variants"
            ),
            "Mobile Homepage Copy Variants"
        );
    }

    #[test]
    fn grok_prefers_native_title() {
        assert_eq!(
            display_title(
                PlatformKind::Grok,
                Some("Add Grok support"),
                Some("Ignored Recap")
            )
            .as_deref(),
            Some("↯  Add Grok support")
        );
        assert_eq!(
            display_title(PlatformKind::Grok, None, Some("Recap Title")).as_deref(),
            Some("↯  Recap Title")
        );
    }

    #[test]
    fn grok_keeps_the_prompt_and_drops_live_status() {
        assert_eq!(
            grok_stable_osc_title(Some(
                "Running: grep - Add an option up to the keyboard on the …"
            )),
            Some("Add an option up to the keyboard on the …")
        );
        assert_eq!(
            grok_stable_osc_title(Some(
                "- Thinking - Codex-only Option+Up dashboard keyboard …"
            )),
            Some("Codex-only Option+Up dashboard keyboard …")
        );
        assert_eq!(grok_stable_osc_title(Some("Waiting for response…")), None);
        assert_eq!(grok_stable_osc_title(Some("Preparing grep (2)…")), None);
        assert_eq!(
            display_title(
                PlatformKind::Grok,
                Some("- Running: grep - Add an option up to the keyboard - grok"),
                Some("Ignored Recap")
            )
            .as_deref(),
            Some("↯  Add an option up to the keyboard")
        );
        assert_eq!(
            display_title(PlatformKind::Grok, Some("Thinking"), Some("Recap Title")).as_deref(),
            Some("↯  Recap Title")
        );
    }

    #[test]
    fn combined_markers_follow_stable_platform_order() {
        assert_eq!(
            combined_provider_title_marker([PlatformKind::Codex, PlatformKind::Claude]),
            "ᛝ⟁  "
        );
        assert_eq!(combined_provider_title_marker([PlatformKind::Grok]), "↯  ");
        assert_eq!(
            combined_provider_title_marker([
                PlatformKind::Antigravity,
                PlatformKind::Opencode,
                PlatformKind::Grok,
                PlatformKind::Claude
            ]),
            "ᛝ↯▣⋀  "
        );
    }

    #[test]
    fn latest_primary_pr_becomes_the_official_title() {
        let mut older = SessionPr::test_stub(8, "o", "repo");
        older.primary = true;
        older.title = "Older official title".to_string();
        older.last_mentioned_at = 100;

        let mut newer = SessionPr::test_stub(9, "o", "repo");
        newer.primary = true;
        newer.title = "Newer official title".to_string();
        newer.last_mentioned_at = 200;

        let mut dismissed = SessionPr::test_stub(10, "o", "repo");
        dismissed.primary = true;
        dismissed.dismissed = true;
        dismissed.title = "Dismissed title".to_string();
        dismissed.last_mentioned_at = 300;

        let prs = [older, newer, dismissed];
        let titles = session_title_hierarchy(&prs, Some("⟁  Automatic title"));
        assert_eq!(
            titles.official_pr.map(|pr| (pr.number, pr.title.trim())),
            Some((9, "Newer official title"))
        );
        assert_eq!(titles.generated_title, Some("⟁  Automatic title"));
        assert_eq!(titles.row_count(), 2);
    }

    #[test]
    fn generated_title_is_the_fallback_and_is_not_repeated() {
        let no_prs = session_title_hierarchy(&[], Some("ᛝ  Automatic title"));
        assert_eq!(no_prs.official_pr, None);
        assert_eq!(no_prs.generated_title, Some("ᛝ  Automatic title"));

        let mut pr = SessionPr::test_stub(9, "o", "repo");
        pr.primary = true;
        pr.title = "Same title".to_string();
        let prs = [pr];
        let same = session_title_hierarchy(&prs, Some("⟁  Same title"));
        assert_eq!(
            same.official_pr.map(|pr| (pr.number, pr.title.trim())),
            Some((9, "Same title"))
        );
        assert_eq!(same.generated_title, None);
        assert_eq!(same.row_count(), 1);
    }

    #[test]
    fn default_platform_titles_carry_each_agents_marker() {
        for platform in [
            PlatformKind::Claude,
            PlatformKind::Codex,
            PlatformKind::Opencode,
            PlatformKind::Grok,
            PlatformKind::Antigravity,
        ] {
            let title = default_platform_title(platform);
            assert!(
                title.starts_with(provider_title_marker(platform)),
                "expected {title:?} to start with {:?}",
                provider_title_marker(platform)
            );
            assert!(!strip_provider_title_marker(title).is_empty());
        }
        assert_eq!(
            default_platform_title(PlatformKind::Antigravity),
            "⋀  Antigravity"
        );
    }
}
