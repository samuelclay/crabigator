//! Storm: vast prairie horizon with a silhouetted hilltop barn, warm porch
//! lamp, and lone tree. Calm pastel sky at idle escalates into a towering
//! cumulonimbus supercell with sheet-lightning bellies, diagonal rain curtains,
//! forked lightning bolts with two-frame silver-white terrain flashes, and a
//! peak rotating funnel cloud.

use std::f64::consts::{PI, TAU};

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, resting, Crew};
use crate::flow::night::{NIGHT_HORIZON, NIGHT_ZENITH};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, clamp01, hash1, mix, noise1, smoothstep};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, blend_px, companion_color, custom_def, dot_line,
    draw_night_sky, ease_tint, hero_tint, lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("storm", 245.0, |seed| Box::new(Storm::new(seed)));

#[derive(Clone, Debug)]
struct Bolt {
    x_frac: f64,
    life: f64,
    max_life: f64,
    seed: f64,
    twin: bool,
}

#[derive(Debug)]
struct Storm {
    ps: PixelScene,
    seed: f64,
    rng: Rng,
    crew: Crew,
    cloud_x: f64,
    wind_t: f64,
    rain_t: f64,
    storm_k: f64,
    rotor_t: f64,
    k_smoke: f64,
    k_blue: f64,
    bolt: Option<Bolt>,
    bolt_cd: f64,
    sheet_x: f64,
    sheet_y: f64,
    sheet_life: f64,
}

struct Pal {
    sky_top: u32,
    sky_bot: u32,
    cloud_hi: u32,
    cloud_mid: u32,
    cloud_dark: u32,
    ion_glow: u32,
    bolt_core: u32,
    grass_hi: u32,
    grass_lo: u32,
    barn_wall: u32,
    barn_roof: u32,
    tree: u32,
    lamp: u32,
    rain: u32,
    funnel: u32,
    dust: u32,
    snow: u32,
}

impl Storm {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 47.0 + 7.0),
            crew: Crew::new(4, 26.0, 34.0),
            cloud_x: seed * 9.0,
            wind_t: seed * 1.3,
            rain_t: 0.0,
            storm_k: 0.0,
            rotor_t: seed * 2.1,
            k_smoke: 0.0,
            k_blue: 0.0,
            bolt: None,
            bolt_cd: 28.0,
            sheet_x: 0.62,
            sheet_y: 0.28,
            sheet_life: 0.0,
        }
    }

    fn palette(&self, d: &PixelDials, storm: f64) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let sky_hue = hue.map(|h| shift_hue(h, -18.0));
        let grass_hue = hue.map(|h| shift_hue(h, 38.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;

        let calm_top = wash_tint(0x5592cf, sky_hue, 0.72, 0.12);
        let calm_bot = wash_tint(0xe5d4be, hue.map(|h| shift_hue(h, 20.0)), 0.66, 0.10);
        let dark_top = wash_tint(0x1b2136, sky_hue, 0.74, 0.11);
        let dark_bot = wash_tint(0x47536e, hue.map(|h| shift_hue(h, 12.0)), 0.72, 0.10);
        let day_top = mix(calm_top, dark_top, storm);
        let day_bot = mix(calm_bot, dark_bot, storm);

        let night_top = wash_tint(NIGHT_ZENITH, sky_hue, 0.36, 0.05);
        let night_bot = wash_tint(
            mix(NIGHT_HORIZON, 0x161d33, storm * 0.55),
            sky_hue,
            0.48,
            0.06,
        );

        let sky_top = apply_tints(mix(day_top, night_top, n), s, b, 0x8e7960, 0.76, 0.68);
        let sky_bot = apply_tints(mix(day_bot, night_bot, n), s, b, 0xb89f7e, 0.80, 0.66);

        let c_hi_day = wash_tint(mix(0xf0f4f8, 0x626b82, storm), sky_hue, 0.54, 0.08);
        let c_mid_day = wash_tint(mix(0xbecbd8, 0x353c52, storm), sky_hue, 0.62, 0.09);
        let c_dark_day = wash_tint(mix(0x8ea1b5, 0x1c2030, storm), sky_hue, 0.64, 0.08);

        let cloud_hi = apply_tints(mix(c_hi_day, 0x22293e, n), s, b, 0x9e896e, 0.78, 0.64);
        let cloud_mid = apply_tints(mix(c_mid_day, 0x131726, n), s, b, 0x76644f, 0.80, 0.66);
        let cloud_dark = apply_tints(mix(c_dark_day, 0x090b14, n), s, b, 0x4f4335, 0.80, 0.68);

        let ion_nat = if b > 0.01 {
            mix(0x9a8cff, 0x7ce0ff, b * 0.85)
        } else {
            0x9a8cff
        };
        let ion_glow = apply_tints(hero_tint(ion_nat, hue, 0.21), s, b, 0xd8c3a3, 0.62, 0.55);
        let bolt_core = if b > 0.01 {
            mix(0xf7f6ff, 0xd8f6ff, b * 0.7)
        } else {
            mix(0xf7f6ff, ion_glow, 0.22)
        };

        let g_hi_day = wash_tint(mix(0x7c964d, 0x344432, storm * 0.78), grass_hue, 0.58, 0.09);
        let g_lo_day = wash_tint(mix(0x4b6333, 0x1b261e, storm * 0.82), grass_hue, 0.56, 0.08);
        let grass_hi = apply_tints(mix(g_hi_day, 0x0c1317, n), s, b, 0x806c52, 0.74, 0.70);
        let grass_lo = apply_tints(mix(g_lo_day, 0x06090d, n), s, b, 0x564836, 0.74, 0.74);

        let roof_base = hero_tint(0x9e352b, hue, 0.19);
        let barn_roof = apply_tints(
            mix(mix(roof_base, 0x261d26, storm * 0.45), 0x0c0f18, n * 0.82),
            s,
            b,
            0x5c4f42,
            0.70,
            0.60,
        );
        let barn_wall = apply_tints(
            mix(mix(0x5a2320, 0x1c141c, storm * 0.65), 0x07090f, n * 0.88),
            s,
            b,
            0x3f362d,
            0.70,
            0.55,
        );
        let tree = apply_tints(
            mix(mix(0x283e26, 0x121819, storm * 0.7), 0x06080d, n * 0.9),
            s,
            b,
            0x3c342b,
            0.72,
            0.55,
        );

        let lamp = if b > 0.01 {
            mix(0xffc957, 0x9ce6ff, b * 0.55)
        } else {
            0xffc957
        };
        let rain = apply_tints(
            mix(0xb6cbe0, 0x6c82a3, n * 0.55),
            s,
            b,
            0xc7b090,
            0.75,
            0.45,
        );
        let funnel = apply_tints(mix(0x2a3142, 0x181f30, n), s, b, 0x73614a, 0.82, 0.58);

        Pal {
            sky_top,
            sky_bot,
            cloud_hi,
            cloud_mid,
            cloud_dark,
            ion_glow,
            bolt_core,
            grass_hi,
            grass_lo,
            barn_wall,
            barn_roof,
            tree,
            lamp,
            rain,
            funnel,
            dust: 0x9c8262,
            snow: 0xdff2ff,
        }
    }

    fn ridge_y(&self, x: f64, w: f64, horizon: f64) -> f64 {
        let hill = (noise1(x * 0.065 + self.seed, 13.0) - 0.5) * 1.4;
        let barn_knoll = (-((x / w.max(1.0) - 0.27) / 0.14).powi(2)).exp() * 0.9;
        horizon + hill - barn_knoll
    }

    fn draw_forked_bolt(
        p: &mut Painter,
        x0: f64,
        y_span: (f64, f64),
        seed: f64,
        pal: &Pal,
        intensity: f64,
    ) {
        let (y0, y1) = y_span;
        let core = pal.bolt_core;
        let glow = pal.ion_glow;
        let segs = ((y1 - y0) / 3.2).ceil().clamp(4.0, 18.0) as usize;
        let mut cx = x0;
        let mut cy = y0;
        let col = mix(glow, core, clamp01(intensity * 1.15));
        for i in 1..=segs {
            let f = i as f64 / segs as f64;
            let jitter = (hash1(seed + i as f64 * 37.3) - 0.5) * (3.6 + (1.0 - f) * 2.4);
            let nx = cx + jitter;
            let ny = lerp(y0, y1, f);
            // Soft pixel halo behind trunk
            if intensity > 0.35 {
                let mx = (cx + nx) * 0.5;
                let my = (cy + ny) * 0.25;
                add_px(p, mx, my, glow, intensity * 0.42);
            }
            dot_line(p, cx, cy, nx, ny, col);
            // Side forks at 1-2 mid segments
            if (i == segs / 3 || i == (segs * 2) / 3) && y1 - y0 >= 8.0 {
                let dir = if hash1(seed + i as f64 * 91.1) > 0.5 {
                    1.0
                } else {
                    -1.0
                };
                let fx = nx + dir * (2.5 + hash1(seed + i as f64 * 17.0) * 4.5);
                let fy = (ny + (y1 - y0) * 0.22).min(y1);
                let fx2 = fx + dir * (1.2 + hash1(seed + i as f64 * 53.0) * 2.5);
                let fy2 = (fy + (y1 - y0) * 0.14).min(y1);
                dot_line(p, nx, ny, fx, fy, glow);
                dot_line(p, fx, fy, fx2, fy2, mix(glow, col, 0.4));
            }
            cx = nx;
            cy = ny;
        }
    }

    fn render(&self, p: &mut Painter, d: &PixelDials) {
        if p.w == 0 || p.h == 0 {
            return;
        }
        let w = p.w as f64;
        let h = p.h as f64;
        let work = work_factor(&self.ps.dials, d.level);
        let storm = self.storm_k;
        let pal = self.palette(d, storm);

        let horizon = if d.tall {
            (h * 0.84).floor().max(4.0)
        } else {
            (h * 0.74).floor().max(3.0)
        };
        let hor_i = (horizon as usize).min(p.h);

        // Two-frame crisp silver-white terrain & sky flash on fresh bolt strike!
        let (bolt_k, flash) = match &self.bolt {
            Some(b) => {
                let age = b.max_life - b.life;
                let bk = clamp01(b.life / b.max_life.max(1.0));
                let fl = if age < 2.0 { 1.0 } else { bk * 0.25 };
                (bk, fl)
            }
            None => (0.0, 0.0),
        };
        let flash_col = mix(0xeef3ff, pal.ion_glow, 0.25);

        // 1. Sky gradient (flashed silver on bolt impact)
        let sky_den = horizon.max(1.0);
        for y in 0..hor_i {
            let fy = y as f64 / sky_den;
            let mut col = mix(pal.sky_top, pal.sky_bot, fy.powf(0.85));
            if flash > 0.01 {
                col = mix(col, flash_col, flash * (0.34 + 0.24 * (1.0 - fy)));
            }
            for x in 0..p.w {
                p.set(x as f64, y as f64, col, false);
            }
        }

        // 2. Night stars & moon (visible at idle & peeking above tall stratosphere anvil)
        if d.night > 0.08 {
            let star_dim = if d.tall {
                storm * 0.35 + self.k_smoke * 0.65
            } else {
                storm * 0.88 + self.k_smoke * 0.75
            };
            draw_night_sky(
                p,
                d.columns,
                d.rows,
                d.tall,
                hor_i,
                d.night,
                d.t,
                self.seed,
                !d.tall || storm < 0.7,
                star_dim,
            );
        }

        // 3. Fair-weather calm clouds (idle) -> towering cumulonimbus anvil (storm)
        let cloud_base_y = if d.tall {
            lerp(h * 0.28, h * 0.56, storm)
        } else {
            lerp(h * 0.26, h * 0.44, storm)
        };

        if storm < 0.45 {
            // Soft fair-weather cumulus wisps drifting gently
            let vis = 1.0 - smoothstep(0.15, 0.45, storm);
            let n_wisp = if w >= 60.0 { 5 } else { 3 };
            for i in 0..n_wisp {
                let fi = i as f64;
                let cx = (self.cloud_x * (0.4 + (i % 2) as f64 * 0.2)
                    + fi * (w * 0.34)
                    + self.seed * 7.0)
                    .rem_euclid(w + 8.0)
                    - 4.0;
                let cy = horizon * (0.24 + hash1(fi * 31.0 + self.seed) * 0.26);
                let rx = (w * (0.10 + hash1(fi * 17.0) * 0.08)).clamp(2.2, 14.0);
                let ry = (horizon * 0.14).clamp(0.7, 2.8);
                let x0 = (cx - rx).floor().max(0.0) as usize;
                let x1 = ((cx + rx).ceil() as usize).min(p.w);
                let y0 = (cy - ry).floor().max(0.0) as usize;
                let y1 = ((cy + ry).ceil() as usize).min(hor_i);
                for y in y0..y1 {
                    let ny = (y as f64 + 0.5 - cy) / ry.max(0.4);
                    for x in x0..x1 {
                        let nx = (x as f64 + 0.5 - cx) / rx.max(0.4);
                        if nx * nx + ny * ny <= 1.0 && ny <= 0.65 {
                            let c = if ny < 0.0 {
                                pal.cloud_hi
                            } else {
                                pal.cloud_mid
                            };
                            blend_px(p, x as f64, y as f64, c, vis * 0.72, false);
                        }
                    }
                }
            }
        }

        if storm > 0.06 {
            let cov = smoothstep(0.06, 0.85, storm);
            let anvil_top = if d.tall { h * 0.14 } else { 0.0 };
            let anvil_mid = if d.tall {
                h * 0.30
            } else {
                cloud_base_y * 0.42
            };
            let y_start = anvil_top.floor().max(0.0) as usize;
            let y_end = ((cloud_base_y + 2.0).ceil() as usize).min(hor_i);
            let center_x = if d.tall { w * 0.54 } else { w * 0.62 };

            for y in y_start..y_end {
                let yf = y as f64;
                let fy = clamp01((yf - anvil_top) / (cloud_base_y - anvil_top).max(1.0));
                for x in 0..p.w {
                    let xf = x as f64;
                    let nx = ((xf - center_x) / (w * 0.55).max(1.0)).abs();
                    let n_val =
                        noise1(xf * 0.14 - self.cloud_x * 1.1 + yf * 0.35, self.seed + 23.0);
                    let inside = if d.tall {
                        // Iconic mushroom anvil: wide flat top shelf, narrower updraft turret, broad wall base
                        let half_w = if yf < anvil_mid {
                            lerp(
                                0.32,
                                0.98,
                                clamp01((yf - anvil_top) / (anvil_mid - anvil_top).max(1.0)),
                            )
                        } else if yf < cloud_base_y - 4.0 {
                            0.52 + n_val * 0.24
                        } else {
                            0.84 + n_val * 0.20
                        };
                        nx < half_w * (0.55 + cov * 0.52)
                    } else {
                        let edge = 1.0 - smoothstep(0.55, 1.0, fy);
                        let bulge = (n_val - 0.35) * 1.8;
                        yf <= cloud_base_y + bulge * cov && nx < 0.45 + cov * 0.78 + edge * 0.25
                    };
                    if inside {
                        let bump =
                            noise1(xf * 0.22 - self.cloud_x * 1.4 - yf * 0.5, self.seed + 71.0);
                        let shade = fy * 0.78 + (1.0 - bump) * 0.32;
                        let mut col = if shade < 0.35 {
                            pal.cloud_hi
                        } else if shade < 0.72 {
                            pal.cloud_mid
                        } else {
                            pal.cloud_dark
                        };
                        if flash > 0.01 && fy > 0.45 {
                            col = mix(col, flash_col, flash * 0.58 * bump);
                        }
                        blend_px(p, xf, yf, col, clamp01(cov * 0.95), false);
                    }
                }
            }

            // Internal sheet-lightning belly glow
            if self.sheet_life > 0.02 {
                let sx = self.sheet_x * w;
                let sy = (anvil_top + self.sheet_y * (cloud_base_y - anvil_top)).min(cloud_base_y);
                soft_orb(
                    p,
                    sx,
                    sy,
                    (w * 0.16).clamp(3.0, 14.0),
                    pal.ion_glow,
                    self.sheet_life * 0.65,
                    true,
                );
            }
        }

        // 4. Peak rotating mesocyclone funnel cloud (levels 9-10)
        if work > 0.80 && hor_i >= 5 {
            let fk = smoothstep(0.80, 1.0, work);
            let fx_top = if d.tall { w * 0.58 } else { w * 0.68 };
            let fy_top = cloud_base_y.min(horizon - 2.0).max(1.0);
            let fy_bot = lerp(fy_top + 1.0, horizon + 0.2, fk * 0.96);
            let y0 = fy_top.floor().max(0.0) as usize;
            let y1 = (fy_bot.ceil() as usize).min(hor_i);
            for y in y0..y1 {
                let yf = y as f64;
                let t_f = clamp01((yf - fy_top) / (fy_bot - fy_top).max(1.0));
                let sway = (t_f * PI * 1.8 - self.wind_t * 0.9).sin() * (1.0 + t_f * 1.6) * fk;
                let cx = fx_top + sway;
                let hw = lerp((w * 0.085).clamp(1.2, 5.2), 0.45, t_f.powf(0.65));
                let x0 = (cx - hw).floor().max(0.0) as usize;
                let x1 = ((cx + hw).ceil() as usize).min(p.w);
                for x in x0..x1 {
                    let edge = ((x as f64 - cx) / hw.max(0.4)).abs();
                    let col = if flash > 0.1 {
                        mix(pal.funnel, flash_col, flash * 0.5)
                    } else if edge > 0.55 {
                        pal.cloud_hi
                    } else {
                        pal.funnel
                    };
                    blend_px(p, x as f64, yf, col, fk * (0.85 - edge * 0.25), false);
                }
            }
            // Swirling ground debris specks when funnel nears touchdown
            if fk > 0.55 {
                for i in 0..6 {
                    let fi = i as f64;
                    let ang = self.wind_t * 2.2 + fi * (TAU / 6.0);
                    let dx = fx_top + ang.cos() * (2.2 + fk * 2.8);
                    let dy = (horizon * 2.0 - 1.0 - ang.sin().abs() * 2.2).max(0.0);
                    p.dot(dx, dy, mix(pal.funnel, pal.cloud_hi, 0.5));
                }
            }
        }

        // 5. Jagged forked braille lightning bolts
        if let Some(b) = &self.bolt {
            let bx = b.x_frac * p.dw as f64;
            let top_dy = (cloud_base_y * 2.0 * 0.86).clamp(1.0, (horizon * 2.0 - 3.0).max(1.0));
            let bot_dy = (horizon * 2.0).min(p.dh as f64 - 1.0);
            Self::draw_forked_bolt(p, bx, (top_dy, bot_dy), b.seed, &pal, bolt_k);
            if b.twin && w >= 24.0 {
                let bx2 = ((b.x_frac + 0.18).min(0.92)) * p.dw as f64;
                Self::draw_forked_bolt(
                    p,
                    bx2,
                    (top_dy, bot_dy),
                    b.seed + 413.0,
                    &pal,
                    bolt_k * 0.88,
                );
            }
            // Bright touchdown corona
            soft_orb(p, bx, horizon - 0.4, 3.2, pal.ion_glow, bolt_k * 0.55, true);
        }

        // 6. Diagonal braille rain curtains (or horizontal thundersnow under Blue)
        let rain_k = smoothstep(0.18, 0.95, work);
        if rain_k > 0.02 || self.k_blue > 0.22 {
            let snow_mode = self.k_blue > 0.45;
            let eff = rain_k.max(self.k_blue * 0.45);
            let n_drops =
                ((d.columns * d.rows) as f64 * (0.28 + eff * 0.72)).clamp(8.0, 140.0) as usize;
            let top_dy = (cloud_base_y * 2.0 * 0.85).min(p.dh as f64 * 0.7);
            let span_dy = (horizon * 2.0 + 1.0 - top_dy).max(2.0);
            let dw_f = p.dw.max(1) as f64;
            let drop_col = if snow_mode { pal.snow } else { pal.rain };
            for i in 0..n_drops {
                let fi = i as f64;
                let spd = 0.7 + hash1(fi * 23.0 + self.seed) * 0.65;
                let ry = top_dy
                    + (hash1(fi * 57.1 + self.seed) * span_dy
                        + self.rain_t * spd * if snow_mode { 0.45 } else { 1.0 })
                    .rem_euclid(span_dy);
                let slant = if snow_mode { 1.6 } else { 0.45 + rain_k * 0.65 };
                let rx = (hash1(fi * 83.7 + self.seed) * dw_f - self.rain_t * spd * slant)
                    .rem_euclid(dw_f);
                p.dot(rx, ry, drop_col);
                if !snow_mode && rain_k > 0.55 && i % 2 == 0 && ry > top_dy + 1.0 {
                    p.dot(
                        (rx + 0.6).rem_euclid(dw_f),
                        ry - 1.0,
                        mix(pal.sky_bot, drop_col, 0.55),
                    );
                }
            }
        }

        // 7. Rolling prairie horizon + rippling wind grass
        for x in 0..p.w {
            let xf = x as f64;
            let ry = self.ridge_y(xf, w, horizon);
            let top = ry.floor().max(0.0) as usize;
            let wave = (xf * 0.35 - self.wind_t * (0.6 + work * 2.0)).sin();
            for y in top..p.h {
                let depth = clamp01((y as f64 - ry) / (h - ry).max(1.0));
                let mut col = mix(pal.grass_hi, pal.grass_lo, depth.powf(0.75));
                if y == top && wave > 0.35 {
                    col = mix(col, pal.grass_hi, 0.35);
                }
                if self.k_blue > 0.25 && y == top {
                    col = mix(col, pal.snow, self.k_blue * 0.78);
                }
                if flash > 0.01 {
                    let rim = if y == top { 0.85 } else { 0.30 * (1.0 - depth) };
                    col = mix(col, flash_col, flash * rim);
                }
                p.set(xf, y as f64, col, y == top);
            }
        }

        // 8. Companion distant ridge wind turbines / storm-chaser beacons (Crew)
        let ridge_l = (w * 0.44).min((w - 5.0).max(1.0));
        let ridge_r = (w - 3.0).max(ridge_l + 2.0);
        for m in &self.crew.mates {
            let frac = (m.slot as f64 + 0.5) / self.crew.capacity.max(1) as f64;
            let tx = lerp(ridge_l, ridge_r, frac);
            let gy = self.ridge_y(tx, w, horizon);
            let mast_h = lerp(
                0.0,
                if d.tall {
                    5.5
                } else {
                    (h * 0.24).clamp(2.0, 4.8)
                },
                m.here,
            );
            if mast_h < 0.7 {
                continue;
            }
            let hub_y = (gy - mast_h).max(1.0);
            let mc = companion_color(m.slot, m.seed);
            let tower_c = if flash > 0.2 {
                mix(0x8894a8, flash_col, flash * 0.7)
            } else {
                mix(0x6b7482, 0x262d3d, d.night)
            };
            let hy_i = hub_y.ceil() as usize;
            let gy_i = (gy.ceil() as usize).min(p.h);
            for yy in hy_i..gy_i {
                p.set(tx, yy as f64, tower_c, false);
            }
            // Storm-chaser headlight / nacelle marker
            p.set(tx, gy - 0.2, mc, true);
            if m.waiting && beckon(m, d.t) {
                p.lamp(tx, hub_y, 0xffd24d);
            } else {
                let lamp_c = if resting(Some(m)) {
                    mix(mc, 0x3a2e20, 0.5)
                } else {
                    mc
                };
                p.lamp(tx, hub_y, lamp_c);
            }
            // Spinning 3-blade braille rotor
            if w >= 24.0 && mast_h >= 2.0 {
                let ang0 = if resting(Some(m)) || self.ps.dials.at_rest() {
                    m.seed * TAU
                } else {
                    self.rotor_t * (0.8 + m.busy * 1.4) + m.seed * TAU
                };
                let blen = (mast_h * 0.65).clamp(1.6, 3.8);
                let hdx = tx;
                let hdy = hub_y * 2.0;
                for b in 0..3 {
                    let a = ang0 + b as f64 * (TAU / 3.0);
                    dot_line(
                        p,
                        hdx,
                        hdy,
                        hdx + a.cos() * blen,
                        hdy + a.sin() * blen,
                        if flash > 0.2 {
                            flash_col
                        } else {
                            mix(tower_c, 0xe8eef8, 0.45)
                        },
                    );
                }
            }
            if failed(Some(m)) {
                let lift = (1.0 - m.here) * 4.0;
                p.dot(tx, hub_y * 2.0 - 2.0 - lift, 0x70747a);
            }
        }

        // 9. Lone wind-bent prairie tree (left of barn)
        if w >= 22.0 {
            let tx = (w * 0.13).clamp(2.0, w - 8.0);
            let gy = self.ridge_y(tx, w, horizon);
            let lean = storm * (0.4 + 0.35 * (self.wind_t * 1.6).sin());
            let tree_h = (h * if d.tall { 0.06 } else { 0.20 }).clamp(1.8, 4.5);
            let tc = if flash > 0.25 {
                mix(pal.tree, flash_col, flash * 0.35)
            } else {
                pal.tree
            };
            p.set(tx, gy - 1.0, tc, true);
            if tree_h >= 2.6 {
                p.set(tx + lean * 0.5, gy - 2.0, tc, true);
            }
            let top_y = (gy - tree_h).max(1.0);
            p.set(tx - 1.0 + lean, top_y, tc, true);
            p.set(
                tx + lean,
                top_y,
                if self.k_blue > 0.4 {
                    mix(tc, pal.snow, self.k_blue * 0.65)
                } else {
                    tc
                },
                true,
            );
            p.set(tx + 1.0 + lean, top_y, tc, true);
        }

        // 10. Lone silhouetted hilltop barn + warm amber porch lamp
        let bx = (w * 0.27).clamp(4.0, (w - 4.0).max(4.0));
        let bgy = self.ridge_y(bx, w, horizon);
        let bw = (w * if d.tall { 0.16 } else { 0.09 }).clamp(3.0, 8.0);
        let bh = (h * if d.tall { 0.055 } else { 0.20 }).clamp(1.8, 4.2);
        let bl = (bx - bw * 0.5).floor();
        let br = (bx + bw * 0.5).ceil();
        let bt = (bgy - bh).floor().max(1.0);
        let wall_c = if flash > 0.2 {
            mix(pal.barn_wall, flash_col, flash * 0.28)
        } else {
            pal.barn_wall
        };
        let roof_c = if self.k_blue > 0.35 {
            mix(pal.barn_roof, pal.snow, self.k_blue * 0.72)
        } else if flash > 0.15 {
            mix(pal.barn_roof, flash_col, flash * 0.65)
        } else {
            pal.barn_roof
        };
        p.rect(
            bl,
            bt + 1.0,
            (br - bl).max(3.0),
            (bgy - bt).max(1.0),
            wall_c,
            true,
        );
        // Pitched gable roof
        p.rect(bl, bt, (br - bl).max(3.0), 1.0, roof_c, true);
        if br - bl >= 3.0 {
            p.rect(
                bl + 1.0,
                (bt - 1.0).max(0.0),
                (br - bl - 2.0).max(1.0),
                1.0,
                roof_c,
                true,
            );
        }
        // Warm porch lamp & soft night glow pool
        let lamp_y = (bgy - 1.0).max(bt + 1.0).min(h - 1.0);
        let pulse = 0.88 + 0.12 * (d.t * 0.09 + self.seed).sin();
        if d.night > 0.12 || storm > 0.45 {
            soft_orb(
                p,
                bx,
                lamp_y,
                2.5 + d.night * 2.0,
                pal.lamp,
                (0.18 + d.night * 0.28) * pulse,
                true,
            );
        }
        p.lamp(bx, lamp_y, mix(0xd99638, pal.lamp, pulse));

        // 11. Rolling amber-grey haboob dust wall on Smoke tint
        if self.k_smoke > 0.05 {
            let wall_top = lerp(horizon, horizon * 0.35, self.k_smoke).floor().max(0.0) as usize;
            for y in wall_top..p.h {
                let fy = clamp01((y as f64 - wall_top as f64) / (h - wall_top as f64).max(1.0));
                for x in 0..p.w {
                    let n = noise1(
                        x as f64 * 0.12 - self.wind_t * 0.45 + y as f64 * 0.4,
                        self.seed + 88.0,
                    );
                    blend_px(
                        p,
                        x as f64,
                        y as f64,
                        pal.dust,
                        self.k_smoke * (0.22 + 0.42 * fy * n),
                        false,
                    );
                }
            }
        }
    }
}

impl Scene for Storm {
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

        let rest = self.ps.dials.at_rest();
        let target_storm = if rest {
            0.0
        } else {
            smoothstep(0.02, 0.90, work)
        };
        self.storm_k = approach(self.storm_k, target_storm, 0.045);

        self.cloud_x += if rest { 0.005 } else { 0.015 + work * 0.085 };
        self.wind_t += if rest { 0.028 } else { 0.065 + work * 0.22 };
        self.rotor_t += if rest { 0.0 } else { 0.06 + work * 0.24 };
        if work > 0.18 || self.k_blue > 0.22 {
            self.rain_t += 0.55 + work * 1.65;
        }

        // Internal sheet-lightning flickers inside cloud belly
        if self.sheet_life > 0.0 {
            self.sheet_life = (self.sheet_life - 0.16).max(0.0);
        } else if !rest && work > 0.26 && self.rng.f() < (work - 0.20) * 0.14 {
            self.sheet_x = 0.28 + self.rng.f() * 0.58;
            self.sheet_y = 0.45 + self.rng.f() * 0.45;
            self.sheet_life = 0.55 + self.rng.f() * 0.45;
        }

        // Forked lightning bolts above mid-level
        if let Some(b) = &mut self.bolt {
            b.life -= 1.0;
            if b.life <= 0.0 {
                self.bolt = None;
            }
        } else if !rest && work > 0.46 {
            self.bolt_cd -= 0.55 + (work - 0.46) * 4.2;
            if self.bolt_cd <= 0.0 {
                let max_life = 5.0;
                self.bolt = Some(Bolt {
                    x_frac: 0.40 + self.rng.f() * 0.46,
                    life: max_life,
                    max_life,
                    seed: self.rng.f() * 9999.0 + PI,
                    twin: work > 0.84 && self.rng.f() < 0.65,
                });
                self.bolt_cd = 14.0 + self.rng.f() * 34.0 * (1.15 - work);
            }
        } else {
            self.bolt_cd = self.bolt_cd.min(22.0);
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
