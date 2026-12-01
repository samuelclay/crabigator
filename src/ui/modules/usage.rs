//! Usage, rate-limit quota, spend, and prompt-cache TTL module.

use crate::hooks::SessionStats;
use crate::platforms::format_tokens;
use crate::terminal::escape::{color, fg, RESET};
use crate::ui::pr_cells::truncate_to_width;
use crate::ui::utils::strip_ansi_len;
use crate::usage::{format_countdown, format_usd, RateLimitWindow, SessionUsage};

use super::picker::pad_module_row;

pub(crate) fn usage_natural_rows(stats: &SessionStats) -> u16 {
    let mut rows = 0u16;
    if let Some(usage) = &stats.platform_stats.usage {
        if usage.five_hour.is_some() {
            rows += 1;
        }
        if usage.seven_day.is_some() {
            rows += 1;
        }
        if usage.cache_hit_percent().is_some() || fallback_activity_ts(stats).is_some() {
            rows += 1;
        }
        if usage.session_cost_usd.is_some()
            || usage.total_input_tokens > 0
            || usage.total_output_tokens > 0
        {
            rows += 1;
        }
    }
    if stats.platform_stats.context.is_some() && rows < 4 {
        rows += 1;
    }
    rows.clamp(2, 5)
}

pub(crate) fn render_usage_rows(
    width: u16,
    data_rows: u16,
    stats: &SessionStats,
    now_ms: u64,
) -> Vec<String> {
    let inner = width.saturating_sub(2) as usize;
    let data_rows = data_rows as usize;
    let mut out = Vec::with_capacity(data_rows);
    if data_rows == 0 {
        return out;
    }

    let now_secs = now_ms as f64 / 1000.0;
    let now_u64 = now_ms / 1000;
    let fallback_ts = fallback_activity_ts(stats);
    let usage = stats.platform_stats.usage.as_ref();

    let mut lines: Vec<String> = Vec::new();

    if let Some(u) = usage {
        if let Some(w) = u.five_hour {
            lines.push(render_limit_row(&w, "5h", now_u64, inner));
        }
        if let Some(w) = u.seven_day {
            lines.push(render_limit_row(&w, "7d", now_u64, inner));
        }
        if let Some(cache_line) = render_cache_row(u, now_secs, fallback_ts, inner) {
            lines.push(cache_line);
        }
        if let Some(spend_line) = render_spend_tokens_row(u, inner) {
            lines.push(spend_line);
        }
    } else if let Some(ts) = fallback_ts {
        let synthetic = SessionUsage {
            last_api_activity_at: Some(ts),
            ..SessionUsage::default()
        };
        if let Some(cache_line) = render_cache_row(&synthetic, now_secs, None, inner) {
            lines.push(cache_line);
        }
    }

    if let Some(ctx) = stats.platform_stats.context {
        if lines.len() < data_rows {
            lines.push(render_context_bar_row(ctx.used, ctx.limit, ctx.percent(), inner));
        }
    }

    if lines.is_empty() {
        lines.push(format!(
            "{}{}{}",
            fg(color::DARK_GRAY),
            truncate_to_width("Waiting for usage telemetry", inner),
            RESET
        ));
    }

    for idx in 0..data_rows {
        if let Some(line) = lines.get(idx) {
            out.push(pad_module_row(line, inner));
        } else {
            out.push(format!(" {:inner$} ", ""));
        }
    }

    out
}

fn fallback_activity_ts(stats: &SessionStats) -> Option<f64> {
    let mut best: Option<f64> = stats.completions_changed_at;
    for candidate in [
        stats.prompts_changed_at,
        stats.platform_stats.tool_timestamps.last().copied(),
    ]
    .into_iter()
    .flatten()
    {
        best = Some(best.map_or(candidate, |cur| cur.max(candidate)));
    }
    best
}

fn percent_color(pct: u64) -> u8 {
    match pct {
        0..=69 => color::GREEN,
        70..=89 => color::YELLOW,
        _ => color::RED,
    }
}

fn render_bar(pct: u64, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    let clamped = pct.min(100) as usize;
    let filled = (clamped * width + 50) / 100;
    let empty = width.saturating_sub(filled);
    format!(
        "{}{}{}{}{}",
        fg(percent_color(pct)),
        "█".repeat(filled),
        fg(color::DARK_GRAY),
        "░".repeat(empty),
        RESET
    )
}

fn render_limit_row(
    window: &RateLimitWindow,
    default_label: &'static str,
    now_secs: u64,
    inner: usize,
) -> String {
    let label_text = window.label(default_label);
    let label = format!("{}{label_text:<3}{}", fg(color::GRAY), RESET);
    let pct = window.used_rounded();
    let pct_str = format!("{}{pct:>3}%{}", fg(percent_color(pct)), RESET);
    let reset = window
        .resets_in_secs(now_secs)
        .map(|s| format!(" {}↻{}{}", fg(color::GRAY), format_countdown(s), RESET))
        .unwrap_or_default();

    let fixed_w = strip_ansi_len(&label) + 1 + strip_ansi_len(&pct_str) + strip_ansi_len(&reset);
    let bar_w = inner.saturating_sub(fixed_w + 1).clamp(0, 14);
    if bar_w >= 4 {
        let bar = render_bar(pct, bar_w);
        let left = format!("{label} {bar} {pct_str}");
        let left_w = strip_ansi_len(&left);
        let right_w = strip_ansi_len(&reset);
        let pad = inner.saturating_sub(left_w + right_w);
        format!("{left}{:pad$}{reset}", "")
    } else {
        let left = format!("{label} {pct_str}");
        let left_w = strip_ansi_len(&left);
        let right_w = strip_ansi_len(&reset);
        let pad = inner.saturating_sub(left_w + right_w);
        format!("{left}{:pad$}{reset}", "")
    }
}

fn render_cache_row(
    usage: &SessionUsage,
    now_secs: f64,
    fallback_ts: Option<f64>,
    inner: usize,
) -> Option<String> {
    let hit = usage.cache_hit_percent();
    let ttl = usage.cache_ttl_remaining(now_secs, fallback_ts);
    if hit.is_none() && ttl.is_none() {
        return None;
    }

    let left = match hit {
        Some(pct) => {
            let tint = if pct >= 70 {
                color::GREEN
            } else if pct >= 35 {
                color::YELLOW
            } else {
                color::GRAY
            };
            format!(
                "{}Cache{} {}{pct}%{} {}hit{}",
                fg(color::GRAY),
                RESET,
                fg(tint),
                RESET,
                fg(color::DARK_GRAY),
                RESET
            )
        }
        None => format!("{}Cache{}", fg(color::GRAY), RESET),
    };

    let right = match ttl {
        Some(0) => format!("{}cold{}", fg(color::DARK_GRAY), RESET),
        Some(secs) => {
            let tint = if secs > 60 {
                color::GREEN
            } else {
                color::YELLOW
            };
            format!(
                "{}warm {}{}{}",
                fg(color::GRAY),
                fg(tint),
                format_countdown(secs),
                RESET
            )
        }
        None => String::new(),
    };

    let left_w = strip_ansi_len(&left);
    let right_w = strip_ansi_len(&right);
    if left_w + right_w < inner {
        let pad = inner - left_w - right_w;
        Some(format!("{left}{:pad$}{right}", ""))
    } else if !right.is_empty() {
        Some(right)
    } else {
        Some(left)
    }
}

fn render_spend_tokens_row(usage: &SessionUsage, inner: usize) -> Option<String> {
    let has_cost = usage.session_cost_usd.is_some();
    let has_tokens = usage.total_input_tokens > 0 || usage.total_output_tokens > 0;
    if !has_cost && !has_tokens {
        return None;
    }

    let left = if let Some(cost) = usage.session_cost_usd {
        format!(
            "{}Spend{} {}{}{}",
            fg(color::GRAY),
            RESET,
            fg(color::CYAN),
            format_usd(cost),
            RESET
        )
    } else {
        format!("{}Tokens{}", fg(color::GRAY), RESET)
    };

    let right = if has_tokens {
        format!(
            "{}{} in{} {}·{} {}{} out{}",
            fg(color::LIGHT_BLUE),
            format_tokens(usage.total_input_tokens),
            RESET,
            fg(color::DARK_GRAY),
            RESET,
            fg(color::PURPLE),
            format_tokens(usage.total_output_tokens),
            RESET
        )
    } else {
        String::new()
    };

    let left_w = strip_ansi_len(&left);
    let right_w = strip_ansi_len(&right);
    if left_w + right_w < inner {
        let pad = inner - left_w - right_w;
        Some(format!("{left}{:pad$}{right}", ""))
    } else {
        Some(left)
    }
}

fn render_context_bar_row(used: u64, limit: u64, pct: u64, inner: usize) -> String {
    let label = format!("{}Ctx{}", fg(color::GRAY), RESET);
    let detail = format!(
        "{}{}/{}{} {}{pct}%{}",
        fg(color::GRAY),
        format_tokens(used),
        format_tokens(limit),
        RESET,
        fg(percent_color(pct)),
        RESET
    );
    let fixed_w = strip_ansi_len(&label) + 1 + strip_ansi_len(&detail);
    let bar_w = inner.saturating_sub(fixed_w + 2).clamp(0, 12);
    if bar_w >= 4 {
        let bar = render_bar(pct, bar_w);
        let left = format!("{label} {bar}");
        let pad = inner.saturating_sub(strip_ansi_len(&left) + strip_ansi_len(&detail));
        format!("{left}{:pad$}{detail}", "")
    } else {
        let pad = inner.saturating_sub(strip_ansi_len(&label) + strip_ansi_len(&detail));
        format!("{label}{:pad$}{detail}", "")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_limits_cache_ttl_and_spend_at_exact_width() {
        let mut stats = SessionStats::new();
        stats.platform_stats.usage = Some(SessionUsage {
            five_hour: Some(RateLimitWindow {
                used_percent: 62.0,
                resets_at: Some(1_700_008_040),
                window_minutes: Some(300),
            }),
            seven_day: Some(RateLimitWindow {
                used_percent: 28.0,
                resets_at: Some(1_700_180_000),
                window_minutes: Some(10_080),
            }),
            session_cost_usd: Some(1.42),
            total_input_tokens: 186_000,
            total_output_tokens: 12_400,
            last_uncached_input_tokens: 6_000,
            last_cache_read_tokens: 94_000,
            last_cache_write_tokens: 0,
            last_api_activity_at: Some(1_699_999_922.0),
        });
        let rows = render_usage_rows(44, 4, &stats, 1_700_000_000_000);
        assert_eq!(rows.len(), 4);
        assert!(rows[0].contains("5h"));
        assert!(rows[0].contains("62%"));
        assert!(rows[0].contains("↻2h14m"));
        assert!(rows[1].contains("7d"));
        assert!(rows[1].contains("28%"));
        assert!(rows[2].contains("94%"));
        assert!(rows[2].contains("warm"));
        assert!(rows[3].contains("$1.42"));
        for row in &rows {
            assert_eq!(strip_ansi_len(row), 44);
        }
    }
}
