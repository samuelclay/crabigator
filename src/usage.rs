//! Usage, rate-limit quota, spend, and prompt-cache telemetry.
//!
//! Populated from Claude Code's statusline JSON (`usage.json`), Codex CLI's
//! `token_count` events, and session activity timestamps for the 5-minute
//! prompt-cache TTL countdown.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use serde::{Deserialize, Serialize};

/// Standard Anthropic prompt-cache time-to-live (5 minutes).
pub const PROMPT_CACHE_TTL_SECS: u64 = 300;

/// One rolling quota window (typically 5-hour session or 7-day weekly limit).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RateLimitWindow {
    /// Percentage of the rolling window consumed (0.0..=100.0+).
    pub used_percent: f64,
    /// Unix timestamp (seconds) when this window resets, if reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resets_at: Option<u64>,
    /// Window length in minutes when reported (e.g. 300 for 5h, 10080 for 7d).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_minutes: Option<u64>,
}

impl RateLimitWindow {
    pub fn used_rounded(&self) -> u64 {
        self.used_percent.clamp(0.0, 999.0).round() as u64
    }

    pub fn resets_in_secs(&self, now_secs: u64) -> Option<u64> {
        let resets = self.resets_at?;
        Some(resets.saturating_sub(now_secs))
    }

    /// Short label for the window length ("5h", "7d", or derived from minutes).
    pub fn label(&self, default: &'static str) -> String {
        match self.window_minutes {
            Some(m) if m >= 1440 && m % 1440 == 0 => format!("{}d", m / 1440),
            Some(m) if m >= 60 && m % 60 == 0 => format!("{}h", m / 60),
            Some(m) if m > 0 => format!("{}m", m),
            _ => default.to_string(),
        }
    }
}

/// Live usage telemetry collected for the active session.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SessionUsage {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub five_hour: Option<RateLimitWindow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seven_day: Option<RateLimitWindow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_cost_usd: Option<f64>,
    #[serde(default)]
    pub total_input_tokens: u64,
    #[serde(default)]
    pub total_output_tokens: u64,
    /// Uncached input tokens on the latest model turn.
    #[serde(default)]
    pub last_uncached_input_tokens: u64,
    /// Cache-read input tokens on the latest model turn.
    #[serde(default)]
    pub last_cache_read_tokens: u64,
    /// Cache-creation input tokens on the latest model turn.
    #[serde(default)]
    pub last_cache_write_tokens: u64,
    /// Unix timestamp (seconds) of the last API turn that updated usage.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_api_activity_at: Option<f64>,
}

impl SessionUsage {
    pub fn is_empty(&self) -> bool {
        self.five_hour.is_none()
            && self.seven_day.is_none()
            && self.session_cost_usd.is_none()
            && self.total_input_tokens == 0
            && self.total_output_tokens == 0
            && self.last_cache_read_tokens == 0
            && self.last_cache_write_tokens == 0
            && self.last_uncached_input_tokens == 0
    }

    /// Cache hit rate on the latest turn (0..=100), when token breakdown exists.
    pub fn cache_hit_percent(&self) -> Option<u64> {
        let total = self
            .last_uncached_input_tokens
            .saturating_add(self.last_cache_read_tokens)
            .saturating_add(self.last_cache_write_tokens);
        if total == 0 {
            return None;
        }
        Some((self.last_cache_read_tokens.saturating_mul(100) + total / 2) / total)
    }

    /// Seconds remaining before the 5-minute prompt cache expires (`Some(0)` once cold).
    pub fn cache_ttl_remaining(
        &self,
        now_secs: f64,
        fallback_activity_at: Option<f64>,
    ) -> Option<u64> {
        let anchor = self.last_api_activity_at.or(fallback_activity_at)?;
        if anchor <= 0.0 {
            return None;
        }
        let elapsed = (now_secs - anchor).max(0.0) as u64;
        Some(PROMPT_CACHE_TTL_SECS.saturating_sub(elapsed))
    }

    /// Stable hash for status-bar change detection.
    pub fn content_hash(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        if let Some(w) = self.five_hour {
            true.hash(&mut hasher);
            ((w.used_percent * 10.0).round() as i64).hash(&mut hasher);
            w.resets_at.hash(&mut hasher);
            w.window_minutes.hash(&mut hasher);
        } else {
            false.hash(&mut hasher);
        }
        if let Some(w) = self.seven_day {
            true.hash(&mut hasher);
            ((w.used_percent * 10.0).round() as i64).hash(&mut hasher);
            w.resets_at.hash(&mut hasher);
            w.window_minutes.hash(&mut hasher);
        } else {
            false.hash(&mut hasher);
        }
        self.session_cost_usd
            .map(|c| (c * 10_000.0).round() as i64)
            .hash(&mut hasher);
        self.total_input_tokens.hash(&mut hasher);
        self.total_output_tokens.hash(&mut hasher);
        self.last_uncached_input_tokens.hash(&mut hasher);
        self.last_cache_read_tokens.hash(&mut hasher);
        self.last_cache_write_tokens.hash(&mut hasher);
        self.last_api_activity_at
            .map(|t| t as i64)
            .hash(&mut hasher);
        hasher.finish()
    }
}

/// Format a reset or cache TTL countdown compactly: `4d2h`, `2h14m`, `3m42s`, `45s`.
pub fn format_countdown(secs: u64) -> String {
    if secs >= 86_400 {
        let d = secs / 86_400;
        let h = (secs % 86_400) / 3600;
        if h > 0 {
            format!("{d}d{h}h")
        } else {
            format!("{d}d")
        }
    } else if secs >= 3600 {
        let h = secs / 3600;
        let m = (secs % 3600) / 60;
        if m > 0 {
            format!("{h}h{m}m")
        } else {
            format!("{h}h")
        }
    } else if secs >= 60 {
        let m = secs / 60;
        let s = secs % 60;
        if s > 0 {
            format!("{m}m{s:02}s")
        } else {
            format!("{m}m")
        }
    } else {
        format!("{secs}s")
    }
}

/// Format USD spend compactly (`$0.04`, `$1.42`, `$12.50`).
pub fn format_usd(cost: f64) -> String {
    if cost < 0.01 && cost > 0.0 {
        format!("${cost:.3}")
    } else {
        format!("${cost:.2}")
    }
}

/// Parse an epoch timestamp (integer, float, or RFC3339 string) into Unix seconds.
pub fn parse_unix_timestamp(value: &serde_json::Value) -> Option<u64> {
    if let Some(n) = value.as_u64() {
        return Some(if n > 10_000_000_000 { n / 1000 } else { n });
    }
    if let Some(f) = value.as_f64() {
        if f.is_finite() && f > 0.0 {
            let n = f as u64;
            return Some(if n > 10_000_000_000 { n / 1000 } else { n });
        }
    }
    if let Some(s) = value.as_str() {
        if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(s.trim()) {
            return u64::try_from(dt.timestamp()).ok();
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_hit_and_ttl_calculations_match_anthropic_semantics() {
        let usage = SessionUsage {
            last_uncached_input_tokens: 1_000,
            last_cache_read_tokens: 94_000,
            last_cache_write_tokens: 5_000,
            last_api_activity_at: Some(1_000.0),
            ..SessionUsage::default()
        };
        assert_eq!(usage.cache_hit_percent(), Some(94));
        assert_eq!(usage.cache_ttl_remaining(1_078.0, None), Some(222));
        assert_eq!(usage.cache_ttl_remaining(1_400.0, None), Some(0));
    }

    #[test]
    fn countdown_formats_days_hours_minutes_seconds() {
        assert_eq!(format_countdown(45), "45s");
        assert_eq!(format_countdown(180), "3m");
        assert_eq!(format_countdown(222), "3m42s");
        assert_eq!(format_countdown(8040), "2h14m");
        assert_eq!(format_countdown(93_600), "1d2h");
    }

    #[test]
    fn parse_unix_timestamp_handles_seconds_millis_and_rfc3339() {
        assert_eq!(
            parse_unix_timestamp(&serde_json::json!(1_764_600_000)),
            Some(1_764_600_000)
        );
        assert_eq!(
            parse_unix_timestamp(&serde_json::json!(1_764_600_000_000u64)),
            Some(1_764_600_000)
        );
        assert_eq!(
            parse_unix_timestamp(&serde_json::json!("2026-12-01T12:00:00Z")),
            Some(1_796_126_400)
        );
    }
}
