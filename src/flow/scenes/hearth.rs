//! Hearth: cutaway artisan blacksmith forge with pumping leather bellows,
//! glowing brick coal bed, horned iron anvil, pivoting hammer throwing
//! bouncing parabolic braille sparks, Damascus blade temper shimmer, and a
//! wooden quench barrel that vents sizzling white steam after heavy heat.

use std::f64::consts::TAU;

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, finished, resting, Crew};
use crate::flow::night::MOON;
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, clamp01, hash, mix, smoothstep};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, blend_px, companion_color, custom_def, dot_line, ease_tint,
    hero_tint, lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("hearth", 38.0, |seed| Box::new(Hearth::new(seed)));

#[derive(Clone, Debug)]
struct Spark {
    x: f64, // braille dot coords
    y: f64,
    vx: f64,
    vy: f64,
    life: f64,
    max_life: f64,
    hot: bool,
}

#[derive(Clone, Debug)]
struct Ember {
    x: f64, // braille dot coords
    y: f64,
    vy: f64,
    wobble: f64,
    life: f64,
    max_life: f64,
}

#[derive(Clone, Debug)]
struct Puff {
    x: f64, // quadrant pixel coords
    y: f64,
    vx: f64,
    vy: f64,
    life: f64,
    max_life: f64,
    dark: bool,
}

#[derive(Debug)]
struct Hearth {
    ps: PixelScene,
    seed: f64,
    rng: Rng,
    crew: Crew,
    bellows_phase: f64,
    hammer_phase: f64,
    impact_flash: f64,
    heat: f64,
    peak_heat: f64,
    quench_steam: f64,
    blade_len: f64,
    sparks: Vec<Spark>,
    embers: Vec<Ember>,
    puffs: Vec<Puff>,
    k_smoke: f64,
    k_blue: f64,
    w: usize,
    h: usize,
}

struct Pal {
    wall_top: u32,
    wall_bot: u32,
    brick_alt: u32,
    rafter: u32,
    hood: u32,
    floor_top: u32,
    floor_bot: u32,
    win_sky: u32,
    iron_dark: u32,
    iron_hi: u32,
    wood_dark: u32,
    wood_hi: u32,
    leather: u32,
    banner: u32,
    banner_trim: u32,
    blade_temper: u32,
    coal_dim: u32,
    coal_hot: u32,
    flame_core: u32,
    glow_wash: u32,
    spark_hot: u32,
    spark_cool: u32,
    oil_top: u32,
    steam: u32,
    soot: u32,
}

impl Hearth {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 73.0 + 19.0),
            crew: Crew::new(4, 24.0, 32.0),
            bellows_phase: 0.0,
            hammer_phase: 0.0,
            impact_flash: 0.0,
            heat: 0.08,
            peak_heat: 0.08,
            quench_steam: 0.0,
            blade_len: 0.45,
            sparks: Vec::new(),
            embers: Vec::new(),
            puffs: Vec::new(),
            k_smoke: 0.0,
            k_blue: 0.0,
            w: 0,
            h: 0,
        }
    }

    fn reset_size(&mut self, w: usize, h: usize) {
        self.w = w;
        self.h = h;
        self.sparks.clear();
        self.embers.clear();
        self.puffs.clear();
    }

    fn palette(&self, d: &PixelDials) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let wall_hue = hue.map(|h| shift_hue(h, -26.0));
        let glow_hue = hue.map(|h| shift_hue(h, 24.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;

        let wall_top = mix(
            wash_tint(0x4e453e, wall_hue, 0.58, 0.07),
            wash_tint(0x111018, wall_hue, 0.56, 0.06),
            n,
        );
        let wall_bot = mix(
            wash_tint(0x362f29, wall_hue, 0.58, 0.07),
            wash_tint(0x09080d, wall_hue, 0.55, 0.05),
            n,
        );
        let brick_alt = mix(
            wash_tint(0x5b4f45, wall_hue, 0.55, 0.07),
            wash_tint(0x181520, wall_hue, 0.52, 0.05),
            n,
        );
        let rafter = mix(0x4f3827, 0x1a130e, n * 0.78);
        let hood = mix(
            wash_tint(0x35312e, wall_hue, 0.42, 0.04),
            0x121116,
            n * 0.75,
        );
        let floor_top = mix(
            wash_tint(0x423d38, wall_hue, 0.48, 0.05),
            0x141216,
            n * 0.78,
        );
        let floor_bot = mix(0x282420, 0x09080b, n * 0.80);
        let win_sky = mix(
            wash_tint(0x8bb6d4, wall_hue, 0.52, 0.08),
            wash_tint(0x14203b, wall_hue, 0.45, 0.06),
            n,
        );

        let iron_dark = mix(0x2d3238, 0x16191f, n * 0.65);
        let iron_hi = mix(0x6e7882, 0x454e58, n * 0.55);
        let wood_dark = mix(0x543824, 0x24170f, n * 0.72);
        let wood_hi = mix(0x825738, 0x3b2618, n * 0.68);
        let leather = mix(0x6b3f2b, 0x2e1a12, n * 0.70);

        let banner = hero_tint(mix(0xb84232, 0x8d2f24, n * 0.35), hue, 0.21);
        let banner_trim = hero_tint(mix(0xeac060, 0xc79d44, n * 0.3), glow_hue, 0.18);
        let blade_temper = hero_tint(0x62b4e6, hue, 0.20);

        // Blue tint shifts the hearth into an intense oxy-forge flame & cryo-steel palette.
        let coal_dim = mix(0x6c190e, 0x143866, b);
        let coal_hot = mix(wash_tint(0xff6b1c, glow_hue, 0.32, 0.18), 0x38b4ff, b);
        let flame_core = mix(0xfff2b8, 0xe4f8ff, b);
        let glow_wash = mix(wash_tint(0xff7e2b, glow_hue, 0.66, 0.17), 0x3cb8ff, b);
        let spark_hot = mix(0xfff6c4, 0xdcf7ff, b);
        let spark_cool = mix(wash_tint(0xff6e24, glow_hue, 0.48, 0.16), 0x4dbfff, b);
        let oil_top = mix(0x1d262b, 0x26486e, b * 0.7);

        Pal {
            wall_top: apply_tints(wall_top, s, b, 0x36393d, 0.72, 0.62),
            wall_bot: apply_tints(wall_bot, s, b, 0x26292d, 0.72, 0.62),
            brick_alt: apply_tints(brick_alt, s, b, 0x3e4146, 0.70, 0.58),
            rafter: apply_tints(rafter, s, b, 0x2b2d30, 0.65, 0.55),
            hood: apply_tints(hood, s, b, 0x232629, 0.65, 0.55),
            floor_top: apply_tints(floor_top, s, b, 0x2f3236, 0.65, 0.60),
            floor_bot: apply_tints(floor_bot, s, b, 0x1c1e21, 0.65, 0.60),
            win_sky: apply_tints(win_sky, s, b, 0x5c6269, 0.72, 0.55),
            iron_dark: apply_tints(iron_dark, s, b, 0x272a2e, 0.55, 0.55),
            iron_hi: apply_tints(iron_hi, s, b, 0x62666c, 0.50, 0.62),
            wood_dark: apply_tints(wood_dark, s, b, 0x333436, 0.62, 0.55),
            wood_hi: apply_tints(wood_hi, s, b, 0x4b4d50, 0.62, 0.55),
            leather: apply_tints(leather, s, b, 0x3d3e42, 0.65, 0.50),
            banner: apply_tints(banner, s, b, 0x64676d, 0.65, 0.72),
            banner_trim: apply_tints(banner_trim, s, b, 0x8f9298, 0.60, 0.65),
            blade_temper: apply_tints(blade_temper, s, b, 0x7b828a, 0.58, 0.72),
            coal_dim: apply_tints(coal_dim, s, b, 0x3b2a28, 0.52, 0.0),
            coal_hot: apply_tints(coal_hot, s, b, 0x8c7060, 0.52, 0.0),
            flame_core: apply_tints(flame_core, s, b, 0xc4beb6, 0.45, 0.0),
            glow_wash: apply_tints(glow_wash, s, b, 0x7a7670, 0.65, 0.0),
            spark_hot: apply_tints(spark_hot, s, b, 0xbec0c4, 0.40, 0.0),
            spark_cool: apply_tints(spark_cool, s, b, 0x807c78, 0.50, 0.0),
            oil_top: apply_tints(oil_top, s, b, 0x2a2d30, 0.55, 0.50),
            steam: mix(0xe8eef2, 0x8aa2b8, n * 0.45),
            soot: mix(0x44484d, 0x202328, n * 0.5),
        }
    }

    fn draw_bricks(&self, p: &mut Painter, pal: &Pal, y_end: usize) {
        let h_f = y_end.max(1) as f64;
        for y in 0..y_end.min(p.h) {
            let fy = y as f64 / h_f;
            let base = mix(pal.wall_top, pal.wall_bot, fy);
            let row_shift = if (y / 2) % 2 == 0 { 0 } else { 2 };
            for x in 0..p.w {
                let bx = (x + row_shift) / 4;
                let by = y / 2;
                let v = hash(bx as f64, by as f64, self.seed + 3.0);
                let col = if v > 0.74 {
                    mix(base, pal.brick_alt, 0.45)
                } else if v < 0.16 {
                    mix(base, 0x050508, 0.22)
                } else {
                    base
                };
                p.set(x as f64, y as f64, col, false);
            }
        }
    }

    fn draw_window(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        wx: f64,
        wy: f64,
        ww: f64,
        wh: f64,
    ) {
        if ww < 2.0 || wh < 2.0 {
            return;
        }
        p.rect(wx - 1.0, wy, ww + 2.0, wh + 1.0, pal.hood, false);
        p.rect(wx, wy, ww, wh, pal.win_sky, false);
        if ww >= 4.0 && wh >= 3.0 {
            // Arched corners
            p.set(wx, wy, pal.hood, false);
            p.set(wx + ww - 1.0, wy, pal.hood, false);
            // Mullion cross
            let mx = (wx + ww * 0.5).floor();
            p.rect(mx, wy, 1.0, wh, pal.iron_dark, false);
        }
        if d.night > 0.2 {
            // Crescent moon peeking through the smithy window
            let moon_x = (wx + ww - 1.5).max(wx);
            let moon_y = wy + 0.5;
            blend_px(p, moon_x, moon_y, MOON, d.night * 0.92, true);
            if ww >= 3.0 {
                p.dot(
                    wx + 1.0,
                    wy * 2.0 + 2.0,
                    mix(pal.win_sky, 0xeef4ff, d.night),
                );
            }
        } else if self.k_smoke < 0.65 && p.h >= 12 {
            // Soft dusty afternoon sunbeam shaft
            let alpha = (1.0 - d.night) * (1.0 - self.k_smoke * 0.75) * 0.14;
            let len = (wh * 2.2).min((p.h as f64 - wy - 1.0).max(0.0));
            let steps = len.ceil() as usize;
            for i in 0..steps {
                let sy = wy + wh + i as f64;
                let sx = wx - i as f64 * 0.55;
                for dx in 0..(ww.ceil() as usize) {
                    add_px(
                        p,
                        sx + dx as f64,
                        sy,
                        0xffecc2,
                        alpha * (1.0 - i as f64 / (len + 1.0)),
                    );
                }
            }
        }
    }

    fn draw_banner(&self, p: &mut Painter, pal: &Pal, bx: f64, by: f64, bw: f64, bh: f64) {
        if bw < 2.0 || bh < 2.0 {
            return;
        }
        // Horizontal wooden rod
        p.rect(bx - 0.5, by, bw + 1.0, 1.0, pal.wood_hi, true);
        // Fabric body with swallowtail bottom when tall enough
        p.rect(bx, by + 1.0, bw, (bh - 1.0).max(1.0), pal.banner, true);
        if bw >= 3.0 && bh >= 3.0 {
            let cx = (bx + bw * 0.5).floor();
            p.set(cx, by + 2.0, pal.banner_trim, true);
            if bh >= 5.0 {
                p.rect(bx, by + 1.0, bw, 1.0, pal.banner_trim, true);
                p.set(cx, by + 3.0, pal.banner_trim, true);
                // Tapered chevron bottom
                p.set(bx, by + bh - 1.0, pal.wall_bot, false);
                p.set(bx + bw - 1.0, by + bh - 1.0, pal.wall_bot, false);
            }
        } else {
            p.set(bx, by + 1.0, pal.banner_trim, true);
        }
    }

    fn draw_coal_bed(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        fx: f64,
        fw: f64,
        bed_y: f64,
        floor_y: f64,
        work: f64,
    ) {
        let base_h = (floor_y - bed_y).max(1.0);
        // Brick hearth pedestal
        p.rect(fx, bed_y, fw, base_h, pal.hood, false);
        p.rect(fx, bed_y, fw, 1.0, pal.iron_dark, false);
        if base_h >= 3.0 && fw >= 6.0 {
            // Subtle brick ash arch recess
            p.rect(
                fx + 2.0,
                bed_y + 2.0,
                (fw - 4.0).max(1.0),
                base_h - 2.0,
                pal.floor_bot,
                false,
            );
        }

        let breath = 0.5 + 0.5 * (d.t * 0.08 + self.seed).sin();
        let heat = self.heat;
        let squeeze = if work > 0.01 {
            0.5 + 0.5 * self.bellows_phase.sin()
        } else {
            0.0
        };
        let eff_heat = clamp01(heat + squeeze * work * 0.22);

        // Firelight wash across the smithy walls & rafters (dramatic at night!)
        let glow_r = (fw * (1.25 + eff_heat * 1.45) + if d.tall { 6.0 } else { 3.0 }).max(3.0);
        let glow_a = (0.14 + eff_heat * 0.42 + d.night * (0.14 + eff_heat * 0.22))
            * (1.0 - self.k_smoke * 0.5);
        let cx = fx + fw * 0.5;
        soft_orb(
            p,
            cx,
            bed_y - 1.0,
            glow_r,
            pal.glow_wash,
            glow_a,
            d.night > 0.2 || eff_heat > 0.45,
        );

        // Glowing banked coal mound
        let iw = fw.round().max(2.0) as usize;
        for i in 0..iw {
            let u = (i as f64 + 0.5) / iw as f64;
            let arch = (1.0 - (u * 2.0 - 1.0).powi(2)).max(0.0);
            let flick = 0.78 + 0.22 * (d.t * 0.24 + i as f64 * 1.9 + self.seed).sin();
            let c_k =
                clamp01((0.18 + breath * 0.14 + eff_heat * 0.85) * (0.45 + 0.55 * arch) * flick);
            let col = if c_k > 0.76 {
                mix(pal.coal_hot, pal.flame_core, (c_k - 0.76) / 0.24)
            } else {
                mix(pal.coal_dim, pal.coal_hot, c_k / 0.76)
            };
            let px = fx + i as f64;
            p.set(px, bed_y - 1.0, col, true);
            if arch > 0.45 && (eff_heat > 0.2 || p.h >= 12) {
                p.set(
                    px,
                    bed_y - 2.0,
                    mix(col, pal.flame_core, eff_heat * 0.35),
                    false,
                );
            }
        }

        // Exempt warm lamp heart inside the banked coals (survives pulsing sepia waiting!)
        let heart_col = mix(
            pal.coal_dim,
            mix(pal.coal_hot, pal.flame_core, eff_heat * 0.65),
            0.55 + breath * 0.25 + eff_heat * 0.2,
        );
        p.lamp(cx.floor(), (bed_y - 1.0).max(0.0), heart_col);

        // Active licking forge flame tongues when heating (2 -> 10)
        if eff_heat > 0.18 {
            let max_fh =
                ((p.h as f64 * if d.tall { 0.14 } else { 0.34 }) * eff_heat).clamp(1.0, 12.0);
            for i in 1..iw.saturating_sub(1).max(2) {
                if i >= iw {
                    break;
                }
                let u = (i as f64 + 0.5) / iw as f64;
                let center = (1.0 - (u * 2.0 - 1.0).powi(2)).max(0.0);
                let wave = 0.58 + 0.42 * (d.t * (0.32 + work * 0.25) + i as f64 * 2.3).sin();
                let fh = max_fh * center * wave;
                let steps = fh.ceil() as usize;
                for s_i in 0..steps {
                    let fy = s_i as f64 / fh.max(1.0);
                    let fcol = if fy < 0.35 && eff_heat > 0.5 {
                        pal.flame_core
                    } else if fy < 0.72 {
                        pal.coal_hot
                    } else {
                        pal.coal_dim
                    };
                    let sway = ((d.t * 0.22 + s_i as f64 * 0.9 + i as f64).sin() * 0.45).round();
                    blend_px(
                        p,
                        fx + i as f64 + sway,
                        bed_y - 1.5 - s_i as f64,
                        fcol,
                        (1.0 - fy * 0.65) * clamp01((eff_heat - 0.14) * 2.2),
                        false,
                    );
                }
            }
        }

        // Companions: extra iron billets / horseshoes tucked warming inside the coal bed
        for m in &self.crew.mates {
            if m.here <= 0.05 {
                continue;
            }
            let frac = 0.16 + (m.slot as f64 + 0.5) / self.crew.capacity.max(1) as f64 * 0.68;
            let bx = fx + fw * frac;
            let lift = if finished(Some(m)) {
                (1.0 - m.here) * 2.5
            } else {
                0.0
            };
            let by = (bed_y - 1.0 - lift).max(0.0);
            let mc = companion_color(m.slot, m.seed);
            let rod_col = if failed(Some(m)) {
                0x52565c
            } else if m.waiting {
                if beckon(m, d.t) {
                    0xffe882
                } else {
                    mix(mc, pal.coal_dim, 0.55)
                }
            } else if resting(Some(m)) {
                mix(pal.coal_dim, mc, 0.42)
            } else {
                mix(
                    mc,
                    pal.flame_core,
                    0.28 + 0.18 * (d.t * 0.25 + m.slot as f64).sin(),
                )
            };
            // Iron handle rod protruding diagonally from the coal bed + glowing tip
            p.set(bx, by, rod_col, true);
            if m.waiting && beckon(m, d.t) {
                p.lamp(bx, by, 0xffe882);
                p.dot(bx, (by - 1.0).max(0.0) * 2.0, 0xfff5b0);
            } else if finished(Some(m)) {
                p.dot(bx, (by - 0.8).max(0.0) * 2.0, mc);
            } else if failed(Some(m)) {
                p.dot(bx, (by - 1.0).max(0.0) * 2.0, 0x6f737a);
            }
            if bed_y + 1.0 < floor_y {
                p.set(
                    bx + 0.6,
                    bed_y,
                    mix(pal.iron_hi, rod_col, 0.25 * m.here),
                    true,
                );
            }
        }
    }

    fn draw_anvil_and_hammer(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        ax: f64,
        aw: f64,
        floor_y: f64,
        work: f64,
    ) {
        let stump_h = if p.h >= 16 {
            3.0
        } else if p.h >= 10 {
            2.0
        } else {
            1.0
        };
        let anvil_y = (floor_y - stump_h - if p.h >= 12 { 3.0 } else { 2.0 }).max(1.0);
        let stump_w = (aw * 0.58).max(2.0);
        let stump_x = ax + (aw - stump_w) * 0.5;

        // Oak stump
        p.rect(
            stump_x,
            floor_y - stump_h,
            stump_w,
            stump_h,
            pal.wood_dark,
            false,
        );
        p.rect(stump_x, floor_y - stump_h, 1.0, stump_h, pal.wood_hi, false);

        // Horned iron anvil: base, waist, broad face, tapered right horn
        let base_y = floor_y - stump_h - 1.0;
        p.rect(stump_x, base_y, stump_w, 1.0, pal.iron_dark, true);
        if p.h >= 12 {
            p.rect(
                stump_x + 1.0,
                base_y - 1.0,
                (stump_w - 2.0).max(2.0),
                1.0,
                pal.iron_dark,
                true,
            );
        }
        p.rect(ax, anvil_y, (aw * 0.78).max(2.0), 1.0, pal.iron_hi, true);
        // Tapered pointed horn extending right
        p.rect(
            ax + aw * 0.72,
            anvil_y,
            (aw * 0.32).max(1.0),
            1.0,
            mix(pal.iron_hi, pal.iron_dark, 0.35),
            true,
        );
        if self.k_blue > 0.25 {
            // Cryo-frost glint on anvil face
            blend_px(p, ax + 1.0, anvil_y, 0xd8f4ff, self.k_blue * 0.65, true);
        }

        // Glowing billet / elongating Damascus steel blade on anvil face
        let b_max = (aw * 0.84).max(2.0);
        let bw = (b_max * lerp(0.55, 1.0, self.blade_len)).max(2.0);
        let bx = ax + (aw * 0.75 - bw) * 0.45;
        let by = (anvil_y - 1.0).max(0.0);
        let b_steps = bw.round().max(2.0) as usize;
        for i in 0..b_steps {
            let u = i as f64 / (b_steps.saturating_sub(1).max(1) as f64);
            // Undulating Damascus oxide temper bands tinted with session hue
            let damascus = 0.5 + 0.5 * (u * 9.0 + d.t * 0.05 + self.seed).sin();
            let cool_steel = mix(pal.blade_temper, pal.iron_hi, 0.28 + 0.35 * damascus);
            let hot_core = mix(
                pal.coal_hot,
                pal.flame_core,
                clamp01(self.heat * 0.9 + self.impact_flash * 0.5),
            );
            let heat_band = clamp01(self.heat * (0.42 + 0.58 * (1.0 - (u - 0.5).abs() * 1.4)));
            // Keep Damascus temper shimmer clearly visible along the blade even at peak heat!
            let col = mix(cool_steel, hot_core, heat_band * 0.68);
            p.set(bx + i as f64, by, col, true);
        }

        // Brief bright impact flash on hammer strike
        if self.impact_flash > 0.04 {
            soft_orb(
                p,
                bx + bw * 0.5,
                by,
                3.5 + self.impact_flash * 3.5,
                pal.spark_hot,
                self.impact_flash * 0.65,
                true,
            );
        }

        // Pivoting blacksmith hammer (flat & resting at idle; rhythmic strike cycle while working)
        let strike_x = bx + bw * 0.48;
        if work <= 0.01 && self.ps.dials.at_rest() {
            // Resting quietly flat on the anvil heel
            let hx = ax + 0.5;
            p.set(hx, by, pal.iron_hi, true);
            p.set(hx + 1.0, by, pal.iron_dark, true);
            dot_line(
                p,
                hx + 1.5,
                by * 2.0 + 1.0,
                (hx + 4.5).min((p.dw.saturating_sub(1)) as f64),
                by * 2.0 + 1.0,
                pal.wood_hi,
            );
        } else {
            // 0.0..0.62 smooth lift up; 0.62..0.78 fast swing down; 0.78..1.0 tiny impact rebound
            let ph = self.hammer_phase;
            let lift = if ph < 0.62 {
                smoothstep(0.0, 0.62, ph)
            } else if ph < 0.78 {
                1.0 - smoothstep(0.62, 0.78, ph).powf(0.55)
            } else {
                ((ph - 0.78) / 0.22 * std::f64::consts::PI).sin() * 0.22
            };
            let swing_h = (3.5 + if p.h >= 14 { 3.0 } else { 1.0 }) * (0.45 + 0.55 * work);
            let head_y = (by - 0.6 - lift * swing_h).max(0.5);
            let head_x = strike_x + lift * 1.4;
            let pivot_x = (strike_x + aw * 0.62).min((p.w.saturating_sub(1)) as f64);
            let pivot_y = (by - 1.2).max(1.0);
            dot_line(p, pivot_x, pivot_y * 2.0, head_x, head_y * 2.0, pal.wood_hi);
            p.set(head_x - 0.5, head_y, pal.iron_hi, true);
            p.set(head_x + 0.5, head_y, pal.iron_dark, true);
            if p.h >= 14 {
                p.set(head_x - 0.5, head_y - 0.8, pal.iron_hi, true);
            }
        }
    }

    fn draw_barrel(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        qx: f64,
        qw: f64,
        floor_y: f64,
    ) {
        let qh = if p.h >= 16 {
            5.0
        } else if p.h >= 10 {
            4.0
        } else {
            2.0
        };
        let qy = (floor_y - qh).max(1.0);
        p.rect(qx, qy, qw, qh, pal.wood_dark, false);
        if qw >= 3.0 {
            p.rect(qx + 1.0, qy, (qw - 2.0).max(1.0), qh, pal.wood_hi, false);
        }
        // Iron barrel hoop bands
        p.rect(qx, qy + (qh - 1.0).min(1.0), qw, 1.0, pal.iron_dark, false);
        if qh >= 4.0 {
            p.rect(qx, floor_y - 1.0, qw, 1.0, pal.iron_dark, false);
        }
        // Calm shimmering oil/water rim
        p.rect(qx, qy, qw, 1.0, pal.oil_top, true);
        let glint = 0.4 + 0.4 * (d.t * 0.06 + self.seed).sin();
        let sheen_col = if self.quench_steam > 0.1 {
            pal.steam
        } else if self.k_blue > 0.25 {
            0xbceeff
        } else {
            mix(pal.oil_top, pal.glow_wash, 0.35 * self.heat + 0.15 * glint)
        };
        p.set(qx + (qw * 0.5).floor(), qy, sheen_col, true);
    }

    fn draw_bellows(&self, p: &mut Painter, pal: &Pal, bx: f64, bw: f64, bed_y: f64, work: f64) {
        if bw < 2.0 {
            return;
        }
        let open = if work > 0.01 {
            0.25 + 0.75 * (0.5 + 0.5 * self.bellows_phase.sin())
        } else {
            0.12 // Flat resting bellows at idle
        };
        let lift = open * if p.h >= 14 { 2.8 } else { 1.4 };
        let base_y = (bed_y - 0.5).max(1.0);
        // Wooden bottom paddle + leather wedge rising to the left
        let steps = bw.round().max(2.0) as usize;
        for i in 0..steps {
            let f = 1.0 - i as f64 / (steps as f64);
            let top_y = (base_y - f * lift).max(0.0);
            let px = bx + i as f64;
            for yy in
                (top_y.floor() as usize)..=(base_y.floor() as usize).min(p.h.saturating_sub(1))
            {
                let c = if yy == top_y.floor() as usize || yy == base_y.floor() as usize {
                    pal.wood_hi
                } else {
                    pal.leather
                };
                p.set(px, yy as f64, c, false);
            }
        }
        // Iron tuyere nozzle feeding forge coals
        p.set(bx + bw, base_y, pal.iron_hi, true);
    }

    fn draw_particles(&self, p: &mut Painter, pal: &Pal) {
        // Soft steam & coal soot puffs
        for pf in &self.puffs {
            let k = clamp01(pf.life / pf.max_life.max(0.01));
            let col = if pf.dark { pal.soot } else { pal.steam };
            let alpha = (if pf.dark { 0.52 } else { 0.48 }) * k * (1.2 - k * 0.5).min(1.0);
            blend_px(p, pf.x, pf.y, col, alpha, false);
            if !pf.dark && k > 0.35 {
                p.dot(pf.x, pf.y * 2.0, mix(col, 0xffffff, 0.25));
            } else if pf.dark && k > 0.4 {
                p.dot(pf.x, pf.y * 2.0, col);
            }
        }

        // Rising forge & chimney embers
        for em in &self.embers {
            let k = clamp01(em.life / em.max_life.max(0.01));
            let col = if k > 0.55 {
                pal.spark_hot
            } else {
                mix(pal.coal_dim, pal.spark_cool, k / 0.55)
            };
            p.dot(em.x, em.y, col);
        }

        // Bouncing parabolic anvil hammer sparks (drawn last so bright dots win dot_color!)
        for sp in &self.sparks {
            let k = clamp01(sp.life / sp.max_life.max(0.01));
            let col = if sp.hot && k > 0.45 {
                pal.spark_hot
            } else {
                mix(pal.coal_dim, pal.spark_cool, k)
            };
            p.dot(sp.x, sp.y, col);
        }
    }

    fn render_band(&self, p: &mut Painter, d: &PixelDials, pal: &Pal, work: f64) {
        let w = p.w as f64;
        let h = p.h as f64;
        let floor_h = if p.h >= 16 { 2 } else { 1 };
        let floor_y = p.h.saturating_sub(floor_h).max(2);
        let floor_yf = floor_y as f64;

        // 1. Stone masonry wall
        self.draw_bricks(p, pal, floor_y);

        // 2. Timber rafters along ceiling
        if p.h >= 10 {
            p.rect(0.0, 0.0, w, 1.0, pal.rafter, false);
            let beam_step = (p.w / 4).max(7);
            for bx in (2..p.w).step_by(beam_step) {
                p.set(bx as f64, 1.0, pal.rafter, false);
            }
        }

        // 3. Layout anchors: bellows + forge + anvil + quench barrel side-by-side
        let compact = p.w < 20;
        let fx = if compact { 1.0 } else { (w * 0.16).round() };
        let fw = if compact {
            (w * 0.30).max(3.0)
        } else {
            (w * 0.25).clamp(4.0, 26.0)
        };
        let bed_y = (floor_yf - if p.h >= 14 { 3.0 } else { 2.0 }).max(2.0);

        // Tapered brick chimney hood over forge
        if p.h >= 8 && fw >= 4.0 {
            let hood_bot = (bed_y - (h * 0.42).clamp(2.0, 6.0)).max(1.0);
            let steps = hood_bot.ceil() as usize;
            for yy in 0..steps {
                let fy = yy as f64 / hood_bot.max(1.0);
                let hw = lerp(fw * 0.46, fw + 2.0, fy);
                let hx = fx + (fw - hw) * 0.5;
                p.rect(hx, yy as f64, hw, 1.0, pal.hood, false);
            }
        }

        // Arched window (daylight shaft / night moon!)
        if p.w >= 18 && p.h >= 8 {
            let ww = if p.w >= 48 {
                5.0
            } else if p.w >= 28 {
                4.0
            } else {
                2.0
            };
            let wh = if p.h >= 16 {
                5.0
            } else if p.h >= 10 {
                3.0
            } else {
                2.0
            };
            let wx = (w * 0.80).round().min((w - ww - 1.0).max(1.0));
            let wy = if p.h >= 12 { 2.0 } else { 1.0 };
            self.draw_window(p, d, pal, wx, wy, ww, wh);
        }

        // Hanging guild banner showing bold session hue
        let ban_x = (fx + fw + (w * 0.05)).round().min((w - 3.0).max(1.0));
        let ban_w = if p.w >= 40 {
            4.0
        } else if p.w >= 24 {
            3.0
        } else {
            2.0
        };
        let ban_h = if p.h >= 16 {
            6.0
        } else if p.h >= 10 {
            4.0
        } else {
            2.0
        };
        let ban_y = if p.h >= 12 { 1.0 } else { 0.0 };
        self.draw_banner(p, pal, ban_x, ban_y, ban_w, ban_h);

        // Stone floor
        for y in floor_y..p.h {
            let col = if y == floor_y {
                pal.floor_top
            } else {
                pal.floor_bot
            };
            p.rect(0.0, y as f64, w, 1.0, col, false);
        }

        // Bellows feeding the forge from the left
        if !compact {
            let bw = (fx - 1.0).clamp(2.0, 9.0);
            self.draw_bellows(p, pal, (fx - bw - 0.5).max(0.0), bw, bed_y, work);
        }

        // Glowing forge hearth + companion billets warming in coal bed
        self.draw_coal_bed(p, d, pal, fx, fw, bed_y, floor_yf, work);

        // Horned anvil, Damascus blade, and pivoting hammer
        let ax = (w * 0.50).round();
        let aw = (w * 0.24).clamp(3.0, 18.0);
        self.draw_anvil_and_hammer(p, d, pal, ax, aw, floor_yf, work);

        // Wooden quench barrel on the right
        let qx = (w * 0.82).round().min((w - 2.0).max(1.0));
        let qw = (w - qx - 1.0).clamp(2.0, 9.0);
        if p.w >= 14 {
            self.draw_barrel(p, d, pal, qx, qw, floor_yf);
        }

        // Smoke tint soot bank rolling under ceiling hood
        if self.k_smoke > 0.08 {
            let cap_h = (h * 0.34 * self.k_smoke).ceil().max(1.0) as usize;
            for y in 0..cap_h.min(floor_y) {
                let fy = 1.0 - y as f64 / cap_h.max(1) as f64;
                for x in 0..p.w {
                    let billow = 0.6 + 0.4 * (x as f64 * 0.25 + d.t * 0.07 + y as f64).sin();
                    blend_px(
                        p,
                        x as f64,
                        y as f64,
                        pal.soot,
                        self.k_smoke * fy * billow * 0.62,
                        false,
                    );
                }
            }
        }

        self.draw_particles(p, pal);
    }

    fn render_tall(&self, p: &mut Painter, d: &PixelDials, pal: &Pal, work: f64) {
        let w = p.w as f64;
        let h = p.h as f64;
        let floor_y = p.h.saturating_sub(3).max(4);
        let floor_yf = floor_y as f64;

        // 1. Stone smithy wall
        self.draw_bricks(p, pal, floor_y);

        // 2. Towering tapered cutaway brick chimney occupying upper ~62%
        let hearth_y = (h * 0.64).round().clamp(4.0, (floor_yf - 4.0).max(4.0));
        let flue_top_w = (w * 0.24).max(4.0);
        let flue_bot_w = (w * 0.62).max(8.0);
        for y in 0..(hearth_y as usize).min(p.h) {
            let fy = y as f64 / hearth_y.max(1.0);
            let outer_w = lerp(flue_top_w + 4.0, flue_bot_w + 4.0, fy.powf(1.25));
            let inner_w = (outer_w - 4.0).max(2.0);
            let ox = (w - outer_w) * 0.5;
            let ix = (w - inner_w) * 0.5;
            p.rect(ox, y as f64, outer_w, 1.0, pal.hood, false);
            // Warm glowing flue interior fading upward
            let flue_glow = mix(
                0x09080c,
                pal.glow_wash,
                fy.powf(2.2) * (0.22 + self.heat * 0.55),
            );
            p.rect(ix, y as f64, inner_w, 1.0, flue_glow, false);
        }

        // Flanking upper window & guild banner beside the tapered chimney
        if p.w >= 24 && hearth_y >= 14.0 {
            self.draw_window(p, d, pal, w - 7.0, 4.0, 5.0, 6.0);
            self.draw_banner(p, pal, 2.0, 4.0, 5.0, 10.0);
        }

        // 3. Stone floor
        for y in floor_y..p.h {
            let col = if y == floor_y {
                pal.floor_top
            } else {
                pal.floor_bot
            };
            p.rect(0.0, y as f64, w, 1.0, col, false);
        }

        // 4. Grand arched forge hearth & pumping side bellows
        let fw = (w * 0.52).clamp(6.0, 26.0);
        let fx = (w - fw) * 0.5;
        let forge_base = (hearth_y + 6.0).min(floor_yf - 5.0).max(hearth_y + 1.0);
        self.draw_bellows(
            p,
            pal,
            (fx - 6.0).max(1.0),
            (fx - 1.0).clamp(2.0, 6.0),
            hearth_y,
            work,
        );
        self.draw_coal_bed(p, d, pal, fx, fw, hearth_y, forge_base, work);

        // 5. Foreground anvil + pivoting hammer + quench barrel at base
        let ax = (w * 0.14).round();
        let aw = (w * 0.44).clamp(5.0, 20.0);
        self.draw_anvil_and_hammer(p, d, pal, ax, aw, floor_yf, work);

        let qx = (w * 0.70).round();
        let qw = (w * 0.22).clamp(3.0, 10.0);
        self.draw_barrel(p, d, pal, qx, qw, floor_yf);

        self.draw_particles(p, pal);
    }

    fn render(&self, p: &mut Painter, d: &PixelDials) {
        let work = work_factor(&self.ps.dials, d.level);
        let pal = self.palette(d);
        if d.tall {
            self.render_tall(p, d, &pal, work);
        } else {
            self.render_band(p, d, &pal, work);
        }
    }
}

impl Scene for Hearth {
    fn dials(&mut self) -> &mut Dials {
        &mut self.ps.dials
    }

    fn ensure(&mut self, columns: usize, rows: usize) {
        let changed = self.ps.ensure(columns, rows);
        let (w, h) = (columns * 2, rows * 2);
        if changed || w != self.w || h != self.h {
            self.reset_size(w, h);
        }
    }

    fn step(&mut self) {
        let d = self.ps.step();
        let (w, h) = (d.columns * 2, d.rows * 2);
        if w != self.w || h != self.h {
            self.reset_size(w, h);
        }
        let dw = (d.columns * 2) as f64;
        let dh = (d.rows * 4) as f64;
        let wf = w as f64;
        let hf = h as f64;

        let work = work_factor(&self.ps.dials, d.level);
        self.crew
            .update(&self.ps.dials.agents, self.ps.dials.coverage_boost);
        self.k_smoke = ease_tint(self.k_smoke, d.tint == Tint::Smoke);
        self.k_blue = ease_tint(self.k_blue, d.tint == Tint::Blue);

        let rest = self.ps.dials.at_rest();
        let target_heat = if rest { 0.08 } else { 0.22 + work * 0.78 };
        self.heat = approach(self.heat, target_heat, if rest { 0.04 } else { 0.06 });

        // Detect cooling down from heavy forging to trigger a sizzling white quench plume!
        if self.heat > self.peak_heat {
            self.peak_heat = self.heat;
        } else if self.peak_heat > 0.58 && self.heat < self.peak_heat - 0.16 {
            self.quench_steam = 1.0;
            self.peak_heat = self.heat;
            self.blade_len = 0.42;
        }
        self.quench_steam = (self.quench_steam - 0.016).max(0.0);
        self.impact_flash = (self.impact_flash - 0.14).max(0.0);

        let floor_h = if d.tall {
            3
        } else if h >= 16 {
            2
        } else {
            1
        };
        let floor_yf = h.saturating_sub(floor_h).max(2) as f64;
        let floor_dy = floor_yf * 2.0 - 0.5;

        let (forge_cx, forge_bed_y, anvil_cx, anvil_by, barrel_cx, barrel_top_y) = if d.tall {
            let hy = (hf * 0.64).round().clamp(4.0, (floor_yf - 4.0).max(4.0));
            (
                wf * 0.5,
                hy,
                wf * 0.34,
                floor_yf - 5.0,
                wf * 0.81,
                floor_yf - 5.0,
            )
        } else {
            let fx = if w < 20 { 1.0 } else { (wf * 0.16).round() };
            let fw = if w < 20 {
                (wf * 0.30).max(3.0)
            } else {
                (wf * 0.25).clamp(4.0, 26.0)
            };
            let by = (floor_yf - if h >= 14 { 3.0 } else { 2.0 }).max(2.0);
            let ay = (floor_yf
                - if h >= 16 {
                    6.0
                } else if h >= 12 {
                    5.0
                } else {
                    3.0
                })
            .max(1.0);
            let qy = (floor_yf
                - if h >= 16 {
                    5.0
                } else if h >= 10 {
                    4.0
                } else {
                    2.0
                })
            .max(1.0);
            (fx + fw * 0.5, by, wf * 0.60, ay, wf * 0.88, qy)
        };

        if !rest {
            // Pump bellows & advance hammer cadence
            self.bellows_phase = (self.bellows_phase + 0.09 + work * 0.18) % TAU;
            let prev_ph = self.hammer_phase;
            self.hammer_phase = (self.hammer_phase + 0.022 + work * 0.056) % 1.0;

            // Hammer strikes billet at phase ~0.78 -> burst of bouncing parabolic sparks!
            if prev_ph < 0.78 && self.hammer_phase >= 0.78 {
                self.impact_flash = 0.55 + work * 0.45;
                self.blade_len = (self.blade_len + 0.04 + work * 0.05).min(1.0);
                if self.blade_len >= 0.99 && work > 0.78 {
                    self.quench_steam = self.quench_steam.max(0.75);
                    self.blade_len = 0.42;
                }
                let burst = (4.0 + work * 16.0).round() as usize;
                let cap = 72;
                for _ in 0..burst {
                    if self.sparks.len() >= cap {
                        break;
                    }
                    let ang = -0.25 - self.rng.f() * (std::f64::consts::PI - 0.5);
                    let spd = 0.35 + self.rng.f() * (0.85 + work * 1.15);
                    self.sparks.push(Spark {
                        x: anvil_cx + (self.rng.f() - 0.5) * 2.0,
                        y: anvil_by * 2.0,
                        vx: ang.cos() * spd * 1.15,
                        vy: ang.sin() * spd * 1.05,
                        life: 16.0 + self.rng.f() * 24.0,
                        max_life: 40.0,
                        hot: self.rng.f() < 0.48 + work * 0.35,
                    });
                }
            }
        } else {
            self.hammer_phase = approach(self.hammer_phase, 0.0, 0.15);
            self.bellows_phase = approach(self.bellows_phase, 0.0, 0.12);
        }

        // Spawn gentle coal embers (very sparse tiny breath at idle; rising shower in chimney when working)
        let ember_rate = if rest {
            0.035
        } else {
            0.14 + work * if d.tall { 0.68 } else { 0.44 }
        };
        let max_embers = if d.tall { 56 } else { 26 };
        if self.embers.len() < max_embers && self.rng.f() < ember_rate {
            self.embers.push(Ember {
                x: forge_cx + (self.rng.f() - 0.5) * (wf * if d.tall { 0.32 } else { 0.18 }),
                y: (forge_bed_y - 1.2) * 2.0,
                vy: -(0.14 + self.rng.f() * (0.22 + work * 0.42)),
                wobble: self.rng.f() * TAU,
                life: if d.tall {
                    50.0 + self.rng.f() * 75.0
                } else {
                    18.0 + self.rng.f() * 26.0
                },
                max_life: if d.tall { 125.0 } else { 44.0 },
            });
        }

        // Spawn white quench steam plume above the barrel
        if self.quench_steam > 0.05
            && w >= 14
            && self.puffs.len() < 28
            && self.rng.f() < self.quench_steam * 0.55
        {
            self.puffs.push(Puff {
                x: barrel_cx + (self.rng.f() - 0.5) * 2.4,
                y: barrel_top_y - 0.5,
                vx: (self.rng.f() - 0.5) * 0.16,
                vy: -(0.16 + self.rng.f() * 0.24),
                life: 18.0 + self.rng.f() * 20.0,
                max_life: 38.0,
                dark: false,
            });
        }

        // Spawn dark coal soot puffs under Smoke tint
        if self.k_smoke > 0.15 && self.puffs.len() < 32 && self.rng.f() < self.k_smoke * 0.38 {
            self.puffs.push(Puff {
                x: forge_cx + (self.rng.f() - 0.5) * 4.0,
                y: (forge_bed_y - 2.0).max(1.0),
                vx: (self.rng.f() - 0.42) * 0.22,
                vy: -(0.12 + self.rng.f() * 0.18),
                life: 24.0 + self.rng.f() * 22.0,
                max_life: 46.0,
                dark: true,
            });
        }

        // Step parabolic bouncing sparks
        for sp in &mut self.sparks {
            sp.x += sp.vx;
            sp.y += sp.vy;
            sp.vy += 0.095; // gravity
            sp.vx *= 0.985;
            if sp.y >= floor_dy && sp.vy > 0.0 {
                sp.y = floor_dy;
                sp.vy = -sp.vy * 0.46;
                sp.vx *= 0.74;
                sp.hot = false;
            }
            sp.life -= 1.0;
        }
        self.sparks
            .retain(|sp| sp.life > 0.0 && sp.x >= -1.0 && sp.x <= dw + 1.0 && sp.y <= dh + 2.0);

        // Step rising embers
        for em in &mut self.embers {
            em.wobble += 0.14;
            em.y += em.vy;
            em.x += em.wobble.sin() * 0.18;
            if d.tall {
                // Keep embers drawn smoothly inside tapered chimney shaft
                let fy = clamp01((em.y * 0.5) / forge_bed_y.max(1.0));
                let half = lerp(wf * 0.10, wf * 0.28, fy).max(1.2);
                em.x = em.x.clamp(wf * 0.5 - half, wf * 0.5 + half);
            }
            em.life -= 1.0;
        }
        self.embers.retain(|em| em.life > 0.0 && em.y >= -1.0);

        // Step steam & soot puffs
        for pf in &mut self.puffs {
            pf.x += pf.vx + (d.t * 0.08 + pf.y).sin() * 0.06;
            pf.y += pf.vy;
            pf.life -= 1.0;
        }
        self.puffs.retain(|pf| pf.life > 0.0 && pf.y >= -1.0);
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
