//! Volcano: living tropical island stratovolcano caldera transforming from a
//! serene sunlit turquoise-lagoon paradise at idle (1) through golden-amber
//! activity with pulsing lava dome, branching flowing magma rivers, and rolling
//! coastal steam clouds (2-6) into a full Pacific caldera eruption at peak
//! (7-10) with a crimson-amber dusk sky, towering convective ash mushroom cloud
//! pulsing smoothly from underneath (no harsh strobe flashes), fire-fountain
//! jets, parabolic lava bombs splashing into the ocean with steam bursts and
//! fiery ripple rings, waving coconut palms, companion research boats, and
//! flank fumarole vents. `Blue` reveals a Kawah Ijen electric-blue sulfur
//! eruption.

use std::f64::consts::TAU;

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, finished, resting, Crew};
use crate::flow::night::{moon_pixel, NIGHT_HORIZON, NIGHT_ZENITH};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, clamp01, hash1, mix, noise1, smoothstep};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, blend_px, companion_color, custom_def, draw_night_sky,
    ease_tint, hero_tint, lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("volcano", 32.0, |seed| Box::new(Volcano::new(seed)));

#[derive(Clone, Debug)]
struct Bomb {
    /// Horizontal offset from crater in `base_hw` units (`|dx| > 1.0` reaches open sea!).
    dx: f64,
    /// Vertical offset from `peak_y` in `cone_h` units (`1.0` = `sea_y`).
    dy: f64,
    vx: f64,
    vy: f64,
    life: f64,
}

#[derive(Clone, Debug)]
struct SeaSplash {
    /// Horizontal offset from crater center in `base_hw` units.
    dx: f64,
    life: f64,
    max_life: f64,
}

#[derive(Clone, Debug)]
struct Ember {
    dx: f64,
    dy: f64,
    vx: f64,
    vy: f64,
    life: f64,
    steam: bool,
}

#[derive(Debug)]
struct Volcano {
    ps: PixelScene,
    seed: f64,
    rng: Rng,
    crew: Crew,
    phase: f64,
    wave_phase: f64,
    cloud_scroll: f64,
    ash_scroll: f64,
    lava_flow: f64,
    plume_k: f64,
    k_smoke: f64,
    k_blue: f64,
    bombs: Vec<Bomb>,
    splashes: Vec<SeaSplash>,
    embers: Vec<Ember>,
}

struct Pal {
    sky_top: u32,
    sky_bot: u32,
    sun_core: u32,
    sun_glow: u32,
    cloud_top: u32,
    cloud_shade: u32,
    cloud_rim: u32,
    islet: u32,
    sea: [u32; 3],
    sea_deep: u32,
    sea_lip: u32,
    foam: u32,
    rock_hi: u32,
    rock: u32,
    rock_dark: u32,
    jungle_hi: u32,
    jungle: u32,
    jungle_dark: u32,
    beach: u32,
    palm_trunk: u32,
    palm_frond: u32,
    lava_cool: u32,
    lava_mid: u32,
    lava_hot: u32,
    lava_core: u32,
    ash_dark: u32,
    ash_mid: u32,
    ash_light: u32,
    steam_top: u32,
    steam_shade: u32,
    ember_lamp: u32,
    hull: u32,
    hull_shade: u32,
    smoke_veil: u32,
}

const CLOUDS: [(f64, f64, f64, f64, f64); 6] = [
    (6.0, 0.24, 5.2, 1.45, 0.55),
    (22.0, 0.42, 4.0, 1.15, 0.42),
    (38.0, 0.20, 6.0, 1.60, 0.80),
    (54.0, 0.36, 4.6, 1.30, 0.68),
    (70.0, 0.28, 5.4, 1.40, 0.92),
    (82.0, 0.46, 3.8, 1.10, 0.58),
];
const CLOUD_PERIOD: f64 = 94.0;

#[inline]
fn cell_is_solid(p: &Painter, cx: usize, cy: usize) -> bool {
    let cols = p.w >> 1;
    let rows = p.h >> 1;
    if cx >= cols || cy >= rows {
        return true;
    }
    let cell = cy * cols + cx;
    if p.lamps[cell] >= 0 {
        return true;
    }
    let k0 = (cy * 2) * p.w + cx * 2;
    p.keep[k0] != 0 || p.keep[k0 + 1] != 0 || p.keep[k0 + p.w] != 0 || p.keep[k0 + p.w + 1] != 0
}

#[inline]
fn safe_dot(p: &mut Painter, dx: f64, dy: f64, color: u32) {
    if !dx.is_finite() || !dy.is_finite() || dx < 0.0 || dy < 0.0 {
        return;
    }
    if dx >= p.dw as f64 || dy >= p.dh as f64 {
        return;
    }
    let ix = dx as usize;
    let iy = dy as usize;
    if cell_is_solid(p, ix >> 1, iy >> 2) {
        return;
    }
    p.dot(dx, dy, color);
}

#[inline]
fn clear_dot_px(p: &mut Painter, px: usize, py: usize) {
    let cols = p.w >> 1;
    if cols == 0 || px >= p.w || py >= p.h {
        return;
    }
    p.dots[(py >> 1) * cols + (px >> 1)] = 0;
}

fn clear_dots_on_solid(p: &mut Painter) {
    let cols = p.w >> 1;
    let rows = p.h >> 1;
    for r in 0..rows {
        for c in 0..cols {
            let cell = r * cols + c;
            if p.dots[cell] != 0 && cell_is_solid(p, c, r) {
                p.dots[cell] = 0;
            }
        }
    }
}

/// Crisp puffy flat-bottomed 3-dome cumulus cloud with optional warm volcanic underside rim glow.
#[allow(clippy::too_many_arguments)]
fn draw_cumulus(
    p: &mut Painter,
    cx: f64,
    cy: f64,
    rx: f64,
    ry: f64,
    limit_y: usize,
    top_col: u32,
    shade_col: u32,
    rim_col: u32,
    rim_k: f64,
    alpha: f64,
) {
    if alpha <= 0.02 || rx < 0.8 || ry < 0.45 {
        return;
    }
    let y_bot = cy + ry * 0.44;
    let x0 = (cx - rx * 1.12).floor().max(0.0) as usize;
    let x1 = ((cx + rx * 1.12).ceil() as usize).min(p.w);
    let y0 = (cy - ry * 1.12).floor().max(0.0) as usize;
    let y1 = ((y_bot + 0.6).ceil() as usize).min(limit_y.min(p.h));
    let domes = [
        (cx - rx * 0.46, cy + ry * 0.14, rx * 0.56, ry * 0.72),
        (cx, cy - ry * 0.08, rx * 0.66, ry * 0.98),
        (cx + rx * 0.48, cy + ry * 0.15, rx * 0.53, ry * 0.68),
    ];
    for y in y0..y1 {
        let yf = y as f64 + 0.5;
        if yf > y_bot + 0.25 {
            continue;
        }
        let bot_fade = clamp01((y_bot + 0.25 - yf) * 2.4);
        let shade_k = smoothstep(cy - ry * 0.02, cy + ry * 0.30, yf);
        let mut col = mix(top_col, shade_col, shade_k);
        if rim_k > 0.01 && yf > cy + ry * 0.10 {
            let rk = smoothstep(cy + ry * 0.10, y_bot, yf) * rim_k;
            col = mix(col, rim_col, rk);
        }
        for x in x0..x1 {
            let xf = x as f64 + 0.5;
            let mut best = 2.0_f64;
            for &(dcx, dcy, drx, dry) in &domes {
                let dx = (xf - dcx) / drx;
                let dy = (yf - dcy) / dry;
                let r2 = dx * dx + dy * dy;
                if r2 < best {
                    best = r2;
                }
            }
            if best < 1.0 {
                let cov = clamp01((1.0 - best) * 2.8) * bot_fade;
                let a = cov * alpha;
                if a > 0.03 {
                    blend_px(p, x as f64, y as f64, col, a, false);
                    if a > 0.38 {
                        clear_dot_px(p, x, y);
                    }
                }
            }
        }
    }
}

/// Crisp waving silhouette coconut palm tree painted in solid `QUAD` pixels (`keep: true`).
#[allow(clippy::too_many_arguments)]
fn draw_palm(
    p: &mut Painter,
    base_x: f64,
    base_y: f64,
    height: usize,
    lean: f64,
    sway: f64,
    trunk_col: u32,
    frond_col: u32,
) {
    if height < 2 || base_y < 1.0 {
        return;
    }
    let mut top_x = base_x;
    let mut top_y = base_y;
    for step in 0..height {
        let f = step as f64 / (height.max(1) as f64);
        let curve = (lean + sway * 0.45) * f * f * (height as f64 * 0.42);
        top_x = (base_x + curve).round();
        top_y = base_y - step as f64;
        if top_y >= 0.0 {
            p.set(top_x, top_y, trunk_col, true);
        }
    }
    // Arched swaying crown fronds around `(top_x, top_y)`
    let frond_shift = (sway * 0.65).round();
    let crown_y = (top_y - 1.0).max(0.0);
    p.set(top_x, top_y, frond_col, true);
    p.set(top_x - 1.0, crown_y, frond_col, true);
    p.set(top_x, crown_y, frond_col, true);
    p.set(top_x + 1.0, crown_y, frond_col, true);
    p.set(
        top_x - 2.0,
        top_y + (if sway > 0.25 { 1.0 } else { 0.0 }),
        frond_col,
        true,
    );
    p.set(
        top_x + 2.0,
        top_y + (if sway < -0.25 { 1.0 } else { 0.0 }),
        frond_col,
        true,
    );
    if height >= 4 {
        let tip_y = (crown_y - 1.0).max(0.0);
        p.set(top_x + frond_shift, tip_y, frond_col, true);
        p.set(top_x - 3.0, top_y + 1.0, frond_col, true);
        p.set(top_x + 3.0, top_y + 1.0, frond_col, true);
    }
}

impl Volcano {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 53.0 + 7.0),
            crew: Crew::new(4, 28.0, 36.0),
            phase: seed * 1.9,
            wave_phase: seed * 1.3,
            cloud_scroll: seed * 15.0,
            ash_scroll: seed * 7.0,
            lava_flow: f64::NAN,
            plume_k: f64::NAN,
            k_smoke: 0.0,
            k_blue: 0.0,
            bombs: Vec::new(),
            splashes: Vec::new(),
            embers: Vec::new(),
        }
    }

    fn palette(&self, d: &PixelDials, work: f64) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let sky_hue = hue.map(|h| shift_hue(h, -18.0));
        let sea_hue = hue.map(|h| shift_hue(h, 24.0));
        let hot_hue = hue.map(|h| shift_hue(h, 16.0));
        let leaf_hue = hue.map(|h| shift_hue(h, 52.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;

        // 3-act sky mood: serene turquoise paradise (1) -> golden amber (2-6) -> crimson volcanic dusk (7-10)
        let warm_k = smoothstep(0.0, 0.50, work);
        let erup_k = smoothstep(0.46, 1.0, work);

        let day_top_raw = mix(mix(0x1b8ad6, 0x2c6ca6, warm_k), 0x3b1a28, erup_k * 0.88);
        let day_bot_raw = mix(mix(0xb4eef8, 0xf6be7a, warm_k), 0xd44f26, erup_k * 0.86);
        let dusk_hue = hue.map(|h| shift_hue(h, lerp(-18.0, 0.0, erup_k)));
        let day_top = wash_tint(day_top_raw, dusk_hue, 0.56, 0.12);
        let day_bot = wash_tint(day_bot_raw, dusk_hue, 0.58, 0.13);

        let night_top = wash_tint(NIGHT_ZENITH, sky_hue, 0.44, 0.05);
        let night_bot_calm = wash_tint(mix(NIGHT_HORIZON, 0x0e1a2e, 0.52), sky_hue, 0.48, 0.07);
        let night_erup_glow = mix(hero_tint(0x722014, hue, 0.18), 0x0f3268, b);
        let night_bot = mix(night_bot_calm, night_erup_glow, erup_k * 0.55);

        let sky_top = mix(day_top, night_top, n);
        let sky_bot = mix(day_bot, night_bot, n);

        let sun_core = mix(0xfff7da, 0xffd084, warm_k);
        let sun_glow = mix(0xffe4a8, 0xff9452, warm_k);

        // Magma hero — shifts smoothly around OKLCH with accent, or Kawah Ijen electric-blue sulfur on Blue!
        let lava_mid_nat = hero_tint(0xf24e16, hue, 0.21);
        let lava_hot_nat = hero_tint(0xffc93b, hot_hue, 0.19);
        let lava_mid = mix(lava_mid_nat, 0x1c8aff, b);
        let lava_hot = mix(lava_hot_nat, 0x6ce8ff, b);
        let lava_cool = mix(mix(lava_mid_nat, 0x2b0704, 0.58), 0x0b2a70, b);
        let lava_core = mix(lava_hot, 0xffffff, 0.72);

        // Crisp puffy tropical cumulus clouds (underside glows warm from caldera as activity rises!)
        let c_top_day = mix(mix(0xf9fdff, 0xfff0dc, warm_k), 0xd8a898, erup_k * 0.55);
        let c_shd_day = mix(mix(0xbddce8, 0xd8b29a, warm_k), 0x7a4b48, erup_k * 0.65);
        let cloud_top = mix(
            wash_tint(c_top_day, sky_hue, 0.14, 0.03),
            wash_tint(0x283246, sky_hue, 0.34, 0.04),
            n,
        );
        let cloud_shade = mix(
            wash_tint(c_shd_day, sky_hue, 0.26, 0.05),
            wash_tint(0x141b2a, sky_hue, 0.36, 0.05),
            n,
        );

        // 3 rolling tropical ocean layers (glassy bright turquoise lagoon -> dark dramatic sea lit by fire)
        let calm_sea = [0x38c2d4, 0x219eb6, 0x137894];
        let erup_sea = [0x1b4d60, 0x113649, 0x0a2232];
        let night_sea = [0x091d30, 0x061423, 0x040c18];
        let mut sea = [0u32; 3];
        for i in 0..3 {
            let d_c = wash_tint(
                mix(calm_sea[i], erup_sea[i], erup_k * 0.78),
                sea_hue,
                0.54,
                0.11,
            );
            let n_c = wash_tint(night_sea[i], sea_hue, 0.46, 0.06);
            sea[i] = apply_tints(mix(d_c, n_c, n), s, b, 0x454d54, 0.62, 0.74);
        }
        let sea_deep_base = mix(
            wash_tint(mix(0x0b4c63, 0x061522, erup_k * 0.78), sea_hue, 0.50, 0.09),
            wash_tint(0x02060e, sea_hue, 0.38, 0.05),
            n,
        );
        let sea_lip_base = mix(
            wash_tint(mix(0x7beaf2, 0x3b8ea2, erup_k * 0.65), sea_hue, 0.44, 0.10),
            wash_tint(0x245670, sea_hue, 0.40, 0.06),
            n,
        );

        // Basalt flanks with sunlit left vs cool right 3D shading (obsidian silhouette at night)
        let rock_hi = mix(wash_tint(0x6d6164, sky_hue, 0.24, 0.03), 0x181520, n * 0.86);
        let rock = mix(wash_tint(0x413a40, sky_hue, 0.24, 0.03), 0x0b0a10, n * 0.90);
        let rock_dark = mix(0x242028, 0x050408, n * 0.92);

        // Lush emerald tropical jungle skirt on lower flanks
        let jungle_hi = mix(
            wash_tint(0x3ba656, leaf_hue, 0.26, 0.08),
            0x0c2219,
            n * 0.88,
        );
        let jungle = mix(
            wash_tint(0x23783d, leaf_hue, 0.26, 0.07),
            0x071612,
            n * 0.90,
        );
        let jungle_dark = mix(
            wash_tint(0x144a28, leaf_hue, 0.22, 0.05),
            0x040c0b,
            n * 0.92,
        );
        let beach = mix(0xeed29a, 0x38322b, n * 0.80);
        let palm_trunk = mix(0x523926, 0x09080c, n * 0.88);
        let palm_frond = mix(
            wash_tint(0x1c6932, leaf_hue, 0.24, 0.06),
            0x06120e,
            n * 0.88,
        );

        let ash_dark = mix(mix(0x3c3438, 0x151218, n * 0.74), 0x182538, b * 0.62);
        let ash_mid = mix(mix(0x61565a, 0x26222c, n * 0.72), 0x2c4460, b * 0.58);
        let ash_light = mix(mix(0x94898c, 0x3e3846, n * 0.68), 0x52749a, b * 0.52);

        let steam_top = mix(mix(0xf7fbfe, 0x8d99aa, n * 0.52), 0xc8f0ff, b * 0.50);
        let steam_shade = mix(mix(0xc6d4de, 0x535e6e, n * 0.60), 0x7cb6d8, b * 0.50);
        let ember_lamp = mix(hero_tint(0xff7824, hue, 0.21), 0x48d2ff, b);

        let at = |c: u32, sa: f64, ba: f64| apply_tints(c, s, b, 0x464345, sa, ba);
        Pal {
            sky_top: at(sky_top, 0.72, 0.74),
            sky_bot: at(sky_bot, 0.72, 0.74),
            sun_core: at(sun_core, 0.72, 0.65),
            sun_glow: at(sun_glow, 0.76, 0.72),
            cloud_top: at(cloud_top, 0.70, 0.52),
            cloud_shade: at(cloud_shade, 0.72, 0.56),
            cloud_rim: mix(lava_mid, lava_hot, 0.35),
            islet: at(
                mix(wash_tint(0x4c7c88, sky_hue, 0.35, 0.05), 0x0a111c, n * 0.9),
                0.65,
                0.6,
            ),
            sea,
            sea_deep: at(sea_deep_base, 0.60, 0.78),
            sea_lip: at(sea_lip_base, 0.60, 0.56),
            foam: at(mix(0xf5fcff, 0xa8c0d4, n * 0.50), 0.50, 0.35),
            rock_hi: at(rock_hi, 0.42, 0.54),
            rock: at(rock, 0.40, 0.54),
            rock_dark: at(rock_dark, 0.36, 0.50),
            jungle_hi: at(jungle_hi, 0.58, 0.68),
            jungle: at(jungle, 0.58, 0.70),
            jungle_dark: at(jungle_dark, 0.54, 0.70),
            beach: at(beach, 0.55, 0.62),
            palm_trunk: at(palm_trunk, 0.45, 0.55),
            palm_frond: at(palm_frond, 0.55, 0.68),
            lava_cool: apply_tints(lava_cool, s, 0.0, 0x3b3535, 0.52, 0.0),
            lava_mid: apply_tints(lava_mid, s, 0.0, 0x685d56, 0.46, 0.0),
            lava_hot: apply_tints(lava_hot, s, 0.0, 0x8e8075, 0.40, 0.0),
            lava_core,
            ash_dark: at(ash_dark, 0.34, 0.42),
            ash_mid: at(ash_mid, 0.34, 0.42),
            ash_light: at(ash_light, 0.34, 0.42),
            steam_top: at(steam_top, 0.52, 0.25),
            steam_shade: at(steam_shade, 0.52, 0.30),
            ember_lamp,
            hull: at(mix(0xf2f6fa, 0x6c778a, n * 0.62), 0.40, 0.45),
            hull_shade: at(mix(0xb6c0cc, 0x3d4656, n * 0.68), 0.40, 0.45),
            smoke_veil: mix(0x4a4749, 0x1e1d22, n * 0.68),
        }
    }

    fn cone_half_width(fy: f64, rim_hw: f64, base_hw: f64) -> f64 {
        let k = clamp01(fy);
        lerp(rim_hw, base_hw, k.powf(1.28))
    }

    fn wave_y(&self, x: f64, base_y: f64, work: f64, layer: usize) -> f64 {
        let (freq, speed, scale, off) = match layer {
            0 => (0.10, 0.48, 0.38, 0.6),
            1 => (0.135, 0.76, 0.72, 2.4),
            _ => (0.175, 1.06, 1.00, 4.1),
        };
        let amp = (0.09 + work * 0.68) * scale;
        let p = x * freq + self.wave_phase * speed + off + self.seed;
        base_y + (p.sin() + 0.22 * (p * 2.0 - 0.5).sin()) * amp
    }

    fn render(&self, p: &mut Painter, d: &PixelDials) {
        if p.w == 0 || p.h == 0 {
            return;
        }
        let w = p.w as f64;
        let h = p.h as f64;
        let work = work_factor(&self.ps.dials, d.level);
        let at_rest = self.ps.dials.at_rest();
        let erup_k = smoothstep(0.46, 1.0, work);
        let pal = self.palette(d, work);

        let lava_flow = if self.lava_flow.is_nan() {
            if at_rest {
                0.0
            } else {
                smoothstep(0.02, 0.70, work)
            }
        } else {
            self.lava_flow
        };
        let plume_k = if self.plume_k.is_nan() {
            if at_rest {
                0.0
            } else {
                clamp01(0.14 + work * 0.86)
            }
        } else {
            self.plume_k
        };

        // Bold full-frame island & ocean proportions (~28-34% water band, ~26% tall)
        let sea_y = if d.tall {
            (h * 0.74).clamp(4.0, (h - 3.5).max(4.0))
        } else {
            let frac = lerp(0.71, 0.66, work);
            (h * frac).clamp(2.6, (h - 2.0).max(2.6))
        };
        let sea_py = (sea_y.floor() as usize).clamp(1, p.h);
        let cx = w * 0.5;
        let peak_y = if d.tall {
            (h * 0.48).clamp(3.0, (sea_y - 4.0).max(3.0))
        } else {
            (sea_y * 0.40).max(1.4)
        };
        let cone_h = (sea_y - peak_y).max(1.8);
        let base_hw = if d.tall {
            (w * 0.45).clamp(4.0, (w * 0.49).max(4.0))
        } else {
            (cone_h * 2.35)
                .max(w * 0.14)
                .clamp(3.6, (w * 0.41).max(3.6))
        };
        let rim_hw = (base_hw * 0.21).clamp(1.25, 5.4);

        // Smooth internal convective glow pulse inside the ash column (NO white strobe!)
        let pulse_a = 0.5 + 0.5 * (self.phase * 0.36 + self.seed).sin();
        let pulse_b = 0.5 + 0.5 * (self.phase * 0.58 + 2.1).cos();
        let magma_pulse = 0.62 + 0.38 * (pulse_a * 0.65 + pulse_b * 0.35);

        // 1. Sky gradient (turquoise paradise -> golden amber -> crimson volcanic dusk)
        let sky_den = sea_py.max(1) as f64;
        for y in 0..sea_py {
            let fy = y as f64 / sky_den;
            let c = mix(pal.sky_top, pal.sky_bot, fy.powf(0.84));
            p.rect(0.0, y as f64, w, 1.0, c, false);
        }

        // 2. Warm low tropical sun (vivid in paradise idle, veiled gently during night/heavy eruption)
        let sun_vis = (1.0 - d.night) * (1.0 - erup_k * 0.62) * (1.0 - self.k_smoke * 0.78);
        let sun_x = w * 0.19;
        let sun_y = if d.tall {
            h * 0.16
        } else {
            lerp((sea_y * 0.44).max(1.0), (sea_y * 0.28).max(1.0), work)
        };
        if sun_vis > 0.04 && sea_py >= 3 {
            soft_orb(p, sun_x, sun_y, 5.8, pal.sun_glow, sun_vis * 0.52, false);
            let dr = if d.tall {
                2.2
            } else {
                (h * 0.10).clamp(1.1, 2.0)
            };
            let x0 = (sun_x - dr - 1.0).floor().max(0.0) as usize;
            let x1 = ((sun_x + dr + 1.0).ceil() as usize).min(p.w);
            let y0 = (sun_y - dr * 0.6 - 1.0).floor().max(0.0) as usize;
            let y1 = ((sun_y + dr * 0.6 + 1.0).ceil() as usize).min(sea_py);
            for y in y0..y1 {
                for x in x0..x1 {
                    let dx = x as f64 + 0.5 - sun_x;
                    let dy = (y as f64 + 0.5 - sun_y) * 2.0;
                    let dist = (dx * dx + dy * dy).sqrt();
                    if dist < dr + 0.5 {
                        blend_px(
                            p,
                            x as f64,
                            y as f64,
                            pal.sun_core,
                            clamp01(dr + 0.5 - dist) * sun_vis,
                            false,
                        );
                    }
                }
            }
        }

        // 3. Crisp night stars & shared Flow moon
        let sky_dim = clamp01(self.k_smoke * 0.78 + plume_k * 0.28);
        draw_night_sky(
            p,
            d.columns,
            d.rows,
            d.tall,
            sea_py,
            d.night,
            d.t,
            self.seed,
            !d.tall || p.h >= 24,
            sky_dim,
        );

        // 4. Fluffy scrolling tropical cumulus clouds across 100% of sky width
        let cloud_alpha = lerp(0.86, 0.34, d.night) * (1.0 - self.k_smoke * 0.45);
        let c_scale = if d.tall {
            (w / 42.0).clamp(0.70, 1.25)
        } else {
            (sea_y / 11.5).clamp(0.48, 1.25)
        };
        let tiles = ((w + 24.0) / CLOUD_PERIOD).ceil().max(1.0) as i32;
        let rim_k = smoothstep(0.15, 0.90, work) * (0.36 + 0.42 * d.night) * magma_pulse;
        for &(ox, yf, brx, bry, spd) in &CLOUDS {
            let cy = if d.tall {
                2.5 + yf * (peak_y * 0.62)
            } else {
                0.7 + yf * (sea_y * 0.55)
            };
            let rx = brx * c_scale;
            let ry = (bry * c_scale).clamp(0.60, (sea_y * 0.28).max(0.60));
            let base_x = (ox + self.cloud_scroll * spd + self.seed * 6.0).rem_euclid(CLOUD_PERIOD);
            for tile in -1..=tiles {
                let ccx = base_x + tile as f64 * CLOUD_PERIOD;
                if ccx + rx * 1.2 < 0.0 || ccx - rx * 1.2 > w {
                    continue;
                }
                // Clouds nearer the active caldera pick up warmer underside glow
                let near = clamp01(1.0 - (ccx - cx).abs() / (w * 0.55).max(1.0));
                draw_cumulus(
                    p,
                    ccx,
                    cy,
                    rx,
                    ry,
                    sea_py,
                    pal.cloud_top,
                    pal.cloud_shade,
                    pal.cloud_rim,
                    rim_k * (0.35 + 0.65 * near),
                    cloud_alpha,
                );
            }
        }

        // 5. Distant flanking Pacific islets on ultra-wide panoramic status bars (e.g. 120x5)
        if !d.tall && w >= 100.0 && sea_py >= 3 {
            let islets = [(w * 0.11, 11.0, 2.2), (w * 0.89, 13.0, 2.5)];
            for &(ix, ihw, ih) in &islets {
                let x0 = (ix - ihw).floor().max(0.0) as usize;
                let x1 = ((ix + ihw).ceil() as usize).min(p.w);
                for x in x0..x1 {
                    let nx = (x as f64 + 0.5 - ix) / ihw;
                    let h_col = (1.0 - nx * nx).powf(1.4) * ih;
                    let ty = (sea_y - h_col).floor().max(0.0) as usize;
                    for y in ty..sea_py {
                        blend_px(p, x as f64, y as f64, pal.islet, 0.72, false);
                        clear_dot_px(p, x, y);
                    }
                }
            }
        }

        // 6. Radiant caldera sky glow illuminating the atmosphere & ash plume underside
        let glow_k = if at_rest {
            0.05 + d.night * 0.14
        } else {
            (0.24 + work * 0.56 + d.night * 0.28) * magma_pulse
        };
        let glow_r = (base_hw * (0.55 + work * 0.85)).max(3.5);
        soft_orb(
            p,
            cx,
            peak_y,
            glow_r,
            pal.lava_mid,
            clamp01(glow_k * 0.68),
            true,
        );

        // 7. Massive towering convective buoyant ash-and-ember mushroom column (smooth underglow!)
        if plume_k > 0.05 {
            let col_top = if d.tall {
                lerp(peak_y - 3.5, (h * 0.05).max(1.0), plume_k)
            } else {
                lerp(peak_y - 1.5, 0.35, plume_k)
            };
            let drift = if d.tall { 0.0 } else { w * 0.12 * plume_k };
            let stem_steps = ((peak_y - col_top) * 1.9).clamp(4.0, 32.0) as usize;
            for i in 0..=stem_steps {
                let f = i as f64 / stem_steps.max(1) as f64;
                let py = lerp(peak_y - 0.2, col_top + (if d.tall { 3.2 } else { 0.9 }), f);
                let billow = (f * 6.5 - self.phase * 0.48 + self.seed).sin();
                let px = cx + drift * f * f + billow * (0.5 + f * 1.4);
                let mush = smoothstep(0.48, 1.0, f);
                let rx = lerp(rim_hw * 0.95, rim_hw * (1.8 + plume_k * 2.5), f)
                    + mush * (if d.tall { w * 0.34 } else { base_hw * 0.72 }) * plume_k;
                let ry = (rx * 0.50).max(0.8);
                let base_c = mix(pal.ash_dark, pal.ash_mid, f * 0.65);
                // Smooth incandescent molten underglow rising up into the convective lobes
                let under_glow =
                    (1.0 - f).powf(1.65) * (0.48 + 0.36 * d.night + erup_k * 0.22) * magma_pulse;
                let lit_c = mix(base_c, pal.lava_mid, clamp01(under_glow));
                let a = (0.42 + plume_k * 0.48) * (1.0 - f * 0.16);
                draw_cumulus(
                    p,
                    px,
                    py,
                    rx.max(1.5),
                    ry.max(0.75),
                    sea_py,
                    mix(lit_c, pal.ash_light, 0.35 * f),
                    lit_c,
                    pal.lava_hot,
                    clamp01((1.0 - f * 0.85) * (0.35 + erup_k * 0.52) * magma_pulse),
                    clamp01(a),
                );
            }

            // Huge spreading convective anvil / mushroom lobes spanning the full upper sky at peak!
            if plume_k > 0.36 {
                let anvil_k = smoothstep(0.36, 1.0, plume_k);
                let span_half = if d.tall {
                    w * 0.50 * anvil_k
                } else {
                    w * (0.30 + 0.26 * anvil_k)
                };
                let lobes: i32 = if w >= 90.0 {
                    7
                } else if d.tall {
                    4
                } else {
                    5
                };
                let top_y = col_top + (if d.tall { 3.5 } else { 1.1 });
                for k in -lobes..=lobes {
                    let fk = k as f64 / lobes.max(1) as f64;
                    let scroll_off = (self.ash_scroll * 0.22 + fk * 2.5).sin() * 1.4;
                    let lx = cx + drift * 0.85 + fk * span_half + scroll_off;
                    let arch = fk * fk * (if d.tall { 3.2 } else { 1.2 });
                    let ly = top_y + arch + (fk * 4.5 - self.phase * 0.35).cos() * 0.45;
                    let lrx = lerp(
                        if d.tall { w * 0.22 } else { base_hw * 0.52 },
                        if d.tall { w * 0.11 } else { base_hw * 0.26 },
                        fk.abs(),
                    )
                    .max(2.0);
                    let lry = (lrx * (if d.tall { 0.48 } else { 0.32 }))
                        .clamp(0.75, (peak_y * 0.48).max(0.75));
                    // Inner mushroom underside pulses warm incandescent orange-gold
                    let inner_glow = (1.0 - fk.abs()).powf(1.25)
                        * anvil_k
                        * (0.48 + d.night * 0.38)
                        * (0.70 + 0.30 * (self.phase * 0.44 + fk * 3.0).sin());
                    let top_c = mix(pal.ash_mid, pal.ash_light, 0.55 - fk.abs() * 0.2);
                    let bot_c = mix(pal.ash_dark, pal.lava_mid, clamp01(inner_glow * 0.72));
                    let a = (0.42 + 0.44 * anvil_k) * (1.0 - fk.abs() * 0.36);
                    draw_cumulus(
                        p,
                        lx,
                        ly,
                        lrx,
                        lry,
                        sea_py,
                        top_c,
                        bot_c,
                        pal.lava_hot,
                        clamp01(inner_glow * 0.85),
                        clamp01(a),
                    );
                }
            }
        }

        // 8. Roaring fire-fountain jets at the summit during eruption (levels 7-10)
        if !at_rest && erup_k > 0.08 {
            let jet_h =
                (cone_h * (0.28 + erup_k * 0.55)).clamp(1.2, if d.tall { 14.0 } else { 5.2 });
            for j in [-0.42_f64, 0.0, 0.42_f64] {
                let jitter = (self.phase * 0.85 + j * 9.0).sin();
                let this_h = jet_h * (if j == 0.0 { 1.0 } else { 0.72 }) * (0.78 + 0.22 * jitter);
                let steps = (this_h * 2.0).ceil().max(1.0) as usize;
                for si in 0..=steps {
                    let f = si as f64 / steps as f64;
                    let jx = cx
                        + j * rim_hw * (1.0 + f * 0.85)
                        + (f * 3.0 + self.phase * 0.5).sin() * 0.3;
                    let jy = peak_y - f * this_h;
                    if jy < 0.0 {
                        continue;
                    }
                    let jc = if f < 0.34 {
                        pal.lava_core
                    } else if f < 0.68 {
                        pal.lava_hot
                    } else {
                        pal.lava_mid
                    };
                    p.set(jx, jy, jc, f < 0.55);
                }
            }
        }

        // 9. Thick swelling pulsing lava dome crowning the caldera rim (levels 2-10)
        if !at_rest && work > 0.04 {
            let dome_k = smoothstep(0.04, 0.45, work);
            let swell = 0.84 + 0.16 * (self.phase * 0.55).sin();
            let d_hw = rim_hw * (0.62 + 0.28 * dome_k) * swell;
            let d_h = (dome_k * if d.tall { 2.4 } else { 1.45 } * swell).max(0.6);
            let x0 = (cx - d_hw).floor().max(0.0) as usize;
            let x1 = ((cx + d_hw).ceil() as usize).min(p.w);
            let y0 = (peak_y - d_h).floor().max(0.0) as usize;
            let y1 = (peak_y.ceil() as usize).min(sea_py);
            for y in y0..=y1.min(p.h.saturating_sub(1)) {
                for x in x0..x1 {
                    let nx = (x as f64 + 0.5 - cx) / d_hw.max(0.5);
                    let ny = (peak_y + 0.3 - (y as f64 + 0.5)) / d_h.max(0.5);
                    if ny >= 0.0 && nx * nx + ny * ny <= 1.08 {
                        let hot = clamp01(1.0 - (nx * nx + ny * ny * 0.6)) * magma_pulse;
                        let dc = if hot > 0.62 {
                            pal.lava_core
                        } else if hot > 0.30 {
                            pal.lava_hot
                        } else {
                            pal.lava_mid
                        };
                        p.set(x as f64, y as f64, dc, true);
                    }
                }
            }
        }

        // 10. Sculptural stratovolcano cone: 3D faceted basalt + emerald jungle skirt + branching lava!
        let y_start = (peak_y.floor() as usize).min(sea_py);
        let vein_offsets: [f64; 3] = [-0.54, 0.04, 0.55];
        let mut shore_lava_x: [Option<f64>; 5] = [None; 5];

        for y in y_start..sea_py {
            let fy = clamp01((y as f64 + 0.5 - peak_y) / cone_h);
            let hw = Self::cone_half_width(fy, rim_hw, base_hw);
            let ridge_shift = (noise1(fy * 4.2, self.seed + 9.0) - 0.5) * 0.7;
            let x0 = (cx - hw + ridge_shift).floor().max(0.0) as usize;
            let x1 = ((cx + hw + ridge_shift).ceil() as usize).min(p.w);
            let is_top_row = y == y_start;

            for x in x0..x1 {
                let xf = (x as f64 + 0.5 - cx) / hw.max(0.5);
                // Wide crisp notched caldera rim dip at top center
                if is_top_row && xf.abs() < 0.48 {
                    continue;
                }
                // Radial basalt flute ribbing for dramatic sculptural relief
                let flute = (xf * 11.0 + noise1(fy * 3.0 + xf * 4.0, self.seed) * 1.4).sin();
                let shaded_side = xf + flute * 0.09;

                // Lush emerald tropical jungle skirt on lower slopes (organic scalloped treeline)
                let treeline = 0.56 + (noise1(xf * 5.2 + self.seed, 23.0) - 0.5) * 0.14;
                let in_beach = fy > 0.90 && xf.abs() > 0.72 && sea_py >= 6;
                let in_jungle = fy > treeline && !in_beach;

                let mut col = if in_beach {
                    pal.beach
                } else if in_jungle {
                    if shaded_side < -0.18 {
                        pal.jungle_hi
                    } else if shaded_side > 0.30 {
                        pal.jungle_dark
                    } else {
                        pal.jungle
                    }
                } else if shaded_side < -0.18 {
                    pal.rock_hi
                } else if shaded_side > 0.30 {
                    pal.rock_dark
                } else {
                    pal.rock
                };

                let grain = noise1(x as f64 * 0.45 + y as f64 * 1.6, self.seed);
                col = mix(
                    col,
                    if in_jungle {
                        pal.jungle_dark
                    } else {
                        pal.rock_dark
                    },
                    grain * 0.18,
                );

                // Warm incandescent rim lighting around the upper caldera lip
                if fy < 0.28 {
                    let rim_light = (1.0 - fy / 0.28)
                        * (1.0 - xf.abs() * 0.62)
                        * (if at_rest { 0.10 } else { 0.28 + work * 0.58 })
                        * (0.65 + 0.35 * d.night)
                        * magma_pulse;
                    col = mix(col, pal.lava_mid, clamp01(rim_light * 0.65));
                }

                // Branching sinuous flowing lava rivers with bright downward-moving magma surge waves!
                if lava_flow > 0.04 && fy <= lava_flow {
                    let mut best_heat = 0.0_f64;
                    let mut spill = 0.0_f64;

                    for (vi, &vo) in vein_offsets.iter().enumerate() {
                        if vi == 1 && work < 0.28 && d.night < 0.45 {
                            continue;
                        }
                        let meander = (fy * 8.2 + self.seed + vi as f64 * 2.4).sin() * 0.13;
                        let vx = vo * (0.42 + fy * 0.58) + meander;
                        let dist_px = (xf - vx).abs() * hw;
                        let vein_w = lerp(0.95, 0.65, fy) + work * 0.48;
                        if dist_px < vein_w {
                            // Downward traveling incandescent surge pulse!
                            let surge =
                                0.5 + 0.5 * (fy * 11.5 - self.phase * 1.05 + vi as f64 * 2.1).sin();
                            let tip = smoothstep(lava_flow, (lava_flow - 0.16).max(0.0), fy);
                            let h_val = clamp01(
                                (1.0 - dist_px / vein_w).powf(0.75) * (0.48 + 0.52 * surge) * tip,
                            );
                            if h_val > best_heat {
                                best_heat = h_val;
                            }
                        } else if dist_px < vein_w + 1.5 {
                            let s_val = (1.0 - (dist_px - vein_w) / 1.5)
                                * (0.18 + 0.52 * d.night + erup_k * 0.20);
                            if s_val > spill {
                                spill = s_val;
                            }
                        }
                        if y + 1 == sea_py && lava_flow > 0.78 {
                            shore_lava_x[vi] = Some(cx + vx * hw);
                        }
                    }

                    // Two branching tributary forks splitting off left & right flanks at work > 0.36
                    if work > 0.36 && fy > 0.34 {
                        let fork_k = smoothstep(0.36, 0.75, work);
                        let forks = [(0usize, -0.28_f64, 3usize), (2usize, 0.27_f64, 4usize)];
                        for &(parent, delta, slot) in &forks {
                            let f_prog = (fy - 0.34) / 0.66;
                            let parent_vx = vein_offsets[parent] * (0.42 + fy * 0.58)
                                + (fy * 8.2 + self.seed + parent as f64 * 2.4).sin() * 0.13;
                            let fx =
                                parent_vx + delta * f_prog + (fy * 11.0 + slot as f64).sin() * 0.06;
                            let dist_px = (xf - fx).abs() * hw;
                            let fw = (0.55 + work * 0.32) * fork_k;
                            if dist_px < fw {
                                let surge =
                                    0.5 + 0.5 * (fy * 12.5 - self.phase * 1.2 + slot as f64).sin();
                                let tip = smoothstep(lava_flow, (lava_flow - 0.14).max(0.0), fy);
                                let hv = clamp01(
                                    (1.0 - dist_px / fw) * (0.44 + 0.56 * surge) * tip * fork_k,
                                );
                                if hv > best_heat {
                                    best_heat = hv;
                                }
                            }
                            if y + 1 == sea_py && lava_flow > 0.86 && fork_k > 0.5 {
                                shore_lava_x[slot] = Some(cx + fx * hw);
                            }
                        }
                    }

                    if best_heat > 0.01 {
                        col = if best_heat > 0.74 {
                            pal.lava_core
                        } else if best_heat > 0.38 {
                            mix(pal.lava_mid, pal.lava_hot, (best_heat - 0.38) / 0.36)
                        } else {
                            mix(pal.lava_cool, pal.lava_mid, best_heat / 0.38)
                        };
                    } else if spill > 0.01 {
                        col = mix(col, pal.lava_cool, clamp01(spill));
                    }
                }

                p.set(x as f64, y as f64, col, true);
            }
        }

        // 11. Crisp waving silhouette coconut palm trees on left & right flanking headlands
        if w >= 34.0 && cone_h >= 4.0 {
            let palm_h = if d.tall {
                if h >= 60.0 {
                    5
                } else {
                    3
                }
            } else if h >= 20.0 {
                4
            } else if h >= 14.0 {
                3
            } else {
                2
            };
            let wind = (self.wave_phase * 0.32 + self.seed).sin() * (0.35 + work * 0.65);
            let palm_y = (sea_y - 0.8).floor();
            draw_palm(
                p,
                (cx - base_hw * 0.87).round(),
                palm_y,
                palm_h,
                -0.85,
                wind,
                pal.palm_trunk,
                pal.palm_frond,
            );
            draw_palm(
                p,
                (cx + base_hw * 0.87).round(),
                palm_y,
                palm_h,
                0.85,
                wind * 0.9,
                pal.palm_trunk,
                pal.palm_frond,
            );
            if w >= 60.0 && !d.tall {
                draw_palm(
                    p,
                    (cx - base_hw * 0.98).round(),
                    palm_y,
                    palm_h.saturating_sub(1).max(2),
                    -1.15,
                    wind * 1.1,
                    pal.palm_trunk,
                    pal.palm_frond,
                );
                draw_palm(
                    p,
                    (cx + base_hw * 0.98).round(),
                    palm_y,
                    palm_h.saturating_sub(1).max(2),
                    1.15,
                    wind * 1.05,
                    pal.palm_trunk,
                    pal.palm_frond,
                );
            }
        }

        // 12. Crater notch resting ember / active molten lamp + glowing companion flank fumarole vents
        let ember_breath = 0.55 + 0.45 * (d.t * 0.065 + self.seed).sin();
        let crater_col = if at_rest {
            mix(pal.lava_cool, pal.ember_lamp, 0.44 + 0.42 * ember_breath)
        } else {
            mix(pal.lava_hot, pal.lava_core, work * 0.72)
        };
        p.lamp(cx, peak_y.min(sea_y - 0.5), crater_col);

        for m in &self.crew.mates {
            if resting(Some(m)) || m.here < 0.25 {
                continue;
            }
            let side = if m.slot % 2 == 0 { -1.0 } else { 1.0 };
            let fy = 0.46 + (m.slot / 2) as f64 * 0.22;
            let hw = Self::cone_half_width(fy, rim_hw, base_hw);
            let vx = (cx + side * hw * 0.66).round();
            let vy = (peak_y + fy * cone_h).round().min(sea_y - 1.0);
            let flick = 0.55 + 0.45 * (self.phase * 1.1 + m.slot as f64 * 2.3).sin();
            let vc = mix(pal.lava_mid, pal.lava_hot, flick * m.busy);
            p.lamp(vx, vy, vc);
        }

        // 13. Full-width 3-layer rolling ocean swells reflecting island, night moon & fiery wave crests!
        let sea_span = (h - sea_y).max(1.2);
        let (moon_x, _) = moon_pixel(d.columns as f64, d.rows as f64);
        let offsets = [0.0, 0.30, 0.62];

        for layer in 0..3 {
            let l_base = sea_y + sea_span * offsets[layer];
            let l_next = if layer < 2 {
                pal.sea[layer + 1]
            } else {
                pal.sea_deep
            };
            let l_span = (h - l_base).max(1.0);
            for x in 0..p.w {
                let xf = x as f64;
                let sy = self.wave_y(xf, l_base, work, layer);
                let y_top = sy.floor().max(0.0) as usize;
                if y_top >= p.h {
                    continue;
                }
                let crest = clamp01((l_base - sy) / (0.18 + work * (0.42 + layer as f64 * 0.20)));
                for y in y_top..p.h {
                    let df = clamp01((y as f64 - sy) / l_span);
                    let total_fy = clamp01((y as f64 - sea_y) / sea_span);
                    let mut col = mix(pal.sea[layer], l_next, df.powf(0.85));

                    // Inverted volcanic island silhouette reflection
                    let wob = (y as f64 * 1.7 + self.wave_phase * (0.45 + work * 0.85)).sin()
                        * (0.3 + total_fy * (0.8 + work * 1.2));
                    let ref_hw =
                        Self::cone_half_width(clamp01(1.0 - total_fy * 1.15), rim_hw, base_hw);
                    if (xf + 0.5 - (cx + wob)).abs() < ref_hw {
                        let ref_dark = if total_fy < 0.38 && d.night < 0.5 {
                            pal.jungle_dark
                        } else {
                            pal.rock_dark
                        };
                        col = mix(col, ref_dark, (0.42 - total_fy * 0.26).max(0.06));
                    }

                    // Translucent lagoon lip / white curling crest + fiery wave crest reflections!
                    if y == y_top {
                        let foam_k = if layer == 0 && (xf - cx).abs() < base_hw + 3.0 {
                            // Crisp tropical shoreline surf collar hugging the golden beaches
                            0.36 + work * 0.42
                        } else {
                            smoothstep(0.32, 0.90, crest) * (0.12 + work * 0.58)
                        };
                        col = mix(
                            col,
                            if erup_k > 0.45 { pal.sea_lip } else { pal.foam },
                            foam_k * 0.65,
                        );

                        // Bright dancing orange-gold (or electric-blue!) fire reflection on EVERY wave crest!
                        if !at_rest && (work > 0.18 || d.night > 0.30) {
                            let prox = clamp01(1.0 - (xf - cx).abs() / (w * 0.62).max(1.0));
                            let dance = 0.5
                                + 0.5 * (xf * 0.28 - self.phase * 0.72 + layer as f64 * 1.9).sin();
                            let fk = (0.18 + work * 0.62)
                                * (0.35 + 0.65 * prox)
                                * (0.45 + 0.55 * crest)
                                * (0.62 + 0.38 * d.night)
                                * dance
                                * magma_pulse;
                            let fc = if fk > 0.46 {
                                pal.lava_hot
                            } else {
                                pal.lava_mid
                            };
                            col = mix(col, fc, clamp01(fk * 0.92));
                        }
                    }

                    // Long shimmering incandescent lava reflection streaks below the caldera
                    let streak_w = rim_hw + base_hw * (0.42 + total_fy * 0.72);
                    if (xf - cx).abs() < streak_w && (lava_flow > 0.08 || d.night > 0.32) {
                        let sh = noise1(
                            xf * 0.38 + wob * 0.65 - self.phase * 0.25,
                            self.seed + y as f64 * 5.0,
                        );
                        let intensity = (if at_rest { 0.14 } else { 0.34 + work * 0.68 })
                            * (0.55 + d.night * 0.55)
                            * (1.0 - total_fy * 0.55)
                            * magma_pulse;
                        if sh > 0.48 {
                            let rc = if sh > 0.76 && !at_rest {
                                pal.lava_hot
                            } else {
                                pal.lava_mid
                            };
                            col = mix(col, rc, clamp01(intensity * (sh - 0.46) * 2.0));
                        }
                    }

                    // Serene night moonlight shimmer ribbon offshore
                    if d.night > 0.18 && sky_dim < 0.88 {
                        let md = (xf - moon_x).abs();
                        let sp = 1.6 + total_fy * 3.6 + work * 1.5;
                        if md < sp {
                            let shim = 0.55
                                + 0.45 * (xf * 0.38 + y as f64 * 1.8 + self.wave_phase * 0.7).sin();
                            col = mix(
                                col,
                                0xf2eed6,
                                (1.0 - md / sp) * 0.28 * d.night * (1.0 - sky_dim) * shim,
                            );
                        }
                    }

                    // Idle calm glassy turquoise sun-glint ripples
                    if work < 0.22 && y > y_top {
                        let rip = (xf * 0.24 + y as f64 * 2.6 + self.wave_phase * 0.4).sin();
                        if rip > 0.90 {
                            col = mix(col, pal.sea_lip, (0.22 - work) * 1.6);
                        }
                    }

                    p.set(xf, y as f64, col, false);
                }
            }

            // Nest companion volcanology research boats cleanly between mid and foreground waves
            if layer == 1 {
                self.draw_boats(p, d, &pal, work, sea_y, sea_span, cx, base_hw);
            }
        }

        // 14. Billowing rolling white coastal steam clouds where molten rivers hit the ocean!
        for sx in shore_lava_x.into_iter().flatten() {
            let side_dir = if sx < cx { -1.0 } else { 1.0 };
            for puff in 0..3 {
                let pf = puff as f64;
                let cycle = (self.phase * 0.18 + pf * 0.33 + sx * 0.1).rem_euclid(1.0);
                let px = sx + side_dir * cycle * (2.6 + work * 2.8) + cycle * 1.4;
                let py = sea_y - 0.5 - cycle * (1.8 + work * 2.4);
                let rx = lerp(1.3, 2.6 + work * 1.1, cycle);
                let ry = lerp(0.65, 1.15 + work * 0.45, cycle);
                let a = (1.0 - cycle).powf(0.95) * (0.34 + work * 0.22);
                draw_cumulus(
                    p,
                    px,
                    py,
                    rx,
                    ry,
                    sea_py + 1,
                    pal.steam_top,
                    pal.steam_shade,
                    pal.lava_hot,
                    (1.0 - cycle) * 0.48,
                    clamp01(a),
                );
            }
        }

        // 15. Ocean bomb-splash white steam bursts & expanding fiery ripple rings!
        for sp in &self.splashes {
            let prog = clamp01(1.0 - sp.life / sp.max_life.max(0.1));
            let fade = 1.0 - prog;
            let sx = cx + sp.dx * base_hw;
            if sx < -2.0 || sx >= w + 2.0 {
                continue;
            }
            // Rising white steam burst right above impact point
            let steam_r = lerp(1.2, 3.4, prog);
            soft_orb(
                p,
                sx,
                sea_y - 0.6 - prog * 1.8,
                steam_r,
                pal.steam_top,
                fade * 0.68,
                false,
            );
            // Expanding fiery orange-gold (or electric-blue!) concentric ripple rings across sea
            let ring_r = 0.8 + prog * 4.8;
            let ry = (sea_y + 0.5).min(h - 1.0);
            let ring_col = if prog < 0.35 {
                pal.lava_core
            } else {
                pal.lava_hot
            };
            blend_px(p, sx - ring_r, ry, ring_col, fade * 0.85, false);
            blend_px(p, sx + ring_r, ry, ring_col, fade * 0.85, false);
            if ring_r > 1.8 {
                blend_px(p, sx - ring_r * 0.55, ry, pal.lava_mid, fade * 0.55, false);
                blend_px(p, sx + ring_r * 0.55, ry, pal.lava_mid, fade * 0.55, false);
            }
            // Sparkling steam spray droplets
            safe_dot(
                p,
                sx - prog * 1.8,
                (sea_y - 0.8 - prog * 2.4).max(0.0) * 2.0,
                pal.steam_top,
            );
            safe_dot(
                p,
                sx + prog * 1.8,
                (sea_y - 1.0 - prog * 2.1).max(0.0) * 2.0,
                pal.lava_hot,
            );
        }

        // 16. Idle: gentle slow-curling pale fumarole whisper rising above the dormant notch
        if at_rest {
            let v_top =
                (peak_y - (cone_h * 0.78).clamp(2.2, if d.tall { 18.0 } else { 5.5 })).max(0.2);
            let steps = ((peak_y - v_top) * 2.6).clamp(4.0, 28.0) as usize;
            for i in 0..=steps {
                let f = i as f64 / steps.max(1) as f64;
                let dx = cx
                    + (f * 3.8 - self.phase * 0.42 + self.seed).sin() * (0.55 + f * 1.45)
                    + f * 1.6;
                let dy = lerp(peak_y * 2.0 - 0.6, v_top * 2.0, f);
                let col = mix(
                    pal.sky_bot,
                    pal.steam_top,
                    (1.0 - f) * (0.62 - d.night * 0.14),
                );
                safe_dot(p, dx, dy, col);
            }
        }

        // 17. Parabolic glowing lava bombs arcing high across the full sky (levels 7-10)
        for bm in &self.bombs {
            let bx = cx + bm.dx * base_hw;
            let by_px = peak_y + bm.dy * cone_h;
            if by_px > sea_y + 0.2 {
                continue;
            }
            let by = by_px * 2.0;
            let col = if bm.life > 0.55 {
                pal.lava_core
            } else {
                pal.lava_hot
            };
            safe_dot(p, bx, by, col);
            safe_dot(
                p,
                bx - bm.vx * base_hw * 1.7,
                by - bm.vy * cone_h * 3.4,
                pal.lava_hot,
            );
            safe_dot(
                p,
                bx - bm.vx * base_hw * 3.3,
                by - bm.vy * cone_h * 6.6,
                pal.lava_mid,
            );
            if d.night > 0.20 || bm.life > 0.45 {
                add_px(p, bx, by_px, pal.lava_mid, 0.34 * clamp01(bm.life));
            }
        }

        // 18. Rising incandescent ember sparks & coastal steam motes
        for em in &self.embers {
            let ex = cx + em.dx * base_hw;
            let ey = (if em.steam { sea_y - 0.6 } else { peak_y - 0.4 } - em.dy * cone_h) * 2.0;
            let base_c = if em.steam {
                pal.steam_top
            } else if em.life > 0.52 {
                pal.lava_hot
            } else {
                pal.lava_mid
            };
            safe_dot(p, ex, ey, mix(pal.sky_bot, base_c, clamp01(em.life * 1.45)));
        }

        // 19. Thick rolling charcoal-grey pyroclastic ash veil & falling ash flakes on Smoke tint
        if self.k_smoke > 0.05 {
            for y in 0..sea_py {
                let fy = y as f64 / sea_py.max(1) as f64;
                for x in 0..p.w {
                    let xf = x as f64;
                    let n1 = noise1(
                        xf * 0.09 + self.ash_scroll + y as f64 * 0.55,
                        self.seed + 71.0,
                    );
                    let a = self.k_smoke * (0.26 + 0.34 * n1) * (1.0 - fy * 0.25);
                    blend_px(p, xf, y as f64, pal.smoke_veil, a, false);
                }
            }
            let count = ((w * h * 0.028) as usize).clamp(4, 42);
            for i in 0..count {
                let fi = i as f64;
                let ax = (hash1(fi * 43.1 + self.seed) * w
                    + self.ash_scroll * 1.2
                    + (fi + self.phase * 0.18).sin())
                .rem_euclid(w);
                let ay = (hash1(fi * 71.9 + self.seed) * p.dh as f64
                    + self.phase * (0.55 + hash1(fi) * 0.40))
                    .rem_euclid(p.dh as f64);
                safe_dot(
                    p,
                    ax,
                    ay,
                    mix(pal.ash_dark, pal.ash_light, hash1(fi * 11.0)),
                );
            }
        }

        // Guarantee zero braille dots flatten solid QUAD silhouettes or warm lamps
        clear_dots_on_solid(p);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_boats(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        work: f64,
        sea_y: f64,
        sea_span: f64,
        cx: f64,
        base_hw: f64,
    ) {
        let w = p.w as f64;
        if w < 22.0 {
            return;
        }
        let left_space = (cx - base_hw).max(3.0);
        let right_start = (cx + base_hw).min(w - 3.0);
        let chunky = w >= 42.0 && !d.tall;

        for m in &self.crew.mates {
            if d.tall && m.slot >= 2 {
                continue;
            }
            let on_left = m.slot % 2 == 0;
            let idx = (m.slot / 2) as f64;
            let drift = if !m.leaving && m.busy > 0.2 && !self.ps.dials.at_rest() {
                (d.t * 0.024 + m.seed * TAU).sin() * 1.8 * m.busy
            } else {
                0.0
            };
            let target_x = if d.tall {
                if on_left {
                    w * 0.22
                } else {
                    w * 0.78
                }
            } else if on_left {
                (left_space * (0.68 - idx * 0.34)).max(2.0)
            } else {
                (right_start + (w - right_start) * (0.32 + idx * 0.34)).min(w - 3.0)
            };
            let entry_x = if on_left { -3.0 } else { w + 3.0 };
            let bx = lerp(entry_x, target_x + drift, m.here);
            if bx < 0.8 || bx > w - 1.2 {
                continue;
            }
            let row_off = sea_span * (0.28 + idx * 0.14);
            let by = self
                .wave_y(bx, sea_y + row_off, work * 0.72, 1)
                .round()
                .min(p.h as f64 - 1.0);
            let accent_c = companion_color(m.slot, m.seed);
            let cabin_c = mix(accent_c, mix(accent_c, 0x0b1018, 0.40), d.night);

            if chunky {
                // Chunky 5 px volcanology research vessel with colored cabin & radar deck
                p.set(bx - 2.0, by, pal.hull_shade, true);
                p.set(bx - 1.0, by, pal.hull, true);
                p.set(bx, by, pal.hull, true);
                p.set(bx + 1.0, by, pal.hull, true);
                p.set(bx + 2.0, by, pal.hull_shade, true);
                p.set(bx - 1.0, by - 1.0, cabin_c, true);
                p.set(bx, by - 1.0, cabin_c, true);
            } else {
                p.set(bx - 1.0, by, pal.hull_shade, true);
                p.set(bx, by, pal.hull, true);
                p.set(bx + 1.0, by, pal.hull_shade, true);
                p.set(bx, (by - 1.0).max(0.0), cabin_c, true);
            }

            if m.waiting && beckon(m, d.t) {
                p.lamp(bx, (by - 2.0).max(0.0), 0xffd25a);
            } else if !resting(Some(m)) || d.night > 0.3 {
                let lamp_c = if resting(Some(m)) { 0xc8963e } else { 0xffe28a };
                let lx = if on_left { bx + 1.0 } else { bx - 1.0 };
                p.lamp(lx, by, lamp_c);
            }

            if (m.busy > 0.35 && !self.ps.dials.at_rest()) || finished(Some(m)) {
                let dir = if on_left { -1.0 } else { 1.0 };
                let tail = if chunky { 3.0 } else { 2.0 };
                safe_dot(p, bx + dir * tail, by * 2.0 + 1.0, pal.foam);
                safe_dot(
                    p,
                    bx + dir * (tail + 1.0),
                    by * 2.0 + 1.0,
                    mix(pal.sea[1], pal.foam, 0.45),
                );
            }
            if failed(Some(m)) {
                let rise = (1.0 - m.here) * 4.5;
                safe_dot(p, bx, by * 2.0 - 3.8 - rise, pal.ash_light);
                safe_dot(p, bx + 1.0, by * 2.0 - 5.2 - rise, pal.ash_mid);
            }
        }
    }
}

impl Scene for Volcano {
    fn dials(&mut self) -> &mut Dials {
        &mut self.ps.dials
    }

    fn ensure(&mut self, columns: usize, rows: usize) {
        self.ps.ensure(columns, rows);
    }

    fn step(&mut self) {
        let d = self.ps.step();
        let at_rest = self.ps.dials.at_rest();
        let work = work_factor(&self.ps.dials, d.level);
        self.crew
            .update(&self.ps.dials.agents, self.ps.dials.coverage_boost);
        self.k_smoke = ease_tint(self.k_smoke, d.tint == Tint::Smoke);
        self.k_blue = ease_tint(self.k_blue, d.tint == Tint::Blue);

        self.phase += if at_rest { 0.028 } else { 0.075 + work * 0.145 };
        self.wave_phase += if at_rest { 0.018 } else { 0.032 + work * 0.078 };
        self.cloud_scroll += if at_rest { 0.015 } else { 0.032 + work * 0.085 };
        self.ash_scroll += if at_rest { 0.008 } else { 0.025 + work * 0.065 };

        let goal_lava = if at_rest {
            0.0
        } else {
            smoothstep(0.02, 0.70, work)
        };
        if self.lava_flow.is_nan() {
            self.lava_flow = goal_lava;
        } else {
            self.lava_flow = approach(self.lava_flow, goal_lava, 0.042);
        }

        let goal_plume = if at_rest {
            0.0
        } else {
            clamp01(0.14 + work * 0.86)
        };
        if self.plume_k.is_nan() {
            self.plume_k = goal_plume;
        } else {
            self.plume_k = approach(self.plume_k, goal_plume, 0.038);
        }

        // Graceful parabolic glowing lava bombs arcing high across the full sky (levels 7-10)
        if !at_rest && work > 0.56 && self.rng.f() < (work - 0.48) * 0.44 && self.bombs.len() < 20 {
            let side = if self.rng.f() < 0.5 { -1.0 } else { 1.0 };
            // Mix flank trajectories with wide ocean-splashing arcs calibrated to hit sea_y alive
            let wide = self.rng.f() < 0.62;
            let tall_boost = if d.tall { 1.32 } else { 1.0 };
            let vx = side
                * if wide {
                    0.028 + self.rng.f() * 0.022
                } else {
                    0.012 + self.rng.f() * 0.016
                };
            let vy = -(0.044 + work * 0.026 + self.rng.f() * 0.016) * tall_boost;
            self.bombs.push(Bomb {
                dx: (self.rng.f() - 0.5) * 0.16,
                dy: -0.02,
                vx,
                vy,
                life: 1.0,
            });
        }
        let mut new_splashes = Vec::new();
        for bm in &mut self.bombs {
            bm.dx += bm.vx;
            bm.dy += bm.vy;
            bm.vy += 0.0048;
            bm.life -= 0.012;
            // Spawn white steam burst + fiery ocean ripple ring when a bomb splashes into the sea!
            if bm.dy >= 1.0 && bm.dx.abs() > 0.96 && self.splashes.len() + new_splashes.len() < 12 {
                new_splashes.push(SeaSplash {
                    dx: bm.dx,
                    life: 24.0,
                    max_life: 24.0,
                });
                bm.life = 0.0;
            }
        }
        self.splashes.extend(new_splashes);
        self.bombs.retain(|bm| bm.life > 0.0 && bm.dy < 1.05);

        for sp in &mut self.splashes {
            sp.life -= 1.0;
        }
        self.splashes.retain(|sp| sp.life > 0.0);

        // Rising incandescent ember sparks & coastal steam motes
        if !at_rest && self.rng.f() < (0.16 + work * 0.48) && self.embers.len() < 34 {
            let steam = self.lava_flow > 0.78 && self.rng.f() < 0.36;
            let side = if self.rng.f() < 0.5 { -0.54 } else { 0.55 };
            self.embers.push(Ember {
                dx: if steam {
                    side + (self.rng.f() - 0.5) * 0.16
                } else {
                    (self.rng.f() - 0.5) * 0.24
                },
                dy: 0.0,
                vx: if steam {
                    side * (0.004 + self.rng.f() * 0.008)
                } else {
                    (self.rng.f() - 0.42) * 0.020
                },
                vy: 0.014 + work * 0.026 + self.rng.f() * 0.014,
                life: 0.72 + self.rng.f() * 0.36,
                steam,
            });
        }
        for em in &mut self.embers {
            em.dx += em.vx;
            em.dy += em.vy;
            em.life -= 0.024;
        }
        self.embers.retain(|em| em.life > 0.0 && em.dy < 1.7);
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
