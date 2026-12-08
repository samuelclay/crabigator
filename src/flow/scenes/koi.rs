//! Koi: minimalist overhead sumi-e Japanese garden lotus pond. Serene dark
//! jade water with notched lily pads, a lotus bud that blooms open as work
//! builds, silky multi-segment sine-wave undulating koi, concentric braille
//! ripple rings, darting gold minnows, and moonlit floating paper water
//! lanterns at night.

use std::f64::consts::{PI, TAU};

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, resting, Crew};
use crate::flow::night::{moon_cover, MOON, STAR, STAR_DIM};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, clamp01, hash1, mix, noise1};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, apply_tints, blend_px, companion_color, custom_def, dot_line, dot_ring, ease_tint,
    hero_tint, lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("koi", 162.0, |seed| Box::new(Koi::new(seed)));

#[derive(Clone, Debug)]
struct Ripple {
    x: f64,
    y: f64,
    r: f64,
    max_r: f64,
    speed: f64,
    bright: bool,
}

#[derive(Clone, Copy)]
struct PadSpec {
    nx: f64,
    ny: f64,
    r: f64,
    notch_ang: f64,
    has_lotus: bool,
}

#[derive(Debug)]
struct Koi {
    ps: PixelScene,
    seed: f64,
    rng: Rng,
    crew: Crew,
    path_t: f64,
    tail_t: f64,
    caustic_t: f64,
    swim_k: f64,
    bloom: f64,
    k_smoke: f64,
    k_blue: f64,
    ripples: Vec<Ripple>,
    ripple_cd: f64,
}

struct Pal {
    water_deep: u32,
    water_mid: u32,
    caustic: u32,
    shadow: u32,
    stone: u32,
    stone_hi: u32,
    pad: u32,
    pad_hi: u32,
    pad_vein: u32,
    bamboo: u32,
    koi_body: u32,
    koi_patch: u32,
    koi_fin: u32,
    lotus_out: u32,
    lotus_in: u32,
    stamen: u32,
    minnow: u32,
    ripple: u32,
    ripple_hi: u32,
    lantern: u32,
    frost: u32,
}

#[derive(Clone, Copy)]
struct KoiDraw {
    head_x: f64,
    head_y: f64,
    heading: f64,
    tail_phase: f64,
    tail_amp: f64,
    scale: f64,
    body_col: u32,
    patch_col: u32,
    fin_col: u32,
    shadow_col: u32,
    patch_seed: f64,
}

impl Koi {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 73.0 + 5.0),
            crew: Crew::new(4, 30.0, 40.0),
            path_t: seed * 1.2,
            tail_t: seed * 2.7,
            caustic_t: seed * 0.9,
            swim_k: 0.0,
            bloom: 0.0,
            k_smoke: 0.0,
            k_blue: 0.0,
            ripples: Vec::new(),
            ripple_cd: 12.0,
        }
    }

    fn palette(&self, d: &PixelDials) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let water_hue = hue.map(|h| shift_hue(h, -24.0));
        let pad_hue = hue.map(|h| shift_hue(h, 30.0));
        let lotus_hue = hue.map(|h| shift_hue(h, -10.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;

        let day_deep = wash_tint(0x0b352f, water_hue, 0.74, 0.10);
        let day_mid = wash_tint(0x175a4f, water_hue, 0.74, 0.11);
        let day_caust = wash_tint(0x328a79, water_hue, 0.68, 0.11);

        let night_deep = wash_tint(0x04070e, water_hue, 0.44, 0.05);
        let night_mid = wash_tint(0x091424, water_hue, 0.50, 0.06);
        let night_caust = wash_tint(0x162b46, water_hue, 0.52, 0.07);

        let water_deep = apply_tints(mix(day_deep, night_deep, n), s, b, 0x353b40, 0.82, 0.72);
        let water_mid = apply_tints(mix(day_mid, night_mid, n), s, b, 0x4b5258, 0.82, 0.72);
        let caustic = apply_tints(mix(day_caust, night_caust, n), s, b, 0x626a70, 0.82, 0.68);
        let shadow = mix(water_deep, 0x020408, 0.65);

        let stone = apply_tints(mix(0x4b5250, 0x171d26, n), s, b, 0x4f5255, 0.65, 0.58);
        let stone_hi = apply_tints(mix(0x707974, 0x2a3545, n), s, b, 0x6c7074, 0.65, 0.54);

        let pad_day = wash_tint(0x2d7040, pad_hue, 0.44, 0.09);
        let pad_hi_day = wash_tint(0x4fa060, pad_hue, 0.42, 0.09);
        let pad = apply_tints(mix(pad_day, 0x102820, n), s, b, 0x49514b, 0.80, 0.68);
        let pad_hi = apply_tints(mix(pad_hi_day, 0x1d4034, n), s, b, 0x5d665f, 0.80, 0.64);
        let pad_vein = mix(pad, 0x050e0a, 0.42);
        let bamboo = apply_tints(mix(0x3b7a44, 0x13281d, n), s, b, 0x4d544f, 0.78, 0.65);

        // Classic Kohaku pearl-white + vivid vermilion-orange calico natural koi.
        let koi_body = apply_tints(
            mix(0xf7f4ec, 0xe8f0fa, n * 0.45),
            s,
            b,
            0xa8abae,
            0.65,
            0.42,
        );
        let patch_nat = 0xeb542f;
        let koi_patch = apply_tints(hero_tint(patch_nat, hue, 0.21), s, b, 0x7b7e82, 0.84, 0.62);
        let koi_fin = mix(koi_body, koi_patch, 0.36);

        // Blooming lotus petals mirror session accent hue.
        let lotus_out = apply_tints(
            hero_tint(mix(0xf28db0, 0xd9a0c2, n * 0.25), lotus_hue, 0.19),
            s,
            b,
            0x8a8c90,
            0.84,
            0.58,
        );
        let lotus_in = apply_tints(
            hero_tint(0xffe0ec, lotus_hue, 0.11),
            s,
            b,
            0xb2b4b8,
            0.78,
            0.48,
        );
        let stamen = if b > 0.01 {
            mix(0xf8d24c, 0x9ce8ff, b * 0.65)
        } else {
            0xf8d24c
        };

        let ripple = apply_tints(
            mix(mix(caustic, 0xdff6ef, 0.38), 0x4b6a94, n),
            s,
            b,
            0x787f85,
            0.70,
            0.52,
        );
        let ripple_hi = apply_tints(mix(0xe6faf5, 0xc7dcf7, n), s, b, 0x9ba2a8, 0.62, 0.42);
        let lantern = if b > 0.01 {
            mix(0xffcd62, 0x98e4ff, b * 0.60)
        } else {
            0xffcd62
        };

        Pal {
            water_deep,
            water_mid,
            caustic,
            shadow,
            stone,
            stone_hi,
            pad,
            pad_hi,
            pad_vein,
            bamboo,
            koi_body,
            koi_patch,
            koi_fin,
            lotus_out,
            lotus_in,
            stamen,
            minnow: apply_tints(mix(0xf4c852, 0x9ed2ff, n * 0.3), s, b, 0x868a8e, 0.78, 0.55),
            ripple,
            ripple_hi,
            lantern,
            frost: 0xdaf1ff,
        }
    }

    fn pads(w: f64, tall: bool) -> Vec<PadSpec> {
        if tall {
            vec![
                PadSpec {
                    nx: 0.24,
                    ny: 0.22,
                    r: 0.18,
                    notch_ang: 0.6,
                    has_lotus: true,
                },
                PadSpec {
                    nx: 0.78,
                    ny: 0.44,
                    r: 0.15,
                    notch_ang: 2.6,
                    has_lotus: false,
                },
                PadSpec {
                    nx: 0.26,
                    ny: 0.69,
                    r: 0.16,
                    notch_ang: -0.5,
                    has_lotus: false,
                },
                PadSpec {
                    nx: 0.74,
                    ny: 0.86,
                    r: 0.13,
                    notch_ang: -2.4,
                    has_lotus: false,
                },
            ]
        } else if w < 36.0 {
            vec![
                PadSpec {
                    nx: 0.21,
                    ny: 0.34,
                    r: 0.11,
                    notch_ang: 0.45,
                    has_lotus: true,
                },
                PadSpec {
                    nx: 0.84,
                    ny: 0.76,
                    r: 0.09,
                    notch_ang: -2.5,
                    has_lotus: false,
                },
            ]
        } else {
            vec![
                PadSpec {
                    nx: 0.18,
                    ny: 0.32,
                    r: 0.105,
                    notch_ang: 0.45,
                    has_lotus: true,
                },
                PadSpec {
                    nx: 0.82,
                    ny: 0.26,
                    r: 0.085,
                    notch_ang: 2.55,
                    has_lotus: false,
                },
                PadSpec {
                    nx: 0.78,
                    ny: 0.78,
                    r: 0.095,
                    notch_ang: -2.4,
                    has_lotus: false,
                },
            ]
        }
    }

    fn hero_pose(&self, w: f64, h: f64, tall: bool) -> (f64, f64, f64) {
        // Parked poised beside primary lily pad when idle; graceful figure-eight when active
        let (rest_x, rest_y, rest_ang) = if tall {
            (w * 0.56, h * 0.34, -0.45)
        } else {
            (w * 0.54, h * 0.56, -0.18)
        };
        let t = self.path_t;
        let (ax, ay) = if tall {
            (w * 0.26, h * 0.30)
        } else {
            (w * 0.31, h * 0.27)
        };
        let sx = w * 0.50 + t.sin() * ax;
        let sy = h * 0.52 + (t * 2.0 + 0.4).sin() * ay * 0.82;
        // Tangent heading in visually square units (dy * 2.0)
        let dx = t.cos() * ax;
        let dy = (t * 2.0 + 0.4).cos() * 2.0 * ay * 0.82 * 2.0;
        let swim_ang = dy.atan2(dx);

        let k = self.swim_k;
        let hx = lerp(rest_x, sx, k);
        let hy = lerp(rest_y, sy, k);
        // Shortest angular interpolation
        let mut da = (swim_ang - rest_ang).rem_euclid(TAU);
        if da > PI {
            da -= TAU;
        }
        (hx, hy, rest_ang + da * k)
    }

    /// Render a sinuous multi-segment koi in aspect-corrected pond space.
    fn draw_koi(p: &mut Painter, k: KoiDraw) {
        let segs = 6usize;
        let seg_len = (1.15 * k.scale).clamp(0.55, 2.2);
        let fx = k.heading.cos();
        let fy = k.heading.sin();
        let nx = -fy;
        let ny = fx;

        let mut pts = [(0.0, 0.0); 7];
        for (s, slot) in pts.iter_mut().enumerate() {
            let sf = s as f64 / segs as f64;
            let wave =
                (k.tail_phase - s as f64 * 0.88).sin() * k.tail_amp * sf.powf(1.35) * k.scale;
            let sx = k.head_x - fx * (s as f64 * seg_len) + nx * wave;
            let sy = k.head_y + (-fy * (s as f64 * seg_len) + ny * wave) * 0.5;
            *slot = (sx, sy);
        }

        // 1. Soft underwater drop shadow shifted slightly down-right
        for &(sx, sy) in pts.iter().take(segs) {
            blend_px(p, sx + 0.8, sy + 0.55, k.shadow_col, 0.48, false);
        }

        // 2. Delicate pectoral fins fanning from shoulder segment 1 on medium+ frames
        if k.scale >= 0.85 {
            let (shx, shy) = pts[1];
            let fin_span = 1.65 * k.scale;
            let fin_sweep = 0.55 * k.scale;
            let flx = shx + nx * fin_span - fx * fin_sweep;
            let fly = shy * 2.0 + ny * fin_span - fy * fin_sweep;
            let frx = shx - nx * fin_span - fx * fin_sweep;
            let fry = shy * 2.0 - ny * fin_span - fy * fin_sweep;
            p.dot(flx, fly, k.fin_col);
            p.dot(frx, fry, k.fin_col);
        }

        // 3. Draw body segments tail -> head so plump head caps cleanly on top
        for s in (0..=segs).rev() {
            let (sx, sy) = pts[s];
            let is_patch = s == 1
                || (s == 3 && hash1(k.patch_seed * 17.0) > 0.25)
                || (s == 0 && hash1(k.patch_seed * 41.0) > 0.55);
            let col = if s == segs {
                k.fin_col
            } else if is_patch {
                k.patch_col
            } else {
                k.body_col
            };
            if s <= 2 && k.scale >= 0.95 {
                let rad = if s == 1 {
                    0.85 * k.scale
                } else {
                    0.65 * k.scale
                };
                p.set(sx, sy, col, true);
                p.set(sx + nx * rad * 0.75, sy + ny * rad * 0.38, col, true);
                p.set(sx - nx * rad * 0.75, sy - ny * rad * 0.38, col, true);
            } else if s < segs {
                p.set(sx, sy, col, true);
            } else {
                // Silky forked braille tail trailing segment
                let (px, py) = pts[segs - 1];
                dot_line(p, px, py * 2.0, sx, sy * 2.0, k.fin_col);
                let fork = (0.85 * k.scale).clamp(0.5, 1.8);
                p.dot(
                    sx - fx * 0.8 + nx * fork,
                    sy * 2.0 - fy * 0.8 + ny * fork,
                    k.fin_col,
                );
                p.dot(
                    sx - fx * 0.8 - nx * fork,
                    sy * 2.0 - fy * 0.8 - ny * fork,
                    k.fin_col,
                );
            }
        }
    }

    fn draw_pad(
        p: &mut Painter,
        center: (f64, f64),
        rx: f64,
        notch_ang: f64,
        has_lotus: bool,
        bloom: f64,
        pal: &Pal,
    ) {
        let (cx, cy) = center;
        let ry = (rx * 0.50).max(0.75);
        let x0 = (cx - rx - 1.0).floor().max(0.0) as usize;
        let x1 = ((cx + rx + 1.5).ceil() as usize).min(p.w);
        let y0 = (cy - ry - 1.0).floor().max(0.0) as usize;
        let y1 = ((cy + ry + 1.5).ceil() as usize).min(p.h);
        for y in y0..y1 {
            let dy = (y as f64 + 0.5 - cy) / ry;
            for x in x0..x1 {
                let dx = (x as f64 + 0.5 - cx) / rx.max(0.5);
                let dist = (dx * dx + dy * dy).sqrt();
                let ang = dy.atan2(dx);
                let mut diff = (ang - notch_ang).rem_euclid(TAU);
                if diff > PI {
                    diff -= TAU;
                }
                if diff.abs() < 0.34 && dist > 0.22 {
                    continue;
                }
                if dist <= 1.0 {
                    let vein = (ang * 6.0).cos().abs() > 0.92 && dist > 0.25 && dist < 0.85;
                    let col = if vein && rx >= 3.0 {
                        pal.pad_vein
                    } else if dx < -0.15 && dy < 0.15 || dist > 0.82 {
                        pal.pad_hi
                    } else {
                        pal.pad
                    };
                    p.set(x as f64, y as f64, col, true);
                } else if dist <= 1.18 && dx > 0.0 && dy > 0.0 {
                    blend_px(p, x as f64, y as f64, pal.shadow, 0.42, false);
                }
            }
        }

        // Lotus flower: tight closed bud at idle -> lush wide bloom at peak!
        if has_lotus {
            let lx = cx - rx * 0.10;
            let ly = cy - ry * 0.05;
            if bloom > 0.18 && rx >= 2.2 {
                let pr = (rx * (0.28 + bloom * 0.38)).clamp(0.9, 3.6);
                let petals = if pr >= 2.0 { 6 } else { 4 };
                for k in 0..petals {
                    let a = k as f64 * (TAU / petals as f64) + 0.3;
                    p.set(
                        lx + a.cos() * pr,
                        ly + a.sin() * pr * 0.52,
                        pal.lotus_out,
                        true,
                    );
                    if bloom > 0.58 && pr >= 1.8 {
                        p.set(
                            lx + (a + 0.5).cos() * pr * 0.62,
                            ly + (a + 0.5).sin() * pr * 0.32,
                            pal.lotus_in,
                            true,
                        );
                    }
                }
                p.set(lx, ly, pal.stamen, true);
            } else {
                // Tight closed bud at rest
                p.set(
                    lx,
                    ly,
                    mix(pal.lotus_out, pal.lotus_in, 0.35 + bloom * 0.4),
                    true,
                );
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
        let cx = w * 0.5;
        let cy = h * 0.5;

        // 1. Dark jade glass pond (day) <-> ink-black mirror pond (night) + caustic sheen
        for y in 0..p.h {
            let yf = y as f64;
            let dy = (yf + 0.5 - cy) / (h * 0.55).max(1.0);
            for x in 0..p.w {
                let xf = x as f64;
                let dx = (xf + 0.5 - cx) / (w * 0.55).max(1.0);
                let radial = clamp01((dx * dx + dy * dy).sqrt());
                let mut col = mix(pal.water_mid, pal.water_deep, radial.powf(0.9));
                // Slow organic caustic wave ribbons
                let c1 = (xf * 0.19 + yf * 0.38 + self.caustic_t).sin();
                let c2 = (xf * 0.13 - yf * 0.46 + self.caustic_t * 0.72 + self.seed).cos();
                let sheen = clamp01(c1 * c2 * (0.55 + work * 0.45));
                if sheen > 0.18 {
                    let k = (sheen - 0.18) * (0.28 + work * 0.22) * (1.0 - d.night * 0.55);
                    col = mix(col, pal.caustic, k);
                }
                // Crisp frost-rimmed pond edge under Blue tint
                if self.k_blue > 0.18 && radial > 0.76 {
                    let edge_n = noise1(xf * 0.28 + yf * 0.52, self.seed + 19.0);
                    if radial + edge_n * 0.22 > 0.96 {
                        col = mix(col, pal.frost, clamp01(self.k_blue * (radial - 0.70) * 2.2));
                    }
                }
                p.set(xf, yf, col, false);
            }
        }

        // 2. Night mirror reflections: pale moon disk + twinkling stars on black water
        if d.night > 0.12 && self.k_smoke < 0.75 {
            let vis = d.night * (1.0 - self.k_smoke * 0.75);
            let n_stars = ((d.columns * d.rows) / 14).clamp(3, 32);
            for i in 0..n_stars {
                let fi = i as f64;
                let sx = hash1(fi * 33.7 + self.seed * 3.1) * p.dw as f64;
                let sy = hash1(fi * 67.1 + self.seed * 6.3) * p.dh as f64;
                let tw = 0.45 + 0.55 * (d.t * 0.05 + fi * 2.8).sin();
                let sc = if i % 4 == 0 && tw > 0.7 {
                    STAR
                } else {
                    STAR_DIM
                };
                p.dot(sx, sy, mix(pal.water_deep, sc, vis * tw * 0.75));
            }
            if w >= 20.0 && h >= 6.0 {
                let mx = w * if d.tall { 0.72 } else { 0.74 };
                let my = h * if d.tall { 0.16 } else { 0.28 };
                let mr = if d.tall {
                    2.8
                } else {
                    (w.min(h * 2.0) * 0.11).clamp(1.2, 2.8)
                };
                let x0 = (mx - mr - 1.5).floor().max(0.0) as usize;
                let x1 = ((mx + mr + 1.5).ceil() as usize).min(p.w);
                let y0 = (my - mr - 1.0).floor().max(0.0) as usize;
                let y1 = ((my + mr + 1.0).ceil() as usize).min(p.h);
                for y in y0..y1 {
                    let wob = (y as f64 * 1.9 + self.caustic_t * 2.2).sin() * (0.15 + work * 0.65);
                    for x in x0..x1 {
                        let cov = moon_cover(x as f64 + wob, y as f64, mx, my, mr);
                        if cov > 0.0 {
                            blend_px(p, x as f64, y as f64, MOON, cov * vis * 0.46, false);
                        }
                    }
                }
            }
        }

        // 3. Courtyard stone basin border (tall) or corner mossy stones (wide band)
        if d.tall && w >= 12.0 {
            for y in 0..p.h {
                let c = if y % 4 == 0 { pal.stone_hi } else { pal.stone };
                p.set(0.0, y as f64, c, false);
                p.set(w - 1.0, y as f64, c, false);
            }
            for x in 0..p.w {
                let c = if x % 5 == 0 { pal.stone_hi } else { pal.stone };
                p.set(x as f64, 0.0, c, false);
                p.set(x as f64, h - 1.0, c, false);
            }
        } else if w >= 48.0 && h >= 12.0 {
            for &(sx, sy, sr) in &[
                (1.5, 1.0, 2.5),
                (w - 2.5, h - 1.5, 2.8),
                (1.0, h - 1.5, 2.0),
            ] {
                let x0 = (sx - sr).floor().max(0.0) as usize;
                let x1 = ((sx + sr).ceil() as usize).min(p.w);
                let y0 = (sy - sr * 0.5).floor().max(0.0) as usize;
                let y1 = ((sy + sr * 0.5).ceil() as usize).min(p.h);
                for y in y0..y1 {
                    for x in x0..x1 {
                        let d2 =
                            ((x as f64 - sx) / sr).powi(2) + ((y as f64 - sy) / (sr * 0.5)).powi(2);
                        if d2 <= 1.0 {
                            p.set(
                                x as f64,
                                y as f64,
                                if y as f64 <= sy {
                                    pal.stone_hi
                                } else {
                                    pal.stone
                                },
                                false,
                            );
                        }
                    }
                }
            }
        }

        // 4. Expanding fading concentric braille ripple rings
        for rp in &self.ripples {
            let rx = rp.x * p.dw as f64;
            let ry = rp.y * p.dh as f64;
            let fade = clamp01(1.0 - rp.r / rp.max_r.max(0.5));
            let base = if rp.bright { pal.ripple_hi } else { pal.ripple };
            let col = mix(pal.water_mid, base, fade * (0.78 + d.night * 0.16));
            dot_ring(p, rx, ry, rp.r, col);
            if rp.bright && rp.r > 2.2 {
                dot_ring(
                    p,
                    rx,
                    ry,
                    rp.r * 0.6,
                    mix(pal.water_mid, pal.ripple, fade * 0.6),
                );
            }
        }

        // 5. Tiny darting gold minnows when actively working
        if work > 0.18 && w >= 24.0 {
            let n_min = (2.0 + work * 4.0) as usize;
            let dw_f = p.dw.max(1) as f64;
            let dh_f = p.dh.max(1) as f64;
            for i in 0..n_min {
                let fi = i as f64;
                let spd = 0.08 + hash1(fi * 17.0 + self.seed) * 0.12;
                let ang = self.path_t * (1.2 + (i % 2) as f64 * 0.5) + fi * 1.9;
                let mx = (w * (0.28 + hash1(fi * 43.0) * 0.48) + ang.cos() * (w * 0.18))
                    .rem_euclid(dw_f);
                let my = (dh_f * (0.25 + hash1(fi * 71.0) * 0.52)
                    + (ang * 1.6 + spd).sin() * (dh_f * 0.18))
                    .clamp(1.0, (dh_f - 1.0).max(1.0));
                let dx = -ang.sin().signum();
                p.dot(mx, my, pal.minnow);
                p.dot(mx - dx, my, mix(pal.water_mid, pal.minnow, 0.55));
            }
        }

        let pads = Self::pads(w, d.tall);
        let fish_scale = if d.tall {
            (w / 32.0).clamp(0.75, 1.35)
        } else {
            (w.min(h * 2.4) / 36.0).clamp(0.58, 1.35)
        };

        // 6. Companion multi-segment koi (Crew)
        for m in &self.crew.mates {
            let pad = pads[m.slot % pads.len()];
            let mc = companion_color(m.slot, m.seed);
            let idle_mate = resting(Some(m)) || self.ps.dials.at_rest();
            let (kx, ky, kang) = if idle_mate {
                // Park nose-in quietly beside a lily pad edge
                let a = pad.notch_ang + 1.1 + m.slot as f64 * 0.4;
                let px = pad.nx * w + a.cos() * (w * pad.r + 2.2);
                let py = pad.ny * h + a.sin() * (w * pad.r * 0.5 + 1.2);
                (px, py, a + PI)
            } else {
                let ang = self.path_t * (0.78 + m.busy * 0.45) + m.seed * TAU;
                let rx = w * (0.20 + (m.slot % 2) as f64 * 0.14);
                let ry = h * (0.20 + ((m.slot + 1) % 2) as f64 * 0.14);
                let cx_m = w * (0.35 + m.slot as f64 * 0.10);
                let cy_m = h * (0.35 + ((m.slot * 2) % 3) as f64 * 0.14);
                let dir = if m.slot % 2 == 0 { 1.0 } else { -1.0 };
                let x = cx_m + (ang * dir).cos() * rx;
                let y = cy_m + (ang * dir).sin() * ry;
                let dx = -(ang * dir).sin() * dir * rx;
                let dy = (ang * dir).cos() * dir * ry * 2.0;
                (x, y, dy.atan2(dx))
            };
            let entry_x = if m.slot % 2 == 0 { -3.0 } else { w + 3.0 };
            let fx = lerp(entry_x, kx, m.here);
            let fy = lerp(h * 0.5, ky, m.here);
            if fx < -4.0 || fx > w + 4.0 || fy < -3.0 || fy > h + 3.0 {
                continue;
            }
            let body_c = if m.slot % 3 == 1 {
                mix(pal.koi_body, mc, 0.35)
            } else {
                pal.koi_body
            };
            let amp = if idle_mate {
                0.18
            } else {
                0.72 + m.busy * 0.55
            };
            let phase = self.tail_t * if idle_mate { 0.55 } else { 1.05 } + m.seed * TAU;
            Self::draw_koi(
                p,
                KoiDraw {
                    head_x: fx,
                    head_y: fy,
                    heading: kang,
                    tail_phase: phase,
                    tail_amp: amp,
                    scale: fish_scale * 0.80,
                    body_col: body_c,
                    patch_col: mc,
                    fin_col: mix(body_c, mc, 0.45),
                    shadow_col: pal.shadow,
                    patch_seed: m.seed,
                },
            );
            // Pop rhythmic surface breathing bubble ring when waiting!
            if m.waiting && beckon(m, d.t) {
                let bx = fx + kang.cos() * 1.4;
                let by = fy + kang.sin() * 0.7;
                p.lamp(bx, by, 0xffe680);
                dot_ring(p, bx, by * 2.0, 2.0, pal.ripple_hi);
            }
            if failed(Some(m)) {
                dot_ring(p, fx, fy * 2.0, 1.5 + (1.0 - m.here) * 3.5, 0x70777e);
            }
        }

        // 7. Hero multi-segment calico koi
        let (hx, hy, hang) = self.hero_pose(w, h, d.tall);
        let hero_amp = lerp(0.18, 0.95 + work * 0.55, self.swim_k);
        Self::draw_koi(
            p,
            KoiDraw {
                head_x: hx,
                head_y: hy,
                heading: hang,
                tail_phase: self.tail_t,
                tail_amp: hero_amp,
                scale: fish_scale,
                body_col: pal.koi_body,
                patch_col: pal.koi_patch,
                fin_col: pal.koi_fin,
                shadow_col: pal.shadow,
                patch_seed: self.seed,
            },
        );

        // 8. Notched floating green lily pads + blooming lotus flower (drawn above diving tails)
        for pad in &pads {
            let rx = (if d.tall {
                w * pad.r
            } else {
                w.min(h * 2.8) * pad.r * 1.45
            })
            .clamp(1.7, 8.5);
            let px = pad.nx * w + (self.caustic_t * 0.6 + pad.notch_ang).sin() * 0.28;
            let py = pad.ny * h + (self.caustic_t * 0.5 + pad.notch_ang).cos() * 0.14;
            Self::draw_pad(
                p,
                (px, py),
                rx,
                pad.notch_ang,
                pad.has_lotus,
                self.bloom,
                &pal,
            );
        }

        // 9. Stray floating lotus petals skimming the water when busy
        if work > 0.25 {
            let np = (2.0 + work * 6.0) as usize;
            let dw_f = p.dw.max(1) as f64;
            let dh_f = p.dh.max(1) as f64;
            for i in 0..np {
                let fi = i as f64;
                let px = (hash1(fi * 51.3 + self.seed) * dw_f
                    + self.caustic_t * (1.2 + (i % 3) as f64 * 0.4))
                    .rem_euclid(dw_f);
                let py = (hash1(fi * 87.9 + self.seed) * dh_f + (self.caustic_t + fi).sin() * 1.6)
                    .clamp(1.0, (dh_f - 1.0).max(1.0));
                p.dot(
                    px,
                    py,
                    if i % 2 == 0 {
                        pal.lotus_out
                    } else {
                        pal.lotus_in
                    },
                );
            }
        }

        // 10. Floating warm glowing paper toro water lanterns (night & waiting beacon!)
        if d.night > 0.14 || d.wait > 0.15 {
            let glow_k = clamp01(d.night.max(d.wait * 0.85));
            let pulse = 0.88 + 0.12 * (d.t * 0.09 + self.seed).sin();
            let lanterns: [(f64, f64); 2] = if d.tall {
                [(0.72, 0.64), (0.30, 0.44)]
            } else {
                [(0.14, 0.78), (0.86, 0.48)]
            };
            let count = if w >= 36.0 || d.tall { 2 } else { 1 };
            for (li, &(lnx, lny)) in lanterns.iter().take(count).enumerate() {
                let lx = lnx * w + (self.caustic_t * 0.5 + li as f64 * 2.1).sin() * 0.6;
                let ly = lny * h + (self.caustic_t * 0.4 + li as f64 * 1.3).cos() * 0.3;
                soft_orb(
                    p,
                    lx,
                    ly,
                    2.8 + d.night * 2.2,
                    pal.lantern,
                    glow_k * 0.36 * pulse,
                    true,
                );
                p.set(lx - 1.0, ly, mix(pal.stone, 0x3b2a1a, glow_k), true);
                p.set(lx + 1.0, ly, mix(pal.stone, 0x3b2a1a, glow_k), true);
                p.lamp(lx, ly, mix(0xd99e42, pal.lantern, pulse));
            }
        }

        // 11. Tall layout overhanging bamboo leaf tips entering top corners
        if d.tall && h >= 24.0 {
            dot_line(p, 0.0, 2.0, w * 0.24, 9.0, pal.bamboo);
            dot_line(p, 2.0, 5.0, w * 0.16, 13.0, pal.pad_hi);
            dot_line(p, w - 1.0, 4.0, w * 0.78, 12.0, pal.bamboo);
            dot_line(p, w - 3.0, 8.0, w * 0.84, 16.0, pal.pad_hi);
        }
    }
}

impl Scene for Koi {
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
        self.caustic_t += if rest { 0.022 } else { 0.042 + work * 0.085 };
        self.swim_k = approach(self.swim_k, if rest { 0.0 } else { 1.0 }, 0.045);
        self.bloom = approach(
            self.bloom,
            if rest { 0.0 } else { 0.22 + work * 0.78 },
            0.04,
        );

        if rest {
            // Subtle micro tail tremor only — unmistakably calm idle
            self.tail_t += 0.06;
        } else {
            self.path_t = (self.path_t + 0.014 + work * 0.046) % (TAU * 10.0);
            self.tail_t = (self.tail_t + 0.14 + work * 0.26) % (TAU * 100.0);
        }

        // Expanding concentric braille ripple rings from tail flicks & peak splashes
        let w = (d.columns * 2).max(2) as f64;
        let h = (d.rows * 2).max(2) as f64;
        if !rest && self.ripples.len() < 16 {
            self.ripple_cd -= 0.45 + work * 1.9;
            if self.ripple_cd <= 0.0 {
                let (hx, hy, hang) = self.hero_pose(w, h, d.tall);
                let tail_x = (hx - hang.cos() * 4.0) / w;
                let tail_y = (hy - hang.sin() * 2.0) / h;
                let splash = work > 0.78 && self.rng.f() < 0.45;
                self.ripples.push(Ripple {
                    x: if splash {
                        0.15 + self.rng.f() * 0.70
                    } else {
                        clamp01(tail_x)
                    },
                    y: if splash {
                        0.15 + self.rng.f() * 0.70
                    } else {
                        clamp01(tail_y)
                    },
                    r: 0.6,
                    max_r: if splash {
                        7.5 + work * 5.0
                    } else {
                        4.2 + work * 4.8
                    },
                    speed: if splash {
                        0.26 + work * 0.14
                    } else {
                        0.16 + work * 0.12
                    },
                    bright: splash,
                });
                self.ripple_cd = 6.0 + self.rng.f() * 14.0 * (1.12 - work);
            }
        }

        // Quiet pattering grey drizzle rings under Smoke tint
        if self.k_smoke > 0.25 && self.ripples.len() < 18 && self.rng.f() < self.k_smoke * 0.22 {
            self.ripples.push(Ripple {
                x: 0.08 + self.rng.f() * 0.84,
                y: 0.08 + self.rng.f() * 0.84,
                r: 0.4,
                max_r: 3.2 + self.rng.f() * 2.8,
                speed: 0.18,
                bright: false,
            });
        }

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
