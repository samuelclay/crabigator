//! Lighthouse: coastal headland tower, rotating volumetric Fresnel beam,
//! companion trawlers, calm lapping idle tide escalating into a nor'easter
//! gale with diagonal rain and forked lightning.

use std::f64::consts::{PI, TAU};

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, resting, Crew};
use crate::flow::night::{NIGHT_HORIZON, NIGHT_ZENITH};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, clamp01, hash1, mix, noise1, smoothstep};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, blend_px, companion_color, custom_def, dot_line,
    draw_night_sky, ease_tint, hero_tint, lerp, shift_hue, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("lighthouse", 242.0, |seed| Box::new(Lighthouse::new(seed)));

#[derive(Clone, Debug)]
struct Bolt {
    x_frac: f64,
    life: f64,
    max_life: f64,
    seed: f64,
}

#[derive(Clone, Debug)]
struct Splash {
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    life: f64,
}

#[derive(Debug)]
struct Lighthouse {
    ps: PixelScene,
    seed: f64,
    rng: Rng,
    crew: Crew,
    beam_angle: f64,
    beam_power: f64,
    wave_phase: f64,
    cloud_x: f64,
    rain_t: f64,
    k_smoke: f64,
    k_blue: f64,
    bolt: Option<Bolt>,
    bolt_cooldown: f64,
    splashes: Vec<Splash>,
    fog_t: f64,
}

struct Pal {
    sky_top: u32,
    sky_bot: u32,
    cloud: u32,
    cloud_dark: u32,
    sea_top: u32,
    sea_bot: u32,
    foam: u32,
    rock: u32,
    rock_hi: u32,
    tower_white: u32,
    tower_shade: u32,
    tower_stripe: u32,
    tower_stripe_shade: u32,
    iron: u32,
    cottage: u32,
    roof: u32,
    lamp_warm: u32,
    beam: u32,
    buoy_red: u32,
    rain: u32,
    fog: u32,
    bolt: u32,
}

impl Lighthouse {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 19.0 + 3.0),
            crew: Crew::new(4, 34.0, 42.0),
            beam_angle: 0.35,
            beam_power: 0.0,
            wave_phase: seed * 1.7,
            cloud_x: seed * 11.0,
            rain_t: 0.0,
            k_smoke: 0.0,
            k_blue: 0.0,
            bolt: None,
            bolt_cooldown: 40.0,
            splashes: Vec::new(),
            fog_t: 0.0,
        }
    }

    fn palette(&self, d: &PixelDials, work: f64) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let sky_hue = hue.map(|h| shift_hue(h, -14.0));
        let sea_hue = hue.map(|h| shift_hue(h, 16.0));
        let storm = smoothstep(0.35, 1.0, work);
        let n = d.night;

        let day_top = mix(0x4b93d6, 0x223045, storm * 0.78);
        let day_bot = mix(0xa8d4f0, 0x45566c, storm * 0.78);
        let night_top = wash_tint(NIGHT_ZENITH, sky_hue, 0.36, 0.05);
        let night_bot = wash_tint(NIGHT_HORIZON, sky_hue, 0.42, 0.06);

        let mut sky_top = mix(wash_tint(day_top, sky_hue, 0.72, 0.12), night_top, n);
        let mut sky_bot = mix(wash_tint(day_bot, sky_hue, 0.68, 0.11), night_bot, n);

        let day_sea_top = mix(0x1f7ca8, 0x183d54, storm * 0.7);
        let day_sea_bot = mix(0x0d3d5c, 0x091c2b, storm * 0.7);
        let night_sea_top = wash_tint(0x0a1c30, sea_hue, 0.45, 0.07);
        let night_sea_bot = wash_tint(0x040b16, sea_hue, 0.38, 0.05);

        let mut sea_top = mix(
            wash_tint(day_sea_top, sea_hue, 0.72, 0.12),
            night_sea_top,
            n,
        );
        let mut sea_bot = mix(
            wash_tint(day_sea_bot, sea_hue, 0.66, 0.10),
            night_sea_bot,
            n,
        );

        let cloud_base = mix(mix(0xdce8f2, 0x5c6b7c, storm), 0x141d2e, n);
        let cloud_dark_base = mix(mix(0x9ab2c7, 0x2c3847, storm), 0x0a101b, n);
        let cloud = wash_tint(cloud_base, sky_hue, 0.42, 0.06);
        let cloud_dark = wash_tint(cloud_dark_base, sky_hue, 0.45, 0.06);

        let stripe_base = hero_tint(0xd93c2e, hue, 0.19);
        let stripe = mix(stripe_base, mix(stripe_base, 0x101622, 0.52), n);
        let stripe_shade = mix(stripe, 0x0a0d14, 0.38);

        let tower_white = mix(0xf0eee8, 0x6f7b92, n * 0.78);
        let tower_shade = mix(0xb7bcc6, 0x3b4456, n * 0.8);
        let rock = mix(0x464a52, 0x191d26, n * 0.85);
        let rock_hi = mix(0x6b707a, 0x2a3140, n * 0.82);

        let beam_nat = mix(0xfff0b3, 0xffd773, n);
        let beam = if self.k_blue > 0.01 {
            mix(beam_nat, 0x70d4ff, self.k_blue * 0.9)
        } else {
            beam_nat
        };
        let lamp_warm = if self.k_blue > 0.01 {
            mix(0xffcf63, 0x8ae0ff, self.k_blue * 0.65)
        } else {
            0xffcf63
        };

        let s = self.k_smoke;
        let b = self.k_blue;
        sky_top = apply_tints(sky_top, s, b, 0x6a727b, 0.78, 0.65);
        sky_bot = apply_tints(sky_bot, s, b, 0x88919a, 0.82, 0.65);
        sea_top = apply_tints(sea_top, s, b, 0x4f5a63, 0.72, 0.72);
        sea_bot = apply_tints(sea_bot, s, b, 0x313840, 0.68, 0.75);

        Pal {
            sky_top,
            sky_bot,
            cloud: apply_tints(cloud, s, b, 0x8e969e, 0.8, 0.6),
            cloud_dark: apply_tints(cloud_dark, s, b, 0x565e66, 0.8, 0.6),
            sea_top,
            sea_bot,
            foam: apply_tints(
                mix(0xeef6fc, 0x9cb8d4, n * 0.55),
                s,
                b,
                0xb8c0c7,
                0.55,
                0.45,
            ),
            rock: apply_tints(rock, s, b, 0x464b50, 0.4, 0.4),
            rock_hi: apply_tints(rock_hi, s, b, 0x636970, 0.4, 0.45),
            tower_white: apply_tints(tower_white, s, b, 0xbec4ca, 0.45, 0.35),
            tower_shade: apply_tints(tower_shade, s, b, 0x848b92, 0.45, 0.4),
            tower_stripe: apply_tints(stripe, s, b, 0x6d7074, 0.55, 0.5),
            tower_stripe_shade: apply_tints(stripe_shade, s, b, 0x484b4f, 0.55, 0.5),
            iron: mix(0x272d38, 0x10141c, n * 0.7),
            cottage: apply_tints(
                mix(0xe8e2d5, 0x5c6475, n * 0.78),
                s,
                b,
                0xa8aeb4,
                0.45,
                0.35,
            ),
            roof: apply_tints(stripe_shade, s, b, 0x4a4f55, 0.5, 0.45),
            lamp_warm,
            beam: apply_tints(beam, s, b, 0xd4d8dc, 0.45, 0.2),
            buoy_red: 0xff3b30,
            rain: apply_tints(mix(0xc4dcf0, 0x7691b2, n * 0.55), s, b, 0xa0a8b0, 0.5, 0.55),
            fog: mix(0xb6c0c8, 0x3b4656, n * 0.75),
            bolt: mix(0xf6fbff, 0x9ce3ff, b * 0.7),
        }
    }

    fn sea_height(&self, x: f64, base_y: f64, work: f64) -> f64 {
        let amp = 0.16 + work * work * 1.45;
        let w1 = (x * 0.16 - self.wave_phase).sin() * amp;
        let w2 = (x * 0.34 + self.wave_phase * 0.72 + self.seed).sin() * (amp * 0.42);
        let w3 = (x * 0.075 - self.wave_phase * 0.45).cos() * (0.10 + work * 0.45);
        base_y + w1 + w2 + w3
    }

    fn render(&self, p: &mut Painter, d: &PixelDials) {
        let w = p.w as f64;
        let h = p.h as f64;
        let work = work_factor(&self.ps.dials, d.level);
        let storm = smoothstep(0.32, 1.0, work);
        let pal = self.palette(d, work);

        let flash = self.bolt.as_ref().map_or(0.0, |b| {
            let f = clamp01(b.life / b.max_life);
            if f > 0.55 {
                (f - 0.55) / 0.45
            } else {
                f * 0.25
            }
        });

        let sea_base = if d.tall {
            (h * 0.80).min(h - 4.0)
        } else {
            (h * 0.70).min(h - 2.2)
        };
        let sky_bottom_py = (sea_base.ceil() as usize).min(p.h);

        // 1. Sky gradient + gentle clouds
        for y in 0..sky_bottom_py {
            let fy = y as f64 / sea_base.max(1.0);
            let row_sky = mix(pal.sky_top, pal.sky_bot, fy.powf(0.85));
            let row_sky = if flash > 0.01 {
                mix(row_sky, pal.bolt, flash * (0.38 - fy * 0.14).max(0.1))
            } else {
                row_sky
            };
            for x in 0..p.w {
                p.set(x as f64, y as f64, row_sky, false);
            }
        }

        // 2. Night stars & moon (dimmed as storm clouds or smoke roll in)
        let sky_dim = (storm * 0.82 + self.k_smoke * 0.85).min(0.95);
        draw_night_sky(
            p,
            d.columns,
            d.rows,
            d.tall,
            sky_bottom_py,
            d.night,
            d.t,
            self.seed,
            !d.tall || d.rows >= 6,
            sky_dim,
        );

        // 3. Layered drifting clouds (subtle wisps at idle, heavy dark bank in storm)
        let cloud_band = (sea_base * (0.42 + storm * 0.30)).max(1.5);
        let cloud_thresh = 0.70 - storm * 0.36;
        for y in 0..(cloud_band.ceil() as usize).min(sky_bottom_py) {
            let fy = y as f64 / cloud_band.max(1.0);
            for x in 0..p.w {
                let n1 = noise1(
                    x as f64 * 0.085 + self.cloud_x + y as f64 * 0.37,
                    self.seed + 2.0,
                );
                let n2 = noise1(
                    x as f64 * 0.19 + self.cloud_x * 1.4 - y as f64 * 0.5,
                    self.seed + 9.0,
                );
                let dens = (n1 * 0.65 + n2 * 0.35) - fy * 0.22;
                if dens > cloud_thresh {
                    let k = clamp01((dens - cloud_thresh) * 3.2) * (0.35 + storm * 0.55);
                    let c = mix(pal.cloud, pal.cloud_dark, clamp01(fy * 1.15 + storm * 0.25));
                    let c = if flash > 0.01 {
                        mix(c, pal.bolt, flash * 0.45)
                    } else {
                        c
                    };
                    blend_px(p, x as f64, y as f64, c, k, false);
                }
            }
        }

        // 4. Lightning bolt (behind tower, above sea)
        if let Some(bolt) = &self.bolt {
            let bx0 = bolt.x_frac * p.dw as f64;
            let by0 = 0.0;
            let by1 = (sea_base * 2.0).min(p.dh as f64 - 1.0);
            let segs = 7usize;
            let mut px = bx0;
            let mut py = by0;
            let b_col = mix(
                pal.sky_top,
                pal.bolt,
                clamp01(bolt.life / bolt.max_life + 0.3),
            );
            for i in 1..=segs {
                let f = i as f64 / segs as f64;
                let nx = bx0 + (hash1(bolt.seed + i as f64 * 17.3) - 0.5) * (p.dw as f64 * 0.16);
                let ny = by0 + (by1 - by0) * f;
                dot_line(p, px, py, nx, ny, b_col);
                if i == 3 || i == 5 {
                    let fork_x = nx
                        + if hash1(bolt.seed + i as f64) > 0.5 {
                            4.5
                        } else {
                            -4.5
                        };
                    let fork_y = (ny + (by1 - by0) * 0.22).min(by1);
                    dot_line(p, nx, ny, fork_x, fork_y, mix(b_col, pal.sky_bot, 0.35));
                }
                px = nx;
                py = ny;
            }
        }

        // 5. Tower & headland geometry
        let (tower_x, cliff_l, cliff_r, cliff_top) = if d.tall {
            let cx = w * 0.5;
            let half = (w * 0.30).clamp(5.0, 14.0);
            let ct = (sea_base - (h * 0.11).clamp(1.6, 8.0)).max(2.0);
            (cx, cx - half, cx + half, ct)
        } else {
            let cw = (w * 0.24).clamp(6.5, 22.0);
            let tx = (cw * 0.46).max(3.0);
            let ct = (sea_base - (h * 0.17).clamp(1.2, 4.5)).max(2.5);
            (tx, 0.0, cw, ct)
        };

        let tower_h = if d.tall {
            (cliff_top - h * 0.18).clamp(5.0, h * 0.62)
        } else {
            (cliff_top - (h * 0.14).max(0.8)).clamp(3.2, h * 0.58)
        };
        let lantern_y = (cliff_top - tower_h).max(1.0);
        let base_half_w = if d.tall {
            (w * 0.11).clamp(1.8, 5.2)
        } else {
            (tower_h * 0.24).clamp(1.1, 3.4)
        };
        let top_half_w = (base_half_w * 0.60).max(0.85);

        // 6. Volumetric rotating Fresnel beam (behind glass cap, drawn across sky)
        let bp = self.beam_power * (1.0 - self.k_smoke * 0.48);
        if bp > 0.02 {
            let cos_a = self.beam_angle.cos();
            let sin_a = self.beam_angle.sin();
            let reach = w * (0.56 + 0.44 * bp) * (0.48 + 0.52 * cos_a.abs());
            let beam_alpha_base = (0.20 + 0.42 * d.night + 0.20 * storm) * bp;
            for dir in [-1.0_f64, 1.0_f64] {
                let side_len = reach * if (dir * cos_a) >= 0.0 { 1.0 } else { 0.72 };
                if side_len < 1.5 {
                    continue;
                }
                let slope = 0.06 + 0.04 * sin_a * dir;
                let x_start = if dir > 0.0 {
                    tower_x
                } else {
                    (tower_x - side_len).max(0.0)
                };
                let x_end = if dir > 0.0 {
                    (tower_x + side_len).min(w - 1.0)
                } else {
                    tower_x
                };
                for xi in
                    (x_start.floor() as usize)..=(x_end.ceil() as usize).min(p.w.saturating_sub(1))
                {
                    let dist = (xi as f64 - tower_x).abs();
                    if dist < top_half_w * 0.5 || dist > side_len {
                        continue;
                    }
                    let t_d = dist / side_len;
                    let half_spread = 0.55 + t_d * (2.2 + tower_h * 0.28);
                    let cy = lantern_y + dist * slope;
                    let y0 = (cy - half_spread - 0.5).floor().max(0.0) as usize;
                    let y1 = ((cy + half_spread + 0.5).ceil() as usize).min(sky_bottom_py);
                    let along = (1.0 - t_d).powf(1.35);
                    for yi in y0..y1 {
                        let dy = (yi as f64 - cy).abs() / half_spread.max(0.5);
                        if dy < 1.0 {
                            let core = (1.0 - dy * dy).powf(1.4);
                            add_px(
                                p,
                                xi as f64,
                                yi as f64,
                                pal.beam,
                                beam_alpha_base * along * core,
                            );
                        }
                    }
                }
            }
            // Extra lens-on glare as the beam sweeps straight past the viewer
            let toward = clamp01(sin_a.abs() - 0.65) / 0.35;
            if toward > 0.01 {
                let r = 1.6 + toward * (2.2 + d.night * 1.4);
                for dy in -(r.ceil() as i32)..=(r.ceil() as i32) {
                    for dx in -((r * 1.8).ceil() as i32)..=((r * 1.8).ceil() as i32) {
                        let dd = ((dx as f64 / (r * 1.8)).powi(2) + (dy as f64 / r).powi(2)).sqrt();
                        if dd < 1.0 {
                            add_px(
                                p,
                                tower_x + dx as f64,
                                lantern_y + dy as f64,
                                pal.beam,
                                (1.0 - dd) * 0.42 * toward * bp,
                            );
                        }
                    }
                }
            }
        }

        // 7. Distant calm daylight gulls at moderate work levels
        if d.night < 0.6 && storm < 0.55 && work > 0.05 && w >= 28.0 && sea_base >= 5.0 {
            let gull_col = mix(0xe8eef5, pal.sky_bot, d.night * 0.7);
            let n_gulls = if w >= 55.0 { 3 } else { 2 };
            for i in 0..n_gulls {
                let fi = i as f64;
                let gx = ((self.cloud_x * 6.5 + fi * 19.0 + self.seed * 5.0) % (p.dw as f64 - 8.0))
                    + 4.0;
                let gy = (sea_base * 0.45 + fi * 2.4 + (d.t * 0.08 + fi * 2.0).sin() * 1.1)
                    .clamp(2.0, sea_base * 1.6);
                let flap = if ((d.t * 0.25 + fi * 3.0).sin()) > 0.0 {
                    -1.0
                } else {
                    0.0
                };
                p.dot(gx - 1.0, gy + flap, gull_col);
                p.dot(gx, gy, gull_col);
                p.dot(gx + 1.0, gy + flap, gull_col);
            }
        }

        // 8. Ocean + gentle reflection of moon/beam + crests
        let beam_x_hit = tower_x + self.beam_angle.cos() * w * 0.52;
        let moon_x = d.columns as f64 * 2.0 * 0.82;
        for x in 0..p.w {
            let xf = x as f64;
            let sy = self.sea_height(xf, sea_base, work);
            let y_top = sy.floor().max(0.0) as usize;
            let crest = clamp01((sea_base - sy) / (0.25 + work * 1.1));
            for y in y_top..p.h {
                let depth = clamp01((y as f64 - sy) / (h - sea_base).max(1.0));
                let mut col = mix(pal.sea_top, pal.sea_bot, depth.powf(0.8));
                if flash > 0.01 {
                    col = mix(col, pal.bolt, flash * 0.25 * (1.0 - depth * 0.6));
                }
                // Foam crests on busy waves
                if y == y_top && (work > 0.12 && crest > (0.72 - work * 0.42)) {
                    col = mix(col, pal.foam, clamp01(0.35 + work * 0.6));
                }
                // Subtle idle water sheen / moonpath
                if d.night > 0.15 && sky_dim < 0.85 {
                    let md = (xf - moon_x).abs();
                    let spread = 1.6 + depth * 3.8 + work * 2.5;
                    if md < spread {
                        let shimmer =
                            0.5 + 0.5 * (xf * 0.6 + y as f64 * 2.1 + self.wave_phase * 1.3).sin();
                        col = mix(
                            col,
                            0xf2eed6,
                            (1.0 - md / spread) * 0.28 * d.night * (1.0 - sky_dim) * shimmer,
                        );
                    }
                }
                // Beam glint skimming the ocean
                if bp > 0.05 {
                    let bd = (xf - beam_x_hit).abs();
                    let spread = 3.0 + bp * 8.0 + depth * 4.0;
                    if bd < spread {
                        let shimmer =
                            0.45 + 0.55 * (xf * 0.45 - self.wave_phase * 1.5 + y as f64).sin();
                        col = mix(
                            col,
                            pal.beam,
                            (1.0 - bd / spread) * 0.26 * bp * (1.0 - depth * 0.55) * shimmer,
                        );
                    }
                }
                p.set(xf, y as f64, col, false);
            }
            // Tiny gentle braille sparkle glints at rest & mid-levels
            if work < 0.6 {
                let g_wave = (xf * 0.42 + self.wave_phase * 0.8 + self.seed).sin();
                if g_wave > 0.94 && x % 3 == 0 {
                    let gy = (sy * 2.0
                        + 1.0
                        + hash1(xf + self.seed) * ((p.dh as f64 - sy * 2.0 - 2.0).max(0.0)))
                    .min(p.dh as f64 - 1.0);
                    p.dot(xf, gy, mix(pal.sea_top, pal.foam, 0.55));
                }
            }
        }

        // 9. Companion trawlers / sailboats (Crew)
        let bay_l = if d.tall {
            2.0
        } else {
            (cliff_r + 3.0).min(w - 6.0)
        };
        let bay_r = (w - 5.0).max(bay_l + 2.0);
        for m in &self.crew.mates {
            if d.tall && m.slot >= 2 {
                continue;
            }
            let frac = (m.slot as f64 + 0.5) / self.crew.capacity.max(1) as f64;
            let target_x = if d.tall {
                if m.slot == 0 {
                    (cliff_l - 3.0).max(2.5)
                } else {
                    (cliff_r + 3.0).min(w - 3.5)
                }
            } else {
                bay_l + (bay_r - bay_l) * (0.12 + frac * 0.78)
            };
            let entry_x = w + 3.0;
            let drift = if !m.leaving && m.busy > 0.2 && !self.ps.dials.at_rest() {
                (d.t * 0.045 + m.seed * TAU).sin() * 2.4 * m.busy
            } else {
                0.0
            };
            let bx = lerp(entry_x, target_x + drift, m.here);
            if bx < 1.0 || bx > w - 1.0 {
                continue;
            }
            let by = self.sea_height(bx, sea_base, work * 0.75);
            let hull_c = companion_color(m.slot, m.seed);
            let hull_c = mix(hull_c, mix(hull_c, 0x0b1018, 0.45), d.night);
            p.set(bx - 1.0, by, hull_c, true);
            p.set(bx, by, hull_c, true);
            p.set(bx + 1.0, by, hull_c, true);
            // Tiny wheelhouse & mast
            p.set(bx, by - 1.0, pal.tower_white, true);
            if m.waiting && beckon(m, d.t) {
                p.lamp(bx, by - 2.0, 0xffc83b);
            } else if !resting(Some(m)) || d.night > 0.3 {
                let deck_l = if resting(Some(m)) { 0xc89a40 } else { 0xffe28a };
                p.lamp(bx, by - 1.0, deck_l);
            }
            // Active white wake dots
            if m.busy > 0.4 && !self.ps.dials.at_rest() {
                p.dot(bx - 2.0, by * 2.0 + 1.0, pal.foam);
                p.dot(bx - 3.0, by * 2.0 + 1.0, mix(pal.sea_top, pal.foam, 0.5));
            }
            // Failed departure diesel puff
            if failed(Some(m)) {
                p.dot(bx, by * 2.0 - 4.0 - (1.0 - m.here) * 4.0, 0x5c6168);
                p.dot(bx - 1.0, by * 2.0 - 5.0 - (1.0 - m.here) * 5.0, 0x454a50);
            }
        }

        // 10. Distant harbor blinking buoy
        if w >= 24.0 && (!d.tall || cliff_r + 3.0 < w) {
            let buoy_x = (w * 0.88).min(w - 2.0);
            let buoy_y = self.sea_height(buoy_x, sea_base, work * 0.85);
            p.set(buoy_x, buoy_y, pal.iron, true);
            let blink = ((d.t * 0.08 + self.seed).sin()) > 0.15;
            if blink {
                p.lamp(buoy_x, (buoy_y - 1.0).max(0.0), pal.buoy_red);
            } else {
                p.set(buoy_x, (buoy_y - 1.0).max(0.0), 0x5a1d1c, false);
            }
        }

        // 11. Rocky headland cliff
        let cl0 = cliff_l.floor().max(0.0) as usize;
        let cr1 = (cliff_r.ceil() as usize).min(p.w);
        for x in cl0..cr1 {
            let xf = x as f64;
            let edge_slope = if d.tall {
                let d_edge =
                    ((xf - tower_x).abs() / ((cliff_r - cliff_l) * 0.5).max(1.0)).clamp(0.0, 1.0);
                smoothstep(0.55, 1.0, d_edge) * (sea_base - cliff_top + 1.2)
            } else {
                let d_edge = (xf / cliff_r.max(1.0)).clamp(0.0, 1.0);
                smoothstep(0.62, 1.0, d_edge) * (sea_base - cliff_top + 1.5)
            };
            let crag = (noise1(xf * 0.45, self.seed + 41.0) - 0.5) * 1.1;
            let top_y = (cliff_top + edge_slope + crag).floor().max(0.0) as usize;
            for y in top_y..p.h {
                let is_hi =
                    y == top_y || (hash1(xf * 13.0 + y as f64 * 29.0) > 0.72 && y < top_y + 3);
                let mut rc = if is_hi { pal.rock_hi } else { pal.rock };
                if flash > 0.01 && y == top_y {
                    rc = mix(rc, pal.bolt, flash * 0.35);
                }
                p.set(xf, y as f64, rc, y == top_y);
            }
        }

        // 12. Keeper's cottage beside tower (when room allows)
        let show_cottage = !d.tall && (cliff_r - tower_x) >= base_half_w + 3.2 && w >= 26.0;
        if show_cottage {
            let cx0 = (tower_x + base_half_w + 0.8).round();
            let cw = 3.0_f64.min(cliff_r - cx0 - 0.8).max(2.0);
            let ch = if h >= 14.0 { 2.0 } else { 1.0 };
            let cy0 = cliff_top - ch;
            p.rect(cx0, cy0, cw, ch, pal.cottage, true);
            p.rect(cx0, cy0 - 1.0, cw, 1.0, pal.roof, true);
            let win_glow = mix(0xffb84a, 0xffdf82, 0.5 + 0.5 * (d.t * 0.07).sin());
            p.lamp(cx0 + (cw * 0.5).floor(), cy0 + ch - 1.0, win_glow);
        }

        // 13. Tapered striped lighthouse tower
        let stripes = if tower_h >= 12.0 { 5.0 } else { 3.0 };
        let y_top = (lantern_y + 1.0).floor().max(0.0) as usize;
        let y_bot = (cliff_top.ceil() as usize).min(p.h);
        for y in y_top..y_bot {
            let f = clamp01((y as f64 - lantern_y) / tower_h.max(1.0));
            let hw = lerp(top_half_w, base_half_w, f);
            let band = ((f * stripes).floor() as i32) % 2 == 1;
            let x0 = (tower_x - hw).round().max(0.0) as usize;
            let x1 = ((tower_x + hw).round() as usize).min(p.w.saturating_sub(1));
            for x in x0..=x1 {
                let side = if hw > 1.1 {
                    (x as f64 - tower_x) / hw
                } else {
                    0.0
                };
                let shaded = side > 0.42;
                let mut col = match (band, shaded) {
                    (true, false) => pal.tower_stripe,
                    (true, true) => pal.tower_stripe_shade,
                    (false, false) => pal.tower_white,
                    (false, true) => pal.tower_shade,
                };
                if flash > 0.01 && side < 0.0 {
                    col = mix(col, pal.bolt, flash * 0.3);
                }
                p.set(x as f64, y as f64, col, true);
            }
            // Spiral staircase slit windows on tall spine
            if d.tall && y > y_top + 2 && y + 2 < y_bot && (y - y_top) % 6 == 0 {
                let step_idx = ((y - y_top) / 6) as f64;
                let slit_x = tower_x + (step_idx * 1.1).sin() * (hw * 0.45);
                let active_slit =
                    ((self.beam_angle * 0.5 + step_idx * 0.8).sin()) > 0.2 || d.night > 0.5;
                if active_slit {
                    p.lamp(
                        slit_x,
                        y as f64,
                        mix(0xb07d32, pal.lamp_warm, 0.35 + bp * 0.65),
                    );
                }
            }
        }

        // Gallery ring, lantern room glass, dome cap
        let gal_hw = (top_half_w + 0.65).min(base_half_w + 1.0);
        p.rect(
            (tower_x - gal_hw).round(),
            (lantern_y + 1.0).floor(),
            (gal_hw * 2.0 + 1.0).round(),
            1.0,
            pal.iron,
            true,
        );
        let bulb_col = if bp > 0.05 {
            mix(
                pal.lamp_warm,
                0xfffce6,
                clamp01(bp * 0.75 + self.beam_angle.sin().abs() * 0.25),
            )
        } else {
            // Subtle warm resting pilot dot at idle
            let breathe = 0.55 + 0.45 * (d.t * 0.055).sin();
            mix(
                0x524228,
                pal.lamp_warm,
                0.32 + breathe * 0.22 + d.night * 0.18,
            )
        };
        let lx0 = (tower_x - (top_half_w * 0.65)).round();
        let lw = ((top_half_w * 1.3).round()).max(1.0);
        for dx in 0..(lw as usize) {
            p.lamp(lx0 + dx as f64, lantern_y.floor(), bulb_col);
        }
        if lantern_y >= 1.0 {
            p.rect(
                lx0,
                (lantern_y - 1.0).floor(),
                lw,
                1.0,
                pal.tower_stripe_shade,
                true,
            );
        }

        // 14. Crashing breaker spray particles off headland edge
        for sp in &self.splashes {
            let alpha = clamp01(sp.life * 2.2);
            if alpha > 0.05 {
                p.dot(sp.x, sp.y, mix(pal.sea_top, pal.foam, alpha));
            }
        }

        // 15. Wind-angled braille rain (levels 4+)
        let rain_k = smoothstep(0.28, 0.95, work);
        if rain_k > 0.02 {
            let count = ((p.dw * p.dh) as f64 * 0.028 * rain_k).round() as usize;
            let slant = 1.0 + rain_k * 2.4;
            for i in 0..count {
                let fi = i as f64;
                let spd = 1.4 + hash1(fi * 19.3) * 1.1;
                let ry =
                    (hash1(fi * 71.7 + self.seed) * p.dh as f64 + self.rain_t * spd) % p.dh as f64;
                let rx = (hash1(fi * 43.1 + self.seed) * p.dw as f64
                    - self.rain_t * spd * (0.28 + rain_k * 0.25))
                    .rem_euclid(p.dw as f64);
                p.dot(rx, ry, pal.rain);
                if rain_k > 0.55 && i % 2 == 0 {
                    p.dot(rx + slant * 0.35, ry - 1.0, mix(pal.sky_bot, pal.rain, 0.6));
                }
            }
        }

        // 16. Rolling sea fog bank on Smoke tint
        if self.k_smoke > 0.05 {
            let fog_top = (sea_base - 2.5 - self.k_smoke * 2.0).max(0.0) as usize;
            for y in fog_top..p.h {
                for x in 0..p.w {
                    let n = noise1(
                        x as f64 * 0.14 + self.fog_t + y as f64 * 0.6,
                        self.seed + 77.0,
                    );
                    let a = self.k_smoke * (0.28 + 0.34 * n);
                    blend_px(p, x as f64, y as f64, pal.fog, a, false);
                }
            }
        }
    }
}

impl Scene for Lighthouse {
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

        // Gentle ambient lap & cloud drift at idle; vigorous storm motion when busy
        self.wave_phase += if self.ps.dials.at_rest() {
            0.032
        } else {
            0.055 + work * 0.24
        };
        self.cloud_x += if self.ps.dials.at_rest() {
            0.004
        } else {
            0.012 + work * 0.065
        };
        self.fog_t += 0.025;

        let target_power = if self.ps.dials.at_rest() {
            0.0
        } else {
            0.35 + work * 0.65
        };
        self.beam_power = approach(self.beam_power, target_power, 0.06);
        if self.beam_power > 0.02 {
            self.beam_angle = (self.beam_angle + 0.038 + work * 0.13) % TAU;
        }
        if work > 0.28 {
            self.rain_t += 0.65 + work * 1.45;
        }

        // Crashing cliff spray particles at mid-high levels
        let w = (d.columns * 2) as f64;
        let h = (d.rows * 2) as f64;
        let sea_base = if d.tall { h * 0.80 } else { h * 0.70 };
        let cliff_edge = if d.tall {
            w * 0.5 + (w * 0.30).clamp(5.0, 14.0)
        } else {
            (w * 0.24).clamp(6.5, 22.0)
        };
        if work > 0.35 && self.rng.f() < (work - 0.25) * 0.55 && self.splashes.len() < 48 {
            let burst = 2 + (work * 4.0) as usize;
            for _ in 0..burst {
                self.splashes.push(Splash {
                    x: cliff_edge + (self.rng.f() - 0.5) * 2.0,
                    y: sea_base * 2.0,
                    vx: (self.rng.f() - 0.65) * (0.4 + work * 0.9),
                    vy: -(0.7 + self.rng.f() * (1.2 + work * 1.4)),
                    life: 0.45 + self.rng.f() * 0.5,
                });
            }
        }
        for sp in &mut self.splashes {
            sp.x += sp.vx;
            sp.y += sp.vy;
            sp.vy += 0.14;
            sp.life -= 0.045;
        }
        self.splashes.retain(|s| s.life > 0.0);

        // Occasional nor'easter lightning above level 7.5
        if let Some(b) = &mut self.bolt {
            b.life -= 1.0;
            if b.life <= 0.0 {
                self.bolt = None;
            }
        } else if work > 0.72 {
            self.bolt_cooldown -= 0.7 + (work - 0.72) * 3.8;
            if self.bolt_cooldown <= 0.0 {
                let x_frac = 0.42 + self.rng.f() * 0.50;
                self.bolt = Some(Bolt {
                    x_frac,
                    life: 5.0,
                    max_life: 5.0,
                    seed: self.rng.f() * 9999.0 + PI,
                });
                self.bolt_cooldown = 18.0 + self.rng.f() * 44.0 * (1.15 - work);
            }
        } else {
            self.bolt_cooldown = self.bolt_cooldown.min(30.0);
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
