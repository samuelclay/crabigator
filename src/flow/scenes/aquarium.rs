//! Aquarium: a rimless planted freshwater aquascape with arched driftwood,
//! swaying sword plants, slanted surface caustic rays, a flowing hero betta,
//! schooling cardinal tetras, CO2 pearling bubbles, and bioluminescent night LED mode.

use std::f64::consts::TAU;

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, finished, resting, Crew};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, clamp01, hash1, mix, noise1, smoothstep};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, blend_px, companion_color, custom_def, dot_ring, ease_tint,
    hero_tint, lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("aquarium", 192.0, |seed| Box::new(Aquarium::new(seed)));

#[derive(Clone, Debug)]
struct Bubble {
    x: f64,
    y: f64,
    vy: f64,
    wobble: f64,
    life: f64,
    bright: bool,
}

#[derive(Debug)]
struct Aquarium {
    ps: PixelScene,
    seed: f64,
    rng: Rng,
    crew: Crew,
    /// Ambient phase for subtle fin breath, ripples, and plant sway.
    phase: f64,
    /// Figure-eight swim clock (paused cleanly while resting).
    swim_t: f64,
    /// Active school orbit clock.
    school_t: f64,
    /// Smoothed betta position (normalized 0..1 inside open tank bounds).
    betta_nx: f64,
    betta_ny: f64,
    /// Smoothed horizontal facing (-1.0 left, +1.0 right).
    betta_dir: f64,
    /// Filter current bend factor (0..1).
    current: f64,
    k_smoke: f64,
    k_blue: f64,
    bubbles: Vec<Bubble>,
}

struct Pal {
    above: u32,
    water_top: u32,
    water_mid: u32,
    water_bot: u32,
    surface: u32,
    glass_rim: u32,
    caustic: u32,
    gravel_hi: u32,
    gravel_lo: u32,
    rock: u32,
    rock_hi: u32,
    wood: u32,
    wood_hi: u32,
    amphora: u32,
    plant_dark: u32,
    plant_hi: u32,
    moss_glow: u32,
    betta: u32,
    betta_hi: u32,
    betta_fin: u32,
    tetra_stripe: u32,
    tetra_belly: u32,
    led_rim: u32,
    bubble: u32,
    silt: u32,
}

impl Aquarium {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 41.0 + 13.0),
            crew: Crew::new(4, 30.0, 34.0),
            phase: seed * 1.7,
            swim_t: seed * 0.9,
            school_t: seed * 2.3,
            betta_nx: 0.46,
            betta_ny: 0.44,
            betta_dir: 1.0,
            current: 0.0,
            k_smoke: 0.0,
            k_blue: 0.0,
            bubbles: Vec::new(),
        }
    }

    fn palette(&self, d: &PixelDials) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let water_hue = hue.map(|h| shift_hue(h, 20.0));
        let plant_hue = hue.map(|h| shift_hue(h, -42.0));
        let glow_hue = hue.map(|h| shift_hue(h, 38.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;

        // Sunlit freshwater aqua -> deep velvet night LED twilight
        let wt_day = wash_tint(0x2caac0, water_hue, 0.68, 0.11);
        let wm_day = wash_tint(0x167892, water_hue, 0.66, 0.10);
        let wb_day = wash_tint(0x0c455c, water_hue, 0.62, 0.09);

        let wt_night = wash_tint(0x0a1c3a, water_hue, 0.56, 0.08);
        let wm_night = wash_tint(0x061229, water_hue, 0.54, 0.07);
        let wb_night = wash_tint(0x030816, water_hue, 0.50, 0.06);

        let water_top = mix(wt_day, wt_night, n);
        let water_mid = mix(wm_day, wm_night, n);
        let water_bot = mix(wb_day, wb_night, n);

        let above_day = wash_tint(0x1c323c, water_hue, 0.55, 0.06);
        let above = mix(above_day, 0x050914, n);

        let surface = mix(
            wash_tint(0xd8f8ff, water_hue, 0.45, 0.08),
            wash_tint(0x4f9ee8, glow_hue, 0.55, 0.14),
            n,
        );
        let glass_rim = mix(
            wash_tint(0x8ed6e4, water_hue, 0.52, 0.08),
            wash_tint(0x2d5894, water_hue, 0.58, 0.10),
            n,
        );
        let caustic = mix(
            wash_tint(0xe8fff7, glow_hue, 0.50, 0.09),
            wash_tint(0x4aa8ff, glow_hue, 0.62, 0.14),
            n,
        );

        let plant_dark = mix(
            wash_tint(0x155d38, plant_hue, 0.46, 0.10),
            wash_tint(0x08221d, plant_hue, 0.48, 0.06),
            n,
        );
        let plant_hi = mix(
            wash_tint(0x3ab668, plant_hue, 0.48, 0.13),
            wash_tint(0x13423a, plant_hue, 0.48, 0.08),
            n,
        );
        let moss_glow = hero_tint(0x4ef7c8, hue, 0.20);

        let betta_base = hero_tint(0xf04868, hue, 0.20);
        let betta = mix(betta_base, mix(betta_base, 0x161d34, 0.22), n);
        let betta_hi = mix(betta_base, 0xfff5e8, lerp(0.42, 0.58, n));
        let betta_fin = mix(
            hero_tint(0xff7fa0, glow_hue, 0.18),
            hero_tint(0x9ffcff, hue, 0.20),
            n * 0.45,
        );

        let led_rim = if b > 0.15 {
            mix(0x90d4ff, 0x56a8ff, b)
        } else {
            mix(0xfff6dc, wash_tint(0x6ec6ff, glow_hue, 0.52, 0.14), n)
        };

        // Actinic UV reef tank push when Blue tint is active
        let at = |c: u32, sa: f64, ba: f64| apply_tints(c, s, b, 0x5b513e, sa, ba);
        Pal {
            above: at(above, 0.72, 0.75),
            water_top: at(water_top, 0.76, 0.85),
            water_mid: at(water_mid, 0.78, 0.86),
            water_bot: at(water_bot, 0.76, 0.88),
            surface: at(surface, 0.62, 0.65),
            glass_rim: at(glass_rim, 0.65, 0.72),
            caustic: at(caustic, 0.70, 0.78),
            gravel_hi: at(mix(0x8a7961, 0x262f42, n * 0.76), 0.72, 0.72),
            gravel_lo: at(mix(0x524536, 0x151b29, n * 0.80), 0.72, 0.74),
            rock: at(mix(0x4b5860, 0x182130, n * 0.76), 0.65, 0.72),
            rock_hi: at(mix(0x70808a, 0x2a3b54, n * 0.74), 0.65, 0.70),
            wood: at(mix(0x4d3423, 0x1d1720, n * 0.75), 0.62, 0.65),
            wood_hi: at(mix(0x755238, 0x332b3b, n * 0.72), 0.62, 0.65),
            amphora: at(mix(0xa8603c, 0x3b2832, n * 0.72), 0.68, 0.68),
            plant_dark: at(plant_dark, 0.72, 0.74),
            plant_hi: at(plant_hi, 0.70, 0.72),
            moss_glow: at(moss_glow, 0.58, 0.55),
            betta: at(betta, 0.52, 0.52),
            betta_hi: at(betta_hi, 0.50, 0.48),
            betta_fin: at(betta_fin, 0.52, 0.52),
            tetra_stripe: if b > 0.15 {
                0x64f4ff
            } else {
                at(mix(0x3ee8ff, 0x66ffff, n), 0.55, 0.40)
            },
            tetra_belly: at(mix(0xf04a42, 0xff5a66, n), 0.58, 0.65),
            led_rim,
            bubble: at(mix(0xe4fbff, 0x9cd8ff, n * 0.6), 0.62, 0.50),
            silt: mix(0x635741, 0x2f2d28, n * 0.55),
        }
    }

    fn surface_y(&self, x: f64, base_y: f64, work: f64) -> f64 {
        let amp = lerp(0.08, 0.68, work);
        let w1 = (x * 0.24 - self.phase * (0.45 + work * 1.15)).sin();
        let w2 = (x * 0.49 + self.phase * (0.3 + work * 0.75) + self.seed).sin() * 0.45;
        base_y + (w1 + w2) * amp
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_betta(
        &self,
        p: &mut Painter,
        pal: &Pal,
        cx: f64,
        cy: f64,
        dir: f64,
        work: f64,
        d: &PixelDials,
        compact: bool,
    ) {
        let breath = (self.phase * (0.65 + work * 1.1)).sin();
        let body_len = if compact {
            2.0
        } else if d.tall {
            3.5
        } else {
            3.2
        };
        let fin_len = if compact { 2 } else { 4 };

        // Night bioluminescent aura softly hugging the hero betta
        if d.night > 0.15 || self.k_blue > 0.18 {
            let aura = (d.night * 0.26).max(self.k_blue * 0.28);
            soft_orb(p, cx, cy, body_len + 2.8, pal.betta_fin, aura, true);
        }

        // Flowing veil tail lagging behind heading
        for i in 1..=fin_len {
            let fi = i as f64;
            let lag = (self.phase * (0.7 + work * 1.6) - fi * 0.85).sin();
            let sway = lag * (0.28 + work * 0.45) * (fi / fin_len as f64);
            let tx = cx - dir * (body_len * 0.45 + fi * 0.92);
            let ty = cy + sway;
            let spread = if compact {
                0.55 + fi * 0.28
            } else {
                0.55 + fi * 0.42
            };
            let fc = if i == fin_len {
                pal.betta_hi
            } else {
                pal.betta_fin
            };
            p.set(tx, ty, fc, true);
            if spread >= 0.95 {
                p.set(tx, ty - spread * 0.65, pal.betta_fin, true);
                p.set(tx, ty + spread * 0.65, pal.betta, true);
            }
            // Delicate braille veil edge for larger tanks
            if !compact && i >= fin_len - 1 {
                p.dot(tx - dir * 0.5, (ty - spread * 0.7) * 2.0, pal.betta_hi);
                p.dot(tx - dir * 0.5, (ty + spread * 0.7) * 2.0, pal.betta_fin);
            }
        }

        // Dorsal crown fin & ventral flowing ribbon
        let dorsal_y = cy - 1.0 + breath * 0.12;
        p.set(cx - dir * 0.6, dorsal_y, pal.betta_fin, true);
        if !compact {
            p.set(cx - dir * 1.6, dorsal_y - 0.3, pal.betta_hi, true);
            p.set(cx - dir * 0.4, cy + 1.1, pal.betta_fin, true);
        }

        // Sleek tapered iridescent body
        let head_x = cx + dir * (body_len * 0.45);
        p.set(cx - dir * 0.8, cy, pal.betta, true);
        p.set(cx, cy, pal.betta_hi, true);
        p.set(head_x, cy, pal.betta, true);
        if !compact {
            p.set(cx + dir * 0.5, cy - 0.5, pal.betta_hi, true);
        }

        // Bright head glint / luminous fin edge at night (exempt from sepia waiting)
        if d.night > 0.35 {
            p.lamp(cx, cy, pal.betta_hi);
        } else {
            p.set(head_x, cy, pal.betta_hi, true);
        }
        // Tiny crisp eye dot on non-compact tanks (keeps tiny quadrant silhouette crisp)
        if !compact {
            p.dot(head_x + dir * 0.25, cy * 2.0 - 0.3, 0x0b111a);
        }
    }

    fn render(&self, p: &mut Painter, d: &PixelDials) {
        let w = p.w as f64;
        let h = p.h as f64;
        if p.w == 0 || p.h == 0 {
            return;
        }
        let work = work_factor(&self.ps.dials, d.level);
        let pal = self.palette(d);
        let compact = d.rows <= 5 || d.columns <= 16;
        let wide = !d.tall && p.w >= 48;

        let base_surf_y = if d.tall {
            (h * 0.08).clamp(2.0, 6.0)
        } else if compact {
            1.2
        } else {
            (h * 0.14).clamp(1.5, 4.0)
        };
        let sub_top = if d.tall {
            (h - 6.0).max(base_surf_y + 6.0)
        } else if compact {
            (h - 1.5).max(base_surf_y + 2.5)
        } else {
            (h - (h * 0.16).clamp(2.0, 4.5)).max(base_surf_y + 3.0)
        };
        let tank_l = if p.w >= 16 { 1.0 } else { 0.0 };
        let tank_r = if p.w >= 16 { w - 2.0 } else { w - 1.0 };
        let tank_w = (tank_r - tank_l).max(4.0);

        // 1. Background water gradient + rimless air header
        for x in 0..p.w {
            let fx = x as f64;
            let sy = self.surface_y(fx, base_surf_y, work);
            let sy_i = sy.floor().max(0.0) as usize;
            for y in 0..p.h {
                if y < sy_i {
                    p.set(fx, y as f64, pal.above, false);
                } else {
                    let depth = clamp01((y as f64 - sy) / (sub_top - sy).max(1.0));
                    let col = if depth < 0.45 {
                        mix(pal.water_top, pal.water_mid, depth / 0.45)
                    } else {
                        mix(pal.water_mid, pal.water_bot, (depth - 0.45) / 0.55)
                    };
                    p.set(fx, y as f64, col, false);
                }
            }
            // Crisp glossy water meniscus line
            if sy >= 0.0 && sy < h - 1.0 {
                let crest = clamp01((base_surf_y - sy) * 0.9 + 0.5);
                let sc = mix(
                    pal.water_top,
                    pal.surface,
                    lerp(0.55, 0.95, crest * (0.4 + work * 0.6)),
                );
                p.set(fx, sy.round(), sc, false);
                if work > 0.25 && crest > 0.65 && (x + (self.phase * 1.4) as usize) % 3 == 0 {
                    p.dot(fx, (sy * 2.0).max(0.0), pal.surface);
                }
            }
        }

        // 2. Overhead rimless LED light bar (bright twilight bar at night via `p.lamp`)
        if d.rows >= 4 {
            let step = if compact { 4 } else { 5 };
            let start_x = (tank_l + 2.0) as usize;
            let end_x = (tank_r - 1.0).max(tank_l + 2.0) as usize;
            for x in (start_x..end_x).step_by(step) {
                if d.night > 0.25 {
                    p.lamp(x as f64, 0.0, pal.led_rim);
                } else if self.k_blue > 0.2 {
                    p.set(x as f64, 0.0, pal.led_rim, false);
                } else {
                    blend_px(p, x as f64, 0.0, pal.led_rim, 0.45, false);
                }
            }
            // Gentle downward LED sheen at night
            if d.night > 0.2 {
                soft_orb(
                    p,
                    w * 0.5,
                    base_surf_y + 1.0,
                    tank_w * 0.42,
                    pal.led_rim,
                    d.night * 0.22,
                    true,
                );
            }
        }

        // 3. Slanted caustic sunlight rays (faint steady gleam at idle; dazzling dancing shafts at 10)
        let ray_vis = lerp(0.10, 0.40, work) * (1.0 - d.night * 0.68) * (1.0 - self.k_smoke * 0.65);
        if ray_vis > 0.03 {
            let ray_count = if wide {
                7
            } else if compact {
                3
            } else {
                5
            };
            let slant = lerp(0.12, 0.34, work);
            let y0 = (base_surf_y + 0.5).floor().max(0.0) as usize;
            let y1 = (sub_top.ceil() as usize).min(p.h);
            for r in 0..ray_count {
                let rf = r as f64;
                let anchor = tank_l + (rf + 0.5) / ray_count as f64 * tank_w;
                let drift = (self.phase * (0.18 + work * 0.45) + rf * 2.1 + self.seed).sin()
                    * lerp(0.3, 2.6, work);
                let width = lerp(1.0, 2.2, hash1(rf * 17.3 + self.seed));
                let shimmer = 0.65 + 0.35 * (self.phase * (0.25 + work * 0.7) + rf * 3.7).cos();
                for y in y0..y1 {
                    let dy = y as f64 - base_surf_y;
                    let fade = (1.0 - dy / (sub_top - base_surf_y).max(1.0)).powf(1.25);
                    let rx = anchor + drift + dy * slant;
                    let x0 = (rx - width).floor().max(tank_l) as usize;
                    let x1 = ((rx + width).ceil() as usize).min(p.w);
                    for x in x0..x1 {
                        let dist = (x as f64 - rx).abs() / width.max(0.5);
                        if dist < 1.0 {
                            let core = (1.0 - dist * dist) * fade * shimmer * ray_vis;
                            add_px(p, x as f64, y as f64, pal.caustic, core);
                        }
                    }
                }
            }
        }

        // 4. Sculpted dark substrate slope + Iwagumi rocks
        for x in 0..p.w {
            let fx = x as f64;
            let nx = fx / w.max(1.0);
            let mound = if wide {
                (nx * TAU).sin() * 0.75 + (nx * 9.0 + self.seed).cos() * 0.4
            } else {
                ((nx - 0.35) * 3.8).cos() * 0.65
            };
            let top_y = (sub_top - mound.max(0.0)).min(h - 1.0);
            let y0 = top_y.floor().max(0.0) as usize;
            for y in y0..p.h {
                let grain = hash1(fx * 37.0 + y as f64 * 91.0 + self.seed);
                let c = if (y == y0 && grain > 0.35) || grain > 0.72 {
                    pal.gravel_hi
                } else {
                    pal.gravel_lo
                };
                p.set(fx, y as f64, c, false);
            }
        }

        // Secondary Iwagumi stones (especially prominent in wide band)
        let stone_spots: &[(f64, f64, f64)] = if wide {
            &[(0.18, 3.2, 2.2), (0.68, 4.2, 3.0), (0.76, 2.6, 1.8)]
        } else if d.tall {
            &[(0.24, 3.6, 2.8), (0.78, 3.0, 2.2)]
        } else if !compact {
            &[(0.74, 2.8, 1.8)]
        } else {
            &[]
        };
        for &(nx, rx, ry) in stone_spots {
            let scx = tank_l + nx * tank_w;
            let scy = sub_top;
            let x0 = (scx - rx).floor().max(0.0) as usize;
            let x1 = ((scx + rx).ceil() as usize).min(p.w);
            let y0 = (scy - ry).floor().max(0.0) as usize;
            let y1 = (scy.ceil() as usize).min(p.h);
            for y in y0..y1 {
                for x in x0..x1 {
                    let dx = (x as f64 - scx) / rx.max(1.0);
                    let dy = (y as f64 - scy) / ry.max(1.0);
                    if dx * dx + dy * dy <= 1.0 {
                        let c = if dy < -0.35 && dx < 0.25 {
                            pal.rock_hi
                        } else {
                            pal.rock
                        };
                        p.set(x as f64, y as f64, c, false);
                    }
                }
            }
        }

        // Tall mode sunken terracotta amphora on the seabed
        if d.tall && p.w >= 14 {
            let ax = tank_l + tank_w * 0.62;
            let ay = sub_top - 1.6;
            for dy in -2i32..=1 {
                for dx in -3i32..=3 {
                    let fx = dx as f64 / 3.2;
                    let fy = dy as f64 / 1.8;
                    if fx * fx + fy * fy <= 1.0 {
                        let c = if dy < 0 {
                            mix(pal.amphora, 0xffe0c0, 0.22)
                        } else {
                            pal.amphora
                        };
                        p.set(ax + dx as f64, ay + dy as f64, c, true);
                    }
                }
            }
            // Amphora neck & dark interior shadow
            p.set(ax - 3.5, ay - 0.5, pal.amphora, true);
            p.set(ax - 4.0, ay, 0x160e10, true);
        }

        // 5. Lush swaying Vallisneria / sword plants (or tall vertical kelp ribbons)
        let plant_count = if wide {
            14
        } else if d.tall {
            8
        } else if compact {
            5
        } else {
            8
        };
        let col_h = (sub_top - base_surf_y).max(2.0);
        for i in 0..plant_count {
            let fi = i as f64;
            let cluster_x = if i % 2 == 0 {
                // Left botanical bank
                0.08 + hash1(fi * 19.1 + self.seed) * (if wide { 0.34 } else { 0.26 })
            } else {
                // Right botanical bank
                0.66 + hash1(fi * 23.7 + self.seed) * (if wide { 0.28 } else { 0.26 })
            };
            let base_x = tank_l + cluster_x * tank_w;
            let max_h_frac = if d.tall {
                0.38 + hash1(fi * 43.3 + self.seed) * 0.48
            } else if compact {
                0.36 + hash1(fi * 43.3 + self.seed) * 0.34
            } else {
                0.32 + hash1(fi * 43.3 + self.seed) * 0.46
            };
            let blade_h = (col_h * max_h_frac).max(2.0);
            let steps = blade_h.ceil() as usize;
            let p_phase = hash1(fi * 71.9 + self.seed) * TAU;
            for s_i in 0..steps {
                let frac = s_i as f64 / steps.max(1) as f64;
                let lean = self.current * frac * frac * (if d.tall { 2.8 } else { 3.6 });
                let breath = (self.phase * (0.28 + work * 0.55) + p_phase - frac * 2.4).sin()
                    * lerp(0.22, 1.05, work)
                    * frac;
                let px = base_x + lean + breath;
                let py = sub_top - 0.4 - s_i as f64;
                if py > base_surf_y + 0.5 {
                    let is_tip = s_i + 1 == steps;
                    let col = if is_tip && (d.night > 0.35 || self.k_blue > 0.25) && i % 3 == 0 {
                        mix(
                            pal.plant_hi,
                            pal.moss_glow,
                            (d.night * 0.78).max(self.k_blue * 0.65),
                        )
                    } else if frac > 0.55 {
                        pal.plant_hi
                    } else {
                        pal.plant_dark
                    };
                    p.set(px, py, col, false);
                    // Kelp side frond dot in tall cylinder tank
                    if d.tall && s_i > 2 && s_i % 4 == 0 {
                        let side = if (s_i / 4 + i) % 2 == 0 { 1.0 } else { -1.0 };
                        p.dot(px + side, py * 2.0, pal.plant_hi);
                    }
                }
            }
        }

        // 6. Sculpted arched bogwood driftwood + glowing night moss tips
        let arch_l = tank_l + tank_w * (if wide { 0.28 } else { 0.22 });
        let arch_r = tank_l + tank_w * (if wide { 0.52 } else { 0.58 });
        let arch_h = if d.tall {
            (col_h * 0.16).clamp(3.0, 9.0)
        } else if compact {
            (col_h * 0.36).clamp(1.6, 2.8)
        } else {
            (col_h * 0.34).clamp(2.5, 6.0)
        };
        let arch_steps = ((arch_r - arch_l) * 1.4).ceil().max(6.0) as usize;
        for i in 0..=arch_steps {
            let f = i as f64 / arch_steps as f64;
            let ax = lerp(arch_l, arch_r, f);
            let curve = (f * std::f64::consts::PI).sin().powf(0.85);
            let ay = sub_top - curve * arch_h;
            p.set(ax, ay, pal.wood_hi, true);
            if ay + 1.0 <= sub_top && (!compact || f < 0.28 || f > 0.72) {
                p.set(ax, ay + 1.0, pal.wood, true);
            }
            // Night glowing moss/anemone buds clinging to top of arch
            if (i == arch_steps / 3 || i == (arch_steps * 2) / 3) && ay - 1.0 > base_surf_y {
                if d.night > 0.3 {
                    p.lamp(ax, ay - 0.8, mix(pal.plant_hi, pal.moss_glow, d.night));
                } else {
                    p.set(ax, ay - 0.8, pal.plant_hi, false);
                }
            }
        }

        // Tall tank secondary mid-column driftwood shelf
        if d.tall && col_h > 24.0 {
            let shelf_y = base_surf_y + col_h * 0.52;
            let shelf_len = tank_w * 0.36;
            for i in 0..(shelf_len.ceil() as usize) {
                let f = i as f64 / shelf_len.max(1.0);
                let sx = tank_l + 1.0 + i as f64;
                let sy = shelf_y - (f * 1.4).sin() * 1.8;
                p.set(sx, sy, pal.wood_hi, true);
                if d.night > 0.3 && i == (shelf_len * 0.65) as usize {
                    p.lamp(sx, sy - 1.0, pal.moss_glow);
                }
            }
        }

        // 7. Shimmering cardinal-tetra school (rests tucked at idle; wheels smoothly 2 -> 10)
        let max_tetra = if wide {
            14
        } else if d.tall {
            11
        } else if compact {
            4
        } else {
            8
        };
        let active_tetra = if self.ps.dials.at_rest() {
            (max_tetra / 3).max(1)
        } else {
            ((max_tetra as f64) * lerp(0.45, 1.0, work)).round() as usize
        };
        let sc_cx =
            tank_l + tank_w * (0.52 + (self.school_t * 0.55).sin() * lerp(0.02, 0.28, work));
        let sc_cy = lerp(
            base_surf_y + 1.8,
            sub_top - 2.0,
            0.35 + (self.school_t * 0.9).cos() * lerp(0.02, 0.22, work),
        );
        let sc_dir = if (self.school_t * 0.55).cos() >= 0.0 {
            1.0
        } else {
            -1.0
        };
        for i in 0..active_tetra {
            let fi = i as f64;
            let ox = (hash1(fi * 13.3 + self.seed) - 0.5) * lerp(4.0, 11.0, work)
                + (self.phase * 0.4 + fi).sin() * 0.4;
            let oy = (hash1(fi * 29.7 + self.seed) - 0.5)
                * lerp(1.5, if d.tall { 14.0 } else { 4.2 }, work)
                + (self.phase * 0.5 + fi * 1.7).cos() * 0.25;
            let tx = (sc_cx + ox).clamp(tank_l + 1.0, (tank_r - 1.0).max(tank_l + 1.0));
            let ty = (sc_cy + oy).clamp(base_surf_y + 1.2, (sub_top - 1.0).max(base_surf_y + 1.2));
            if d.night > 0.35 {
                // Bioluminescent neon-tetra stripe gleams in the dark!
                p.dot(tx, ty * 2.0, pal.tetra_stripe);
                if i % 3 == 0 {
                    add_px(p, tx, ty, pal.tetra_stripe, d.night * 0.26);
                }
            } else {
                p.dot(tx, ty * 2.0, pal.tetra_stripe);
                p.dot(tx - sc_dir * 0.9, ty * 2.0 + 1.0, pal.tetra_belly);
            }
        }

        // 8. Companion species fish (`Crew`) emerging from behind driftwood arch
        let home_x = (arch_l + arch_r) * 0.5;
        let home_y = (sub_top - 1.4).max(base_surf_y + 1.5);
        for m in &self.crew.mates {
            let fc = companion_color(m.slot, m.seed);
            let slot_nx = match m.slot % 4 {
                0 => 0.26,
                1 => 0.76,
                2 => 0.36,
                _ => 0.64,
            };
            let slot_ny = match m.slot % 4 {
                0 => 0.30,
                1 => 0.58,
                2 => 0.70,
                _ => 0.26,
            };
            let rest = resting(Some(m)) || self.ps.dials.at_rest();
            let roam_x = if rest {
                (self.phase * 0.2 + m.seed * TAU).sin() * 0.35
            } else {
                (d.t * (0.06 + m.slot as f64 * 0.01) + m.seed * TAU).cos()
                    * (tank_w * 0.14).min(8.0)
                    * m.busy
            };
            let roam_y =
                (d.t * 0.08 + m.seed * 6.0).sin() * if rest { 0.25 } else { 0.9 * m.busy + 0.25 };
            let target_x = (tank_l + slot_nx * tank_w + roam_x)
                .clamp(tank_l + 2.0, (tank_r - 2.0).max(tank_l + 2.0));
            let target_y = lerp(
                base_surf_y + 1.6,
                (sub_top - 1.4).max(base_surf_y + 1.6),
                slot_ny,
            ) + roam_y;
            let fx = lerp(home_x, target_x, m.here);
            let fy = lerp(home_y, target_y, m.here)
                .clamp(base_surf_y + 1.1, (sub_top - 0.8).max(base_surf_y + 1.1));
            let fdir = if rest {
                if m.slot % 2 == 0 {
                    1.0
                } else {
                    -1.0
                }
            } else if (d.t * (0.06 + m.slot as f64 * 0.01) + m.seed * TAU).sin() <= 0.0 {
                1.0
            } else {
                -1.0
            };

            // Distinct companion silhouette: body + tinted tail pixel
            p.set(fx, fy, fc, true);
            p.set(fx - fdir, fy, mix(fc, 0xffffff, 0.32), true);
            if !compact && m.slot % 2 == 1 {
                // Slightly taller angelfish/discus silhouette for odd slots
                p.set(
                    fx,
                    (fy - 0.8).max(base_surf_y + 1.0),
                    mix(fc, 0x0b1220, 0.25),
                    true,
                );
            }
            if m.waiting && beckon(m, d.t) {
                // Blow a rising glowing surface bubble ring when waiting
                let ring_y = lerp(
                    fy * 2.0 - 2.0,
                    base_surf_y * 2.0 + 1.0,
                    (d.t * 0.06).fract(),
                );
                dot_ring(p, fx + fdir, ring_y, 1.8, 0xffe074);
                p.lamp(fx + fdir * 0.5, fy, 0xffe074);
            } else if d.night > 0.35 && !rest {
                p.lamp(fx, fy, mix(fc, 0xffffff, 0.28));
            }
            if finished(Some(m)) {
                p.dot(fx, fy * 2.0 - 1.5, pal.caustic);
            }
            if failed(Some(m)) {
                p.dot(
                    fx,
                    (fy * 2.0 - 1.5 - (1.0 - m.here) * 5.0).max(0.0),
                    pal.bubble,
                );
            }
        }

        // 9. Hero Betta fish
        let bx = tank_l + self.betta_nx * tank_w;
        let by = lerp(
            base_surf_y + 1.6,
            (sub_top - 1.6).max(base_surf_y + 1.6),
            self.betta_ny,
        ) + (self.phase * 0.55).sin() * lerp(0.18, 0.38, work);
        self.draw_betta(p, &pal, bx, by, self.betta_dir, work, d, compact);

        // 10. CO2 pearling micro-bubbles & high-activity filter aeration curtain
        for b in &self.bubbles {
            let sx = b.x + (self.phase * 0.9 + b.wobble).sin() * 0.45;
            if b.y >= base_surf_y * 2.0 && sx >= tank_l && sx <= tank_r {
                let c = if b.bright {
                    pal.surface
                } else {
                    mix(pal.water_mid, pal.bubble, clamp01(b.life * 1.4))
                };
                p.dot(sx, b.y, c);
            }
        }

        // 11. Rimless glass tank side edges & subtle corner highlight
        if p.w >= 16 {
            let y0 = base_surf_y.floor().max(0.0) as usize;
            for y in y0..p.h {
                let fy = y as f64;
                blend_px(p, 0.0, fy, pal.glass_rim, 0.52, false);
                blend_px(p, w - 1.0, fy, pal.glass_rim, 0.45, false);
            }
        }

        // 12. Stirred murky substrate silt haze on Smoke tint
        if self.k_smoke > 0.04 {
            let y0 = base_surf_y.floor().max(0.0) as usize;
            for y in y0..p.h {
                let depth = clamp01((y as f64 - base_surf_y) / (h - base_surf_y).max(1.0));
                for x in 0..p.w {
                    let cloud = noise1(
                        x as f64 * 0.17 + y as f64 * 0.42 + self.phase * 0.14,
                        self.seed + 53.0,
                    );
                    let a = self.k_smoke * (0.20 + 0.36 * depth) * (0.65 + 0.35 * cloud);
                    blend_px(p, x as f64, y as f64, pal.silt, a, false);
                }
            }
        }
    }
}

impl Scene for Aquarium {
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

        self.phase += if rest { 0.038 } else { 0.085 + work * 0.14 };
        self.current = approach(
            self.current,
            if rest { 0.04 } else { 0.18 + work * 0.82 },
            0.05,
        );

        if rest {
            // Hover serenely near the driftwood arch
            let goal_x = 0.44 + (self.phase * 0.18).sin() * 0.015;
            let goal_y = if d.tall { 0.56 } else { 0.46 };
            self.betta_nx = approach(self.betta_nx, goal_x, 0.03);
            self.betta_ny = approach(self.betta_ny, goal_y, 0.03);
            self.betta_dir = approach(self.betta_dir, 1.0, 0.05);
        } else {
            self.swim_t += 0.028 + work * 0.068;
            self.school_t += 0.022 + work * 0.072;
            let amp_x = lerp(0.16, 0.34, work);
            let amp_y = if d.tall {
                lerp(0.18, 0.34, work)
            } else {
                lerp(0.11, 0.24, work)
            };
            let target_x = 0.50 + self.swim_t.sin() * amp_x;
            let target_y = 0.46 + (self.swim_t * 2.0).sin() * amp_y;
            let dx = target_x - self.betta_nx;
            self.betta_nx = approach(self.betta_nx, target_x, 0.08);
            self.betta_ny = approach(self.betta_ny, target_y, 0.08);
            if dx.abs() > 0.002 {
                let want_dir = if dx > 0.0 { 1.0 } else { -1.0 };
                self.betta_dir = if (self.betta_dir - want_dir).abs() < 0.25 {
                    want_dir
                } else {
                    approach(self.betta_dir, want_dir, 0.18)
                };
            }
        }

        // Spawn CO2 pearling bubbles off plants + left-rim filter aeration curtain at peak
        let w = (d.columns * 2) as f64;
        let h = (d.rows * 2) as f64;
        let pearl_p = if rest { 0.025 } else { 0.14 + work * 0.55 };
        let cap = if d.tall { 64 } else { 48 };
        if self.rng.f() < pearl_p && self.bubbles.len() < cap {
            let from_left = self.rng.f() < 0.5;
            let nx = if from_left {
                0.08 + self.rng.f() * 0.26
            } else {
                0.66 + self.rng.f() * 0.26
            };
            self.bubbles.push(Bubble {
                x: nx * w,
                y: (h * (0.55 + self.rng.f() * 0.30)) * 2.0,
                vy: -(0.14 + self.rng.f() * (0.20 + work * 0.28)),
                wobble: self.rng.f() * TAU,
                life: 0.75 + self.rng.f() * 0.65,
                bright: false,
            });
        }
        // Fine filter aeration stream along left wall from level 6 -> 10
        let aer_k = smoothstep(0.45, 0.95, work);
        if !rest && self.rng.f() < aer_k * 0.85 && self.bubbles.len() < cap {
            self.bubbles.push(Bubble {
                x: 2.0 + self.rng.f() * 2.2,
                y: (h * 0.22 + self.rng.f() * h * 0.55) * 2.0,
                vy: -(0.28 + self.rng.f() * 0.42),
                wobble: self.rng.f() * TAU,
                life: 0.65 + self.rng.f() * 0.55,
                bright: true,
            });
        }

        let drift_x = if rest { 0.0 } else { self.current * 0.12 };
        for b in &mut self.bubbles {
            b.y += b.vy;
            b.x += drift_x;
            b.life -= 0.016;
        }
        self.bubbles
            .retain(|b| b.life > 0.0 && b.y >= 1.0 && b.x < w);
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
