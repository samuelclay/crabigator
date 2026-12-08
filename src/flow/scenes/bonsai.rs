//! Bonsai: sculptural miniature tree in a glazed ceramic pot whose accent hue
//! selects its botanical species (cherry pink, wisteria violet, maple coral,
//! ginkgo gold, jade). Gentle canopy breath and dew glint at idle; swirling
//! petal ribbons and slanted sunbeams at peak; moonlit stone lantern and
//! drifting fireflies at night.

use std::f64::consts::TAU;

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
    bright: bool,
    life: f64,
}

#[derive(Clone, Copy)]
struct Tuft {
    cx: f64,
    cy: f64,
    rx: f64,
    ry: f64,
}

#[derive(Debug)]
struct Bonsai {
    ps: PixelScene,
    seed: f64,
    rng: Rng,
    crew: Crew,
    wind_t: f64,
    gust: f64,
    bloom: f64,
    smoke_t: f64,
    k_smoke: f64,
    k_blue: f64,
    petals: Vec<Petal>,
}

struct Pal {
    sky_top: u32,
    sky_bot: u32,
    ridge: u32,
    sand_hi: u32,
    sand_lo: u32,
    pot: u32,
    pot_sh: u32,
    pot_stripe: u32,
    moss_hi: u32,
    moss_lo: u32,
    bark: u32,
    bark_hi: u32,
    fol_sh: u32,
    fol_mid: u32,
    fol_hi: u32,
    petal: u32,
    petal_hi: u32,
    stone: u32,
    stone_hi: u32,
    lamp: u32,
    firefly: u32,
    sunbeam: u32,
    frost: u32,
    mist: u32,
}

impl Bonsai {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 31.0 + 11.0),
            crew: Crew::new(4, 28.0, 36.0),
            wind_t: seed * 1.9,
            gust: 0.0,
            bloom: 0.0,
            smoke_t: seed * 4.1,
            k_smoke: 0.0,
            k_blue: 0.0,
            petals: Vec::new(),
        }
    }

    fn palette(&self, d: &PixelDials) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let sky_hue = hue.map(|h| shift_hue(h, -34.0));
        let fol_hi_hue = hue.map(|h| shift_hue(h, -10.0));
        let fol_sh_hue = hue.map(|h| shift_hue(h, 16.0));
        let pot_hue = hue.map(|h| shift_hue(h, 24.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;

        let day_top = wash_tint(0x6ba6d6, sky_hue, 0.68, 0.11);
        let day_bot = wash_tint(0xe7eef2, hue.map(|h| shift_hue(h, -12.0)), 0.62, 0.09);
        let night_top = wash_tint(NIGHT_ZENITH, sky_hue, 0.36, 0.04);
        let night_bot = wash_tint(mix(NIGHT_HORIZON, 0x131d33, 0.6), sky_hue, 0.44, 0.06);

        let sky_top = apply_tints(mix(day_top, night_top, n), s, b, 0x767470, 0.78, 0.68);
        let sky_bot = apply_tints(mix(day_bot, night_bot, n), s, b, 0x99958e, 0.80, 0.66);

        let ridge_day = wash_tint(0x9fb8c9, sky_hue, 0.56, 0.07);
        let ridge = apply_tints(mix(ridge_day, 0x101727, n), s, b, 0x6c6c6a, 0.78, 0.68);

        let sand_hi_day = wash_tint(0xddd3bf, pot_hue, 0.28, 0.04);
        let sand_lo_day = wash_tint(0xc0b49d, pot_hue, 0.30, 0.04);
        let sand_hi = apply_tints(mix(sand_hi_day, 0x1e2433, n), s, b, 0x827e78, 0.72, 0.68);
        let sand_lo = apply_tints(mix(sand_lo_day, 0x141824, n), s, b, 0x676460, 0.72, 0.68);

        let pot_base = wash_tint(0x375f73, pot_hue, 0.64, 0.11);
        let pot = apply_tints(
            mix(pot_base, mix(pot_base, 0x0b0f19, 0.58), n),
            s,
            b,
            0x4d5054,
            0.72,
            0.62,
        );
        let pot_sh = mix(pot, 0x080a10, 0.40);
        let stripe_base = hero_tint(0xe888a8, hue, 0.19);
        let pot_stripe = apply_tints(
            mix(stripe_base, mix(stripe_base, 0x121622, 0.45), n),
            s,
            b,
            0x878482,
            0.78,
            0.55,
        );

        let moss_hi = apply_tints(mix(0x6da658, 0x1f3a29, n), s, b, 0x6a6e65, 0.82, 0.65);
        let moss_lo = apply_tints(mix(0x45753b, 0x13261b, n), s, b, 0x4d504a, 0.82, 0.68);
        let bark = apply_tints(mix(0x5b3f30, 0x201818, n), s, b, 0x4a4643, 0.70, 0.50);
        let bark_hi = apply_tints(mix(0x85604b, 0x382c2c, n), s, b, 0x66615d, 0.70, 0.48);

        // Hero foliage species: natural cherry blossom -> any OKLCH species.
        let fol_sh_base = hero_tint(0xb85277, fol_sh_hue, 0.17);
        let fol_mid_base = hero_tint(0xf092b3, hue, 0.20);
        let fol_hi_base = hero_tint(0xfcd2e2, fol_hi_hue, 0.15);

        let fol_sh = apply_tints(
            mix(fol_sh_base, mix(fol_sh_base, 0x111526, 0.58), n),
            s,
            b,
            0x5c5b59,
            0.88,
            0.64,
        );
        let fol_mid = apply_tints(
            mix(fol_mid_base, mix(fol_mid_base, 0x1e253d, 0.50), n),
            s,
            b,
            0x7c7a77,
            0.88,
            0.60,
        );
        let fol_hi = apply_tints(
            mix(fol_hi_base, mix(fol_hi_base, 0x6a7899, 0.46), n),
            s,
            b,
            0xa3a09b,
            0.84,
            0.52,
        );

        let petal = apply_tints(
            mix(fol_mid_base, 0xd8dff2, n * 0.35),
            s,
            b,
            0x8c8985,
            0.88,
            0.55,
        );
        let petal_hi = apply_tints(
            mix(fol_hi_base, 0xf2f5fc, n * 0.4),
            s,
            b,
            0xb2afa9,
            0.82,
            0.45,
        );

        let stone = apply_tints(mix(0x7c7e7c, 0x2b3140, n), s, b, 0x66686a, 0.60, 0.50);
        let stone_hi = apply_tints(mix(0xa6a8a2, 0x4b556b, n), s, b, 0x8a8c8e, 0.58, 0.46);
        let lamp = if b > 0.01 {
            mix(0xffca62, 0x8de2ff, b * 0.65)
        } else {
            0xffca62
        };
        let sunbeam = wash_tint(0xfff1c4, fol_hi_hue, 0.35, 0.06);

        Pal {
            sky_top,
            sky_bot,
            ridge,
            sand_hi,
            sand_lo,
            pot,
            pot_sh,
            pot_stripe,
            moss_hi,
            moss_lo,
            bark,
            bark_hi,
            fol_sh,
            fol_mid,
            fol_hi,
            petal,
            petal_hi,
            stone,
            stone_hi,
            lamp,
            firefly: if b > 0.01 {
                mix(0xffe178, 0x9ce8ff, b * 0.7)
            } else {
                0xffe178
            },
            sunbeam,
            frost: 0xdff2ff,
            mist: apply_tints(mix(0xdfe8ef, 0x26344d, n), s, b, 0x989690, 0.85, 0.55),
        }
    }

    fn build_tree(
        &self,
        w: f64,
        h: f64,
        tall: bool,
        ground_y: f64,
        sway: f64,
    ) -> (f64, f64, f64, Vec<(f64, f64, f64)>, Vec<Tuft>) {
        let wide_cascade = !tall && w >= 68.0;
        let pot_w = if tall {
            (w * 0.46).clamp(8.0, 22.0)
        } else if wide_cascade {
            (w * 0.16).clamp(10.0, 26.0)
        } else {
            (w * 0.34).clamp(6.0, 22.0)
        };
        let pot_h = if tall {
            (h * 0.08).clamp(2.0, 7.0)
        } else {
            (h * 0.22).clamp(1.5, 4.5)
        };
        let pot_cx = if tall {
            w * 0.52
        } else if wide_cascade {
            w * 0.29
        } else if w >= 24.0 {
            w * 0.56
        } else {
            w * 0.50
        };

        let pot_top = (ground_y - pot_h).max(2.0);
        let tree_h = (pot_top - 1.0).max(2.5);

        let mut trunk = Vec::new();
        let mut tufts = Vec::new();

        if tall {
            let steps = 18usize;
            for i in 0..=steps {
                let f = i as f64 / steps as f64;
                let curve =
                    (f * TAU * 0.85 + self.seed * 0.3).sin() * (w * 0.13) * (1.0 - f * 0.35);
                let x = pot_cx + curve + sway * f * f * 1.4;
                let y = pot_top - f * tree_h * 0.84;
                let r = lerp((w * 0.085).clamp(1.0, 3.2), 0.55, f.powf(0.75));
                trunk.push((x, y, r));
            }
            let tiers: [(f64, f64, f64, f64); 6] = [
                (0.32, -0.26, 0.26, 0.060),
                (0.45, 0.24, 0.27, 0.062),
                (0.58, -0.23, 0.25, 0.058),
                (0.71, 0.20, 0.24, 0.055),
                (0.82, -0.14, 0.22, 0.050),
                (0.90, 0.02, 0.28, 0.062),
            ];
            for (fy, ox, rxf, ryf) in tiers {
                let s_off = sway * fy * fy * 1.8;
                let cx = pot_cx + ox * w + s_off;
                let cy = pot_top - fy * tree_h;
                tufts.push(Tuft {
                    cx,
                    cy,
                    rx: (w * rxf).clamp(2.5, 13.0),
                    ry: (tree_h * ryf).clamp(1.2, 5.5),
                });
            }
        } else if wide_cascade {
            // Sweeping fukinagashi horizontal cascade stretching right over raked sand.
            let span = (w * 0.44).clamp(16.0, 96.0);
            let steps = 16usize;
            for i in 0..=steps {
                let f = i as f64 / steps as f64;
                let x = pot_cx + f.powf(0.92) * span * 0.85 + sway * f * 1.5;
                let arch = (f * std::f64::consts::PI).sin() * tree_h * 0.34;
                let y = pot_top - f * tree_h * 0.62 - arch * 0.65;
                let r = lerp((pot_w * 0.14).clamp(1.0, 2.8), 0.5, f);
                trunk.push((x, y, r));
            }
            let pads: [(f64, f64, f64, f64); 5] = [
                (0.08, 0.56, 0.18, 0.28),
                (0.30, 0.78, 0.23, 0.31),
                (0.54, 0.68, 0.22, 0.29),
                (0.76, 0.54, 0.20, 0.27),
                (0.96, 0.40, 0.16, 0.23),
            ];
            for (fx, fy, rxf, ryf) in pads {
                let cx = pot_cx + fx * span + sway * (0.4 + fx * 1.4);
                let cy = pot_top - fy * tree_h;
                tufts.push(Tuft {
                    cx,
                    cy,
                    rx: (span * rxf).clamp(3.0, 22.0),
                    ry: (tree_h * ryf).clamp(1.2, 5.2),
                });
            }
        } else {
            // Classic compact informal upright moyogi S-curve (crisp even at 15x4!).
            let steps = 10usize;
            for i in 0..=steps {
                let f = i as f64 / steps as f64;
                let s_curve = (f * std::f64::consts::PI * 1.35).sin() * (w * 0.08);
                let x = pot_cx - s_curve * 0.5 + f * w * 0.04 + sway * f * 1.1;
                let y = pot_top - f * tree_h * 0.74;
                let r = lerp((w * 0.045).clamp(0.65, 2.2), 0.45, f);
                trunk.push((x, y, r));
            }
            let base_rx = (w * 0.21).clamp(2.4, 15.0);
            let base_ry = (tree_h * 0.27).clamp(0.95, 4.2);
            tufts.push(Tuft {
                cx: pot_cx - base_rx * 0.82 + sway * 0.85,
                cy: pot_top - tree_h * 0.54,
                rx: base_rx * 0.82,
                ry: base_ry * 0.88,
            });
            tufts.push(Tuft {
                cx: pot_cx + base_rx * 0.90 + sway * 1.05,
                cy: pot_top - tree_h * 0.60,
                rx: base_rx * 0.88,
                ry: base_ry * 0.90,
            });
            tufts.push(Tuft {
                cx: pot_cx + base_rx * 0.06 + sway * 1.25,
                cy: pot_top - tree_h * 0.82,
                rx: base_rx * 1.08,
                ry: base_ry * 1.02,
            });
            if w >= 42.0 && h >= 14.0 {
                tufts.push(Tuft {
                    cx: pot_cx - base_rx * 0.42 + sway * 1.12,
                    cy: pot_top - tree_h * 0.72,
                    rx: base_rx * 0.74,
                    ry: base_ry * 0.78,
                });
                tufts.push(Tuft {
                    cx: pot_cx + base_rx * 0.55 + sway * 1.18,
                    cy: pot_top - tree_h * 0.74,
                    rx: base_rx * 0.72,
                    ry: base_ry * 0.76,
                });
            }
        }

        (pot_cx, pot_w, pot_h, trunk, tufts)
    }

    fn draw_branch(p: &mut Painter, from: (f64, f64), to: (f64, f64), r: f64, pal: &Pal) {
        let (x0, y0) = from;
        let (x1, y1) = to;
        let steps = ((x1 - x0).abs().max((y1 - y0).abs()) * 2.0).ceil().max(2.0) as usize;
        for i in 0..=steps {
            let f = i as f64 / steps as f64;
            let cx = lerp(x0, x1, f);
            let cy = lerp(y0, y1, f);
            let rad = (r * (1.0 - f * 0.55)).max(0.45);
            let xi0 = (cx - rad).floor().max(0.0) as usize;
            let xi1 = (cx + rad).ceil().min(p.w as f64) as usize;
            let yi0 = (cy - rad * 0.55).floor().max(0.0) as usize;
            let yi1 = (cy + rad * 0.55).ceil().min(p.h as f64) as usize;
            for yy in yi0..=yi1.min(p.h.saturating_sub(1)) {
                for xx in xi0..=xi1.min(p.w.saturating_sub(1)) {
                    let dx = xx as f64 - cx;
                    let dy = (yy as f64 - cy) * 1.8;
                    if dx * dx + dy * dy <= rad * rad + 0.15 {
                        let col = if dx < 0.0 && dy <= 0.1 {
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

    fn render(&self, p: &mut Painter, d: &PixelDials) {
        if p.w == 0 || p.h == 0 {
            return;
        }
        let w = p.w as f64;
        let h = p.h as f64;
        let work = work_factor(&self.ps.dials, d.level);
        let pal = self.palette(d);
        let ground_y = if d.tall {
            (h * 0.88).floor().max(4.0)
        } else {
            (h - (h * 0.16).clamp(1.0, 3.0)).floor().max(3.0)
        };
        let ground_yi = (ground_y as usize).min(p.h);

        // 1. Sky gradient
        let denom = ground_y.max(1.0);
        for y in 0..ground_yi {
            let fy = y as f64 / denom;
            let col = mix(pal.sky_top, pal.sky_bot, fy.powf(0.85));
            for x in 0..p.w {
                p.set(x as f64, y as f64, col, false);
            }
        }

        // 2. Night stars & shared Flow moon
        if d.night > 0.08 {
            draw_night_sky(
                p,
                d.columns,
                d.rows,
                d.tall,
                ground_yi,
                d.night,
                d.t,
                self.seed,
                true,
                self.k_smoke * 0.72,
            );
        }

        // 3. Soft distant temple hill silhouette
        if ground_yi >= 5 {
            for x in 0..p.w {
                let xf = x as f64;
                let hill = (noise1(xf * 0.09 + self.seed, 19.0) * 0.65
                    + (xf / w.max(1.0) * TAU + self.seed).sin() * 0.18
                    + 0.25)
                    * (h * if d.tall { 0.08 } else { 0.18 }).clamp(0.8, 7.0);
                let top = (ground_y - hill).floor().max(1.0) as usize;
                for y in top..ground_yi {
                    blend_px(p, xf, y as f64, pal.ridge, 0.55, false);
                }
            }
        }

        // 4. Slanted golden daytime sunbeams when actively working
        let beam_k =
            (1.0 - d.night * 0.85) * (1.0 - self.k_smoke * 0.75) * smoothstep(0.18, 0.95, work);
        if beam_k > 0.02 && p.h >= 6 {
            for b_idx in 0..3 {
                let fb = b_idx as f64;
                let bx0 = w * (0.16 + fb * 0.30) + (self.wind_t * 0.12 + fb).sin() * 1.8;
                let bw = (w * 0.07).clamp(1.2, 5.5);
                for y in 0..ground_yi {
                    let yf = y as f64;
                    let cx = bx0 + yf * 0.85;
                    let fade = (1.0 - yf / denom * 0.65) * beam_k * 0.18;
                    let x0 = (cx - bw).floor().max(0.0) as usize;
                    let x1 = ((cx + bw).ceil() as usize).min(p.w);
                    for x in x0..x1 {
                        let dist = ((x as f64 - cx) / bw.max(0.5)).abs();
                        if dist < 1.0 {
                            add_px(p, x as f64, yf, pal.sunbeam, fade * (1.0 - dist));
                        }
                    }
                }
            }
        }

        // 5. Tall layout drifting valley mist layers behind trunk
        if d.tall && h >= 20.0 {
            for band in 0..3 {
                let fb = band as f64;
                let by = h * (0.28 + fb * 0.22);
                let bh = (h * 0.055).clamp(1.5, 4.5);
                let y0 = (by - bh).floor().max(0.0) as usize;
                let y1 = ((by + bh).ceil() as usize).min(ground_yi);
                for y in y0..y1 {
                    let vy = 1.0 - ((y as f64 - by) / bh.max(0.5)).abs();
                    for x in 0..p.w {
                        let n = noise1(x as f64 * 0.11 + self.smoke_t * 0.4 + fb * 9.0, self.seed);
                        blend_px(p, x as f64, y as f64, pal.mist, vy * n * 0.24, false);
                    }
                }
            }
        }

        // 6. Raked zen sand courtyard floor
        for y in ground_yi..p.h {
            let yf = y as f64;
            let row_idx = y - ground_yi;
            for x in 0..p.w {
                let xf = x as f64;
                let wave = ((xf * 0.22 + self.seed).sin() * 0.5 + 0.5) * 0.4;
                let groove = if (row_idx + if x % 6 == 0 { 1 } else { 0 }) % 2 == 0 {
                    mix(pal.sand_hi, pal.sand_lo, wave * 0.5)
                } else {
                    mix(pal.sand_lo, pal.sand_hi, wave * 0.35)
                };
                p.set(xf, yf, groove, false);
            }
        }

        // Compute gentle idle breath vs active gust sway
        let sway = if self.ps.dials.at_rest() {
            (self.wind_t * 0.7).sin() * 0.22
        } else {
            self.gust * (0.8 + work * 2.2) + (self.wind_t * 1.4).sin() * (0.3 + work * 0.85)
        };
        let (pot_cx, pot_w, pot_h, trunk, tufts) = self.build_tree(w, h, d.tall, ground_y, sway);
        let pot_top = (ground_y - pot_h).max(2.0);
        let pot_l = pot_cx - pot_w * 0.5;
        let pot_r = pot_cx + pot_w * 0.5;

        // 7. Stone toro lantern beneath roots (glows warmly at night & waiting)
        let show_lantern = w >= 18.0;
        let (lan_x, lan_y) = if !d.tall && w >= 68.0 {
            ((pot_r + w * 0.14).min(w - 4.0), ground_y - 1.0)
        } else if pot_l >= 4.5 {
            (
                (pot_l - (w * 0.11).clamp(2.5, 7.0)).max(2.0),
                ground_y - 1.0,
            )
        } else {
            ((pot_r + 2.5).min(w - 2.0), ground_y - 1.0)
        };
        if show_lantern {
            let lan_h = if d.tall {
                (h * 0.08).clamp(3.0, 7.0)
            } else {
                (h * 0.28).clamp(2.0, 5.0)
            };
            let flame_y = (ground_y - lan_h * 0.62).max(1.0);
            let cap_y = (flame_y - 1.0).max(0.0);
            let glow_k = clamp01(0.18 + d.night * 0.78 + d.wait * 0.28)
                * (0.86 + 0.14 * (d.t * 0.11 + self.seed).sin());
            if d.night > 0.1 || d.wait > 0.2 {
                soft_orb(
                    p,
                    lan_x,
                    flame_y,
                    3.2 + d.night * 3.0,
                    pal.lamp,
                    glow_k * 0.34,
                    true,
                );
            }
            // Pedestal, firebox, roof cap
            p.set(lan_x - 1.0, lan_y, pal.stone, false);
            p.set(lan_x, lan_y, pal.stone_hi, true);
            p.set(lan_x + 1.0, lan_y, pal.stone, false);
            let fy_i = flame_y.ceil() as usize;
            let gy_i = (ground_y as usize).min(p.h);
            for yy in fy_i..gy_i {
                p.set(lan_x, yy as f64, pal.stone, true);
            }
            p.set(lan_x - 1.0, cap_y, pal.stone, true);
            p.set(
                lan_x,
                cap_y,
                if self.k_blue > 0.4 {
                    mix(pal.stone_hi, pal.frost, self.k_blue)
                } else {
                    pal.stone_hi
                },
                true,
            );
            p.set(lan_x + 1.0, cap_y, pal.stone, true);
            let flame_col = mix(0xb88038, pal.lamp, glow_k);
            if d.night > 0.15 || d.wait > 0.1 || work > 0.05 {
                p.lamp(lan_x, flame_y, flame_col);
            } else {
                p.lamp(lan_x, flame_y, mix(0xd99e46, pal.lamp, 0.55));
            }
        }

        // 8. Sculpted twisted bark trunk + supporting sub-branches
        for (idx, seg) in trunk.iter().enumerate() {
            if idx + 1 < trunk.len() {
                let next = trunk[idx + 1];
                Self::draw_branch(p, (seg.0, seg.1), (next.0, next.1), seg.2, &pal);
            }
        }
        // Connect each tuft to the nearest upper trunk node
        for tuft in &tufts {
            if let Some(best) = trunk.iter().min_by(|a, b| {
                let da = (a.0 - tuft.cx).powi(2) + ((a.1 - tuft.cy) * 2.0).powi(2);
                let db = (b.0 - tuft.cx).powi(2) + ((b.1 - tuft.cy) * 2.0).powi(2);
                da.total_cmp(&db)
            }) {
                Self::draw_branch(
                    p,
                    (best.0, best.1),
                    (tuft.cx, tuft.cy + tuft.ry * 0.25),
                    (best.2 * 0.72).max(0.45),
                    &pal,
                );
            }
        }
        // Surface roots gripping the moss mound
        if pot_w >= 8.0 {
            p.set(pot_cx - 1.5, pot_top, pal.bark, true);
            p.set(pot_cx + 1.5, pot_top, pal.bark, true);
        }

        // 9. Moss mound & glazed ceramic pot with matching accent stripe
        let moss_rx = (pot_w * 0.44).max(2.0);
        let mx0 = (pot_cx - moss_rx).floor().max(0.0) as usize;
        let mx1 = ((pot_cx + moss_rx).ceil() as usize).min(p.w);
        for x in mx0..mx1 {
            let u = ((x as f64 + 0.5 - pot_cx) / moss_rx).abs();
            if u <= 1.0 {
                let lift = (1.0 - u * u) * if d.tall { 1.3 } else { 0.85 };
                let my = (pot_top - lift).floor().max(0.0);
                let mc = if u < 0.55 { pal.moss_hi } else { pal.moss_lo };
                p.set(x as f64, my, mc, true);
                if self.k_blue > 0.25 && hash1(x as f64 * 17.0 + self.seed) < self.k_blue * 0.7 {
                    blend_px(p, x as f64, my, pal.frost, self.k_blue * 0.75, false);
                }
            }
        }
        let pl_i = pot_l.floor().max(0.0) as usize;
        let pr_i = (pot_r.ceil() as usize).min(p.w);
        let pt_i = pot_top.floor().max(0.0) as usize;
        let pb_i = (ground_y.ceil() as usize).min(p.h);
        let stripe_y = pt_i + pb_i.saturating_sub(pt_i) / 2;
        for y in pt_i..pb_i {
            let taper = if y + 1 == pb_i && pot_w >= 8.0 { 1 } else { 0 };
            for x in (pl_i + taper)..pr_i.saturating_sub(taper) {
                let is_right = x + 1 + taper >= pr_i || (x as f64) > pot_cx + pot_w * 0.22;
                let mut col = if y == stripe_y {
                    if is_right {
                        mix(pal.pot_stripe, pal.pot_sh, 0.35)
                    } else {
                        pal.pot_stripe
                    }
                } else if y == pt_i {
                    mix(pal.pot, 0xffffff, 0.14)
                } else if is_right {
                    pal.pot_sh
                } else {
                    pal.pot
                };
                if y == pt_i && self.k_blue > 0.3 {
                    col = mix(col, pal.frost, self.k_blue * 0.55);
                }
                p.set(x as f64, y as f64, col, true);
            }
        }
        // Rim shadow under pot
        for x in pl_i..pr_i {
            blend_px(p, x as f64, ground_y, 0x0a0d14, 0.32, false);
        }

        // 10. Multi-tuft shaded blossom foliage pads
        let bloom_k = self.bloom;
        for (ti, tuft) in tufts.iter().enumerate() {
            let rx = tuft.rx * (1.0 + bloom_k * 0.10);
            let ry = tuft.ry * (1.0 + bloom_k * 0.08);
            let x0 = (tuft.cx - rx - 1.0).floor().max(0.0) as usize;
            let x1 = ((tuft.cx + rx + 1.0).ceil() as usize).min(p.w);
            let y0 = (tuft.cy - ry - 1.0).floor().max(0.0) as usize;
            let y1 = ((tuft.cy + ry + 1.0).ceil() as usize).min(p.h);
            for y in y0..y1 {
                let ny = (y as f64 + 0.5 - tuft.cy) / ry.max(0.45);
                for x in x0..x1 {
                    let nx = (x as f64 + 0.5 - tuft.cx) / rx.max(0.45);
                    let lobe = 0.14 * (nx * 4.5 + ti as f64 * 2.1 + self.seed).sin();
                    let d2 = nx * nx + (ny - lobe * 0.35).powi(2);
                    if d2 <= 1.0 {
                        let tex = hash1(x as f64 * 23.0 + y as f64 * 41.0 + ti as f64 * 7.0);
                        let shade = ny * 0.65 + nx * 0.20 + (tex - 0.5) * 0.42;
                        let mut col = if shade < -0.22 - (1.0 - bloom_k) * 0.16 {
                            pal.fol_hi
                        } else if shade < 0.28 {
                            pal.fol_mid
                        } else {
                            pal.fol_sh
                        };
                        // Open blossom highlights pop as activity grows
                        if bloom_k > 0.15 && tex > 0.80 - bloom_k * 0.26 && ny < 0.35 {
                            col = mix(col, pal.petal_hi, bloom_k * 0.72);
                        }
                        // Crisp snow/frost blanket on top rim in Blue tint
                        if self.k_blue > 0.12 && ny < -0.18 + self.k_blue * 0.22 {
                            col = mix(col, pal.frost, clamp01(self.k_blue * (0.55 - ny * 0.5)));
                        }
                        // Subtle night moonlit crown rim
                        if d.night > 0.25 && ny < -0.45 && nx > -0.2 {
                            col = mix(col, 0xe8eefc, d.night * 0.26);
                        }
                        p.set(x as f64, y as f64, col, true);
                    }
                }
            }
        }

        // Subtle calm dewdrop glint on idle canopy
        if let Some(first_tuft) = tufts.first() {
            let dew_pulse = 0.5 + 0.5 * (d.t * 0.08 + self.seed).sin();
            if dew_pulse > 0.45 && work < 0.45 {
                let dx = first_tuft.cx - first_tuft.rx * 0.35;
                let dy = (first_tuft.cy + first_tuft.ry * 0.95) * 2.0;
                p.dot(
                    dx,
                    dy,
                    mix(pal.sky_bot, 0xf2fbff, dew_pulse * (1.0 - d.night * 0.3)),
                );
            }
        }

        // 11. Companion perched songbirds (Crew)
        for m in &self.crew.mates {
            if tufts.is_empty() {
                break;
            }
            let tuft = tufts[m.slot % tufts.len()];
            let side = if m.slot % 2 == 0 { -0.45 } else { 0.42 };
            let perch_x = tuft.cx + tuft.rx * side;
            let perch_y = (tuft.cy - tuft.ry * 0.85).max(1.0);
            let (bx, by) = if finished(Some(m)) {
                let rise = (1.0 - m.here) * (h * 0.65).max(4.0);
                (
                    perch_x + (1.0 - m.here) * 5.0 * side.signum(),
                    perch_y - rise,
                )
            } else {
                let entry_x = if side < 0.0 { -2.0 } else { w + 2.0 };
                let entry_y = (perch_y - 3.0).max(0.0);
                (
                    lerp(entry_x, perch_x, m.here),
                    lerp(entry_y, perch_y, m.here),
                )
            };
            if bx < 0.0 || bx >= w || by < 0.0 || by >= h {
                continue;
            }
            let bc = companion_color(m.slot, m.seed);
            let bc = mix(bc, mix(bc, 0x10141f, 0.35), d.night);
            let hop = if !resting(Some(m))
                && !self.ps.dials.at_rest()
                && (d.t * 0.25 + m.seed * TAU).sin() > 0.65
            {
                -0.6
            } else {
                0.0
            };
            p.set(bx, by + hop, bc, true);
            if w >= 28.0 {
                p.set(bx - side.signum(), by + hop, mix(bc, 0x0a0d12, 0.25), true);
            }
            // Active wing flutter braille pip
            if (!resting(Some(m)) && !self.ps.dials.at_rest()) || finished(Some(m)) {
                let flap = if (d.t * 0.45 + m.seed * 9.0).sin() > 0.0 {
                    -1.0
                } else {
                    0.0
                };
                p.dot(bx, (by + hop) * 2.0 + flap - 1.0, mix(bc, 0xffffff, 0.45));
            }
            if m.waiting && beckon(m, d.t) {
                p.lamp(bx, (by - 1.0).max(0.0), 0xffe066);
            }
            if failed(Some(m)) {
                let lift = (1.0 - m.here) * 4.0;
                p.dot(bx, by * 2.0 - 2.0 - lift, 0x808387);
                p.dot(bx + 1.0, by * 2.0 - 3.0 - lift, 0x5c5f63);
            }
        }

        // 12. Swirling braille petal ribbons (or winter frost snow in Blue, dry leaves in Smoke)
        for pt in &self.petals {
            let px = pt.x * p.dw as f64;
            let py = pt.y * p.dh as f64;
            let col = if self.k_blue > 0.55 {
                pal.frost
            } else if pt.bright {
                pal.petal_hi
            } else {
                pal.petal
            };
            p.dot(px, py, col);
        }

        // 13. Drifting golden night fireflies
        if d.night > 0.22 && self.k_smoke < 0.7 {
            let count = ((d.columns * d.rows) / 28).clamp(2, 16);
            for i in 0..count {
                let fi = i as f64;
                let fx = (hash1(fi * 43.1 + self.seed) * p.dw as f64
                    + (d.t * (0.025 + hash1(fi * 19.0) * 0.02) + fi * 2.3).sin() * 5.0)
                    .rem_euclid(p.dw.max(1) as f64);
                let fy = (hash1(fi * 71.7 + self.seed) * (ground_y * 1.9).max(2.0)
                    + (d.t * 0.03 + fi * 4.1).cos() * 2.5)
                    .clamp(1.0, (p.dh as f64 - 1.0).max(1.0));
                let blink = 0.5 + 0.5 * (d.t * (0.07 + (i % 3) as f64 * 0.025) + fi * 3.7).sin();
                if blink > 0.45 {
                    let vis = (blink - 0.45) / 0.55 * d.night * (1.0 - self.k_smoke * 0.7);
                    let col = mix(pal.sky_bot, pal.firefly, clamp01(vis * 1.25));
                    p.dot(fx, fy, col);
                }
            }
        }

        // 14. Drifting incense smoke wisps under Smoke tint
        if self.k_smoke > 0.05 {
            let band_top = (ground_y * 0.35).floor() as usize;
            for y in band_top..p.h {
                let fy = clamp01((y as f64 - band_top as f64) / (h - band_top as f64).max(1.0));
                for x in 0..p.w {
                    let n = noise1(
                        x as f64 * 0.13 + self.smoke_t + y as f64 * 0.45,
                        self.seed + 51.0,
                    );
                    blend_px(
                        p,
                        x as f64,
                        y as f64,
                        pal.mist,
                        self.k_smoke * n * (0.20 + fy * 0.28),
                        false,
                    );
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
        let work = work_factor(&self.ps.dials, d.level);
        self.crew
            .update(&self.ps.dials.agents, self.ps.dials.coverage_boost);
        self.k_smoke = ease_tint(self.k_smoke, d.tint == Tint::Smoke);
        self.k_blue = ease_tint(self.k_blue, d.tint == Tint::Blue);

        let rest = self.ps.dials.at_rest();
        self.wind_t += if rest { 0.032 } else { 0.055 + work * 0.14 };
        let gust_goal = if rest {
            0.0
        } else {
            work * (0.55 + 0.45 * (self.wind_t * 0.45 + self.seed).sin())
        };
        self.gust = approach(self.gust, gust_goal, 0.06);
        self.bloom = approach(
            self.bloom,
            if rest { 0.0 } else { 0.25 + work * 0.75 },
            0.05,
        );
        self.smoke_t += if rest { 0.012 } else { 0.028 + work * 0.04 };

        // Spawn curving petal ribbons when active (or shedding grey leaves / frost flakes on tint)
        let active_spawn = if rest { 0.0 } else { 0.12 + work * 0.95 };
        let tint_spawn = if rest {
            (self.k_smoke * 0.08 + self.k_blue * 0.14).min(0.18)
        } else {
            0.0
        };
        let spawn_rate = active_spawn + tint_spawn;
        let cap = (10.0 + work * 46.0) as usize;
        let attempts = if work > 0.7 { 3 } else { 1 };
        for _ in 0..attempts {
            if self.petals.len() < cap && self.rng.f() < spawn_rate * 0.65 {
                let from_snow = self.k_blue > 0.55 && self.rng.f() < 0.65;
                let sx = if from_snow {
                    self.rng.f()
                } else {
                    (0.18 + self.rng.f() * 0.55).clamp(0.05, 0.92)
                };
                let sy = if from_snow {
                    0.02
                } else {
                    0.12 + self.rng.f() * 0.48
                };
                self.petals.push(Petal {
                    x: sx,
                    y: sy,
                    vx: if from_snow {
                        0.002 + work * 0.009
                    } else {
                        0.005 + work * 0.022 + self.rng.f() * 0.008
                    },
                    vy: 0.004 + self.rng.f() * 0.007 + self.k_smoke * 0.004,
                    phase: self.rng.f() * TAU,
                    bright: self.rng.f() > 0.45,
                    life: 1.0,
                });
            }
        }

        let sway_rate = 0.08 + work * 0.12;
        for pt in &mut self.petals {
            pt.phase += sway_rate;
            let ribbon = pt.phase.sin() * (0.002 + work * 0.006);
            pt.x += pt.vx;
            pt.y += pt.vy + ribbon;
            pt.life -= if rest { 0.04 } else { 0.009 + work * 0.004 };
            if pt.x > 1.03 && !rest && work > 0.5 {
                pt.x -= 1.06;
                pt.life -= 0.22;
            }
        }
        self.petals
            .retain(|pt| pt.life > 0.0 && pt.x >= -0.05 && pt.x <= 1.05 && pt.y <= 0.96);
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
