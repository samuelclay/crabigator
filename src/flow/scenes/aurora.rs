//! Aurora: slow, hypnotic, full-frame Arctic fjord panorama. Night unveils
//! soaring 4-layer volumetric folded aurora curtains (sharp lower emission edge,
//! vertical fluted magnetic rays, cyan & violet crowns, and peak overhead corona
//! fan) above 3 layered faceted Alpine ranges with live aurora bounce light,
//! spruce peninsulas, a glowing A-frame cabin, drifting lantern rowboat,
//! companion shoreline camps, occasional shooting stars, and a silky mirror
//! fjord reflection. Day transforms into Arctic golden-rose alpenglow with thin
//! pastel cirrus clouds, vertical sun-pillar, twin rainbow parhelion sundogs,
//! and floating diamond dust.

use std::f64::consts::TAU;

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, resting, Crew};
use crate::flow::night::{NIGHT_HORIZON, NIGHT_ZENITH};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{clamp, clamp01, hash1, mix, noise1, smoothstep};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, blend_px, companion_color, custom_def, draw_night_sky,
    ease_tint, hero_tint, lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("aurora", 155.0, |seed| Box::new(Aurora::new(seed)));

#[derive(Clone, Debug)]
struct ShootingStar {
    /// Normalized coordinates inside the sky box (`0..1`).
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    life: f64,
    max_life: f64,
}

#[derive(Debug)]
struct Aurora {
    ps: PixelScene,
    seed: f64,
    rng: Rng,
    crew: Crew,
    phase: f64,
    ripple: f64,
    cirrus_x: f64,
    boat_t: f64,
    dust_t: f64,
    k_smoke: f64,
    k_blue: f64,
    meteor: Option<ShootingStar>,
    meteor_cd: f64,
}

struct Pal {
    sky_top: u32,
    sky_mid: u32,
    sky_bot: u32,
    cirrus_top: u32,
    cirrus_shade: u32,
    water_tint: u32,
    band_low: u32,
    band_mid: u32,
    band_high: u32,
    pillar_day: u32,
    sundog_warm: u32,
    sundog_cool: u32,
    mtn_far: u32,
    mtn_far_lit: u32,
    mtn_mid: u32,
    mtn_mid_lit: u32,
    mtn_near: u32,
    mtn_near_lit: u32,
    snow: u32,
    snow_shade: u32,
    alpenglow: u32,
    tree: u32,
    cabin: u32,
    cabin_dark: u32,
    boat: u32,
    lamp: u32,
    ice_top: u32,
    ice_side: u32,
    ice_deep: u32,
    spark: u32,
    meteor: u32,
    stratus: u32,
    smoke_wisp: u32,
}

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

impl Aurora {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 37.0 + 13.0),
            crew: Crew::new(4, 30.0, 38.0),
            phase: seed * 2.3,
            ripple: seed * 0.9,
            cirrus_x: seed * 11.0,
            boat_t: seed * 1.4,
            dust_t: 0.0,
            k_smoke: 0.0,
            k_blue: 0.0,
            meteor: None,
            meteor_cd: 75.0,
        }
    }

    fn palette(&self, d: &PixelDials) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let sky_hue = hue.map(|h| shift_hue(h, -22.0));
        let mid_hue = hue.map(|h| shift_hue(h, 28.0));
        let crown_hue = hue.map(|h| shift_hue(h, 68.0));
        let dawn_hue = hue.map(|h| shift_hue(h, 14.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;

        // Day = golden-rose Arctic sunrise alpenglow; Night = velvety pitch-indigo cosmos
        let day_top = wash_tint(0x214c8f, sky_hue, 0.56, 0.11);
        let day_mid = wash_tint(0x9a78a8, hue, 0.50, 0.09);
        let day_bot = wash_tint(0xf5b186, dawn_hue, 0.58, 0.12);

        let night_top = wash_tint(NIGHT_ZENITH, sky_hue, 0.40, 0.05);
        let night_mid = wash_tint(0x050b18, sky_hue, 0.46, 0.06);
        let night_bot = wash_tint(mix(NIGHT_HORIZON, 0x0b1c30, 0.62), sky_hue, 0.54, 0.07);

        let sky_top = mix(day_top, night_top, n);
        let sky_mid = mix(day_mid, night_mid, n);
        let sky_bot = mix(day_bot, night_bot, n);

        // Luminous aurora spectrum: sharp emerald low edge -> cyan (+28°) -> royal violet (+68°)
        let nat_low = mix(0xffd28e, 0x36f59e, n);
        let nat_mid = mix(0xf290ae, 0x26dce8, n);
        let nat_high = mix(0x8899f0, 0xa24cf7, n);
        let band_low = hero_tint(nat_low, hue, 0.21);
        let band_mid = hero_tint(nat_mid, mid_hue, 0.19);
        let band_high = hero_tint(nat_high, crown_hue, 0.19);

        let pillar_day = hero_tint(0xffe5b2, hue, 0.15);
        let sundog_warm = hero_tint(0xffb574, dawn_hue, 0.19);
        let sundog_cool = hero_tint(0x78e2f5, mid_hue, 0.18);

        let cirrus_top = mix(
            wash_tint(0xffece2, dawn_hue, 0.22, 0.04),
            wash_tint(0x223048, sky_hue, 0.34, 0.04),
            n,
        );
        let cirrus_shade = mix(
            wash_tint(0xc9bdd8, sky_hue, 0.32, 0.05),
            wash_tint(0x111a2c, sky_hue, 0.34, 0.04),
            n,
        );

        // 3 layered Alpine fjord mountain ranges (misty glacier far, faceted slate mid, dark granite near)
        let mtn_far = mix(wash_tint(0x637ea3, sky_hue, 0.48, 0.07), 0x101c2f, n * 0.88);
        let mtn_far_lit = mix(wash_tint(0x86a2c4, sky_hue, 0.44, 0.07), 0x1a2c46, n * 0.85);
        let mtn_mid = mix(wash_tint(0x3a5170, sky_hue, 0.46, 0.06), 0x0b1322, n * 0.90);
        let mtn_mid_lit = mix(wash_tint(0x557194, sky_hue, 0.42, 0.06), 0x15233a, n * 0.86);
        let mtn_near = mix(wash_tint(0x1d293a, sky_hue, 0.36, 0.04), 0x050911, n * 0.92);
        let mtn_near_lit = mix(wash_tint(0x32445c, sky_hue, 0.34, 0.04), 0x0d1524, n * 0.88);

        let snow = mix(0xf5f9fd, 0xa8c2dc, n * 0.45);
        let snow_shade = mix(0xbcd1e8, 0x5c7694, n * 0.56);
        let alpenglow = wash_tint(0xffc9a6, dawn_hue, 0.35, 0.08);

        let at = |c: u32, sa: f64, ba: f64| apply_tints(c, s, b, 0x707882, sa, ba);
        Pal {
            sky_top: at(sky_top, 0.78, 0.68),
            sky_mid: at(sky_mid, 0.80, 0.68),
            sky_bot: at(sky_bot, 0.82, 0.68),
            cirrus_top: at(cirrus_top, 0.76, 0.52),
            cirrus_shade: at(cirrus_shade, 0.78, 0.55),
            water_tint: apply_tints(
                mix(wash_tint(0x142c47, sky_hue, 0.44, 0.06), 0x030812, n),
                s,
                b,
                0x363d45,
                0.76,
                0.72,
            ),
            band_low: apply_tints(band_low, s, b, 0x9aa3ab, 0.76, 0.82),
            band_mid: apply_tints(band_mid, s, b, 0x848d96, 0.78, 0.82),
            band_high: apply_tints(band_high, s, b, 0x6e7780, 0.80, 0.82),
            pillar_day: at(pillar_day, 0.78, 0.72),
            sundog_warm: at(sundog_warm, 0.80, 0.78),
            sundog_cool: at(sundog_cool, 0.80, 0.72),
            mtn_far: at(mtn_far, 0.68, 0.58),
            mtn_far_lit: at(mtn_far_lit, 0.68, 0.55),
            mtn_mid: at(mtn_mid, 0.62, 0.54),
            mtn_mid_lit: at(mtn_mid_lit, 0.62, 0.52),
            mtn_near: at(mtn_near, 0.54, 0.48),
            mtn_near_lit: at(mtn_near_lit, 0.54, 0.48),
            snow: apply_tints(snow, s, b, 0xbec5cc, 0.42, 0.30),
            snow_shade: apply_tints(snow_shade, s, b, 0x8a939c, 0.48, 0.40),
            alpenglow: at(alpenglow, 0.72, 0.72),
            tree: mix(0x102126, 0x04080d, n * 0.84),
            cabin: mix(0x6e472d, 0x241914, n * 0.72),
            cabin_dark: mix(0x462c1c, 0x150e0b, n * 0.78),
            boat: mix(0x2c1f18, 0x0b090b, n * 0.76),
            lamp: 0xffd266,
            ice_top: apply_tints(
                mix(0xeaf8ff, 0x9acae8, n * 0.45),
                s,
                b,
                0xb8c4ce,
                0.35,
                0.20,
            ),
            ice_side: apply_tints(
                mix(0x8ec4e6, 0x4876a0, n * 0.55),
                s,
                b,
                0x7e8d9a,
                0.40,
                0.25,
            ),
            ice_deep: apply_tints(
                mix(0x4b89b8, 0x224366, n * 0.60),
                s,
                b,
                0x54606c,
                0.42,
                0.30,
            ),
            spark: apply_tints(mix(0xfff6dd, 0xd4ffec, n), s, b, 0xcad2da, 0.50, 0.68),
            meteor: apply_tints(mix(0xffffff, 0xe8fff6, n), s, b, 0xd4dce4, 0.45, 0.55),
            stratus: mix(0x9ea8b2, 0x46505e, n * 0.70),
            smoke_wisp: mix(0xebeef2, 0x828ea0, n * 0.58),
        }
    }

    /// Sharp faceted Alpine ridge height for a mountain range.
    /// `valley_depth` carves a dramatic central fjord channel around `nx = 0.50`.
    #[allow(clippy::too_many_arguments)]
    fn ridge_height(
        &self,
        xf: f64,
        w: f64,
        max_h: f64,
        salt: f64,
        freq: f64,
        valley_center: f64,
        valley_width: f64,
        valley_depth: f64,
    ) -> f64 {
        let nx = xf / w.max(1.0);
        // Scale mountain count gently for wide 120x5 panoramic status bars
        let span = (w / 72.0).clamp(0.82, 2.2);
        let u = nx * freq * span;
        let tri1 =
            1.0 - ((u * 0.62 + self.seed * 0.17 + salt * 0.03).rem_euclid(1.0) * 2.0 - 1.0).abs();
        let tri2 = 1.0 - ((u * 1.32 + salt * 0.11).rem_euclid(1.0) * 2.0 - 1.0).abs();
        let crag = noise1(u * 1.1 + self.seed * 0.6, salt);
        let raw = tri1.powf(1.22) * 0.56 + tri2.powf(1.42) * 0.30 + crag * 0.14;
        let valley = 1.0 - valley_depth * (-((nx - valley_center) / valley_width).powi(2)).exp();
        (raw * valley).max(0.0) * max_h
    }

    /// Evaluate soaring 4-layer volumetric folded aurora curtains (+ peak overhead corona fan).
    fn eval_curtain(
        &self,
        xf: f64,
        yf: f64,
        w: f64,
        shore_y: f64,
        work: f64,
        tall: bool,
    ) -> (f64, f64) {
        let nx = xf / w.max(1.0);
        let ny = yf / shore_y.max(1.0);
        let wide_scale = (w / 68.0).clamp(0.85, 2.5);
        let u = nx * wide_scale;

        let mut intensity = 0.0;
        let mut height_mix = 0.0;

        // 1 serene slow ribbon at idle; 2 -> 4 soaring full-sky folded curtains when active
        let layers = if work < 0.04 {
            1
        } else if work < 0.28 {
            2
        } else if work < 0.60 {
            3
        } else {
            4
        };

        for i in 0..layers {
            let fi = i as f64;
            let spd = 0.58 + fi * 0.24;
            let fold = (u * (4.1 + fi * 1.75) + self.phase * spd + fi * 2.05 + self.seed).sin()
                * (0.11 + work * 0.085)
                + (u * (8.2 - fi * 0.95) - self.phase * (spd * 0.56) + fi * 1.3).cos()
                    * (0.045 + work * 0.055);

            // Fill 75%+ of the sky with overlapping soaring curtains
            let base_y = if tall {
                0.74 - fi * 0.14 + fold * 0.72
            } else {
                0.66 - fi * 0.13 + fold
            };
            let rise = base_y - ny;
            let span = if tall {
                0.38 + work * 0.34 - fi * 0.02
            } else {
                0.28 + work * 0.38 - fi * 0.022
            };

            if rise > -0.045 && rise < span {
                // Crisp luminous lower emission border transitioning smoothly up into crowns
                let low_edge = smoothstep(-0.045, 0.042, rise);
                let edge_boost = 1.0 + 0.55 * (-((rise - 0.04) / 0.055).powi(2)).exp();
                let top_fade = (1.0 - clamp01(rise / span)).powf(1.38);

                // Shimmering vertical fluted magnetic ray striations
                let ray_freq = (if tall { 17.0 } else { 21.0 }) + fi * 6.5;
                let ray = 0.54
                    + 0.44 * (u * ray_freq + fold * 8.5 + self.phase * (1.05 + fi * 0.32)).sin()
                    + 0.24 * (u * ray_freq * 1.85 - self.phase * 1.25 + fi * 2.7).cos();
                let ray = clamp(ray, 0.22, 1.18);

                let envelope = if i == 0 {
                    // Calm glowing ribbon at idle, soaring vivid curtain when active
                    0.30 + work * 0.85
                } else {
                    smoothstep((fi - 0.9) * 0.25, fi * 0.26 + 0.14, work) * (0.86 - fi * 0.11)
                };
                // Gently taper single idle ribbon near far corners; full edge-to-edge when active
                let width_mask = if work < 0.08 {
                    let e = 1.0 - ((nx - 0.50) / 0.42).powi(2);
                    lerp(clamp01(e).powf(0.75), 1.0, work / 0.08)
                } else {
                    1.0
                };

                let val = low_edge * edge_boost * top_fade * ray * envelope * width_mask;
                if val > 0.001 {
                    let hm = clamp01(rise / span);
                    height_mix = (height_mix * intensity + hm * val) / (intensity + val);
                    intensity += val;
                }
            }
        }

        // Breathtaking slow-turning overhead magnetic corona fan (levels 8-10, and subtle zenith in tall!)
        let corona_k = if tall {
            smoothstep(0.32, 1.0, work) * 0.82
        } else {
            smoothstep(0.68, 1.0, work) * 0.78
        };
        if corona_k > 0.01 {
            let cx = 0.50 + (self.phase * 0.20).sin() * (if tall { 0.12 } else { 0.18 });
            let cy = if tall { 0.06 } else { 0.04 };
            let dx = (nx - cx) * (if tall { 1.05 } else { 1.35 });
            let dy = (ny - cy).max(0.012);
            let ang = dx.atan2(dy);
            let rays = (0.5 + 0.5 * (ang * 15.0 + self.phase * 1.35).sin()).powi(2) * 0.72
                + (0.5 + 0.5 * (ang * 27.0 - self.phase * 0.85).cos()).powi(2) * 0.28;
            let dist = (dx * dx + dy * dy * (if tall { 0.95 } else { 1.45 })).sqrt();
            let rad = clamp01(1.0 - dist * 0.92).powf(1.15);
            let corona = rays * rad * corona_k;
            if corona > 0.001 {
                let c_hm = clamp01(0.78 - dy * 0.55);
                height_mix = (height_mix * intensity + c_hm * corona) / (intensity + corona);
                intensity += corona;
            }
        }

        (clamp01(intensity), clamp01(height_mix))
    }

    fn aurora_color(pal: &Pal, hm: f64) -> u32 {
        if hm < 0.42 {
            mix(pal.band_low, pal.band_mid, hm / 0.42)
        } else {
            mix(pal.band_mid, pal.band_high, (hm - 0.42) / 0.58)
        }
    }

    fn render(&self, p: &mut Painter, d: &PixelDials) {
        if p.w == 0 || p.h == 0 {
            return;
        }
        let w = p.w as f64;
        let h = p.h as f64;
        let work = work_factor(&self.ps.dials, d.level);
        let pal = self.palette(d);
        let smoke_dim = 1.0 - self.k_smoke * 0.65;

        // Bottom ~38% band mirror fjord, ~28% tall mirror basin
        let shore_y = if d.tall {
            (h * 0.72).clamp(3.0, (h - 3.0).max(3.0))
        } else {
            (h * 0.62).clamp(2.5, (h - 2.0).max(2.5))
        };
        let shore_py = (shore_y.round() as usize).clamp(1, p.h.saturating_sub(1).max(1));

        // 1. Rich 3-stop Arctic sky gradient (zenith -> rose-lavender mid -> alpenglow / indigo horizon)
        let sky_den = shore_py.max(1) as f64;
        for y in 0..shore_py {
            let fy = y as f64 / sky_den;
            let row = if fy < 0.52 {
                mix(pal.sky_top, pal.sky_mid, fy / 0.52)
            } else {
                mix(pal.sky_mid, pal.sky_bot, (fy - 0.52) / 0.48)
            };
            for x in 0..p.w {
                p.set(x as f64, y as f64, row, false);
            }
        }

        // 2. Crisp sparse twinkling Arctic stars & shared Flow moon at night
        draw_night_sky(
            p,
            d.columns,
            d.rows,
            d.tall,
            shore_py,
            d.night,
            d.t,
            self.seed + 5.0,
            !d.tall || d.rows >= 6,
            self.k_smoke * 0.85,
        );

        // 3. Drifting thin pastel polar cirrus clouds (vivid rose-gold in day, hush at night)
        let cirrus_vis = lerp(0.68, 0.16, d.night) * (1.0 - self.k_smoke * 0.5);
        if cirrus_vis > 0.04 && shore_py >= 3 {
            let period = 84.0;
            let tiles = ((w + 24.0) / period).ceil().max(1.0) as i32;
            let wisps: [(f64, f64, f64, f64); 4] = [
                (8.0, 0.22, 11.0, 0.85),
                (30.0, 0.36, 8.5, 0.72),
                (52.0, 0.16, 12.5, 0.90),
                (70.0, 0.42, 9.0, 0.68),
            ];
            for (i, &(ox, yf, rx, ry)) in wisps.iter().enumerate() {
                let spd = 0.55 + (i as f64) * 0.15;
                let cy = (yf * shore_y).max(0.6);
                let ry_s = (ry * (shore_y / 12.0).clamp(0.55, 1.35)).max(0.5);
                let base_x = (ox + self.cirrus_x * spd + self.seed * 5.0).rem_euclid(period);
                for tile in -1..=tiles {
                    let cx = base_x + tile as f64 * period;
                    if cx + rx < 0.0 || cx - rx > w {
                        continue;
                    }
                    let x0 = (cx - rx).floor().max(0.0) as usize;
                    let x1 = ((cx + rx).ceil() as usize).min(p.w);
                    let y0 = (cy - ry_s).floor().max(0.0) as usize;
                    let y1 = ((cy + ry_s).ceil() as usize).min(shore_py);
                    for y in y0..y1 {
                        let dy = (y as f64 + 0.5 - cy) / ry_s;
                        let c = if dy > 0.15 {
                            pal.cirrus_shade
                        } else {
                            pal.cirrus_top
                        };
                        for x in x0..x1 {
                            let dx = (x as f64 + 0.5 - cx) / rx;
                            let r2 = dx * dx + dy * dy;
                            if r2 < 1.0 {
                                let streak = (1.0 - r2).powf(1.25);
                                blend_px(
                                    p,
                                    x as f64,
                                    y as f64,
                                    c,
                                    streak * cirrus_vis * 0.55,
                                    false,
                                );
                            }
                        }
                    }
                }
            }
        }

        // 4. Daytime Arctic golden sunrise sun-pillar + twin rainbow parhelion (sundog) arcs
        let day_k = (1.0 - d.night) * smoke_dim;
        if day_k > 0.04 {
            let sun_x = w * 0.50;
            let sun_glow_r = (w * 0.14).clamp(4.0, 14.0);
            soft_orb(
                p,
                sun_x,
                shore_y - 0.6,
                sun_glow_r,
                pal.pillar_day,
                day_k * (0.28 + work * 0.14),
                true,
            );
            let pillar_w = (1.6 + work * 3.8).min(w * 0.12);
            let pillar_h = shore_y * (0.46 + work * 0.52);
            let dog_off = (w * 0.22).clamp(4.5, 28.0);
            let dog_w = (1.8 + work * 1.6).clamp(0.5, (w * 0.09).max(0.5));
            for y in 0..shore_py {
                let rise = (shore_y - y as f64) / pillar_h.max(1.0);
                if rise > 1.0 {
                    continue;
                }
                let vf = (1.0 - clamp01(rise)).powf(1.28);
                // Slight outward bow of true ice-crystal 22° parhelion halo arcs
                let arc_bow = (rise * 1.15 - 0.32).powi(2) * (dog_off * 0.24);
                for x in 0..p.w {
                    let dx = (x as f64 + 0.5 - sun_x).abs();
                    if dx < pillar_w * 2.6 {
                        let hf = (-(dx / pillar_w).powi(2)).exp();
                        add_px(
                            p,
                            x as f64,
                            y as f64,
                            pal.pillar_day,
                            day_k * vf * hf * (0.22 + work * 0.18),
                        );
                    }
                    // Flanking twin rainbow-tinted sundog (parhelion) arcs
                    let dog_vis = 0.18 + work * 0.62;
                    let target_d = (dog_off - arc_bow).max(pillar_w * 1.6);
                    let delta = dx - target_d;
                    let norm = delta.abs() / dog_w;
                    if norm < 1.2 {
                        let env = (1.0 - (norm / 1.2).powi(2)) * vf * dog_vis * day_k * 0.24;
                        // Inner edge warm golden-rose, outer edge prism glacier-cyan
                        let spec = clamp01(0.5 + delta / (dog_w * 1.4));
                        let sc = mix(pal.sundog_warm, pal.sundog_cool, spec);
                        add_px(p, x as f64, y as f64, sc, env);
                    }
                }
            }
        }

        // 5. Soaring 4-layer volumetric folded aurora curtains (+ capture per-column bounce light!)
        let curtain_vis = lerp(0.24 + work * 0.16, 1.24, d.night) * smoke_dim;
        let mut col_glow = vec![0.0_f64; p.w];
        let mut col_hm = vec![0.0_f64; p.w];
        for y in 0..shore_py {
            let yf = y as f64;
            for x in 0..p.w {
                let (val, hm) = self.eval_curtain(x as f64, yf, w, shore_y, work, d.tall);
                if val > 0.012 {
                    let c = Self::aurora_color(&pal, hm);
                    add_px(p, x as f64, yf, c, val * curtain_vis);
                    if val > col_glow[x] {
                        col_glow[x] = val;
                        col_hm[x] = hm;
                    }
                }
            }
        }

        // 6. Companion vertical tinted aurora resonance ribbons rising above right-bank camps
        for m in &self.crew.mates {
            let frac = 0.64 + (m.slot as f64 + 0.5) / self.crew.capacity.max(1) as f64 * 0.30;
            let mx = w * frac;
            let p_str = m.here * (0.24 + m.busy * 0.58) * smoke_dim;
            let p_col = companion_color(m.slot, m.seed);
            let p_h = shore_y * (0.42 + m.busy * 0.52);
            let y0 = (shore_y - p_h).floor().max(0.0) as usize;
            for y in y0..shore_py {
                let rise = (shore_y - y as f64) / p_h.max(1.0);
                let sway = (rise * 4.5 + self.phase * 1.1 + m.slot as f64).sin() * 0.7;
                let fade = (1.0 - rise).powf(1.22)
                    * (0.68 + 0.32 * (self.phase * 1.4 + m.slot as f64 * 1.7).sin());
                let px = mx + sway;
                add_px(p, px, y as f64, p_col, p_str * fade * 0.58);
                if w >= 36.0 {
                    add_px(p, px - 1.0, y as f64, p_col, p_str * fade * 0.25);
                    add_px(p, px + 1.0, y as f64, p_col, p_str * fade * 0.25);
                }
            }
        }

        // 7. Three layered jagged Alpine fjord mountain ranges with live aurora bounce light!
        let far_max = (shore_y * 0.54).clamp(2.0, if d.tall { 22.0 } else { 11.5 });
        let mid_max = (shore_y * 0.44).clamp(1.7, if d.tall { 17.5 } else { 9.2 });
        let near_max = (shore_y * 0.37).clamp(1.4, if d.tall { 14.0 } else { 7.6 });

        for x in 0..p.w {
            let xf = x as f64;
            let g_k = col_glow[x];
            let bounce_col = Self::aurora_color(&pal, col_hm[x] * 0.45);
            let bounce_amt = clamp01(g_k * (0.30 + work * 0.34) * (0.28 + 0.72 * d.night));
            let day_glow_amt = (1.0 - d.night) * 0.32;
            let snow_lit = mix(
                mix(pal.snow, pal.alpenglow, day_glow_amt),
                bounce_col,
                bounce_amt,
            );
            let snow_cool = mix(pal.snow_shade, bounce_col, bounce_amt * 0.55);

            // Far misty glacier range (fills the back of the dramatic fjord notch)
            let fh = self.ridge_height(xf, w, far_max, 11.0, 5.2, 0.50, 0.28, 0.38);
            let fh_r = self.ridge_height(xf + 1.0, w, far_max, 11.0, 5.2, 0.50, 0.28, 0.38);
            let f_lit_side = fh_r > fh;
            let fy = (shore_y - fh).floor().max(0.0) as usize;
            let f_snow_rows = if fh > far_max * 0.46 {
                ((fh - far_max * 0.42) * if f_lit_side { 0.52 } else { 0.28 }).max(1.0) as usize
            } else {
                0
            };
            for y in fy..shore_py {
                let d_top = y - fy;
                let c = if d_top < f_snow_rows {
                    let s_c = if f_lit_side { snow_lit } else { snow_cool };
                    mix(pal.mtn_far, s_c, if d_top == 0 { 0.78 } else { 0.55 })
                } else if f_lit_side {
                    pal.mtn_far_lit
                } else {
                    pal.mtn_far
                };
                p.set(xf, y as f64, c, d_top == 0);
            }

            // Mid faceted blue-slate ridge framing the fjord walls
            let mh = self.ridge_height(xf, w, mid_max, 29.0, 6.4, 0.50, 0.24, 0.66);
            let mh_r = self.ridge_height(xf + 1.0, w, mid_max, 29.0, 6.4, 0.50, 0.24, 0.66);
            let m_lit_side = mh_r > mh;
            let my = (shore_y - mh).floor().max(0.0) as usize;
            let m_snow_rows = if mh > mid_max * 0.48 {
                ((mh - mid_max * 0.44) * if m_lit_side { 0.56 } else { 0.26 }).max(1.0) as usize
            } else {
                0
            };
            for y in my..shore_py {
                let d_top = y - my;
                let c = if d_top < m_snow_rows {
                    if m_lit_side {
                        snow_lit
                    } else {
                        mix(pal.mtn_mid, snow_cool, 0.72)
                    }
                } else if m_lit_side {
                    mix(pal.mtn_mid_lit, bounce_col, bounce_amt * 0.22)
                } else {
                    pal.mtn_mid
                };
                p.set(xf, y as f64, c, d_top <= 1);
            }

            // Near dark granite peninsulas framing a wide dramatic central water channel
            let nh = self.ridge_height(xf, w, near_max, 53.0, 7.2, 0.50, 0.21, 0.90);
            if nh >= 0.55 {
                let nh_r = self.ridge_height(xf + 1.0, w, near_max, 53.0, 7.2, 0.50, 0.21, 0.90);
                let n_lit_side = nh_r > nh;
                let ny = (shore_y - nh).floor().max(0.0) as usize;
                let n_snow_rows = if nh > near_max * 0.55 {
                    ((nh - near_max * 0.50) * if n_lit_side { 0.48 } else { 0.20 }).max(1.0)
                        as usize
                } else {
                    0
                };
                for y in ny..shore_py {
                    let d_top = y - ny;
                    let c = if d_top < n_snow_rows {
                        if n_lit_side {
                            snow_lit
                        } else {
                            snow_cool
                        }
                    } else if n_lit_side {
                        mix(pal.mtn_near_lit, bounce_col, bounce_amt * 0.18)
                    } else {
                        pal.mtn_near
                    };
                    p.set(xf, y as f64, c, true);
                }
            }
        }

        // 8. Dark jagged silhouette spruce pine tree treeline hugging both peninsulas
        let cabin_x = (w * 0.20).clamp(3.0, (w * 0.34).max(3.0)).round();
        if w >= 28.0 && shore_py >= 4 {
            let step = if w >= 60.0 { 3 } else { 4 };
            let mut tx = 1usize;
            while tx + 1 < p.w {
                let nx = tx as f64 / w;
                let on_peninsula = nx < 0.35 || nx > 0.65;
                let near_cabin = (tx as f64 - cabin_x).abs() < 4.2;
                let h_rand = hash1(tx as f64 * 31.0 + self.seed * 7.0);
                if on_peninsula && !near_cabin && h_rand > 0.28 {
                    let th = if shore_py >= 10 && h_rand > 0.68 {
                        3usize
                    } else if shore_py >= 6 && h_rand > 0.45 {
                        2usize
                    } else {
                        1usize
                    };
                    let base_y = shore_py - 1;
                    p.set(tx as f64, base_y as f64, pal.tree, true);
                    if th >= 2 && base_y >= 1 {
                        p.set(tx as f64, (base_y - 1) as f64, pal.tree, true);
                        if th >= 3 && w >= 48.0 {
                            p.set((tx - 1) as f64, base_y as f64, pal.tree, true);
                            p.set((tx + 1) as f64, base_y as f64, pal.tree, true);
                        }
                    }
                    if th >= 3 && base_y >= 2 {
                        p.set(tx as f64, (base_y - 2) as f64, pal.tree, true);
                    }
                }
                tx += step;
            }
        }

        // 9. Hero glowing A-frame Arctic timber cabin on left shore (painted before mirror!)
        let cabin_y = (shore_py - 1) as f64;
        let big_cabin = w >= 44.0 && shore_py >= 7;
        let breathe = 0.5 + 0.5 * (d.t * 0.055 + self.seed).sin();
        let win_c = mix(0xffb545, pal.lamp, 0.38 + 0.62 * breathe);
        if big_cabin {
            // Compact wide-base dark timber Nordic cabin with snow-dusted eaves & warm window
            let roof_hi = mix(pal.cabin, pal.snow_shade, 0.55);
            let roof_lo = mix(pal.cabin_dark, pal.mtn_near, 0.35);
            p.set(cabin_x - 2.0, cabin_y, pal.cabin_dark, true);
            p.set(cabin_x - 1.0, cabin_y, pal.cabin, true);
            p.set(cabin_x, cabin_y, pal.cabin_dark, true);
            p.set(cabin_x + 1.0, cabin_y, pal.cabin, true);
            p.set(cabin_x + 2.0, cabin_y, pal.cabin_dark, true);

            p.set(cabin_x - 2.0, cabin_y - 1.0, roof_hi, true);
            p.set(cabin_x - 1.0, cabin_y - 1.0, pal.cabin_dark, true);
            p.set(cabin_x, cabin_y - 1.0, pal.cabin, true);
            p.set(cabin_x + 1.0, cabin_y - 1.0, pal.cabin_dark, true);
            p.set(cabin_x + 2.0, cabin_y - 1.0, roof_lo, true);

            p.set(cabin_x - 1.0, cabin_y - 2.0, roof_hi, true);
            p.set(cabin_x, cabin_y - 2.0, roof_hi, true);
            p.set(cabin_x + 1.0, cabin_y - 2.0, roof_lo, true);

            p.lamp(cabin_x - 1.0, cabin_y, win_c);
            p.lamp(cabin_x + 1.0, cabin_y, mix(0xffa43c, win_c, 0.72));
        } else {
            let roof_hi = mix(pal.cabin, pal.snow_shade, 0.50);
            p.set(cabin_x - 1.0, cabin_y, pal.cabin_dark, true);
            p.set(cabin_x + 1.0, cabin_y, pal.cabin_dark, true);
            if shore_py >= 3 {
                p.set(cabin_x - 1.0, cabin_y - 1.0, roof_hi, true);
                p.set(cabin_x, cabin_y - 1.0, roof_hi, true);
                p.set(cabin_x + 1.0, cabin_y - 1.0, pal.cabin_dark, true);
            }
            p.lamp(cabin_x, cabin_y, win_c);
        }

        // 10. Companion shoreline camp-cabins & glowing explorer tents along right bank
        for m in &self.crew.mates {
            let frac = 0.64 + (m.slot as f64 + 0.5) / self.crew.capacity.max(1) as f64 * 0.30;
            let mx = (w * frac).round();
            if (mx - cabin_x).abs() < 4.5 || mx >= w - 1.5 {
                continue;
            }
            let lc = companion_color(m.slot, m.seed);
            let tent_body = mix(pal.mtn_near, mix(lc, 0x1a202c, d.night * 0.42), m.here);
            let lit = if m.waiting {
                if beckon(m, d.t) {
                    0xffe26a
                } else {
                    mix(lc, 0x10141e, 0.72)
                }
            } else if failed(Some(m)) {
                0x6c727a
            } else if resting(Some(m)) {
                mix(lc, 0x1c2330, 0.52)
            } else {
                mix(lc, 0xfff2c6, 0.48)
            };
            // Alternate cozy small camp-cabin & glowing triangular explorer tent
            let is_tent = m.slot % 2 == 1;
            if w >= 42.0 && shore_py >= 5 {
                p.set(mx - 1.0, cabin_y, tent_body, true);
                p.set(mx + 1.0, cabin_y, mix(tent_body, 0x070a10, 0.35), true);
                if is_tent {
                    p.set(mx, cabin_y - 1.0, tent_body, true);
                } else {
                    p.set(mx - 1.0, cabin_y - 1.0, pal.snow, true);
                    p.set(mx, cabin_y - 1.0, pal.snow, true);
                    p.set(mx + 1.0, cabin_y - 1.0, pal.snow_shade, true);
                }
            }
            p.lamp(mx, cabin_y, mix(pal.mtn_near, lit, m.here));
        }

        // 11. Ultra-smooth upside-down mirror fjord reflection across bottom ~38% (~28% tall)
        let water_h = p.h.saturating_sub(shore_py).max(1) as f64;
        let mirror_scale = (shore_y / water_h).clamp(0.75, 1.85);
        for y in shore_py..p.h {
            let dy = (y - shore_py) as f64;
            let df = dy / water_h;
            let rip_amp = lerp(0.18, 1.35, work) + df * lerp(0.28, 1.25, work);
            let src_y = (shore_py as f64 - 1.0 - dy * mirror_scale)
                .round()
                .clamp(0.0, (shore_py - 1) as f64);
            for x in 0..p.w {
                let xf = x as f64;
                // Layered slow sinusoidal ripples slicing smoothly edge-to-edge
                let shift = (dy * 1.15 + self.ripple + xf * 0.11).sin() * rip_amp
                    + (dy * 2.2 - self.ripple * 0.65 + xf * 0.06).cos() * (rip_amp * 0.35);
                let sx = (xf + shift).round().clamp(0.0, w - 1.0);
                let reflected = p.get(sx, src_y);
                // Keep reflection luminous so full aurora ribbons glow vividly in the fjord!
                let dark = 0.24 + df * 0.30 + (1.0 - d.night) * 0.08;
                let mut col = mix(reflected, pal.water_tint, clamp01(dark));

                // Silky horizontal surface wave ripple glints
                let rip = (dy * 2.05 - self.ripple * 1.2 + xf * 0.22).sin();
                if rip > 0.84 {
                    let glint_c = mix(reflected, pal.snow, 0.28);
                    col = mix(col, glint_c, (rip - 0.84) * (1.1 + work * 1.2));
                }
                p.set(xf, y as f64, col, false);
            }
        }

        // Shimmering extended golden reflections beneath the A-frame cabin & companion lamps
        let ref_rows = p.h.min(shore_py + if h >= 16.0 { 6 } else { 4 });
        for ry in shore_py..ref_rows {
            let df = (ry - shore_py) as f64;
            let wob = (self.ripple * 1.35 + df * 1.65).sin() * (0.35 + work * 0.72);
            let a = (0.58 - df * 0.09).max(0.08);
            blend_px(p, cabin_x + wob, ry as f64, win_c, a, false);
            if big_cabin {
                blend_px(
                    p,
                    cabin_x - 1.0 + wob * 0.8,
                    ry as f64,
                    win_c,
                    a * 0.65,
                    false,
                );
                blend_px(
                    p,
                    cabin_x + 1.0 + wob * 0.8,
                    ry as f64,
                    win_c,
                    a * 0.65,
                    false,
                );
            }
        }
        for m in &self.crew.mates {
            let frac = 0.64 + (m.slot as f64 + 0.5) / self.crew.capacity.max(1) as f64 * 0.30;
            let mx = (w * frac).round();
            if (mx - cabin_x).abs() < 4.5 || mx >= w - 1.5 {
                continue;
            }
            let lc = companion_color(m.slot, m.seed);
            let ref_col = if failed(Some(m)) {
                0x6c727a
            } else {
                mix(lc, 0xfff0c2, 0.35)
            };
            for ry in shore_py..p.h.min(shore_py + 3) {
                let df = (ry - shore_py) as f64;
                let wob = (self.ripple * 1.2 + df * 1.5 + m.slot as f64).sin() * 0.45;
                blend_px(
                    p,
                    mx + wob,
                    ry as f64,
                    ref_col,
                    (0.42 - df * 0.12) * m.here,
                    false,
                );
            }
        }

        // 12. Glacial deep-freeze pack-ice floes & small faceted iceberg under Blue tint
        if self.k_blue > 0.08 && shore_py < p.h {
            let floes = (5.0 + self.k_blue * 7.0) as usize;
            for i in 0..floes {
                let fi = i as f64;
                let dir = if i % 2 == 0 { 1.0 } else { -0.65 };
                let fx =
                    (hash1(fi * 53.0 + self.seed) * w + self.ripple * 0.22 * dir).rem_euclid(w);
                let fy =
                    shore_py as f64 + 0.7 + hash1(fi * 29.0 + self.seed) * (water_h - 1.2).max(0.0);
                let fl = (2.0 + hash1(fi * 11.0) * 4.5 * self.k_blue).round() as usize;
                for dx in 0..fl {
                    let px = fx + dx as f64;
                    let c = if dx == 0 { pal.ice_top } else { pal.ice_side };
                    blend_px(p, px, fy, c, self.k_blue * 0.85, false);
                }
            }
            // Small gleaming faceted drifting iceberg silhouette in the fjord channel
            if w >= 28.0 && water_h >= 3.0 {
                let berg_x = (w * 0.62 + (self.ripple * 0.08).sin() * 2.5).round();
                let berg_y = (shore_py as f64 + water_h * 0.48).floor().min(h - 1.0);
                let bh: i32 = if water_h >= 7.0 { 3 } else { 2 };
                for row in 0..bh {
                    let hw = bh - row;
                    let py = berg_y - row as f64;
                    for dx in -hw..=hw {
                        let ic = if dx < 0 {
                            pal.ice_top
                        } else if dx == 0 {
                            pal.ice_side
                        } else {
                            pal.ice_deep
                        };
                        blend_px(p, berg_x + dx as f64, py, ic, self.k_blue * 0.92, true);
                    }
                }
                // Subtle submerged glacial reflection shelf right beneath the iceberg
                if berg_y + 1.0 < h {
                    for dx in -bh..=bh {
                        blend_px(
                            p,
                            berg_x + dx as f64,
                            berg_y + 1.0,
                            pal.ice_deep,
                            self.k_blue * 0.45,
                            false,
                        );
                    }
                }
            }
        }

        // 13. Tiny calm silhouetted wooden rowboat with warm bow lantern & double reflection
        if shore_py + 1 < p.h && w >= 20.0 {
            let bx = (w * (0.48 + (self.boat_t * 0.085).sin() * 0.11)).round();
            let by =
                (shore_py as f64 + (water_h * 0.42).clamp(1.0, (water_h - 1.0).max(1.0))).floor();
            let lan_c = mix(0xffb848, 0xffe896, 0.45 + 0.55 * (d.t * 0.05 + 1.1).sin());
            if w >= 34.0 {
                p.set(bx - 1.0, by, pal.boat, true);
                p.set(bx, by, pal.boat, true);
                p.set(bx + 1.0, by, pal.boat, true);
                p.set(bx + 2.0, by, pal.boat, true);
                if by >= shore_py as f64 + 1.0 && water_h >= 5.0 {
                    // Tiny silhouetted seated figure mid-boat
                    p.set(bx, by - 1.0, pal.boat, true);
                }
                p.lamp(bx + 2.0, (by - 1.0).max(shore_py as f64), lan_c);
                // Soft double golden bow-lantern reflection in calm dark fjord water
                for d_r in 1..=2 {
                    let ry = by + d_r as f64;
                    if ry < h {
                        let wob = (self.ripple * 1.4 + d_r as f64 * 1.8).sin() * 0.4;
                        let a = if d_r == 1 { 0.62 } else { 0.34 };
                        blend_px(p, bx + 2.0 + wob, ry, lan_c, a, false);
                        blend_px(p, bx + 1.0 + wob * 0.7, ry, lan_c, a * 0.45, false);
                    }
                }
            } else {
                p.set(bx - 1.0, by, pal.boat, true);
                p.set(bx, by, pal.boat, true);
                p.lamp(bx + 1.0, by, lan_c);
                if by + 1.0 < h {
                    blend_px(p, bx + 1.0, by + 1.0, lan_c, 0.50, false);
                }
            }
        }

        // 14. Gentle slow drifting cabin chimney smoke curl (strictly in open sky cells)
        if shore_py >= 4 && (work > 0.08 || d.night > 0.3) {
            let smoke_top = if big_cabin {
                (cabin_y - 2.6) * 2.0
            } else {
                (cabin_y - 1.4) * 2.0
            };
            let chim_x = cabin_x + 1.0;
            for k in 0..4 {
                let kf = k as f64;
                let rise = (d.t * 0.032 + kf * 1.9) % 7.5;
                let sx = chim_x + rise * 0.22 + (rise * 0.45 + d.t * 0.025).sin() * 0.8;
                let sy = smoke_top - rise;
                let a = (1.0 - rise / 7.5) * 0.46;
                safe_dot(p, sx, sy, mix(pal.sky_bot, pal.smoke_wisp, a));
            }
        }

        // 15. Occasional slow graceful shooting star gliding across upper sky (above level 5)
        if let Some(m) = self.meteor.as_ref().filter(|_| self.k_smoke < 0.72) {
            let frac = m.life / m.max_life.max(1.0);
            let env = smoothstep(0.0, 0.18, frac) * (1.0 - smoothstep(0.72, 1.0, frac));
            let hx = m.x * p.dw as f64;
            let hy = m.y * (shore_py * 2) as f64;
            let vis = env * (0.45 + 0.55 * d.night);
            for seg in 0..5 {
                let sf = seg as f64;
                let tx = hx - m.vx * p.dw as f64 * sf * 1.15;
                let ty = hy - m.vy * (shore_py * 2) as f64 * sf * 1.15;
                let fade = (1.0 - sf / 5.0) * vis;
                if fade > 0.08 {
                    let col = mix(pal.sky_top, pal.meteor, clamp01(fade * 1.25));
                    safe_dot(p, tx, ty, col);
                }
            }
        }

        // 16. Slow drifting braille diamond-dust / sunlit ice-crystal glints
        if work > 0.20 && self.k_smoke < 0.70 {
            let count = ((w * shore_y) * 0.015 * work).clamp(2.0, 26.0) as usize;
            let limit_dy = (shore_py * 2).max(1) as f64;
            for i in 0..count {
                let fi = i as f64;
                let sx = (hash1(fi * 29.1 + self.seed) * p.dw as f64
                    + (self.dust_t * 0.24 + fi).sin() * 1.8)
                    .rem_euclid(p.dw as f64);
                let sy = (hash1(fi * 67.3 + self.seed) * limit_dy + self.dust_t * 0.16)
                    .rem_euclid(limit_dy);
                if (d.t * 0.048 + fi * 3.7).sin() > 0.38 {
                    safe_dot(p, sx, sy, pal.spark);
                }
            }
        }

        // 17. Serene pale polar stratus cloud deck on Smoke tint
        if self.k_smoke > 0.04 {
            for y in 0..shore_py {
                let fy = y as f64 / shore_py.max(1) as f64;
                for x in 0..p.w {
                    let band = noise1(
                        x as f64 * 0.08 + self.cirrus_x * 0.4 + y as f64 * 0.7,
                        self.seed + 91.0,
                    );
                    let a = self.k_smoke * (0.24 + 0.28 * (1.0 - fy * 0.65) + 0.16 * band);
                    blend_px(p, x as f64, y as f64, pal.stratus, a, false);
                }
            }
        }

        // Protect all crisp QUAD mountain facets, trees, cabins, tents, moon, iceberg & rowboat
        clear_dots_on_solid(p);
    }
}

impl Scene for Aurora {
    fn dials(&mut self) -> &mut Dials {
        &mut self.ps.dials
    }

    fn ensure(&mut self, columns: usize, rows: usize) {
        self.ps.ensure(columns, rows);
    }

    fn step(&mut self) {
        let d = self.ps.step();
        let work = work_factor(&self.ps.dials, d.level);
        let at_rest = self.ps.dials.at_rest();
        self.crew
            .update(&self.ps.dials.agents, self.ps.dials.coverage_boost);
        self.k_smoke = ease_tint(self.k_smoke, d.tint == Tint::Smoke);
        self.k_blue = ease_tint(self.k_blue, d.tint == Tint::Blue);

        // HARD USER RULE: SLOW, hypnotic, majestic aurora & mirror fjord pacing
        if at_rest {
            self.phase = (self.phase + 0.003) % (TAU * 8.0);
            self.ripple = (self.ripple + 0.008) % (TAU * 8.0);
            self.cirrus_x += 0.008;
            self.boat_t += 0.012;
        } else {
            self.phase = (self.phase + 0.007 + work * 0.026) % (TAU * 8.0);
            self.ripple = (self.ripple + 0.014 + work * 0.038) % (TAU * 8.0);
            self.cirrus_x += 0.014 + work * 0.028;
            self.boat_t += 0.018 + work * 0.018;
            self.dust_t += 0.06 + work * 0.16;
        }

        // Occasional slow, graceful shooting star above level 5 (work > 0.44)
        if let Some(m) = &mut self.meteor {
            m.x += m.vx;
            m.y += m.vy;
            m.life -= 1.0;
            if m.life <= 0.0 || m.x < -0.1 || m.x > 1.1 || m.y > 0.72 {
                self.meteor = None;
            }
        } else if !at_rest && work > 0.44 {
            self.meteor_cd -= 0.7 + (work - 0.44) * 1.4;
            if self.meteor_cd <= 0.0 {
                let dir = if self.rng.f() < 0.55 { 1.0 } else { -1.0 };
                let max_life = 28.0 + self.rng.f() * 14.0;
                self.meteor = Some(ShootingStar {
                    x: if dir > 0.0 {
                        0.12 + self.rng.f() * 0.42
                    } else {
                        0.46 + self.rng.f() * 0.42
                    },
                    y: 0.05 + self.rng.f() * 0.18,
                    vx: dir * (0.0085 + self.rng.f() * 0.0055),
                    vy: 0.0055 + self.rng.f() * 0.0035,
                    life: max_life,
                    max_life,
                });
                self.meteor_cd = 95.0 + self.rng.f() * 120.0;
            }
        } else {
            self.meteor_cd = self.meteor_cd.max(55.0);
        }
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
