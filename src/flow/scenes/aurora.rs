//! Aurora: Arctic fjord reflecting snow-capped peaks, a tiny glowing shore
//! cabin, and dancing magnetic curtains. Night displays vivid twin-tone aurora
//! over twinkling stars; day transforms into crisp polar twilight alpenglow
//! with a luminous vertical sun-pillar and drifting diamond dust.

use std::f64::consts::TAU;

use crate::flow::cells::Cells;
use crate::flow::crew::{beckon, failed, resting, Crew};
use crate::flow::night::{NIGHT_HORIZON, NIGHT_ZENITH};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{clamp, clamp01, hash1, mix, noise1, smoothstep};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, blend_px, companion_color, custom_def, draw_night_sky,
    ease_tint, hero_tint, lerp, shift_hue, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("aurora", 155.0, |seed| Box::new(Aurora::new(seed)));

#[derive(Debug)]
struct Aurora {
    ps: PixelScene,
    seed: f64,
    crew: Crew,
    phase: f64,
    ripple: f64,
    dust_t: f64,
    k_smoke: f64,
    k_blue: f64,
}

struct Pal {
    sky_top: u32,
    sky_bot: u32,
    water_tint: u32,
    band_low: u32,
    band_mid: u32,
    band_high: u32,
    pillar_day: u32,
    mtn_far: u32,
    mtn_near: u32,
    snow: u32,
    tree: u32,
    cabin: u32,
    lamp: u32,
    ice: u32,
    spark: u32,
}

impl Aurora {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            crew: Crew::new(4, 30.0, 38.0),
            phase: seed * 2.3,
            ripple: seed * 0.9,
            dust_t: 0.0,
            k_smoke: 0.0,
            k_blue: 0.0,
        }
    }

    fn palette(&self, d: &PixelDials) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let sky_hue = hue.map(|h| shift_hue(h, -24.0));
        let mid_hue = hue.map(|h| shift_hue(h, 24.0));
        let crown_hue = hue.map(|h| shift_hue(h, 62.0));
        let n = d.night;

        // Day = crisp polar twilight alpenglow; Night = obsidian Arctic sky
        let day_top = wash_tint(0x284e82, sky_hue, 0.72, 0.11);
        let day_bot = wash_tint(0xd99e8e, hue.map(|h| shift_hue(h, 14.0)), 0.76, 0.12);
        let night_top = wash_tint(NIGHT_ZENITH, sky_hue, 0.32, 0.04);
        let night_bot = wash_tint(mix(NIGHT_HORIZON, 0x0b1a2a, 0.55), sky_hue, 0.48, 0.06);

        let sky_top = mix(day_top, night_top, n);
        let sky_bot = mix(day_bot, night_bot, n);

        // Two-tone emission spectrum (natural emerald -> cyan -> violet)
        let nat_low = mix(0xffd08a, 0x3ef09c, n);
        let nat_mid = mix(0xf28fa8, 0x2fd8e0, n);
        let nat_high = mix(0x8899eb, 0x9c4df5, n);
        let band_low = hero_tint(nat_low, hue, 0.19);
        let band_mid = hero_tint(nat_mid, mid_hue, 0.17);
        let band_high = hero_tint(nat_high, crown_hue, 0.17);

        let pillar_day = hero_tint(0xffe1b0, hue, 0.12);

        let mtn_far = mix(wash_tint(0x4b6485, sky_hue, 0.52, 0.07), 0x0d1522, n * 0.88);
        let mtn_near = mix(wash_tint(0x253244, sky_hue, 0.42, 0.05), 0x070b13, n * 0.9);
        let snow = mix(0xf2f4f8, 0x9db4cc, n * 0.52);

        let s = self.k_smoke;
        let b = self.k_blue;
        Pal {
            sky_top: apply_tints(sky_top, s, b, 0x454b52, 0.78, 0.65),
            sky_bot: apply_tints(sky_bot, s, b, 0x676f78, 0.80, 0.65),
            water_tint: apply_tints(mix(0x162b42, 0x040914, n), s, b, 0x2d333a, 0.75, 0.7),
            band_low: apply_tints(band_low, s, b, 0x8a9299, 0.75, 0.82),
            band_mid: apply_tints(band_mid, s, b, 0x767f87, 0.78, 0.82),
            band_high: apply_tints(band_high, s, b, 0x626a73, 0.80, 0.82),
            pillar_day: apply_tints(pillar_day, s, b, 0xa8b0b8, 0.75, 0.75),
            mtn_far: apply_tints(mtn_far, s, b, 0x3b4047, 0.65, 0.55),
            mtn_near: apply_tints(mtn_near, s, b, 0x24282e, 0.55, 0.5),
            snow: apply_tints(snow, s, b, 0xadb4bc, 0.45, 0.35),
            tree: mix(0x132226, 0x05090d, n * 0.8),
            cabin: mix(0x523726, 0x1a1412, n * 0.75),
            lamp: 0xffd166,
            ice: apply_tints(mix(0xdaf0ff, 0x7da7cf, n * 0.55), s, b, 0x98a4b0, 0.4, 0.3),
            spark: apply_tints(mix(0xfff5db, 0xc9ffe8, n), s, b, 0xc4ccd4, 0.5, 0.7),
        }
    }

    fn mountain_height(&self, xf: f64, w: f64, max_h: f64, salt: f64, freq: f64) -> f64 {
        let nx = xf / w.max(1.0);
        let n1 = noise1(nx * freq + self.seed * 0.7, salt);
        let saw1 = 1.0 - ((nx * freq * 0.65 + self.seed * 0.13).fract() * 2.0 - 1.0).abs();
        let saw2 = 1.0 - ((nx * freq * 1.45 + salt * 0.07).fract() * 2.0 - 1.0).abs();
        let peaks = saw1.powf(1.35) * 0.58 + saw2.powf(1.5) * 0.42;
        // Sculpt a crisp fjord notch right-of-center so reflections breathe
        let valley = 1.0 - 0.62 * (-((nx - 0.54) / 0.24).powi(2)).exp();
        let ridge = (n1 * 0.40 + peaks * 0.60) * valley;
        ridge * max_h
    }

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
        let mut intensity = 0.0;
        let mut height_mix = 0.0;

        // 1 faint ribbon at rest, up to 4 layered sweeping curtains at peak
        let layers = if work < 0.05 {
            1
        } else if work < 0.35 {
            2
        } else if work < 0.7 {
            3
        } else {
            4
        };
        for i in 0..layers {
            let fi = i as f64;
            let spd = 0.65 + fi * 0.28;
            let fold = (nx * (4.2 + fi * 1.9) + self.phase * spd + fi * 2.1 + self.seed).sin()
                * (0.11 + work * 0.08)
                + (nx * (8.5 - fi * 1.1) - self.phase * (spd * 0.62) + fi).cos()
                    * (0.04 + work * 0.05);
            let base_y = 0.52 - fi * 0.11 + fold;
            // Ribbon rises upward from sharp bright lower border `base_y`
            let rise = base_y - ny;
            let tall_scale = if tall { 1.35 } else { 1.0 };
            let span = (0.20 + work * 0.34 - fi * 0.025) * tall_scale;
            if rise > -0.04 && rise < span {
                let low_edge = smoothstep(-0.04, 0.05, rise);
                let top_fade = (1.0 - clamp01(rise / span)).powf(1.55);
                // Vertical fluted magnetic ray striations
                let ray_freq = if tall { 16.0 } else { 22.0 } + fi * 7.0;
                let ray = 0.52
                    + 0.48 * (nx * ray_freq + fold * 9.0 + self.phase * (1.2 + fi * 0.4)).sin()
                    + 0.25 * (nx * ray_freq * 1.9 - self.phase * 1.7 + fi * 3.0).cos();
                let ray = clamp(ray, 0.18, 1.15);
                let envelope = if i == 0 {
                    // Subtle calm whisper at idle, blazing bright when active
                    0.22 + work * 0.88
                } else {
                    smoothstep((fi - 0.8) * 0.28, fi * 0.30 + 0.18, work) * (0.78 - fi * 0.12)
                };
                // Keep idle ribbon gently tapered near the edges
                let width_mask = if work < 0.1 {
                    let e = 1.0 - ((nx - 0.52) / 0.40).powi(2);
                    clamp01(e)
                } else {
                    1.0
                };
                let val = low_edge * top_fade * ray * envelope * width_mask;
                if val > 0.001 {
                    let hm = clamp01(rise / span);
                    height_mix = (height_mix * intensity + hm * val) / (intensity + val);
                    intensity += val;
                }
            }
        }

        // Substorm overhead corona flares at levels 8–10
        if work > 0.68 {
            let ck = smoothstep(0.68, 1.0, work);
            let cx = 0.5 + (self.phase * 0.25).sin() * 0.18;
            let dx = nx - cx;
            let dy = (ny - 0.08).max(0.01);
            let ang = dx.atan2(dy);
            let rays = (0.5 + 0.5 * (ang * 14.0 + self.phase * 2.1).sin()).powi(2);
            let rad = clamp01(1.0 - (dx * dx * 1.4 + dy * dy * 1.8).sqrt());
            let corona = rays * rad * ck * 0.62;
            height_mix =
                clamp01((height_mix * intensity + 0.72 * corona) / (intensity + corona + 1e-6));
            intensity += corona;
        }

        (clamp01(intensity), clamp01(height_mix))
    }

    fn render(&self, p: &mut Painter, d: &PixelDials) {
        let w = p.w as f64;
        let h = p.h as f64;
        let work = work_factor(&self.ps.dials, d.level);
        let pal = self.palette(d);
        let smoke_dim = 1.0 - self.k_smoke * 0.68;

        let shore_y = if d.tall {
            (h * 0.73).min(h - 4.0)
        } else {
            (h * 0.61).min(h - 2.2)
        };
        let shore_py = (shore_y.round() as usize).clamp(2, p.h.saturating_sub(1).max(2));

        // 1. Sky gradient
        for y in 0..shore_py {
            let fy = y as f64 / shore_py.max(1) as f64;
            let row = mix(pal.sky_top, pal.sky_bot, fy.powf(1.2));
            for x in 0..p.w {
                p.set(x as f64, y as f64, row, false);
            }
        }

        // 2. Night stars & moon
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

        // 3. Daytime polar sun-pillar & sundog halo (smoothly hands off to night aurora)
        let day_k = (1.0 - d.night) * smoke_dim;
        if day_k > 0.05 {
            let sun_x = w * 0.58;
            let pillar_w = 1.8 + work * 4.2;
            let pillar_h = shore_y * (0.38 + work * 0.56);
            for y in 0..shore_py {
                let rise = (shore_y - y as f64) / pillar_h.max(1.0);
                if rise > 1.0 {
                    continue;
                }
                let vf = (1.0 - clamp01(rise)).powf(1.4);
                for x in 0..p.w {
                    let dx = (x as f64 - sun_x).abs();
                    if dx < pillar_w * 2.5 {
                        let hf = (-(dx / pillar_w).powi(2)).exp();
                        add_px(
                            p,
                            x as f64,
                            y as f64,
                            pal.pillar_day,
                            day_k * vf * hf * (0.28 + work * 0.34),
                        );
                    }
                    // Subtle parhelion (sundog) side arcs above level 3
                    if work > 0.25 {
                        let ring_d = ((dx - w * 0.22).abs()) / (1.8 + work * 1.4);
                        if ring_d < 1.0 {
                            let sdog = (1.0 - ring_d * ring_d) * vf * (work - 0.25) * 0.35 * day_k;
                            add_px(p, x as f64, y as f64, pal.band_mid, sdog);
                        }
                    }
                }
            }
        }

        // 4. Aurora curtains (vivid at night, delicate luminous veil at polar twilight day)
        let curtain_vis = lerp(0.50 + work * 0.32, 1.18, d.night) * smoke_dim;
        for y in 0..shore_py {
            let yf = y as f64;
            for x in 0..p.w {
                let (val, hm) = self.eval_curtain(x as f64, yf, w, shore_y, work, d.tall);
                if val > 0.015 {
                    let c = if hm < 0.45 {
                        mix(pal.band_low, pal.band_mid, hm / 0.45)
                    } else {
                        mix(pal.band_mid, pal.band_high, (hm - 0.45) / 0.55)
                    };
                    add_px(p, x as f64, yf, c, val * curtain_vis);
                }
            }
        }

        // 5. Companion resonance pillars (one slim vertical shaft per working subagent)
        for m in &self.crew.mates {
            let frac = 0.46 + (m.slot as f64 + 0.5) / self.crew.capacity.max(1) as f64 * 0.46;
            let mx = w * frac;
            let p_str = m.here * (0.22 + m.busy * 0.55) * smoke_dim;
            let p_col = companion_color(m.slot, m.seed);
            let p_h = shore_y * (0.35 + m.busy * 0.52);
            for y in ((shore_y - p_h).max(0.0) as usize)..shore_py {
                let rise = (shore_y - y as f64) / p_h.max(1.0);
                let fade = (1.0 - rise).powf(1.3)
                    * (0.65 + 0.35 * (self.phase * 2.0 + m.slot as f64).sin());
                add_px(p, mx, y as f64, p_col, p_str * fade * 0.55);
                if w >= 40.0 {
                    add_px(p, mx - 1.0, y as f64, p_col, p_str * fade * 0.22);
                    add_px(p, mx + 1.0, y as f64, p_col, p_str * fade * 0.22);
                }
            }
        }

        // 6. Layered snowy mountain ridges
        let far_max = (shore_y * 0.50).clamp(2.2, if d.tall { 22.0 } else { 10.5 });
        let near_max = (shore_y * 0.38).clamp(1.6, if d.tall { 16.0 } else { 8.0 });
        let snow_bounce = mix(
            pal.snow,
            pal.band_low,
            (0.12 + work * 0.26) * (0.4 + 0.6 * d.night),
        );
        for x in 0..p.w {
            let xf = x as f64;
            let fh = self.mountain_height(xf, w, far_max, 11.0, 5.4);
            let nh = self.mountain_height(xf, w, near_max, 37.0, 7.2);
            let fy = (shore_y - fh).floor().max(0.0) as usize;
            let ny = (shore_y - nh).floor().max(0.0) as usize;
            for y in fy..shore_py {
                let is_cap = y == fy && fh > far_max * 0.62;
                let c = if is_cap {
                    mix(pal.mtn_far, snow_bounce, 0.72)
                } else {
                    pal.mtn_far
                };
                p.set(xf, y as f64, c, false);
            }
            for y in ny..shore_py {
                let is_cap = y == ny && nh > near_max * 0.64;
                let c = if is_cap { snow_bounce } else { pal.mtn_near };
                p.set(xf, y as f64, c, is_cap);
            }
        }

        // Tiny spruce tips on larger frames
        if w >= 36.0 && shore_py >= 5 {
            for i in 0..((w / 8.0) as usize) {
                let tx = hash1(i as f64 * 41.0 + self.seed) * w;
                if (tx - w * 0.24).abs() < 4.0 {
                    continue;
                }
                p.set(tx, (shore_py - 1) as f64, pal.tree, false);
                if hash1(i as f64 * 17.0 + self.seed) > 0.45 {
                    p.set(tx, (shore_py - 2) as f64, pal.tree, false);
                }
            }
        }

        // 7. Upside-down mirror fjord reflection (samples painted sky directly above!)
        let water_h = (p.h - shore_py).max(1) as f64;
        for y in shore_py..p.h {
            let dy = (y - shore_py) as f64;
            let df = dy / water_h;
            let rip_amp = 0.25 + work * 1.6 + df * (0.4 + work * 1.4);
            let src_y = (shore_py as f64 - 1.0 - dy * (shore_y / water_h).min(1.8))
                .round()
                .clamp(0.0, (shore_py - 1) as f64);
            for x in 0..p.w {
                let xf = x as f64;
                let shift = (dy * 1.35 + self.ripple + xf * 0.14).sin() * rip_amp;
                let sx = (xf + shift).round().clamp(0.0, w - 1.0);
                let reflected = p.get(sx, src_y);
                let dark = 0.34 + df * 0.28 + (1.0 - d.night) * 0.08;
                let mut col = mix(reflected, pal.water_tint, clamp01(dark));
                // Subtle horizontal wave ripple highlight lines
                let rip = (dy * 2.1 - self.ripple * 1.4 + xf * 0.28).sin();
                if rip > 0.86 {
                    col = mix(col, mix(reflected, pal.snow, 0.25), 0.16 + work * 0.18);
                }
                p.set(xf, y as f64, col, false);
            }
        }

        // Pack ice floes creeping across the fjord under Blue context tint
        if self.k_blue > 0.12 {
            let floes = (4.0 + self.k_blue * 6.0) as usize;
            for i in 0..floes {
                let fi = i as f64;
                let fx = (hash1(fi * 53.0 + self.seed) * w
                    + self.ripple * 0.25 * (if i % 2 == 0 { 1.0 } else { -0.6 }))
                .rem_euclid(w);
                let fy =
                    shore_py as f64 + 0.8 + hash1(fi * 29.0 + self.seed) * (water_h - 1.2).max(0.0);
                let fl = 2.0 + hash1(fi * 11.0) * 4.0 * self.k_blue;
                for dx in 0..(fl as usize) {
                    blend_px(p, fx + dx as f64, fy, pal.ice, self.k_blue * 0.78, false);
                }
            }
        }

        // 8. Hero shore cabin + warm golden window + reflected light streak
        let cabin_x = (w * 0.24).clamp(3.0, w - 5.0).round();
        let cabin_y = (shore_py - 1) as f64;
        p.set(cabin_x - 1.0, cabin_y, pal.cabin, true);
        p.set(cabin_x + 1.0, cabin_y, pal.cabin, true);
        if shore_py >= 3 {
            p.set(cabin_x - 1.0, cabin_y - 1.0, pal.snow, true);
            p.set(cabin_x, cabin_y - 1.0, pal.snow, true);
            p.set(cabin_x + 1.0, cabin_y - 1.0, pal.snow, true);
        }
        let breathe = 0.5 + 0.5 * (d.t * 0.065 + self.seed).sin();
        let win_c = mix(0xffb84d, pal.lamp, 0.4 + 0.6 * breathe);
        p.lamp(cabin_x, cabin_y, win_c);
        // Subtle chimney smoke dot when active
        if work > 0.18 && shore_py >= 4 {
            let cy = (cabin_y - 1.5) * 2.0;
            for k in 0..3 {
                let kf = k as f64;
                let drift = (d.t * 0.12 + kf * 2.1) % 6.0;
                p.dot(
                    cabin_x + 1.0 + (drift * 0.4).sin() * 0.9,
                    (cy - drift).max(0.0),
                    mix(pal.sky_bot, 0xd4dae2, 0.45 * (1.0 - drift / 6.0)),
                );
            }
        }
        // Dancing golden window reflection in fjord water
        for ry in shore_py..p.h.min(shore_py + 5) {
            let df = (ry - shore_py) as f64;
            let wobble = (self.ripple * 1.6 + df * 1.8).sin() * (0.45 + work * 0.9);
            let a = (0.52 - df * 0.10).max(0.08);
            blend_px(p, cabin_x + wobble, ry as f64, win_c, a, false);
        }

        // 9. Companion shoreline lanterns/cabins
        for m in &self.crew.mates {
            let frac = 0.46 + (m.slot as f64 + 0.5) / self.crew.capacity.max(1) as f64 * 0.46;
            let mx = (w * frac).round();
            if (mx - cabin_x).abs() < 3.0 || mx >= w - 1.0 {
                continue;
            }
            let lc = companion_color(m.slot, m.seed);
            let lit = if m.waiting {
                if beckon(m, d.t) {
                    0xffe066
                } else {
                    mix(lc, 0x10141e, 0.7)
                }
            } else if failed(Some(m)) {
                0x6e737a
            } else if resting(Some(m)) {
                mix(lc, 0x181f2a, 0.55)
            } else {
                mix(lc, 0xfff0c2, 0.45)
            };
            p.lamp(mx, cabin_y, mix(pal.mtn_near, lit, m.here));
            if shore_py < p.h {
                blend_px(p, mx, shore_py as f64, lit, 0.35 * m.here, false);
            }
        }

        // 10. Subtle drifting braille diamond-dust / solar sparkles above level 3
        if work > 0.25 && self.k_smoke < 0.7 {
            let count = ((w * shore_y) * 0.015 * work).clamp(2.0, 26.0) as usize;
            for i in 0..count {
                let fi = i as f64;
                let sx = (hash1(fi * 29.1 + self.seed) * p.dw as f64
                    + (self.dust_t * 0.3 + fi).sin() * 2.0)
                    .rem_euclid(p.dw as f64);
                let sy = (hash1(fi * 67.3 + self.seed) * (shore_py * 2) as f64
                    + self.dust_t * 0.22)
                    % (shore_py * 2).max(1) as f64;
                if ((d.t * 0.18 + fi * 3.7).sin()) > 0.35 {
                    p.dot(sx, sy, pal.spark);
                }
            }
        }

        // 11. Polar cloud haze on Smoke tint
        if self.k_smoke > 0.05 {
            for y in 0..shore_py {
                let fy = y as f64 / shore_py.max(1) as f64;
                let a = self.k_smoke * (0.28 + 0.22 * (1.0 - fy));
                for x in 0..p.w {
                    blend_px(p, x as f64, y as f64, 0x626a74, a, false);
                }
            }
        }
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
        self.crew
            .update(&self.ps.dials.agents, self.ps.dials.coverage_boost);
        self.k_smoke = ease_tint(self.k_smoke, d.tint == Tint::Smoke);
        self.k_blue = ease_tint(self.k_blue, d.tint == Tint::Blue);

        // Whisper-slow ribbon breath & mirror ripple at idle; dramatic substorm dance at peak
        if self.ps.dials.at_rest() {
            self.phase = (self.phase + 0.011) % (TAU * 8.0);
            self.ripple = (self.ripple + 0.025) % (TAU * 8.0);
        } else {
            self.phase = (self.phase + 0.028 + work * 0.14) % (TAU * 8.0);
            self.ripple = (self.ripple + 0.045 + work * 0.16) % (TAU * 8.0);
            self.dust_t += 0.3 + work * 0.9;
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
