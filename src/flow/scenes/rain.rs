//! Rain: meditative rainy twilight over a mirror-still misty lake. Two soft
//! layered mountain ridges dissolve into valley haze, a lone warm wooden-dock
//! lantern casts a glowing amber halo and long shimmering golden water
//! reflection, a weeping willow sways gently on the right, and sparse calm
//! braille rain threads land as flattened perspective ripple ellipses.

use std::f64::consts::TAU;

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, resting, Crew};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene, CLEAR};
use crate::flow::pixels::{clamp01, hash1, mix, noise1, smoothstep};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, blend_px, companion_color, custom_def, draw_night_sky,
    ease_tint, lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("rain", 225.0, |seed| Box::new(Rain::new(seed)));

#[derive(Clone, Debug)]
struct Raindrop {
    x: f64,      // braille dot x (0..dw)
    y: f64,      // braille dot y (0..dh)
    land_y: f64, // target braille dot y on lake surface
    speed: f64,  // vertical dots per frame (unhurried)
    layer: u8,   // 0 = far, 1 = mid, 2 = near
    phase: f64,  // gentle flutter phase for freezing Blue sleet
}

#[derive(Clone, Debug)]
struct Ripple {
    x: f64, // braille dot x
    y: f64, // braille dot y on lake surface
    r: f64, // horizontal radius in braille dots (ry = r / 2.6)
    max_r: f64,
    speed: f64,
    strength: f64,
    echo: bool,
}

#[derive(Debug)]
struct Rain {
    ps: PixelScene,
    seed: f64,
    rng: Rng,
    crew: Crew,
    drops: Vec<Raindrop>,
    ripples: Vec<Ripple>,
    drift_t: f64,
    sway_t: f64,
    idle_ripple_cd: f64,
    seeded_shower: bool,
    k_smoke: f64,
    k_blue: f64,
    dw: usize,
    dh: usize,
}

struct Pal {
    sky_top: u32,
    sky_mid: u32,
    sky_hor: u32,
    cloud: u32,
    hill_far: u32,
    hill_near: u32,
    mist: u32,
    water_top: u32,
    water_mid: u32,
    water_bot: u32,
    wood: u32,
    wood_lit: u32,
    lantern_core: u32,
    lantern_halo: u32,
    lantern_refl: u32,
    willow_bark: u32,
    willow_leaf: u32,
    willow_tip: u32,
    rain_far: u32,
    rain_near: u32,
    sleet: u32,
    ripple_dim: u32,
    ripple_hi: u32,
    fog: u32,
}

impl Rain {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 61.0 + 17.0),
            crew: Crew::new(4, 34.0, 44.0),
            drops: Vec::new(),
            ripples: Vec::new(),
            drift_t: seed * 1.7,
            sway_t: seed * 2.3,
            idle_ripple_cd: 14.0,
            seeded_shower: false,
            k_smoke: 0.0,
            k_blue: 0.0,
            dw: 0,
            dh: 0,
        }
    }

    fn reset_size(&mut self, dw: usize, dh: usize) {
        self.dw = dw;
        self.dh = dh;
        self.drops.clear();
        self.ripples.clear();
        self.seeded_shower = false;
        self.idle_ripple_cd = 12.0;
    }

    #[inline]
    fn horizon_row(h: usize, tall: bool) -> usize {
        if h <= 2 {
            return h / 2;
        }
        let frac = if tall { 0.64 } else { 0.55 };
        let max_row = h.saturating_sub(2).max(1);
        ((h as f64 * frac).round() as usize).clamp(1, max_row)
    }

    fn far_ridge_y(&self, x: f64, w: f64, horizon_y: f64, tall: bool) -> f64 {
        let nx = x / w.max(1.0);
        let h_scale = if tall { 0.25 } else { 0.36 };
        // Two gentle distant ranges framing a tranquil open valley around nx = 0.56
        let valley = 1.0 - 0.52 * (-(nx - 0.56).powi(2) / 0.055).exp();
        let broad = 0.50
            + 0.32 * (nx * 4.7 + self.seed * 0.9).sin()
            + 0.18 * (nx * 9.3 - self.seed * 1.4).cos();
        let soft = noise1(nx * 5.2, self.seed + 13.0);
        let ridge = (broad * 0.68 + soft * 0.32) * valley;
        (horizon_y - horizon_y * h_scale * ridge.clamp(0.10, 1.05)).max(0.5)
    }

    fn near_ridge_y(&self, x: f64, w: f64, horizon_y: f64, tall: bool) -> f64 {
        let nx = x / w.max(1.0);
        let h_scale = if tall { 0.14 } else { 0.21 };
        // Soft wooded headlands sloping gently from both shores toward open center mist
        let shores = 0.26
            + 0.72 * (-(nx - 0.12).powi(2) / 0.048).exp()
            + 0.64 * (-(nx - 0.89).powi(2) / 0.052).exp();
        let undul = 0.62
            + 0.24 * (nx * 7.8 + self.seed * 2.1).cos()
            + 0.14 * noise1(nx * 8.4, self.seed + 41.0);
        let ridge = (shores * undul).clamp(0.06, 1.0);
        (horizon_y - horizon_y * h_scale * ridge).max(1.0)
    }

    fn palette(&self, d: &PixelDials, work: f64) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let sky_hi_hue = hue.map(|h| shift_hue(h, -18.0));
        let sky_lo_hue = hue.map(|h| shift_hue(h, 18.0));
        let hill_hue = hue.map(|h| shift_hue(h, -12.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;
        // Subtle deepening of the twilight veil as rain strengthens from idle to monsoon
        let rain_mood = work * 0.24;

        let day_top = mix(
            wash_tint(0x41566e, sky_hi_hue, 0.72, 0.09),
            wash_tint(0x2b3b4f, sky_hi_hue, 0.72, 0.08),
            rain_mood,
        );
        let day_mid = mix(
            wash_tint(0x678099, hue, 0.70, 0.09),
            wash_tint(0x496078, hue, 0.70, 0.08),
            rain_mood,
        );
        let day_hor = mix(
            wash_tint(0xa7bac9, sky_lo_hue, 0.66, 0.085),
            wash_tint(0x7c92a6, sky_lo_hue, 0.66, 0.08),
            rain_mood,
        );

        let night_top = wash_tint(0x060a16, sky_hi_hue, 0.56, 0.06);
        let night_mid = wash_tint(0x0f1930, hue, 0.58, 0.075);
        let night_hor = wash_tint(0x1f304f, sky_lo_hue, 0.60, 0.085);

        let sky_top = apply_tints(mix(day_top, night_top, n), s, b, 0x5c646c, 0.78, 0.74);
        let sky_mid = apply_tints(mix(day_mid, night_mid, n), s, b, 0x767f88, 0.80, 0.72);
        let sky_hor = apply_tints(mix(day_hor, night_hor, n), s, b, 0x9aa3ac, 0.82, 0.68);

        let cloud_day = wash_tint(0xbacbd8, sky_lo_hue, 0.52, 0.06);
        let cloud_night = wash_tint(0x283a5c, sky_lo_hue, 0.50, 0.06);
        let cloud = apply_tints(mix(cloud_day, cloud_night, n), s, b, 0xa8b0b8, 0.80, 0.66);

        let hill_far_day = wash_tint(0x5c7187, hill_hue, 0.66, 0.075);
        let hill_far_night = wash_tint(0x132038, hill_hue, 0.52, 0.055);
        let hill_far = apply_tints(
            mix(hill_far_day, hill_far_night, n),
            s,
            b,
            0x727a82,
            0.84,
            0.70,
        );

        let hill_near_day = wash_tint(0x364a5d, sky_hi_hue, 0.62, 0.07);
        let hill_near_night = wash_tint(0x080f1f, sky_hi_hue, 0.48, 0.045);
        let hill_near = apply_tints(
            mix(hill_near_day, hill_near_night, n),
            s,
            b,
            0x565e66,
            0.80,
            0.68,
        );

        let mist_day = wash_tint(0xc2d1dc, sky_lo_hue, 0.46, 0.05);
        let mist_night = wash_tint(0x293b5a, sky_lo_hue, 0.46, 0.05);
        let mist = apply_tints(mix(mist_day, mist_night, n), s, b, 0xb2bac2, 0.78, 0.64);

        let w_top_day = mix(
            wash_tint(0x6e8599, sky_lo_hue, 0.66, 0.08),
            wash_tint(0x52687c, sky_lo_hue, 0.66, 0.08),
            rain_mood,
        );
        let w_mid_day = mix(
            wash_tint(0x344a5e, hue, 0.70, 0.085),
            wash_tint(0x25384a, hue, 0.70, 0.08),
            rain_mood,
        );
        let w_bot_day = wash_tint(0x1b2b3c, sky_hi_hue, 0.68, 0.08);

        let w_top_night = wash_tint(0x15233c, sky_lo_hue, 0.56, 0.065);
        let w_mid_night = wash_tint(0x0a1326, hue, 0.58, 0.065);
        let w_bot_night = wash_tint(0x040812, sky_hi_hue, 0.52, 0.05);

        let water_top = apply_tints(mix(w_top_day, w_top_night, n), s, b, 0x767f87, 0.80, 0.72);
        let water_mid = apply_tints(mix(w_mid_day, w_mid_night, n), s, b, 0x4c545c, 0.80, 0.74);
        let water_bot = apply_tints(mix(w_bot_day, w_bot_night, n), s, b, 0x2c3238, 0.78, 0.74);

        let wood = apply_tints(mix(0x26211d, 0x0b0b10, n), s, b, 0x33363a, 0.52, 0.55);
        let wood_lit = apply_tints(mix(0x624b35, 0x44301c, n), s, b, 0x565450, 0.50, 0.52);

        // Warm amber lantern stays golden & serene; chills slightly only under freezing Blue sleet
        let lantern_core_base = mix(0xffe4a4, 0xffd16e, n);
        let lantern_halo_base = mix(0xf0bc6e, 0xffa83e, n);
        let lantern_refl_base = mix(0xe8c17a, 0xffb74a, n);
        let lantern_core = mix(lantern_core_base, 0xd4ecff, b * 0.42);
        let lantern_halo = mix(
            apply_tints(lantern_halo_base, s, 0.0, 0xb6b2a8, 0.48, 0.0),
            0x8ec8f8,
            b * 0.52,
        );
        let lantern_refl = mix(
            apply_tints(lantern_refl_base, s, 0.0, 0xa8a69e, 0.50, 0.0),
            0x86c2f5,
            b * 0.50,
        );

        let willow_bark = apply_tints(
            mix(wash_tint(0x1f2b2f, sky_hi_hue, 0.30, 0.04), 0x070c14, n),
            s,
            b,
            0x363b40,
            0.65,
            0.60,
        );
        let willow_leaf = apply_tints(
            mix(wash_tint(0x2e4544, hue, 0.34, 0.05), 0x0f1e28, n),
            s,
            b,
            0x484f52,
            0.70,
            0.64,
        );
        let willow_tip = apply_tints(
            mix(wash_tint(0x526e6e, sky_lo_hue, 0.36, 0.05), 0x203a4b, n),
            s,
            b,
            0x626a6e,
            0.70,
            0.60,
        );

        let rain_far = apply_tints(
            mix(wash_tint(0x9fb5c9, sky_lo_hue, 0.32, 0.04), 0x435e86, n),
            s,
            b,
            0x8e969e,
            0.60,
            0.52,
        );
        let rain_near = apply_tints(
            mix(wash_tint(0xd2e3f0, sky_lo_hue, 0.26, 0.04), 0x86add8, n),
            s,
            b,
            0xb4bcc4,
            0.52,
            0.42,
        );
        let sleet = mix(0xe4f6ff, 0xb8e2ff, n * 0.32);

        let ripple_dim = mix(
            apply_tints(
                mix(wash_tint(0x96b0c6, sky_lo_hue, 0.36, 0.05), 0x4c6f9c, n),
                s,
                b,
                0x868f97,
                0.62,
                0.48,
            ),
            0x84c4f4,
            b * 0.55,
        );
        let ripple_hi = mix(
            apply_tints(mix(0xdfeef9, 0xa8ccf2, n), s, b, 0xb8c0c8, 0.55, 0.40),
            0xdaf3ff,
            b * 0.65,
        );

        Pal {
            sky_top,
            sky_mid,
            sky_hor,
            cloud,
            hill_far,
            hill_near,
            mist,
            water_top,
            water_mid,
            water_bot,
            wood,
            wood_lit,
            lantern_core,
            lantern_halo,
            lantern_refl,
            willow_bark,
            willow_leaf,
            willow_tip,
            rain_far,
            rain_near,
            sleet,
            ripple_dim,
            ripple_hi,
            fog: mix(0xb4bec7, 0x3b4a5e, n),
        }
    }

    fn spawn_drop(&mut self, dw: usize, dh: usize, tall: bool, work: f64, initial_scatter: bool) {
        let h_quad = (dh / 2).max(2);
        let horizon_py = Self::horizon_row(h_quad, tall);
        let water_dy = (horizon_py * 2) as f64;
        let lake_dh = (dh as f64 - water_dy).max(1.5);

        let r_layer = self.rng.f();
        let layer = if r_layer < 0.38 {
            0
        } else if r_layer < 0.78 {
            1
        } else {
            2
        };

        // Far drops land near the horizon; nearer drops land closer toward the viewer
        let depth_bias = match layer {
            0 => 0.08 + self.rng.f() * 0.34,
            1 => 0.24 + self.rng.f() * 0.48,
            _ => 0.48 + self.rng.f() * 0.48,
        };
        let land_y = (water_dy + depth_bias * lake_dh).min((dh as f64 - 0.4).max(water_dy));

        // Unhurried, meditative fall speed (0.35..0.95 dot/frame)
        let layer_spd = match layer {
            0 => 0.74,
            1 => 0.92,
            _ => 1.08,
        };
        let speed = (lerp(0.35, 0.84, work) * layer_spd + self.rng.f() * 0.08).clamp(0.32, 0.96);

        let margin = (dw as f64 * 0.14).max(2.0);
        let x = self.rng.f() * (dw as f64 + margin);
        let y = if initial_scatter {
            self.rng.f() * land_y
        } else {
            -self.rng.f() * 4.5
        };

        self.drops.push(Raindrop {
            x,
            y,
            land_y,
            speed,
            layer,
            phase: self.rng.f() * TAU,
        });
    }

    fn spawn_ripple(&mut self, x: f64, y: f64, water_dy: f64, dh: f64, layer: u8, calm: bool) {
        let max_ripples = ((self.dw / 6) + 3).clamp(4, 14);
        if self.ripples.len() >= max_ripples {
            return;
        }
        let lake_dh = (dh - water_dy).max(1.0);
        let depth = clamp01((y - water_dy) / lake_dh);
        let base_r = if calm {
            lerp(3.2, 6.2, depth)
        } else {
            match layer {
                0 => lerp(1.9, 3.3, depth),
                1 => lerp(2.8, 4.9, depth),
                _ => lerp(3.6, 6.6, depth),
            }
        };
        let max_r = base_r.min((self.dw as f64 * 0.24).max(2.0));
        let speed = if calm {
            0.09 + depth * 0.04
        } else {
            0.12 + depth * 0.08 + self.rng.f() * 0.03
        };
        let strength = if calm {
            0.74
        } else {
            0.46 + layer as f64 * 0.17 + depth * 0.14
        };
        self.ripples.push(Ripple {
            x,
            y,
            r: 0.45,
            max_r,
            speed,
            strength: clamp01(strength),
            echo: calm || (layer == 2 && depth > 0.35 && self.rng.f() < 0.45),
        });
    }

    /// Plot a braille dot unless the containing cell holds a warm `p.lamp` anchor.
    #[inline]
    fn safe_dot(p: &mut Painter, x: f64, y: f64, color: u32) {
        if x < 0.0 || y < 0.0 {
            return;
        }
        let xi = x as usize;
        let yi = y as usize;
        if xi >= p.dw || yi >= p.dh {
            return;
        }
        let cols = p.dw >> 1;
        if cols == 0 {
            return;
        }
        let cell = (yi >> 2) * cols + (xi >> 1);
        if p.lamps[cell] >= 0 {
            return;
        }
        p.dot(xi as f64, yi as f64, color);
    }

    /// Draw a flattened perspective ripple ellipse (`rx ≈ 2.6 * ry`) strictly on water.
    #[allow(clippy::too_many_arguments)]
    fn draw_ripple_ellipse(
        p: &mut Painter,
        cx: f64,
        cy: f64,
        rx: f64,
        water_dy: f64,
        base_col: u32,
        refl_col: u32,
        lantern_x: f64,
        alpha: f64,
        fallback_bg: u32,
    ) {
        if alpha <= 0.03 {
            return;
        }
        let ry = (rx / 2.6).max(0.28);
        if rx < 0.65 {
            if cy >= water_dy {
                let bg = p.get(cx, cy * 0.5);
                let bg_c = if bg == CLEAR { fallback_bg } else { bg };
                Self::safe_dot(p, cx, cy, mix(bg_c, base_col, alpha));
            }
            return;
        }
        let approx_perim =
            std::f64::consts::PI * (3.0 * (rx + ry) - ((3.0 * rx + ry) * (rx + 3.0 * ry)).sqrt());
        let steps = (approx_perim * 1.25).ceil().clamp(10.0, 96.0) as usize;
        for i in 0..steps {
            let ang = (i as f64 / steps as f64) * TAU;
            let dx = cx + ang.cos() * rx;
            let dy = cy + ang.sin() * ry;
            if dy < water_dy {
                continue;
            }
            // Catch subtle golden sheen when a ripple crosses the lantern's reflection pillar
            let near_pillar = clamp01(1.0 - (dx - lantern_x).abs() / 3.4);
            let tint = mix(base_col, refl_col, near_pillar * 0.58);
            // Slightly brighter front arc than distant back arc for gentle 3D perspective
            let arc_k = 0.82 + 0.18 * ang.sin();
            let bg = p.get(dx, dy * 0.5);
            let bg_c = if bg == CLEAR { fallback_bg } else { bg };
            Self::safe_dot(p, dx, dy, mix(bg_c, tint, clamp01(alpha * arc_k)));
        }
    }

    fn draw_willow(&self, p: &mut Painter, horizon_y: usize, work: f64, pal: &Pal, tall: bool) {
        let w = p.w as f64;
        let hy = horizon_y as f64;
        // Graceful slender weeping-willow bough arching gently inward from top-right
        let reach = w * if tall { 0.42 } else { 0.30 };
        let start_x = w - 0.5;
        let start_y = if tall { 1.0 } else { 0.2 };
        let drop_y = (hy * if tall { 0.16 } else { 0.28 }).clamp(1.2, (hy * 0.45).max(1.2));
        let bough_steps = (reach * 1.4).ceil().max(6.0) as usize;
        for i in 0..=bough_steps {
            let f = i as f64 / bough_steps as f64;
            let bx = start_x - reach * f;
            let by = start_y + drop_y * f.powf(1.45);
            if f < 0.52 {
                p.set(bx, by, pal.willow_bark, false);
            } else {
                Self::safe_dot(p, bx, by * 2.0, pal.willow_bark);
            }
        }

        // Calm drooping willow leaf fronds swaying in a slow meditative breeze
        let n_fronds = if w >= 72.0 {
            7usize
        } else if tall {
            6
        } else {
            5
        };
        let max_dy = (horizon_y * 2).saturating_sub(2).max(2) as f64;
        let breeze = 0.35 + work * 1.05;
        for i in 0..n_fronds {
            let fi = i as f64;
            let f = 0.10 + (fi / n_fronds.saturating_sub(1).max(1) as f64) * 0.86;
            let root_x = start_x - reach * f;
            let root_dy = (start_y + drop_y * f.powf(1.45)) * 2.0;
            let len_frac = if tall {
                0.38 + hash1(fi * 29.0 + self.seed) * 0.40 - f * 0.12
            } else {
                0.42 + hash1(fi * 29.0 + self.seed) * 0.34 - f * 0.14
            };
            let frond_len = ((max_dy - root_dy) * len_frac.clamp(0.18, 0.78)).max(2.0);
            let steps = frond_len.ceil() as usize;
            let phase = self.sway_t * 0.62 + fi * 0.95 + self.seed;
            for s in 1..=steps {
                let sf = s as f64 / steps.max(1) as f64;
                let sway = (phase - sf * 1.25).sin() * sf.powf(1.55) * breeze * (1.0 + fi * 0.08);
                let wind_bias = -work * 0.85 * sf.powf(1.6);
                let lx = root_x + sway + wind_bias;
                let ly = root_dy + s as f64;
                if ly >= max_dy {
                    break;
                }
                // Delicate intermittent leaf pairs so fronds stay airy and lacy
                let col = if sf > 0.72 {
                    pal.willow_tip
                } else {
                    pal.willow_leaf
                };
                let bg = p.get(lx, ly * 0.5);
                let bg_c = if bg == CLEAR { pal.sky_mid } else { bg };
                let alpha = lerp(0.86, 0.54, sf) * (1.0 - self.k_smoke * 0.35);
                Self::safe_dot(p, lx, ly, mix(bg_c, col, alpha));
                if s % 3 == 0 && sf > 0.22 && sf < 0.86 && (tall || p.w >= 64) {
                    let side = if (s + i) % 2 == 0 { -0.8 } else { 0.8 };
                    Self::safe_dot(
                        p,
                        lx + side,
                        ly + 0.4,
                        mix(bg_c, pal.willow_tip, alpha * 0.7),
                    );
                }
            }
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
        let horizon_y = Self::horizon_row(p.h, d.tall);
        let hy = horizon_y as f64;
        let water_h = p.h.saturating_sub(horizon_y).max(1) as f64;
        let water_dy = (horizon_y * 2) as f64;
        let fog_k = self.k_smoke;

        // 1. Lush, uninterrupted vertical twilight mist gradient + subtle drifting cloud veil
        for y in 0..horizon_y {
            let fy = y as f64 / (hy - 1.0).max(1.0);
            let row_base = if fy < 0.50 {
                mix(pal.sky_top, pal.sky_mid, (fy / 0.50).powf(0.95))
            } else {
                mix(pal.sky_mid, pal.sky_hor, ((fy - 0.50) / 0.50).powf(0.88))
            };
            let cloud_band = (-((fy - 0.34) / 0.28).powi(2)).exp();
            for x in 0..p.w {
                let xf = x as f64;
                let nx = xf / w.max(1.0);
                // Gentle pale atmospheric break near the far mountain valley
                let valley_glow = (-((nx - 0.55) / 0.34).powi(2)).exp() * fy.powf(1.25) * 0.16;
                let mut col = mix(row_base, pal.sky_hor, valley_glow * (1.0 - fog_k * 0.5));
                // Slow drifting rain-cloud veil across upper/mid sky
                let c1 = noise1(
                    xf * 0.08 + self.drift_t * 0.14 + y as f64 * 0.45,
                    self.seed + 5.0,
                );
                let c2 = (nx * 5.2 - self.drift_t * 0.08 + fy * 2.4).sin() * 0.5 + 0.5;
                let veil = smoothstep(0.46, 0.88, c1 * 0.65 + c2 * 0.35)
                    * cloud_band
                    * (0.14 + work * 0.10 + fog_k * 0.22);
                if veil > 0.01 {
                    col = mix(col, pal.cloud, veil);
                }
                p.set(xf, y as f64, col, false);
            }
        }

        // 2. Soft misty night stars peeking ONLY during calm near-idle mist (work < 0.15)
        if d.night > 0.12 && work < 0.15 && fog_k < 0.65 && horizon_y >= 3 {
            let star_lim = ((hy * 0.58).floor() as usize).max(1);
            let cloud_dim = clamp01(0.34 + (work / 0.15) * 0.66 + fog_k * 0.72);
            draw_night_sky(
                p, d.columns, d.rows, d.tall, star_lim, d.night, d.t, self.seed, false, cloud_dim,
            );
        }

        // 3. Two soft layered distant mountain/hill silhouettes dissolving into valley haze
        for x in 0..p.w {
            let xf = x as f64;
            let far_y = self.far_ridge_y(xf, w, hy, d.tall);
            let near_y = self.near_ridge_y(xf, w, hy, d.tall);
            for y in 0..horizon_y {
                let yf = y as f64 + 0.5;
                if yf >= far_y {
                    let depth = clamp01((yf - far_y) / (hy - far_y).max(0.8));
                    // Lower slope dissolves into luminous valley mist
                    let haze = lerp(0.18, 0.78, depth.powf(0.85));
                    let far_c = mix(pal.hill_far, pal.mist, clamp01(haze + fog_k * 0.45));
                    let cov = clamp01((yf - far_y) * 1.45);
                    blend_px(p, xf, y as f64, far_c, cov * (1.0 - fog_k * 0.38), false);
                }
                if yf >= near_y {
                    let depth = clamp01((yf - near_y) / (hy - near_y).max(0.8));
                    let haze = lerp(0.06, 0.52, depth.powf(1.2));
                    let near_c = mix(pal.hill_near, pal.mist, clamp01(haze + fog_k * 0.52));
                    let cov = clamp01((yf - near_y) * 1.55);
                    blend_px(p, xf, y as f64, near_c, cov * (1.0 - fog_k * 0.25), false);
                }
            }
        }

        // 4. Thin calm shoreline mist veil (deepens into lush low mountain fog on Smoke tint)
        let fog_rows = if horizon_y == 0 {
            0
        } else if fog_k > 0.04 {
            ((hy * (0.28 + fog_k * 0.42)).ceil() as usize).clamp(1, horizon_y)
        } else {
            usize::from(horizon_y >= 5) + usize::from(horizon_y >= 12)
        };
        if fog_rows > 0 {
            let fog_start = horizon_y.saturating_sub(fog_rows);
            for y in fog_start..horizon_y {
                let fy = (y - fog_start + 1) as f64 / fog_rows.max(1) as f64;
                for x in 0..p.w {
                    let xf = x as f64;
                    let wisp = noise1(
                        xf * 0.11 - self.drift_t * 0.18 + y as f64 * 0.6,
                        self.seed + 71.0,
                    );
                    let base_mist = fy.powf(1.6) * (0.16 + 0.12 * wisp);
                    let smoke_mist = fog_k * fy.powf(0.95) * (0.42 + 0.34 * wisp);
                    let mist_col = mix(pal.mist, pal.fog, fog_k * 0.72);
                    blend_px(
                        p,
                        xf,
                        y as f64,
                        mist_col,
                        clamp01(base_mist + smoke_mist),
                        false,
                    );
                }
            }
        }

        // 5. Mirror-still lake water gradient + soft inverted hill reflection
        let refl_clarity = (1.0 - fog_k * 0.62) * (1.0 - work * 0.18);
        for y in horizon_y..p.h {
            let ry_idx = y - horizon_y;
            let wy = ry_idx as f64 / (water_h - 1.0).max(1.0);
            let row_col = if wy < 0.44 {
                mix(pal.water_top, pal.water_mid, (wy / 0.44).powf(0.90))
            } else {
                mix(
                    pal.water_mid,
                    pal.water_bot,
                    ((wy - 0.44) / 0.56).powf(0.92),
                )
            };
            let wob = (ry_idx as f64 * 1.15 + self.drift_t * 0.65).sin() * (0.20 + work * 0.60);
            let mirror_sky_y = hy - (ry_idx as f64 + 0.5) * 0.90;
            for x in 0..p.w {
                let xf = x as f64;
                let mut col = row_col;
                if mirror_sky_y >= 0.0 {
                    let sx = (xf + wob).clamp(0.0, (w - 1.0).max(0.0));
                    let near_y = self.near_ridge_y(sx, w, hy, d.tall);
                    let far_y = self.far_ridge_y(sx, w, hy, d.tall);
                    let fade = (1.0 - wy * 0.78) * refl_clarity;
                    if mirror_sky_y >= near_y {
                        col = mix(col, pal.hill_near, 0.36 * fade);
                    } else if mirror_sky_y >= far_y {
                        col = mix(col, pal.hill_far, 0.22 * fade);
                    }
                }
                // Delicate liquid horizon meniscus sheen along the waterline
                if ry_idx == 0 {
                    let sheen = 0.22 + 0.10 * (xf * 0.24 + self.drift_t * 0.3).sin();
                    col = mix(col, pal.mist, sheen * (1.0 - d.night * 0.25));
                }
                // Low lake fog settling gently over upper water under Smoke tint
                if fog_k > 0.04 && wy < 0.65 {
                    let fk = fog_k * (1.0 - wy / 0.65).powf(1.2);
                    let n_fog = noise1(xf * 0.12 + self.drift_t * 0.16, self.seed + 93.0);
                    col = mix(col, pal.fog, clamp01(fk * (0.34 + 0.24 * n_fog)));
                }
                p.set(xf, y as f64, col, false);
            }
        }

        // 6. Companions: distant glowing floating paper lanterns / tiny shore lights + reflections
        let cap = self.crew.capacity.max(1) as f64;
        for m in &self.crew.mates {
            let frac = 0.43 + ((m.slot as f64 + 0.5) / cap) * 0.44;
            let cx = (w * frac).round().clamp(3.0, (w - 2.0).max(3.0));
            let is_cottage = m.slot % 2 == 1 && horizon_y >= 3;
            let cy = if is_cottage {
                horizon_y.saturating_sub(1) as f64
            } else {
                hy + if p.h > horizon_y + 2 { 0.4 } else { 0.0 }
            };
            let mc = companion_color(m.slot, m.seed);
            let is_fail = failed(Some(m));
            let is_rest = resting(Some(m));
            let pulse_on = beckon(m, d.t);
            let (light_c, strength) = if is_fail {
                (0x7c848e, 0.48)
            } else if m.waiting {
                if pulse_on {
                    (0xffe88a, 0.96)
                } else {
                    (mix(pal.mist, mc, 0.45), 0.36)
                }
            } else if is_rest {
                (mix(0xd99e4e, mc, 0.28), 0.44)
            } else {
                (mix(0xffd888, mc, 0.46), 0.86)
            };
            let vis = clamp01(m.here * strength * (1.0 - fog_k * 0.35));
            let base_bg = p.get(cx, cy);
            let bg_c = if base_bg == CLEAR {
                pal.water_top
            } else {
                base_bg
            };
            let final_c = mix(bg_c, light_c, vis * (0.76 + 0.24 * d.night));

            if !is_fail && vis > 0.2 {
                soft_orb(
                    p,
                    cx,
                    cy,
                    1.6 + d.night * 1.1,
                    light_c,
                    vis * (0.18 + 0.20 * d.night),
                    d.night > 0.3,
                );
            }
            if is_fail {
                p.set(cx, cy, final_c, true);
            } else {
                p.lamp(cx, cy, final_c);
            }

            // Gentle vertical shimmering reflection stripe beneath each distant companion light
            let refl_len = (water_h
                * if is_fail {
                    0.16
                } else if is_rest {
                    0.26
                } else {
                    0.46
                })
            .clamp(1.0, if d.tall { 14.0 } else { 7.0 });
            let steps = refl_len.ceil() as usize;
            let start_ry = horizon_y + usize::from(!is_cottage);
            for s in 0..steps {
                let ry = start_ry + s;
                if ry >= p.h {
                    break;
                }
                let sf = s as f64 / refl_len.max(1.0);
                let shimmer =
                    0.60 + 0.40 * (s as f64 * 1.8 - self.drift_t * 0.9 + m.seed * TAU).sin();
                let ra =
                    vis * (1.0 - sf).powf(1.35) * shimmer * (0.34 + 0.34 * d.night) * refl_clarity;
                let rx = cx
                    + (s as f64 * 1.2 + self.drift_t * 0.7 + m.seed * 9.0).sin()
                        * (0.18 + work * 0.28);
                blend_px(p, rx, ry as f64, light_c, ra, false);
            }
        }

        // 7. Lone glowing warm lantern on a tiny wooden dock (left-of-center, x ≈ w * 0.22)
        let lantern_x = (w * 0.22).round().clamp(2.0, (w - 3.0).max(2.0));
        let post_h = if horizon_y >= 32 {
            4usize
        } else if horizon_y >= 14 {
            3
        } else if horizon_y >= 6 {
            2
        } else {
            1
        };
        let lantern_y = horizon_y.saturating_sub(post_h) as f64;
        let breathe = 0.88 + 0.12 * (d.t * 0.042 + self.seed).sin();
        let halo_r = (if d.tall {
            w * 0.17
        } else {
            w.min(h * 2.4) * 0.18
        })
        .clamp(2.4, 8.2);
        let halo_alpha = (0.28 + 0.36 * d.night) * breathe * (1.0 - fog_k * 0.24);

        // Soft radial amber halo glowing into the misty rain + warm backlit night dock haze
        soft_orb(
            p,
            lantern_x,
            lantern_y,
            halo_r,
            pal.lantern_halo,
            halo_alpha,
            d.night > 0.25,
        );
        if d.night > 0.15 {
            soft_orb(
                p,
                lantern_x,
                hy - 0.4,
                halo_r * 0.85,
                pal.lantern_halo,
                d.night * 0.22 * breathe * (1.0 - fog_k * 0.30),
                true,
            );
        }

        // Long, tranquil, softly shimmering vertical golden reflection pillar in the dark water
        let refl_max_rows = (water_h * (0.80 + 0.16 * d.night)).max(1.0);
        let refl_end = (horizon_y + refl_max_rows.ceil() as usize).min(p.h);
        for y in horizon_y..refl_end {
            let dy = (y - horizon_y) as f64;
            let rf = dy / refl_max_rows.max(1.0);
            let fade = (1.0 - rf * 0.88).powf(1.15);
            let sway = (dy * 1.05 - self.drift_t * 0.78 + self.seed).sin()
                * (0.16 + rf * (0.38 + work * 0.62));
            let band = 0.56
                + 0.44
                    * (dy * 1.85 + self.drift_t * 1.15 + self.seed * 2.0).cos()
                    * (0.65 + 0.35 * (dy * 0.55 - self.drift_t * 0.4).sin());
            let core_a =
                clamp01(fade * band * breathe * (0.52 + 0.40 * d.night) * (1.0 - fog_k * 0.42));
            let rx = lantern_x + sway;
            let refl_c = mix(pal.lantern_refl, pal.lantern_core, (1.0 - rf) * 0.42 * band);
            if d.night > 0.35 {
                add_px(p, rx, y as f64, refl_c, core_a * 0.85);
            } else {
                blend_px(p, rx, y as f64, refl_c, core_a, false);
            }
            // Soft flanking liquid shimmer wings
            let spread = 1.0 + rf * (0.65 + work * 0.55);
            let wing_a = core_a * (0.38 + 0.16 * d.night);
            blend_px(
                p,
                rx - spread * 0.85,
                y as f64,
                pal.lantern_halo,
                wing_a,
                false,
            );
            blend_px(
                p,
                rx + spread * 0.85,
                y as f64,
                pal.lantern_halo,
                wing_a,
                false,
            );
            if p.w >= 44 && (rf > 0.25 || d.night > 0.4) {
                let outer_a = core_a * 0.16;
                blend_px(
                    p,
                    rx - spread * 1.65,
                    y as f64,
                    pal.lantern_halo,
                    outer_a,
                    false,
                );
                blend_px(
                    p,
                    rx + spread * 1.65,
                    y as f64,
                    pal.lantern_halo,
                    outer_a,
                    false,
                );
            }
        }

        // Tiny wooden dock extending quietly from the left edge out to the lantern
        let dock_tip = (lantern_x + if p.w >= 44 { 2.0 } else { 1.0 }).min((w - 2.0).max(1.0));
        let dock_y = hy.min((h - 1.0).max(0.0));
        let mut dx_px = 0.0;
        while dx_px <= dock_tip {
            let near_l = clamp01(1.0 - (dx_px - lantern_x).abs() / 3.2);
            let plank = mix(
                pal.wood,
                pal.wood_lit,
                near_l * (0.48 + 0.32 * d.night) * breathe,
            );
            p.set(dx_px, dock_y, plank, true);
            dx_px += 1.0;
        }
        // Dark wooden pilings + faint shadow reflection under the jetty
        let post_step = if dock_tip >= 8.0 { 4.0 } else { 3.0 };
        let mut px_post = (dock_tip - 1.0).max(1.0);
        while px_post >= 1.0 {
            if horizon_y + 1 < p.h {
                blend_px(p, px_post, dock_y + 1.0, pal.wood, 0.78, false);
            }
            if horizon_y + 2 < p.h && p.h >= 12 {
                blend_px(p, px_post, dock_y + 2.0, pal.wood, 0.36, false);
            }
            px_post -= post_step;
        }
        // Slender wooden lantern post & tiny peaked eaves cap on taller frames
        for py in (lantern_y as usize + 1)..horizon_y {
            let lit = if py == lantern_y as usize + 1 {
                0.45
            } else {
                0.15
            };
            p.set(lantern_x, py as f64, mix(pal.wood, pal.wood_lit, lit), true);
        }
        if horizon_y >= 8 && lantern_y >= 1.0 {
            p.set(lantern_x, lantern_y - 1.0, pal.wood, true);
        }
        // Exempt warm lantern core
        let core_col = mix(pal.lantern_halo, pal.lantern_core, 0.55 + 0.45 * breathe);
        p.lamp(lantern_x, lantern_y, core_col);

        // 8. Expanding flattened perspective ripple ellipses (`rx ≈ 2.6 * ry`) on the lake
        for rp in &self.ripples {
            let prog = clamp01(rp.r / rp.max_r.max(0.4));
            let fade = (1.0 - prog).powf(1.45);
            let alpha = rp.strength * fade * (0.72 + 0.22 * d.night) * (1.0 - fog_k * 0.38);
            let rcol = mix(pal.ripple_dim, pal.ripple_hi, (1.0 - prog) * 0.75);
            Self::draw_ripple_ellipse(
                p,
                rp.x,
                rp.y,
                rp.r,
                water_dy,
                rcol,
                pal.lantern_refl,
                lantern_x,
                alpha,
                pal.water_mid,
            );
            if rp.echo && rp.r > 2.8 {
                Self::draw_ripple_ellipse(
                    p,
                    rp.x,
                    rp.y,
                    rp.r * 0.56,
                    water_dy,
                    pal.ripple_dim,
                    pal.lantern_refl,
                    lantern_x,
                    alpha * 0.50,
                    pal.water_mid,
                );
            }
        }

        // 9. Calm, sparse slanted braille rain threads — or hushed pale drifting sleet under Blue
        let sleet_mode = self.k_blue > 0.35;
        let slant = -(0.18 + work * 0.06);
        let lantern_dy = lantern_y * 2.0;
        for dr in &self.drops {
            if dr.y < 0.0 || dr.y > dr.land_y {
                continue;
            }
            let bg = p.get(dr.x, dr.y * 0.5);
            let bg_c = if bg == CLEAR { pal.sky_mid } else { bg };
            // Catch a whisper of golden light when falling close to the dock lantern
            let ldx = dr.x - lantern_x;
            let ldy = dr.y - lantern_dy;
            let warm_catch = clamp01(1.0 - (ldx * ldx + ldy * ldy).sqrt() / (halo_r * 1.8));

            if sleet_mode {
                let fx = dr.x + (self.drift_t * 0.85 + dr.phase).sin() * 0.55;
                let a = match dr.layer {
                    0 => 0.42,
                    1 => 0.64,
                    _ => 0.84,
                } * (1.0 - fog_k * 0.25);
                let col = mix(pal.sleet, pal.lantern_core, warm_catch * 0.25);
                Self::safe_dot(p, fx, dr.y, mix(bg_c, col, a));
                continue;
            }

            let thread_len: usize = if work < 0.42 {
                if dr.layer == 2 {
                    2
                } else {
                    1
                }
            } else if dr.layer == 0 {
                2
            } else if dr.layer == 2 && work > 0.68 {
                3
            } else {
                2
            };
            let base_c = match dr.layer {
                0 => pal.rain_far,
                1 => mix(pal.rain_far, pal.rain_near, 0.52),
                _ => pal.rain_near,
            };
            let lit_c = mix(
                base_c,
                pal.lantern_core,
                warm_catch * (0.38 + 0.25 * d.night),
            );
            let base_a = match dr.layer {
                0 => 0.34 + work * 0.14,
                1 => 0.50 + work * 0.18,
                _ => 0.68 + work * 0.20,
            } * (1.0 - fog_k * 0.32);

            for s in 0..thread_len {
                let sf = s as f64;
                let tx = dr.x - slant * sf;
                let ty = dr.y - sf;
                if ty < 0.0 || ty > dr.land_y {
                    continue;
                }
                let head_k = if s == 0 {
                    1.0
                } else {
                    1.0 - sf / (thread_len as f64 + 0.5)
                };
                let tbg = p.get(tx, ty * 0.5);
                let tbg_c = if tbg == CLEAR { bg_c } else { tbg };
                Self::safe_dot(p, tx, ty, mix(tbg_c, lit_c, clamp01(base_a * head_k)));
            }
        }

        // 10. Slender dark weeping-willow branch & swaying braille leaf fronds on w >= 34
        if p.w >= 34 && horizon_y >= 5 {
            self.draw_willow(p, horizon_y, work, &pal, d.tall);
        }
    }
}

impl Scene for Rain {
    fn dials(&mut self) -> &mut Dials {
        &mut self.ps.dials
    }

    fn ensure(&mut self, columns: usize, rows: usize) {
        let changed = self.ps.ensure(columns, rows);
        let (dw, dh) = (columns * 2, rows * 4);
        if changed || dw != self.dw || dh != self.dh {
            self.reset_size(dw, dh);
        }
    }

    fn step(&mut self) {
        let d = self.ps.step();
        let (dw, dh) = (d.columns * 2, d.rows * 4);
        if dw != self.dw || dh != self.dh {
            self.reset_size(dw, dh);
        }
        if dw == 0 || dh == 0 {
            return;
        }
        let work = work_factor(&self.ps.dials, d.level);
        self.crew
            .update(&self.ps.dials.agents, self.ps.dials.coverage_boost);
        self.k_smoke = ease_tint(self.k_smoke, d.tint == Tint::Smoke);
        self.k_blue = ease_tint(self.k_blue, d.tint == Tint::Blue);

        let rest = self.ps.dials.at_rest();
        self.drift_t += if rest { 0.025 } else { 0.036 + work * 0.044 };
        self.sway_t += if rest { 0.026 } else { 0.042 + work * 0.056 };

        let h_quad = (d.rows * 2).max(2);
        let horizon_py = Self::horizon_row(h_quad, d.tall);
        let water_dy = (horizon_py * 2) as f64;
        let dh_f = dh as f64;
        let dw_f = dw as f64;

        // Generously spaced, contemplative drop budget so the misty lake always breathes
        let area = (dw * dh) as f64;
        let density = lerp(0.0022, 0.0085, work);
        let target_drops = if rest {
            0usize
        } else {
            (area * density).round().clamp(3.0, 44.0) as usize
        };

        if !rest && !self.seeded_shower {
            for _ in 0..target_drops {
                self.spawn_drop(dw, dh, d.tall, work, true);
            }
            self.seeded_shower = true;
        } else if rest {
            self.seeded_shower = false;
        }

        // Advance active drops; spawn an elliptical ripple whenever one lands on the water
        let sleet_slow = lerp(1.0, 0.44, self.k_blue);
        let slant = -(0.18 + work * 0.06) * lerp(1.0, 0.35, self.k_blue);
        let mut landed: Vec<(f64, f64, u8)> = Vec::new();
        for dr in &mut self.drops {
            let step_y = dr.speed * sleet_slow;
            dr.y += step_y;
            dr.x += step_y * slant;
            if dr.y >= dr.land_y && dr.x >= 0.5 && dr.x < dw_f - 0.5 {
                landed.push((dr.x, dr.land_y, dr.layer));
            }
        }
        self.drops.retain(|dr| dr.y < dr.land_y && dr.x > -6.0);

        for (lx, ly, layer) in landed {
            let chance = if self.k_blue > 0.45 {
                0.55
            } else if work > 0.65 {
                0.68
            } else {
                0.88
            };
            if self.rng.f() < chance {
                self.spawn_ripple(lx, ly, water_dy, dh_f, layer, false);
            }
        }

        // Replenish rain gently when active (never spawn a sheet at rest)
        if !rest && self.drops.len() < target_drops {
            let deficit = target_drops - self.drops.len();
            let max_add = if work > 0.65 { 2 } else { 1 };
            let add_prob = 0.28 + work * 0.52;
            for _ in 0..deficit.min(max_add) {
                if self.rng.f() < add_prob {
                    self.spawn_drop(dw, dh, d.tall, work, false);
                }
            }
        }

        // At rest: one occasional slow delicate ripple ring expanding across mirror-calm water
        if rest {
            self.idle_ripple_cd -= 1.0;
            if self.idle_ripple_cd <= 0.0 && self.ripples.is_empty() {
                let rx = dw_f * (0.28 + self.rng.f() * 0.52);
                let lake_dh = (dh_f - water_dy).max(1.5);
                let ry = (water_dy + lake_dh * (0.28 + self.rng.f() * 0.52))
                    .min((dh_f - 0.5).max(water_dy));
                self.spawn_ripple(rx, ry, water_dy, dh_f, 1, true);
                self.idle_ripple_cd = 48.0 + self.rng.f() * 34.0;
            }
        }

        // Slowly expand and gently fade existing water ripples
        for rp in &mut self.ripples {
            rp.r += rp.speed;
        }
        self.ripples.retain(|rp| rp.r < rp.max_r);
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
