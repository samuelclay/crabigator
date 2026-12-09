//! Bonsai: full-screen living Japanese courtyard garden and blossom wind.
//! Sculptural shaded bonsai tree in a glazed ceramic pot over a reflective
//! stone-rimmed garden pond, framed by swaying bamboo, distant misty Kyoto
//! mountains and tiered pagoda, drifting shadowed clouds, volumetric golden
//! sunlight shafts, a swinging branch paper lantern, a carved stone toro
//! lantern, companion songbirds, and sweeping edge-to-edge blossom ribbons.

use std::f64::consts::{PI, TAU};

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, finished, resting, Crew};
use crate::flow::night::{NIGHT_HORIZON, NIGHT_ZENITH};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, clamp01, hash1, mix, noise1, smoothstep};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, blend_px, companion_color, custom_def, draw_night_sky,
    ease_tint, hero_tint, lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("bonsai", 350.0, |seed| Box::new(Bonsai::new(seed)));

#[derive(Clone, Debug)]
struct Petal {
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    phase: f64,
    amp: f64,
    bright: bool,
    far: bool,
    life: f64,
}

#[derive(Clone, Debug)]
struct PondRipple {
    nx: f64,
    ny: f64,
    age: f64,
    max_r: f64,
}

#[derive(Clone, Copy)]
struct Tuft {
    cx: f64,
    cy: f64,
    rx: f64,
    ry: f64,
    salt: f64,
}

struct TreeGeom {
    pot_cx: f64,
    pot_w: f64,
    pot_h: f64,
    trunk: Vec<(f64, f64, f64)>,
    tufts: Vec<Tuft>,
    hang_a: Option<(f64, f64)>,
    hang_b: Option<(f64, f64)>,
}

#[derive(Debug)]
struct Bonsai {
    ps: PixelScene,
    seed: f64,
    rng: Rng,
    crew: Crew,
    wind_t: f64,
    cloud_t: f64,
    gust: f64,
    pendulum: f64,
    pend_vel: f64,
    bloom: f64,
    smoke_t: f64,
    k_smoke: f64,
    k_blue: f64,
    petals: Vec<Petal>,
    ripples: Vec<PondRipple>,
}

struct Pal {
    sky_top: u32,
    sky_mid: u32,
    sky_bot: u32,
    cloud_hi: u32,
    cloud_sh: u32,
    mtn_far: u32,
    mtn_near: u32,
    pagoda: u32,
    pagoda_hi: u32,
    bamboo_dark: u32,
    bamboo_hi: u32,
    bamboo_leaf: u32,
    pond_top: u32,
    pond_bot: u32,
    pond_ice: u32,
    curb: u32,
    curb_hi: u32,
    pot: u32,
    pot_hi: u32,
    pot_sh: u32,
    pot_stripe: u32,
    moss_hi: u32,
    moss_lo: u32,
    bark: u32,
    bark_hi: u32,
    bud_leaf: u32,
    fol_sh: u32,
    fol_mid: u32,
    fol_hi: u32,
    petal: u32,
    petal_hi: u32,
    autumn_leaf: u32,
    stone: u32,
    stone_hi: u32,
    lamp: u32,
    chochin: u32,
    firefly: u32,
    sunbeam: u32,
    snow_hi: u32,
    snow_sh: u32,
    mist: u32,
}

#[inline]
fn cell_has_keep(p: &Painter, col: usize, row: usize) -> bool {
    let cols = p.w >> 1;
    let rows = p.h >> 1;
    if col >= cols || row >= rows {
        return true;
    }
    let k0 = 2 * row * p.w + 2 * col;
    (p.keep[k0] | p.keep[k0 + 1] | p.keep[k0 + p.w] | p.keep[k0 + p.w + 1]) != 0
}

#[inline]
fn clear_dot_at_px(p: &mut Painter, x: f64, y: f64) {
    if !x.is_finite() || !y.is_finite() || x < 0.0 || y < 0.0 {
        return;
    }
    let xi = x as usize;
    let yi = y as usize;
    if xi < p.w && yi < p.h {
        let cols = p.w >> 1;
        p.dots[(yi >> 1) * cols + (xi >> 1)] = 0;
    }
}

fn clear_dots_on_keep(p: &mut Painter) {
    let cols = p.w >> 1;
    let rows = p.h >> 1;
    for r in 0..rows {
        let base = 2 * r * p.w;
        for c in 0..cols {
            let k0 = base + 2 * c;
            if (p.keep[k0] | p.keep[k0 + 1] | p.keep[k0 + p.w] | p.keep[k0 + p.w + 1]) != 0 {
                p.dots[r * cols + c] = 0;
            }
        }
    }
}

/// Place a braille dot only on cells free of sharp `keep` quadrant silhouettes.
#[inline]
fn safe_dot(p: &mut Painter, dx: f64, dy: f64, color: u32) {
    if !dx.is_finite() || !dy.is_finite() || dx < 0.0 || dy < 0.0 {
        return;
    }
    let xi = dx as usize;
    let yi = dy as usize;
    if xi >= p.dw || yi >= p.dh {
        return;
    }
    if !cell_has_keep(p, xi >> 1, yi >> 2) {
        p.dot(dx, dy, color);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_cloud(
    p: &mut Painter,
    cx: f64,
    cy: f64,
    rx: f64,
    ry: f64,
    hi: u32,
    sh: u32,
    sky_limit: usize,
) {
    let lobes: [(f64, f64, f64, f64); 3] = [
        (-0.52, 0.16, 0.56, 0.72),
        (0.0, -0.06, 0.68, 1.0),
        (0.54, 0.18, 0.52, 0.68),
    ];
    let y_max = sky_limit.min(p.h);
    let x0 = (cx - rx * 1.15).floor().max(0.0) as usize;
    let x1 = ((cx + rx * 1.15).ceil() as usize).min(p.w);
    let y0 = (cy - ry * 1.1).floor().max(0.0) as usize;
    let y1 = ((cy + ry * 0.95).ceil() as usize).min(y_max);
    for y in y0..y1 {
        let yf = y as f64 + 0.5;
        if yf > cy + ry * 0.56 {
            continue;
        }
        for x in x0..x1 {
            let xf = x as f64 + 0.5;
            let mut inside = false;
            let mut best_ny = 1.0_f64;
            for &(ox, oy, srx, sry) in &lobes {
                let lx = (xf - (cx + ox * rx)) / (rx * srx).max(0.6);
                let ly = (yf - (cy + oy * ry)) / (ry * sry).max(0.45);
                if lx * lx + ly * ly <= 1.0 {
                    inside = true;
                    best_ny = best_ny.min(ly);
                }
            }
            if inside {
                let flat_bottom = yf >= cy + ry * 0.18;
                let col = if flat_bottom || best_ny > 0.25 {
                    sh
                } else {
                    hi
                };
                p.set(x as f64, y as f64, col, false);
                clear_dot_at_px(p, x as f64, y as f64);
            }
        }
    }
}

impl Bonsai {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 31.0 + 11.0),
            crew: Crew::new(4, 28.0, 36.0),
            wind_t: seed * 1.9,
            cloud_t: seed * 5.3,
            gust: 0.0,
            pendulum: 0.0,
            pend_vel: 0.0,
            bloom: 0.0,
            smoke_t: seed * 4.1,
            k_smoke: 0.0,
            k_blue: 0.0,
            petals: Vec::new(),
            ripples: Vec::new(),
        }
    }

    fn palette(&self, d: &PixelDials, work: f64) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let sky_hue = hue.map(|h| shift_hue(h, -32.0));
        let fol_hi_hue = hue.map(|h| shift_hue(h, -12.0));
        let fol_sh_hue = hue.map(|h| shift_hue(h, 16.0));
        let pot_hue = hue.map(|h| shift_hue(h, 28.0));
        let pond_hue = hue.map(|h| shift_hue(h, -22.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;
        let mood = smoothstep(0.0, 0.85, work);

        // Warm golden morning at idle -> vivid luminous spring azure at peak.
        let day_top_raw = mix(0x5b89c7, 0x2f8ad8, mood);
        let day_mid_raw = mix(0x9fbce0, 0x7bc2ef, mood);
        let day_bot_raw = mix(0xf8cfa2, 0xdcf2fc, mood);
        let day_top = wash_tint(day_top_raw, sky_hue, 0.56, 0.11);
        let day_mid = wash_tint(day_mid_raw, sky_hue, 0.52, 0.09);
        let day_bot = wash_tint(day_bot_raw, hue.map(|h| shift_hue(h, -10.0)), 0.48, 0.08);

        let night_top = wash_tint(NIGHT_ZENITH, sky_hue, 0.46, 0.05);
        let night_mid = wash_tint(0x0c162d, sky_hue, 0.48, 0.06);
        let night_bot = wash_tint(mix(NIGHT_HORIZON, 0x182744, 0.65), sky_hue, 0.50, 0.07);

        let at = |c: u32, sa: f64, ba: f64| apply_tints(c, s, b, 0x7d7468, sa, ba);
        let sky_top = at(mix(day_top, night_top, n), 0.76, 0.68);
        let sky_mid = at(mix(day_mid, night_mid, n), 0.76, 0.66);
        let sky_bot = at(mix(day_bot, night_bot, n), 0.78, 0.64);

        let cloud_hi_day = mix(0xfff4e6, 0xffffff, mood);
        let cloud_sh_day = wash_tint(mix(0xe0c8be, 0xcadff0, mood), sky_hue, 0.46, 0.05);
        let cloud_hi = at(mix(cloud_hi_day, 0x3b4966, n), 0.72, 0.42);
        let cloud_sh = at(mix(cloud_sh_day, 0x222c42, n), 0.74, 0.50);

        let mtn_far_day = wash_tint(mix(0xa2adc2, 0x8bb4cf, mood), sky_hue, 0.54, 0.07);
        let mtn_near_day = wash_tint(mix(0x6c8696, 0x528896, mood), pond_hue, 0.50, 0.07);
        let mtn_far = at(mix(mtn_far_day, 0x162138, n), 0.74, 0.64);
        let mtn_near = at(mix(mtn_near_day, 0x0e1728, n), 0.74, 0.66);

        let pagoda = at(mix(0x3a3238, 0x0b0f1b, n * 0.85), 0.62, 0.58);
        let pagoda_hi = at(
            mix(hero_tint(0x8e424c, hue, 0.14), 0x222b40, n * 0.82),
            0.66,
            0.55,
        );

        let bamboo_dark = at(mix(0x286e42, 0x0c241b, n), 0.76, 0.66);
        let bamboo_hi = at(mix(0x4ea85e, 0x17402f, n), 0.76, 0.64);
        let bamboo_leaf = at(mix(0x6ec96b, 0x1f523b, n), 0.76, 0.62);

        let pond_top_day = wash_tint(mix(0x4f8ca6, 0x2d8eb0, mood), pond_hue, 0.56, 0.10);
        let pond_bot_day = wash_tint(mix(0x1f4860, 0x114964, mood), pond_hue, 0.54, 0.09);
        let pond_top = at(mix(pond_top_day, 0x0b1a30, n), 0.76, 0.72);
        let pond_bot = at(mix(pond_bot_day, 0x050c19, n), 0.76, 0.74);

        let curb = at(mix(0x8c8a84, 0x293245, n), 0.62, 0.56);
        let curb_hi = at(mix(0xbcb8ae, 0x46546e, n), 0.60, 0.46);

        let pot_base = wash_tint(0x2d5e78, pot_hue, 0.60, 0.12);
        let pot = at(mix(pot_base, mix(pot_base, 0x0a0f1a, 0.56), n), 0.68, 0.58);
        let pot_hi = mix(pot, 0xf2f7ff, 0.22 * (1.0 - n * 0.4));
        let pot_sh = mix(pot, 0x06080f, 0.44);
        let stripe_base = hero_tint(0xf088ad, hue, 0.20);
        let pot_stripe = at(
            mix(stripe_base, mix(stripe_base, 0x141928, 0.42), n),
            0.74,
            0.52,
        );

        let moss_hi = at(mix(0x6cb852, 0x1e402b, n), 0.78, 0.62);
        let moss_lo = at(mix(0x3f7b37, 0x11271b, n), 0.78, 0.66);
        let bark = at(mix(0x523426, 0x1c1415, n), 0.66, 0.48);
        let bark_hi = at(mix(0x825842, 0x35282a, n), 0.66, 0.45);
        let bud_leaf = at(mix(0x509e4e, 0x1a3829, n), 0.78, 0.62);

        // Hero species foliage: natural sakura pink -> any OKLCH Japanese species.
        let fol_sh_base = hero_tint(0xb23f6b, fol_sh_hue, 0.19);
        let fol_mid_base = hero_tint(0xf48cb2, hue, 0.21);
        let fol_hi_base = hero_tint(0xffdce9, fol_hi_hue, 0.17);

        let fol_sh_smoke = mix(fol_sh_base, 0x875e3d, s * 0.65);
        let fol_mid_smoke = mix(fol_mid_base, 0xb88652, s * 0.62);
        let fol_hi_smoke = mix(fol_hi_base, 0xd8b482, s * 0.58);

        let fol_sh = at(
            mix(fol_sh_smoke, mix(fol_sh_smoke, 0x12172b, 0.54), n),
            0.62,
            0.58,
        );
        let fol_mid = at(
            mix(fol_mid_smoke, mix(fol_mid_smoke, 0x202944, 0.46), n),
            0.60,
            0.54,
        );
        let fol_hi = at(
            mix(fol_hi_smoke, mix(fol_hi_smoke, 0x7384aa, 0.40), n),
            0.56,
            0.46,
        );

        let petal = at(mix(fol_mid_base, 0xe2e8fb, n * 0.34), 0.72, 0.48);
        let petal_hi = at(mix(fol_hi_base, 0xf7f9ff, n * 0.38), 0.68, 0.36);
        let autumn_leaf = mix(0xb8824c, 0x6c5a46, n * 0.55);

        let stone = at(mix(0x747878, 0x272f40, n), 0.58, 0.50);
        let stone_hi = at(mix(0xa8aba5, 0x4b5870, n), 0.56, 0.44);
        let lamp = if b > 0.01 {
            mix(0xffcf64, 0xa8e8ff, b * 0.55)
        } else {
            0xffcf64
        };
        let chochin = if b > 0.01 {
            mix(0xff8e4a, 0x8ad8ff, b * 0.60)
        } else {
            mix(0xff8a46, 0xffd06e, n * 0.45)
        };
        let sunbeam = wash_tint(mix(0xffe6b0, 0xfff6d2, mood), fol_hi_hue, 0.34, 0.06);

        Pal {
            sky_top,
            sky_mid,
            sky_bot,
            cloud_hi,
            cloud_sh,
            mtn_far,
            mtn_near,
            pagoda,
            pagoda_hi,
            bamboo_dark,
            bamboo_hi,
            bamboo_leaf,
            pond_top,
            pond_bot,
            pond_ice: mix(0xc8ebff, 0x3b5878, n * 0.65),
            curb,
            curb_hi,
            pot,
            pot_hi,
            pot_sh,
            pot_stripe,
            moss_hi,
            moss_lo,
            bark,
            bark_hi,
            bud_leaf,
            fol_sh,
            fol_mid,
            fol_hi,
            petal,
            petal_hi,
            autumn_leaf,
            stone,
            stone_hi,
            lamp,
            chochin,
            firefly: if b > 0.01 {
                mix(0xffe47a, 0xa8ecff, b * 0.68)
            } else {
                0xffe47a
            },
            sunbeam,
            snow_hi: mix(0xf6fbff, 0xb8cde4, n * 0.55),
            snow_sh: mix(0xc8e4f6, 0x5c7596, n * 0.55),
            mist: at(mix(0xe8f1f6, 0x2c3c58, n), 0.72, 0.48),
        }
    }

    fn build_tree(&self, w: f64, h: f64, tall: bool, pond_y: f64, sway: f64) -> TreeGeom {
        let wide_cascade = !tall && w >= 96.0 && w / h.max(1.0) >= 6.0;
        let pot_w = if tall {
            (w * 0.48).clamp(8.0, 22.0)
        } else if wide_cascade {
            (w * 0.14).clamp(12.0, 28.0)
        } else {
            (w * 0.35).clamp(6.0, 24.0)
        };
        let pot_h = if tall {
            (h * 0.075).clamp(2.0, 6.5)
        } else if h <= 8.0 {
            1.8
        } else {
            (h * 0.18).clamp(1.8, 4.5)
        };
        let pot_cx = if tall {
            w * 0.52
        } else if wide_cascade {
            w * 0.28
        } else if w >= 28.0 {
            w * 0.53
        } else {
            w * 0.50
        };

        let pot_top = (pond_y - pot_h).max(1.8);
        let tree_h = (pot_top - 0.8).max(2.6);

        let mut trunk = Vec::new();
        let mut tufts = Vec::new();
        let mut hang_a = None;
        let mut hang_b = None;

        if tall {
            // Ancient 6-tier upright chokkan bonsai soaring up the spine.
            let steps = 20usize;
            for i in 0..=steps {
                let f = i as f64 / steps as f64;
                let curve =
                    (f * TAU * 0.85 + self.seed * 0.3).sin() * (w * 0.13) * (1.0 - f * 0.38);
                let x = pot_cx + curve + sway * f * f * 1.5;
                let y = pot_top - f * tree_h * 0.86;
                let r = lerp((w * 0.095).clamp(1.2, 3.6), 0.55, f.powf(0.72));
                trunk.push((x, y, r));
            }
            let tiers: [(f64, f64, f64, f64); 6] = [
                (0.28, -0.27, 0.29, 0.058),
                (0.42, 0.26, 0.30, 0.060),
                (0.56, -0.24, 0.28, 0.056),
                (0.69, 0.22, 0.26, 0.054),
                (0.81, -0.15, 0.24, 0.050),
                (0.90, 0.02, 0.31, 0.062),
            ];
            for (idx, (fy, ox, rxf, ryf)) in tiers.into_iter().enumerate() {
                let s_off = sway * fy * fy * 1.9;
                let cx = pot_cx + ox * w + s_off;
                let cy = pot_top - fy * tree_h;
                let rx = (w * rxf).clamp(3.0, 14.5);
                let ry = (tree_h * ryf).clamp(1.4, 5.6);
                tufts.push(Tuft {
                    cx,
                    cy,
                    rx,
                    ry,
                    salt: idx as f64 * 2.17,
                });
            }
            if let Some(t0) = tufts.first() {
                hang_a = Some((t0.cx - t0.rx * 0.52, t0.cy + t0.ry * 0.72));
            }
            if let Some(t3) = tufts.get(3) {
                hang_b = Some((t3.cx + t3.rx * 0.50, t3.cy + t3.ry * 0.72));
            }
        } else if wide_cascade {
            // Sweeping fukinagashi wind-swept horizontal cascade across wide bands.
            let span = (w * 0.42).clamp(24.0, 98.0);
            let steps = 18usize;
            for i in 0..=steps {
                let f = i as f64 / steps as f64;
                let x = pot_cx + f.powf(0.9) * span * 0.88 + sway * f * 1.8;
                let arch = (f * PI).sin() * tree_h * 0.38;
                let y = pot_top - f * tree_h * 0.56 - arch * 0.70;
                let r = lerp((pot_w * 0.14).clamp(1.1, 2.8), 0.55, f);
                trunk.push((x, y, r));
            }
            let pads: [(f64, f64, f64, f64); 6] = [
                (-0.04, 0.56, 0.15, 0.31),
                (0.16, 0.78, 0.19, 0.34),
                (0.36, 0.72, 0.20, 0.32),
                (0.56, 0.64, 0.19, 0.30),
                (0.76, 0.52, 0.18, 0.28),
                (0.95, 0.40, 0.15, 0.25),
            ];
            for (idx, (fx, fy, rxf, ryf)) in pads.into_iter().enumerate() {
                let cx = pot_cx + fx * span + sway * (0.45 + fx.max(0.0) * 1.45);
                let cy = pot_top - fy * tree_h;
                tufts.push(Tuft {
                    cx,
                    cy,
                    rx: (span * rxf).clamp(3.6, 20.0),
                    ry: (tree_h * ryf).clamp(1.2, 4.8),
                    salt: idx as f64 * 1.93,
                });
            }
            if let Some(t4) = tufts.get(4) {
                hang_a = Some((t4.cx + t4.rx * 0.15, t4.cy + t4.ry * 0.75));
            }
        } else {
            // Bold classic informal upright moyogi S-curve (unmistakable even at 15x4!).
            let steps = 12usize;
            for i in 0..=steps {
                let f = i as f64 / steps as f64;
                let s_curve = (f * PI * 1.38).sin() * (w * 0.085);
                let x = pot_cx - s_curve * 0.52 + f * w * 0.04 + sway * f * 1.2;
                let y = pot_top - f * tree_h * 0.76;
                let r = lerp((w * 0.052).clamp(0.75, 2.5), 0.5, f);
                trunk.push((x, y, r));
            }
            let base_rx = (w * 0.23).clamp(2.5, 16.5);
            let base_ry = (tree_h * 0.29).clamp(1.05, 4.6);
            tufts.push(Tuft {
                cx: pot_cx - base_rx * 0.86 + sway * 0.90,
                cy: pot_top - tree_h * 0.52,
                rx: base_rx * 0.86,
                ry: base_ry * 0.90,
                salt: 1.1,
            });
            tufts.push(Tuft {
                cx: pot_cx + base_rx * 0.94 + sway * 1.12,
                cy: pot_top - tree_h * 0.58,
                rx: base_rx * 0.94,
                ry: base_ry * 0.92,
                salt: 2.7,
            });
            tufts.push(Tuft {
                cx: pot_cx + base_rx * 0.04 + sway * 1.32,
                cy: pot_top - tree_h * 0.82,
                rx: base_rx * 1.12,
                ry: base_ry * 1.04,
                salt: 4.3,
            });
            if w >= 40.0 && h >= 12.0 {
                tufts.push(Tuft {
                    cx: pot_cx - base_rx * 0.44 + sway * 1.16,
                    cy: pot_top - tree_h * 0.71,
                    rx: base_rx * 0.78,
                    ry: base_ry * 0.80,
                    salt: 5.9,
                });
                tufts.push(Tuft {
                    cx: pot_cx + base_rx * 0.54 + sway * 1.22,
                    cy: pot_top - tree_h * 0.73,
                    rx: base_rx * 0.78,
                    ry: base_ry * 0.78,
                    salt: 7.4,
                });
            }
            if w >= 66.0 && h >= 18.0 {
                tufts.push(Tuft {
                    cx: pot_cx + base_rx * 1.24 + sway * 1.25,
                    cy: pot_top - tree_h * 0.44,
                    rx: base_rx * 0.62,
                    ry: base_ry * 0.66,
                    salt: 9.1,
                });
            }
            // Dangle the glowing paper chochin lantern under the lower right outstretched arm.
            if w >= 36.0 && h >= 12.0 {
                let anchor_tuft = tufts.get(5).unwrap_or(&tufts[1]);
                hang_a = Some((
                    anchor_tuft.cx + anchor_tuft.rx * 0.34,
                    anchor_tuft.cy + anchor_tuft.ry * 0.75,
                ));
            }
        }

        TreeGeom {
            pot_cx,
            pot_w,
            pot_h,
            trunk,
            tufts,
            hang_a,
            hang_b,
        }
    }

    fn draw_branch(p: &mut Painter, from: (f64, f64), to: (f64, f64), r: f64, pal: &Pal) {
        let (x0, y0) = from;
        let (x1, y1) = to;
        let steps = ((x1 - x0).abs().max((y1 - y0).abs()) * 2.0).ceil().max(2.0) as usize;
        for i in 0..=steps {
            let f = i as f64 / steps as f64;
            let cx = lerp(x0, x1, f);
            let cy = lerp(y0, y1, f);
            let rad = (r * (1.0 - f * 0.52)).max(0.45);
            let xi0 = (cx - rad).floor().max(0.0) as usize;
            let xi1 = ((cx + rad).ceil() as usize).min(p.w.saturating_sub(1));
            let yi0 = (cy - rad * 0.55).floor().max(0.0) as usize;
            let yi1 = ((cy + rad * 0.55).ceil() as usize).min(p.h.saturating_sub(1));
            if xi0 > xi1 || yi0 > yi1 {
                continue;
            }
            for yy in yi0..=yi1 {
                for xx in xi0..=xi1 {
                    let dx = xx as f64 - cx;
                    let dy = (yy as f64 - cy) * 1.8;
                    if dx * dx + dy * dy <= rad * rad + 0.16 {
                        let col = if dx < 0.0 && dy <= 0.12 {
                            pal.bark_hi
                        } else {
                            pal.bark
                        };
                        p.set(xx as f64, yy as f64, col, true);
                    }
                }
            }
        }
    }

    fn draw_pagoda(
        &self,
        p: &mut Painter,
        px: f64,
        base_y: f64,
        tiers: usize,
        pal: &Pal,
        night: f64,
    ) {
        let mut y = base_y;
        for t in 0..tiers {
            let half_roof = (tiers - t) as f64 * 1.15 + 1.0;
            let half_body = (half_roof - 0.9).max(0.5);
            let body_y = y - 0.9;
            // Story body
            let bx0 = (px - half_body).round();
            let bx1 = (px + half_body).round();
            let mut x = bx0;
            while x <= bx1 {
                p.set(x, body_y, pal.pagoda, true);
                x += 1.0;
            }
            if night > 0.30 && t == 0 && p.w >= 56 {
                p.lamp(px, body_y, mix(pal.pagoda, pal.lamp, night * 0.78));
            }
            // Sweeping upturned eave roof
            let roof_y = body_y - 0.9;
            let rx0 = (px - half_roof).round();
            let rx1 = (px + half_roof).round();
            let mut rx = rx0;
            while rx <= rx1 {
                let is_tip = (rx - rx0).abs() < 0.5 || (rx - rx1).abs() < 0.5;
                let ry = if is_tip && half_roof >= 2.2 {
                    roof_y - 0.35
                } else {
                    roof_y
                };
                let mut rc = if is_tip { pal.pagoda_hi } else { pal.pagoda };
                if self.k_blue > 0.25 {
                    rc = mix(rc, pal.snow_hi, self.k_blue * 0.72);
                }
                p.set(rx, ry, rc, true);
                rx += 1.0;
            }
            y = roof_y - 0.25;
        }
        // Spire finial
        p.set(px, (y - 0.8).max(0.0), pal.pagoda_hi, true);
        if tiers >= 3 {
            p.set(px, (y - 1.7).max(0.0), pal.pagoda_hi, true);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_bamboo_stalk(
        &self,
        p: &mut Painter,
        base_x: f64,
        base_y: f64,
        stalk_h: f64,
        sway: f64,
        side: f64,
        salt: f64,
        pal: &Pal,
    ) {
        let steps = stalk_h.ceil().max(2.0) as usize;
        let phase = self.wind_t * 0.85 + salt * 3.1;
        for i in 0..steps {
            let f = i as f64 / steps.max(1) as f64;
            let bend = (sway * 1.15 + (phase - f * 1.7).sin() * 0.32) * f * f;
            let sx = base_x + bend;
            let sy = base_y - i as f64;
            if sy < 0.0 {
                break;
            }
            let is_node = i > 0 && i % 3 == 0;
            let col = if is_node {
                if self.k_blue > 0.45 {
                    mix(pal.bamboo_dark, pal.snow_hi, self.k_blue * 0.55)
                } else {
                    pal.bamboo_dark
                }
            } else if f > 0.5 {
                pal.bamboo_hi
            } else {
                pal.bamboo_dark
            };
            p.set(sx, sy, col, false);
            // Swaying leafy frond tips branching inward into the garden
            if f > 0.38 && (is_node || i + 1 == steps) {
                let dir = if (i / 3) % 2 == 0 { side } else { -side * 0.65 };
                let droop = if self.k_blue > 0.4 { 0.35 } else { 0.0 };
                let leaf_col = if self.k_blue > 0.35 && i % 2 == 0 {
                    mix(pal.bamboo_leaf, pal.snow_hi, self.k_blue * 0.68)
                } else {
                    pal.bamboo_leaf
                };
                p.set(sx + dir.signum(), sy - 0.2 + droop, leaf_col, false);
                if p.w >= 44 && f > 0.55 {
                    p.set(
                        sx + dir.signum() * 2.0 + sway * 0.18,
                        sy + 0.25 + droop,
                        leaf_col,
                        false,
                    );
                }
            }
        }
    }

    fn draw_chochin(
        &self,
        p: &mut Painter,
        anchor: (f64, f64),
        cord_len: f64,
        pal: &Pal,
        d: &PixelDials,
    ) {
        let ang = self.pendulum;
        let lx = anchor.0 + ang.sin() * cord_len;
        let ly = anchor.1 + ang.cos() * cord_len;
        // Subtle cord connecting branch to lantern
        if cord_len >= 1.6 {
            let mx = lerp(anchor.0, lx, 0.5);
            let my = lerp(anchor.1, ly, 0.5);
            p.set(mx, my, pal.bark, true);
        }
        let pulse = 0.86 + 0.14 * (d.t * 0.09 + self.seed * 2.3 + anchor.0 * 0.2).sin();
        let halo = clamp01(0.16 + d.night * 0.72 + d.wait * 0.28) * pulse;
        if d.night > 0.08 || d.wait > 0.15 {
            soft_orb(p, lx, ly, 2.8 + d.night * 2.8, pal.lamp, halo * 0.34, true);
        }
        p.lamp(
            lx,
            ly,
            mix(pal.chochin, pal.lamp, clamp01(0.35 + d.night * 0.55)),
        );
        if p.h >= 20 {
            p.set(lx, (ly + 0.9).min(p.h as f64 - 1.0), pal.chochin, true);
        }
    }

    fn render(&self, p: &mut Painter, d: &PixelDials) {
        if p.w == 0 || p.h == 0 {
            return;
        }
        let w = p.w as f64;
        let h = p.h as f64;
        let work = work_factor(&self.ps.dials, d.level);
        let pal = self.palette(d, work);

        let pond_h = if d.tall {
            (h * 0.16).clamp(5.0, 17.0)
        } else if h <= 6.0 {
            1.0
        } else if h <= 10.0 {
            2.0
        } else {
            (h * 0.24).clamp(3.0, 6.5)
        };
        let pond_y = (h - pond_h).floor().max(2.0);
        let pond_yi = (pond_y as usize).min(p.h);
        let sky_denom = pond_y.max(1.0);

        // 1. Clean 3-stop sky gradient (golden dawn at idle -> luminous azure at peak)
        for y in 0..pond_yi {
            let fy = y as f64 / sky_denom;
            let col = if fy < 0.48 {
                mix(pal.sky_top, pal.sky_mid, fy / 0.48)
            } else {
                mix(pal.sky_mid, pal.sky_bot, (fy - 0.48) / 0.52)
            };
            for x in 0..p.w {
                p.set(x as f64, y as f64, col, false);
            }
        }

        // 2. Night twinkling stars & shared Flow moon
        if d.night > 0.08 {
            draw_night_sky(
                p,
                d.columns,
                d.rows,
                d.tall,
                pond_yi,
                d.night,
                d.t,
                self.seed,
                true,
                self.k_smoke * 0.72,
            );
        }

        // 3. Drifting crisp puffy shadowed clouds across the sky
        if pond_yi >= 5 && p.w >= 20 {
            let cloud_n = if w >= 140.0 {
                6
            } else if w >= 60.0 {
                4
            } else if w >= 36.0 {
                2
            } else {
                1
            };
            let span = w + 24.0;
            for i in 0..cloud_n {
                let fi = i as f64;
                let base = (fi + 0.35) / cloud_n as f64 * span + hash1(fi * 19.3 + self.seed) * 9.0;
                let speed = 0.55 + hash1(fi * 41.7 + self.seed) * 0.45;
                let cx = (base + self.cloud_t * speed).rem_euclid(span) - 12.0;
                let cy_frac = if d.tall {
                    0.09 + hash1(fi * 29.1 + self.seed) * 0.24
                } else {
                    0.18 + hash1(fi * 29.1 + self.seed) * 0.24
                };
                let cy = (pond_y * cy_frac).max(1.2);
                let rx = if w <= 32.0 {
                    3.6
                } else {
                    (3.8 + hash1(fi * 13.7 + self.seed) * 4.8).min(w * 0.16)
                };
                let ry = if pond_y <= 7.0 {
                    1.05
                } else {
                    (1.3 + hash1(fi * 61.3 + self.seed) * 1.1).min(pond_y * 0.22)
                };
                draw_cloud(p, cx, cy, rx, ry, pal.cloud_hi, pal.cloud_sh, pond_yi);
            }
        }

        // 4. Layered distant hazy Kyoto mountains + tiny tiered pagoda silhouette
        let mut pagoda_base_y = pond_y - 2.0;
        let pagoda_x = if d.tall {
            w * 0.19
        } else if w >= 120.0 {
            w * 0.80
        } else {
            w * 0.16
        };
        if pond_yi >= 5 {
            let far_scale = if d.tall {
                (h * 0.11).clamp(3.0, 11.0)
            } else {
                (pond_y * 0.36).clamp(1.2, 6.8)
            };
            let near_scale = far_scale * 0.62;
            for x in 0..p.w {
                let xf = x as f64;
                let u = xf / w.max(1.0);
                let far_h = (noise1(xf * 0.055 + self.seed, 11.0) * 0.65
                    + (u * PI * 2.2 + self.seed).sin() * 0.22
                    + 0.28)
                    * far_scale;
                let far_top = (pond_y - far_h).floor().max(1.0) as usize;
                for y in far_top..pond_yi {
                    blend_px(p, xf, y as f64, pal.mtn_far, 0.72, false);
                    clear_dot_at_px(p, xf, y as f64);
                }
                let near_h = (noise1(xf * 0.095 + self.seed + 7.0, 29.0) * 0.58
                    + (u * PI * 3.1 - self.seed * 0.7).cos() * 0.20
                    + 0.24)
                    * near_scale;
                let near_top = (pond_y - near_h).floor().max(1.0) as usize;
                if (xf - pagoda_x).abs() < 0.6 {
                    pagoda_base_y = (pond_y - far_h * 0.72).max(2.5);
                }
                for y in near_top..pond_yi {
                    blend_px(p, xf, y as f64, pal.mtn_near, 0.80, false);
                    clear_dot_at_px(p, xf, y as f64);
                }
            }
            // Crisp tiered Kyoto wooden pagoda peeking through valley mist (w >= 40)
            if p.w >= 40 && pond_yi >= 7 {
                let tiers = if pond_yi >= 13 { 3 } else { 2 };
                self.draw_pagoda(p, pagoda_x, pagoda_base_y, tiers, &pal, d.night);
            }
        }

        // 5. Soft drifting valley mist layers
        if pond_yi >= 8 {
            let bands = if d.tall { 4 } else { 1 };
            for band in 0..bands {
                let fb = band as f64;
                let by = if d.tall {
                    pond_y * (0.26 + fb * 0.19)
                } else {
                    pond_y - (pond_y * 0.14).clamp(1.0, 3.0)
                };
                let bh = if d.tall {
                    (h * 0.045).clamp(1.6, 4.2)
                } else {
                    (pond_y * 0.12).clamp(0.9, 2.2)
                };
                let y0 = (by - bh).floor().max(0.0) as usize;
                let y1 = ((by + bh).ceil() as usize).min(pond_yi);
                for y in y0..y1 {
                    let vy = 1.0 - ((y as f64 - by) / bh.max(0.5)).abs();
                    for x in 0..p.w {
                        let wave = 0.5
                            + 0.5
                                * (x as f64 * 0.12 - self.cloud_t * 0.14 + fb * 2.4 + self.seed)
                                    .sin();
                        let alpha = vy * wave * if d.tall { 0.22 } else { 0.18 };
                        blend_px(p, x as f64, y as f64, pal.mist, alpha, false);
                    }
                }
            }
        }

        // 6. Slow drifting diagonal golden volumetric sunlight shafts
        let beam_vis =
            (1.0 - d.night * 0.88) * (1.0 - self.k_smoke * 0.78) * lerp(0.08, 0.22, work);
        if beam_vis > 0.02 && pond_yi >= 5 {
            let ray_n = if w >= 120.0 {
                5
            } else if w >= 44.0 {
                3
            } else {
                2
            };
            let span = w + 18.0;
            for i in 0..ray_n {
                let fi = i as f64;
                let bx0 = ((fi + 0.25) / ray_n as f64 * span + self.cloud_t * 0.38)
                    .rem_euclid(span)
                    - 10.0;
                let bw = (w * 0.065).clamp(1.3, 6.2);
                let shimmer = 0.72 + 0.28 * (self.wind_t * 0.22 + fi * 1.9).sin();
                for y in 0..pond_yi {
                    let yf = y as f64;
                    let cx = bx0 + yf * 0.78;
                    let fade = (1.0 - yf / sky_denom * 0.52) * beam_vis * shimmer;
                    let x0 = (cx - bw).floor().max(0.0) as usize;
                    let x1 = ((cx + bw).ceil() as usize).min(p.w);
                    for x in x0..x1 {
                        let dist = ((x as f64 - cx) / bw.max(0.5)).abs();
                        if dist < 1.0 {
                            add_px(p, x as f64, yf, pal.sunbeam, fade * (1.0 - dist * dist));
                        }
                    }
                }
            }
        }

        // Compute smooth unified garden wind sway (shared across bonsai, bamboo, and lantern!)
        let rest = self.ps.dials.at_rest();
        let sway = if rest {
            (self.wind_t * 0.55).sin() * 0.26
        } else {
            self.gust * (0.95 + work * 2.4) + (self.wind_t * 1.15).sin() * (0.32 + work * 0.90)
        };

        // 7. Far-depth background drifting blossom petals / snowflakes
        for pt in &self.petals {
            if !pt.far {
                continue;
            }
            let px = pt.x * p.dw as f64;
            let py = pt.y * (pond_y * 2.0);
            let raw = if self.k_blue > 0.50 {
                pal.snow_hi
            } else if self.k_smoke > 0.45 {
                pal.autumn_leaf
            } else if pt.bright {
                pal.petal_hi
            } else {
                pal.petal
            };
            let bg = mix(pal.sky_mid, pal.sky_bot, clamp01(pt.y));
            safe_dot(p, px, py, mix(bg, raw, 0.72));
        }

        // 8. Tall slender swaying emerald bamboo stalks framing edge(s)
        if p.w >= 24 && pond_yi >= 5 {
            let stalks: &[(f64, f64, f64, f64)] = if w >= 120.0 {
                &[
                    (0.02, 0.90, 1.0, 1.0),
                    (0.04, 0.74, 1.0, 2.0),
                    (0.065, 0.82, 1.0, 3.0),
                    (0.92, 0.80, -1.0, 4.0),
                    (0.95, 0.92, -1.0, 5.0),
                    (0.975, 0.76, -1.0, 6.0),
                ]
            } else if d.tall {
                &[
                    (0.07, 0.34, 1.0, 1.0),
                    (0.13, 0.24, 1.0, 2.0),
                    (0.89, 0.38, -1.0, 3.0),
                    (0.94, 0.26, -1.0, 4.0),
                ]
            } else if w >= 42.0 {
                &[
                    (0.04, 0.86, 1.0, 1.0),
                    (0.085, 0.68, 1.0, 2.0),
                    (0.915, 0.72, -1.0, 3.0),
                    (0.955, 0.88, -1.0, 4.0),
                ]
            } else {
                // Compact 15x4: clean single swaying bamboo stalk on far right
                &[(0.92, 0.84, -1.0, 1.0)]
            };
            for &(nx, hf, side, salt) in stalks {
                self.draw_bamboo_stalk(
                    p,
                    nx * w,
                    pond_y - 0.5,
                    pond_y * hf,
                    sway,
                    side,
                    salt,
                    &pal,
                );
            }
        }

        // Build hero bonsai geometry early so the courtyard pond mirrors its exact blossoms & lantern!
        let tree = self.build_tree(w, h, d.tall, pond_y, sway);
        let pot_top = (pond_y - tree.pot_h).max(1.8);
        let pot_l = tree.pot_cx - tree.pot_w * 0.5;
        let pot_r = tree.pot_cx + tree.pot_w * 0.5;

        // Stone toro lantern coordinates
        let show_lantern = w >= 20.0;
        let wide_cascade = !d.tall && w >= 96.0 && w / h.max(1.0) >= 6.0;
        let lan_x = if wide_cascade {
            (pot_r + w * 0.44).min(w - 6.0)
        } else if pot_l >= 5.0 {
            (pot_l - (w * 0.12).clamp(3.0, 8.5)).max(3.0)
        } else {
            (pot_r + 3.0).min(w - 2.5)
        };
        let lan_h = if d.tall {
            (h * 0.085).clamp(3.0, 7.5)
        } else {
            (pond_y * 0.38).clamp(2.2, 5.2)
        };
        let lan_flame_y = (pond_y - lan_h * 0.58).max(1.0);
        let cord_len = if d.tall {
            2.6
        } else if h >= 18.0 {
            2.1
        } else {
            1.4
        };
        let chochin_x = tree
            .hang_a
            .map(|(ax, _)| ax + self.pendulum.sin() * cord_len);

        // 9. Calm stone-rimmed courtyard garden pond with blossom & lantern reflections
        let pond_rows = p.h.saturating_sub(pond_yi).max(1) as f64;
        for y in pond_yi..p.h {
            let yf = y as f64;
            let row_f = (y - pond_yi) as f64 / pond_rows;
            let is_curb = y == pond_yi && pond_h >= 2.5;
            for x in 0..p.w {
                let xf = x as f64;
                if is_curb {
                    let seam = x % 7 == 0;
                    let mut cc = if seam { pal.curb } else { pal.curb_hi };
                    if self.k_blue > 0.25 {
                        cc = mix(cc, pal.snow_hi, self.k_blue * 0.76);
                    }
                    p.set(xf, yf, cc, false);
                    continue;
                }
                let mut col = mix(pal.pond_top, pal.pond_bot, row_f.powf(0.85));
                let shimmer = (xf * 0.28 + self.wind_t * (0.45 + work * 0.55) + yf * 1.4).sin();

                if self.k_blue > 0.35 {
                    // Frozen winter frost-blue ice pond with crisp diagonal sheen bands
                    let band = ((xf * 0.16 + yf * 0.95).sin() * 0.5 + 0.5).powf(3.0);
                    col = mix(col, pal.pond_ice, self.k_blue * (0.34 + band * 0.42));
                } else {
                    // Mirrored blossom foliage reflection rippled gently across the pond
                    let rx = xf + shimmer * (0.35 + work * 0.65);
                    let mut refl_k = 0.0_f64;
                    let mut refl_hi = false;
                    for tuft in &tree.tufts {
                        let dx = (rx - tuft.cx) / (tuft.rx * 1.08).max(1.0);
                        if dx.abs() < 1.0 {
                            let strength = (1.0 - dx * dx) * (1.0 - row_f * 0.48);
                            if strength > refl_k {
                                refl_k = strength;
                                refl_hi = shimmer > 0.2;
                            }
                        }
                    }
                    if refl_k > 0.05 {
                        let rc = if refl_hi { pal.fol_mid } else { pal.fol_sh };
                        col = mix(col, rc, clamp01(refl_k * lerp(0.42, 0.30, d.night)));
                    }

                    // Smooth warm reflection column below the stone toro lantern
                    if show_lantern {
                        let d_lan = (xf - lan_x + shimmer * 0.35).abs();
                        if d_lan < 2.2 {
                            let lk = (1.0 - d_lan / 2.2)
                                * (1.0 - row_f * 0.55)
                                * (0.28 + d.night * 0.55 + d.wait * 0.18);
                            col = mix(col, pal.lamp, clamp01(lk));
                        }
                    }
                    // Smooth warm reflection column below the swinging branch paper lantern
                    if let Some(cx) = chochin_x {
                        let d_ch = (xf - cx + shimmer * 0.40).abs();
                        if d_ch < 1.9 {
                            let ck =
                                (1.0 - d_ch / 1.9) * (1.0 - row_f * 0.52) * (0.24 + d.night * 0.52);
                            col = mix(col, pal.chochin, clamp01(ck));
                        }
                    }
                    // Subtle surface sky sheen lines
                    let sky_sheen =
                        ((xf * 0.14 - self.cloud_t * 0.08 + yf * 2.1).sin() * 0.5 + 0.5).powf(4.0);
                    col = mix(col, pal.sky_bot, sky_sheen * 0.14 * (1.0 - d.night * 0.5));
                }
                p.set(xf, yf, col, false);
            }
        }

        // Expanding gentle concentric elliptical pond ripples where fallen petals touch down
        if self.k_blue < 0.50 && pond_h >= 2.0 {
            let water_top = if pond_h >= 2.5 { pond_y + 1.0 } else { pond_y };
            let water_h = (h - water_top).max(1.0);
            for rp in &self.ripples {
                let cx = rp.nx * w;
                let cy = water_top + rp.ny * water_h;
                let r = lerp(0.5, rp.max_r, rp.age);
                let fade = (1.0 - rp.age).powf(1.3);
                let steps = (r * TAU * 1.4).ceil().max(10.0) as usize;
                let rim_col = mix(pal.pond_top, pal.petal_hi, clamp01(fade * 0.65));
                for s_i in 0..steps {
                    let ang = s_i as f64 / steps as f64 * TAU;
                    let dx = cx + ang.cos() * r;
                    let dy = (cy + ang.sin() * r * 0.36) * 2.0;
                    if dy >= water_top * 2.0 && dy < p.dh as f64 {
                        safe_dot(p, dx, dy, rim_col);
                    }
                }
            }
        }

        // 10. Carved moss-speckled stone toro garden lantern beside pot
        if show_lantern {
            let lan_base = pond_y - 0.5;
            let cap_y = (lan_flame_y - 1.0).max(0.0);
            let glow_k = clamp01(0.24 + d.night * 0.74 + d.wait * 0.25)
                * (0.87 + 0.13 * (d.t * 0.10 + self.seed).sin());
            if d.night > 0.08 || d.wait > 0.15 {
                soft_orb(
                    p,
                    lan_x,
                    lan_flame_y,
                    3.6 + d.night * 3.8,
                    pal.lamp,
                    glow_k * 0.38,
                    true,
                );
            }
            // Wide sculpted pedestal
            p.set(lan_x - 1.0, lan_base, pal.stone, true);
            p.set(lan_x, lan_base, pal.stone_hi, true);
            p.set(lan_x + 1.0, lan_base, pal.stone, true);
            let fy_i = lan_flame_y.ceil().max(0.0) as usize;
            let py_i = pond_yi.min(p.h);
            for yy in fy_i..py_i {
                p.set(lan_x, yy as f64, pal.stone, true);
            }
            // Flared roof cap with moss speckle or crisp winter snow pillow
            let cap_top = if self.k_blue > 0.25 {
                mix(pal.stone_hi, pal.snow_hi, self.k_blue * 0.88)
            } else {
                pal.stone_hi
            };
            let cap_side = if self.k_blue > 0.35 {
                mix(pal.stone, pal.snow_sh, self.k_blue * 0.72)
            } else {
                mix(pal.stone, pal.moss_hi, 0.28)
            };
            p.set(lan_x - 1.2, cap_y, cap_side, true);
            p.set(lan_x, cap_y, cap_top, true);
            p.set(lan_x + 1.2, cap_y, cap_side, true);
            if lan_h >= 3.8 {
                p.set(lan_x, (cap_y - 0.9).max(0.0), cap_top, true);
            }
            // Warm flickering firebox flame
            p.lamp(lan_x, lan_flame_y, mix(0xd99b3c, pal.lamp, glow_k));
        }

        // 11. Sculpted gnarled S-curved bark trunk + sub-branches + exposed nebari roots
        for pair in tree.trunk.windows(2) {
            let a = pair[0];
            let b = pair[1];
            Self::draw_branch(p, (a.0, a.1), (b.0, b.1), a.2, &pal);
        }
        for tuft in &tree.tufts {
            if let Some(best) = tree.trunk.iter().min_by(|a, b| {
                let da = (a.0 - tuft.cx).powi(2) + ((a.1 - tuft.cy) * 2.0).powi(2);
                let db = (b.0 - tuft.cx).powi(2) + ((b.1 - tuft.cy) * 2.0).powi(2);
                da.total_cmp(&db)
            }) {
                Self::draw_branch(
                    p,
                    (best.0, best.1),
                    (tuft.cx, tuft.cy + tuft.ry * 0.22),
                    (best.2 * 0.74).max(0.48),
                    &pal,
                );
            }
        }

        // 12. Two-tone velvety emerald moss mound + exposed surface roots gripping it
        let moss_rx = (tree.pot_w * 0.46).max(2.0);
        let mx0 = (tree.pot_cx - moss_rx).floor().max(0.0) as usize;
        let mx1 = ((tree.pot_cx + moss_rx).ceil() as usize).min(p.w);
        for x in mx0..mx1 {
            let u = ((x as f64 + 0.5 - tree.pot_cx) / moss_rx).abs();
            if u <= 1.0 {
                let lift = (1.0 - u * u) * if d.tall { 1.4 } else { 0.95 };
                let my = (pot_top - lift).floor().max(0.0);
                let mut mc = if u < 0.55 { pal.moss_hi } else { pal.moss_lo };
                if self.k_blue > 0.22 {
                    mc = mix(mc, pal.snow_hi, self.k_blue * (0.45 + 0.40 * (1.0 - u)));
                }
                p.set(x as f64, my, mc, true);
            }
        }
        if tree.pot_w >= 8.0 {
            let root_spread = (tree.pot_w * 0.22).clamp(1.4, 4.0);
            p.set(
                tree.pot_cx - root_spread * 0.65,
                pot_top - 0.3,
                pal.bark_hi,
                true,
            );
            p.set(tree.pot_cx - root_spread, pot_top, pal.bark, true);
            p.set(
                tree.pot_cx + root_spread * 0.65,
                pot_top - 0.3,
                pal.bark,
                true,
            );
            p.set(tree.pot_cx + root_spread, pot_top, pal.bark, true);
        }

        // 13. Glazed ceramic pot with raised rim, matching accent stripe & recessed wooden feet
        let pl_i = pot_l.floor().max(0.0) as usize;
        let pr_i = (pot_r.ceil() as usize).min(p.w);
        let pt_i = pot_top.floor().max(0.0) as usize;
        let pb_i = pond_yi.min(p.h);
        let pot_rows = pb_i.saturating_sub(pt_i);
        let stripe_y = pt_i + (pot_rows / 2).min(pot_rows.saturating_sub(1));
        for y in pt_i..pb_i {
            let is_bottom = y + 1 == pb_i && pot_rows >= 3 && tree.pot_w >= 9.0;
            let taper = if y + 1 == pb_i && tree.pot_w >= 8.0 {
                1
            } else {
                0
            };
            let x_start = pl_i + taper;
            let x_end = pr_i.saturating_sub(taper);
            for x in x_start..x_end {
                if is_bottom {
                    // Recessed wooden corner feet flanking a shadowed underside gap
                    let left_foot = x <= x_start + 1;
                    let right_foot = x + 2 >= x_end;
                    if left_foot || right_foot {
                        p.set(x as f64, y as f64, pal.bark, true);
                    } else {
                        blend_px(p, x as f64, y as f64, 0x070a12, 0.52, false);
                    }
                    continue;
                }
                let is_right = x + 1 >= x_end || x as f64 > tree.pot_cx + tree.pot_w * 0.22;
                let mut col = if y == stripe_y && pot_rows >= 2 {
                    if is_right {
                        mix(pal.pot_stripe, pal.pot_sh, 0.34)
                    } else {
                        pal.pot_stripe
                    }
                } else if y == pt_i {
                    pal.pot_hi
                } else if is_right {
                    pal.pot_sh
                } else {
                    pal.pot
                };
                if y == pt_i && self.k_blue > 0.28 {
                    col = mix(col, pal.snow_hi, self.k_blue * 0.68);
                }
                p.set(x as f64, y as f64, col, true);
            }
        }
        // Subtle pot lip overhang & contact shadow on the stone rim
        if tree.pot_w >= 10.0 && pt_i < p.h {
            if pl_i > 0 {
                p.set((pl_i - 1) as f64, pt_i as f64, pal.pot_hi, true);
            }
            if pr_i < p.w {
                p.set(pr_i as f64, pt_i as f64, pal.pot_sh, true);
            }
        }
        for x in pl_i..pr_i {
            blend_px(p, x as f64, pond_y, 0x080c14, 0.30, false);
        }

        // 14. Swinging glowing paper chochin lantern(s) hanging beneath outstretched branches
        if let Some(a) = tree.hang_a {
            self.draw_chochin(p, a, cord_len, &pal, d);
        }
        if let Some(b) = tree.hang_b {
            self.draw_chochin(p, b, cord_len * 0.92, &pal, d);
        }

        // 15. Multi-tuft cloud-pruned niwaki foliage pads (tighter quiet buds -> lush bloom!)
        let bloom_k = self.bloom;
        for (ti, tuft) in tree.tufts.iter().enumerate() {
            let rx = tuft.rx * lerp(0.92, 1.12, bloom_k);
            let ry = tuft.ry * lerp(0.90, 1.10, bloom_k);
            let x0 = (tuft.cx - rx - 1.0).floor().max(0.0) as usize;
            let x1 = ((tuft.cx + rx + 1.0).ceil() as usize).min(p.w);
            let y0 = (tuft.cy - ry - 1.0).floor().max(0.0) as usize;
            let y1 = ((tuft.cy + ry + 1.0).ceil() as usize).min(p.h);
            for y in y0..y1 {
                let ny = (y as f64 + 0.5 - tuft.cy) / ry.max(0.45);
                for x in x0..x1 {
                    let nx = (x as f64 + 0.5 - tuft.cx) / rx.max(0.45);
                    let lobe = 0.16 * (nx * 4.4 + tuft.salt + self.seed).sin();
                    // Cloud-pruned flat-ish underside with plump scalloped upper dome
                    let adj_y = if ny > 0.0 {
                        ny * 1.18
                    } else {
                        ny - lobe * 0.42
                    };
                    if nx * nx + adj_y * adj_y <= 1.0 {
                        let tex =
                            hash1(x as f64 * 23.0 + y as f64 * 41.0 + ti as f64 * 11.0 + self.seed);
                        let shade = ny * 0.72 + nx * 0.18 + (tex - 0.5) * 0.30;
                        let mut col = if shade < -0.22 - (1.0 - bloom_k) * 0.15 {
                            pal.fol_hi
                        } else if shade < 0.26 {
                            pal.fol_mid
                        } else {
                            pal.fol_sh
                        };
                        // Quiet green bud flecks at idle (fade away as peak blossoms explode!)
                        if bloom_k < 0.55 && tex < (1.0 - bloom_k * 1.7) * 0.24 && ny > -0.2 {
                            col = mix(col, pal.bud_leaf, (1.0 - bloom_k * 1.6).clamp(0.0, 0.72));
                        }
                        // Sunlit blooming blossom highlights pop at active levels
                        if bloom_k > 0.12 && tex > 0.78 - bloom_k * 0.28 && ny < 0.30 {
                            col = mix(col, pal.petal_hi, bloom_k * 0.78);
                        }
                        // Crisp pure-white winter snow pillows resting on every canopy pad in Blue
                        if self.k_blue > 0.10 && ny < -0.08 + self.k_blue * 0.26 {
                            let pillow = smoothstep(0.24, -0.58, ny);
                            let sc = if ny < -0.40 { pal.snow_hi } else { pal.snow_sh };
                            col = mix(col, sc, clamp01(self.k_blue * (0.48 + pillow * 0.52)));
                        }
                        // Subtle moonlit crown rim at night
                        if d.night > 0.22 && ny < -0.45 {
                            col = mix(col, 0xecf2ff, d.night * 0.30);
                        }
                        p.set(x as f64, y as f64, col, true);
                    }
                }
            }
        }

        // Clear any night stars / far dots sitting under sharp solid foreground geometry!
        clear_dots_on_keep(p);

        // 16. Companion perched Japanese songbirds (`Crew`)
        for m in &self.crew.mates {
            if tree.tufts.is_empty() {
                break;
            }
            let tuft = tree.tufts[m.slot % tree.tufts.len()];
            let side = if m.slot % 2 == 0 { -0.42 } else { 0.40 };
            let perch_x = tuft.cx + tuft.rx * side;
            let perch_y = (tuft.cy - tuft.ry * 0.88).max(0.8);
            let is_rest = resting(Some(m)) || rest;
            let (bx, by, in_flight) = if finished(Some(m)) {
                let rise = (1.0 - m.here) * (h * 0.72).max(4.5);
                let glide = (1.0 - m.here) * 7.5 * side.signum();
                (perch_x + glide, perch_y - rise, true)
            } else if !is_rest && m.here > 0.92 && m.busy > 0.45 && pond_y >= 8.0 {
                // Cheerful occasional short parabolic flutter arc above the canopy when busy
                let cyc = (d.t * 0.018 + m.seed * 5.0).fract();
                if cyc < 0.32 {
                    let af = cyc / 0.32;
                    let arc_x = perch_x + (af - 0.5) * 6.0 * -side.signum();
                    let arc_y = (perch_y - (af * PI).sin() * 2.8).max(0.6);
                    (arc_x, arc_y, true)
                } else {
                    let hop = if (d.t * 0.22 + m.seed * TAU).sin() > 0.72 {
                        -0.55
                    } else {
                        0.0
                    };
                    (perch_x, perch_y + hop, false)
                }
            } else {
                let entry_x = if side < 0.0 { -2.0 } else { w + 2.0 };
                let entry_y = (perch_y - 2.6).max(0.4);
                (
                    lerp(entry_x, perch_x, m.here),
                    lerp(entry_y, perch_y, m.here),
                    m.here < 0.96,
                )
            };
            if bx < 0.0 || bx >= w || by < 0.0 || by >= h {
                continue;
            }
            let bc_raw = companion_color(m.slot, m.seed);
            let bc = mix(bc_raw, mix(bc_raw, 0x101624, 0.32), d.night);
            let belly = mix(bc, 0xfff8ea, 0.42);
            let wing = mix(bc, 0x0a0d14, 0.28);
            // Crisp quadrant songbird silhouette (tucked round at rest, body+tail when wide)
            p.set(bx, by, bc, true);
            clear_dot_at_px(p, bx, by);
            if w >= 28.0 {
                p.set(bx - side.signum(), by, wing, true);
                clear_dot_at_px(p, bx - side.signum(), by);
                if h >= 12.0 && !is_rest {
                    p.set(bx + side.signum() * 0.6, by - 0.4, belly, true);
                    clear_dot_at_px(p, bx + side.signum() * 0.6, by - 0.4);
                }
            }
            // Delicate sky-only wingbeat pip when airborne
            if in_flight {
                let flap = if (d.t * 0.36 + m.seed * 9.0).sin() > 0.0 {
                    -2.0
                } else {
                    -1.0
                };
                safe_dot(p, bx, by * 2.0 + flap, mix(bc, 0xffffff, 0.55));
            }
            if m.waiting && beckon(m, d.t) {
                // Crisp golden musical-note pip (`p.lamp`)
                let ny = (by - 1.2).max(0.0);
                p.lamp(bx + side.signum() * 0.5, ny, 0xffe066);
                clear_dot_at_px(p, bx + side.signum() * 0.5, ny);
                safe_dot(
                    p,
                    bx + side.signum() * 0.5 + 1.0,
                    (ny * 2.0 - 2.0).max(0.0),
                    0xffe066,
                );
            }
            if failed(Some(m)) {
                let lift = (1.0 - m.here) * 4.5;
                safe_dot(p, bx, (by * 2.0 - 2.0 - lift).max(0.0), 0x8b8e94);
                safe_dot(p, bx + 1.0, (by * 2.0 - 3.0 - lift).max(0.0), 0x62666c);
            }
        }

        // 17. Foreground sweeping edge-to-edge sinusoidal blossom ribbons (or snow / autumn leaves)
        for pt in &self.petals {
            if pt.far {
                continue;
            }
            let px = pt.x * p.dw as f64;
            let py = pt.y * (pond_y * 2.05);
            let col = if self.k_blue > 0.50 {
                if pt.bright {
                    pal.snow_hi
                } else {
                    pal.snow_sh
                }
            } else if self.k_smoke > 0.45 {
                if pt.bright {
                    mix(pal.autumn_leaf, 0xe0c498, 0.35)
                } else {
                    pal.autumn_leaf
                }
            } else if pt.bright {
                pal.petal_hi
            } else {
                pal.petal
            };
            safe_dot(p, px, py, col);
        }

        // 18. Enchanting night firefly swarm (12–28 across the entire garden on standard+ sizes)
        if d.night > 0.20 && self.k_smoke < 0.72 && self.k_blue < 0.55 {
            let area = d.columns * d.rows;
            let count = if area <= 24 {
                3
            } else if area <= 64 {
                7
            } else {
                (area / 16).clamp(12, 28)
            };
            let dw_f = p.dw.max(1) as f64;
            let max_dy = (pond_y * 2.0 + pond_h * 0.6)
                .min(p.dh as f64 - 1.0)
                .max(1.0);
            for i in 0..count {
                let fi = i as f64;
                let fx = (hash1(fi * 43.1 + self.seed) * dw_f
                    + (d.t * (0.018 + hash1(fi * 19.0) * 0.016) + fi * 2.3).sin() * 6.5)
                    .rem_euclid(dw_f);
                let fy = (hash1(fi * 71.7 + self.seed) * max_dy
                    + (d.t * 0.024 + fi * 4.1).cos() * 2.8)
                    .clamp(1.0, max_dy);
                let blink = 0.5 + 0.5 * (d.t * (0.055 + (i % 4) as f64 * 0.018) + fi * 3.7).sin();
                if blink > 0.36 {
                    let vis = smoothstep(0.36, 0.95, blink)
                        * d.night
                        * (1.0 - self.k_smoke * 0.72)
                        * (1.0 - self.k_blue * 0.6);
                    let col = mix(pal.sky_bot, pal.firefly, clamp01(vis * 1.15));
                    if blink > 0.78
                        && i % 3 == 0
                        && !cell_has_keep(p, (fx as usize) >> 1, (fy as usize) >> 2)
                    {
                        add_px(p, fx, fy * 0.5, pal.firefly, vis * 0.28);
                    }
                    safe_dot(p, fx, fy, col);
                }
            }
        }

        // 19. Misty autumn temple incense curling smoothly upward under Smoke tint
        if self.k_smoke > 0.04 {
            let plumes = if w >= 90.0 { 5 } else { 3 };
            for p_idx in 0..plumes {
                let fp = p_idx as f64;
                let base_x = w * (0.18 + (fp + 0.3) / plumes as f64 * 0.64);
                let rw = (w * 0.08).clamp(2.2, 8.0);
                for y in 0..pond_yi {
                    let fy = y as f64;
                    let rise = 1.0 - fy / sky_denom;
                    let curl =
                        (fy * 0.22 + self.smoke_t * 1.1 + fp * 2.1).sin() * (1.2 + rise * 2.6);
                    let cx = base_x + curl;
                    let x0 = (cx - rw).floor().max(0.0) as usize;
                    let x1 = ((cx + rw).ceil() as usize).min(p.w);
                    for x in x0..x1 {
                        let dist = ((x as f64 - cx) / rw).abs();
                        if dist < 1.0 {
                            let a = self.k_smoke
                                * (1.0 - dist * dist)
                                * (0.12 + 0.16 * (1.0 - rise * 0.55));
                            blend_px(p, x as f64, fy, pal.mist, a, false);
                        }
                    }
                }
            }
        }
    }
}

impl Scene for Bonsai {
    fn dials(&mut self) -> &mut Dials {
        &mut self.ps.dials
    }

    fn ensure(&mut self, columns: usize, rows: usize) {
        self.ps.ensure(columns, rows);
    }

    fn step(&mut self) {
        let d = self.ps.step();
        if d.columns == 0 || d.rows == 0 {
            return;
        }
        let work = work_factor(&self.ps.dials, d.level);
        self.crew
            .update(&self.ps.dials.agents, self.ps.dials.coverage_boost);
        self.k_smoke = ease_tint(self.k_smoke, d.tint == Tint::Smoke);
        self.k_blue = ease_tint(self.k_blue, d.tint == Tint::Blue);

        let rest = self.ps.dials.at_rest();
        self.wind_t += if rest { 0.024 } else { 0.044 + work * 0.115 };
        self.cloud_t += if rest { 0.015 } else { 0.026 + work * 0.068 };
        let gust_goal = if rest {
            0.0
        } else {
            work * (0.48
                + 0.34 * (self.wind_t * 0.38 + self.seed).sin()
                + 0.18 * (self.wind_t * 0.82 + self.seed * 1.7).cos())
        };
        self.gust = approach(self.gust, gust_goal, 0.045);

        // Smooth spring-pendulum physics for the swinging branch paper chochin lantern
        let pend_target = if rest {
            (self.wind_t * 0.55).sin() * 0.08
        } else {
            (self.gust * 0.52 + (self.wind_t * 0.95).sin() * (0.10 + work * 0.22))
                .clamp(-0.78, 0.78)
        };
        let accel = (pend_target - self.pendulum) * 0.065;
        self.pend_vel = (self.pend_vel + accel) * 0.88;
        self.pendulum = (self.pendulum + self.pend_vel).clamp(-0.85, 0.85);

        self.bloom = approach(
            self.bloom,
            if rest { 0.0 } else { 0.28 + work * 0.72 },
            0.04,
        );
        self.smoke_t += if rest { 0.012 } else { 0.024 + work * 0.036 };

        // Spawn edge-to-edge sinusoidal curling blossom ribbons (quiet stray petal at idle!)
        let is_snow = self.k_blue > 0.50;
        let is_smoke = self.k_smoke > 0.45;
        let (cap, spawn_p, attempts) = if rest {
            if is_snow {
                (16usize, 0.16, 1usize)
            } else if is_smoke {
                (10usize, 0.09, 1usize)
            } else {
                // Tranquil calm idle garden: at most 1 rare fluttering stray petal!
                (2usize, 0.008, 1usize)
            }
        } else {
            let c = (16.0 + work * 32.0).round() as usize;
            let p = 0.18 + work * 0.62;
            let a = if work > 0.65 {
                3
            } else if work > 0.28 {
                2
            } else {
                1
            };
            (c, p, a)
        };
        for _ in 0..attempts {
            if self.petals.len() < cap && self.rng.f() < spawn_p {
                let from_sky_snow = is_snow && self.rng.f() < 0.75;
                let from_left = !from_sky_snow && !rest && self.rng.f() < 0.46;
                let sx = if from_sky_snow {
                    self.rng.f()
                } else if from_left {
                    -0.02
                } else {
                    (0.22 + self.rng.f() * 0.56).clamp(0.05, 0.94)
                };
                let sy = if from_sky_snow {
                    0.01
                } else if from_left {
                    0.08 + self.rng.f() * 0.70
                } else {
                    0.12 + self.rng.f() * 0.44
                };
                let far = self.rng.f() < 0.36;
                let depth_s = if far { 0.62 } else { 1.0 };
                let vx = if from_sky_snow {
                    (0.0018 + work * 0.0065) * depth_s
                } else if rest {
                    (0.0014 + self.rng.f() * 0.0016) * depth_s
                } else {
                    (0.0045 + work * 0.015 + self.rng.f() * 0.005) * depth_s
                };
                let vy = if from_sky_snow {
                    (0.0042 + self.rng.f() * 0.0045) * depth_s
                } else if rest {
                    0.0028 + self.rng.f() * 0.0022
                } else {
                    (0.0032 + self.rng.f() * 0.0052 + self.k_smoke * 0.003) * depth_s
                };
                // Group simultaneous spawns along a gentle shared wind ribbon phase
                let ribbon_base = (self.wind_t * 0.7 + sy * 4.0) % TAU;
                self.petals.push(Petal {
                    x: sx,
                    y: sy,
                    vx,
                    vy,
                    phase: ribbon_base + (self.rng.f() - 0.5) * 1.4,
                    amp: (0.0018 + work * 0.0048) * depth_s,
                    bright: self.rng.f() > 0.44,
                    far,
                    life: 1.0,
                });
            }
        }

        let sway_rate = if rest { 0.045 } else { 0.068 + work * 0.095 };
        let mut landed: Vec<f64> = Vec::new();
        for pt in &mut self.petals {
            pt.phase += sway_rate;
            let eddy = pt.phase.sin() * pt.amp + (pt.phase * 0.52).cos() * pt.amp * 0.45;
            pt.x += pt.vx * (1.0 + self.gust * 0.45);
            pt.y += pt.vy + eddy;
            pt.life -= if rest && !is_snow && !is_smoke {
                0.008
            } else {
                0.0045 + work * 0.0025
            };
            if pt.y >= 0.97 && pt.x >= 0.04 && pt.x <= 0.96 && !is_snow {
                landed.push(pt.x);
                pt.life = 0.0;
            } else if pt.x > 1.03 && !rest && work > 0.35 {
                pt.x -= 1.06;
                pt.life -= 0.20;
            }
        }
        self.petals
            .retain(|pt| pt.life > 0.0 && pt.x >= -0.05 && pt.x <= 1.05 && pt.y <= 1.01);

        // Spawn gentle expanding pond ripples where petals touch the water
        for nx in landed {
            if self.ripples.len() < 10 && self.k_blue < 0.5 {
                self.ripples.push(PondRipple {
                    nx,
                    ny: 0.25 + self.rng.f() * 0.58,
                    age: 0.0,
                    max_r: 2.2 + self.rng.f() * 2.4,
                });
            }
        }
        // Periodic single meditative water ripple at calm idle
        if rest && self.k_blue < 0.5 && self.ripples.is_empty() && self.rng.f() < 0.012 {
            self.ripples.push(PondRipple {
                nx: 0.26 + self.rng.f() * 0.48,
                ny: 0.45,
                age: 0.0,
                max_r: 2.8,
            });
        }
        for rp in &mut self.ripples {
            rp.age += if rest { 0.012 } else { 0.018 + work * 0.012 };
        }
        self.ripples.retain(|rp| rp.age < 1.0);
    }

    fn grid(&mut self) -> &Cells {
        let d = self.ps.frame_dials();
        if d.level < 0.05 && self.ps.dials.strength <= 0.0 {
            return self.ps.blank();
        }
        let mut p = self.ps.begin_paint();
        self.render(&mut p, &d);
        self.ps.finish_grid(p)
    }
}
