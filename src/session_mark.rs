//! Per-session identity chip: a short drawing with one foreground and one
//! background color, stable for the life of a session.
//!
//! The preferred glyph is hashed from the local crabigator session id, then
//! walked forward so two live sessions never share a drawing until every
//! drawing is already in use (more than 50 live sessions). The chosen mark
//! is published to the cloud with the session. The dashboard draws that
//! stored mark instead of picking its own.

use std::collections::HashSet;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use unicode_width::UnicodeWidthStr;

use crate::terminal::escape::{bg_rgb, fg_rgb, RESET};

/// Mirrors the PR board's stale cutoff: inspect.json older than this is not
/// a live session for occupancy.
const LIVE_SESSION_SECS: f64 = 300.0;
/// One-column chip padding. Regular spaces lose their background at the end
/// of a color run; NBSP does not.
const PAD: char = '\u{00A0}';

/// A 2–5 column drawing plus its colors.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct SessionMark {
    pub glyph: &'static str,
    pub fg: (u8, u8, u8),
    pub bg: (u8, u8, u8),
}

type Rgb = (u8, u8, u8);

/// Glyphs and palettes live in `session_mark.json`. The dashboard and MCP
/// server read that same file.
#[derive(Deserialize)]
struct MarkData {
    glyphs: Vec<String>,
    palettes: Vec<(Rgb, Rgb)>,
}

fn mark_data() -> &'static MarkData {
    static DATA: OnceLock<MarkData> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!("session_mark.json")).expect("session_mark.json")
    })
}

fn glyphs() -> &'static [String] {
    &mark_data().glyphs
}

fn palettes() -> &'static [(Rgb, Rgb)] {
    &mark_data().palettes
}

fn glyph_at(index: usize) -> &'static str {
    glyphs()[index].as_str()
}

/// Same chroma threshold as `flow::claim::mark_accent`: below this, both
/// colors read as neutral grey rather than a hue on the wheel.
const MIN_ACCENT_CHROMA: i32 = 48;
/// Effective hue distance between neutral grey and any chromatic color, so
/// grey enters after the first four cardinal hues without crowding them.
const GREY_HUE_DISTANCE: i32 = 60;

/// Accent hue in integer degrees (0..360) for whichever of `bg` or `fg` is
/// more colorful, or `None` when both are near grey.
fn accent_hue(bg: Rgb, fg: Rgb) -> Option<i32> {
    let chroma = |c: Rgb| i32::from(c.0.max(c.1).max(c.2) - c.0.min(c.1).min(c.2));
    let pick = if chroma(fg) >= chroma(bg) { fg } else { bg };
    let r = i32::from(pick.0);
    let g = i32::from(pick.1);
    let b = i32::from(pick.2);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    if d < MIN_ACCENT_CHROMA {
        return None;
    }
    let raw = if max == r {
        (60 * (g - b)) / d
    } else if max == g {
        120 + (60 * (b - r)) / d
    } else {
        240 + (60 * (r - g)) / d
    };
    Some(raw.rem_euclid(360))
}

fn hue_distance(a: Option<i32>, b: Option<i32>) -> i32 {
    match (a, b) {
        (Some(ha), Some(hb)) => {
            let diff = (ha - hb).abs();
            diff.min(360 - diff)
        }
        (None, None) => 0,
        _ => GREY_HUE_DISTANCE,
    }
}

fn pick_palette(preferred: usize, glyph: &str, taken: &[SessionMark]) -> (Rgb, Rgb) {
    let all = palettes();
    let count = all.len();
    if taken.is_empty() {
        return all[preferred];
    }

    let mut glyph_uses = vec![0usize; count];
    let mut total_uses = vec![0usize; count];
    for mark in taken {
        if let Some(idx) = all
            .iter()
            .position(|&(bg, fg)| bg == mark.bg && fg == mark.fg)
        {
            total_uses[idx] += 1;
            if mark.glyph == glyph {
                glyph_uses[idx] += 1;
            }
        }
    }

    let min_tier = (0..count)
        .map(|idx| (glyph_uses[idx], total_uses[idx]))
        .min()
        .unwrap_or((0, 0));

    let peer_hues: Vec<Option<i32>> = taken
        .iter()
        .filter(|mark| {
            all.iter()
                .position(|&(bg, fg)| bg == mark.bg && fg == mark.fg)
                .is_none_or(|idx| total_uses[idx] > min_tier.1)
        })
        .map(|mark| accent_hue(mark.bg, mark.fg))
        .collect();

    let mut best_idx = preferred;
    let mut best_dist = -1;
    for offset in 0..count {
        let idx = (preferred + offset) % count;
        if (glyph_uses[idx], total_uses[idx]) != min_tier {
            continue;
        }
        let dist = if peer_hues.is_empty() {
            360
        } else {
            let hue = accent_hue(all[idx].0, all[idx].1);
            peer_hues
                .iter()
                .map(|&peer| hue_distance(hue, peer))
                .min()
                .unwrap_or(360)
        };
        if dist > best_dist {
            best_dist = dist;
            best_idx = idx;
        }
    }
    all[best_idx]
}

impl SessionMark {
    /// Pick a stable mark from a session id (the local crabigator id).
    pub fn from_seed(seed: &str) -> Self {
        Self::claim(seed, &[])
    }

    /// Prefer the hashed drawing unless another live session already has it.
    /// Colors stay unique across live sessions until every palette is in use,
    /// spreading each new session into the largest open gap on the hue wheel.
    pub fn claim(seed: &str, taken: &[Self]) -> Self {
        let hash = fnv1a64(seed.as_bytes());
        let glyph_count = glyphs().len();
        let palette_count = palettes().len();
        let preferred_glyph = (hash as usize) % glyph_count;
        let preferred_palette = ((hash >> 8) as usize) % palette_count;
        let used_glyphs: HashSet<&str> = taken.iter().map(|mark| mark.glyph).collect();
        let glyph = if used_glyphs.len() >= glyph_count {
            glyph_at(preferred_glyph)
        } else {
            (0..glyph_count)
                .map(|offset| glyph_at((preferred_glyph + offset) % glyph_count))
                .find(|glyph| !used_glyphs.contains(glyph))
                .unwrap_or_else(|| glyph_at(preferred_glyph))
        };
        let (bg, fg) = pick_palette(preferred_palette, glyph, taken);
        Self { glyph, fg, bg }
    }

    /// Occupancy-aware pick for a new session: reuse a stored mark when this
    /// session already published one, otherwise take a drawing and palette no
    /// live session is using.
    pub fn assign(session_id: &str) -> Self {
        if let Some(mark) = stored_mark(session_id) {
            return mark;
        }
        let mut mark = Self::claim(session_id, &live_taken_marks(session_id));
        publish_stub(session_id, mark, None);
        let taken = live_taken_marks(session_id);
        let used_glyphs = taken
            .iter()
            .map(|other| other.glyph)
            .collect::<HashSet<_>>();
        let used_palettes = taken
            .iter()
            .map(|other| (other.bg, other.fg))
            .collect::<HashSet<_>>();
        let glyph_collided =
            used_glyphs.contains(mark.glyph) && used_glyphs.len() < glyphs().len();
        let palette_collided =
            used_palettes.contains(&(mark.bg, mark.fg)) && used_palettes.len() < palettes().len();
        if glyph_collided || palette_collided {
            mark = Self::claim(session_id, &taken);
            publish_stub(session_id, mark, None);
        }
        mark
    }

    /// Prefer the local crabigator id; fall back to the cloud id.
    pub fn from_ids(client_session_id: &str, session_id: &str) -> Self {
        Self::from_seed(match client_session_id {
            "" => session_id,
            id => id,
        })
    }

    /// Rebuild a mark stored in inspect.json. Unknown glyphs fall back to a
    /// fresh pick from `seed`.
    pub fn from_mirror(value: Option<&serde_json::Value>, seed: &str) -> Self {
        value
            .and_then(Self::from_json)
            .unwrap_or_else(|| Self::from_seed(seed))
    }

    fn from_json(value: &serde_json::Value) -> Option<Self> {
        let glyph = value.get("glyph")?.as_str()?;
        Some(Self {
            glyph: glyphs()
                .iter()
                .map(|item| item.as_str())
                .find(|item| *item == glyph)?,
            fg: rgb_array(value.get("fg")?)?,
            bg: rgb_array(value.get("bg")?)?,
        })
    }

    /// Colored chip with one column of padding on each side.
    ///
    /// Padding is a non-breaking space so terminals keep the background on
    /// the trailing cell. A normal space at the end of a color run is dropped,
    /// which made the chip look heavier on the left.
    pub fn chip(self) -> String {
        format!(
            "{}{}{PAD}{}{PAD}{RESET}",
            bg_rgb(self.bg),
            fg_rgb(self.fg),
            self.glyph
        )
    }

    /// Terminal columns the chip occupies, including padding.
    pub fn width(self) -> usize {
        1 + self.glyph.width() + 1
    }
}

fn rgb_array(value: &serde_json::Value) -> Option<(u8, u8, u8)> {
    let items = value.as_array()?;
    Some((
        items.first()?.as_u64()? as u8,
        items.get(1)?.as_u64()? as u8,
        items.get(2)?.as_u64()? as u8,
    ))
}

pub(crate) fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn now_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}

pub(crate) fn inspect_path(session_id: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(format!("/tmp/crabigator-{session_id}/inspect.json"))
}

fn stored_mark(session_id: &str) -> Option<SessionMark> {
    let data: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(inspect_path(session_id)).ok()?).ok()?;
    SessionMark::from_json(data.get("session_mark")?)
}

fn live_taken_marks(except_session_id: &str) -> Vec<SessionMark> {
    live_session_mirrors(except_session_id)
        .iter()
        .filter_map(|data| data.get("session_mark").and_then(SessionMark::from_json))
        .collect()
}

/// Every other live session's `inspect.json` (updated in the last five
/// minutes), once each: what they have claimed (a mark, a flow scene).
pub(crate) fn live_session_mirrors(except_session_id: &str) -> Vec<serde_json::Value> {
    live_mirrors_in(
        "/tmp/crabigator-*/inspect.json",
        except_session_id,
        now_secs(),
    )
}

fn live_mirrors_in(pattern: &str, except_session_id: &str, now: f64) -> Vec<serde_json::Value> {
    let Ok(entries) = glob::glob(pattern) else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut live = Vec::new();
    for path in entries.flatten() {
        let Ok(content) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(data) = serde_json::from_str::<serde_json::Value>(&content) else {
            continue;
        };
        let Some(session_id) = data.get("session_id").and_then(|value| value.as_str()) else {
            continue;
        };
        if session_id == except_session_id || !seen.insert(session_id.to_string()) {
            continue;
        }
        let last_updated = data
            .get("last_updated")
            .and_then(|value| value.as_f64())
            .unwrap_or(0.0);
        if now - last_updated > LIVE_SESSION_SECS {
            continue;
        }
        live.push(data);
    }
    live
}

/// Claim what this session shows before the full mirror exists: a small
/// `inspect.json` with its mark (and its flow scene, once claimed) that other
/// starting sessions read. The mirror replaces it with the full state.
pub(crate) fn publish_stub(session_id: &str, mark: SessionMark, flow_scene: Option<&str>) {
    let path = inspect_path(session_id);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut body = serde_json::json!({
        "session_id": session_id,
        "session_mark": mark,
        "last_updated": now_secs(),
    });
    if let Some(scene) = flow_scene {
        body["flow_scene"] = serde_json::json!(scene);
    }
    if let Ok(json) = serde_json::to_string_pretty(&body) {
        let _ = std::fs::write(path, json);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::utils::strip_ansi_len;

    #[test]
    fn glyphs_fit_the_chip_budget() {
        for glyph in glyphs() {
            let width = glyph.as_str().width();
            assert!(
                (2..=5).contains(&width),
                "{glyph:?} is {width} columns, want 2–5"
            );
        }
    }

    #[test]
    fn seed_is_stable() {
        let mark = SessionMark::from_seed("crabigator-test");
        assert_eq!(mark, SessionMark::from_seed("crabigator-test"));
        assert_ne!(mark, SessionMark::from_seed("other-session"));
    }

    #[test]
    fn chip_paints_one_color_pair_and_counts_width() {
        let mark = SessionMark::from_seed("chip-width");
        let chip = mark.chip();
        assert!(chip.contains(mark.glyph));
        assert!(chip.contains(&format!(
            "\x1b[38;2;{};{};{}m",
            mark.fg.0, mark.fg.1, mark.fg.2
        )));
        assert!(chip.contains(&format!(
            "\x1b[48;2;{};{};{}m",
            mark.bg.0, mark.bg.1, mark.bg.2
        )));
        assert_eq!(strip_ansi_len(&chip), mark.width());
        assert_eq!(mark.width(), 1 + mark.glyph.width() + 1);
        assert!(
            chip.contains(&format!("{PAD}{}{PAD}", mark.glyph)),
            "padding is equal on both sides"
        );
    }

    #[test]
    fn mirror_round_trips_and_rejects_unknown_glyphs() {
        let mark = SessionMark::from_seed("mirror-roundtrip");
        let json = serde_json::to_value(mark).unwrap();
        assert_eq!(SessionMark::from_json(&json), Some(mark));

        let mut bad = json.clone();
        bad["glyph"] = serde_json::json!("nope");
        assert_eq!(
            SessionMark::from_mirror(Some(&bad), "mirror-roundtrip"),
            mark
        );
    }

    #[test]
    fn known_seed_is_stable() {
        let mark = SessionMark::from_seed("crabigator-test");
        assert_eq!(mark.glyph, "░█░");
        assert_eq!(mark.bg, (122, 16, 36));
        assert_eq!(mark.fg, (255, 210, 168));
    }

    #[test]
    fn ids_prefer_the_local_session_id() {
        let local = SessionMark::from_seed("local-id");
        assert_eq!(SessionMark::from_ids("local-id", "cloud-id"), local);
        assert_eq!(SessionMark::from_ids("", "local-id"), local);
    }

    #[test]
    fn claim_skips_a_taken_preferred_glyph() {
        let preferred = SessionMark::from_seed("glyph-owner");
        let next = SessionMark::claim("glyph-owner", &[preferred]);
        assert_ne!(next.glyph, preferred.glyph);
    }

    #[test]
    fn live_sessions_get_unique_glyphs_until_the_set_is_full() {
        let mut taken = Vec::new();
        for index in 0..glyphs().len() {
            let mark = SessionMark::claim(&format!("session-{index}"), &taken);
            assert!(
                taken
                    .iter()
                    .all(|other: &SessionMark| other.glyph != mark.glyph),
                "{} collided at {index}",
                mark.glyph
            );
            taken.push(mark);
        }
        assert_eq!(taken.len(), glyphs().len());
        let extra = SessionMark::claim("session-overflow", &taken);
        assert!(taken.iter().any(|mark| mark.glyph == extra.glyph));
        assert!(
            taken
                .iter()
                .filter(|mark| mark.glyph == extra.glyph)
                .all(|mark| (mark.bg, mark.fg) != (extra.bg, extra.fg)),
            "a repeated drawing still changes color"
        );
    }

    #[test]
    fn live_sessions_get_unique_well_spaced_palettes_until_the_set_is_full() {
        let mut taken = Vec::new();
        for index in 0..palettes().len() {
            let mark = SessionMark::claim(&format!("color-session-{index}"), &taken);
            assert!(
                taken
                    .iter()
                    .all(|other: &SessionMark| (other.bg, other.fg) != (mark.bg, mark.fg)),
                "palette collided at {index}: {mark:?}"
            );
            taken.push(mark);
        }
        assert_eq!(taken.len(), palettes().len());

        // The second session lands well across the hue wheel from the first.
        let first_hue = accent_hue(taken[0].bg, taken[0].fg);
        let second_hue = accent_hue(taken[1].bg, taken[1].fg);
        assert!(
            hue_distance(first_hue, second_hue) >= 120,
            "expected opposite hue for second session, got {first_hue:?} vs {second_hue:?}"
        );
    }

    #[test]
    fn live_mirrors_skip_stale_sessions_this_session_and_duplicates() {
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str, body: serde_json::Value| {
            let session = dir.path().join(name);
            std::fs::create_dir_all(&session).unwrap();
            std::fs::write(session.join("inspect.json"), body.to_string()).unwrap();
        };
        let now = 10_000.0;
        write(
            "a",
            serde_json::json!({"session_id": "a", "last_updated": now - 10.0, "flow_scene": "surf"}),
        );
        write(
            "b",
            serde_json::json!({"session_id": "b", "last_updated": now - 1000.0, "flow_scene": "ski"}),
        );
        write(
            "me",
            serde_json::json!({"session_id": "me", "last_updated": now, "flow_scene": "fire"}),
        );
        write(
            "a-alias",
            serde_json::json!({"session_id": "a", "last_updated": now, "flow_scene": "surf"}),
        );
        let pattern = format!("{}/*/inspect.json", dir.path().display());
        let live = live_mirrors_in(&pattern, "me", now);
        let scenes: Vec<&str> = live
            .iter()
            .filter_map(|data| data.get("flow_scene")?.as_str())
            .collect();
        assert_eq!(scenes, vec!["surf"]);
    }
}
