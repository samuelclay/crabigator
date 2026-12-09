//! Waterfall: silky smooth full-screen mossy slate canyon gorge and double rainbow.
//! Features a drifting cloud sky (stars and glowing moon at night), multi-tiered
//! wet sedimentary canyon amphitheater with mossy ledges, accent wildflowers,
//! and swaying hanging ivy vines, a painted arched Japanese torii footbridge with
//! warm lantern posts reflected vertically in the plunge pool, up to 5 cleanly
//! separated silky continuous laminar cascade chutes (or Angel-Falls twin fanned
//! step-ledges in tall mode), smooth concentric elliptical pool ripples, rolling
//! volumetric mist, curved prismatic double rainbow (pale moonbow at night),
//! daylight fluttering butterflies / night golden fireflies, companion folded
//! paper boats, and leaping silver salmon.

use std::f64::consts::{PI, TAU};

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, finished, resting, Crew};
use crate::flow::night::{moon_pixel, NIGHT_HORIZON, NIGHT_ZENITH};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, clamp01, hash1, mix, noise1, noise2, ramp_at, smoothstep};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, blend_px, companion_color, custom_def, draw_night_sky,
    ease_tint, hero_tint, lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("waterfall", 185.0, |seed| Box::new(Waterfall::new(seed)));

const RAINBOW: [u32; 6] = [0xff4b4b, 0xffa036, 0xffe84a, 0x44e274, 0x42baff, 0x9e6eff];
const BUTTERFLY_HUES: [u32; 4] = [0xffe066, 0xff9ec4, 0x8ce8ff, 0xfff8e6];

#[derive(Clone, Copy)]
struct Plunge {
    cx: f64,
    hw: f64,
    weight: f64,
}

#[derive(Clone, Debug)]
struct MistDrop {
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    life: f64,
}

#[derive(Debug)]
struct Waterfall {
    ps: PixelScene,
    seed: f64,
    rng: Rng,
    crew: Crew,
    /// Continuous vertical laminar cascade phase.
    flow_t: f64,
    /// Smooth ambient pool ripple, vine sway, cloud, butterfly & firefly clock.
    amb_t: f64,
    /// Slow cloud drift clock.
    cloud_t: f64,
    /// Smoothed flow intensity (0..1) so chutes open gradually.
    surge: f64,
    k_smoke: f64,
    k_blue: f64,
    drops: Vec<MistDrop>,
}

struct Pal {
    sky_top: u32,
    sky_bot: u32,
    cloud_hi: u32,
    cloud_sh: u32,
    ridge: u32,
    cliff_dark: u32,
    cliff_mid: u32,
    cliff_hi: u32,
    cliff_wet: u32,
    moss_dark: u32,
    moss_mid: u32,
    moss_hi: u32,
    vine: u32,
    vine_hi: u32,
    water_deep: u32,
    water_mid: u32,
    water_hi: u32,
    water_foam: u32,
    pool_top: u32,
    pool_mid: u32,
    pool_bot: u32,
    pool_ice: u32,
    mist: u32,
    bridge_dark: u32,
    bridge: u32,
    bridge_hi: u32,
    flower: u32,
    flower_hi: u32,
    lantern: u32,
    firefly: u32,
    moonbow: u32,
    ice_hi: u32,
    ice_mid: u32,
    snow_hi: u32,
    snow_sh: u32,
    drizzle: u32,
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

/// Place a braille dot only on cells clear of crisp `keep` quadrant silhouettes.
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

/// Elliptical perspective braille ring using `safe_dot`.
fn safe_ellipse_ring(p: &mut Painter, cx: f64, cy_dot: f64, rx: f64, ry_dot: f64, color: u32) {
    let steps = (rx.max(ry_dot) * TAU * 1.4).ceil().max(10.0) as usize;
    for i in 0..steps {
        let ang = i as f64 / steps as f64 * TAU;
        safe_dot(p, cx + ang.cos() * rx, cy_dot + ang.sin() * ry_dot, color);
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
        (-0.50, 0.16, 0.56, 0.72),
        (0.0, -0.06, 0.68, 1.0),
        (0.52, 0.18, 0.52, 0.68),
    ];
    let y_max = sky_limit.min(p.h);
    let x0 = (cx - rx * 1.12).floor().max(0.0) as usize;
    let x1 = ((cx + rx * 1.12).ceil() as usize).min(p.w);
    let y0 = (cy - ry * 1.08).floor().max(0.0) as usize;
    let y1 = ((cy + ry * 0.90).ceil() as usize).min(y_max);
    for y in y0..y1 {
        let yf = y as f64 + 0.5;
        if yf > cy + ry * 0.52 {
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
                let col = if yf >= cy + ry * 0.16 || best_ny > 0.28 {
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

impl Waterfall {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 53.0 + 7.0),
            crew: Crew::new(4, 28.0, 32.0),
            flow_t: seed * 3.1,
            amb_t: seed * 1.4,
            cloud_t: seed * 4.7,
            surge: 0.0,
            k_smoke: 0.0,
            k_blue: 0.0,
            drops: Vec::new(),
        }
    }

    fn palette(&self, d: &PixelDials, work: f64) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let water_hue = hue.map(|h| shift_hue(h, 20.0));
        let sky_hue = hue.map(|h| shift_hue(h, -18.0));
        let mist_hue = hue.map(|h| shift_hue(h, -34.0));
        let moss_hue = hue.map(|h| shift_hue(h, -50.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;
        let mood = smoothstep(0.0, 0.85, work);

        // Warm golden morning idle -> vibrant crisp sunlit sky at peak.
        let sky_top_day = wash_tint(mix(0x5b92ce, 0x2e98e2, mood), sky_hue, 0.56, 0.11);
        let sky_bot_day = wash_tint(mix(0xf7d2a8, 0xc8eefc, mood), sky_hue, 0.50, 0.09);
        let sky_top = mix(sky_top_day, wash_tint(NIGHT_ZENITH, sky_hue, 0.46, 0.05), n);
        let sky_bot = mix(
            sky_bot_day,
            wash_tint(mix(NIGHT_HORIZON, 0x162642, 0.55), sky_hue, 0.48, 0.06),
            n,
        );

        let cloud_hi = mix(mix(0xfff4e6, 0xffffff, mood), 0x3b4964, n);
        let cloud_sh = mix(
            wash_tint(mix(0xdfd0c4, 0xc8e2f4, mood), sky_hue, 0.46, 0.05),
            0x222e46,
            n,
        );
        let ridge = mix(
            wash_tint(mix(0x8fa6b8, 0x70a8be, mood), water_hue, 0.50, 0.07),
            0x121c30,
            n,
        );

        let cliff_dark = mix(
            wash_tint(0x1b252e, water_hue, 0.46, 0.05),
            0x090e18,
            n * 0.80,
        );
        let cliff_mid = mix(
            wash_tint(0x32424d, water_hue, 0.46, 0.06),
            0x131d2d,
            n * 0.78,
        );
        let cliff_hi = mix(
            wash_tint(0x526470, water_hue, 0.46, 0.07),
            0x233349,
            n * 0.74,
        );
        let cliff_wet = mix(
            wash_tint(0x3e5566, water_hue, 0.50, 0.08),
            0x1a2c44,
            n * 0.74,
        );

        let moss_dark = mix(
            wash_tint(0x1b5c34, moss_hue, 0.48, 0.09),
            0x081e1c,
            n * 0.80,
        );
        let moss_mid = mix(
            wash_tint(0x318448, moss_hue, 0.48, 0.11),
            0x0f322c,
            n * 0.78,
        );
        let moss_hi = mix(
            wash_tint(0x5cc264, moss_hue, 0.48, 0.14),
            0x1d4e42,
            n * 0.76,
        );
        let vine = mix(
            wash_tint(0x2d8a48, moss_hue, 0.48, 0.11),
            0x0d2f2a,
            n * 0.78,
        );
        let vine_hi = mix(
            wash_tint(0x6ad66e, moss_hue, 0.48, 0.14),
            0x215849,
            n * 0.74,
        );

        let water_deep = mix(
            wash_tint(0x1f829c, water_hue, 0.60, 0.11),
            0x1d3f62,
            n * 0.74,
        );
        let water_mid = mix(
            wash_tint(0x46c0d4, water_hue, 0.62, 0.12),
            0x3b6c94,
            n * 0.70,
        );
        let water_hi = mix(
            wash_tint(0xb2f0f8, water_hue, 0.54, 0.09),
            0x8cb8dc,
            n * 0.62,
        );
        let water_foam = mix(
            wash_tint(0xf4fcff, mist_hue, 0.24, 0.04),
            0xcce0f4,
            n * 0.48,
        );

        let pool_top = mix(
            wash_tint(0x1ba69e, water_hue, 0.62, 0.12),
            0x0f304a,
            n * 0.80,
        );
        let pool_mid = mix(
            wash_tint(0x117476, water_hue, 0.60, 0.11),
            0x091f34,
            n * 0.82,
        );
        let pool_bot = mix(
            wash_tint(0x09444c, water_hue, 0.58, 0.10),
            0x04101e,
            n * 0.84,
        );
        let mist = mix(
            wash_tint(0xe6f9ff, mist_hue, 0.48, 0.07),
            0x6c90b8,
            n * 0.58,
        );

        // Hero painted arched Japanese torii footbridge & ledge wildflowers (`hero_tint` 0.21)
        let bridge_base = hero_tint(0xe04632, hue, 0.21);
        let bridge_dark = mix(bridge_base, 0x1a0b0e, lerp(0.36, 0.56, n));
        let bridge = mix(bridge_base, mix(bridge_base, 0x121828, 0.36), n);
        let bridge_hi = mix(bridge_base, 0xfff0da, 0.38 * (1.0 - n * 0.38));
        let flower = hero_tint(0xff7ca8, hue.map(|h| shift_hue(h, -26.0)), 0.20);
        let flower_hi = mix(flower, 0xfff6fa, 0.46);

        let at = |c: u32, sa: f64, ba: f64| apply_tints(c, s, b, 0x70614c, sa, ba);
        Pal {
            sky_top: at(sky_top, 0.78, 0.66),
            sky_bot: at(sky_bot, 0.80, 0.64),
            cloud_hi: at(cloud_hi, 0.74, 0.42),
            cloud_sh: at(cloud_sh, 0.76, 0.50),
            ridge: at(ridge, 0.76, 0.64),
            cliff_dark: at(cliff_dark, 0.64, 0.72),
            cliff_mid: at(cliff_mid, 0.64, 0.74),
            cliff_hi: at(cliff_hi, 0.64, 0.74),
            cliff_wet: at(cliff_wet, 0.64, 0.78),
            moss_dark: at(moss_dark, 0.74, 0.72),
            moss_mid: at(moss_mid, 0.74, 0.72),
            moss_hi: at(moss_hi, 0.74, 0.70),
            vine: at(vine, 0.74, 0.72),
            vine_hi: at(vine_hi, 0.74, 0.68),
            water_deep: at(water_deep, 0.82, 0.80),
            water_mid: at(water_mid, 0.84, 0.78),
            water_hi: at(water_hi, 0.80, 0.70),
            water_foam: at(water_foam, 0.78, 0.44),
            pool_top: at(pool_top, 0.84, 0.80),
            pool_mid: at(pool_mid, 0.84, 0.82),
            pool_bot: at(pool_bot, 0.82, 0.84),
            pool_ice: mix(0xc6ecff, 0x3b5c82, n * 0.62),
            mist: at(mist, 0.74, 0.56),
            bridge_dark: at(bridge_dark, 0.52, 0.54),
            bridge: at(bridge, 0.48, 0.50),
            bridge_hi: at(bridge_hi, 0.48, 0.46),
            flower: at(flower, 0.66, 0.62),
            flower_hi: at(flower_hi, 0.64, 0.58),
            lantern: if b > 0.01 {
                mix(0xffd266, 0xa8e8ff, b * 0.50)
            } else {
                0xffd266
            },
            firefly: 0xffe87a,
            moonbow: at(wash_tint(0xcce2f8, mist_hue, 0.46, 0.07), 0.70, 0.56),
            ice_hi: mix(0xf0fbff, 0xb8d4f0, n * 0.48),
            ice_mid: mix(0x6ac8ff, 0x386ca6, n * 0.52),
            snow_hi: mix(0xf6fbff, 0xbcd2ea, n * 0.52),
            snow_sh: mix(0xc4e2f5, 0x5c7698, n * 0.54),
            drizzle: mix(0xa29682, 0x5a564e, n * 0.55),
        }
    }

    /// Silky continuous multi-harmonic laminar waterfall chute (zero choppy noise!).
    #[allow(clippy::too_many_arguments)]
    fn draw_chute(
        &self,
        p: &mut Painter,
        pal: &Pal,
        cx: f64,
        top_y: f64,
        bot_y: f64,
        half_w: f64,
        intensity: f64,
        salt: f64,
    ) {
        if intensity <= 0.02 || bot_y <= top_y {
            return;
        }
        let frozen = self.k_blue;
        let flow_pos = self.flow_t * (1.0 - frozen * 0.90);

        if half_w < 0.78 {
            // Delicate glassy silver trickle ribbon (tranquil idle signature!)
            let y0 = top_y.floor().max(0.0) as usize;
            let y1 = (bot_y.ceil() as usize).min(p.h);
            for y in y0..y1 {
                let fy = y as f64;
                let frac = clamp01((fy - top_y) / (bot_y - top_y).max(1.0));
                let gleam = (fy * 0.55 - flow_pos * 0.65 + salt * 4.1).sin() * 0.5 + 0.5;
                let base_col = if frozen > 0.35 {
                    mix(pal.ice_mid, pal.ice_hi, 0.45 + gleam * 0.55)
                } else {
                    let c = mix(pal.water_mid, pal.water_hi, 0.35 + gleam * 0.65);
                    if frac < 0.14 || frac > 0.88 {
                        mix(c, pal.water_foam, 0.55)
                    } else {
                        c
                    }
                };
                blend_px(
                    p,
                    cx,
                    fy,
                    base_col,
                    clamp01(intensity * (0.42 + gleam * 0.28)),
                    false,
                );
            }
            // Fine gleaming silk centerline thread
            let dy0 = (top_y * 2.0).floor().max(0.0) as usize;
            let dy1 = ((bot_y * 2.0).ceil() as usize).min(p.dh);
            for dy in dy0..dy1 {
                let fy = dy as f64;
                let wave = (fy * 0.42 - flow_pos * 0.78 + salt * 5.3).sin() * 0.5 + 0.5;
                let col = if frozen > 0.35 {
                    mix(pal.ice_mid, pal.ice_hi, wave)
                } else {
                    mix(pal.water_hi, pal.water_foam, smoothstep(0.35, 0.95, wave))
                };
                safe_dot(p, cx, fy, col);
            }
            return;
        }

        // Smooth continuous un-quantized laminar curtain with gentle downward fan
        let y0 = top_y.floor().max(0.0) as usize;
        let y1 = (bot_y.ceil() as usize).min(p.h);
        let span_y = (bot_y - top_y).max(1.0);
        for y in y0..y1 {
            let fy = y as f64;
            let frac = clamp01((fy - top_y) / span_y);
            // Graceful subtle fan widening gently near the plunge basin
            let hw = half_w * (0.86 + frac * 0.26);
            let x0 = (cx - hw - 0.6).floor().max(0.0) as usize;
            let x1 = ((cx + hw + 0.6).ceil() as usize).min(p.w);
            let lip_curl = (1.0 - smoothstep(0.0, 0.19, frac)) * 0.78;
            let plunge_boil = smoothstep(0.79, 1.0, frac) * 0.86;
            for x in x0..x1 {
                let fx = x as f64;
                let dist = (fx - cx).abs();
                let edge = clamp01(dist / hw.max(0.45));
                if edge >= 1.0 {
                    continue;
                }
                let lane = (fx - cx) * 0.92 + salt * 2.3;
                // Three smooth overlapping vertical laminar sheen waves (ZERO floor() noise!)
                let s1 = (fy * 0.44 - flow_pos * 0.52 + lane.sin() * 1.15).sin() * 0.5 + 0.5;
                let s2 = (fy * 0.24 - flow_pos * 0.34 - (fx - cx) * 0.42 + salt).cos() * 0.5 + 0.5;
                let s3 = (fy * 0.68 - flow_pos * 0.74 + lane * 0.55).sin() * 0.5 + 0.5;
                let sheen = s1 * 0.48 + s2 * 0.32 + s3 * 0.20;
                let flute = (lane * 1.55).cos() * 0.5 + 0.5;
                let center_k = (1.0 - edge * edge).powf(0.78);
                let edge_alpha = (1.0 - smoothstep(0.56, 1.0, edge)) * clamp01(intensity * 0.96);

                let col = if frozen > 0.42 {
                    // Frozen winter sapphire icicle curtain tapering smoothly into spears
                    let spear = 0.52 + 0.44 * (fx * 1.85 + salt * 3.1).sin().abs();
                    if frac > spear && edge > 0.32 {
                        continue;
                    }
                    let facet = 0.35 + flute * 0.40 + center_k * 0.25;
                    let liq = mix(pal.water_mid, pal.water_hi, sheen * 0.6 + center_k * 0.4);
                    let ice = mix(pal.ice_mid, pal.ice_hi, clamp01(facet + lip_curl * 0.35));
                    mix(liq, ice, frozen)
                } else {
                    let depth_k = clamp01(sheen * 0.52 + center_k * 0.34 + flute * 0.14);
                    let body = if depth_k < 0.45 {
                        mix(pal.water_deep, pal.water_mid, depth_k / 0.45)
                    } else {
                        mix(pal.water_mid, pal.water_hi, (depth_k - 0.45) / 0.55)
                    };
                    let silk_hi = smoothstep(0.58, 0.92, sheen * 0.72 + flute * 0.28)
                        * center_k
                        * (0.30 + intensity * 0.34);
                    let foam_k = clamp01(lip_curl + plunge_boil + silk_hi);
                    mix(body, pal.water_foam, foam_k)
                };
                blend_px(p, fx, fy, col, edge_alpha, false);
            }

            // Smooth continuous sliding silk sheen line over wide liquid chutes
            if frozen < 0.35 && intensity > 0.28 && half_w >= 1.35 {
                let lanes = if half_w >= 4.0 { 2 } else { 1 };
                for l in 0..lanes {
                    let fl = l as f64;
                    let phase = (fy * 0.40 - flow_pos * 0.56 + salt * 2.7 + fl * 2.5).sin();
                    if phase > 0.52 {
                        let ox = if lanes == 2 {
                            (fl - 0.5) * hw * 0.78 + (fy * 0.10 + salt + fl).sin() * 0.35
                        } else {
                            (fy * 0.11 + salt * 1.7).sin() * hw * 0.38
                        };
                        let k = smoothstep(0.52, 0.95, phase);
                        safe_dot(
                            p,
                            cx + ox,
                            fy * 2.0,
                            mix(pal.water_hi, pal.water_foam, 0.45 + k * 0.55),
                        );
                    }
                }
            }
        }
    }

    /// Smooth pixel-sampled elliptical prismatic rainbow (or ghostly moonbow at night).
    #[allow(clippy::too_many_arguments)]
    fn draw_rainbow(
        &self,
        p: &mut Painter,
        pal: &Pal,
        cx: f64,
        cy: f64,
        r_inner: f64,
        thickness: f64,
        alpha: f64,
        night: f64,
        invert: bool,
        y_limit: f64,
    ) {
        if alpha <= 0.03 || r_inner < 1.5 || thickness <= 0.2 {
            return;
        }
        let r_outer = r_inner + thickness;
        let aspect_y = 0.52;
        let x0 = (cx - r_outer - 1.0).floor().max(0.0) as usize;
        let x1 = ((cx + r_outer + 1.0).ceil() as usize).min(p.w);
        let y0 = (cy - r_outer * aspect_y - 1.0).floor().max(0.0) as usize;
        let y1 = (y_limit.min(cy).ceil().max(0.0) as usize).min(p.h);
        for y in y0..y1 {
            let dy = (y as f64 + 0.5 - cy) / aspect_y;
            if dy > 0.0 {
                continue;
            }
            for x in x0..x1 {
                let dx = x as f64 + 0.5 - cx;
                let r = (dx * dx + dy * dy).sqrt();
                if r < r_inner || r > r_outer {
                    continue;
                }
                let u = (r - r_inner) / thickness;
                // Smooth radial envelope peaking cleanly in the band interior
                let env = (u * PI).sin().powf(0.65);
                // Fade softly right down at the base where the arc meets the mist
                let lift = clamp01((-dy) / (r_outer * 0.26));
                let a = alpha * env * (0.28 + 0.72 * lift);
                if a <= 0.02 {
                    continue;
                }
                let col = if night > 0.45 {
                    mix(pal.mist, pal.moonbow, 0.55 + 0.45 * env)
                } else {
                    let t = if invert { 1.0 - u } else { u };
                    ramp_at(&RAINBOW, t)
                };
                add_px(p, x as f64, y as f64, col, a);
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
        let rest = self.ps.dials.at_rest();
        let flow = self.surge;
        let pal = self.palette(d, work);
        let compact = d.rows <= 5 || d.columns <= 16;
        let wide = !d.tall && p.w >= 64;

        let crest_y = if d.tall {
            (h * 0.15).clamp(3.0, 14.0)
        } else if h <= 6.0 {
            1.4
        } else if h <= 10.0 {
            (h * 0.24).clamp(1.8, 2.5)
        } else {
            (h * 0.26).clamp(3.2, 6.5)
        };
        let pool_y = if d.tall {
            (h * 0.76).max(crest_y + 12.0)
        } else if h <= 6.0 {
            (h - 1.8).max(crest_y + 2.2)
        } else if h <= 8.0 {
            (h - 2.3).max(crest_y + 3.2)
        } else if h <= 10.0 {
            (h - 3.0).max(crest_y + 3.8)
        } else {
            (h * 0.69).max(crest_y + 4.5)
        };
        let sky_px = crest_y.ceil().min(h) as usize;
        let cy0 = crest_y.floor().max(0.0) as usize;
        let py0 = (pool_y.floor() as usize).min(p.h);

        // 1. Sky backdrop above gorge crest (dawn morning at idle -> vivid sunlit peak)
        for y in 0..sky_px {
            let k = y as f64 / sky_px.max(1) as f64;
            let c = mix(pal.sky_top, pal.sky_bot, k);
            for x in 0..p.w {
                p.set(x as f64, y as f64, c, false);
            }
        }
        if d.night > 0.08 {
            draw_night_sky(
                p,
                d.columns,
                d.rows,
                d.tall,
                sky_px,
                d.night,
                d.t,
                self.seed + 19.0,
                sky_px >= 3,
                self.k_smoke * 0.75,
            );
        }

        // Slow drifting puffy white shadowed clouds across the upper sky
        if sky_px >= 3 && p.w >= 22 {
            let cloud_n = if w >= 140.0 {
                6
            } else if w >= 60.0 {
                3
            } else if w >= 36.0 {
                2
            } else {
                1
            };
            let span = w + 22.0;
            for i in 0..cloud_n {
                let fi = i as f64;
                let base = (fi + 0.3) / cloud_n as f64 * span + hash1(fi * 17.7 + self.seed) * 8.0;
                let spd = 0.55 + hash1(fi * 37.3 + self.seed) * 0.45;
                let cx = (base + self.cloud_t * spd).rem_euclid(span) - 11.0;
                let cy = (crest_y * (0.28 + hash1(fi * 23.1 + self.seed) * 0.24)).max(0.8);
                let rx = (3.4 + hash1(fi * 41.1 + self.seed) * 4.4).min(w * 0.14);
                let ry = (crest_y * 0.28).clamp(0.85, 2.4);
                draw_cloud(p, cx, cy, rx, ry, pal.cloud_hi, pal.cloud_sh, sky_px);
            }
        }

        // Subtle distant hazy ridge behind the gorge horizon when sky is tall enough
        if sky_px >= 5 {
            for x in 0..p.w {
                let xf = x as f64;
                let rh = (noise1(xf * 0.07 + self.seed, 13.0) * 0.7 + 0.2)
                    * (crest_y * 0.28).clamp(0.8, 3.4);
                let rtop = (crest_y - rh).floor().max(1.0) as usize;
                for y in rtop..sky_px {
                    blend_px(p, xf, y as f64, pal.ridge, 0.55, false);
                    clear_dot_at_px(p, xf, y as f64);
                }
            }
        }

        // 2. Sculptural multi-tiered wet slate canyon amphitheater with diagonal strata & moss
        let gorge_cx = w * 0.50;
        let gorge_hw = if wide {
            w * 0.38
        } else if d.tall {
            w * 0.32
        } else if p.w >= 40 {
            w * 0.34
        } else {
            (w * 0.30).max(3.8)
        };
        let cliff_span = (pool_y - crest_y).max(1.0);
        for y in cy0..py0 {
            let fy = y as f64;
            let frac = clamp01((fy - crest_y) / cliff_span);
            for x in 0..p.w {
                let fx = x as f64;
                let dist_c = (fx - gorge_cx).abs();
                let side = if fx < gorge_cx { -1.0 } else { 1.0 };
                let terrace = (frac * PI * 3.0 + side * 0.6).sin() * 1.4;
                let jag = (noise1(fy * 0.34 + (if side < 0.0 { 2.0 } else { 11.0 }), self.seed)
                    - 0.5)
                    * 2.6;
                let edge_x = gorge_hw + frac * (if d.tall { 2.2 } else { 2.0 }) + terrace + jag;
                // Smooth diagonal layered sedimentary rock strata
                let diag = fy * 0.42 + (fx - gorge_cx) * side * 0.14;
                let strata = noise2(fx * 0.12, diag * 0.55, self.seed + 7.0);
                let ledge_band = (diag * 1.15).sin();

                if dist_c < edge_x {
                    // Recessed glossy dark wet basalt behind the stepped chutes
                    let wet_col = if y == cy0 {
                        if self.k_blue > 0.25 {
                            mix(pal.moss_hi, pal.snow_hi, self.k_blue * 0.85)
                        } else {
                            pal.moss_mid
                        }
                    } else if strata > 0.68 || ledge_band > 0.82 {
                        pal.cliff_wet
                    } else if strata > 0.48 {
                        mix(pal.cliff_dark, pal.cliff_mid, 0.45)
                    } else {
                        pal.cliff_dark
                    };
                    p.set(fx, fy, wet_col, false);
                } else {
                    // Stepped flanking mossy slate amphitheater walls
                    let near_rim = dist_c < edge_x + (w * 0.08).clamp(2.5, 6.0);
                    let is_crest = y == cy0 || (y == cy0 + 1 && strata > 0.42);
                    let is_moss_ledge = is_crest
                        || (ledge_band > 0.62 && strata > 0.46)
                        || (near_rim && strata > 0.64);
                    let mut col = if is_moss_ledge {
                        if is_crest || ledge_band > 0.78 {
                            pal.moss_hi
                        } else if strata > 0.54 {
                            pal.moss_mid
                        } else {
                            pal.moss_dark
                        }
                    } else if strata > 0.68 && ledge_band > 0.0 {
                        pal.cliff_hi
                    } else if strata > 0.40 {
                        pal.cliff_mid
                    } else {
                        pal.cliff_dark
                    };
                    // Crisp white snow pillows resting on crest & rock ledges under Blue tint
                    if self.k_blue > 0.14 && (is_crest || (ledge_band > 0.74 && strata > 0.50)) {
                        let sc = if is_crest { pal.snow_hi } else { pal.snow_sh };
                        col = mix(col, sc, clamp01(self.k_blue * 0.86));
                    }
                    p.set(fx, fy, col, false);
                }
            }
        }

        // Accent wildflower clusters along the mossy flanking ledges
        let fl_n = if wide {
            18
        } else if d.tall {
            14
        } else if compact {
            4
        } else {
            10
        };
        if self.k_blue < 0.70 {
            for i in 0..fl_n {
                let fi = i as f64;
                let left = i % 2 == 0;
                let bank_w = (gorge_cx - gorge_hw - 1.5).max(1.0);
                let fx = if left {
                    (gorge_cx - gorge_hw - 1.2 - hash1(fi * 23.0 + self.seed) * bank_w * 0.84)
                        .clamp(0.0, w - 1.0)
                } else {
                    (gorge_cx + gorge_hw + 1.2 + hash1(fi * 29.0 + self.seed) * bank_w * 0.84)
                        .clamp(0.0, w - 1.0)
                };
                let fy = lerp(
                    crest_y + 0.3,
                    pool_y - 1.2,
                    hash1(fi * 47.0 + self.seed) * 0.86,
                );
                if fy >= crest_y && fy < pool_y {
                    let fc = if i % 3 == 0 {
                        pal.flower_hi
                    } else {
                        pal.flower
                    };
                    blend_px(p, fx, fy, fc, 1.0 - self.k_blue * 0.8, false);
                }
            }
        }

        // Gracefully swaying long hanging green ivy/fern vines dangling from upper cliff overhangs
        let vine_n = if wide {
            14
        } else if d.tall {
            8
        } else if p.w >= 40 {
            8
        } else if p.w >= 26 {
            4
        } else {
            0
        };
        for i in 0..vine_n {
            let fi = i as f64;
            let left = i % 2 == 0;
            let rank = (i / 2) as f64 / (vine_n / 2).max(1) as f64;
            let flank = (gorge_cx - gorge_hw).max(2.0);
            let anchor_x = if left {
                (gorge_cx - gorge_hw + 0.5 - rank * flank * 0.82).clamp(0.5, w - 1.5)
            } else {
                (gorge_cx + gorge_hw - 0.5 + rank * flank * 0.82).clamp(0.5, w - 1.5)
            };
            let v_len = (cliff_span
                * (if d.tall { 0.14 } else { 0.36 }
                    + hash1(fi * 31.7 + self.seed) * (if d.tall { 0.16 } else { 0.42 })))
            .clamp(2.0, cliff_span * 0.82);
            let steps = v_len.ceil() as usize;
            let v_phase = hash1(fi * 59.3 + self.seed) * TAU;
            for s_i in 0..steps {
                let f = s_i as f64 / steps.max(1) as f64;
                let sway = (self.amb_t * (0.48 + flow * 0.35) + v_phase - f * 1.65).sin()
                    * lerp(0.28, 0.95, flow)
                    * f;
                let vx = anchor_x + sway;
                let vy = crest_y + 0.4 + s_i as f64;
                if vy >= pool_y - 0.4 {
                    break;
                }
                let vc = if self.k_blue > 0.45 && s_i % 2 == 0 {
                    mix(pal.vine_hi, pal.snow_hi, self.k_blue * 0.65)
                } else if s_i % 3 == 0 {
                    pal.vine_hi
                } else {
                    pal.vine
                };
                p.set(vx, vy, vc, false);
            }
        }

        // 3. Silky Continuous Multi-Chute Cascades (`1 -> 10`) — always preserve dark slate columns!
        let mut plunges: [Plunge; 6] = [Plunge {
            cx: gorge_cx,
            hw: 1.0,
            weight: 0.0,
        }; 6];
        let mut plunge_count = 0usize;
        let mut push_plunge = |cx: f64, hw: f64, weight: f64| {
            if plunge_count < plunges.len() {
                plunges[plunge_count] = Plunge { cx, hw, weight };
                plunge_count += 1;
            }
        };

        if d.tall && py0 > cy0 + 18 {
            // Towering Angel-Falls canyon plunging across TWO jutting mossy rock step-ledges!
            let ly1 = lerp(crest_y, pool_y, 0.36);
            let ly2 = lerp(crest_y, pool_y, 0.64);
            let l1_cx = gorge_cx - gorge_hw * 0.06;
            let l1_hw = (gorge_hw * 0.56).max(3.0);
            let l2_cx = gorge_cx + gorge_hw * 0.04;
            let l2_hw = (gorge_hw * 0.72).max(4.0);

            if flow < 0.08 {
                let sep = (gorge_hw * 0.30).clamp(1.2, 3.6);
                self.draw_chute(
                    p,
                    &pal,
                    gorge_cx - sep * 0.4,
                    crest_y + 0.4,
                    ly1 + 0.4,
                    0.42,
                    0.88,
                    1.0,
                );
                self.draw_chute(
                    p,
                    &pal,
                    gorge_cx - sep * 0.9,
                    ly1 + 0.6,
                    pool_y + 0.3,
                    0.42,
                    0.85,
                    2.0,
                );
                self.draw_chute(
                    p,
                    &pal,
                    gorge_cx + sep * 0.8,
                    ly1 + 0.6,
                    pool_y + 0.3,
                    0.42,
                    0.82,
                    3.0,
                );
                push_plunge(gorge_cx - sep * 0.9, 1.2, 0.45);
                push_plunge(gorge_cx + sep * 0.8, 1.2, 0.42);
            } else {
                let top_hw = lerp(0.95, gorge_hw * 0.32, flow);
                self.draw_chute(
                    p,
                    &pal,
                    gorge_cx,
                    crest_y + 0.3,
                    ly1 + 0.8,
                    top_hw,
                    0.72 + flow * 0.28,
                    1.0,
                );
                // Mid cascade off upper shelf
                let mid_l = l1_cx - l1_hw * 0.42;
                let mid_r = l1_cx + l1_hw * 0.56;
                self.draw_chute(
                    p,
                    &pal,
                    mid_l,
                    ly1 + 0.4,
                    ly2 + 0.7,
                    lerp(0.75, gorge_hw * 0.22, flow),
                    0.68 + flow * 0.30,
                    2.0,
                );
                let side_k = smoothstep(0.16, 0.72, flow);
                if side_k > 0.02 {
                    self.draw_chute(
                        p,
                        &pal,
                        mid_r,
                        ly1 + 0.5,
                        ly2 + 0.7,
                        lerp(0.45, gorge_hw * 0.17, side_k),
                        side_k * 0.92,
                        3.0,
                    );
                }
                // Lower twin fanned cascades leaping off the second mossy shelf into the basin!
                let low_l = l2_cx - l2_hw * 0.58;
                let low_r = l2_cx + l2_hw * 0.56;
                let low_hw_l = lerp(0.85, gorge_hw * 0.24, flow);
                let low_hw_r = lerp(0.70, gorge_hw * 0.22, flow);
                self.draw_chute(
                    p,
                    &pal,
                    low_l,
                    ly2 + 0.3,
                    pool_y + 0.5,
                    low_hw_l,
                    0.74 + flow * 0.26,
                    4.0,
                );
                self.draw_chute(
                    p,
                    &pal,
                    low_r,
                    ly2 + 0.4,
                    pool_y + 0.5,
                    low_hw_r,
                    0.70 + flow * 0.28,
                    5.0,
                );
                push_plunge(low_l, low_hw_l, 0.95);
                push_plunge(low_r, low_hw_r, 0.90);
                let outer_k = smoothstep(0.45, 0.92, flow);
                if outer_k > 0.02 {
                    let far_c = gorge_cx;
                    let far_hw = lerp(0.40, gorge_hw * 0.10, outer_k);
                    self.draw_chute(
                        p,
                        &pal,
                        far_c,
                        ly2 + 0.5,
                        pool_y + 0.4,
                        far_hw,
                        outer_k * 0.85,
                        6.0,
                    );
                    push_plunge(far_c, far_hw, outer_k * 0.55);
                }
            }

            // Draw the two jutting mossy rock step-ledges + bright splash cushions
            for &(lx, lhw, ly) in &[(l1_cx, l1_hw, ly1), (l2_cx, l2_hw, ly2)] {
                p.rect(lx - lhw, ly + 0.4, lhw * 2.0, 1.5, pal.cliff_mid, false);
                p.rect(
                    lx - lhw * 0.85,
                    ly + 1.4,
                    lhw * 1.7,
                    0.8,
                    pal.cliff_dark,
                    false,
                );
                let cap_c = if self.k_blue > 0.25 {
                    mix(pal.moss_hi, pal.snow_hi, self.k_blue * 0.85)
                } else {
                    pal.moss_hi
                };
                p.rect(lx - lhw, ly - 0.3, lhw * 2.0, 0.8, cap_c, false);
                if flow > 0.10 && self.k_blue < 0.5 {
                    soft_orb(p, lx, ly - 0.3, lhw * 0.75, pal.mist, flow * 0.28, true);
                }
            }
        } else if flow < 0.08 {
            // Deeply peaceful idle: 2–3 delicate glassy silver trickle ribbons
            if p.w >= 44 {
                let sep = (gorge_hw * 0.46).clamp(2.2, 10.0);
                self.draw_chute(
                    p,
                    &pal,
                    gorge_cx - sep,
                    crest_y + 0.4,
                    pool_y + 0.3,
                    0.42,
                    0.82,
                    1.0,
                );
                self.draw_chute(
                    p,
                    &pal,
                    gorge_cx,
                    crest_y + 0.4,
                    pool_y + 0.3,
                    0.46,
                    0.92,
                    2.0,
                );
                self.draw_chute(
                    p,
                    &pal,
                    gorge_cx + sep,
                    crest_y + 0.4,
                    pool_y + 0.3,
                    0.42,
                    0.80,
                    3.0,
                );
                push_plunge(gorge_cx, 1.2, 0.50);
            } else {
                let sep = (gorge_hw * 0.36).clamp(1.2, 4.0);
                self.draw_chute(
                    p,
                    &pal,
                    gorge_cx - sep,
                    crest_y + 0.4,
                    pool_y + 0.3,
                    0.42,
                    0.88,
                    1.0,
                );
                self.draw_chute(
                    p,
                    &pal,
                    gorge_cx + sep,
                    crest_y + 0.4,
                    pool_y + 0.3,
                    0.42,
                    0.84,
                    2.0,
                );
                push_plunge(gorge_cx, 1.1, 0.45);
            }
        } else {
            // Up to 5 cleanly separated stepped Iguazu-style glassy chutes!
            let main_hw = lerp(0.85, gorge_hw * (if wide { 0.19 } else { 0.26 }), flow);
            self.draw_chute(
                p,
                &pal,
                gorge_cx,
                crest_y + 0.3,
                pool_y + 0.5,
                main_hw,
                0.70 + flow * 0.30,
                1.0,
            );
            push_plunge(gorge_cx, main_hw, 1.0);

            let side_k = smoothstep(0.14, 0.66, flow);
            if side_k > 0.02 {
                let off = gorge_hw * (if wide { 0.52 } else { 0.58 });
                let side_hw = lerp(0.45, gorge_hw * (if wide { 0.12 } else { 0.13 }), side_k);
                self.draw_chute(
                    p,
                    &pal,
                    gorge_cx - off,
                    crest_y + 0.7,
                    pool_y + 0.4,
                    side_hw,
                    side_k * 0.94,
                    2.7,
                );
                self.draw_chute(
                    p,
                    &pal,
                    gorge_cx + off,
                    crest_y + 0.55,
                    pool_y + 0.4,
                    side_hw,
                    side_k * 0.94,
                    4.1,
                );
                push_plunge(gorge_cx - off, side_hw, side_k * 0.78);
                push_plunge(gorge_cx + off, side_hw, side_k * 0.78);
            }

            if p.w >= 44 {
                let outer_k = smoothstep(0.36, 0.88, flow);
                if outer_k > 0.02 {
                    let o_off = gorge_hw * (if wide { 0.88 } else { 0.94 });
                    let o_hw = lerp(0.40, gorge_hw * (if wide { 0.10 } else { 0.09 }), outer_k);
                    self.draw_chute(
                        p,
                        &pal,
                        gorge_cx - o_off,
                        crest_y + 1.2,
                        pool_y + 0.4,
                        o_hw,
                        outer_k * 0.88,
                        5.9,
                    );
                    self.draw_chute(
                        p,
                        &pal,
                        gorge_cx + o_off,
                        crest_y + 1.0,
                        pool_y + 0.4,
                        o_hw,
                        outer_k * 0.88,
                        7.3,
                    );
                    push_plunge(gorge_cx - o_off, o_hw, outer_k * 0.62);
                    push_plunge(gorge_cx + o_off, o_hw, outer_k * 0.62);
                }
            }
        }

        // Glistening hanging sapphire icicle daggers beneath the gorge crest under Blue tint
        if self.k_blue > 0.22 {
            let step = if compact { 3 } else { 2 };
            let x0 = (gorge_cx - gorge_hw).floor().max(0.0) as usize;
            let x1 = ((gorge_cx + gorge_hw).ceil() as usize).min(p.w);
            for x in (x0..x1).step_by(step) {
                let len = (1.4 + hash1(x as f64 * 31.0 + self.seed) * 4.2) * self.k_blue;
                for k in 0..(len.ceil() as usize) {
                    safe_dot(
                        p,
                        x as f64,
                        (crest_y + 0.5) * 2.0 + k as f64,
                        if k <= 1 { pal.ice_hi } else { pal.ice_mid },
                    );
                }
            }
        }

        // 4. Iconic Painted Arched Japanese Torii Footbridge (`keep: true`, vermilion hero!)
        let br_l = (gorge_cx - gorge_hw - (if compact { 1.5 } else { 2.5 })).max(1.0);
        let br_r = (gorge_cx + gorge_hw + (if compact { 1.5 } else { 2.5 })).min(w - 2.0);
        let br_w = (br_r - br_l).max(4.0);
        let br_steps = (br_w * 1.6).ceil().max(6.0) as usize;
        let arch_lift = if h <= 6.0 {
            0.55
        } else if compact {
            0.90
        } else {
            (crest_y * 0.34).clamp(1.2, 2.2)
        };
        for i in 0..=br_steps {
            let f = i as f64 / br_steps as f64;
            let bx = lerp(br_l, br_r, f);
            let arch = (f * PI).sin() * arch_lift;
            let by = (crest_y - arch).max(0.4);
            let deck_col = if self.k_blue > 0.35 && i % 2 == 0 {
                mix(pal.bridge_hi, pal.snow_hi, self.k_blue * 0.62)
            } else if f > 0.22 && f < 0.78 {
                pal.bridge_hi
            } else {
                pal.bridge
            };
            p.set(bx, by, deck_col, true);
            if !compact {
                p.set(bx, by + 0.8, pal.bridge_dark, true);
            }
            // Railing balusters along the curved span
            if !compact && i > 0 && i < br_steps && i % 5 == 0 {
                p.set(bx, (by - 0.75).max(0.0), pal.bridge, true);
            }
        }

        // Central curved Japanese Torii gate crowning the bridge arch
        let gate_hw = (br_w * 0.18).clamp(2.2, if wide { 11.0 } else { 6.5 });
        let pillar_l = gorge_cx - gate_hw * 0.68;
        let pillar_r = gorge_cx + gate_hw * 0.68;
        let deck_mid_y = (crest_y - arch_lift).max(0.5);
        let gate_h = if h <= 6.0 {
            0.9
        } else if compact {
            1.1
        } else {
            (crest_y * 0.56).clamp(1.8, 3.6)
        };
        let lintel_y = (deck_mid_y - gate_h).max(0.0);
        // Twin vermilion torii pillars
        let p_steps = gate_h.ceil().max(1.0) as usize;
        for k in 0..=p_steps {
            let py = lerp(deck_mid_y, lintel_y, k as f64 / p_steps as f64);
            p.set(pillar_l, py, pal.bridge, true);
            p.set(pillar_r, py, pal.bridge, true);
        }
        // Lower nuki tie-beam crossbar (when gate is tall enough)
        if !compact && gate_h >= 1.8 {
            let nuki_y = lintel_y + 0.9;
            let n_steps = (gate_hw * 2.0).ceil().max(4.0) as usize;
            for k in 0..=n_steps {
                let nx = lerp(
                    gorge_cx - gate_hw * 0.88,
                    gorge_cx + gate_hw * 0.88,
                    k as f64 / n_steps as f64,
                );
                p.set(nx, nuki_y, pal.bridge, true);
            }
        }
        // Sweeping upturned kasagi upper roof lintel
        let k_steps = (gate_hw * 2.6).ceil().max(4.0) as usize;
        for k in 0..=k_steps {
            let u = k as f64 / k_steps as f64;
            let s = (u - 0.5) * 2.0;
            let kx = gorge_cx + s * gate_hw * 1.12;
            let upturn = s * s * (if compact { 0.25 } else { 0.55 });
            let ky = (lintel_y - upturn).max(0.0);
            let mut kc = if s.abs() > 0.78 {
                pal.bridge_dark
            } else {
                pal.bridge_hi
            };
            if self.k_blue > 0.25 {
                kc = mix(kc, pal.snow_hi, self.k_blue * 0.80);
            }
            p.set(kx, ky, kc, true);
        }

        // End bridge abutment posts + warm glowing amber wooden lantern posts (`p.lamp`)
        let lamp_lx = br_l + 0.6;
        let lamp_rx = br_r - 0.6;
        let lamp_y = (crest_y - 0.95).max(0.0);
        p.set(lamp_lx, crest_y, pal.bridge_dark, true);
        p.set(lamp_rx, crest_y, pal.bridge_dark, true);
        let lamp_pulse = 0.88 + 0.12 * (self.amb_t * 0.6 + self.seed).sin();
        if d.night > 0.12 || d.wait > 0.15 {
            let halo_a = clamp01(0.18 + d.night * 0.42 + d.wait * 0.22) * lamp_pulse;
            soft_orb(
                p,
                lamp_lx,
                lamp_y,
                2.8 + d.night * 2.4,
                pal.lantern,
                halo_a,
                true,
            );
            soft_orb(
                p,
                lamp_rx,
                lamp_y,
                2.8 + d.night * 2.4,
                pal.lantern,
                halo_a,
                true,
            );
        }
        p.lamp(lamp_lx, lamp_y, pal.lantern);
        p.lamp(lamp_rx, lamp_y, pal.lantern);

        // 5. Full-width emerald plunge pool with smooth reflections & expanding elliptical ripples!
        let pool_span = (h - pool_y).max(1.0);
        let (moon_x, _) = moon_pixel(d.columns as f64, d.rows as f64);
        for y in py0..p.h {
            let fy = y as f64;
            let depth = clamp01((fy - pool_y) / pool_span);
            let grad = if depth < 0.42 {
                mix(pal.pool_top, pal.pool_mid, depth / 0.42)
            } else {
                mix(pal.pool_mid, pal.pool_bot, (depth - 0.42) / 0.58)
            };
            for x in 0..p.w {
                let fx = x as f64;
                // Subtle dark canyon wall shadows near outer flanks
                let flank_d = ((fx - gorge_cx).abs() / (gorge_hw * 1.38).max(1.0)).clamp(0.0, 1.0);
                let mut col = mix(grad, pal.pool_bot, smoothstep(0.65, 1.0, flank_d) * 0.35);

                if self.k_blue > 0.35 {
                    // Frozen glassy pale-blue winter pool sheen
                    let band = ((fx * 0.15 + fy * 0.85).sin() * 0.5 + 0.5).powf(2.6);
                    let frost_edge = (1.0 - depth) * 0.24;
                    col = mix(
                        col,
                        pal.pool_ice,
                        clamp01(self.k_blue * (0.30 + band * 0.38 + frost_edge)),
                    );
                    p.set(fx, fy, col, false);
                    continue;
                }

                // Gentle smooth horizontal ripple distortion (calm glass at idle!)
                let rip_distort = (fy * 1.45 - self.amb_t * (0.45 + flow * 0.65) + fx * 0.18).sin()
                    * lerp(0.18, 0.95, flow);

                // Sky & vermilion arched torii bridge reflection shimmering down the pool
                let r_fx = fx + rip_distort;
                if r_fx >= br_l && r_fx <= br_r {
                    let bf = (r_fx - br_l) / br_w;
                    let target_d = 0.16 + (bf * PI).sin() * 0.26;
                    let band_d = (depth - target_d).abs();
                    if band_d < 0.24 {
                        let ref_k =
                            (1.0 - band_d / 0.24) * lerp(0.42, 0.16, flow) * (1.0 - d.night * 0.35);
                        col = mix(col, pal.bridge, clamp01(ref_k));
                    }
                }

                // Vertical shimmering golden reflections of BOTH bridge lantern posts!
                for &lx in &[lamp_lx, lamp_rx] {
                    let dl = (fx - lx + rip_distort * 0.65).abs();
                    let col_w = lerp(1.6, 2.8, depth);
                    if dl < col_w {
                        let shim = 0.58 + 0.42 * (fy * 1.65 - self.amb_t * 0.85 + lx).sin();
                        let lk = (1.0 - dl / col_w)
                            * (1.0 - depth * 0.45)
                            * shim
                            * lerp(0.32, 0.78, d.night.max(d.wait * 0.5))
                            * (1.0 - flow * 0.22);
                        col = mix(col, pal.lantern, clamp01(lk));
                    }
                }

                // Smooth silver moon reflection ribbon at night (zero quantized hash flickering!)
                if d.night > 0.22 && self.k_smoke < 0.75 {
                    let dm = (fx - moon_x + rip_distort * 0.8).abs();
                    if dm < 3.2 {
                        let shim = 0.5 + 0.5 * (fy * 1.35 - self.amb_t * 0.55).sin();
                        let mk = (1.0 - dm / 3.2)
                            * (1.0 - depth * 0.55)
                            * shim
                            * d.night
                            * (1.0 - self.k_smoke * 0.75)
                            * 0.36;
                        col = mix(col, 0xe8f2ff, clamp01(mk));
                    }
                }

                // Smooth expanding concentric elliptical perspective ripples across the entire basin!
                let mut ring_hi = 0.0_f64;
                let mut foam_k = 0.0_f64;
                for pl in plunges.iter().take(plunge_count) {
                    let dx = (fx - pl.cx) / (1.0 + pl.hw * 0.22);
                    let dy = (fy - pool_y + 0.2) * 2.55;
                    let r = (dx * dx + dy * dy).sqrt();
                    let speed = lerp(0.28, 0.92, flow);
                    let freq = lerp(1.05, 1.35, flow);
                    let wave = ((r * freq - self.amb_t * speed).sin() * 0.5 + 0.5).powf(3.0);
                    let reach = (w * 0.42).max(10.0);
                    let atten = (1.0 - r / reach).max(0.0).powf(1.45);
                    ring_hi = ring_hi.max(wave * atten * pl.weight * lerp(0.30, 0.62, flow));

                    // Soft pearl-white splash cushion right at the chute impact point
                    let boil_rx = (pl.hw * 1.35).max(1.2);
                    let boil_d = ((fx - pl.cx) / boil_rx).powi(2) + ((fy - pool_y) / 1.35).powi(2);
                    if boil_d < 1.0 && flow > 0.05 {
                        let b_wave = 0.72 + 0.28 * (fx * 0.55 - self.amb_t * 1.1).sin();
                        foam_k = foam_k.max((1.0 - boil_d) * b_wave * flow * pl.weight * 0.88);
                    }
                }
                if ring_hi > 0.02 {
                    col = mix(col, pal.water_hi, clamp01(ring_hi));
                }
                if foam_k > 0.02 {
                    col = mix(col, pal.water_foam, clamp01(foam_k));
                }

                p.set(fx, fy, col, false);
            }
        }

        // Calm delicate elliptical braille mirror ring right beneath the idle trickles
        if flow < 0.08 && self.k_blue < 0.5 {
            let phase_r = (self.amb_t * 0.12).fract();
            let rx = lerp(1.4, (gorge_hw * 0.72).clamp(3.0, 9.0), phase_r);
            let col = mix(pal.pool_top, pal.water_hi, (1.0 - phase_r) * 0.62);
            safe_ellipse_ring(p, gorge_cx, (pool_y + 0.9) * 2.0, rx, rx * 0.34, col);
        }

        // Gleaming foreground wet mossy stepping boulders framing the pool corners
        if !compact {
            let boulders: &[(f64, f64, f64, f64)] = if wide {
                &[
                    (2.0, h - 0.8, 3.8, 1.9),
                    (6.5, h - 0.4, 2.3, 1.2),
                    (w - 3.0, h - 0.8, 4.0, 2.0),
                    (w - 7.8, h - 0.4, 2.4, 1.2),
                ]
            } else {
                &[(1.8, h - 0.8, 3.0, 1.6), (w - 2.6, h - 0.8, 3.2, 1.7)]
            };
            for &(bx, by, rx, ry) in boulders {
                let rxi = rx.ceil() as i32;
                let ryi = ry.ceil() as i32;
                for dy in -ryi..=ryi {
                    for dx in -rxi..=rxi {
                        let nx = dx as f64 / rx.max(1.0);
                        let ny = dy as f64 / ry.max(1.0);
                        if nx * nx + ny * ny <= 1.0 {
                            let c = if dy < 0 && nx.abs() < 0.65 {
                                if self.k_blue > 0.25 {
                                    mix(pal.moss_hi, pal.snow_hi, self.k_blue * 0.85)
                                } else {
                                    pal.moss_hi
                                }
                            } else if dy < 0 {
                                pal.cliff_wet
                            } else {
                                pal.cliff_dark
                            };
                            p.set(bx + dx as f64, by + dy as f64, c, true);
                        }
                    }
                }
            }
        }

        // 6. Slow rolling luminous volumetric mist clouds drifting sideways along the waterline
        let mist_k = lerp(0.08, 0.32, smoothstep(0.05, 0.95, flow)) * (1.0 - self.k_blue * 0.48);
        if mist_k > 0.03 {
            let orbs = if wide {
                7
            } else if compact {
                3
            } else {
                5
            };
            let span = gorge_hw * 2.4 + 6.0;
            for i in 0..orbs {
                let fi = i as f64;
                let drift = ((fi / orbs as f64) * span + self.amb_t * (0.28 + flow * 0.25))
                    .rem_euclid(span)
                    - span * 0.5;
                let mx = gorge_cx + drift;
                let my = pool_y - 0.25 - (self.amb_t * 0.30 + fi * 1.9).sin().abs() * flow * 1.4;
                let mr = lerp(2.2, if wide { 6.6 } else { 4.8 }, flow)
                    * (0.85 + 0.25 * hash1(fi * 17.0 + self.seed));
                let edge_fade = 1.0 - smoothstep(span * 0.34, span * 0.50, drift.abs());
                soft_orb(p, mx, my, mr, pal.mist, mist_k * edge_fade * 0.72, true);
            }
        }

        // 7. Crisp curved prismatic double rainbow (day) / ghostly pale moonbow (night)
        let level_k = smoothstep(2.0, 5.5, d.level);
        let bow_k = level_k
            * smoothstep(0.08, 0.48, flow)
            * (1.0 - self.k_smoke * 0.86)
            * (1.0 - self.k_blue * 0.55);
        if bow_k > 0.03 {
            if compact {
                let bow_cx = gorge_cx + gorge_hw * 0.42;
                self.draw_rainbow(
                    p,
                    &pal,
                    bow_cx,
                    pool_y + 0.2,
                    2.2,
                    2.0,
                    bow_k * lerp(0.46, 0.26, d.night),
                    d.night,
                    false,
                    pool_y + 0.2,
                );
            } else {
                let bow_cx = gorge_cx + gorge_hw * 0.38;
                let bow_cy = pool_y + 0.6;
                let max_r = ((pool_y - crest_y) * 1.42).max(4.5);
                let r_in = (gorge_hw * 0.72).clamp(4.0, max_r);
                let thick = (r_in * 0.26).clamp(2.2, 4.4);
                self.draw_rainbow(
                    p,
                    &pal,
                    bow_cx,
                    bow_cy,
                    r_in,
                    thick,
                    bow_k * lerp(0.58, 0.34, d.night),
                    d.night,
                    false,
                    pool_y + 0.4,
                );
                // Vivid inverted double rainbow blooming at level 8–10!
                let dbl_k = smoothstep(7.4, 9.6, d.level) * (1.0 - d.night * 1.8).max(0.0);
                if dbl_k > 0.02 {
                    self.draw_rainbow(
                        p,
                        &pal,
                        bow_cx,
                        bow_cy,
                        r_in + thick + 1.8,
                        (thick * 0.80).max(1.8),
                        bow_k * dbl_k * 0.34,
                        d.night,
                        true,
                        pool_y + 0.4,
                    );
                }
            }
        }

        // Clear any stray night star dots sitting over solid torii bridge / moon / boulders!
        clear_dots_on_keep(p);

        // Soft drifting mist spray droplets rising gently from the plunge boil (`safe_dot`)
        for sp in &self.drops {
            safe_dot(
                p,
                sp.x,
                sp.y,
                mix(pal.mist, pal.water_foam, clamp01(sp.life * 1.4)),
            );
        }

        // 8. Companions (`Crew`): folded paper boats gliding on the pool + leaping silver salmon!
        for m in &self.crew.mates {
            let bc = companion_color(m.slot, m.seed);
            let side = if m.slot % 2 == 0 { -1.0 } else { 1.0 };
            let m_rest = resting(Some(m)) || rest;
            let lane_x = gorge_cx + side * (gorge_hw * (0.42 + (m.slot / 2) as f64 * 0.40) + 1.8);
            let eddy = m.waiting && beckon(m, d.t);
            let (drift_x, bob_y) = if m_rest && !eddy {
                (0.0, (self.amb_t * 0.38 + m.seed * TAU).sin() * 0.08)
            } else if eddy {
                // Smoothly circling in a calm eddy when waiting for input
                let ea = self.amb_t * 0.55 + m.seed * TAU;
                (ea.cos() * 1.6, ea.sin() * 0.35)
            } else {
                (
                    (self.amb_t * (0.36 + m.slot as f64 * 0.06) + m.seed * 5.0).sin()
                        * (w * 0.06).clamp(1.6, 5.5)
                        * m.busy,
                    (self.amb_t * 0.52 + m.seed * TAU).sin() * 0.25,
                )
            };
            let entry_x = if side < 0.0 { 0.5 } else { w - 1.5 };
            let bx = lerp(
                entry_x,
                (lane_x + drift_x).clamp(2.0, (w - 3.0).max(2.0)),
                m.here,
            );
            let by = (pool_y + pool_span * (0.36 + (m.slot % 2) as f64 * 0.28) + bob_y)
                .clamp(pool_y.min(h - 1.0), (h - 1.0).max(0.0));

            // Crisp subtle wake behind moving paper boat
            if !m_rest && self.k_blue < 0.5 {
                let wake_col = mix(pal.pool_top, pal.water_hi, 0.50);
                safe_dot(p, bx - side * 2.2, by * 2.0 + 1.0, wake_col);
                safe_dot(p, bx - side * 3.0, by * 2.0 + 2.0, wake_col);
            }
            // Folded paper boat hull + triangular white-tinted origami sail (`keep: true`)
            let sail = mix(bc, 0xffffff, 0.62);
            let hull_sh = mix(bc, 0x0a1220, 0.28);
            p.set(bx - 1.0, by, bc, true);
            p.set(bx, by, hull_sh, true);
            p.set(bx + 1.0, by, bc, true);
            p.set(bx, (by - 0.85).max(pool_y - 0.6), sail, true);
            if !compact {
                p.set(bx + side * 0.5, (by - 1.5).max(pool_y - 1.2), sail, true);
            }
            clear_dot_at_px(p, bx, by);

            // Periodic graceful arcing silver salmon leaping up beside the central cascade!
            if !m_rest && work > 0.28 && self.k_blue < 0.45 {
                let jump = (d.t * 0.032 + m.seed * 3.7).fract();
                if jump < 0.34 {
                    let jf = jump / 0.34;
                    let sx = gorge_cx + side * lerp(gorge_hw * 0.52, gorge_hw * 0.14, jf);
                    let sy = pool_y - (jf * PI).sin() * (pool_y - crest_y).clamp(2.5, 9.5) * 0.58;
                    let salmon = mix(0xe6f6ff, bc, 0.32);
                    safe_dot(p, sx, sy * 2.0, salmon);
                    safe_dot(p, sx + side * 0.9, sy * 2.0 + 1.0, 0x9ec8e0);
                    if jf < 0.14 || jf > 0.86 {
                        safe_ellipse_ring(p, sx, pool_y * 2.0 + 1.0, 1.5, 0.6, pal.water_foam);
                    }
                }
            }

            if eddy {
                let r = 1.6 + (self.amb_t * 0.45).fract() * 2.2;
                safe_ellipse_ring(p, bx, by * 2.0 + 1.0, r, r * 0.42, pal.lantern);
                p.lamp(bx, by, pal.lantern);
            }
            if finished(Some(m)) {
                safe_dot(p, bx - side * 1.8, by * 2.0, pal.water_foam);
            }
            if failed(Some(m)) {
                safe_dot(p, bx, (by - 1.0).max(0.0) * 2.0, pal.mist);
            }
        }

        // 9. Daylight fluttering butterflies (2-dot animated wing-beat over ferns & mist!)
        if d.night < 0.65 && self.k_smoke < 0.65 && self.k_blue < 0.45 {
            let vis = (1.0 - d.night * 1.4).max(0.0)
                * (1.0 - self.k_smoke * 1.3).max(0.0)
                * (1.0 - self.k_blue * 2.0).max(0.0);
            let bf_n = if wide {
                12
            } else if d.tall {
                8
            } else if p.w >= 40 {
                6
            } else if p.w >= 26 {
                3
            } else {
                0
            };
            if vis > 0.10 {
                for i in 0..bf_n {
                    let fi = i as f64;
                    let left = i % 2 == 0;
                    let flank = (gorge_cx - gorge_hw * 0.35).max(3.0);
                    let base_x = if left {
                        hash1(fi * 29.3 + self.seed) * flank
                    } else {
                        w - hash1(fi * 37.1 + self.seed) * flank
                    };
                    let bx = (base_x
                        + (self.amb_t * (0.20 + hash1(fi * 11.0) * 0.14) + fi * 2.3).sin() * 4.2)
                        .clamp(1.0, (w - 2.0).max(1.0));
                    let by = lerp(
                        crest_y + 0.8,
                        pool_y - 0.6,
                        hash1(fi * 53.7 + self.seed) * 0.90,
                    ) + (self.amb_t * 0.28 + fi * 1.7).cos() * 1.3;
                    let dy = (by * 2.0).clamp(1.0, (p.dh as f64 - 2.0).max(1.0));
                    let wings_open =
                        (self.amb_t * (1.25 + (i % 3) as f64 * 0.22) + fi * 4.1).sin() > 0.0;
                    let bc = if i % 4 == 1 {
                        pal.flower_hi
                    } else {
                        BUTTERFLY_HUES[i % BUTTERFLY_HUES.len()]
                    };
                    let col = mix(pal.moss_mid, bc, clamp01(vis));
                    if wings_open {
                        safe_dot(p, bx - 0.6, dy, col);
                        safe_dot(p, bx + 0.6, dy, col);
                    } else {
                        safe_dot(p, bx, dy - 0.8, col);
                    }
                }
            }
        }

        // 10. Dreamy night golden firefly swarm filling the dark canyon (8–26 on standard+!)
        if d.night > 0.20 && self.k_blue < 0.50 {
            let area = d.columns * d.rows;
            let ff_n = if area <= 24 {
                3
            } else if area <= 64 {
                6
            } else {
                (area / 18).clamp(10, 26)
            };
            let dw_f = p.dw.max(1) as f64;
            for i in 0..ff_n {
                let fi = i as f64;
                let base_x = hash1(fi * 31.3 + self.seed) * dw_f;
                let fx = (base_x
                    + (self.amb_t * (0.16 + hash1(fi * 13.0) * 0.12) + fi * 1.9).sin() * 5.0)
                    .clamp(0.5, (dw_f - 1.0).max(0.5));
                let fy = (lerp(
                    crest_y * 0.75,
                    pool_y + pool_span * 0.25,
                    hash1(fi * 53.1 + self.seed),
                ) + (self.amb_t * 0.18 + fi * 2.7).cos() * 1.8)
                    .clamp(0.5, (h - 1.0).max(0.5));
                let pulse =
                    0.5 + 0.5 * (self.amb_t * (0.34 + (i % 4) as f64 * 0.09) + fi * 4.1).sin();
                if pulse > 0.36 {
                    let vis = smoothstep(0.36, 0.96, pulse) * d.night * (1.0 - self.k_blue * 0.7);
                    let fc = mix(pal.cliff_dark, pal.firefly, clamp01(vis * 1.2));
                    let dy = fy * 2.0;
                    if pulse > 0.76
                        && i % 3 == 0
                        && !cell_has_keep(p, (fx as usize) >> 1, (dy as usize) >> 2)
                    {
                        add_px(p, fx, fy, pal.firefly, vis * 0.28);
                    }
                    safe_dot(p, fx, dy, fc);
                }
            }
        }

        // 11. Soft slanted overcast monsoon drizzle on Smoke tint / quiet snow on Blue tint
        if self.k_smoke > 0.06 {
            let count = ((p.w * p.h) as f64 * 0.026 * self.k_smoke).clamp(4.0, 34.0) as usize;
            let dw_f = p.dw.max(1) as f64;
            let dh_f = p.dh.max(1) as f64;
            for i in 0..count {
                let fi = i as f64;
                let rx = (hash1(fi * 17.0 + self.seed) * dw_f - self.amb_t * 1.1).rem_euclid(dw_f);
                let ry = (hash1(fi * 43.0 + self.seed) * dh_f + self.amb_t * 3.4).rem_euclid(dh_f);
                safe_dot(p, rx, ry, pal.drizzle);
            }
        } else if self.k_blue > 0.25 {
            let count = ((p.w * p.h) as f64 * 0.018 * self.k_blue).clamp(3.0, 24.0) as usize;
            let dw_f = p.dw.max(1) as f64;
            let dh_f = p.dh.max(1) as f64;
            for i in 0..count {
                let fi = i as f64;
                let rx = (hash1(fi * 19.3 + self.seed) * dw_f
                    + (self.amb_t * 0.25 + fi).sin() * 2.4
                    + self.amb_t * 0.22)
                    .rem_euclid(dw_f);
                let ry = (hash1(fi * 47.7 + self.seed) * dh_f + self.amb_t * 0.65).rem_euclid(dh_f);
                safe_dot(p, rx, ry, pal.snow_hi);
            }
        }
    }
}

impl Scene for Waterfall {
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
        let rest = self.ps.dials.at_rest();
        self.crew
            .update(&self.ps.dials.agents, self.ps.dials.coverage_boost);
        self.k_smoke = ease_tint(self.k_smoke, d.tint == Tint::Smoke);
        self.k_blue = ease_tint(self.k_blue, d.tint == Tint::Blue);

        let goal_surge = if rest { 0.0 } else { 0.16 + work * 0.84 };
        self.surge = approach(self.surge, goal_surge, 0.028);

        let freeze_scale = 1.0 - self.k_blue * 0.88;
        self.flow_t += (if rest { 0.07 } else { 0.18 + work * 0.44 }) * freeze_scale;
        self.amb_t += if rest { 0.024 } else { 0.044 + work * 0.056 };
        self.cloud_t += if rest { 0.014 } else { 0.022 + work * 0.048 };

        // Gentle floating mist spray droplets drifting smoothly off the plunge boil
        let w = (d.columns * 2) as f64;
        let h = (d.rows * 2) as f64;
        let pool_y = if d.tall {
            h * 0.76
        } else if h <= 8.0 {
            (h - 2.3).max(2.0)
        } else if h <= 10.0 {
            (h - 3.0).max(2.0)
        } else {
            h * 0.69
        };
        let gorge_hw = (w * if !d.tall && d.columns >= 32 {
            0.38
        } else {
            0.32
        })
        .max(3.8);
        if !rest
            && self.k_blue < 0.50
            && self.drops.len() < 18
            && self.rng.f() < 0.10 + self.surge * 0.22
        {
            let side = (self.rng.f() - 0.5) * 2.0;
            self.drops.push(MistDrop {
                x: w * 0.5 + side * gorge_hw * (0.12 + self.rng.f() * 0.65),
                y: pool_y * 2.0,
                vx: side * (0.05 + self.rng.f() * 0.14 * self.surge),
                vy: -(0.14 + self.rng.f() * (0.18 + self.surge * 0.22)),
                life: 0.75 + self.rng.f() * 0.45,
            });
        }
        for sp in &mut self.drops {
            sp.x += sp.vx;
            sp.y += sp.vy;
            sp.vy += 0.018;
            sp.life -= 0.022;
        }
        self.drops
            .retain(|sp| sp.life > 0.0 && sp.y >= 0.0 && sp.y <= h * 2.0 + 1.0);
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
