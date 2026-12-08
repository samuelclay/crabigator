//! Waterfall: a mossy dark-slate cliff cascade plunging into an emerald gorge pool.
//! Two calm silver threads at idle widen into a roaring multi-chute torrent with
//! billowing mist, prismatic double rainbow (pale moonbow + fireflies at night),
//! a painted arched torii footbridge at the crest, and companion paper boats / salmon.

use std::f64::consts::TAU;

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, finished, resting, Crew};
use crate::flow::night::{NIGHT_HORIZON, NIGHT_ZENITH};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, clamp01, hash1, mix, noise1, smoothstep};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, blend_px, companion_color, custom_def, dot_ring,
    draw_night_sky, ease_tint, hero_tint, lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("waterfall", 185.0, |seed| Box::new(Waterfall::new(seed)));

const RAINBOW: [u32; 6] = [0xff4b4b, 0xff9f38, 0xffe44d, 0x4ae072, 0x46b8ff, 0x9b6bff];

#[derive(Clone, Debug)]
struct Spray {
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
    /// Vertical cascade scroll phase.
    flow_t: f64,
    /// Gentle ambient pool shimmer / firefly clock.
    amb_t: f64,
    /// Smoothed flow intensity (0..1) so chutes open smoothly.
    surge: f64,
    k_smoke: f64,
    k_blue: f64,
    spray: Vec<Spray>,
}

struct Pal {
    sky_top: u32,
    sky_bot: u32,
    cliff_dark: u32,
    cliff_mid: u32,
    cliff_wet: u32,
    moss_dark: u32,
    moss_hi: u32,
    water_hi: u32,
    water_mid: u32,
    water_foam: u32,
    pool_top: u32,
    pool_bot: u32,
    mist: u32,
    bridge: u32,
    bridge_hi: u32,
    flower: u32,
    lantern: u32,
    firefly: u32,
    moonbow: u32,
    ice_hi: u32,
    ice_mid: u32,
    mud_rain: u32,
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
            surge: 0.0,
            k_smoke: 0.0,
            k_blue: 0.0,
            spray: Vec::new(),
        }
    }

    fn palette(&self, d: &PixelDials) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let water_hue = hue.map(|h| shift_hue(h, 22.0));
        let mist_hue = hue.map(|h| shift_hue(h, -32.0));
        let moss_hue = hue.map(|h| shift_hue(h, -48.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;

        let sky_top = mix(wash_tint(0x63b2e3, water_hue, 0.66, 0.11), NIGHT_ZENITH, n);
        let sky_bot = mix(wash_tint(0xc4ebfa, water_hue, 0.60, 0.09), NIGHT_HORIZON, n);

        let cliff_dark = mix(
            wash_tint(0x1f2830, water_hue, 0.42, 0.05),
            0x0a0f18,
            n * 0.78,
        );
        let cliff_mid = mix(
            wash_tint(0x36444e, water_hue, 0.44, 0.06),
            0x151e2c,
            n * 0.76,
        );
        let cliff_wet = mix(
            wash_tint(0x4b5e6b, water_hue, 0.50, 0.07),
            0x203044,
            n * 0.72,
        );

        let moss_dark = mix(
            wash_tint(0x1f5c36, moss_hue, 0.48, 0.09),
            0x0a1f1c,
            n * 0.80,
        );
        let moss_hi = mix(
            wash_tint(0x429e54, moss_hue, 0.48, 0.12),
            0x163b34,
            n * 0.78,
        );

        let water_hi = mix(
            wash_tint(0x9ce8f2, water_hue, 0.62, 0.10),
            0x7aa4c8,
            n * 0.68,
        );
        let water_mid = mix(
            wash_tint(0x3baec2, water_hue, 0.68, 0.12),
            0x30587d,
            n * 0.74,
        );
        let water_foam = mix(
            wash_tint(0xf0fbff, mist_hue, 0.25, 0.04),
            0xb8cfe6,
            n * 0.56,
        );

        let pool_top = mix(
            wash_tint(0x1d9692, water_hue, 0.70, 0.12),
            0x0e2c42,
            n * 0.82,
        );
        let pool_bot = mix(
            wash_tint(0x0c4d54, water_hue, 0.66, 0.10),
            0x051322,
            n * 0.84,
        );
        let mist = mix(
            wash_tint(0xdff7ff, mist_hue, 0.56, 0.08),
            0x5d7ea6,
            n * 0.62,
        );

        // Hero painted torii footbridge & ledge wildflowers
        let bridge_base = hero_tint(0xe04836, hue, 0.20);
        let bridge = mix(bridge_base, mix(bridge_base, 0x121826, 0.44), n);
        let bridge_hi = mix(bridge_base, 0xfff0dc, 0.36 * (1.0 - n * 0.4));
        let flower = hero_tint(0xff7fa8, mist_hue, 0.19);

        let at = |c: u32, sa: f64, ba: f64| apply_tints(c, s, b, 0x6b5c49, sa, ba);
        Pal {
            sky_top: at(sky_top, 0.78, 0.65),
            sky_bot: at(sky_bot, 0.80, 0.65),
            cliff_dark: at(cliff_dark, 0.65, 0.72),
            cliff_mid: at(cliff_mid, 0.65, 0.74),
            cliff_wet: at(cliff_wet, 0.65, 0.78),
            moss_dark: at(moss_dark, 0.74, 0.74),
            moss_hi: at(moss_hi, 0.74, 0.74),
            water_hi: at(water_hi, 0.82, 0.76),
            water_mid: at(water_mid, 0.84, 0.80),
            water_foam: at(water_foam, 0.78, 0.52),
            pool_top: at(pool_top, 0.84, 0.82),
            pool_bot: at(pool_bot, 0.82, 0.84),
            mist: at(mist, 0.76, 0.62),
            bridge: at(bridge, 0.50, 0.50),
            bridge_hi: at(bridge_hi, 0.50, 0.50),
            flower: at(flower, 0.65, 0.62),
            lantern: 0xffd268,
            firefly: 0xffe87a,
            moonbow: at(wash_tint(0xc4daf0, mist_hue, 0.45, 0.08), 0.7, 0.6),
            ice_hi: 0xe6f8ff,
            ice_mid: 0x6ec8ff,
            mud_rain: mix(0x8c7f6c, 0x4b4844, n * 0.55),
        }
    }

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
        let y0 = top_y.floor().max(0.0) as usize;
        let y1 = (bot_y.ceil() as usize).min(p.h);
        let frozen = self.k_blue;

        if half_w < 0.85 {
            // Slender silver braille trickle threads (calm idle signature)
            let dy0 = (top_y * 2.0).floor().max(0.0) as usize;
            let dy1 = ((bot_y * 2.0).ceil() as usize).min(p.dh);
            for dy in dy0..dy1 {
                let fy = dy as f64;
                let shimmer = ((fy - self.flow_t * 0.9 + salt * 7.0) * 0.65).sin();
                if frozen > 0.35 || shimmer > -0.45 {
                    let col = if frozen > 0.35 {
                        mix(pal.ice_mid, pal.ice_hi, shimmer * 0.5 + 0.5)
                    } else if shimmer > 0.4 {
                        pal.water_foam
                    } else {
                        pal.water_hi
                    };
                    p.dot(cx, fy, col);
                }
            }
            return;
        }

        // Frothy tiered quadrant curtain + braille velocity streaks
        for y in y0..y1 {
            let fy = y as f64;
            let frac = clamp01((fy - top_y) / (bot_y - top_y).max(1.0));
            // Slight fan widening toward the plunge pool
            let hw = half_w * (0.86 + frac * 0.32);
            let x0 = (cx - hw).floor().max(0.0) as usize;
            let x1 = ((cx + hw).ceil() as usize).min(p.w);
            for x in x0..x1 {
                let fx = x as f64;
                let edge = ((fx - cx).abs() / hw.max(0.4)).clamp(0.0, 1.0);
                let streak = noise1(
                    fx * 0.72 + salt * 13.0,
                    ((fy - self.flow_t * (1.0 - frozen * 0.82)) * 0.38).floor() + self.seed,
                );
                let crest = frac < 0.14 || frac > 0.86;
                let col = if frozen > 0.45 {
                    // Glacial sapphire icicle veil
                    let icicle = hash1(fx * 29.0 + salt);
                    if frac > 0.45 + icicle * 0.5 && edge > 0.55 {
                        continue;
                    }
                    if streak > 0.55 || edge < 0.25 {
                        mix(pal.water_hi, pal.ice_hi, frozen)
                    } else {
                        mix(pal.water_mid, pal.ice_mid, frozen)
                    }
                } else if crest
                    || (edge < 0.45 && streak > 0.42)
                    || intensity > 0.82 && streak > 0.25
                {
                    pal.water_foam
                } else if edge < 0.82 {
                    mix(pal.water_mid, pal.water_hi, streak)
                } else {
                    mix(pal.cliff_wet, pal.water_hi, (1.0 - edge) * 3.0 * intensity)
                };
                blend_px(p, fx, fy, col, clamp01(intensity * 1.15), false);
            }
            // Delicate braille sparkling spray ticks along chute flanks
            if frozen < 0.4 && intensity > 0.35 && (y + (self.flow_t * 0.7) as usize) % 2 == 0 {
                let jitter = (hash1(fy * 19.0 + salt + (self.flow_t * 0.5).floor()) - 0.5) * 1.2;
                p.dot(cx - hw - 0.3 + jitter, fy * 2.0, pal.water_foam);
                p.dot(cx + hw + 0.3 - jitter, fy * 2.0 + 1.0, pal.water_hi);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_rainbow(
        &self,
        p: &mut Painter,
        pal: &Pal,
        cx: f64,
        cy: f64,
        radius: f64,
        alpha: f64,
        night: f64,
        invert: bool,
    ) {
        if alpha <= 0.04 || radius < 2.2 {
            return;
        }
        let steps = (radius * 4.5).ceil().max(14.0) as usize;
        for band in 0..3 {
            let r = radius + band as f64 * 0.85;
            let color = if night > 0.45 {
                mix(pal.mist, pal.moonbow, 0.7 - band as f64 * 0.15)
            } else {
                let idx = if invert { 5 - band * 2 } else { band * 2 };
                RAINBOW[idx.min(5)]
            };
            for i in 0..=steps {
                let ang = lerp(
                    -std::f64::consts::PI * 0.90,
                    -std::f64::consts::PI * 0.10,
                    i as f64 / steps as f64,
                );
                let bx = cx + ang.cos() * r;
                let by = cy + ang.sin() * r * 0.52;
                if by >= 0.0 && by < p.h as f64 {
                    add_px(p, bx, by, color, alpha * (1.0 - band as f64 * 0.18));
                }
            }
        }
    }

    fn render(&self, p: &mut Painter, d: &PixelDials) {
        let w = p.w as f64;
        let h = p.h as f64;
        if p.w == 0 || p.h == 0 {
            return;
        }
        let work = work_factor(&self.ps.dials, d.level);
        let flow = self.surge;
        let pal = self.palette(d);
        let compact = d.rows <= 5 || d.columns <= 16;
        let wide = !d.tall && p.w >= 48;

        let crest_y = if d.tall {
            (h * 0.16).clamp(3.0, 14.0)
        } else if compact {
            1.4
        } else {
            (h * 0.22).clamp(2.0, 6.0)
        };
        let pool_y = if d.tall {
            (h * 0.80).max(crest_y + 10.0)
        } else if compact {
            (h - 2.0).max(crest_y + 3.0)
        } else {
            (h * 0.74).max(crest_y + 4.0)
        };
        let sky_px = crest_y.ceil().min(h) as usize;

        // 1. Sky backdrop above gorge crest (+ shared night stars & moon)
        for y in 0..sky_px {
            let k = y as f64 / sky_px.max(1) as f64;
            let c = mix(pal.sky_top, pal.sky_bot, k);
            for x in 0..p.w {
                p.set(x as f64, y as f64, c, false);
            }
        }
        draw_night_sky(
            p,
            d.columns,
            d.rows,
            d.tall,
            sky_px,
            d.night,
            d.t,
            self.seed + 19.0,
            d.tall || d.rows >= 8,
            self.k_smoke * 0.75,
        );

        // 2. Dark wet slate cliff walls + mossy ledges framing the gorge
        let gorge_cx = w * 0.50;
        let gorge_hw = if wide {
            w * 0.34
        } else if d.tall {
            w * 0.28
        } else {
            (w * 0.26).max(3.5)
        };
        let cy0 = crest_y.floor().max(0.0) as usize;
        let py0 = (pool_y.floor() as usize).min(p.h);
        for y in cy0..py0 {
            let fy = y as f64;
            let frac = clamp01((fy - crest_y) / (pool_y - crest_y).max(1.0));
            for x in 0..p.w {
                let fx = x as f64;
                let dist_c = (fx - gorge_cx).abs();
                let jagged = (noise1(
                    fy * 0.42 + (if fx < gorge_cx { 1.0 } else { 9.0 }),
                    self.seed,
                ) - 0.5)
                    * 3.0;
                let edge_x = gorge_hw + frac * (if d.tall { 2.5 } else { 1.8 }) + jagged;
                let strata = noise1(fy * 0.55 + fx * 0.14, self.seed + 7.0);
                if dist_c < edge_x {
                    // Recessed dark wet basalt behind the cascade
                    let wet_sheen = if strata > 0.72 {
                        pal.cliff_wet
                    } else {
                        pal.cliff_dark
                    };
                    p.set(fx, fy, wet_sheen, false);
                } else {
                    // Flanking mossy gorge walls
                    let is_lip = y == cy0 || (strata > 0.68 && dist_c < edge_x + 3.5);
                    let col = if is_lip {
                        if hash1(fx * 17.0 + fy * 31.0 + self.seed) > 0.45 {
                            pal.moss_hi
                        } else {
                            pal.moss_dark
                        }
                    } else if strata > 0.48 {
                        pal.cliff_mid
                    } else {
                        pal.cliff_dark
                    };
                    p.set(fx, fy, col, false);
                }
            }
        }

        // Tall mode intermediate rock step-ledges breaking the Angel-Falls ribbon
        if d.tall && py0 > cy0 + 16 {
            for &(lf, side, len) in &[(0.38, -1.0, 0.18), (0.65, 1.0, 0.16)] {
                let ly = lerp(crest_y, pool_y, lf);
                let lx = gorge_cx + side * (gorge_hw * 0.45);
                let lw = (w * len).max(2.0);
                p.rect(lx - lw * 0.5, ly, lw, 1.5, pal.cliff_mid, false);
                p.rect(lx - lw * 0.5, ly - 0.6, lw, 0.8, pal.moss_hi, false);
            }
        }

        // Wildflower buds along mossy cliff banks (accented!)
        let fl_n = if wide {
            14
        } else if compact {
            4
        } else {
            8
        };
        for i in 0..fl_n {
            let fi = i as f64;
            let left = i % 2 == 0;
            let fx = if left {
                (gorge_cx
                    - gorge_hw
                    - 1.5
                    - hash1(fi * 23.0 + self.seed) * (gorge_cx - gorge_hw).max(1.0) * 0.75)
                    .clamp(0.0, w - 1.0)
            } else {
                (gorge_cx
                    + gorge_hw
                    + 1.5
                    + hash1(fi * 29.0 + self.seed) * (w - gorge_cx - gorge_hw).max(1.0) * 0.75)
                    .clamp(0.0, w - 1.0)
            };
            let fy = lerp(crest_y, pool_y - 1.2, hash1(fi * 47.0 + self.seed) * 0.85);
            if fy >= crest_y && fy < pool_y {
                p.set(fx, fy, pal.flower, false);
            }
        }

        // 3. Painted arched wooden torii / footbridge across gorge crest (Hero Accent!)
        let br_l = (gorge_cx - gorge_hw - 2.0).max(1.0);
        let br_r = (gorge_cx + gorge_hw + 2.0).min(w - 2.0);
        let br_steps = ((br_r - br_l) * 1.4).ceil().max(5.0) as usize;
        let arch_lift = if compact { 0.7 } else { 1.5 };
        for i in 0..=br_steps {
            let f = i as f64 / br_steps as f64;
            let bx = lerp(br_l, br_r, f);
            let arch = (f * std::f64::consts::PI).sin() * arch_lift;
            let by = (crest_y - arch).max(0.0);
            p.set(
                bx,
                by,
                if f > 0.25 && f < 0.75 {
                    pal.bridge_hi
                } else {
                    pal.bridge
                },
                true,
            );
            // Tiny torii upper lintel crossbar centered on crest when there's room
            if !compact && f > 0.34 && f < 0.66 && by >= 1.8 {
                p.set(bx, by - 1.5, pal.bridge_hi, true);
            }
        }
        // Bridge pillars + warm lantern posts (`p.lamp` exempt from waiting sepia!)
        p.set(br_l + 1.0, (crest_y - 0.5).max(0.0), pal.bridge, true);
        p.set(br_r - 1.0, (crest_y - 0.5).max(0.0), pal.bridge, true);
        if !compact && crest_y >= 2.0 {
            let pl = lerp(br_l, br_r, 0.38);
            let pr = lerp(br_l, br_r, 0.62);
            p.set(pl, crest_y - arch_lift - 0.8, pal.bridge, true);
            p.set(pr, crest_y - arch_lift - 0.8, pal.bridge, true);
        }
        let lamp_y = (crest_y - 0.8).max(0.0);
        p.lamp(br_l + 0.5, lamp_y, pal.lantern);
        p.lamp(br_r - 0.5, lamp_y, pal.lantern);

        // 4. Emerald plunge pool + gentle glass reflection / churning whitewater
        for y in py0..p.h {
            let fy = y as f64;
            let depth = clamp01((fy - pool_y) / (h - pool_y).max(1.0));
            let base = mix(pal.pool_top, pal.pool_bot, depth);
            for x in 0..p.w {
                let fx = x as f64;
                let dist = (fx - gorge_cx).abs() / (gorge_hw * 1.4).max(1.0);
                let churn = (1.0 - dist).max(0.0) * (1.0 - depth * 0.75);
                let wave =
                    (fx * 0.45 - self.amb_t * (0.4 + flow * 1.4) + fy * 1.3).sin() * 0.5 + 0.5;
                let col = if churn * flow * wave > 0.38 {
                    pal.water_foam
                } else if churn * (0.15 + flow * 0.75) * wave > 0.22 {
                    pal.water_hi
                } else if d.night > 0.35
                    && hash1(fx * 41.0 + fy * 73.0 + (self.amb_t * 0.15).floor()) > 0.96
                {
                    // Starlight glints in the dark mirror basin
                    mix(base, 0xe8f2ff, d.night * 0.65)
                } else {
                    base
                };
                p.set(fx, fy, col, false);
            }
        }

        // Foreground wet mossy boulders along pool corners
        if !compact {
            let b_spots = [(1.5, h - 1.0, 2.6), (w - 2.5, h - 1.0, 2.8)];
            for &(bx, by, br) in &b_spots {
                for dy in -1i32..=1 {
                    for dx in -(br as i32)..=(br as i32) {
                        let nd = (dx as f64 / br).powi(2) + (dy as f64 / 1.4).powi(2);
                        if nd <= 1.0 {
                            p.set(
                                bx + dx as f64,
                                by + dy as f64,
                                if dy < 0 {
                                    pal.cliff_wet
                                } else {
                                    pal.cliff_dark
                                },
                                false,
                            );
                        }
                    }
                }
            }
        }

        // 5. Waterfall chutes: idle = two slender silver braille threads; 2->10 = roaring curtains!
        if flow < 0.08 {
            let sep = (gorge_hw * 0.38).clamp(1.2, 4.0);
            self.draw_chute(
                p,
                &pal,
                gorge_cx - sep,
                crest_y + 0.5,
                pool_y + 0.3,
                0.4,
                0.9,
                1.0,
            );
            self.draw_chute(
                p,
                &pal,
                gorge_cx + sep,
                crest_y + 0.5,
                pool_y + 0.3,
                0.4,
                0.85,
                2.0,
            );
            // Calm subtle widening mirror ring below the trickles
            let ring_r = 1.4 + (self.amb_t * 0.14).fract() * 2.8;
            dot_ring(
                p,
                gorge_cx,
                (pool_y + 0.8) * 2.0,
                ring_r,
                mix(pal.pool_top, pal.water_hi, 0.45),
            );
        } else {
            let main_hw = lerp(0.85, gorge_hw * (if wide { 0.28 } else { 0.44 }), flow);
            self.draw_chute(
                p,
                &pal,
                gorge_cx,
                crest_y + 0.4,
                pool_y + 0.5,
                main_hw,
                0.65 + flow * 0.35,
                1.0,
            );
            // Adjacent rock chutes open progressively
            let side_k = smoothstep(0.18, 0.72, flow);
            if side_k > 0.02 {
                let offset = gorge_hw * (if wide { 0.66 } else { 0.64 });
                let side_hw = lerp(0.4, gorge_hw * (if wide { 0.14 } else { 0.14 }), side_k);
                self.draw_chute(
                    p,
                    &pal,
                    gorge_cx - offset,
                    crest_y + 0.8,
                    pool_y + 0.4,
                    side_hw,
                    side_k,
                    3.0,
                );
                self.draw_chute(
                    p,
                    &pal,
                    gorge_cx + offset,
                    crest_y + 0.6,
                    pool_y + 0.4,
                    side_hw,
                    side_k,
                    4.0,
                );
            }
            // Extra Iguazu outer stepped chutes on wide bands
            if wide {
                let outer_k = smoothstep(0.42, 0.92, flow);
                if outer_k > 0.02 {
                    let o_off = gorge_hw * 1.12;
                    let o_hw = lerp(0.35, gorge_hw * 0.10, outer_k);
                    self.draw_chute(
                        p,
                        &pal,
                        gorge_cx - o_off,
                        crest_y + 1.5,
                        pool_y + 0.3,
                        o_hw,
                        outer_k * 0.88,
                        5.0,
                    );
                    self.draw_chute(
                        p,
                        &pal,
                        gorge_cx + o_off,
                        crest_y + 1.2,
                        pool_y + 0.3,
                        o_hw,
                        outer_k * 0.88,
                        6.0,
                    );
                }
            }
        }

        // Hanging icicle daggers along gorge crest under Blue tint
        if self.k_blue > 0.25 {
            let step = if compact { 3 } else { 2 };
            let x0 = (gorge_cx - gorge_hw).floor().max(0.0) as usize;
            let x1 = ((gorge_cx + gorge_hw).ceil() as usize).min(p.w);
            for x in (x0..x1).step_by(step) {
                let len = (1.0 + hash1(x as f64 * 31.0 + self.seed) * 3.5) * self.k_blue;
                for k in 0..(len.ceil() as usize) {
                    p.dot(
                        x as f64,
                        (crest_y + 0.6) * 2.0 + k as f64,
                        if k == 0 { pal.ice_hi } else { pal.ice_mid },
                    );
                }
            }
        }

        // 6. Billowing mist cloud off the plunge pool
        let mist_k = smoothstep(0.08, 0.95, flow) * (1.0 - self.k_blue * 0.45);
        if mist_k > 0.04 {
            let orbs = if wide { 5 } else { 3 };
            for i in 0..orbs {
                let fi = i as f64;
                let f = (fi + 0.5) / orbs as f64 - 0.5;
                let mx = gorge_cx + f * gorge_hw * 1.9 + (self.amb_t * 0.35 + fi * 2.0).sin() * 1.4;
                let my = pool_y - 0.4 - (self.amb_t * 0.45 + fi).cos().abs() * mist_k * 1.4;
                let mr = lerp(1.8, if wide { 5.2 } else { 3.8 }, mist_k);
                soft_orb(p, mx, my, mr, pal.mist, mist_k * 0.18, true);
            }
        }

        // 7. Prismatic rainbow (day) / ghostly pale moonbow (night), double rainbow at peak!
        let bow_k =
            smoothstep(0.20, 0.85, flow) * (1.0 - self.k_smoke * 0.85) * (1.0 - self.k_blue * 0.5);
        if bow_k > 0.04 && !compact {
            let bow_cx = gorge_cx + gorge_hw * 0.55;
            let bow_cy = pool_y + 0.6;
            let bow_r = (gorge_hw * 0.95).clamp(4.0, ((pool_y - crest_y) * 1.25).max(4.0));
            self.draw_rainbow(
                p,
                &pal,
                bow_cx,
                bow_cy,
                bow_r,
                bow_k * lerp(0.62, 0.34, d.night),
                d.night,
                false,
            );
            if flow > 0.78 && d.night < 0.5 {
                let dbl_k = smoothstep(0.78, 0.98, flow) * (1.0 - d.night * 2.0);
                self.draw_rainbow(
                    p,
                    &pal,
                    bow_cx,
                    bow_cy,
                    bow_r + 3.4,
                    dbl_k * 0.34,
                    d.night,
                    true,
                );
            }
        } else if bow_k > 0.15 && compact {
            // Crisp miniature rainbow arc glint even at 15x4!
            let bow_cx = gorge_cx + gorge_hw * 0.45;
            self.draw_rainbow(
                p,
                &pal,
                bow_cx,
                pool_y + 0.3,
                3.0,
                bow_k * 0.34,
                d.night,
                false,
            );
        }

        // 8. Ballistic sparkling braille spray droplets
        for sp in &self.spray {
            p.dot(
                sp.x,
                sp.y,
                mix(pal.water_hi, pal.water_foam, clamp01(sp.life * 1.6)),
            );
        }

        // 9. Companions (`Crew`): colored paper boats in the pool + leaping salmon on working spikes
        let pool_h = (h - pool_y).max(1.5);
        for m in &self.crew.mates {
            let bc = companion_color(m.slot, m.seed);
            let side = if m.slot % 2 == 0 { -1.0 } else { 1.0 };
            let rest = resting(Some(m)) || self.ps.dials.at_rest();
            let lane_x = gorge_cx + side * (gorge_hw * (0.48 + (m.slot / 2) as f64 * 0.42) + 1.5);
            let bob = (self.amb_t * 0.55 + m.seed * TAU).sin() * if rest { 0.1 } else { 0.35 };
            let drift = if rest {
                0.0
            } else {
                (d.t * 0.055 + m.seed * 5.0).sin() * 2.2 * m.busy
            };
            let entry_x = if side < 0.0 { 0.5 } else { w - 1.5 };
            let bx = lerp(
                entry_x,
                (lane_x + drift).clamp(1.5, (w - 2.5).max(1.5)),
                m.here,
            );
            let by = (pool_y + pool_h * (0.38 + (m.slot % 2) as f64 * 0.28) + bob)
                .clamp(pool_y.min(h - 1.0), (h - 1.0).max(0.0));

            // Paper boat hull + tiny white-tinted folded sail
            p.set(bx - 0.6, by, bc, true);
            p.set(bx + 0.6, by, bc, true);
            p.set(
                bx,
                (by - 0.8).max(pool_y - 0.5),
                mix(bc, 0xffffff, 0.55),
                true,
            );

            // Periodic jumping salmon arcing up the side of the chute when working briskly
            if !rest && work > 0.42 && self.k_blue < 0.4 {
                let jump = (d.t * 0.045 + m.seed * 3.0).fract();
                if jump < 0.36 {
                    let jf = jump / 0.36;
                    let sx = gorge_cx + side * lerp(gorge_hw * 0.55, gorge_hw * 0.15, jf);
                    let sy = pool_y
                        - (jf * std::f64::consts::PI).sin() * (pool_y - crest_y).min(8.0) * 0.55;
                    p.dot(sx, sy * 2.0, mix(0xd8f0ff, bc, 0.45));
                }
            }

            if m.waiting && beckon(m, d.t) {
                dot_ring(p, bx, by * 2.0, 2.2, pal.lantern);
                p.lamp(bx, by, pal.lantern);
            }
            if finished(Some(m)) {
                p.dot(bx - side * 1.5, by * 2.0, pal.water_foam);
            }
            if failed(Some(m)) {
                p.dot(bx, (by - 1.0) * 2.0, pal.water_foam);
            }
        }

        // 10. Warm golden night fireflies lifting off the mossy ferns (`p.lamp`)
        if d.night > 0.22 && self.k_blue < 0.5 {
            let ff_n = if wide {
                10
            } else if compact {
                3
            } else {
                6
            };
            for i in 0..ff_n {
                let fi = i as f64;
                let left = i % 2 == 0;
                let base_x = if left {
                    hash1(fi * 31.3 + self.seed) * (gorge_cx - gorge_hw * 0.5).max(2.0)
                } else {
                    gorge_cx
                        + gorge_hw * 0.5
                        + hash1(fi * 37.7 + self.seed) * (w - gorge_cx - gorge_hw * 0.5).max(2.0)
                };
                let fx = (base_x + (self.amb_t * 0.22 + fi * 1.9).sin() * 2.0).clamp(0.0, w - 1.0);
                let fy = (lerp(crest_y + 1.0, pool_y - 0.5, hash1(fi * 53.1 + self.seed))
                    + (self.amb_t * 0.18 + fi * 2.7).cos() * 1.4)
                    .clamp(crest_y.min(h - 1.0), (h - 1.0).max(0.0));
                let pulse = 0.5 + 0.5 * (self.amb_t * 0.42 + fi * 4.1).sin();
                if pulse > 0.45 {
                    let fc = mix(pal.moss_dark, pal.firefly, pulse * d.night);
                    if pulse > 0.72 && i < 4 {
                        p.lamp(fx, fy, fc);
                    } else {
                        p.dot(fx, fy * 2.0, fc);
                    }
                }
            }
        }

        // 11. Slanted misty flash-flood rain on Smoke tint
        if self.k_smoke > 0.08 {
            let drops = ((p.w * p.h) as f64 * 0.03 * self.k_smoke).clamp(4.0, 32.0) as usize;
            for i in 0..drops {
                let fi = i as f64;
                let rx = (hash1(fi * 17.0 + self.seed) * p.dw as f64 - self.flow_t * 0.65)
                    .rem_euclid(p.dw as f64);
                let ry = (hash1(fi * 43.0 + self.seed) * p.dh as f64 + self.flow_t * 2.2)
                    .rem_euclid(p.dh as f64);
                p.dot(rx, ry, pal.mud_rain);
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
        self.surge = approach(self.surge, goal_surge, 0.045);

        let freeze_scale = 1.0 - self.k_blue * 0.82;
        self.flow_t += (if rest { 0.16 } else { 0.42 + work * 1.45 }) * freeze_scale;
        self.amb_t += if rest { 0.05 } else { 0.10 + work * 0.12 };

        // Ballistic spray jumping off the plunge basin
        let w = (d.columns * 2) as f64;
        let h = (d.rows * 2) as f64;
        let pool_y = if d.tall {
            h * 0.80
        } else if d.rows <= 5 {
            (h - 2.0).max(2.0)
        } else {
            h * 0.74
        };
        let gorge_hw = (w * if !d.tall && d.columns >= 24 {
            0.34
        } else {
            0.26
        })
        .max(3.5);
        let spawn_n = if rest || self.k_blue > 0.55 {
            0
        } else {
            (1.0 + self.surge * 3.0) as usize
        };
        for _ in 0..spawn_n {
            if self.spray.len() < 46 && self.rng.f() < 0.28 + self.surge * 0.62 {
                let side = (self.rng.f() - 0.5) * 2.0;
                self.spray.push(Spray {
                    x: w * 0.5 + side * gorge_hw * (0.2 + self.rng.f() * 0.7),
                    y: pool_y * 2.0,
                    vx: side * (0.14 + self.rng.f() * 0.38 * self.surge),
                    vy: -(0.35 + self.rng.f() * (0.45 + self.surge * 0.75)),
                    life: 0.45 + self.rng.f() * 0.55,
                });
            }
        }
        for sp in &mut self.spray {
            sp.x += sp.vx;
            sp.y += sp.vy;
            sp.vy += 0.065;
            sp.life -= 0.038;
        }
        self.spray
            .retain(|sp| sp.life > 0.0 && sp.y <= h * 2.0 + 1.0);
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
