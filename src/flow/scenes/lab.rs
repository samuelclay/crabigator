//! Lab: retro-futuristic chemistry bench with a round-bottom boiling flask,
//! Bunsen burner, helical glass Liebig condenser dripping glowing droplets
//! into an Erlenmeyer receiver, and a side test-tube rack where each subagent
//! claims its own foaming, color-coded tube.

use std::f64::consts::{PI, TAU};

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, finished, resting, Crew};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{clamp01, hash1, mix, noise1, smoothstep};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, blend_px, companion_color, custom_def, dot_line, ease_tint,
    hero_tint, lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("lab", 152.0, |seed| Box::new(Lab::new(seed)));

#[derive(Clone, Debug)]
struct DropBead {
    /// 0.0..1.0 along condenser coil, >1.0 falling vertically into receiver.
    prog: f64,
    speed: f64,
}

#[derive(Clone, Debug)]
struct Fume {
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    life: f64,
    smoke: bool,
}

#[derive(Debug)]
struct Lab {
    ps: PixelScene,
    seed: f64,
    rng: Rng,
    crew: Crew,
    boil_t: f64,
    recv_fill: f64,
    ripple_k: f64,
    ladder_y: f64,
    k_smoke: f64,
    k_blue: f64,
    drops: Vec<DropBead>,
    fumes: Vec<Fume>,
}

struct Pal {
    wall_top: u32,
    wall_bot: u32,
    tile_line: u32,
    bench: u32,
    bench_edge: u32,
    rack: u32,
    glass: u32,
    glass_hi: u32,
    liquid: u32,
    liquid_hi: u32,
    liquid_dark: u32,
    brass: u32,
    flame_core: u32,
    flame_out: u32,
    vapor: u32,
    spark: u32,
    frost: u32,
}

impl Lab {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 41.0 + 9.0),
            crew: Crew::new(4, 26.0, 34.0),
            boil_t: seed * 1.3,
            recv_fill: 0.35,
            ripple_k: 0.0,
            ladder_y: 0.0,
            k_smoke: 0.0,
            k_blue: 0.0,
            drops: Vec::new(),
            fumes: Vec::new(),
        }
    }

    fn palette(&self, d: &PixelDials) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let wall_hue = hue.map(|h| shift_hue(h, -28.0));
        let glass_hue = hue.map(|h| shift_hue(h, 24.0));
        let n = d.night;

        let wall_top = mix(
            wash_tint(0x2d3a4a, wall_hue, 0.58, 0.07),
            wash_tint(0x090d16, wall_hue, 0.42, 0.04),
            n,
        );
        let wall_bot = mix(
            wash_tint(0x3f4f63, wall_hue, 0.56, 0.07),
            wash_tint(0x101726, wall_hue, 0.44, 0.05),
            n,
        );
        let tile_line = mix(wall_top, 0x05070c, 0.32);

        let bench = mix(
            wash_tint(0x4a3b31, wall_hue, 0.25, 0.03),
            0x161210,
            n * 0.78,
        );
        let bench_edge = mix(
            wash_tint(0x6e594a, wall_hue, 0.22, 0.03),
            0x26201c,
            n * 0.75,
        );
        let rack = mix(0x7a5738, 0x322316, n * 0.7);

        let liq = hero_tint(0x2ae39a, hue, 0.21);
        let liq_hi = mix(liq, 0xf2fff8, 0.52);
        let liq_dark = mix(liq, 0x071814, 0.48);

        let glass = wash_tint(mix(0xaec8d9, 0x627c96, n * 0.65), glass_hue, 0.32, 0.04);
        let glass_hi = mix(0xe8f6ff, 0x9ec8e8, n * 0.45);

        let s = self.k_smoke;
        let b = self.k_blue;
        Pal {
            wall_top: apply_tints(wall_top, s, b, 0x35353c, 0.7, 0.65),
            wall_bot: apply_tints(wall_bot, s, b, 0x47464f, 0.7, 0.65),
            tile_line: apply_tints(tile_line, s, b, 0x26262c, 0.7, 0.65),
            bench: apply_tints(bench, s, b, 0x2e2e32, 0.55, 0.5),
            bench_edge: apply_tints(bench_edge, s, b, 0x48484f, 0.55, 0.5),
            rack: apply_tints(rack, s, b, 0x454143, 0.55, 0.45),
            glass: apply_tints(glass, s, b, 0x7d8088, 0.5, 0.45),
            glass_hi: apply_tints(glass_hi, s, b, 0xb2b6be, 0.45, 0.3),
            liquid: apply_tints(liq, s, b, 0x6e6978, 0.72, 0.85),
            liquid_hi: apply_tints(liq_hi, s, b, 0xa29dac, 0.68, 0.75),
            liquid_dark: apply_tints(liq_dark, s, b, 0x3d3a44, 0.72, 0.85),
            brass: mix(0xc49a45, 0x634d22, n * 0.6),
            flame_core: if b > 0.15 { 0x9ceeff } else { 0xfff3b8 },
            flame_out: if b > 0.15 { 0x2a8eff } else { 0xff8b24 },
            vapor: apply_tints(mix(liq_hi, 0xeef8ff, 0.4), s, b, 0x867e92, 0.75, 0.65),
            spark: if b > 0.15 {
                0x8ae8ff
            } else {
                mix(liq_hi, 0xfff8d6, 0.6)
            },
            frost: 0xbceeff,
        }
    }

    fn draw_backdrop(&self, p: &mut Painter, pal: &Pal, bench_y: usize) {
        let bh = bench_y.max(1) as f64;
        for y in 0..bench_y {
            let fy = y as f64 / bh;
            let row = mix(pal.wall_top, pal.wall_bot, fy);
            let h_seam = p.h >= 14 && y % 4 == 0;
            for x in 0..p.w {
                let v_seam = p.w >= 40 && x % 8 == 0;
                let c = if h_seam || v_seam {
                    mix(row, pal.tile_line, 0.42)
                } else {
                    row
                };
                p.set(x as f64, y as f64, c, false);
            }
        }
        for y in bench_y..p.h {
            let c = if y == bench_y {
                pal.bench_edge
            } else {
                pal.bench
            };
            for x in 0..p.w {
                p.set(x as f64, y as f64, c, false);
            }
        }
    }

    fn draw_round_flask(
        &self,
        p: &mut Painter,
        pal: &Pal,
        cx: f64,
        cy: f64,
        rx: f64,
        ry: f64,
        fill: f64,
        work: f64,
        d: &PixelDials,
    ) {
        // Ambient bounce glow (extra luminous in dark night lab!)
        let breathe = 0.85 + 0.15 * (d.t * 0.065 + self.seed).sin();
        let glow_a = (0.14 + 0.28 * d.night + work * 0.20) * breathe * (1.0 - self.k_smoke * 0.5);
        soft_orb(p, cx, cy, rx * 2.25, pal.liquid, glow_a, true);

        let liq_top = cy + ry - (ry * 2.0 * clamp01(fill));
        let x0 = (cx - rx - 1.0).floor().max(0.0) as usize;
        let x1 = ((cx + rx + 1.0).ceil() as usize).min(p.w);
        let y0 = (cy - ry - 1.0).floor().max(0.0) as usize;
        let y1 = ((cy + ry + 1.0).ceil() as usize).min(p.h);
        for y in y0..y1 {
            let yf = y as f64;
            let dy = (yf - cy) / ry.max(0.7);
            for x in x0..x1 {
                let xf = x as f64;
                let dx = (xf - cx) / rx.max(1.0);
                let dist = (dx * dx + dy * dy).sqrt();
                if dist <= 1.08 {
                    let wave = (xf * 0.75 + self.boil_t * 2.2).sin() * (0.04 + work * 0.42);
                    if dist > 0.76 {
                        let hi = dx < -0.25 && dy < 0.25;
                        let rim = if self.k_blue > 0.25 && dy > 0.1 {
                            mix(pal.glass, pal.frost, self.k_blue * 0.7)
                        } else if hi {
                            pal.glass_hi
                        } else {
                            pal.glass
                        };
                        blend_px(p, xf, yf, rim, 0.85, true);
                    } else if yf >= liq_top + wave {
                        let df = clamp01((yf - liq_top) / (ry * 1.4).max(0.5));
                        let swirl = 0.5 + 0.5 * (dx * 3.0 + dy * 2.5 - self.boil_t * 1.6).sin();
                        let c = if (yf - (liq_top + wave)).abs() < 0.75 {
                            pal.liquid_hi
                        } else {
                            mix(pal.liquid, pal.liquid_dark, df * 0.65 - swirl * 0.18 * work)
                        };
                        if d.night > 0.4 && dist < 0.35 && dy > 0.0 {
                            p.lamp(xf, yf, mix(c, pal.liquid_hi, 0.28 * breathe));
                        } else {
                            p.set(xf, yf, c, true);
                        }
                    } else {
                        // Tinted glass interior vapor sheen
                        let va = 0.14 + work * 0.22;
                        blend_px(p, xf, yf, mix(pal.glass, pal.vapor, work * 0.6), va, false);
                    }
                }
            }
        }
        // Flask neck
        let neck_w = (rx * 0.42).clamp(1.2, 2.5).round();
        let neck_h = (ry * 0.72).clamp(1.0, 3.0).ceil();
        let ny0 = (cy - ry - neck_h + 0.3).max(0.0);
        for ny in (ny0 as usize)..((cy - ry + 0.6).ceil() as usize).min(p.h) {
            p.set(cx - neck_w * 0.6, ny as f64, pal.glass_hi, true);
            p.set(cx + neck_w * 0.6, ny as f64, pal.glass, true);
        }
        // Boiling internal bubbles (braille dots)
        let n_bub = if self.ps.dials.at_rest() {
            1
        } else {
            2 + (work * 7.0) as usize
        };
        for i in 0..n_bub {
            let fi = i as f64;
            let prog = (self.boil_t * (0.28 + work * 0.55) + hash1(fi * 17.0 + self.seed)) % 1.0;
            let bx = cx + (hash1(fi * 37.0 + self.seed) - 0.5) * rx * 1.1;
            let by = (cy + ry * 0.65 - prog * (ry * 1.2 * fill)) * 2.0;
            if self.ps.dials.at_rest() {
                if ((d.t * 0.07 + fi).sin()) > 0.7 {
                    p.dot(bx, by, pal.liquid_hi);
                }
            } else {
                p.dot(bx, by, pal.liquid_hi);
            }
        }
    }

    fn draw_erlenmeyer(
        &self,
        p: &mut Painter,
        pal: &Pal,
        cx: f64,
        base_y: f64,
        half_w: f64,
        height: f64,
        fill: f64,
        d: &PixelDials,
    ) {
        let glow_a = (0.10 + 0.24 * d.night) * clamp01(fill + 0.2) * (1.0 - self.k_smoke * 0.5);
        soft_orb(
            p,
            cx,
            base_y - height * 0.35,
            half_w * 2.0,
            pal.liquid,
            glow_a,
            true,
        );

        let top_y = (base_y - height).max(0.0);
        let liq_y = base_y - height * 0.78 * clamp01(fill);
        for yi in (top_y.floor() as usize)..=(base_y.floor() as usize).min(p.h.saturating_sub(1)) {
            let yf = yi as f64;
            let f = clamp01((yf - top_y) / height.max(1.0));
            let hw = lerp((half_w * 0.32).max(0.7), half_w, f.powf(0.95));
            let xl = (cx - hw).round();
            let xr = (cx + hw).round();
            for xi in (xl.max(0.0) as usize)..=(xr.min(p.w as f64 - 1.0) as usize) {
                let xf = xi as f64;
                let edge = xi == xl.max(0.0) as usize
                    || xi == xr.min(p.w as f64 - 1.0) as usize
                    || yf >= base_y - 0.3;
                if edge {
                    p.set(xf, yf, if xf < cx { pal.glass_hi } else { pal.glass }, true);
                } else if yf >= liq_y {
                    let top_surf = (yf - liq_y).abs() < 0.75;
                    let c = if top_surf {
                        mix(pal.liquid_hi, 0xffffff, self.ripple_k * 0.55)
                    } else {
                        mix(
                            pal.liquid,
                            pal.liquid_dark,
                            (yf - liq_y) / (base_y - liq_y + 0.5) * 0.55,
                        )
                    };
                    p.set(xf, yf, c, true);
                } else {
                    blend_px(p, xf, yf, pal.glass, 0.14, false);
                }
            }
        }
    }

    fn draw_tube_rack(
        &self,
        p: &mut Painter,
        pal: &Pal,
        x0: f64,
        bench_y: f64,
        rack_w: f64,
        tube_h: f64,
        d: &PixelDials,
    ) {
        let slots = 4usize;
        let step = (rack_w / slots as f64).max(1.8);
        let top_y = (bench_y - tube_h).max(1.0);
        // Horizontal wooden rack rails
        p.rect(x0 - 0.5, bench_y - 1.0, rack_w + 1.0, 1.0, pal.rack, true);
        if tube_h >= 3.0 {
            p.rect(
                x0 - 0.5,
                (top_y + 1.0).min(bench_y - 2.0),
                rack_w + 1.0,
                1.0,
                pal.rack,
                false,
            );
        }
        for s in 0..slots {
            let tx = (x0 + (s as f64 + 0.5) * step).round();
            if tx >= p.w as f64 - 0.5 {
                continue;
            }
            let mate = self.crew.in_slot(s);
            let fill = mate.map_or(0.0, |m| m.here * (0.45 + 0.42 * m.busy));
            let mc = mate.map_or(pal.glass, |m| companion_color(m.slot, m.seed));
            let liq_top = bench_y - 1.0 - (tube_h - 1.0) * fill;
            for yi in (top_y.floor() as usize)..(bench_y.floor() as usize) {
                let yf = yi as f64;
                if fill > 0.08 && yf >= liq_top {
                    let active_c = if finished(mate) {
                        mix(mc, 0xffffff, 0.65)
                    } else if failed(mate) {
                        0x5e5a66
                    } else if resting(mate) {
                        mix(mc, 0x161b24, 0.5)
                    } else {
                        mc
                    };
                    if mate.is_some_and(|m| m.waiting && beckon(m, d.t)) {
                        p.lamp(tx, yf, 0xffe066);
                    } else if d.night > 0.35 && !resting(mate) && !failed(mate) {
                        p.lamp(tx, yf, active_c);
                    } else {
                        p.set(tx, yf, active_c, true);
                    }
                } else {
                    blend_px(p, tx, yf, pal.glass, 0.45, false);
                }
            }
            // Foaming crown / waiting bubble / failed cork-pop puff
            if let Some(m) = mate {
                if m.busy > 0.45 && !self.ps.dials.at_rest() {
                    let lift = (d.t * 0.25 + m.seed * TAU) % 3.0;
                    p.dot(tx, (top_y * 2.0 - lift).max(0.0), mix(mc, 0xffffff, 0.55));
                }
                if m.waiting && beckon(m, d.t) {
                    p.dot(tx, (top_y * 2.0 - 1.0).max(0.0), 0xffe066);
                }
                if failed(Some(m)) {
                    let puff = (1.0 - m.here) * 5.0;
                    p.dot(tx, (top_y * 2.0 - puff).max(0.0), 0x8a8294);
                    p.dot(tx + 1.0, (top_y * 2.0 - puff - 1.0).max(0.0), 0x6e6878);
                }
            }
        }
    }

    fn render(&self, p: &mut Painter, d: &PixelDials) {
        let w = p.w as f64;
        let h = p.h as f64;
        let work = work_factor(&self.ps.dials, d.level);
        let pal = self.palette(d);
        let bench_y = (h - if h >= 14.0 { 2.0 } else { 1.0 }).max(3.0);
        let bench_py = (bench_y.floor() as usize).min(p.h.saturating_sub(1));

        self.draw_backdrop(p, &pal, bench_py);

        if d.tall {
            // Vertical fractional distillation tower
            let cx = w * 0.48;
            let burner_h = (h * 0.08).clamp(2.0, 5.0);
            let rx = (w * 0.23).clamp(3.0, 9.0);
            let ry = (rx * 0.58).clamp(1.8, 5.2);
            let f_cy = (bench_y - burner_h - ry - 0.5).max(ry + 6.0);

            // Bunsen burner + flame
            p.rect(cx - 1.5, bench_y - burner_h, 3.0, burner_h, pal.brass, true);
            self.draw_flame(p, &pal, cx, bench_y - burner_h, work, d);

            // Round-bottom boiling flask
            self.draw_round_flask(
                p,
                &pal,
                cx,
                f_cy,
                rx,
                ry,
                0.56 - self.recv_fill * 0.14,
                work,
                d,
            );

            // Tall helical Vigreux glass column rising straight up
            let col_bot = (f_cy - ry - 1.0) * 2.0;
            let col_top = (h * 0.24 * 2.0).min(col_bot - 8.0).max(4.0);
            let amp = (rx * 0.65).clamp(2.0, 5.5);
            let steps = ((col_bot - col_top) * 1.4).max(12.0) as usize;
            for i in 0..=steps {
                let f = i as f64 / steps as f64;
                let yy = lerp(col_bot, col_top, f);
                let xx = cx + (f * TAU * 4.5).sin() * amp;
                p.dot(
                    xx,
                    yy,
                    if (f * TAU * 4.5).cos() > 0.0 {
                        pal.glass_hi
                    } else {
                        pal.glass
                    },
                );
            }
            // Side vapor return bridge + glowing droplets traveling up/down
            for dr in &self.drops {
                let f = clamp01(dr.prog);
                let yy = lerp(col_bot, col_top, f);
                let xx = cx + (f * TAU * 4.5).sin() * amp;
                p.dot(xx, yy, pal.liquid_hi);
                add_px(p, xx, yy * 0.5, pal.liquid, 0.35 + d.night * 0.25);
            }

            // Upper collection bulb + top shelf test-tube rack
            let shelf_y = (h * 0.20).clamp(4.0, 14.0);
            p.rect(2.0, shelf_y, (w - 4.0).max(4.0), 1.0, pal.bench_edge, true);
            self.draw_erlenmeyer(
                p,
                &pal,
                cx * 0.68,
                shelf_y,
                (w * 0.12).clamp(2.0, 4.5),
                (shelf_y * 0.65).clamp(2.5, 6.0),
                self.recv_fill,
                d,
            );
            self.draw_tube_rack(
                p,
                &pal,
                w * 0.56,
                shelf_y,
                (w * 0.34).clamp(6.0, 14.0),
                (shelf_y * 0.68).clamp(2.5, 6.0),
                d,
            );
        } else {
            // Classic wide horizontal distillation bench
            let compact = w < 38.0 || h < 10.0;
            let show_rack = w >= 28.0;
            let f_cx = if show_rack { w * 0.20 } else { w * 0.28 };
            let r_cx = if show_rack { w * 0.57 } else { w * 0.72 };
            let rx = (w * 0.105).clamp(2.4, 7.2);
            let ry = (h * 0.21).clamp(1.3, 4.2);
            let burner_h = if compact { 1.0 } else { 2.0 };
            let f_cy = (bench_y - burner_h - ry - 0.3).max(ry + 1.0);

            // Bunsen burner base & animated flame
            p.rect(
                f_cx - 1.0,
                bench_y - burner_h,
                2.0,
                burner_h,
                pal.brass,
                true,
            );
            self.draw_flame(p, &pal, f_cx, bench_y - burner_h, work, d);

            // Boiling flask
            self.draw_round_flask(
                p,
                &pal,
                f_cx,
                f_cy,
                rx,
                ry,
                0.58 - self.recv_fill * 0.14,
                work,
                d,
            );

            // Receiving Erlenmeyer flask
            let e_hw = (rx * 0.92).clamp(2.0, 6.2);
            let e_h = (ry * 2.15).clamp(2.5, bench_y - 2.0);
            self.draw_erlenmeyer(p, &pal, r_cx, bench_y - 0.2, e_hw, e_h, self.recv_fill, d);

            // Helical glass Liebig condenser bridge between flask neck and receiver top
            let x0 = f_cx;
            let y0 = (f_cy - ry - 0.8).max(0.5) * 2.0;
            let x1 = r_cx;
            let y1 = (bench_y - e_h - 0.4).max(1.2) * 2.0;
            let peak_y = (y0.min(y1) - if compact { 1.2 } else { 2.6 }).max(1.0);
            let span = (x1 - x0).max(4.0);
            let turns = (span * 0.22).clamp(2.5, 8.0);
            let steps = (span * 2.2).ceil() as usize;
            for i in 0..=steps {
                let f = i as f64 / steps as f64;
                let (bx, by) = self.coil_pos(f, x0, y0, x1, y1, peak_y, turns, compact);
                p.dot(bx, by, if i % 2 == 0 { pal.glass_hi } else { pal.glass });
            }
            // Glowing condensate beads gliding down the coil & plinking into receiver
            let recv_liq_dy = (bench_y - e_h * 0.78 * self.recv_fill) * 2.0;
            for dr in &self.drops {
                if dr.prog <= 1.0 {
                    let (bx, by) = self.coil_pos(dr.prog, x0, y0, x1, y1, peak_y, turns, compact);
                    p.dot(bx, by, pal.liquid_hi);
                    add_px(p, bx, by * 0.5, pal.liquid, 0.30 + d.night * 0.22);
                } else {
                    let ff = clamp01((dr.prog - 1.0) / 0.35);
                    let dy = lerp(y1, recv_liq_dy, ff * ff);
                    p.dot(x1, dy, pal.liquid_hi);
                }
            }

            // Wooden companion test-tube rack on right
            if show_rack {
                let rack_x = (w * 0.75).max(r_cx + e_hw + 2.0);
                let rack_w = (w - rack_x - 2.0).max(4.0);
                let tube_h = (e_h * 0.92).clamp(2.4, bench_y - 1.5);
                self.draw_tube_rack(p, &pal, rack_x, bench_y, rack_w, tube_h, d);
            }

            // Mini Jacob's ladder plasma arc at high load (level 8–10)
            if work > 0.70 && !compact && w >= 48.0 {
                let lx = (f_cx + r_cx) * 0.5;
                let base_dy = bench_y * 2.0;
                let top_dy = (bench_y - 4.0).max(2.0) * 2.0;
                dot_line(p, lx - 1.5, base_dy, lx - 2.6, top_dy, pal.brass);
                dot_line(p, lx + 1.5, base_dy, lx + 2.6, top_dy, pal.brass);
                let ay = lerp(base_dy - 1.0, top_dy, self.ladder_y);
                let hw = lerp(1.5, 2.6, self.ladder_y);
                let jitter = (hash1(d.t.floor() * 19.0) - 0.5) * 1.4;
                dot_line(p, lx - hw, ay, lx, ay + jitter, pal.spark);
                dot_line(p, lx, ay + jitter, lx + hw, ay, pal.spark);
                add_px(p, lx, ay * 0.5, pal.spark, 0.38);
            }
        }

        // Rising vapor / failed-reaction fume cloud
        for fm in &self.fumes {
            let c = if fm.smoke { 0x7e748c } else { pal.vapor };
            p.dot(fm.x, fm.y, mix(pal.wall_top, c, clamp01(fm.life * 1.6)));
        }

        // Liquid-nitrogen icy mist pooling along bench on Blue tint
        if self.k_blue > 0.08 {
            let mist_top = (bench_y - 2.5 - self.k_blue * 1.5).max(0.0) as usize;
            for y in mist_top..=bench_py {
                for x in 0..p.w {
                    let n = noise1(
                        x as f64 * 0.16 + self.boil_t * 0.35 + y as f64 * 0.7,
                        self.seed + 55.0,
                    );
                    let a = self.k_blue
                        * (0.20 + 0.32 * n)
                        * (1.0 - (bench_y - y as f64).max(0.0) / 4.5);
                    blend_px(p, x as f64, y as f64, pal.frost, clamp01(a), false);
                }
            }
        }
    }

    fn coil_pos(
        &self,
        f: f64,
        x0: f64,
        y0: f64,
        x1: f64,
        y1: f64,
        peak_y: f64,
        turns: f64,
        compact: bool,
    ) -> (f64, f64) {
        let bx = lerp(x0, x1, f);
        let arch = (1.0 - f) * (1.0 - f) * y0 + 2.0 * (1.0 - f) * f * peak_y + f * f * y1;
        let mid_env = smoothstep(0.14, 0.30, f) * (1.0 - smoothstep(0.70, 0.86, f));
        let amp = if compact { 0.9 } else { 1.75 };
        let coil = (f * TAU * turns).sin() * amp * mid_env;
        (bx, arch + coil)
    }

    fn draw_flame(
        &self,
        p: &mut Painter,
        pal: &Pal,
        cx: f64,
        top_y: f64,
        work: f64,
        d: &PixelDials,
    ) {
        if self.ps.dials.at_rest() {
            // Tiny warm resting pilot dot (exempt from waiting sepia)
            let b = 0.55 + 0.45 * (d.t * 0.07 + self.seed).sin();
            p.lamp(
                cx,
                (top_y - 0.5).max(0.0),
                mix(0x704a18, 0xffbd4a, 0.45 + 0.4 * b),
            );
        } else {
            let flick = 0.5 + 0.5 * (d.t * 0.55 + self.seed + PI).sin();
            let fh = 1.0 + work * 1.4;
            p.lamp(cx, (top_y - 0.5).max(0.0), pal.flame_core);
            if fh > 1.3 {
                blend_px(
                    p,
                    cx,
                    (top_y - 1.5).max(0.0),
                    pal.flame_out,
                    0.72 + flick * 0.25,
                    true,
                );
            }
            add_px(
                p,
                cx - 1.0,
                top_y - 0.5,
                pal.flame_out,
                0.28 * work * (0.6 + 0.4 * flick),
            );
            add_px(
                p,
                cx + 1.0,
                top_y - 0.5,
                pal.flame_out,
                0.28 * work * (0.6 + 0.4 * flick),
            );
        }
    }
}

impl Scene for Lab {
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
        self.ripple_k = (self.ripple_k - 0.08).max(0.0);

        // Gentle thermal shimmer at idle; vigorous distillation when working
        self.boil_t += if self.ps.dials.at_rest() {
            0.02
        } else {
            0.08 + work * 0.28
        };
        if work > 0.70 {
            self.ladder_y = (self.ladder_y + 0.06 + (work - 0.70) * 0.16) % 1.0;
        }

        // Spawn glowing condensate drops along the condenser helix
        if !self.ps.dials.at_rest() && self.rng.f() < (0.04 + work * 0.20) && self.drops.len() < 16
        {
            self.drops.push(DropBead {
                prog: 0.0,
                speed: 0.016 + work * 0.036 + self.rng.f() * 0.008,
            });
        }
        let max_prog = if d.tall { 1.0 } else { 1.35 };
        for dr in &mut self.drops {
            if !self.ps.dials.at_rest() {
                dr.prog += dr.speed;
            }
            if dr.prog >= max_prog {
                self.recv_fill += 0.035;
                self.ripple_k = 1.0;
                if self.recv_fill > 0.92 {
                    self.recv_fill = 0.24;
                }
            }
        }
        self.drops.retain(|dr| dr.prog < max_prog);

        // Vapor & smoke-failure plumes from boiling flask neck
        let w = (d.columns * 2) as f64;
        let h = (d.rows * 2) as f64;
        let neck_x = if d.tall {
            w * 0.48
        } else if w >= 28.0 {
            w * 0.20
        } else {
            w * 0.28
        };
        let neck_y = if d.tall {
            h * 0.46
        } else {
            (h * 0.42).max(2.0)
        };
        let smoke_on = self.k_smoke > 0.25;
        let fume_p = if smoke_on {
            0.55
        } else if work > 0.55 {
            (work - 0.5) * 0.38
        } else {
            0.0
        };
        if self.rng.f() < fume_p && self.fumes.len() < 28 {
            self.fumes.push(Fume {
                x: neck_x + (self.rng.f() - 0.5) * 1.6,
                y: neck_y * 2.0,
                vx: (self.rng.f() - 0.5) * 0.25,
                vy: -(0.18 + self.rng.f() * 0.30),
                life: 0.65 + self.rng.f() * 0.45,
                smoke: smoke_on,
            });
        }
        for fm in &mut self.fumes {
            fm.x += fm.vx;
            fm.y += fm.vy;
            fm.life -= 0.032;
        }
        self.fumes.retain(|f| f.life > 0.0 && f.y >= 0.0);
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
