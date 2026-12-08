//! Shared helpers for Crabigator's original Flow scenes: curated OKLCH color
//! washes, soft glow/alpha blending on `Painter`, square-dot braille geometry,
//! and shared night stars/moon.

use crate::flow::night::{moon_cover, moon_pixel, moon_radius, MOON, STAR, STAR_DIM};
use crate::flow::palette::{tint_to, SceneHue};
use crate::flow::pixel_scene::{Painter, CLEAR};
use crate::flow::pixels::{approach, clamp, clamp01, grey, hash, hash1, mix};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};

/// Distinct, vivid companion hues that stay readable under any session wash.
pub const COMPANION_COLORS: [u32; 6] = [0xf26444, 0x3ec4d6, 0xf6c924, 0x52d681, 0xbc7ff4, 0xff85ad];

/// Companion color shifted slightly away from the session hue when too close.
pub fn companion_color(slot: usize, seed: f64) -> u32 {
    let idx = (slot + (seed * 6.0) as usize) % COMPANION_COLORS.len();
    COMPANION_COLORS[idx]
}

/// Build a `SceneDef` for an original scene using curated per-scene accent washes
/// (`figure: true` keeps `Palette::toward` from double-shifting warm lamps and
/// companion marks).
pub const fn custom_def(
    name: &'static str,
    key_hue: f64,
    make: fn(f64) -> Box<dyn Scene>,
) -> SceneDef {
    SceneDef {
        name,
        hue: SceneHue {
            key: key_hue,
            range: 180.0,
            spread: None,
        },
        figure: true,
        make,
    }
}

/// Linear interpolation between two `f64` values (`k` clamped to `0..=1`).
#[inline]
pub fn lerp(a: f64, b: f64, k: f64) -> f64 {
    a + (b - a) * clamp01(k)
}

/// Active OKLCH hue for the current frame. Suppressed while `Tint::Blue` is
/// showing so context-full warnings unmistakably read as blue.
#[inline]
pub fn active_hue(dials: &Dials) -> Option<f64> {
    if dials.tint == Tint::Blue {
        None
    } else {
        dials.accent
    }
}

/// Offset a hue around the 360° OKLCH wheel for harmonious multi-tone palettes.
#[inline]
pub fn shift_hue(hue: f64, delta_deg: f64) -> f64 {
    (hue + delta_deg).rem_euclid(360.0)
}

/// Strongly color a hero prop/figure with the session hue, keeping lightness.
#[inline]
pub fn hero_tint(base: u32, hue: Option<f64>, min_chroma: f64) -> u32 {
    match hue {
        Some(h) => tint_to(base, h, min_chroma),
        None => base,
    }
}

/// Bold curated atmosphere wash: turns `base` toward `hue` by `amount` (0..1),
/// preserving lightness gradients and depth while shifting the whole scene's mood.
#[inline]
pub fn wash_tint(base: u32, hue: Option<f64>, amount: f64, min_chroma: f64) -> u32 {
    match hue {
        Some(h) if amount > 0.0 => mix(base, tint_to(base, h, min_chroma), clamp01(amount)),
        _ => base,
    }
}

/// Smoothly ease a tint blend factor (`smoke` or `blue`).
#[inline]
pub fn ease_tint(current: f64, active: bool) -> f64 {
    approach(current, if active { 1.0 } else { 0.0 }, 0.08)
}

/// Apply smoke desaturation/haze and cold context-blue tint to a palette entry.
#[inline]
pub fn apply_tints(
    base: u32,
    smoke: f64,
    blue: f64,
    smoke_target: u32,
    smoke_amt: f64,
    blue_amt: f64,
) -> u32 {
    let mut c = base;
    if smoke > 0.001 {
        let g = grey(c, clamp01(smoke * smoke_amt));
        c = mix(g, smoke_target, clamp01(smoke * smoke_amt * 0.45));
    }
    if blue > 0.001 {
        let b = tint_to(c, 252.0, 0.12);
        c = mix(c, b, clamp01(blue * blue_amt));
    }
    c
}

/// Normalized active work factor: `0.0` at rest (`still_at_rest` & level <= 1 or
/// waiting), rising smoothly `0.0..=1.0` over `level 1.0..=10.0`.
#[inline]
pub fn work_factor(dials: &Dials, level: f64) -> f64 {
    if dials.at_rest() {
        0.0
    } else {
        clamp01((level - 1.0) / 9.0)
    }
}

/// Alpha-blend `color` onto quadrant pixel `(x, y)`.
#[inline]
pub fn blend_px(p: &mut Painter, x: f64, y: f64, color: u32, alpha: f64, keep: bool) {
    let a = clamp01(alpha);
    if a <= 0.001 {
        return;
    }
    let cur = p.get(x, y);
    let out = if cur == CLEAR || a >= 0.999 {
        color
    } else {
        mix(cur, color, a)
    };
    p.set(x, y, out, keep);
}

/// Additive light lift onto quadrant pixel `(x, y)` for beams, arcs, and bokeh.
#[inline]
pub fn add_px(p: &mut Painter, x: f64, y: f64, color: u32, strength: f64) {
    let s = clamp01(strength);
    if s <= 0.001 {
        return;
    }
    let cur = p.get(x, y);
    if cur == CLEAR {
        p.set(x, y, color, false);
        return;
    }
    let ch = |shift: u32| -> u32 {
        let base = f64::from((cur >> shift) & 255);
        let add = f64::from((color >> shift) & 255) * s;
        (base + add).min(255.0) as u32
    };
    p.set(x, y, (ch(16) << 16) | (ch(8) << 8) | ch(0), false);
}

/// Soft radial bokeh/glow orb in quadrant pixels (aspect-corrected visually round).
pub fn soft_orb(
    p: &mut Painter,
    cx: f64,
    cy: f64,
    r_px: f64,
    color: u32,
    alpha: f64,
    additive: bool,
) {
    let rx = r_px;
    let ry = (r_px * 0.52).max(0.6);
    let x0 = (cx - rx - 1.0).floor().max(0.0) as usize;
    let x1 = ((cx + rx + 1.0).ceil() as usize).min(p.w);
    let y0 = (cy - ry - 1.0).floor().max(0.0) as usize;
    let y1 = ((cy + ry + 1.0).ceil() as usize).min(p.h);
    for y in y0..y1 {
        let dy = (y as f64 + 0.5 - cy) / ry;
        for x in x0..x1 {
            let dx = (x as f64 + 0.5 - cx) / rx;
            let d = (dx * dx + dy * dy).sqrt();
            if d < 1.0 {
                let fall = (1.0 - d * d) * (1.0 - d * d);
                if additive {
                    add_px(p, x as f64, y as f64, color, alpha * fall);
                } else {
                    blend_px(p, x as f64, y as f64, color, alpha * fall, false);
                }
            }
        }
    }
}

/// Crisp line on the square 2x4 braille dot grid.
pub fn dot_line(p: &mut Painter, x0: f64, y0: f64, x1: f64, y1: f64, color: u32) {
    let dx = x1 - x0;
    let dy = y1 - y0;
    let steps = dx.abs().max(dy.abs()).ceil().max(1.0) as usize;
    for i in 0..=steps {
        let f = i as f64 / steps as f64;
        p.dot(x0 + dx * f, y0 + dy * f, color);
    }
}

/// Crisp circle ring on the square 2x4 braille dot grid.
pub fn dot_ring(p: &mut Painter, cx: f64, cy: f64, r: f64, color: u32) {
    if r < 0.4 {
        p.dot(cx, cy, color);
        return;
    }
    let steps = (r * std::f64::consts::TAU * 1.35).ceil().max(8.0) as usize;
    for i in 0..steps {
        let ang = (i as f64 / steps as f64) * std::f64::consts::TAU;
        p.dot(cx + ang.cos() * r, cy + ang.sin() * r, color);
    }
}

/// Draw twinkling stars (braille dots) and optional shared Flow moon across a sky region.
pub fn draw_night_sky(
    p: &mut Painter,
    columns: usize,
    rows: usize,
    tall: bool,
    sky_bottom_py: usize,
    night_k: f64,
    t: f64,
    seed: f64,
    show_moon: bool,
    cloud_dim: f64,
) {
    let vis = clamp01(night_k) * (1.0 - clamp01(cloud_dim));
    if vis <= 0.08 || sky_bottom_py == 0 {
        return;
    }
    let star_limit_dy = (sky_bottom_py * 2).min(p.dh);
    let cells = columns * (sky_bottom_py.div_ceil(2)).max(1);
    let count = (cells / 7).clamp(3, 60);
    for i in 0..count {
        let fi = i as f64;
        let sx = hash1(fi * 31.7 + seed * 3.1) * p.dw as f64;
        let sy = hash1(fi * 59.3 + seed * 7.3) * (star_limit_dy as f64 * 0.92);
        let phase = hash1(fi * 97.1 + seed) * std::f64::consts::TAU;
        let rate = 0.04 + hash1(fi * 17.9 + seed) * 0.06;
        let twinkle = 0.55 + 0.45 * (t * rate + phase).sin();
        let bright = hash(fi, seed, 11.0) > 0.65;
        let base = if bright && twinkle > 0.72 {
            STAR
        } else {
            STAR_DIM
        };
        let bg = p.get(sx, sy * 0.5);
        let bg_c = if bg == CLEAR { 0x050811 } else { bg };
        let col = mix(bg_c, base, clamp(vis * twinkle, 0.0, 1.0));
        p.dot(sx, sy, col);
    }
    if show_moon && sky_bottom_py >= 3 {
        let (mx, my) = moon_pixel(columns as f64, rows as f64);
        let my = my.min((sky_bottom_py as f64 - 1.5).max(1.0));
        let r = moon_radius(tall);
        let x0 = (mx - r - 1.0).floor().max(0.0) as usize;
        let x1 = ((mx + r + 1.0).ceil() as usize).min(p.w);
        let y0 = (my - r - 1.0).floor().max(0.0) as usize;
        let y1 = ((my + r + 1.0).ceil() as usize).min(sky_bottom_py.min(p.h));
        for y in y0..y1 {
            for x in x0..x1 {
                let cov = moon_cover(x as f64, y as f64, mx, my, r);
                if cov > 0.0 {
                    blend_px(p, x as f64, y as f64, MOON, cov * vis, cov > 0.7);
                }
            }
        }
    }
}
