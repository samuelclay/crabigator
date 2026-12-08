//! Sailboat: classic open-ocean sloop beating across swells. Moored with sail
//! neatly furled in a glassy bay at idle; hoists canvas smoothly, leaps past
//! playful dolphins, balloons a curved striped spinnaker at high load, and
//! planes across foaming whitecaps at level 10. Night brings starry skies,
//! red/green nav lamps, shimmering moonpath, and bioluminescent bow wake.

use std::f64::consts::PI;

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, finished, resting, Crew};
use crate::flow::night::{moon_pixel, NIGHT_HORIZON, NIGHT_ZENITH};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, clamp01, hash1, mix, noise1, smoothstep};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, blend_px, companion_color, custom_def, dot_line,
    draw_night_sky, ease_tint, hero_tint, lerp, shift_hue, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("sailboat", 232.0, |seed| Box::new(Sailboat::new(seed)));

#[derive(Clone, Debug)]
struct Spray {
    dx: f64,
    dy: f64,
    vx: f64,
    vy: f64,
    life: f64,
    bio: bool,
}

#[derive(Debug)]
struct Sailboat {
    ps: PixelScene,
    seed: f64,
    rng: Rng,
    crew: Crew,
    scroll_x: f64,
    wave_t: f64,
    hoist: f64,
    spin_k: f64,
    heel: f64,
    dolphin_prog: f64,
    dolphin_cd: f64,
    dolphin_on: bool,
    k_smoke: f64,
    k_blue: f64,
    spray: Vec<Spray>,
}

struct Pal {
    sky_top: u32,
    sky_bot: u32,
    cloud: u32,
    land: u32,
    sea_top: u32,
    sea_mid: u32,
    sea_bot: u32,
    foam: u32,
    moon_path: u32,
    bio_glow: u32,
    hull: u32,
    hull_shade: u32,
    hull_stripe: u32,
    mast: u32,
    sail: u32,
    sail_shade: u32,
    sail_stripe: u32,
    spin_a: u32,
    spin_b: u32,
    cabin_lamp: u32,
    nav_red: u32,
    nav_green: u32,
    dolphin: u32,
    ice: u32,
    fog: u32,
}

impl Sailboat {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 61.0 + 5.0),
            crew: Crew::new(4, 30.0, 38.0),
            scroll_x: seed * 17.0,
            wave_t: seed * 1.3,
            hoist: 0.0,
            spin_k: 0.0,
            heel: 0.0,
            dolphin_prog: 0.0,
            dolphin_cd: 42.0,
            dolphin_on: false,
            k_smoke: 0.0,
            k_blue: 0.0,
            spray: Vec::new(),
        }
    }

    fn palette(&self, d: &PixelDials, work: f64) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let sky_hue = hue.map(|h| shift_hue(h, -18.0));
        let sea_hue = hue.map(|h| shift_hue(h, 22.0));
        let alt_hue = hue.map(|h| shift_hue(h, 38.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;
        let brisk = smoothstep(0.45, 1.0, work);

        let day_top = mix(0x3a88d6, 0x265d9c, brisk * 0.45);
        let day_bot = mix(0xbde2f8, 0x89badb, brisk * 0.42);
        let night_top = wash_tint(NIGHT_ZENITH, sky_hue, 0.42, 0.06);
        let night_bot = wash_tint(NIGHT_HORIZON, sky_hue, 0.46, 0.06);

        let sky_top = mix(wash_tint(day_top, sky_hue, 0.70, 0.12), night_top, n);
        let sky_bot = mix(wash_tint(day_bot, sky_hue, 0.66, 0.11), night_bot, n);
        let cloud = mix(wash_tint(0xf4f7fb, sky_hue, 0.25, 0.03), 0x1e2c42, n * 0.80);
        let land = mix(wash_tint(0x4f748a, sky_hue, 0.50, 0.07), 0x0d1626, n * 0.85);

        let sea_top = mix(
            wash_tint(mix(0x1e7db2, 0x165f8f, brisk * 0.4), sea_hue, 0.68, 0.11),
            wash_tint(0x071a30, sea_hue, 0.46, 0.07),
            n,
        );
        let sea_mid = mix(
            wash_tint(0x11527d, sea_hue, 0.66, 0.10),
            wash_tint(0x041021, sea_hue, 0.42, 0.06),
            n,
        );
        let sea_bot = mix(
            wash_tint(0x082c4a, sea_hue, 0.62, 0.09),
            wash_tint(0x020812, sea_hue, 0.36, 0.05),
            n,
        );
        let foam = mix(0xf2f8ff, 0x7ea6c8, n * 0.52);
        let bio_glow = hero_tint(0x36f5e0, hue, 0.20);

        let hull = mix(0xf4f7fa, 0x627084, n * 0.64);
        let hull_shade = mix(0xb8c5d4, 0x2e394a, n * 0.68);
        let hull_stripe = mix(
            hero_tint(0x1d4f9e, hue, 0.20),
            hero_tint(0x3068bf, hue, 0.17),
            n * 0.4,
        );

        let sail = mix(0xf8f5ec, 0x7a899e, n * 0.62);
        let sail_shade = mix(0xd2d6dc, 0x455366, n * 0.66);
        let sail_stripe = mix(
            hero_tint(0xe64638, hue, 0.21),
            mix(hero_tint(0xe64638, hue, 0.19), 0x1c2434, 0.36),
            n,
        );
        let spin_a = mix(
            hero_tint(0xf05c2e, hue, 0.21),
            mix(hero_tint(0xf05c2e, hue, 0.19), 0x1b2232, 0.34),
            n,
        );
        let spin_b = mix(
            hero_tint(0xf5c842, alt_hue, 0.19),
            mix(hero_tint(0xf5c842, alt_hue, 0.17), 0x1e2536, 0.38),
            n,
        );

        let at = |c: u32, sa: f64, ba: f64| apply_tints(c, s, b, 0x868c94, sa, ba);
        Pal {
            sky_top: at(sky_top, 0.68, 0.68),
            sky_bot: at(sky_bot, 0.68, 0.68),
            cloud: at(cloud, 0.52, 0.45),
            land: at(land, 0.62, 0.58),
            sea_top: at(sea_top, 0.60, 0.72),
            sea_mid: at(sea_mid, 0.60, 0.72),
            sea_bot: at(sea_bot, 0.55, 0.72),
            foam: at(foam, 0.35, 0.22),
            moon_path: at(0xdbe8ff, 0.60, 0.35),
            bio_glow: apply_tints(bio_glow, s, b, 0x7b8c94, 0.50, 0.40),
            hull: at(hull, 0.38, 0.30),
            hull_shade: at(hull_shade, 0.42, 0.36),
            hull_stripe: at(hull_stripe, 0.55, 0.65),
            mast: at(mix(0x8a94a0, 0x4b5563, n * 0.5), 0.35, 0.35),
            sail: at(sail, 0.42, 0.32),
            sail_shade: at(sail_shade, 0.42, 0.36),
            sail_stripe: at(sail_stripe, 0.58, 0.68),
            spin_a: at(spin_a, 0.58, 0.68),
            spin_b: at(spin_b, 0.58, 0.68),
            cabin_lamp: 0xffcb5c,
            nav_red: 0xff4242,
            nav_green: 0x3ce874,
            dolphin: at(mix(0x46637a, 0x263b52, n * 0.55), 0.45, 0.45),
            ice: 0xd8f4ff,
            fog: mix(0x9ca4ad, 0x313a47, n * 0.75),
        }
    }

    fn wave_height(&self, x: f64, amp: f64) -> f64 {
        let s = self.scroll_x;
        let t = self.wave_t;
        let w1 = (x * 0.16 + s * 0.26 + t * 0.55).sin();
        let w2 = (x * 0.34 + s * 0.42 - t * 0.35 + self.seed).sin() * 0.42;
        (w1 + w2) * amp
    }

    fn render(&self, p: &mut Painter, d: &PixelDials) {
        if p.w == 0 || p.h == 0 {
            return;
        }
        let work = work_factor(&self.ps.dials, d.level);
        let at_rest = self.ps.dials.at_rest();
        let pal = self.palette(d, work);
        let w = p.w as f64;
        let h = p.h as f64;

        let horizon_y = if d.tall {
            (h * 0.58).clamp(4.0, (h - 4.0).max(4.0))
        } else {
            (h * 0.64).clamp(3.0, (h - 2.0).max(3.0))
        };
        let hor_py = (horizon_y.floor() as usize).min(p.h);
        let wave_amp = if at_rest {
            0.12
        } else {
            lerp(0.28, if d.tall { 1.8 } else { 1.15 }, work)
        };

        // Sky gradient
        let sky_den = hor_py.max(1) as f64;
        for y in 0..hor_py {
            let fy = y as f64 / sky_den;
            p.rect(
                0.0,
                y as f64,
                w,
                1.0,
                mix(pal.sky_top, pal.sky_bot, fy),
                false,
            );
        }

        // Starry night sky + Flow moon
        draw_night_sky(
            p,
            d.columns,
            d.rows,
            d.tall,
            hor_py,
            d.night,
            d.t,
            self.seed,
            true,
            self.k_smoke * 0.72,
        );

        // Soft drifting daytime clouds (fade softly into night & thicken on Smoke)
        if hor_py >= 5 {
            let n_clouds = if d.tall { 3 } else { (p.w / 24).clamp(2, 6) };
            for i in 0..n_clouds {
                let fi = i as f64;
                let span = w + 18.0;
                let cx = (hash1(fi * 41.3 + self.seed) * span - self.scroll_x * (0.06 + fi * 0.01))
                    .rem_euclid(span)
                    - 9.0;
                let cy = (0.18 + hash1(fi * 67.1 + self.seed) * 0.36) * horizon_y;
                let cw = (4.0 + hash1(fi * 19.7 + self.seed) * 7.0).min(w * 0.28);
                let a = (0.48 - d.night * 0.28 + self.k_smoke * 0.26).clamp(0.10, 0.78);
                for dx in (-(cw * 0.5) as i32)..=((cw * 0.5) as i32) {
                    let f = (dx as f64 / (cw * 0.5).max(1.0)).abs();
                    if f < 1.0 {
                        blend_px(p, cx + dx as f64, cy, pal.cloud, a * (1.0 - f * f), false);
                        if f < 0.55 && cy >= 1.0 {
                            blend_px(p, cx + dx as f64, cy - 1.0, pal.cloud, a * 0.7, false);
                        }
                    }
                }
            }
        }

        // Distant scrolling headland ridge along horizon
        if hor_py >= 4 {
            let max_lh = (horizon_y * 0.22).clamp(1.0, 4.2);
            for x in 0..p.w {
                let n1 = noise1((x as f64 + self.scroll_x * 0.14) * 0.075, self.seed + 3.0);
                let ridge = smoothstep(0.46, 0.90, n1) * max_lh;
                if ridge > 0.35 {
                    let top = (hor_py as f64 - ridge).max(0.0) as usize;
                    for y in top..hor_py {
                        blend_px(p, x as f64, y as f64, pal.land, 0.72, false);
                    }
                }
            }
        }

        // Tiny flapping braille gulls gliding past during daytime active sailing
        if !at_rest && d.night < 0.55 && hor_py >= 5 && w >= 28.0 {
            let gulls = if d.tall { 2 } else { 3 };
            for i in 0..gulls {
                let fi = i as f64;
                let gx = (hash1(fi * 93.0 + self.seed) * (w + 12.0) - self.scroll_x * 0.28)
                    .rem_euclid(w + 12.0)
                    - 6.0;
                let gy = (0.24 + hash1(fi * 31.0 + self.seed) * 0.32) * horizon_y * 2.0;
                let flap = (d.t * 0.28 + fi * 2.1).sin() * 0.7;
                let gc = mix(pal.hull_shade, pal.hull, 0.7);
                p.dot(gx - 1.0, gy - flap, gc);
                p.dot(gx, gy + 0.3, gc);
                p.dot(gx + 1.0, gy - flap, gc);
            }
        }

        // Calm/rolling ocean surface
        let (moon_x, _) = moon_pixel(d.columns as f64, d.rows as f64);
        let sea_rows = p.h.saturating_sub(hor_py).max(1) as f64;
        for x in 0..p.w {
            let xf = x as f64;
            let wy = horizon_y + self.wave_height(xf, wave_amp);
            let y_top = (wy.floor().max(0.0) as usize).min(p.h);
            for y in y_top..p.h {
                let depth = clamp01((y as f64 - wy) / sea_rows.max(1.0));
                let band = (noise1(
                    xf * 0.14 + self.scroll_x * 0.32 + y as f64 * 1.9,
                    self.seed + 21.0,
                ) - 0.5)
                    * 0.25;
                let mut col = if depth + band < 0.42 {
                    mix(pal.sea_top, pal.sea_mid, clamp01((depth + band) / 0.42))
                } else {
                    mix(
                        pal.sea_mid,
                        pal.sea_bot,
                        clamp01((depth + band - 0.42) / 0.58),
                    )
                };

                // Whitecap foam crests when planing fast
                if !at_rest && y == y_top && work > 0.42 {
                    let crest = (xf * 0.16 + self.scroll_x * 0.26 + self.wave_t * 0.55).sin();
                    if crest < lerp(-0.85, -0.25, work) {
                        col = mix(col, pal.foam, 0.55 + work * 0.35);
                    }
                } else if !at_rest && work > 0.65 && y > y_top {
                    let sc = noise1(
                        xf * 0.24 + self.scroll_x * 0.48 + y as f64 * 4.1,
                        self.seed + 88.0,
                    );
                    if sc > 0.84 {
                        col = mix(col, pal.foam, (work - 0.65) * 1.4);
                    }
                }

                // Shimmering silver moonpath across wave troughs at night
                if d.night > 0.12 {
                    let mp_w = 1.6 + depth * 5.2;
                    let dist = (xf - moon_x).abs();
                    if dist < mp_w {
                        let sh = (y as f64 * 2.4 + self.wave_t * 0.65 + xf * 0.3).sin() * 0.5 + 0.5;
                        if sh > 0.46 {
                            col = mix(
                                col,
                                pal.moon_path,
                                d.night
                                    * (1.0 - dist / mp_w)
                                    * (sh - 0.42)
                                    * 0.95
                                    * (1.0 - self.k_smoke * 0.6),
                            );
                        }
                    }
                }

                // Glassy lapping shimmer at idle
                if at_rest {
                    let lap = (xf * 0.22 + self.wave_t * 0.38 + y as f64 * 2.7).sin();
                    if lap > 0.84 {
                        col = mix(col, pal.foam, 0.20 * (1.0 - depth * 0.6));
                    }
                }
                p.set(xf, y as f64, col, false);
            }
        }

        // Tiny floating bergy bits (ice floes) on Blue tint
        if self.k_blue > 0.18 && p.h > hor_py {
            let n_ice = (p.w / 22).clamp(2, 6);
            for i in 0..n_ice {
                let fi = i as f64;
                let ix = (hash1(fi * 57.0 + self.seed) * (w + 10.0) - self.scroll_x * 0.42)
                    .rem_euclid(w + 10.0)
                    - 5.0;
                let iy = (horizon_y + 0.8 + hash1(fi * 13.0) * (sea_rows * 0.65)).min(h - 0.5);
                blend_px(p, ix, iy, pal.ice, self.k_blue * 0.85, true);
                blend_px(p, ix + 1.0, iy, pal.ice, self.k_blue * 0.65, true);
                if hash1(fi * 29.0) > 0.45 {
                    blend_px(
                        p,
                        ix + 0.5,
                        (iy - 0.8).max(0.0),
                        pal.foam,
                        self.k_blue * 0.72,
                        true,
                    );
                }
            }
        }

        // Companions: regatta fleet holding staggered tacks behind/beside hero yacht
        let hero_x = if d.tall {
            w * 0.50
        } else if w >= 38.0 {
            w * 0.58
        } else {
            w * 0.50
        };
        if w >= 26.0 {
            for m in &self.crew.mates {
                let slot_f = m.slot as f64;
                let target_x = if d.tall {
                    if m.slot % 2 == 0 {
                        w * (0.18 + (m.slot / 2) as f64 * 0.14)
                    } else {
                        w * (0.82 - (m.slot / 2) as f64 * 0.14)
                    }
                } else {
                    (hero_x - 10.0 - slot_f * ((w * 0.12).clamp(5.0, 14.0))).max(2.5)
                };
                let mx = lerp(-3.0, target_x, m.here);
                if mx < 0.0 || mx >= w {
                    continue;
                }
                let depth_off = 0.2 + (slot_f % 2.0) * 0.9;
                let my =
                    (horizon_y + depth_off + self.wave_height(mx, wave_amp * 0.65)).min(h - 0.8);
                let jib_c = companion_color(m.slot, m.seed);
                let mh = if resting(Some(m)) {
                    0.0
                } else {
                    0.85 * m.busy + 0.15
                };
                // Mini hull
                p.rect(mx - 1.5, my, 3.2, 1.0, pal.hull, true);
                // Mast & colored jib
                let mast_h = (if d.tall { 5.0_f64 } else { 3.2_f64 }).min(my);
                dot_line(p, mx, my * 2.0, mx, (my - mast_h) * 2.0, pal.mast);
                if mh > 0.25 {
                    let sh = mast_h * mh;
                    for sy in 0..(sh.ceil() as usize) {
                        let f = sy as f64 / sh.max(1.0);
                        let sw = f * 2.2;
                        p.rect(mx + 0.3, my - sh + sy as f64, sw.max(0.7), 1.0, jib_c, true);
                    }
                    // Tiny wake speck
                    p.dot(
                        mx - 2.2,
                        my * 2.0 + 0.6,
                        if d.night > 0.35 {
                            pal.bio_glow
                        } else {
                            pal.foam
                        },
                    );
                } else {
                    // Furled mini boom
                    dot_line(
                        p,
                        mx - 1.4,
                        (my - 0.6) * 2.0,
                        mx + 1.0,
                        (my - 0.6) * 2.0,
                        jib_c,
                    );
                }
                if m.waiting && beckon(m, d.t) {
                    p.lamp(mx, (my - mast_h - 0.4).max(0.0), pal.cabin_lamp);
                }
                if finished(Some(m)) {
                    p.dot(mx + 2.0, my * 2.0 + 0.6, pal.foam);
                }
                if failed(Some(m)) {
                    p.dot(mx, (my - mast_h) * 2.0, pal.fog);
                }
            }
        }

        // Playful leaping braille dolphin arc ahead of bow (levels 5-10)
        if self.dolphin_on && !at_rest && w >= 28.0 {
            let dp = self.dolphin_prog;
            let arc_span = (w * 0.16).clamp(4.0, 14.0);
            let d_base_x = (hero_x + (w * 0.16).clamp(5.0, 18.0)).min(w - 3.0);
            let dx = d_base_x + (dp - 0.5) * arc_span;
            let lift = (dp * PI).sin();
            let d_base_y = horizon_y + self.wave_height(dx, wave_amp);
            let dy = (d_base_y - lift * (if d.tall { 4.2 } else { 2.4 })) * 2.0;
            let pitch = (dp * PI).cos() * 1.1;
            p.dot(dx - 1.2, dy + pitch, pal.dolphin);
            p.dot(dx, dy, pal.dolphin);
            p.dot(dx + 1.1, dy - pitch, pal.dolphin);
            p.dot(dx - 0.1, dy - 0.7, pal.hull_shade);
            if dp < 0.18 || dp > 0.82 {
                p.dot(dx, d_base_y * 2.0, pal.foam);
                p.dot(dx - 0.8, d_base_y * 2.0 - 0.6, pal.foam);
            }
        }

        // Hero sloop yacht geometry
        let water_y =
            horizon_y + self.wave_height(hero_x, wave_amp) + (if d.tall { 1.6 } else { 0.4 });
        let hull_hw = if d.tall {
            (w * 0.25).clamp(4.0, 12.0)
        } else {
            (w * 0.14).clamp(3.2, 11.5)
        };
        let hull_h = if d.tall {
            (h * 0.055).clamp(1.6, 4.0)
        } else {
            (h * 0.13).clamp(1.2, 2.8)
        };
        let mast_h = if d.tall {
            (horizon_y * 0.76).clamp(5.0, 40.0)
        } else {
            (horizon_y * 0.82).clamp(3.0, 13.0)
        };
        // Reefed canvas slightly lowered during Smoke fog squall
        let eff_hoist = self.hoist * (1.0 - self.k_smoke * 0.42);
        let mast_x = hero_x - hull_hw * 0.08;
        let deck_y = (water_y - hull_h + 0.3).max(1.0);
        let mast_tip_x = mast_x + self.heel * mast_h * 0.18;
        let mast_tip_y = (deck_y - mast_h).max(0.2);

        // Trailing foaming rooster-tail wake & bioluminescent sparkle at night
        if !at_rest && work > 0.04 {
            let wake_len = (hull_hw * (1.4 + work * 3.2)).min(hero_x);
            let steps = (wake_len * 1.5).max(3.0) as usize;
            for i in 0..steps {
                let f = i as f64 / steps as f64;
                let wx = hero_x - hull_hw * 0.8 - f * wake_len;
                let wy = (horizon_y + self.wave_height(wx, wave_amp) + 0.4 + f * 0.5) * 2.0;
                let bio =
                    d.night > 0.22 && hash1((wx + self.scroll_x * 2.0).floor() + i as f64) > 0.45;
                let wc = if bio { pal.bio_glow } else { pal.foam };
                p.dot(
                    wx,
                    wy + (f * 8.0 + self.wave_t).sin() * 0.5,
                    mix(pal.sea_top, wc, 1.0 - f * 0.72),
                );
                if work > 0.78 && f < 0.55 {
                    p.dot(wx, wy - 0.9, wc);
                }
            }
        }

        // Mast & fine rigging forestay / backstay
        dot_line(
            p,
            mast_x,
            deck_y * 2.0,
            mast_tip_x,
            mast_tip_y * 2.0,
            pal.mast,
        );
        dot_line(
            p,
            mast_tip_x,
            mast_tip_y * 2.0,
            hero_x + hull_hw * 1.02,
            deck_y * 2.0,
            pal.mast,
        );
        if mast_h >= 5.0 {
            dot_line(
                p,
                mast_tip_x,
                mast_tip_y * 2.0,
                hero_x - hull_hw * 0.95,
                deck_y * 2.0,
                pal.hull_shade,
            );
        }

        // Boom
        let boom_y = (deck_y - (mast_h * 0.12).clamp(0.4, 1.8)).max(0.5);
        let boom_len = hull_hw * 0.96;
        dot_line(
            p,
            mast_x - boom_len,
            boom_y * 2.0,
            mast_x + 0.3,
            boom_y * 2.0,
            pal.mast,
        );

        if eff_hoist < 0.08 {
            // Idle: neatly furled mainsail bundle resting peacefully along boom!
            p.rect(
                mast_x - boom_len * 0.92,
                boom_y - 0.6,
                boom_len * 0.92,
                0.9,
                pal.sail,
                true,
            );
            p.set(
                mast_x - boom_len * 0.52,
                boom_y - 0.6,
                pal.sail_stripe,
                true,
            );
            // Tiny harbor mooring buoy ahead of idle bow on wide boxes
            if !d.tall && w >= 32.0 {
                let buoy_x = (hero_x + hull_hw + 5.0).min(w - 2.0);
                let buoy_y = horizon_y + self.wave_height(buoy_x, wave_amp);
                p.set(buoy_x, buoy_y, pal.sail_stripe, true);
                if d.night > 0.25 {
                    p.lamp(buoy_x, (buoy_y - 0.6).max(0.0), pal.nav_red);
                }
            }
        } else {
            // Hoisted curving mainsail with bold hero_tint racing stripe!
            let sail_h = (boom_y - mast_tip_y).max(1.5) * eff_hoist;
            let sail_top_y = boom_y - sail_h;
            let rows = (sail_h * 1.3).ceil().max(2.0) as usize;
            for ry in 0..=rows {
                let f = ry as f64 / rows.max(1) as f64;
                let py = lerp(sail_top_y, boom_y, f);
                let mx_at = lerp(lerp(mast_x, mast_tip_x, eff_hoist), mast_x, f);
                let belly = (f * PI).sin() * (0.4 + work * 1.1);
                let chord = boom_len * (0.10 + 0.90 * f.powf(0.88)) + belly;
                let is_stripe = (f > 0.36 && f < 0.54) || (d.tall && f > 0.68 && f < 0.78);
                let col = if is_stripe {
                    pal.sail_stripe
                } else if f > 0.82 {
                    pal.sail_shade
                } else {
                    pal.sail
                };
                p.rect(mx_at - chord, py, chord.max(0.8), 1.0, col, true);
            }

            // Foresail jib (forward of mast)
            let jib_h = sail_h * 0.88;
            let jib_top = boom_y - jib_h;
            let jib_rows = jib_h.ceil().max(1.0) as usize;
            let jib_base = hull_hw * 0.95;
            for ry in 0..=jib_rows {
                let f = ry as f64 / jib_rows.max(1) as f64;
                let py = lerp(jib_top, deck_y - 0.2, f);
                let mx_at = lerp(lerp(mast_x, mast_tip_x, eff_hoist * 0.88), mast_x, f);
                let jw = jib_base * f;
                let c = if f > 0.52 && f < 0.66 {
                    pal.sail_stripe
                } else {
                    pal.sail
                };
                p.rect(mx_at + 0.6, py, jw.max(0.6), 1.0, c, true);
            }
        }

        // Giant curved striped SPINNAKER ballooning forward (levels 7-10!)
        if self.spin_k > 0.08 && eff_hoist > 0.45 {
            let sp_h = (deck_y - mast_tip_y) * 0.92;
            let sp_rows = (sp_h * 1.25).ceil().max(2.0) as usize;
            let bow_x = hero_x + hull_hw * 1.05;
            let puff = (hull_hw * (0.65 + work * 0.48)) * self.spin_k;
            for ry in 0..=sp_rows {
                let f = ry as f64 / sp_rows.max(1) as f64;
                let py = lerp(mast_tip_y + 0.4, deck_y - 0.3, f);
                let curve = (f * PI).sin().powf(0.75);
                let inner_x =
                    lerp(mast_tip_x + 0.8, bow_x - hull_hw * 0.2, f) + curve * puff * 0.35;
                let outer_x = lerp(mast_tip_x + 1.4, bow_x, f) + curve * puff;
                let stripe_band = ((f * 5.0).floor() as usize) % 2 == 0;
                let sc = if stripe_band { pal.spin_a } else { pal.spin_b };
                p.rect(inner_x, py, (outer_x - inner_x).max(1.2), 1.0, sc, true);
            }
        }

        // Sleek white fiberglass hull with hero_tint racing waterline stripe
        let h_rows = hull_h.ceil().max(1.0) as usize;
        for ry in 0..h_rows {
            let f = ry as f64 / h_rows.max(1) as f64;
            let left = hero_x - hull_hw * lerp(0.96, 0.72, f);
            let right = hero_x + hull_hw * lerp(1.08, 0.76, f);
            let c = if ry == h_rows - 1 && h_rows >= 2 {
                pal.hull_stripe
            } else if f > 0.5 {
                pal.hull_shade
            } else {
                pal.hull
            };
            p.rect(
                left,
                deck_y + ry as f64,
                (right - left).max(2.0),
                1.0,
                c,
                true,
            );
        }

        // Tiny amber cabin porthole + night red/green bow nav lamps & masthead light (exempt!)
        p.lamp(
            hero_x - hull_hw * 0.15,
            deck_y + (hull_h * 0.35).min(hull_h - 0.4),
            pal.cabin_lamp,
        );
        if d.night > 0.18 {
            p.lamp(hero_x + hull_hw * 0.82, deck_y, pal.nav_green);
            if hull_hw >= 4.5 {
                p.lamp(hero_x - hull_hw * 0.72, deck_y, pal.nav_red);
            }
            p.lamp(mast_tip_x, mast_tip_y, pal.cabin_lamp);
        }

        // Crisp bow-wake braille spray (+ bioluminescent sparks at night!)
        for sp in &self.spray {
            let sx = hero_x + hull_hw * 0.85 + sp.dx * hull_hw;
            let sy = (water_y + sp.dy * 4.0) * 2.0;
            let sc = if sp.bio && d.night > 0.22 {
                pal.bio_glow
            } else {
                pal.foam
            };
            p.dot(sx, sy, mix(pal.sea_top, sc, clamp01(sp.life * 1.5)));
            if sp.bio && d.night > 0.38 && sp.life > 0.55 {
                add_px(p, sx, sy * 0.5, pal.bio_glow, 0.32);
            }
        }

        // Rolling grey fogbank veil under Smoke tint
        if self.k_smoke > 0.12 {
            let fog_y0 = (horizon_y * 0.45).floor() as usize;
            let fog_y1 = ((horizon_y + 2.5).ceil() as usize).min(p.h);
            for y in fog_y0..fog_y1 {
                let fy = (y - fog_y0) as f64 / (fog_y1 - fog_y0).max(1) as f64;
                let band = (fy * PI).sin();
                for x in 0..p.w {
                    let nf = noise1(x as f64 * 0.12 + self.wave_t * 0.2, self.seed + 77.0);
                    blend_px(
                        p,
                        x as f64,
                        y as f64,
                        pal.fog,
                        self.k_smoke * band * (0.25 + nf * 0.35),
                        false,
                    );
                }
            }
        }
    }
}

impl Scene for Sailboat {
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

        if at_rest {
            // Calm harbor bob, zero forward travel!
            self.wave_t += 0.045;
            self.hoist = approach(self.hoist, 0.0, 0.05);
            self.spin_k = approach(self.spin_k, 0.0, 0.07);
            self.heel = approach(self.heel, 0.0, 0.06);
            self.dolphin_on = false;
        } else {
            self.scroll_x += 0.25 + work * 1.35;
            self.wave_t += 0.10 + work * 0.24;
            self.hoist = approach(self.hoist, 0.55 + work * 0.45, 0.06);
            self.spin_k = approach(self.spin_k, smoothstep(0.60, 0.88, work), 0.055);
            self.heel = approach(self.heel, 0.15 + work * 0.85, 0.06);

            // Playful dolphin arcs at levels 5-10
            if self.dolphin_on {
                self.dolphin_prog += 0.022 + work * 0.014;
                if self.dolphin_prog >= 1.0 {
                    self.dolphin_on = false;
                    self.dolphin_cd = 52.0 + self.rng.f() * 68.0;
                }
            } else if work > 0.36 {
                self.dolphin_cd -= 1.0 + work * 0.8;
                if self.dolphin_cd <= 0.0 {
                    self.dolphin_on = true;
                    self.dolphin_prog = 0.0;
                }
            }
        }

        // Bow-wake spray droplets
        if !at_rest && self.rng.f() < (0.14 + work * 0.62) && self.spray.len() < 32 {
            self.spray.push(Spray {
                dx: (self.rng.f() - 0.3) * 0.25,
                dy: 0.0,
                vx: -(0.045 + work * 0.09 + self.rng.f() * 0.04),
                vy: -(0.05 + work * 0.09 + self.rng.f() * 0.04),
                life: 0.55 + self.rng.f() * 0.35,
                bio: self.rng.f() < 0.58,
            });
        }
        for sp in &mut self.spray {
            sp.dx += sp.vx;
            sp.dy += sp.vy;
            sp.vy += 0.012;
            sp.life -= 0.036;
        }
        self.spray.retain(|sp| sp.life > 0.0 && sp.dy < 0.9);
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
