//! Stats widget - displays session statistics
//!
//! Shows session state, duration, messages, tool calls, compressions, and cloud status.

use std::time::{SystemTime, UNIX_EPOCH};

use super::sparkline::render_sparkline;
use super::time::{format_duration_compact, format_elapsed_age};
use super::utils::strip_ansi_len;
use super::{COMPLETION_ICON, PROMPT_ICON};
use crate::cloud::CloudStatus;
use crate::hooks::SessionStats;
use crate::platforms::{ContextUsage, SessionState};
use crate::session_mark::SessionMark;
use crate::terminal::escape::{self, bg, color, fg, RESET, RESET_UNDERLINE, UNDERLINE};
use crate::ui::cooldown::{tint_text, Tint};

/// Braille spinner frames for the thinking animation
const THROBBER: &[char] = &['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'];
const CORE_STATS_ROWS: u16 = 7;
const COMPACT_STATS_ROWS: u16 = 4;

/// Get current throbber frame index based on time (for hash comparison)
pub fn throbber_frame_index() -> usize {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    (millis / 100) as usize % THROBBER.len()
}

/// Get throbber character for the current time
fn throbber_char() -> char {
    THROBBER[throbber_frame_index()]
}

/// One-cell session state marker for dense cross-session views.
///
/// Keep these colors and symbols in step with the full state indicator below.
/// The caller supplies the throbber frame so every thinking row in one board
/// frame moves together.
pub(crate) fn session_state_icon(state: SessionState, throbber_frame: usize) -> String {
    let (icon, icon_color) = session_state_glyph(state, throbber_frame);
    format!("{}{}{}", fg(icon_color), icon, RESET)
}

fn session_state_glyph(state: SessionState, throbber_frame: usize) -> (char, u8) {
    match state {
        SessionState::Ready => ('○', color::GRAY),
        SessionState::Thinking => (THROBBER[throbber_frame % THROBBER.len()], color::GREEN),
        SessionState::WaitingOnTasks => ('▤', color::CYAN),
        SessionState::Permission => ('!', color::YELLOW),
        SessionState::Question => ('?', color::ORANGE),
        SessionState::Complete => ('✓', color::PURPLE),
        SessionState::Interrupted => ('⊘', color::RED),
    }
}

/// Width of [`session_state_badge`] in terminal cells.
pub(crate) const STATE_BADGE_WIDTH: usize = 3;

/// The board's state slot: three cells so the states that wait on the user
/// can shout. A question is `»?«` on bright orange and a permission prompt
/// `»!«` on yellow — the status bar's `» ? «` chevrons with a filled
/// background — while every other state centers its quiet icon.
///
/// After a state change the badge sits on a cooldown tint; the two shouting
/// states keep their own backgrounds, which already demand attention.
pub(crate) fn session_state_badge(
    state: SessionState,
    throbber_frame: usize,
    tint: Option<Tint>,
) -> String {
    match state {
        SessionState::Question => shouting_badge('?', color::DARK_ORANGE),
        SessionState::Permission => shouting_badge('!', color::YELLOW),
        // A thinking throbber is the user's own prompt at work; it never
        // wears a tint.
        SessionState::Thinking | SessionState::WaitingOnTasks => quiet_badge(state, throbber_frame),
        _ => match tint {
            Some(tint) => {
                let (icon, icon_color) = session_state_glyph(state, throbber_frame);
                tint_text(&format!(" {icon} "), tint, icon_color)
            }
            None => quiet_badge(state, throbber_frame),
        },
    }
}

/// A state that waits on the user: a chevroned mark on a filled background.
fn shouting_badge(mark: char, background: u8) -> String {
    format!("{}{}»{mark}«{}", bg(background), fg(color::BLACK), RESET)
}

/// Every other state: the plain icon, centered in the slot.
fn quiet_badge(state: SessionState, throbber_frame: usize) -> String {
    format!(" {} ", session_state_icon(state, throbber_frame))
}

/// Calculate idle seconds from idle_since timestamp
fn idle_seconds(idle_since: Option<f64>) -> Option<u64> {
    let since = idle_since?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64();
    let secs = (now - since) as u64;
    if secs >= 60 {
        Some(secs)
    } else {
        None
    }
}

/// Format elapsed time since a timestamp
fn format_elapsed(timestamp: Option<f64>) -> String {
    format_elapsed_age(timestamp)
        .map(|age| format!(" {}", age))
        .unwrap_or_default()
}

/// Format the state indicator for the header row.
///
/// After a state change the indicator sits on a cooldown tint. The waiting
/// states already shout in their own colors and a thinking throbber is the
/// user's own prompt at work, so only the settled states wear the tint.
fn format_state_indicator(state: SessionState, tint: Option<Tint>) -> String {
    let (label, label_color) = match state {
        SessionState::Ready => ("○ Ready", color::GRAY),
        SessionState::Complete => ("✓ Complete", color::PURPLE),
        SessionState::Interrupted => ("⊘ Interrupted", color::RED),
        SessionState::Thinking => {
            return format!("{}{}{}", fg(color::GREEN), throbber_char(), RESET)
        }
        SessionState::WaitingOnTasks => {
            return format!("{}▤ {}{}", fg(color::CYAN), state.label(), RESET)
        }
        SessionState::Permission => return format!("{}» ? «{} Perm", fg(color::YELLOW), RESET),
        SessionState::Question => return format!("{}» ? «{} Ask", fg(color::ORANGE), RESET),
    };
    match tint {
        Some(tint) => tint_text(label, tint, label_color),
        None => format!("{}{label}{}", fg(label_color), RESET),
    }
}

/// Number of content rows the stats widget would render in normal mode,
/// including the header. The Idle row only appears when the session is in
/// an idle state and the idle timer has crossed the 60-second threshold.
fn stats_natural_rows(stats: &SessionStats) -> u16 {
    let is_idle_state = matches!(
        stats.effective_state(),
        SessionState::Complete | SessionState::Question | SessionState::Interrupted
    );
    if is_idle_state && idle_seconds(stats.platform_stats.idle_since).is_some() {
        CORE_STATS_ROWS + 1
    } else {
        CORE_STATS_ROWS
    }
}

/// Use the compact grid whenever the normal stats list would lose a row.
pub fn stats_use_compact_layout(available_rows: u16) -> bool {
    available_rows < CORE_STATS_ROWS
}

/// Number of rows stats will use at the current height.
pub fn stats_render_rows(available_rows: u16, stats: &SessionStats) -> u16 {
    if stats_use_compact_layout(available_rows) {
        COMPACT_STATS_ROWS
    } else {
        stats_natural_rows(stats)
    }
}

/// Number of rows stats needs for the chosen display mode (`Full`, `Minimal`, `Off`).
pub fn stats_mode_render_rows(
    mode: crate::config::StatsMode,
    available_rows: u16,
    stats: &SessionStats,
) -> u16 {
    match mode {
        crate::config::StatsMode::Full => stats_render_rows(available_rows, stats),
        crate::config::StatsMode::Minimal => COMPACT_STATS_ROWS,
        crate::config::StatsMode::Off => 0,
    }
}

/// Render the narrow Minimal Stats mode (state, chip + session time, context or
/// thinking time, compact prompt/completion/tool counts).
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_minimal_stats_rows(
    width: u16,
    height: u16,
    stats: &SessionStats,
    cloud_status: Option<&CloudStatus>,
    is_paired: bool,
    state_tint: Option<Tint>,
    session_mark: SessionMark,
    secondary_attached: bool,
) -> Vec<String> {
    let data_rows = height.saturating_sub(1);
    let inner_width = width.saturating_sub(2) as usize;
    let mut rows = Vec::with_capacity(data_rows as usize);

    for row in 1..=data_rows {
        let content = match row {
            1 => {
                let state = stats.effective_state();
                let mut indicator = format_state_indicator(state, state_tint);
                let mut ind_len = strip_ansi_len(&indicator);
                if ind_len > inner_width {
                    indicator = session_state_icon(state, throbber_frame_index());
                    ind_len = 1;
                }
                let id_prefix = cloud_status
                    .filter(|s| s.connected)
                    .and_then(|s| s.session_id.as_deref())
                    .map(|id| {
                        let short: String = id.chars().take(8).collect();
                        let tint = if is_paired {
                            color::CYAN
                        } else {
                            color::YELLOW
                        };
                        match cloud_status.and_then(|s| s.share_url.as_ref().map(|u| u.as_str())) {
                            Some(url) => format!(
                                "{}{}{}",
                                fg(tint),
                                escape::hyperlink(
                                    url,
                                    &format!("{UNDERLINE}{short}{RESET_UNDERLINE}")
                                ),
                                RESET
                            ),
                            None => format!("{}{short}{RESET}", fg(tint)),
                        }
                    });
                if let Some(left) = id_prefix {
                    let left_len = strip_ansi_len(&left);
                    if left_len + 1 + ind_len <= inner_width {
                        let gap = inner_width - left_len - ind_len;
                        format!("{left}{:gap$}{indicator}", "")
                    } else {
                        indicator
                    }
                } else {
                    indicator
                }
            }
            2 => {
                let value = format!("{}{}{}", fg(color::BLUE), stats.format_work(), RESET);
                session_metric(session_mark, secondary_attached, &value, inner_width)
            }
            3 => {
                if let Some(context) = stats.platform_stats.context {
                    let [label, short, pct] = context_tiers(context);
                    [label, short, pct]
                        .into_iter()
                        .find(|s| strip_ansi_len(s) <= inner_width)
                        .unwrap_or_default()
                } else {
                    let thinking_val = stats.format_thinking().unwrap_or_else(|| "—".to_string());
                    let left = format!("{}◐{}", fg(color::GRAY), RESET);
                    let right = format!("{}{}{}", fg(color::GREEN), thinking_val, RESET);
                    let gap = inner_width
                        .saturating_sub(strip_ansi_len(&left) + strip_ansi_len(&right));
                    format!("{left}{:gap$}{right}", "")
                }
            }
            4 => {
                let p = stats.platform_stats.prompts;
                let c = stats.platform_stats.completions;
                let t = stats.platform_stats.total_tool_calls();
                let left = format!(
                    "{}{PROMPT_ICON}{} {}{p}{} {}{COMPLETION_ICON}{} {}{c}{}",
                    fg(color::GRAY),
                    RESET,
                    fg(color::LIGHT_BLUE),
                    RESET,
                    fg(color::GRAY),
                    RESET,
                    fg(color::LIGHT_BLUE),
                    RESET,
                );
                let right = format!("{}⚒{} {}{t}{}", fg(color::GRAY), RESET, fg(color::CYAN), RESET);
                let left_len = strip_ansi_len(&left);
                let right_len = strip_ansi_len(&right);
                if left_len + 1 + right_len <= inner_width {
                    let gap = inner_width - left_len - right_len;
                    format!("{left}{:gap$}{right}", "")
                } else {
                    left
                }
            }
            _ => String::new(),
        };
        let content_len = strip_ansi_len(&content);
        let pad = inner_width.saturating_sub(content_len);
        let mut line = String::with_capacity(content.len() + pad + 2);
        line.push(' ');
        line.push_str(&content);
        for _ in 0..pad {
            line.push(' ');
        }
        line.push(' ');
        rows.push(line);
    }

    rows
}

/// Pre-render every data row (`1..height`) of the stats widget into exact-width
/// strings (including 1-col left and right margins) for single-pass or
/// differential status bar drawing.
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_stats_rows(
    width: u16,
    height: u16,
    stats: &SessionStats,
    cloud_status: Option<&CloudStatus>,
    is_paired: bool,
    pairing_code: Option<&str>,
    state_tint: Option<Tint>,
    session_mark: SessionMark,
    secondary_attached: bool,
) -> Vec<String> {
    let data_rows = height.saturating_sub(1);
    let compact = stats_use_compact_layout(data_rows);
    let inner_width = width.saturating_sub(2);
    let inner_width_usize = inner_width as usize;
    let mut rows = Vec::with_capacity(data_rows as usize);

    for row in 1..=data_rows {
        let content = if compact {
            draw_compact_row(
                row,
                inner_width,
                stats,
                cloud_status,
                is_paired,
                pairing_code,
                state_tint,
                session_mark,
                secondary_attached,
            )
        } else {
            draw_normal_row(
                row,
                inner_width,
                stats,
                cloud_status,
                is_paired,
                pairing_code,
                state_tint,
                session_mark,
                secondary_attached,
            )
        };
        let content_len = strip_ansi_len(&content);
        let pad = inner_width_usize.saturating_sub(content_len);
        let mut line = String::with_capacity(content.len() + pad + 2);
        line.push(' ');
        line.push_str(&content);
        for _ in 0..pad {
            line.push(' ');
        }
        line.push(' ');
        rows.push(line);
    }
    rows
}

/// Format cloud status as header text.
///
/// No leading space — the widget wrapper applies a uniform 1-col left margin,
/// so an extra space here would push the label in by 2 cols instead of 1.
fn format_cloud_header(
    cloud_status: Option<&CloudStatus>,
    is_paired: bool,
    available: usize,
) -> String {
    let (label, tint) = match cloud_status {
        Some(status) if status.connected => {
            let (label, tint) = if is_paired {
                ("Streaming", color::GREEN)
            } else {
                ("Waiting to pair", color::YELLOW)
            };
            if let Some(id) = &status.session_id {
                let short: String = id.chars().take(8).collect();
                let linked = match &status.share_url {
                    Some(url) => escape::hyperlink(
                        url.as_str(),
                        &format!("{UNDERLINE}{short}{RESET_UNDERLINE}"),
                    ),
                    None => short.clone(),
                };
                let prefix = if label.len() + 1 + short.len() <= available {
                    format!("{}{label} ", fg(tint))
                } else {
                    String::new()
                };
                return format!("{prefix}{}{linked}{RESET}", fg(color::CYAN));
            }
            (label, tint)
        }
        Some(status) if status.reconnect_attempts > 0 => ("Retry", color::ORANGE),
        Some(_) => ("Offline", color::RED),
        None => ("Local", color::GRAY),
    };
    format!("{}{label}{RESET}", fg(tint))
}

/// Build the dim "· <pair-text>" suffix shown next to the streaming label.
/// The leading " · " is rendered outside the OSC hyperlink (per design — the
/// link should only cover the meaningful pair text), and three width tiers
/// degrade gracefully:
///   - **Full**:      ` · Pair: ABC-DEF-GHI` (preferred)
///   - **No label**:  ` · ABC-DEF-GHI`        (drops the "Pair: " prefix)
///   - **Truncated**: ` · ABC-DEF…`           (drops trailing characters,
///     ellipsis on the last cell — the URL still carries the full code)
///
/// Returns `Some((visible_width, ansi_string))` for the widest tier that
/// fits in `available`, or `None` if not even the truncated tier (with at
/// least 2 visible code chars) can fit.
fn build_pair_suffix(code: &str, available: usize) -> Option<(usize, String)> {
    if code.is_empty() {
        return None;
    }
    let url = crate::cloud::CloudEndpoints::cached().dashboard_setup_url(code);
    let dim = fg(color::DARK_GRAY);
    // " · " is 3 visible columns and is rendered *outside* the hyperlink so
    // clicking only triggers on the pair text itself.
    let prefix_visible: usize = 3;
    let prefix = format!(" {}·{} ", dim, RESET);

    let code_chars: Vec<char> = code.chars().collect();
    let code_len = code_chars.len();

    let make = |link_text: String, visible_text_width: usize| -> (usize, String) {
        let inner = format!("{dim}{UNDERLINE}{link_text}{RESET}");
        let linked = escape::hyperlink(&url, &inner);
        let visible_width = prefix_visible + visible_text_width;
        let ansi = format!("{}{}", prefix, linked);
        (visible_width, ansi)
    };

    // Tier 1: " · Pair: <code>"
    let label = "Pair: ";
    let full_text_width = label.chars().count() + code_len;
    if prefix_visible + full_text_width <= available {
        let link_text = format!("{}{}", label, code);
        return Some(make(link_text, full_text_width));
    }

    // Tier 2: " · <code>"
    if prefix_visible + code_len <= available {
        return Some(make(code.to_string(), code_len));
    }

    // Tier 3: " · <truncated…>" — keep at least 2 code chars + ellipsis.
    let max_visible_code = available.saturating_sub(prefix_visible);
    if max_visible_code < 3 {
        return None;
    }
    // Reserve the last cell for the ellipsis; the URL still carries the full
    // code so a click takes the user to the right setup link.
    let keep = max_visible_code - 1;
    let truncated: String = code_chars.iter().take(keep).collect::<String>() + "…";
    let truncated_width = truncated.chars().count();
    Some(make(truncated, truncated_width))
}

/// Keep the public session link and the state visible as the column narrows.
fn stats_header(
    cloud_status: Option<&CloudStatus>,
    is_paired: bool,
    pairing_code: Option<&str>,
    width: usize,
    state: SessionState,
    state_tint: Option<Tint>,
) -> String {
    let mut indicator = format_state_indicator(state, state_tint);
    let mut state_width = strip_ansi_len(&indicator);
    let mut header = format_cloud_header(
        cloud_status,
        is_paired,
        width.saturating_sub(state_width + 1),
    );
    let header_width = strip_ansi_len(&header);
    if header_width + state_width > width {
        indicator = session_state_icon(state, throbber_frame_index());
        state_width = 1;
    }
    if header_width > width {
        return if width > 0 { indicator } else { String::new() };
    }
    if header_width == width {
        return header;
    }
    let mut gap = width - header_width - state_width;
    if let Some((length, suffix)) =
        pairing_code.and_then(|code| build_pair_suffix(code, gap.saturating_sub(2)))
    {
        header.push_str(&suffix);
        gap -= length;
    }
    format!("{header}{:gap$}{indicator}", "")
}

fn compact_metric_cell(labels: &[String], value: &str, width: usize) -> String {
    let value_len = strip_ansi_len(value);
    let value_gap = usize::from(!value.is_empty());
    let label = labels
        .iter()
        .find(|label| strip_ansi_len(label) + value_gap + value_len <= width)
        .unwrap_or_else(|| labels.last().expect("compact metric needs a label"));
    let label_len = strip_ansi_len(label);
    let gap = if value.is_empty() {
        width.saturating_sub(label_len)
    } else {
        width.saturating_sub(label_len + value_len).max(1)
    };

    format!("{}{:gap$}{}", label, "", value, gap = gap)
}

fn compact_elapsed(timestamp: Option<f64>, age_color: u8) -> String {
    format_elapsed_age(timestamp)
        .map(|elapsed| format!("{}{}{}", fg(age_color), elapsed, RESET))
        .unwrap_or_default()
}

fn compact_count_labels(
    icon: &str,
    full_label: &str,
    short_label: &str,
    count: u32,
    count_color: u8,
) -> [String; 3] {
    let label = |text: &str| {
        let space = if text.is_empty() { "" } else { " " };
        format!(
            "{}{icon}{space}{text}{} {}{count}{}",
            fg(color::GRAY),
            RESET,
            fg(count_color),
            RESET,
        )
    };

    [label(full_label), label(short_label), label("")]
}

fn compact_tools_cell(stats: &SessionStats, width: usize) -> String {
    let full_label = format!("{}⚒ Tools{}", fg(color::GRAY), RESET);
    let short_label = format!("{}⚒{}", fg(color::GRAY), RESET);
    let label = if strip_ansi_len(&full_label) + 2 <= width {
        full_label
    } else {
        short_label
    };
    let label_len = strip_ansi_len(&label);
    let gap = usize::from(label_len < width);
    let sparkline_width = width.saturating_sub(label_len + gap);
    let bins = stats.tool_usage_bins(sparkline_width);
    let sparkline = render_sparkline(&bins, sparkline_width);

    format!("{}{:gap$}{}", label, "", sparkline, gap = gap)
}

fn compact_columns(left: String, right: String, width: usize) -> String {
    let content_width = width.saturating_sub(1);
    let left_width = content_width / 2;
    let right_width = content_width.saturating_sub(left_width);
    let left_len = strip_ansi_len(&left);
    let right_len = strip_ansi_len(&right);

    format!(
        "{}{:left_pad$}{}│{}{}{:right_pad$}",
        left,
        "",
        fg(color::DARK_GRAY),
        RESET,
        right,
        "",
        left_pad = left_width.saturating_sub(left_len),
        right_pad = right_width.saturating_sub(right_len),
    )
}

/// Amber chip shown while another terminal is attached to this session.
fn secondary_chip() -> String {
    format!(
        "{}{} secondary {}",
        bg(color::YELLOW),
        fg(color::BLACK),
        RESET
    )
}

/// `◉`, then the identity chip, just left of the word.
fn session_label(mark: SessionMark, word: &str) -> String {
    let bullet = format!("{}◉{RESET}", fg(color::GRAY));
    if word.is_empty() {
        format!("{bullet} {}", mark.chip())
    } else {
        format!("{bullet} {} {}{word}{RESET}", mark.chip(), fg(color::GRAY))
    }
}

/// One session cell, exactly `width` columns when the pieces fit.
///
/// A narrow column drops the work timer before it shortens "Session", so
/// the glyph stays left of the full word. The amber "secondary" chip stays
/// with that word.
fn session_metric(
    mark: SessionMark,
    secondary_attached: bool,
    value: &str,
    width: usize,
) -> String {
    let full = session_label(mark, "Session");
    let short = session_label(mark, "Sess");
    let icon = session_label(mark, "");
    let bases = [full, short, icon];
    let chip = secondary_chip();
    let value_len = strip_ansi_len(value);

    let place = |label: &str, with_value: bool| -> String {
        let label_len = strip_ansi_len(label);
        let used = if with_value { value_len } else { 0 };
        let gap = width.saturating_sub(label_len + used);
        if with_value {
            format!("{label}{empty:gap$}{value}", empty = "")
        } else {
            format!("{label}{empty:gap$}", empty = "")
        }
    };
    let fits = |label: &str, with_value: bool| -> bool {
        let label_len = strip_ansi_len(label);
        if with_value {
            value.is_empty() || label_len + 1 + value_len <= width
        } else {
            label_len <= width
        }
    };

    for base in &bases {
        let label = if secondary_attached {
            format!("{base}{chip}")
        } else {
            base.clone()
        };
        if fits(&label, true) {
            return place(&label, true);
        }
        // Drop the timer before shortening "Session", so the glyph stays
        // next to the full word.
        if fits(&label, false) {
            return place(&label, false);
        }
    }
    let fallback = bases.last().map(String::as_str).unwrap_or("");
    place(fallback, true)
}

/// Draw a row in compact mode (two metrics per row, each with label and value)
#[allow(clippy::too_many_arguments)]
fn draw_compact_row(
    row: u16,
    width: u16,
    stats: &SessionStats,
    cloud_status: Option<&CloudStatus>,
    is_paired: bool,
    pairing_code: Option<&str>,
    state_tint: Option<Tint>,
    session_mark: SessionMark,
    secondary_attached: bool,
) -> String {
    let content_width = (width as usize).saturating_sub(1);
    let left_width = content_width / 2;
    let right_width = content_width.saturating_sub(left_width);

    match row {
        1 => stats_header(
            cloud_status,
            is_paired,
            pairing_code,
            width as usize,
            stats.effective_state(),
            state_tint,
        ),
        2 => {
            let session_value = format!("{}{}{}", fg(color::BLUE), stats.format_work(), RESET);
            let session =
                session_metric(session_mark, secondary_attached, &session_value, left_width);

            let thinking_val = stats.format_thinking().unwrap_or_else(|| "—".to_string());
            let thinking_labels = [
                format!("{}◐ Thinking{}", fg(color::GRAY), RESET),
                format!("{}◐ Thnk{}", fg(color::GRAY), RESET),
                format!("{}◐{}", fg(color::GRAY), RESET),
            ];
            let thinking_value = format!("{}{}{}", fg(color::GREEN), thinking_val, RESET);
            let thinking = compact_metric_cell(&thinking_labels, &thinking_value, right_width);

            compact_columns(session, thinking, width as usize)
        }
        3 => {
            let prompt_labels = compact_count_labels(
                PROMPT_ICON,
                "Prompts",
                "Pmt",
                stats.platform_stats.prompts,
                color::LIGHT_BLUE,
            );
            let prompts = compact_metric_cell(
                &prompt_labels,
                &compact_elapsed(stats.prompts_changed_at, color::ORANGE),
                left_width,
            );
            let completion_labels = compact_count_labels(
                COMPLETION_ICON,
                "Completions",
                "Fin",
                stats.platform_stats.completions,
                color::LIGHT_BLUE,
            );
            let completions = compact_metric_cell(
                &completion_labels,
                &compact_elapsed(stats.completions_changed_at, color::DARK_ORANGE),
                right_width,
            );

            compact_columns(prompts, completions, width as usize)
        }
        4 => {
            let tools = compact_tools_cell(stats, left_width);
            let compaction_labels = compact_count_labels(
                "⊜",
                "Compactions",
                "Cmp",
                stats.platform_stats.compressions,
                color::PINK,
            );
            // The context window takes the timer's place when it fits.
            let context_cell = stats.platform_stats.context.and_then(|context| {
                let [_, short, percent] = context_tiers(context);
                [short, percent].into_iter().find_map(|value| {
                    compaction_labels
                        .iter()
                        .find(|label| {
                            strip_ansi_len(label) + 1 + strip_ansi_len(&value) <= right_width
                        })
                        .map(|label| {
                            compact_metric_cell(std::slice::from_ref(label), &value, right_width)
                        })
                })
            });
            let compactions = context_cell.unwrap_or_else(|| {
                compact_metric_cell(
                    &compaction_labels,
                    &compact_elapsed(stats.compressions_changed_at, color::GRAY),
                    right_width,
                )
            });

            compact_columns(tools, compactions, width as usize)
        }
        _ => String::new(),
    }
}

/// The context window's color: calm, then a warning as it fills (flow's
/// scenes turn blue from 85%).
fn context_color(percent: u64) -> u8 {
    match percent {
        0..=69 => color::LIGHT_BLUE,
        70..=84 => color::YELLOW,
        _ => color::RED,
    }
}

/// `◔ 186k / 1M · 19%`, shortened to `◔ 186k/1M 19%` or `◔ 19%`.
fn context_tiers(context: ContextUsage) -> [String; 3] {
    let value_color = fg(context_color(context.percent()));
    [
        context.label(),
        context.short_label(),
        format!("{}%", context.percent()),
    ]
    .map(|text| format!("{}◔{} {value_color}{text}{RESET}", fg(color::GRAY), RESET))
}

/// The Compactions row. With a context reading the compaction timer moves
/// next to its count and the context window sits on the right, in the
/// widest form that fits; without one the timer stays on the right.
fn compactions_row(stats: &SessionStats, width: usize) -> String {
    let compressions = stats.platform_stats.compressions;
    let count = |word: &str| {
        let timer = if compressions > 0 {
            format!(
                "{}{}{}",
                fg(color::GRAY),
                format_elapsed(stats.compressions_changed_at),
                RESET
            )
        } else {
            String::new()
        };
        let label = format!(
            "{}⊜ {word}{} {}{compressions}{}",
            fg(color::GRAY),
            RESET,
            fg(color::PINK),
            RESET
        );
        (label, timer)
    };
    let spread = |left: &str, right: &str| {
        let gap = width.saturating_sub(strip_ansi_len(left) + strip_ansi_len(right));
        format!("{left}{:gap$}{right}", "")
    };

    if let Some(context) = stats.platform_stats.context {
        let [full, short] = ["Compactions", "Cmp"].map(|word| {
            let (label, timer) = count(word);
            format!("{label}{timer}")
        });
        let [label, short_label, percent] = context_tiers(context);
        // The full word first, as long as the context keeps its numbers.
        let tries = [
            (&full, &label),
            (&full, &short_label),
            (&short, &label),
            (&short, &short_label),
            (&full, &percent),
            (&short, &percent),
        ];
        for (left, right) in tries {
            if strip_ansi_len(left) + 2 + strip_ansi_len(right) <= width {
                return spread(left, right);
            }
        }
    }
    let (label, timer) = count("Compactions");
    spread(&label, &timer)
}

/// Draw a row in normal mode (full labels, single column)
#[allow(clippy::too_many_arguments)]
fn draw_normal_row(
    row: u16,
    width: u16,
    stats: &SessionStats,
    cloud_status: Option<&CloudStatus>,
    is_paired: bool,
    pairing_code: Option<&str>,
    state_tint: Option<Tint>,
    session_mark: SessionMark,
    secondary_attached: bool,
) -> String {
    match row {
        1 => stats_header(
            cloud_status,
            is_paired,
            pairing_code,
            width as usize,
            stats.effective_state(),
            state_tint,
        ),
        2 => {
            // Session/work time. The identity chip sits just left of the word.
            // A connected attach view adds an amber "secondary" chip beside
            // the label, dropping the timer if the column is too narrow.
            let value = format!("{}{}{}", fg(color::BLUE), stats.format_work(), RESET);
            session_metric(session_mark, secondary_attached, &value, width as usize)
        }
        3 => {
            // Thinking time (always show, with dash when no thinking yet)
            let label = format!("{}◐ Thinking{}", fg(color::GRAY), RESET);
            let thinking_value = stats.format_thinking().unwrap_or_else(|| "—".to_string());
            let value = format!("{}{}{}", fg(color::GREEN), thinking_value, RESET);
            let label_len = strip_ansi_len(&label);
            let value_len = strip_ansi_len(&value);
            let gap = (width as usize).saturating_sub(label_len + value_len);
            format!("{}{:gap$}{}", label, "", value, gap = gap)
        }
        4 => {
            // Prompts: count left-aligned after label, timer right-aligned
            let label = format!(
                "{}{PROMPT_ICON} Prompts{} {}{}{}",
                fg(color::GRAY),
                RESET,
                fg(color::LIGHT_BLUE),
                stats.platform_stats.prompts,
                RESET
            );
            let elapsed = format_elapsed(stats.prompts_changed_at);
            let timer = format!("{}{}{}", fg(color::ORANGE), elapsed, RESET);
            let label_len = strip_ansi_len(&label);
            let timer_len = strip_ansi_len(&timer);
            let gap = (width as usize).saturating_sub(label_len + timer_len);
            format!("{}{:gap$}{}", label, "", timer, gap = gap)
        }
        5 => {
            // Completions: count left-aligned after label, timer right-aligned
            let label = format!(
                "{}{COMPLETION_ICON} Completions{} {}{}{}",
                fg(color::GRAY),
                RESET,
                fg(color::LIGHT_BLUE),
                stats.platform_stats.completions,
                RESET
            );
            let elapsed = format_elapsed(stats.completions_changed_at);
            let timer = format!("{}{}{}", fg(color::DARK_ORANGE), elapsed, RESET);
            let label_len = strip_ansi_len(&label);
            let timer_len = strip_ansi_len(&timer);
            let gap = (width as usize).saturating_sub(label_len + timer_len);
            format!("{}{:gap$}{}", label, "", timer, gap = gap)
        }
        6 => {
            // Tool usage sparkline (spans from after label to right edge)
            let label = format!("{}⚒ Tools{} ", fg(color::GRAY), RESET);
            let label_len = strip_ansi_len(&label);
            let sparkline_width = (width as usize).saturating_sub(label_len);
            let bins = stats.tool_usage_bins(sparkline_width);
            let sparkline = render_sparkline(&bins, sparkline_width);
            format!("{}{}", label, sparkline)
        }
        // Compactions (always show, like prompts/completions)
        7 => compactions_row(stats, width as usize),
        8 => {
            // Idle time (only show when complete/question/interrupted state and idle > 60s)
            let is_idle_state = matches!(
                stats.effective_state(),
                SessionState::Complete | SessionState::Question | SessionState::Interrupted
            );
            if is_idle_state {
                if let Some(secs) = idle_seconds(stats.platform_stats.idle_since) {
                    format!(
                        "{}◌ Idle{} {}{}{}",
                        fg(color::GRAY),
                        RESET,
                        fg(color::GRAY),
                        format_duration_compact(secs),
                        RESET
                    )
                } else {
                    String::new()
                }
            } else {
                String::new()
            }
        }
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn visible(s: &str) -> usize {
        crate::ui::utils::strip_ansi_len(s)
    }

    fn sample_mark() -> SessionMark {
        SessionMark::from_seed("stats-session")
    }

    fn assert_glyph_left_of_session(row: &str, mark: SessionMark) {
        let bullet_at = row.find('◉').expect("session row keeps its bullet");
        let glyph_at = row.find(mark.glyph).expect("session row shows the glyph");
        let word_at = row.find("Session").expect("session row keeps the word");
        assert!(
            bullet_at < glyph_at && glyph_at < word_at,
            "glyph sits between the bullet and Session: {row}"
        );
    }

    fn osc_link_target(s: &str) -> Option<String> {
        // OSC 8 hyperlink format: \x1b]8;;<url>\x07<text>\x1b]8;;\x07
        let start = s.find("\x1b]8;;")? + "\x1b]8;;".len();
        let end = s[start..].find('\x07')? + start;
        Some(s[start..end].to_string())
    }

    #[test]
    fn streaming_id_keeps_its_link_as_the_stats_column_narrows() {
        let target = "https://example.org/share/7a84ecfd-eeb8-43e5-a2b4-36119c93994a";
        let status = CloudStatus {
            connected: true,
            reconnect_attempts: 0,
            _backoff_secs: 0,
            _queue_len: 0,
            session_id: Some("01234567-89ab-cdef".into()),
            share_url: Some(target.parse().unwrap()),
        };
        for width in 0..50 {
            let header = stats_header(
                Some(&status),
                true,
                None,
                width,
                SessionState::Interrupted,
                None,
            );
            assert!(visible(&header) <= width);
            if width >= 8 {
                assert!(header.contains(&format!("{UNDERLINE}01234567{RESET_UNDERLINE}")));
                assert!(!header.contains("89ab"));
                assert_eq!(osc_link_target(&header).as_deref(), Some(target));
            }
        }
    }

    #[test]
    fn state_indicator_tints_only_the_settled_states() {
        let tint = crate::ui::cooldown::tint_for_age(0);
        let tinted = format_state_indicator(SessionState::Complete, tint);
        assert!(tinted.contains("\x1b[48;2;"), "a fresh change lights up");
        assert!(tinted.contains("✓ Complete"));

        for state in [
            SessionState::Thinking,
            SessionState::Permission,
            SessionState::Question,
        ] {
            assert!(
                !format_state_indicator(state, tint).contains("\x1b[48;2;"),
                "{state:?} keeps its own look"
            );
        }
        assert!(
            !format_state_indicator(SessionState::Complete, None).contains("\x1b[48;2;"),
            "no tint once the cooldown runs out"
        );
    }

    fn strip_ansi(s: &str) -> String {
        crate::parsers::permission_prompt::strip_ansi_for_debug(s)
    }

    fn with_context(compressions: u32) -> SessionStats {
        let mut stats = SessionStats::default();
        stats.platform_stats.compressions = compressions;
        stats.platform_stats.context = ContextUsage::new(186_002, 1_000_000);
        stats
    }

    #[test]
    fn compactions_row_shows_the_context_window_in_the_room_it_has() {
        let stats = with_context(0);
        let wide = strip_ansi(&compactions_row(&stats, 40));
        assert_eq!(wide.chars().count(), 40);
        assert!(wide.starts_with("⊜ Compactions 0 "));
        assert!(wide.ends_with(" ◔ 186k / 1M · 19%"));

        // Narrower: the context shortens first, then the word.
        let snug = strip_ansi(&compactions_row(&stats, 32));
        assert!(snug.starts_with("⊜ Compactions 0 "));
        assert!(snug.ends_with("◔ 186k/1M 19%"));
        let narrow = strip_ansi(&compactions_row(&stats, 27));
        assert!(narrow.starts_with("⊜ Cmp 0 "));
        assert!(narrow.ends_with("◔ 186k / 1M · 19%"));
        assert!(strip_ansi(&compactions_row(&stats, 22)).ends_with("◔ 186k/1M 19%"));
        assert!(strip_ansi(&compactions_row(&stats, 14)).ends_with("◔ 19%"));
        // No room at all: the row is as it was.
        assert_eq!(strip_ansi(&compactions_row(&stats, 9)), "⊜ Compactions 0");
    }

    #[test]
    fn compactions_timer_moves_beside_its_count_when_context_shows() {
        let mut stats = with_context(2);
        stats.compressions_changed_at = Some(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_secs_f64()
                - 240.0,
        );
        let row = strip_ansi(&compactions_row(&stats, 44));
        assert!(row.starts_with("⊜ Compactions 2 4m ago "), "{row}");
        assert!(row.ends_with("◔ 186k / 1M · 19%"), "{row}");

        // Without a reading the timer stays on the right.
        stats.platform_stats.context = None;
        let row = strip_ansi(&compactions_row(&stats, 44));
        assert!(row.starts_with("⊜ Compactions 2 "), "{row}");
        assert!(row.ends_with(" 4m ago"), "{row}");
    }

    #[test]
    fn context_color_warns_as_the_window_fills() {
        assert_eq!(context_color(19), color::LIGHT_BLUE);
        assert_eq!(context_color(70), color::YELLOW);
        assert_eq!(context_color(85), color::RED);
    }

    #[test]
    fn compact_grid_shows_the_context_window_when_it_fits() {
        let stats = with_context(1);
        let mark = sample_mark();
        let row = strip_ansi(&draw_compact_row(
            4, 70, &stats, None, false, None, None, mark, false,
        ));
        assert!(row.contains("⊜ Compactions 1"), "{row}");
        assert!(row.contains("◔ 186k/1M 19%"), "{row}");
        // The word shortens before the context does.
        let row = strip_ansi(&draw_compact_row(
            4, 40, &stats, None, false, None, None, mark, false,
        ));
        assert!(
            row.contains("⊜ 1") && row.contains("◔ 186k/1M 19%"),
            "{row}"
        );
        let row = strip_ansi(&draw_compact_row(
            4, 26, &stats, None, false, None, None, mark, false,
        ));
        assert!(row.contains("◔ 19%"), "{row}");
    }

    #[test]
    fn compact_layout_starts_before_normal_rows_are_clipped() {
        let stats = SessionStats::default();

        assert!(stats_use_compact_layout(6));
        assert!(!stats_use_compact_layout(7));
        assert_eq!(stats_render_rows(6, &stats), 4);
        assert_eq!(stats_render_rows(7, &stats), 7);
    }

    #[test]
    fn compact_grid_pairs_related_metrics() {
        let stats = SessionStats::default();
        let width = 70;

        let mark = sample_mark();
        let first = draw_compact_row(2, width, &stats, None, false, None, None, mark, false);
        let second = draw_compact_row(3, width, &stats, None, false, None, None, mark, false);
        let third = draw_compact_row(4, width, &stats, None, false, None, None, mark, false);

        assert_glyph_left_of_session(&first, mark);
        assert!(first.contains("Thinking"));
        assert!(!first.contains("Prompts"));
        assert!(second.contains("Prompts"));
        assert!(second.contains("Completions"));
        assert!(third.contains("Tools"));
        assert!(third.contains("Compactions"));
        assert_eq!(visible(&first), width as usize);
        assert_eq!(visible(&second), width as usize);
        assert_eq!(visible(&third), width as usize);
    }

    #[test]
    fn session_row_keeps_the_session_word() {
        let stats = SessionStats::default();
        let mark = sample_mark();
        let row = draw_normal_row(2, 32, &stats, None, false, None, None, mark, false);
        assert_glyph_left_of_session(&row, mark);
        assert!(row.contains("just now"));
        assert!(!row.contains("secondary"));
        assert_eq!(visible(&row), 32);
    }

    #[test]
    fn narrow_session_row_keeps_the_word_and_drops_the_timer() {
        let stats = SessionStats::default();
        let mark = sample_mark();
        let width = (1 + 1 + mark.width() + 1 + "Session".len()) as u16;
        let row = draw_normal_row(2, width, &stats, None, false, None, None, mark, false);
        assert_glyph_left_of_session(&row, mark);
        assert!(!row.contains("just now"), "{row}");
        assert_eq!(visible(&row), width as usize);
    }

    #[test]
    fn secondary_chip_sits_beside_the_session_label() {
        let stats = SessionStats::default();

        let mark = sample_mark();
        let background = bg(color::YELLOW);
        let normal = draw_normal_row(2, 48, &stats, None, false, None, None, mark, true);
        assert_glyph_left_of_session(&normal, mark);
        assert!(normal.contains("secondary"));
        assert!(normal.contains(&background));
        assert_eq!(visible(&normal), 48);

        let compact = draw_compact_row(2, 80, &stats, None, false, None, None, mark, true);
        assert_glyph_left_of_session(&compact, mark);
        assert!(compact.contains("secondary"));
        assert!(compact.contains(&background));
        assert_eq!(visible(&compact), 80);

        // Wide enough for the glyph, the word, and the amber chip, and too
        // narrow for the work timer as well.
        let narrow_width =
            (1 + 1 + mark.width() + 1 + "Session".len() + " secondary ".len()) as u16;
        let narrow = draw_normal_row(2, narrow_width, &stats, None, false, None, None, mark, true);
        assert_glyph_left_of_session(&narrow, mark);
        assert!(narrow.contains("secondary"));
        assert!(!narrow.contains("just now"));
        assert_eq!(visible(&narrow), narrow_width as usize);
    }

    #[test]
    fn pair_suffix_full_tier_renders_with_label() {
        let (width, ansi) = build_pair_suffix("ABC-DEF-GHI", 64).expect("full tier should render");
        // " · Pair: ABC-DEF-GHI" = 3 + 6 + 11 = 20 cols
        assert_eq!(width, 20);
        assert_eq!(visible(&ansi), 20);
        assert!(ansi.contains(&format!("{UNDERLINE}Pair: ABC-DEF-GHI{RESET}")));
        // The OSC link still points to the full code regardless of tier.
        assert_eq!(
            osc_link_target(&ansi).as_deref(),
            Some("https://drinkcrabigator.com/dashboard?setup=ABC-DEF-GHI")
        );
    }

    #[test]
    fn pair_suffix_drops_label_when_tight() {
        // 14 cols fits " · ABC-DEF-GHI" (3 + 11 = 14) but not the full tier (20).
        let (width, ansi) = build_pair_suffix("ABC-DEF-GHI", 14).expect("no-label tier");
        assert_eq!(width, 14);
        assert!(!ansi.contains("Pair:"));
    }

    #[test]
    fn pair_suffix_truncates_code_when_very_tight() {
        // 8 cols → " · " + 5 visible code chars (4 + ellipsis).
        let (width, ansi) = build_pair_suffix("ABC-DEF-GHI", 8).expect("truncated tier");
        assert_eq!(width, 8);
        assert!(ansi.contains('…'));
        // URL still carries the full code.
        assert_eq!(
            osc_link_target(&ansi).as_deref(),
            Some("https://drinkcrabigator.com/dashboard?setup=ABC-DEF-GHI")
        );
    }

    #[test]
    fn pair_suffix_returns_none_when_no_room() {
        // " · " plus at least 2 code chars + ellipsis needs 6 cols. Below that, hide.
        assert!(build_pair_suffix("ABC-DEF-GHI", 5).is_none());
        assert!(build_pair_suffix("ABC-DEF-GHI", 0).is_none());
    }

    #[test]
    fn pair_suffix_link_excludes_leading_separator() {
        // The " · " before the link should sit OUTSIDE the OSC sequence so
        // clicks only trigger on the meaningful pair text.
        let (_, ansi) = build_pair_suffix("ABC-DEF-GHI", 64).unwrap();
        let osc_open = ansi.find("\x1b]8;;").unwrap();
        // Everything before the opening OSC must be just the prefix decoration:
        // a single space, the dim middot (with its own SGR), space, RESET.
        let before = &ansi[..osc_open];
        assert!(before.starts_with(' '));
        assert!(before.contains('·'));
        assert!(!before.contains("Pair"));
        assert!(!before.contains(UNDERLINE));
    }
}
