//! Lab: full-frame animated alchemical and retro-science laboratory with
//! backlit reagent shelves, live analog pressure & temperature dial gauges,
//! a tapered stainless overhead fume exhaust hood, a generous round-bottom
//! boiling flask on a brass tripod over a Bunsen burner, a sweeping helical
//! glass Liebig condenser feeding an Erlenmeyer receiver with a magnetic
//! stir-bar and glowing siphon return, a climbing copper Jacob's ladder, and
//! a 4-slot wooden companion test-tube rack.

use std::f64::consts::{PI, TAU};

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, finished, resting, Crew};
use crate::flow::js::i32_of;
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, clamp01, hash, hash1, mix, noise1, smoothstep};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, blend_px, companion_color, custom_def, ease_tint, hero_tint,
    lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("lab", 152.0, |seed| Box::new(Lab::new(seed)));

/// True when the terminal cell covering braille dot `(dx, dy)` owns a protected
/// quadrant edge (`keep`) or an exempt `lamp` that a braille glyph would flatten.
#[inline]
fn cell_protected(p: &Painter, dx: i32, dy: i32) -> bool {
    if dx < 0 || dy < 0 || dx as usize >= p.dw || dy as usize >= p.dh {
        return true;
    }
    let cols = p.dw >> 1;
    if cols == 0 {
        return true;
    }
    let c = dx as usize >> 1;
    let r = dy as usize >> 2;
    let cell = r * cols + c;
    if p.lamps[cell] >= 0 {
        return true;
    }
    let k0 = 2 * r * p.w + 2 * c;
    p.keep[k0] != 0 || p.keep[k0 + 1] != 0 || p.keep[k0 + p.w] != 0 || p.keep[k0 + p.w + 1] != 0
}

#[inline]
fn safe_dot(p: &mut Painter, x: f64, y: f64, color: u32) {
    let ix = i32_of(x);
    let iy = i32_of(y);
    if !cell_protected(p, ix, iy) {
        p.dot(x, y, color);
    }
}

fn safe_dot_line(p: &mut Painter, x0: f64, y0: f64, x1: f64, y1: f64, color: u32) {
    let dx = x1 - x0;
    let dy = y1 - y0;
    let steps = dx.abs().max(dy.abs()).ceil().max(1.0) as usize;
    for i in 0..=steps {
        let f = i as f64 / steps as f64;
        safe_dot(p, x0 + dx * f, y0 + dy * f, color);
    }
}

fn safe_dot_ring(p: &mut Painter, cx: f64, cy: f64, r: f64, color: u32) {
    if r < 0.45 {
        safe_dot(p, cx, cy, color);
        return;
    }
    let steps = (r * TAU * 1.4).ceil().max(8.0) as usize;
    for i in 0..steps {
        let ang = (i as f64 / steps as f64) * TAU;
        safe_dot(p, cx + ang.cos() * r, cy + ang.sin() * r, color);
    }
}

fn clear_dots_on_keep(p: &mut Painter) {
    let cols = p.dw >> 1;
    let rows = p.dh >> 2;
    for r in 0..rows {
        for c in 0..cols {
            let cell = r * cols + c;
            if p.dots[cell] == 0 {
                continue;
            }
            let k0 = 2 * r * p.w + 2 * c;
            if p.lamps[cell] >= 0
                || p.keep[k0] != 0
                || p.keep[k0 + 1] != 0
                || p.keep[k0 + p.w] != 0
                || p.keep[k0 + p.w + 1] != 0
            {
                p.dots[cell] = 0;
            }
        }
    }
}

#[derive(Clone, Debug)]
struct DropBead {
    /// `0.0..1.0` along condenser coil, `1.0..1.38` falling vertically into receiver.
    prog: f64,
    speed: f64,
}

#[derive(Clone, Debug)]
struct Fume {
    /// Normalized x (`0..1`) and y (`0..1` of bench height) for clean resize behavior.
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    life: f64,
    max_life: f64,
    smoke: bool,
    target_x: f64,
}

#[derive(Debug)]
struct Lab {
    ps: PixelScene,
    seed: f64,
    rng: Rng,
    crew: Crew,
    boil_t: f64,
    stir_ang: f64,
    stir_vel: f64,
    rotor_ang: f64,
    gauge_p: f64,
    gauge_temp: f64,
    recv_fill: f64,
    siphoning: bool,
    siphon_prog: f64,
    ripple_k: f64,
    splash_k: f64,
    ladder_y: f64,
    k_smoke: f64,
    k_blue: f64,
    drops: Vec<DropBead>,
    fumes: Vec<Fume>,
}

struct Pal {
    wall_top: u32,
    wall_mid: u32,
    wall_bot: u32,
    tile_line: u32,
    dado: u32,
    shelf: u32,
    shelf_hi: u32,
    shelf_dark: u32,
    hood_hi: u32,
    hood_mid: u32,
    hood_dark: u32,
    hood_vent: u32,
    bench_top: u32,
    bench_edge: u32,
    bench_front: u32,
    bench_grain: u32,
    rack: u32,
    rack_hi: u32,
    rack_dark: u32,
    glass: u32,
    glass_hi: u32,
    glass_soot: u32,
    liquid: u32,
    liquid_hi: u32,
    liquid_mid: u32,
    liquid_dark: u32,
    brass: u32,
    brass_hi: u32,
    brass_dark: u32,
    copper: u32,
    copper_hi: u32,
    steel: u32,
    steel_dark: u32,
    dial_face: u32,
    dial_hot: u32,
    needle: u32,
    flame_core: u32,
    flame_mid: u32,
    flame_out: u32,
    flame_glow: u32,
    vapor: u32,
    smoke_puff: u32,
    spark: u32,
    spark_core: u32,
    frost: u32,
    frost_hi: u32,
    bottles: [u32; 5],
    cork: u32,
    stir_bar: u32,
}

impl Lab {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 41.0 + 9.0),
            crew: Crew::new(4, 24.0, 32.0),
            boil_t: seed * 1.3,
            stir_ang: seed * 0.7,
            stir_vel: 0.0,
            rotor_ang: seed * 1.9,
            gauge_p: 0.08,
            gauge_temp: 0.10,
            recv_fill: 0.36,
            siphoning: false,
            siphon_prog: 0.0,
            ripple_k: 0.0,
            splash_k: 0.0,
            ladder_y: 0.0,
            k_smoke: 0.0,
            k_blue: 0.0,
            drops: vec![DropBead {
                prog: 0.38,
                speed: 0.02,
            }],
            fumes: Vec::new(),
        }
    }

    fn palette(&self, d: &PixelDials) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let wall_hue = hue.map(|h| shift_hue(h, -26.0));
        let glass_hue = hue.map(|h| shift_hue(h, 28.0));
        let alt_hue = hue.map(|h| shift_hue(h, 52.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;

        let wall_top = mix(
            wash_tint(0x2a3b4e, wall_hue, 0.56, 0.08),
            wash_tint(0x070a13, wall_hue, 0.48, 0.05),
            n,
        );
        let wall_mid = mix(
            wash_tint(0x364a60, wall_hue, 0.54, 0.08),
            wash_tint(0x0b101e, wall_hue, 0.48, 0.05),
            n,
        );
        let wall_bot = mix(
            wash_tint(0x435a72, wall_hue, 0.52, 0.08),
            wash_tint(0x10182b, wall_hue, 0.50, 0.06),
            n,
        );
        let tile_line = mix(wall_top, 0x04060c, 0.38);
        let dado = mix(
            wash_tint(0x24313f, wall_hue, 0.45, 0.06),
            0x060911,
            n * 0.84,
        );

        let shelf = mix(0x69492f, 0x1e150e, n * 0.78);
        let shelf_hi = mix(0x946a47, 0x332418, n * 0.74);
        let shelf_dark = mix(0x362417, 0x0d0906, n * 0.82);

        let hood_hi = mix(0xc8d8e6, 0x3a4859, n * 0.72);
        let hood_mid = mix(0x889aac, 0x222c3a, n * 0.76);
        let hood_dark = mix(0x4a5868, 0x111722, n * 0.80);
        let hood_vent = mix(0x1e2630, 0x05080f, n * 0.80);

        let bench_top = mix(
            wash_tint(0x5b412f, wall_hue, 0.22, 0.03),
            0x18120e,
            n * 0.78,
        );
        let bench_edge = mix(
            wash_tint(0x8c6649, wall_hue, 0.20, 0.03),
            0x2d221b,
            n * 0.74,
        );
        let bench_front = mix(
            wash_tint(0x422e21, wall_hue, 0.22, 0.03),
            0x100c09,
            n * 0.82,
        );
        let bench_grain = mix(bench_front, 0x1e140e, 0.45);

        let rack = mix(0x7c5434, 0x291c11, n * 0.74);
        let rack_hi = mix(0xa8764c, 0x422d1d, n * 0.70);
        let rack_dark = mix(0x422b19, 0x120c07, n * 0.80);

        // Hero glowing reagent liquid — vibrant emerald naturally, vivid OKLCH shift on accent
        let liq = hero_tint(0x2ae39a, hue, 0.21);
        let liq_mid = mix(liq, hero_tint(0x16a874, glass_hue, 0.19), 0.35);
        let liq_hi = mix(liq, 0xf2fff8, 0.56);
        let liq_dark = mix(liq, 0x061a14, 0.56);

        let glass = wash_tint(mix(0xaed0e4, 0x5c82a2, n * 0.58), glass_hue, 0.35, 0.05);
        let glass_hi = mix(0xf0faff, 0xa8d6f5, n * 0.38);
        let glass_soot = mix(0x3a343f, 0x18151d, n * 0.65);

        let brass = mix(0xd2a442, 0x59441a, n * 0.64);
        let brass_hi = mix(0xf4d67c, 0x8f7132, n * 0.58);
        let brass_dark = mix(0x7d5d20, 0x291f0b, n * 0.72);
        let copper = mix(0xc86f38, 0x4b2915, n * 0.68);
        let copper_hi = mix(0xf5a970, 0x854d2b, n * 0.60);
        let steel = mix(0x98a8b8, 0x364352, n * 0.68);
        let steel_dark = mix(0x4d5a68, 0x171f29, n * 0.74);

        let dial_face = mix(0xf2ead4, 0x8a8268, n * 0.52);
        let dial_hot = mix(0xd84434, 0x9c2c24, n * 0.42);
        let needle = mix(0x1c1715, 0x141010, n);

        // Vivid backlit wall potion bottles (amber, cyan, ruby, hero accent, violet)
        let b_amber = mix(0xffa62e, 0xd47e18, n * 0.25);
        let b_cyan = mix(0x32dcff, 0x1ca8d4, n * 0.25);
        let b_ruby = mix(0xf04868, 0xc22f4d, n * 0.25);
        let b_accent = hero_tint(0x32eb9c, alt_hue, 0.20);
        let b_violet = mix(0xb672ff, 0x8a4bd6, n * 0.25);

        let at = |c: u32, sa: f64, ba: f64| apply_tints(c, s, b, 0x3e3a46, sa, ba);
        Pal {
            wall_top: at(wall_top, 0.65, 0.66),
            wall_mid: at(wall_mid, 0.65, 0.66),
            wall_bot: at(wall_bot, 0.65, 0.66),
            tile_line: at(tile_line, 0.65, 0.65),
            dado: at(dado, 0.60, 0.62),
            shelf: at(shelf, 0.52, 0.50),
            shelf_hi: at(shelf_hi, 0.50, 0.48),
            shelf_dark: at(shelf_dark, 0.52, 0.52),
            hood_hi: at(hood_hi, 0.52, 0.52),
            hood_mid: at(hood_mid, 0.52, 0.54),
            hood_dark: at(hood_dark, 0.52, 0.56),
            hood_vent: at(hood_vent, 0.48, 0.54),
            bench_top: at(bench_top, 0.55, 0.52),
            bench_edge: at(bench_edge, 0.54, 0.50),
            bench_front: at(bench_front, 0.55, 0.54),
            bench_grain: at(bench_grain, 0.55, 0.54),
            rack: at(rack, 0.52, 0.48),
            rack_hi: at(rack_hi, 0.50, 0.46),
            rack_dark: at(rack_dark, 0.52, 0.50),
            glass: at(glass, 0.48, 0.45),
            glass_hi: at(glass_hi, 0.42, 0.28),
            glass_soot,
            liquid: apply_tints(liq, s, b, 0x6f687a, 0.68, 0.86),
            liquid_hi: apply_tints(liq_hi, s, b, 0xa8a0b4, 0.64, 0.72),
            liquid_mid: apply_tints(liq_mid, s, b, 0x565062, 0.68, 0.86),
            liquid_dark: apply_tints(liq_dark, s, b, 0x35313d, 0.70, 0.86),
            brass: at(brass, 0.44, 0.46),
            brass_hi: at(brass_hi, 0.40, 0.42),
            brass_dark: at(brass_dark, 0.46, 0.48),
            copper: at(copper, 0.44, 0.46),
            copper_hi: at(copper_hi, 0.40, 0.42),
            steel: at(steel, 0.45, 0.48),
            steel_dark: at(steel_dark, 0.45, 0.50),
            dial_face: at(dial_face, 0.48, 0.42),
            dial_hot: at(dial_hot, 0.52, 0.65),
            needle,
            flame_core: mix(0xdcf6ff, 0xfff8cc, 1.0 - b * 0.7),
            flame_mid: mix(0x4ab4ff, 0xffbe3b, 1.0 - b * 0.85),
            flame_out: mix(0x2272f2, 0xff701a, 1.0 - b * 0.88),
            flame_glow: mix(0x2890ff, 0xff8c2a, 1.0 - b * 0.88),
            vapor: apply_tints(mix(liq_hi, 0xeef9ff, 0.45), s, b, 0x8d829c, 0.72, 0.55),
            smoke_puff: mix(0x7c728a, 0x3f384a, n * 0.55),
            spark: mix(mix(liq_hi, 0xc8f4ff, 0.45), 0x62dcff, b),
            spark_core: 0xf6feff,
            frost: 0x9ce2ff,
            frost_hi: 0xe6f8ff,
            bottles: [
                at(b_amber, 0.60, 0.78),
                at(b_cyan, 0.58, 0.52),
                at(b_ruby, 0.62, 0.80),
                at(b_accent, 0.60, 0.78),
                at(b_violet, 0.60, 0.76),
            ],
            cork: at(mix(0xa67a4e, 0x453321, n * 0.65), 0.50, 0.48),
            stir_bar: mix(0xf2f7fa, 0xb8d4e8, n * 0.35),
        }
    }

    fn draw_backdrop(&self, p: &mut Painter, pal: &Pal, bench_y: usize, d: &PixelDials) {
        let bh = bench_y.max(1) as f64;
        let tile_h = if p.h >= 20 { 4 } else { 3 };
        let tile_w = if p.w >= 64 { 8 } else { 6 };
        let dado_y = bench_y.saturating_sub(if p.h >= 20 { 3 } else { 2 });
        let w_f = p.w.max(1) as f64;

        for y in 0..bench_y.min(p.h) {
            let fy = y as f64 / bh;
            let base = if fy < 0.5 {
                mix(pal.wall_top, pal.wall_mid, fy * 2.0)
            } else {
                mix(pal.wall_mid, pal.wall_bot, (fy - 0.5) * 2.0)
            };
            let h_seam = p.h >= 10 && y % tile_h == 0;
            let row_off = ((y / tile_h) % 2) * (tile_w / 2);
            let is_dado_rail = p.h >= 12 && y == dado_y;
            let is_dado_body = p.h >= 12 && y > dado_y;

            for x in 0..p.w {
                // Soft edge vignette gives the lab depth and frames the hero bench
                let ex = ((x as f64 / w_f) * 2.0 - 1.0).abs();
                let vig = (ex * ex) * 0.20;
                let mut c = mix(base, 0x05070e, vig);
                if is_dado_rail {
                    c = mix(pal.dado, pal.steel, 0.25);
                } else if is_dado_body {
                    c = mix(c, pal.dado, 0.42);
                    if x % 4 == 0 {
                        c = mix(c, pal.tile_line, 0.28);
                    }
                } else {
                    let v_seam = p.w >= 28 && (x + row_off) % tile_w == 0;
                    if h_seam || v_seam {
                        c = mix(c, pal.tile_line, 0.44);
                    } else if p.h >= 14 {
                        // Subtle recessed bevel variation per tile
                        let tx = ((x + row_off) / tile_w) as f64;
                        let ty = (y / tile_h) as f64;
                        let tv = hash(tx, ty, self.seed + 3.0);
                        if tv > 0.72 {
                            c = mix(c, pal.wall_bot, 0.14);
                        } else if tv < 0.24 {
                            c = mix(c, pal.tile_line, 0.12);
                        }
                    }
                }
                p.set(x as f64, y as f64, c, false);
            }
        }

        // Subtle cool moonlight window shaft from upper-left during dark night lab
        if d.night > 0.25 && self.k_smoke < 0.6 && p.h >= 12 {
            soft_orb(
                p,
                w_f * 0.12,
                bh * 0.15,
                (w_f * 0.24).clamp(4.0, 22.0),
                0x203a68,
                d.night * 0.16 * (1.0 - self.k_smoke * 0.7),
                true,
            );
        }

        // Rich layered wooden lab bench
        for y in bench_y..p.h {
            let dy = y - bench_y;
            for x in 0..p.w {
                let xf = x as f64;
                let c = if dy == 0 {
                    // Gleaming beveled wood lip catching subtle tile reflection
                    if p.w >= 40 && x % 14 == 0 {
                        mix(pal.bench_edge, pal.brass, 0.25)
                    } else {
                        pal.bench_edge
                    }
                } else if dy == 1 && p.h >= 18 {
                    let g = noise1(xf * 0.22, self.seed + 19.0);
                    mix(pal.bench_top, pal.bench_grain, g * 0.32)
                } else {
                    let g = noise1(xf * 0.18 + dy as f64 * 2.1, self.seed + 29.0);
                    mix(pal.bench_front, pal.bench_grain, g * 0.45)
                };
                p.set(xf, y as f64, c, dy == 0);
            }
        }
    }

    /// Mounted overhead brushed-steel fume exhaust hood with glowing recessed task strip.
    #[allow(clippy::too_many_arguments)]
    fn draw_fume_hood(
        &self,
        p: &mut Painter,
        pal: &Pal,
        cx: f64,
        bot_y: f64,
        half_w: f64,
        work: f64,
        d: &PixelDials,
    ) {
        let top_hw = (half_w * 0.46).max(1.5);
        let hood_h = (bot_y * 0.62).clamp(2.0, 4.5);
        let taper_top = (bot_y - hood_h).max(0.0);

        // Vertical steel exhaust duct reaching ceiling y = 0
        for yi in 0..(taper_top.ceil() as usize).min(p.h) {
            let yf = yi as f64;
            let xl = (cx - top_hw).floor().max(0.0) as usize;
            let xr = ((cx + top_hw).ceil() as usize).min(p.w);
            for xi in xl..xr {
                let u = (xi as f64 + 0.5 - cx) / top_hw.max(1.0);
                let c = if u < -0.25 {
                    pal.hood_hi
                } else if u > 0.35 {
                    pal.hood_dark
                } else {
                    pal.hood_mid
                };
                p.set(xi as f64, yf, c, true);
            }
        }

        // Tapered trapezoidal canopy
        let y0 = taper_top.floor().max(0.0) as usize;
        let y1 = (bot_y.ceil() as usize).min(p.h);
        for yi in y0..y1 {
            let yf = yi as f64;
            let f = clamp01((yf - taper_top) / hood_h.max(1.0));
            let hw = lerp(top_hw, half_w, f);
            let xl = (cx - hw).floor().max(0.0) as usize;
            let xr = ((cx + hw).ceil() as usize).min(p.w);
            let is_lip = yi + 1 == y1;
            for xi in xl..xr {
                let u = (xi as f64 + 0.5 - cx) / hw.max(1.0);
                let c = if is_lip {
                    if u.abs() < 0.72 {
                        pal.hood_vent
                    } else {
                        pal.hood_dark
                    }
                } else if u < -0.35 {
                    pal.hood_hi
                } else if u > 0.38 {
                    pal.hood_dark
                } else {
                    pal.hood_mid
                };
                p.set(xi as f64, yf, c, true);
            }
        }

        // Warm recessed work-light strip inside hood rim casting soft downward task cone
        let task_y = (bot_y - 0.6).clamp(0.0, (p.h.saturating_sub(1)) as f64);
        let lamp_c = if self.k_blue > 0.25 {
            0x9be6ff
        } else {
            mix(0xffcf7a, 0xfff0c4, 0.35 + work * 0.45)
        };
        let glow_k = (0.10 + d.night * 0.16 + work * 0.10) * (1.0 - self.k_smoke * 0.55);
        soft_orb(p, cx, bot_y + 1.8, half_w * 1.45, lamp_c, glow_k, true);
        if half_w >= 4.0 {
            p.lamp(cx - half_w * 0.35, task_y, lamp_c);
            p.lamp(cx + half_w * 0.35, task_y, lamp_c);
        } else {
            p.lamp(cx, task_y, lamp_c);
        }
    }

    /// Mounted wooden/steel reagent shelf packed with vividly glowing glass potion bottles.
    #[allow(clippy::too_many_arguments)]
    fn draw_potion_shelf(
        &self,
        p: &mut Painter,
        pal: &Pal,
        x0: f64,
        shelf_y: f64,
        width: f64,
        seed_off: f64,
        work: f64,
        d: &PixelDials,
    ) {
        if width < 3.0 || shelf_y < 2.0 || shelf_y >= p.h as f64 {
            return;
        }
        let xl = x0.floor().max(0.0);
        let xr = (x0 + width).ceil().min(p.w as f64);
        let span = (xr - xl).max(1.0);

        // Wooden plank with bright top lip, mid grain edge & dark steel brackets below
        for xi in (xl as usize)..(xr as usize) {
            let c = if xi % 3 == 0 { pal.shelf } else { pal.shelf_hi };
            p.set(xi as f64, shelf_y, c, true);
        }
        if shelf_y + 1.0 < p.h as f64 {
            p.set(xl + 1.0, shelf_y + 1.0, pal.shelf_dark, true);
            if span >= 6.0 {
                p.set(xr - 2.0, shelf_y + 1.0, pal.shelf_dark, true);
            }
        }

        // Row of colorful softly twinkling reagent bottles
        let step = if span >= 16.0 { 3.0 } else { 2.5 };
        let count = ((span - 1.0) / step).floor().max(1.0) as usize;
        let tall_ok = shelf_y >= 4.0;
        for i in 0..count {
            let fi = i as f64;
            let bx = xl + 1.0 + fi * step;
            if bx >= xr - 0.8 {
                break;
            }
            let h_pick = hash1(fi * 19.3 + seed_off + self.seed * 7.0);
            let col_idx = (i + (seed_off as usize) + (self.seed as usize)) % pal.bottles.len();
            let base_col = pal.bottles[col_idx];
            let twinkle = 0.70 + 0.30 * (d.t * (0.045 + work * 0.06) + fi * 1.7 + seed_off).sin();
            let b_col = mix(base_col, 0xffffff, 0.14 * twinkle);
            let bh = if tall_ok && h_pick > 0.52 { 3 } else { 2 };
            let wide = span >= 18.0 && h_pick > 0.35 && bx + 1.5 < xr;

            // Night magical bounce light halo behind each glowing bottle
            if d.night > 0.22 && self.k_smoke < 0.7 {
                soft_orb(
                    p,
                    bx + if wide { 0.5 } else { 0.0 },
                    shelf_y - 1.0,
                    2.4,
                    base_col,
                    d.night * (0.14 + 0.08 * twinkle) * (1.0 - self.k_smoke * 0.65),
                    true,
                );
            }

            // Bottle body
            for row in 1..=bh {
                let py = shelf_y - row as f64;
                if py < 0.0 {
                    break;
                }
                if row == bh && bh >= 3 {
                    // Narrow glass neck + tiny cork stopper
                    p.set(
                        bx,
                        py,
                        if h_pick > 0.78 {
                            pal.cork
                        } else {
                            pal.glass_hi
                        },
                        true,
                    );
                } else {
                    let lit = if row == 1 {
                        mix(b_col, 0x090b12, 0.22)
                    } else {
                        b_col
                    };
                    if d.night > 0.45 && row == 2 && (i % 2 == 0) {
                        p.lamp(bx, py, mix(base_col, 0xffffff, 0.25 * twinkle));
                    } else {
                        p.set(bx, py, lit, true);
                    }
                    if wide {
                        let rim = if row == 2 {
                            mix(lit, pal.glass_hi, 0.38)
                        } else {
                            lit
                        };
                        p.set(bx + 1.0, py, rim, true);
                    }
                }
            }
            // Tiny glass stopper cap above 2-row bottles when space permits
            if bh == 2 && shelf_y >= 3.0 && h_pick > 0.62 {
                p.set(bx, shelf_y - 2.6, pal.cork, false);
            }
        }
    }

    /// Round brass analog pressure or temperature dial gauge with eased trembling needle.
    #[allow(clippy::too_many_arguments)]
    fn draw_dial_gauge(
        &self,
        p: &mut Painter,
        pal: &Pal,
        cx: f64,
        cy: f64,
        rx: f64,
        ry: f64,
        value: f64,
        d: &PixelDials,
    ) {
        let x0 = (cx - rx - 0.5).floor().max(0.0) as usize;
        let x1 = ((cx + rx + 0.8).ceil() as usize).min(p.w);
        let y0 = (cy - ry - 0.5).floor().max(0.0) as usize;
        let y1 = ((cy + ry + 0.8).ceil() as usize).min(p.h);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        // Subtle warm lamp glow behind backlit gauge face at night
        if d.night > 0.3 {
            soft_orb(
                p,
                cx,
                cy,
                rx * 1.45,
                0xffd888,
                d.night * 0.14 * (1.0 - self.k_smoke * 0.6),
                true,
            );
        }

        for yi in y0..y1 {
            let dy = (yi as f64 + 0.5 - cy) / ry.max(0.8);
            for xi in x0..x1 {
                let dx = (xi as f64 + 0.5 - cx) / rx.max(1.2);
                let r = (dx * dx + dy * dy).sqrt();
                if r <= 1.05 {
                    if r > 0.66 {
                        let bezel = if dx < -0.15 && dy < 0.15 {
                            pal.brass_hi
                        } else if dx > 0.25 && dy > 0.25 {
                            pal.brass_dark
                        } else {
                            pal.brass
                        };
                        p.set(xi as f64, yi as f64, bezel, true);
                    } else {
                        // Backlit cream dial face with red high-pressure zone on right
                        let hot = dx > 0.25 && dy < 0.1;
                        let face = if hot {
                            mix(pal.dial_face, pal.dial_hot, 0.55)
                        } else {
                            pal.dial_face
                        };
                        p.set(xi as f64, yi as f64, face, false);
                    }
                }
            }
        }

        // Sweep needle from 215° (lower-left zero) clockwise over top to -35° (lower-right max)
        let v = clamp01(value);
        let ang = lerp(PI * 1.22, -PI * 0.22, v);
        let ncol = if v > 0.78 { pal.dial_hot } else { pal.needle };
        if rx >= 4.2 && ry >= 2.2 {
            // Large gauge: razor-sharp braille needle inside un-kept cream face
            let nx = cx + ang.cos() * (rx * 0.60);
            let ny = cy * 2.0 - ang.sin() * (ry * 1.15);
            safe_dot_line(p, cx, cy * 2.0, nx, ny, ncol);
            p.set(cx, cy, pal.brass_dark, true);
        } else {
            // Compact/medium gauge: crisp solid QUAD needle sweeping across the face
            let tx = cx + ang.cos() * (rx * 0.50);
            let ty = cy - ang.sin() * (ry * 0.50);
            if rx >= 3.4 {
                let mx = cx + ang.cos() * (rx * 0.26);
                let my = cy - ang.sin() * (ry * 0.26);
                p.set(mx, my, ncol, true);
            }
            p.set(tx, ty, ncol, true);
            if rx >= 2.4 {
                p.set(cx, cy, pal.brass_dark, true);
            }
        }
    }

    /// Huge round-bottom boiling flask with brass tripod cradle, swirling convective
    /// reagent, animated meniscus wave, curved specular glass crescent, and hollow ringed bubbles.
    #[allow(clippy::too_many_arguments)]
    fn draw_round_flask(
        &self,
        p: &mut Painter,
        pal: &Pal,
        cx: f64,
        cy: f64,
        rx: f64,
        ry: f64,
        bench_y: f64,
        fill: f64,
        work: f64,
        d: &PixelDials,
    ) {
        let breathe = 0.86 + 0.14 * (d.t * 0.065 + self.seed).sin();
        let glow_a = (0.16 + 0.34 * d.night + work * 0.22) * breathe * (1.0 - self.k_smoke * 0.45);
        soft_orb(p, cx, cy, rx * 2.5, pal.liquid, glow_a, true);

        // Retort stand vertical steel rod & horizontal brass clamp behind flask
        if p.w >= 38 && p.h >= 12 {
            let rod_x = (cx - rx - 1.6).max(1.0);
            let neck_top = (cy - ry - (ry * 0.55).clamp(1.0, 2.8)).max(1.0);
            for yi in (neck_top.floor() as usize)..(bench_y.floor() as usize).min(p.h) {
                p.set(rod_x, yi as f64, pal.steel_dark, true);
            }
            p.rect(rod_x - 0.5, bench_y - 1.0, 3.0, 1.0, pal.steel, true);
            let clamp_y = (cy - ry - 0.8).max(1.0);
            p.rect(rod_x, clamp_y, (cx - rod_x).max(1.0), 0.9, pal.brass, true);
        }

        // Brass tripod legs & horizontal wire gauze ring cradling the bottom of the flask
        let gauze_y = (cy + ry + 0.1).min(bench_y - 0.5);
        let leg_top_l = cx - rx * 0.62;
        let leg_top_r = cx + rx * 0.62;
        let leg_bot_l = cx - rx * 0.86;
        let leg_bot_r = cx + rx * 0.86;
        if bench_y - gauze_y >= 1.0 {
            let steps = ((bench_y - gauze_y) * 1.6).ceil().max(2.0) as usize;
            for i in 0..=steps {
                let f = i as f64 / steps as f64;
                let ly = lerp(gauze_y, bench_y - 0.2, f);
                p.set(lerp(leg_top_l, leg_bot_l, f), ly, pal.brass_hi, true);
                p.set(lerp(leg_top_r, leg_bot_r, f), ly, pal.brass_dark, true);
            }
        }
        p.rect(
            leg_top_l,
            gauze_y,
            (leg_top_r - leg_top_l + 1.0).max(2.0),
            0.9,
            pal.brass,
            true,
        );

        let liq_top = cy + ry - (ry * 1.92 * clamp01(fill));
        let x0 = (cx - rx - 1.0).floor().max(0.0) as usize;
        let x1 = ((cx + rx + 1.2).ceil() as usize).min(p.w);
        let y0 = (cy - ry - 1.0).floor().max(0.0) as usize;
        let y1 = ((cy + ry + 1.0).ceil() as usize).min(p.h);
        let rim_inner = if rx >= 6.0 { 0.81 } else { 0.74 };

        for yi in y0..y1 {
            let yf = yi as f64 + 0.5;
            let dy = (yf - cy) / ry.max(0.7);
            for xi in x0..x1 {
                let xf = xi as f64 + 0.5;
                let dx = (xf - cx) / rx.max(1.0);
                let dist = (dx * dx + dy * dy).sqrt();
                if dist > 1.04 {
                    continue;
                }
                let wave = (xf * 0.72 + self.boil_t * 2.1).sin() * (0.05 + work * 0.38)
                    + (xf * 1.35 - self.boil_t * 1.4).cos() * (work * 0.16);
                let surf_y = liq_top + wave;

                if dist > rim_inner {
                    // Crisp solid glass shell + curved specular highlight + frost / soot tint
                    let spec = dx < -0.22 && dy < 0.30 && dx > -0.96;
                    let back_rim = dx > 0.45 && dy > 0.15;
                    let mut rim = if spec {
                        pal.glass_hi
                    } else if back_rim {
                        mix(pal.glass, pal.liquid_hi, 0.32)
                    } else {
                        pal.glass
                    };
                    if self.k_smoke > 0.15 && dy < -0.15 {
                        rim = mix(rim, pal.glass_soot, self.k_smoke * 0.65);
                    }
                    if self.k_blue > 0.20 && dy > 0.05 {
                        let cryst = hash(xi as f64, yi as f64, self.seed + 71.0);
                        rim = mix(
                            rim,
                            if cryst > 0.65 {
                                pal.frost_hi
                            } else {
                                pal.frost
                            },
                            self.k_blue * 0.78,
                        );
                    }
                    blend_px(p, xi as f64, yi as f64, rim, 0.90, true);
                } else if yf >= surf_y {
                    // Multi-layer swirling convective reagent
                    let df = clamp01((yf - surf_y) / (cy + ry - surf_y).max(0.6));
                    let conv_a = (dx * 3.4 - self.boil_t * 1.5 + dy * 2.2).sin();
                    let conv_b = (dx * 2.1 + self.boil_t * 1.9 - dy * 3.0).cos();
                    let swirl = 0.5 + 0.5 * (conv_a * 0.6 + conv_b * 0.4);
                    let is_meniscus = (yf - surf_y) < 0.85;
                    let is_spec = dx > -0.68 && dx < -0.36 && dy < 0.35 && dy > -0.45 && rx >= 4.5;
                    let mut col = if is_meniscus {
                        mix(pal.liquid_hi, 0xffffff, 0.20 + work * 0.22)
                    } else if df < 0.38 {
                        mix(pal.liquid_hi, pal.liquid, df / 0.38 * 0.72)
                    } else {
                        let base = mix(pal.liquid, pal.liquid_dark, (df - 0.38) / 0.62 * 0.78);
                        mix(base, pal.liquid_mid, swirl * (0.25 + work * 0.35))
                    };
                    // Warm burner glow illuminating very bottom of flask liquid
                    if dy > 0.48 && dx.abs() < 0.48 && !self.ps.dials.at_rest() {
                        col = mix(col, pal.flame_mid, 0.14 + work * 0.24);
                    }
                    if is_spec {
                        col = mix(col, pal.glass_hi, 0.48);
                    }
                    if d.night > 0.35 && dist < 0.26 && dy > 0.05 && dy < 0.45 {
                        p.lamp(
                            xi as f64,
                            yi as f64,
                            mix(col, pal.liquid_hi, 0.35 * breathe),
                        );
                    } else {
                        // Keep meniscus & inner specular crisp; leave deep interior `keep: false`
                        // so hollow ringed bubbles can float cleanly inside wide flasks!
                        p.set(
                            xi as f64,
                            yi as f64,
                            col,
                            is_meniscus || is_spec || rx < 4.5,
                        );
                    }
                } else {
                    // Upper glass dome interior with shimmering vapor & soot under Smoke
                    let is_dome_spec =
                        dx > -0.68 && dx < -0.32 && dy < -0.12 && dy > -0.65 && rx >= 4.2;
                    if is_dome_spec {
                        blend_px(p, xi as f64, yi as f64, pal.glass_hi, 0.72, true);
                    } else {
                        let v_col = if self.k_smoke > 0.25 {
                            mix(pal.vapor, pal.glass_soot, self.k_smoke * 0.72)
                        } else {
                            mix(pal.glass, pal.vapor, 0.35 + work * 0.55)
                        };
                        blend_px(p, xi as f64, yi as f64, v_col, 0.16 + work * 0.24, false);
                    }
                }
            }
        }

        // Flared ground-glass flask neck & rubber/brass stopper adapter
        let neck_hw = (rx * 0.28).clamp(1.0, 2.2);
        let neck_h = (ry * 0.56).clamp(1.0, 2.8);
        let ny0 = (cy - ry - neck_h + 0.4).max(0.0);
        let ny1 = (cy - ry + 0.5).min(p.h as f64);
        for ny in (ny0.floor() as usize)..(ny1.ceil() as usize).min(p.h) {
            let yf = ny as f64;
            let flare = if ny == ny0.floor() as usize { 0.4 } else { 0.0 };
            p.set(cx - neck_hw - flare, yf, pal.glass_hi, true);
            p.set(cx + neck_hw + flare, yf, pal.glass, true);
            if neck_hw >= 1.4 {
                blend_px(p, cx, yf, pal.vapor, 0.25 + work * 0.32, false);
            }
        }
        // Brass ground-joint collar ring at top of neck
        if ny0 >= 0.4 {
            p.rect(
                cx - neck_hw * 0.9,
                ny0,
                (neck_hw * 1.8).max(1.4),
                0.9,
                pal.cork,
                true,
            );
        }

        // Rising hollow ringed braille bubbles & effervescent beads strictly inside plain liquid
        let at_rest = self.ps.dials.at_rest();
        let n_bub = if at_rest {
            1
        } else {
            2 + (work * 7.0) as usize
        };
        let liq_span = (cy + ry * 0.78 - (liq_top + 0.8)).max(0.0);
        if liq_span >= 1.2 && rx >= 4.5 {
            for i in 0..n_bub {
                let fi = i as f64;
                let spd = 0.22 + work * 0.52 + hash1(fi * 13.7 + self.seed) * 0.14;
                let prog = (self.boil_t * spd + hash1(fi * 29.1 + self.seed)) % 1.0;
                let wobble = (prog * TAU + fi * 2.1).sin() * 0.45;
                let bx = cx + (hash1(fi * 43.3 + self.seed) - 0.5) * rx * 1.0 + wobble;
                let by = (cy + ry * 0.68 - prog * liq_span) * 2.0;
                if at_rest {
                    if (d.t * 0.06 + fi).sin() > 0.68 {
                        safe_dot(p, bx, by, pal.liquid_hi);
                    }
                } else if rx >= 6.8 && liq_span >= 2.6 && i % 3 == 0 {
                    // Crisp hollow ringed boiling bubble
                    let br = lerp(0.85, 1.35, prog);
                    safe_dot_ring(p, bx, by, br, pal.liquid_hi);
                } else {
                    safe_dot(p, bx, by, pal.liquid_hi);
                }
            }
        }

        // Sparkly frost crystals clinging around flask shoulder on Blue cryogenic tint
        if self.k_blue > 0.28 {
            for i in 0..5 {
                let ang = lerp(0.25, PI - 0.25, i as f64 / 4.0);
                let fx = cx + ang.cos() * (rx + 0.6);
                let fy = cy + ang.sin() * (ry + 0.3);
                if (i + (d.t * 0.12) as usize) % 2 == 0 {
                    safe_dot(p, fx, fy * 2.0, pal.frost_hi);
                }
            }
        }
    }

    /// Large sculpted conical Erlenmeyer receiver flask with graduation ticks,
    /// swirling liquid, magnetic hotplate stir-bar, and micro-crown drop splash.
    #[allow(clippy::too_many_arguments)]
    fn draw_erlenmeyer(
        &self,
        p: &mut Painter,
        pal: &Pal,
        cx: f64,
        base_y: f64,
        half_w: f64,
        height: f64,
        fill: f64,
        work: f64,
        show_stirrer: bool,
        d: &PixelDials,
    ) {
        let plate_h = if show_stirrer { 1.0 } else { 0.0 };
        let flask_base = (base_y - plate_h).max(1.5);
        let f_h = (height - plate_h).max(2.2);

        // Ambient colored bounce glow
        let glow_a = (0.12 + 0.28 * d.night + work * 0.12)
            * clamp01(fill + 0.22)
            * (1.0 - self.k_smoke * 0.48);
        soft_orb(
            p,
            cx,
            flask_base - f_h * 0.32,
            half_w * 2.25,
            pal.liquid,
            glow_a,
            true,
        );

        // Sleek brushed-steel magnetic stirrer base plate with tiny warm indicator LED
        if show_stirrer {
            p.rect(
                cx - half_w * 1.08,
                flask_base,
                half_w * 2.16,
                1.0,
                pal.steel_dark,
                true,
            );
            p.set(cx - half_w * 0.72, flask_base, pal.steel, true);
            let led = if self.ps.dials.at_rest() {
                0x805a20
            } else if self.k_blue > 0.25 {
                0x6ee6ff
            } else {
                0x52ff9a
            };
            p.lamp(cx + half_w * 0.72, flask_base, led);
        }

        let top_y = (flask_base - f_h).max(0.0);
        let neck_end = top_y + f_h * 0.24;
        let liq_y = flask_base - f_h * 0.72 * clamp01(fill);
        let neck_hw = (half_w * 0.28).clamp(0.8, 1.9);

        let y0 = top_y.floor().max(0.0) as usize;
        let y1 = (flask_base.ceil() as usize).min(p.h);
        for yi in y0..y1 {
            let yf = yi as f64 + 0.5;
            let hw = if yf < neck_end {
                neck_hw + if yi == y0 { 0.35 } else { 0.0 }
            } else {
                let f = clamp01((yf - neck_end) / (flask_base - neck_end).max(1.0));
                lerp(neck_hw, half_w, f.powf(0.92))
            };
            let xl = (cx - hw).round().max(0.0) as usize;
            let xr = ((cx + hw).round() as usize).min(p.w.saturating_sub(1));
            if xl > xr {
                continue;
            }
            let is_bot = yi + 1 == y1;
            let tick_row = f_h >= 6.5 && (yi % 2 == 0) && yf > neck_end + 0.6 && !is_bot;

            for xi in xl..=xr {
                let xf = xi as f64 + 0.5;
                let edge = xi == xl || xi == xr || is_bot;
                if edge {
                    let mut rim = if xf < cx { pal.glass_hi } else { pal.glass };
                    if self.k_blue > 0.22 && yf > liq_y {
                        rim = mix(rim, pal.frost, self.k_blue * 0.72);
                    }
                    p.set(xi as f64, yi as f64, rim, true);
                } else {
                    // Subtle vortex dip in center when magnetic stir-bar spins fast
                    let u = (xf - cx) / hw.max(0.6);
                    let vortex = (1.0 - u * u) * work * 0.42;
                    let ripple = (u * 5.0 + self.boil_t * 2.0).cos() * self.ripple_k * 0.36;
                    let sy = liq_y + vortex + ripple;
                    if yf >= sy {
                        let df = clamp01((yf - sy) / (flask_base - sy).max(0.5));
                        let swirl = 0.5 + 0.5 * (u * 3.2 + self.stir_ang * 1.4).sin();
                        let top_surf = (yf - sy) < 0.85;
                        let is_grad = tick_row && xi == xl + 1 && half_w >= 4.0;
                        let mut c = if top_surf {
                            mix(pal.liquid_hi, 0xffffff, 0.16 + self.ripple_k * 0.55)
                        } else {
                            let base = mix(pal.liquid, pal.liquid_dark, df * 0.60);
                            mix(base, pal.liquid_mid, swirl * 0.32 * (0.2 + work))
                        };
                        if is_grad {
                            c = mix(c, pal.glass_hi, 0.55);
                        }
                        let is_night_core = d.night > 0.4 && u.abs() < 0.22 && df > 0.3 && df < 0.7;
                        if is_night_core {
                            p.lamp(xi as f64, yi as f64, mix(c, pal.liquid_hi, 0.28));
                        } else {
                            p.set(xi as f64, yi as f64, c, top_surf || is_grad || half_w < 3.8);
                        }
                    } else {
                        blend_px(p, xi as f64, yi as f64, pal.glass, 0.14, false);
                    }
                }
            }
        }

        // Oscillating white PTFE magnetic stir-bar spinning on the flask floor
        if show_stirrer && half_w >= 2.8 && fill > 0.12 {
            let span = self.stir_ang.cos() * (half_w * 0.48).min(2.6);
            let sy = (flask_base - 1.0).max(top_y + 1.0);
            p.set(cx - span, sy, pal.stir_bar, true);
            p.set(cx + span, sy, pal.stir_bar, true);
            if span.abs() < 0.6 {
                p.set(cx, sy, 0xffffff, true);
            }
        }

        // Crisp micro-crown splash droplets when a condensate bead plinks into the surface
        if self.splash_k > 0.08 && half_w >= 2.4 {
            let lift = (1.0 - self.splash_k) * 2.4;
            let arc = (self.splash_k * PI).sin() * 2.2;
            let sy = (liq_y * 2.0 - arc).max(top_y * 2.0);
            safe_dot(p, cx - 0.8 - lift * 0.6, sy, pal.liquid_hi);
            safe_dot(p, cx + 0.8 + lift * 0.6, sy, pal.liquid_hi);
        }
    }

    /// Sweeping curved glass siphon return line glowing brightly when the receiver drains back.
    #[allow(clippy::too_many_arguments)]
    fn draw_siphon_return(
        &self,
        p: &mut Painter,
        pal: &Pal,
        fx: f64,
        fy: f64,
        rx: f64,
        ry: f64,
        low_y: f64,
        d: &PixelDials,
    ) {
        let span = (rx - fx).abs().max(2.0);
        let steps = (span * 1.5).ceil() as usize;
        for i in 0..=steps {
            let f = i as f64 / steps as f64;
            let sx = lerp(rx, fx, f);
            let arch = (1.0 - f) * (1.0 - f) * ry + 2.0 * (1.0 - f) * f * low_y + f * f * fy;
            if self.siphoning {
                let d_pulse = (f - self.siphon_prog).abs();
                let lit = d_pulse < 0.22;
                let col = if lit {
                    mix(pal.liquid, pal.liquid_hi, 1.0 - d_pulse / 0.22)
                } else {
                    mix(pal.glass, pal.liquid, 0.45)
                };
                safe_dot(p, sx, arch * 2.0, col);
                if lit {
                    add_px(p, sx, arch, pal.liquid, 0.28 + d.night * 0.26);
                }
            } else if i % 2 == 0 {
                safe_dot(p, sx, arch * 2.0, mix(pal.wall_bot, pal.glass, 0.45));
            }
        }
    }

    /// Twin curved copper Jacob's ladder horns launching smooth climbing arcs at level 5–10.
    #[allow(clippy::too_many_arguments)]
    fn draw_jacobs_ladder(
        &self,
        p: &mut Painter,
        pal: &Pal,
        cx: f64,
        bench_y: f64,
        height: f64,
        work: f64,
        d: &PixelDials,
    ) {
        if height < 2.4 {
            return;
        }
        // Insulated dark base plinth with twin brass terminals
        let plinth_y = (bench_y - 1.0).max(0.0);
        p.rect(cx - 2.2, plinth_y, 4.4, 1.0, pal.steel_dark, true);
        p.set(cx - 1.2, plinth_y, pal.brass, true);
        p.set(cx + 1.2, plinth_y, pal.brass, true);

        let base_dy = plinth_y * 2.0;
        let top_dy = (plinth_y - height).max(1.0) * 2.0;
        let steps = (base_dy - top_dy).ceil().max(4.0) as usize;
        for i in 0..=steps {
            let f = i as f64 / steps as f64;
            let flare = 1.15 + f.powf(1.35) * (height * 0.42).clamp(1.2, 2.8);
            let yy = lerp(base_dy, top_dy, f);
            let c_l = if i % 2 == 0 {
                pal.copper_hi
            } else {
                pal.copper
            };
            safe_dot(p, cx - flare, yy, c_l);
            safe_dot(p, cx + flare, yy, pal.copper);
        }

        // Climbing electric arc at level 5–10 (`work >= 0.42`)
        if work >= 0.42 && !self.ps.dials.at_rest() && self.k_smoke < 0.72 {
            let strength = clamp01((work - 0.42) / 0.58) * (1.0 - self.k_smoke * 0.7);
            let prog = self.ladder_y;
            let ay = lerp(base_dy - 1.0, top_dy + 0.6, prog);
            let hw = 1.15 + prog.powf(1.35) * (height * 0.42).clamp(1.2, 2.8);
            let bow = -(0.8 + prog * 1.4) - (d.t * 0.55 + prog * 6.0).sin().abs() * 0.7;
            let mid_x = cx + (d.t * 0.7 + self.seed).sin() * 0.55;
            let fade = smoothstep(0.0, 0.12, prog) * (1.0 - smoothstep(0.84, 1.0, prog));
            let col = mix(pal.spark, pal.spark_core, clamp01(fade * strength + 0.35));
            safe_dot_line(p, cx - hw, ay, mid_x, ay + bow, col);
            safe_dot_line(p, mid_x, ay + bow, cx + hw, ay, col);
            soft_orb(
                p,
                cx,
                (ay + bow * 0.5) * 0.5,
                2.8 + strength * 1.8,
                pal.spark,
                (0.24 + d.night * 0.32) * fade * strength,
                true,
            );
        }
    }

    /// Compact spinning brass-and-glass micro-centrifuge rotor for wide benches.
    fn draw_centrifuge(&self, p: &mut Painter, pal: &Pal, cx: f64, bench_y: f64, d: &PixelDials) {
        let base_y = (bench_y - 1.0).max(1.0);
        p.rect(cx - 2.5, base_y, 5.0, 1.0, pal.steel_dark, true);
        p.rect(cx - 1.8, (base_y - 1.0).max(0.0), 3.6, 1.0, pal.brass, true);
        let dome_cy = (base_y - 2.3).max(1.0);
        // Spinning angled rotor arms inside glass dome
        let arm_x = self.rotor_ang.cos() * 2.0;
        let arm_y = self.rotor_ang.sin() * 0.7;
        safe_dot_ring(p, cx, dome_cy * 2.0, 2.4, pal.glass);
        safe_dot_line(
            p,
            cx - arm_x,
            (dome_cy - arm_y) * 2.0,
            cx + arm_x,
            (dome_cy + arm_y) * 2.0,
            pal.brass_hi,
        );
        safe_dot(p, cx + arm_x, (dome_cy + arm_y) * 2.0, pal.liquid_hi);
        safe_dot(p, cx - arm_x, (dome_cy - arm_y) * 2.0, pal.bottles[1]);
        if d.night > 0.35 && !self.ps.dials.at_rest() {
            add_px(p, cx, dome_cy, pal.liquid, 0.22 * d.night);
        }
    }

    /// Bold wooden 4-slot companion test-tube rack (`Crew::new(4, ...)`).
    #[allow(clippy::too_many_arguments)]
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
        let rail_y = (top_y + (tube_h * 0.28).clamp(1.0, 2.2)).min(bench_y - 2.0);
        let wide_tube = step >= 3.2;

        // Side wooden uprights + slotted upper rail + heavy lower base
        p.rect(
            x0 - 0.5,
            bench_y - 1.0,
            rack_w + 1.2,
            1.0,
            pal.rack_dark,
            true,
        );
        if tube_h >= 3.0 {
            for yi in (rail_y.floor() as usize)..(bench_y.floor() as usize).min(p.h) {
                p.set(x0 - 0.5, yi as f64, pal.rack, true);
                p.set(x0 + rack_w, yi as f64, pal.rack_dark, true);
            }
            p.rect(x0 - 0.5, rail_y, rack_w + 1.2, 1.0, pal.rack_hi, false);
        }

        for s in 0..slots {
            let tx = (x0 + (s as f64 + 0.5) * step).floor();
            if tx >= p.w as f64 - 0.5 {
                continue;
            }
            let mate = self.crew.in_slot(s);
            let fill = mate.map_or(0.0, |m| m.here * (0.48 + 0.44 * m.busy));
            let mc = mate.map_or(pal.bottles[s % pal.bottles.len()], |m| {
                companion_color(m.slot, m.seed)
            });
            let is_wait = mate.is_some_and(|m| m.waiting && beckon(m, d.t));
            let is_fin = finished(mate);
            let is_fail = failed(mate);
            let is_rest = resting(mate);
            let liq_top = bench_y - 1.0 - (tube_h - 1.2).max(1.0) * fill;

            // Soft night bounce light around active companion tubes
            if let Some(m) = mate {
                if d.night > 0.22 && !is_fail && !is_rest {
                    let gcol = if is_wait { 0xffe066 } else { mc };
                    soft_orb(
                        p,
                        tx + if wide_tube { 0.5 } else { 0.0 },
                        bench_y - tube_h * 0.45,
                        2.6 + m.busy * 1.4,
                        gcol,
                        d.night * (0.18 + m.busy * 0.20) * m.here,
                        true,
                    );
                }
            }

            let y_top_i = top_y.floor().max(0.0) as usize;
            let y_bot_i = (bench_y.floor() as usize).min(p.h);
            for yi in y_top_i..y_bot_i {
                let yf = yi as f64;
                let is_lip = yi == y_top_i;
                let is_base_drop = mate.is_none() && yi + 1 == y_bot_i;
                if fill > 0.08 && yf >= liq_top {
                    let is_surf = (yf - liq_top) < 0.85;
                    let mut active_c = if is_fin {
                        mix(mc, 0xffffff, 0.70)
                    } else if is_fail {
                        0x585262
                    } else if is_rest {
                        mix(mc, 0x161b24, 0.52)
                    } else if is_surf {
                        mix(mc, 0xffffff, 0.34)
                    } else {
                        mc
                    };
                    if self.k_blue > 0.25 && yi + 1 == y_bot_i {
                        active_c = mix(active_c, pal.frost, self.k_blue * 0.55);
                    }
                    if is_wait && is_surf {
                        p.lamp(tx, yf, 0xffe46e);
                    } else if d.night > 0.32 && !is_rest && !is_fail && (is_surf || yi % 2 == 0) {
                        p.lamp(tx, yf, active_c);
                    } else {
                        p.set(tx, yf, active_c, true);
                    }
                    if wide_tube {
                        let right_c = mix(active_c, 0x0c1018, 0.22);
                        p.set(tx + 1.0, yf, right_c, true);
                    }
                } else if is_base_drop {
                    // Inviting softly-lit resting bottom drop when slot is empty
                    let drop_c = mix(pal.glass, pal.bottles[s % pal.bottles.len()], 0.42);
                    blend_px(p, tx, yf, drop_c, 0.62, true);
                    if wide_tube {
                        blend_px(p, tx + 1.0, yf, pal.glass, 0.45, true);
                    }
                } else {
                    // Sleek gleaming empty glass tube silhouette
                    let gc = if is_lip { pal.glass_hi } else { pal.glass };
                    blend_px(p, tx, yf, gc, if is_lip { 0.78 } else { 0.44 }, is_lip);
                    if wide_tube {
                        blend_px(
                            p,
                            tx + 1.0,
                            yf,
                            pal.glass,
                            if is_lip { 0.65 } else { 0.30 },
                            is_lip,
                        );
                    }
                }
            }

            // Wooden upper rack collar accent sitting cleanly across tube front
            if tube_h >= 4.0 && rail_y >= top_y + 1.0 && rail_y < bench_y - 1.5 {
                blend_px(p, tx, rail_y, pal.rack_hi, 0.42, false);
            }

            // Foaming crown / pulsing golden lamp cap / crystal gleam / cute cork-pop puff
            if let Some(m) = mate {
                let cx_dot = tx + if wide_tube { 0.5 } else { 0.0 };
                if m.waiting && beckon(m, d.t) {
                    p.lamp(tx, (top_y - 0.5).max(0.0), 0xffe066);
                    soft_orb(p, cx_dot, top_y, 2.2, 0xffe066, 0.28, true);
                } else if is_fail {
                    let puff = (1.0 - m.here) * 5.2;
                    let py = (top_y * 2.0 - 1.0 - puff).max(0.0);
                    safe_dot(p, cx_dot, py, pal.smoke_puff);
                    safe_dot(
                        p,
                        cx_dot + 1.0,
                        (py - 1.2).max(0.0),
                        mix(pal.smoke_puff, 0xb8b0c4, 0.4),
                    );
                    // Tiny ejected cork spinning upward
                    safe_dot(p, cx_dot - 0.8, (py - 2.4).max(0.0), pal.cork);
                } else if is_fin {
                    let gleam = 0.5 + 0.5 * (d.t * 0.35 + m.seed * TAU).sin();
                    let sy = (top_y * 2.0 - 1.5).max(0.0);
                    safe_dot(p, cx_dot, sy, mix(mc, 0xffffff, 0.6 + 0.4 * gleam));
                    safe_dot(p, cx_dot - 1.0, sy, 0xffffff);
                    safe_dot(p, cx_dot + 1.0, sy, 0xffffff);
                } else if m.busy > 0.45 && !self.ps.dials.at_rest() {
                    let l1 = (d.t * 0.24 + m.seed * TAU) % 3.4;
                    let l2 = (d.t * 0.24 + m.seed * TAU + 1.7) % 3.4;
                    let foam = mix(mc, 0xffffff, 0.58);
                    safe_dot(p, cx_dot, (top_y * 2.0 - 0.8 - l1).max(0.0), foam);
                    safe_dot(p, cx_dot + 0.8, (top_y * 2.0 - 0.8 - l2).max(0.0), mc);
                }
            }
        }
    }

    /// Sweeping double-wall helical glass Liebig condenser with bright pulse slugs.
    #[allow(clippy::too_many_arguments)]
    fn draw_condenser(
        &self,
        p: &mut Painter,
        pal: &Pal,
        x0: f64,
        y0: f64,
        x1: f64,
        y1: f64,
        peak_y: f64,
        recv_liq_dy: f64,
        compact: bool,
        work: f64,
        d: &PixelDials,
    ) {
        let span = (x1 - x0).max(4.0);
        let turns = (span * 0.24).clamp(2.5, 9.0);
        let steps = (span * 2.4).ceil() as usize;
        let jacket_r = if compact { 1.25 } else { 2.15 };

        // Outer translucent double-wall cooling jacket + coolant side stubs
        if !compact {
            for i in 0..=steps {
                let f = i as f64 / steps as f64;
                if !(0.16..=0.84).contains(&f) {
                    continue;
                }
                let bx = lerp(x0, x1, f);
                let arch = (1.0 - f) * (1.0 - f) * y0 + 2.0 * (1.0 - f) * f * peak_y + f * f * y1;
                if i % 2 == 0 {
                    safe_dot(p, bx, arch - jacket_r, pal.glass_hi);
                    safe_dot(p, bx, arch + jacket_r, pal.glass);
                }
                // Faint cool inner water-jacket sheen on wide panels
                if i % 4 == 0 {
                    blend_px(p, bx, arch * 0.5, pal.glass, 0.12 + work * 0.08, false);
                }
            }
        }

        // Inner helical spiral glass coil
        for i in 0..=steps {
            let f = i as f64 / steps as f64;
            let (bx, by, phase) = self.coil_pos(f, x0, y0, x1, y1, peak_y, turns, compact);
            let col = if phase.cos() > 0.0 {
                pal.glass_hi
            } else {
                pal.glass
            };
            safe_dot(p, bx, by, col);
        }

        // Bright glowing condensed liquid pulse slugs sliding smoothly & dripping into receiver
        for dr in &self.drops {
            if dr.prog <= 1.0 {
                for tail in 0..3 {
                    let tf = dr.prog - tail as f64 * 0.028;
                    if tf < 0.0 {
                        continue;
                    }
                    let (bx, by, _) = self.coil_pos(tf, x0, y0, x1, y1, peak_y, turns, compact);
                    let col = if tail == 0 {
                        mix(pal.liquid_hi, 0xffffff, 0.35)
                    } else if tail == 1 {
                        pal.liquid_hi
                    } else {
                        pal.liquid
                    };
                    safe_dot(p, bx, by, col);
                    if tail == 0 {
                        add_px(p, bx, by * 0.5, pal.liquid, 0.36 + d.night * 0.32);
                    }
                }
            } else {
                // Falling plump luminous droplet into Erlenmeyer mouth
                let ff = clamp01((dr.prog - 1.0) / 0.38);
                let dy = lerp(y1, recv_liq_dy, ff * ff);
                safe_dot(p, x1, dy, mix(pal.liquid_hi, 0xffffff, 0.4));
                safe_dot(p, x1, (dy - 1.0).max(y1), pal.liquid);
                add_px(p, x1, dy * 0.5, pal.liquid, 0.28 + d.night * 0.28);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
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
    ) -> (f64, f64, f64) {
        let bx = lerp(x0, x1, f);
        let arch = (1.0 - f) * (1.0 - f) * y0 + 2.0 * (1.0 - f) * f * peak_y + f * f * y1;
        let mid_env = smoothstep(0.12, 0.28, f) * (1.0 - smoothstep(0.72, 0.88, f));
        let amp = if compact { 0.85 } else { 1.7 };
        let phase = f * TAU * turns;
        (bx, arch + phase.sin() * amp * mid_env, phase)
    }

    /// Animated Bunsen burner with warm resting pilot lamp -> roaring blue-gold cone.
    fn draw_flame(
        &self,
        p: &mut Painter,
        pal: &Pal,
        cx: f64,
        top_y: f64,
        bench_y: f64,
        work: f64,
        d: &PixelDials,
    ) {
        // Radial warm firelight pool across the wooden bench and backdrop
        let at_rest = self.ps.dials.at_rest();
        let glow_r = if at_rest { 2.8 } else { 4.2 + work * 5.2 };
        let glow_a = if at_rest {
            0.12 + d.night * 0.16
        } else {
            (0.20 + work * 0.26 + d.night * 0.22) * (1.0 - self.k_smoke * 0.45)
        };
        soft_orb(p, cx, bench_y - 0.5, glow_r, pal.flame_glow, glow_a, true);

        if at_rest {
            let b = 0.58 + 0.42 * (d.t * 0.065 + self.seed).sin();
            p.lamp(
                cx,
                (top_y - 0.5).max(0.0),
                mix(0x885418, 0xffc44d, 0.42 + 0.45 * b),
            );
        } else {
            let flick_a = 0.5 + 0.5 * (d.t * 0.48 + self.seed).sin();
            let flick_b = 0.5 + 0.5 * (d.t * 0.82 + self.seed + PI * 0.7).cos();
            let sway = (d.t * 0.62 + self.seed).sin() * work * 0.35;
            let fy0 = (top_y - 0.5).max(0.0);
            p.lamp(cx, fy0, pal.flame_core);
            if work > 0.15 {
                blend_px(
                    p,
                    cx + sway * 0.5,
                    (top_y - 1.3).max(0.0),
                    pal.flame_mid,
                    0.82 + flick_a * 0.18,
                    true,
                );
            }
            if work > 0.48 && top_y >= 2.2 {
                blend_px(
                    p,
                    cx + sway,
                    (top_y - 2.1).max(0.0),
                    pal.flame_out,
                    0.68 + flick_b * 0.28,
                    true,
                );
            }
            let side_a = (0.28 + work * 0.36) * (0.65 + 0.35 * flick_a);
            add_px(p, cx - 1.0, fy0, pal.flame_out, side_a);
            add_px(p, cx + 1.0, fy0, pal.flame_out, side_a);
        }
    }

    /// Flanking bench specimen jars & extra glowing bottles so ultra-wide strips (`120×5`) feel full.
    fn draw_side_specimen(
        &self,
        p: &mut Painter,
        pal: &Pal,
        cx: f64,
        bench_y: f64,
        idx: usize,
        d: &PixelDials,
    ) {
        let col = pal.bottles[idx % pal.bottles.len()];
        let h = if idx % 2 == 0 { 4.0 } else { 3.0 };
        let top = (bench_y - h).max(1.0);
        if d.night > 0.25 {
            soft_orb(p, cx, bench_y - h * 0.5, 3.2, col, d.night * 0.22, true);
        }
        for yi in (top.floor() as usize)..(bench_y.floor() as usize).min(p.h) {
            let yf = yi as f64;
            let is_top = yi == top.floor() as usize;
            let is_liq = yf >= top + 1.2;
            p.set(
                cx - 1.0,
                yf,
                if is_top { pal.cork } else { pal.glass_hi },
                true,
            );
            p.set(
                cx,
                yf,
                if is_top {
                    pal.cork
                } else if is_liq {
                    mix(col, 0xffffff, 0.18 * (d.t * 0.08 + idx as f64).sin().abs())
                } else {
                    pal.glass
                },
                true,
            );
            p.set(
                cx + 1.0,
                yf,
                if is_top { pal.cork } else { pal.glass },
                true,
            );
        }
    }

    fn render_tall(&self, p: &mut Painter, pal: &Pal, bench_y: f64, work: f64, d: &PixelDials) {
        let w = p.w as f64;
        let h = p.h as f64;
        let cx = w * 0.50;

        // 1. Top stainless overhead fume exhaust hood + high wall apothecary shelves
        let hood_bot = (h * 0.09).clamp(3.0, 9.0);
        self.draw_fume_hood(p, pal, cx, hood_bot, (w * 0.28).clamp(5.0, 12.0), work, d);
        if w >= 32.0 {
            let side_w = (cx - w * 0.28 - 2.0).max(4.0);
            self.draw_potion_shelf(p, pal, 1.0, hood_bot + 1.0, side_w, 11.0, work, d);
            self.draw_potion_shelf(
                p,
                pal,
                w - side_w - 1.0,
                hood_bot + 1.0,
                side_w,
                23.0,
                work,
                d,
            );
        }

        // 2. Upper gallery shelf: 4-slot companion test-tube rack + glowing reagent bottles
        let rack_shelf = (h * 0.23).clamp(9.0, 24.0);
        p.rect(
            1.0,
            rack_shelf,
            (w - 2.0).max(4.0),
            1.0,
            pal.bench_edge,
            true,
        );
        p.rect(
            1.0,
            rack_shelf + 1.0,
            (w - 2.0).max(4.0),
            1.0,
            pal.shelf_dark,
            true,
        );
        let rack_w = (w * 0.56).clamp(10.0, 24.0);
        self.draw_tube_rack(
            p,
            pal,
            (w - rack_w) * 0.5,
            rack_shelf,
            rack_w,
            (rack_shelf - hood_bot - 2.2).clamp(3.5, 9.5),
            d,
        );

        // 3. Mid gallery shelf: large sculpted Erlenmeyer receiver flask + flanking potions
        let recv_shelf = (h * 0.40).clamp(16.0, 42.0);
        p.rect(
            2.0,
            recv_shelf,
            (w - 4.0).max(4.0),
            1.0,
            pal.bench_edge,
            true,
        );
        let e_hw = (w * 0.16).clamp(3.0, 7.2);
        let e_h = (recv_shelf - rack_shelf - 2.5).clamp(4.0, 11.5);
        self.draw_erlenmeyer(
            p,
            pal,
            cx,
            recv_shelf,
            e_hw,
            e_h,
            self.recv_fill,
            work,
            w >= 26.0,
            d,
        );
        if w >= 34.0 {
            let sw = (cx - e_hw - 3.5).max(4.0);
            self.draw_potion_shelf(p, pal, 1.5, recv_shelf - 4.0, sw, 37.0, work, d);
            self.draw_potion_shelf(p, pal, w - sw - 1.5, recv_shelf - 4.0, sw, 49.0, work, d);
        }

        // 4. Lower-mid wall bays: twin live analog brass dial gauges + lower bottle shelves
        let mid_y = lerp(recv_shelf, bench_y, 0.36);
        if w >= 30.0 {
            let g_rx = (w * 0.11).clamp(2.5, 4.6);
            let g_ry = (g_rx * 0.58).clamp(1.6, 2.8);
            self.draw_dial_gauge(p, pal, w * 0.17, mid_y, g_rx, g_ry, self.gauge_p, d);
            self.draw_dial_gauge(p, pal, w * 0.83, mid_y, g_rx, g_ry, self.gauge_temp, d);
            let sw = (w * 0.24).clamp(5.0, 11.0);
            self.draw_potion_shelf(p, pal, 1.5, mid_y + g_ry + 7.5, sw, 61.0, work, d);
            self.draw_potion_shelf(p, pal, w - sw - 1.5, mid_y + g_ry + 7.5, sw, 73.0, work, d);
        }

        // 5. Bottom bench: roaring Bunsen burner + brass tripod + giant round boiling flask
        let burner_h = (h * 0.055).clamp(2.0, 5.2);
        let rx = (w * 0.27).clamp(4.0, 11.5);
        let ry = (rx * 0.56).clamp(2.4, 6.6);
        let f_cy = (bench_y - burner_h - ry - 0.5).max(recv_shelf + ry + 8.0);

        p.rect(cx - 1.6, bench_y - burner_h, 3.2, burner_h, pal.brass, true);
        p.rect(cx - 2.6, bench_y - 1.0, 5.2, 1.0, pal.brass_dark, true);
        self.draw_flame(p, pal, cx, bench_y - burner_h, bench_y, work, d);

        self.draw_round_flask(
            p,
            pal,
            cx,
            f_cy,
            rx,
            ry,
            bench_y,
            0.60 - self.recv_fill * 0.15,
            work,
            d,
        );

        // Mini Jacob's ladder on lower-right bench flank beside giant boiling flask
        if w >= 38.0 {
            self.draw_jacobs_ladder(p, pal, w * 0.86, bench_y, 6.0, work, d);
        }

        // 6. Soaring double-wall coiled Vigreux distillation column connecting flask -> receiver
        let col_bot = (f_cy - ry - 1.4).max(recv_shelf + 2.0) * 2.0;
        let col_top = (recv_shelf + 1.2) * 2.0;
        let amp = (rx * 0.52).clamp(2.0, 5.2);
        let turns = ((col_bot - col_top) * 0.09).clamp(3.0, 7.5);
        let steps = ((col_bot - col_top) * 1.35).ceil().max(12.0) as usize;
        for i in 0..=steps {
            let f = i as f64 / steps as f64;
            let yy = lerp(col_bot, col_top, f);
            let phase = f * TAU * turns;
            let xx = cx + phase.sin() * amp;
            if i % 2 == 0 {
                safe_dot(p, cx - amp - 1.2, yy, pal.glass_hi);
                safe_dot(p, cx + amp + 1.2, yy, pal.glass);
            }
            safe_dot(
                p,
                xx,
                yy,
                if phase.cos() > 0.0 {
                    pal.glass_hi
                } else {
                    pal.glass
                },
            );
        }
        for dr in &self.drops {
            for tail in 0..3 {
                let f = dr.prog - tail as f64 * 0.03;
                if !(0.0..=1.0).contains(&f) {
                    continue;
                }
                let yy = lerp(col_bot, col_top, f);
                let xx = cx + (f * TAU * turns).sin() * amp;
                safe_dot(
                    p,
                    xx,
                    yy,
                    if tail == 0 { pal.liquid_hi } else { pal.liquid },
                );
                if tail == 0 {
                    add_px(p, xx, yy * 0.5, pal.liquid, 0.36 + d.night * 0.30);
                }
            }
        }

        // Side vertical glowing siphon return line running along the left back down to flask
        let siph_x = (cx - rx * 0.85).max(2.0);
        let s_steps = ((f_cy - recv_shelf).max(4.0) * 2.0).ceil() as usize;
        for i in 0..=s_steps {
            let f = i as f64 / s_steps as f64;
            let yy = lerp(recv_shelf - 1.0, f_cy - ry * 0.4, f);
            if self.siphoning {
                let dp = (f - self.siphon_prog).abs();
                let lit = dp < 0.18;
                safe_dot(
                    p,
                    siph_x,
                    yy * 2.0,
                    if lit { pal.liquid_hi } else { pal.liquid },
                );
                if lit {
                    add_px(p, siph_x, yy, pal.liquid, 0.34 + d.night * 0.25);
                }
            } else if i % 3 == 0 {
                safe_dot(p, siph_x, yy * 2.0, pal.glass);
            }
        }
    }

    fn render_band(&self, p: &mut Painter, pal: &Pal, bench_y: f64, work: f64, d: &PixelDials) {
        let w = p.w as f64;
        let h = p.h as f64;
        let compact = w < 38.0 || h < 11.0;
        let ultra_wide = w >= 112.0;
        let show_rack = w >= 26.0;

        // Frame main bench cluster tightly at 15x4 and 24x8; fill wide 120x5 spans cleanly!
        let (x_pad, span_w) = if ultra_wide {
            let main_w = (w * 0.56).min(126.0);
            ((w - main_w) * 0.5, main_w)
        } else {
            (0.0, w)
        };

        let f_cx = x_pad
            + if show_rack {
                span_w * 0.19
            } else {
                span_w * 0.28
            };
        let r_cx = x_pad
            + if show_rack {
                span_w * 0.58
            } else {
                span_w * 0.72
            };
        // Generous BIG hero proportions even at 15x4 (30x8 px -> ry fills ~50% of bench height!)
        let ry = if compact {
            (bench_y * 0.31).clamp(1.5, 3.0)
        } else {
            (bench_y * 0.26).clamp(2.4, 5.2)
        };
        let rx = if compact {
            (ry * 1.92).min(span_w * 0.165).max(2.6)
        } else {
            (ry * 1.96).min(span_w * 0.145).max(4.4)
        };
        let burner_h = if h < 10.0 {
            1.0
        } else if h < 18.0 {
            1.8
        } else {
            2.6
        };
        let f_cy = (bench_y - burner_h - ry - 0.15).max(ry + if compact { 0.8 } else { 2.6 });

        // --- Upper wall dressing (shelves, glowing potion bottles, analog dials, fume hood) ---
        if w >= 34.0 && h >= 12.0 {
            let hood_bot = (f_cy - ry - 2.4).clamp(2.4, 5.2);
            self.draw_fume_hood(p, pal, f_cx, hood_bot, (rx * 0.92).clamp(3.2, 8.6), work, d);

            // Center analog pressure & temperature brass wall dial gauges
            let mid_x = (f_cx + r_cx) * 0.5;
            let dial_y = if h >= 20.0 { 3.0 } else { 1.9 };
            let g_rx = if h >= 20.0 { 4.0 } else { 2.5 };
            let g_ry = if h >= 20.0 { 2.1 } else { 1.3 };
            let gap = r_cx - f_cx;
            if gap >= g_rx * 4.2 {
                self.draw_dial_gauge(
                    p,
                    pal,
                    mid_x - g_rx * 1.18,
                    dial_y,
                    g_rx,
                    g_ry,
                    self.gauge_p,
                    d,
                );
                self.draw_dial_gauge(
                    p,
                    pal,
                    mid_x + g_rx * 1.18,
                    dial_y,
                    g_rx,
                    g_ry,
                    self.gauge_temp,
                    d,
                );
            } else {
                self.draw_dial_gauge(p, pal, mid_x, dial_y, g_rx, g_ry, self.gauge_p, d);
            }

            // Right & upper reagent shelves packed with vivid glowing potion bottles
            let shelf_y = if h >= 20.0 { 4.5 } else { 3.2 };
            let s_x0 = (r_cx + if h >= 20.0 { 2.0 } else { -0.5 }).max(mid_x + g_rx + 1.8);
            let s_w = (x_pad + span_w - s_x0 - 1.0).max(0.0);
            if s_w >= 5.0 {
                self.draw_potion_shelf(p, pal, s_x0, shelf_y, s_w, 5.0, work, d);
            }
            if h >= 20.0 && s_w >= 8.0 {
                self.draw_potion_shelf(p, pal, s_x0 + 1.0, shelf_y + 4.4, s_w - 1.0, 17.0, work, d);
            }
            // Extra upper-left bottle shelf beside the hood when width permits
            let ls_w = f_cx - rx * 0.92 - 2.0 - x_pad;
            if ls_w >= 5.0 {
                self.draw_potion_shelf(p, pal, x_pad + 1.0, shelf_y, ls_w, 31.0, work, d);
            }
        } else if w >= 26.0 && h >= 8.0 {
            // Compact (15x4 = 30x8, or 120x5 = 240x10): upper corner glowing potion shelf + hood lip
            p.rect(f_cx - rx * 0.72, 0.0, rx * 1.44, 0.9, pal.hood_mid, true);
            p.lamp(f_cx, 0.0, mix(0xffd482, 0x9ce8ff, self.k_blue));
            let s_x0 = r_cx + 3.2;
            let s_w = (x_pad + span_w - s_x0 - 0.8).min(12.0);
            if s_w >= 4.0 {
                self.draw_potion_shelf(p, pal, s_x0, 2.0, s_w, 9.0, work, d);
            }
        }

        // Ultra-wide flanking laboratory wings (`120x5` = `240x10`, etc.)
        if ultra_wide {
            let left_end = (x_pad - 3.0).max(2.0);
            let right_start = (x_pad + span_w + 3.0).min(w - 2.0);
            let wing_shelf_y = (bench_y * 0.36).clamp(2.5, 5.0);
            // Horizontal brass steam/coolant pipe linking wings
            p.rect(0.0, 1.0, left_end, 0.8, pal.copper, false);
            p.rect(
                right_start,
                1.0,
                (w - right_start).max(0.0),
                0.8,
                pal.copper,
                false,
            );
            if left_end >= 12.0 {
                self.draw_potion_shelf(p, pal, 2.0, wing_shelf_y, left_end - 4.0, 41.0, work, d);
                let mut sx = 6.0;
                let mut idx = 0usize;
                while sx < left_end - 4.0 {
                    self.draw_side_specimen(p, pal, sx, bench_y, idx, d);
                    sx += 9.5;
                    idx += 1;
                }
            }
            if w - right_start >= 12.0 {
                self.draw_potion_shelf(
                    p,
                    pal,
                    right_start + 2.0,
                    wing_shelf_y,
                    w - right_start - 4.0,
                    57.0,
                    work,
                    d,
                );
                let mut sx = right_start + 6.0;
                let mut idx = 2usize;
                while sx < w - 5.0 {
                    self.draw_side_specimen(p, pal, sx, bench_y, idx, d);
                    sx += 9.5;
                    idx += 1;
                }
            }
        }

        // --- Lower siphon return pipe connecting Erlenmeyer bottom back to boiling flask ---
        let e_hw = (rx * 0.86).clamp(2.1, 6.8);
        let e_h = (ry * 2.18).clamp(3.0, (bench_y - if compact { 1.4 } else { 3.2 }).max(3.0));
        if w >= 34.0 {
            self.draw_siphon_return(
                p,
                pal,
                f_cx + rx * 0.85,
                f_cy + ry * 0.15,
                r_cx - e_hw * 0.85,
                bench_y - 2.0,
                bench_y - 0.6,
                d,
            );
        }

        // --- Under the condenser: copper Jacob's ladder + optional spinning micro-centrifuge ---
        let mid_gap = (r_cx - e_hw) - (f_cx + rx);
        if w >= 44.0 && mid_gap >= 5.5 {
            let lad_x = lerp(
                f_cx + rx,
                r_cx - e_hw,
                if mid_gap >= 14.0 { 0.36 } else { 0.50 },
            );
            let lad_h = (bench_y * 0.34).clamp(2.5, 6.2);
            self.draw_jacobs_ladder(p, pal, lad_x, bench_y, lad_h, work, d);
            if mid_gap >= 14.0 && h >= 14.0 {
                let cent_x = lerp(f_cx + rx, r_cx - e_hw, 0.74);
                self.draw_centrifuge(p, pal, cent_x, bench_y, d);
            }
        }

        // --- Left Hero: Bunsen burner + Tripod + Round-bottom boiling flask ---
        p.rect(
            f_cx - 1.1,
            bench_y - burner_h,
            2.2,
            burner_h,
            pal.brass,
            true,
        );
        if burner_h >= 1.6 {
            p.rect(f_cx - 1.8, bench_y - 0.9, 3.6, 0.9, pal.brass_dark, true);
        }
        self.draw_flame(p, pal, f_cx, bench_y - burner_h, bench_y, work, d);
        self.draw_round_flask(
            p,
            pal,
            f_cx,
            f_cy,
            rx,
            ry,
            bench_y,
            0.60 - self.recv_fill * 0.14,
            work,
            d,
        );

        // --- Mid-Right Hero: Sculpted Conical Erlenmeyer Receiver Flask ---
        let show_stirrer = w >= 40.0 && h >= 12.0;
        self.draw_erlenmeyer(
            p,
            pal,
            r_cx,
            bench_y,
            e_hw,
            e_h,
            self.recv_fill,
            work,
            show_stirrer,
            d,
        );

        // --- Center: Dramatic Sweeping Double-Wall Helical Glass Liebig Condenser ---
        let neck_h = (ry * 0.56).clamp(1.0, 2.8);
        let c_x0 = f_cx + (rx * 0.24).min(1.8);
        let c_y0 = (f_cy - ry - neck_h * 0.45).max(1.0) * 2.0;
        let c_x1 = r_cx;
        let c_y1 = (bench_y - e_h - 0.25).max(1.4) * 2.0;
        let dial_floor_dy = if w >= 34.0 && h >= 12.0 {
            if h >= 20.0 {
                11.4
            } else {
                7.4
            }
        } else {
            1.2
        };
        let peak_y = (c_y0.min(c_y1) - if compact { 1.4 } else { 2.4 }).max(dial_floor_dy);
        let recv_liq_dy = (bench_y - e_h * 0.70 * self.recv_fill) * 2.0;
        self.draw_condenser(
            p,
            pal,
            c_x0,
            c_y0,
            c_x1,
            c_y1,
            peak_y,
            recv_liq_dy,
            compact,
            work,
            d,
        );

        // --- Far-Right: Bold Wooden 4-Slot Companion Test-Tube Rack ---
        if show_rack {
            let rack_x = (x_pad + span_w * 0.74).max(r_cx + e_hw + 1.5);
            let rack_w = (x_pad + span_w - rack_x - 1.5).max(4.0);
            if rack_x + 3.0 < w {
                let tube_h =
                    (e_h * 0.90).clamp(2.8, (bench_y - if compact { 1.8 } else { 5.5 }).max(2.8));
                self.draw_tube_rack(p, pal, rack_x, bench_y, rack_w, tube_h, d);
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
        let bench_thick = if d.tall {
            (h * 0.05).clamp(2.0, 4.0)
        } else if h >= 20.0 {
            3.0
        } else if h >= 13.0 {
            2.0
        } else {
            1.0
        };
        let bench_y = (h - bench_thick).max(3.0);
        let bench_py = (bench_y.floor() as usize).min(p.h.saturating_sub(1));

        self.draw_backdrop(p, &pal, bench_py, d);

        if d.tall {
            self.render_tall(p, &pal, bench_y, work, d);
        } else {
            self.render_band(p, &pal, bench_y, work, d);
        }

        // Rising vapor & failed-experiment purple-grey billowing fume clouds drawn into hood
        if self.k_smoke > 0.16 {
            let hx = if d.tall { w * 0.50 } else { w * 0.20 };
            for i in 0..3 {
                let fi = i as f64;
                let prog = (d.t * 0.025 + fi * 0.33) % 1.0;
                let px = hx + (prog * TAU + fi * 2.0 + self.seed).sin() * (2.5 + prog * 4.5);
                let py = lerp(bench_y * 0.48, 1.5, prog);
                soft_orb(
                    p,
                    px,
                    py,
                    3.0 + prog * 4.8,
                    pal.smoke_puff,
                    self.k_smoke * (1.0 - prog * 0.55) * 0.36,
                    false,
                );
            }
        }
        for fm in &self.fumes {
            let fx = fm.x * w;
            let fy = fm.y * bench_y * 2.0;
            let k = clamp01(fm.life / fm.max_life.max(0.05));
            let c = if fm.smoke { pal.smoke_puff } else { pal.vapor };
            safe_dot(p, fx, fy, mix(pal.wall_top, c, clamp01(k * 1.35)));
            if fm.smoke && k > 0.45 {
                safe_dot(p, fx + 1.0, fy - 0.6, mix(pal.wall_top, c, k * 0.8));
            }
        }

        // Liquid-nitrogen cryogenic icy mist pooling across & spilling off front edge of bench
        if self.k_blue > 0.06 {
            let mist_top = (bench_y - 2.6 - self.k_blue * 1.8).max(0.0) as usize;
            for yi in mist_top..p.h {
                let yf = yi as f64;
                let above = yf <= bench_y;
                for xi in 0..p.w {
                    let xf = xi as f64;
                    let drift = self.boil_t * 0.28 + yf * 0.55;
                    let n = noise1(xf * 0.14 + drift, self.seed + 55.0);
                    if above {
                        let h_fall = clamp01(1.0 - (bench_y - yf) / (3.0 + self.k_blue * 1.6));
                        let a = self.k_blue * (0.18 + 0.38 * n) * h_fall * h_fall;
                        let mc = if n > 0.68 { pal.frost_hi } else { pal.frost };
                        blend_px(p, xf, yf, mc, clamp01(a), false);
                    } else {
                        // Heavy cryogenic vapor spilling off front bench lip in drifting curtains
                        let spill = noise1(xf * 0.24 - self.boil_t * 0.16, self.seed + 88.0);
                        if spill > 0.42 {
                            let drop_f = clamp01(1.0 - (yf - bench_y) / (bench_thick + 0.8));
                            let a = self.k_blue * (spill - 0.35) * 0.85 * drop_f;
                            blend_px(p, xf, yf, pal.frost_hi, clamp01(a), false);
                        }
                    }
                }
            }
        }

        clear_dots_on_keep(p);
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
        let at_rest = self.ps.dials.at_rest();
        let work = work_factor(&self.ps.dials, d.level);
        self.crew
            .update(&self.ps.dials.agents, self.ps.dials.coverage_boost);
        self.k_smoke = ease_tint(self.k_smoke, d.tint == Tint::Smoke);
        self.k_blue = ease_tint(self.k_blue, d.tint == Tint::Blue);
        self.ripple_k = (self.ripple_k - 0.075).max(0.0);
        self.splash_k = (self.splash_k - 0.10).max(0.0);

        // Smooth inertial boiling, magnetic stirrer, and centrifuge motion
        self.boil_t += if at_rest { 0.018 } else { 0.075 + work * 0.25 };
        let goal_stir = if at_rest { 0.0 } else { 0.10 + work * 0.56 };
        self.stir_vel = approach(self.stir_vel, goal_stir, 0.08);
        self.stir_ang = (self.stir_ang + self.stir_vel) % TAU;
        self.rotor_ang = (self.rotor_ang + self.stir_vel * 0.72) % TAU;

        // Analog wall dial gauges climb smoothly & tremble subtly under pressure
        let tremor = if at_rest {
            0.0
        } else {
            (d.t * 0.73 + self.seed).sin() * (0.012 + work * 0.032)
        };
        let target_p = if at_rest {
            0.08
        } else {
            clamp01((0.18 + work * 0.78) * (1.0 - self.k_smoke * 0.45) + tremor)
        };
        let target_temp = if at_rest {
            0.12
        } else if self.k_blue > 0.3 {
            0.06
        } else {
            clamp01((0.24 + work * 0.72) * (1.0 - self.k_smoke * 0.30) - tremor * 0.6)
        };
        self.gauge_p = approach(self.gauge_p, target_p, 0.06);
        self.gauge_temp = approach(self.gauge_temp, target_temp, 0.045);

        // Climbing Jacob's ladder arc at level 5–10
        if work >= 0.42 && !at_rest {
            self.ladder_y = (self.ladder_y + 0.035 + (work - 0.42) * 0.12) % 1.0;
        } else {
            self.ladder_y = approach(self.ladder_y, 0.0, 0.1);
        }

        // Smooth glowing glass siphon return when Erlenmeyer receiver fills up
        if self.siphoning {
            self.siphon_prog += 0.045 + work * 0.035;
            self.recv_fill = approach(self.recv_fill, 0.26, 0.12);
            if self.siphon_prog >= 1.15 {
                self.siphoning = false;
                self.siphon_prog = 0.0;
            }
        }

        // Spawn glowing condensate liquid slugs along the condenser helix
        if !at_rest && self.rng.f() < (0.045 + work * 0.18) && self.drops.len() < 14 {
            self.drops.push(DropBead {
                prog: 0.0,
                speed: 0.014 + work * 0.030 + self.rng.f() * 0.007,
            });
        }
        let max_prog = if d.tall { 1.0 } else { 1.38 };
        for dr in &mut self.drops {
            if !at_rest {
                dr.prog += dr.speed;
            }
            if dr.prog >= max_prog {
                if !self.siphoning {
                    self.recv_fill = (self.recv_fill + 0.042).min(0.94);
                    if self.recv_fill >= 0.90 {
                        self.siphoning = true;
                        self.siphon_prog = 0.0;
                    }
                }
                self.ripple_k = 1.0;
                self.splash_k = 1.0;
            }
        }
        self.drops.retain(|dr| dr.prog < max_prog);

        // Shimmering vapor wisps & Smoke failure plumes drawn upward into the exhaust hood
        let smoke_on = self.k_smoke > 0.22;
        let fume_p = if smoke_on {
            0.52
        } else if at_rest {
            0.03
        } else {
            0.08 + work * 0.30
        };
        if self.rng.f() < fume_p && self.fumes.len() < 30 {
            let (ox, oy, tx) = if d.tall {
                (0.50, 0.32, 0.50)
            } else {
                let fx = if d.columns >= 56 {
                    0.32
                } else if d.columns >= 13 {
                    0.19
                } else {
                    0.28
                };
                (fx, 0.42, fx)
            };
            let max_l = if smoke_on {
                0.95 + self.rng.f() * 0.45
            } else {
                0.55 + self.rng.f() * 0.42
            };
            self.fumes.push(Fume {
                x: ox + (self.rng.f() - 0.5) * 0.08,
                y: oy,
                vx: (self.rng.f() - 0.5) * 0.006,
                vy: -(0.012 + self.rng.f() * 0.018 + work * 0.008),
                life: max_l,
                max_life: max_l,
                smoke: smoke_on,
                target_x: tx,
            });
        }
        for fm in &mut self.fumes {
            // Overhead fume hood gently draws wisps inward as they rise
            let pull = (fm.target_x - fm.x) * (if fm.smoke { 0.025 } else { 0.055 });
            fm.vx = fm.vx * 0.96 + pull;
            fm.x += fm.vx + (d.t * 0.14 + fm.y * 12.0).sin() * 0.0025;
            fm.y += fm.vy;
            fm.life -= if fm.smoke { 0.022 } else { 0.028 };
        }
        self.fumes.retain(|f| f.life > 0.0 && f.y > 0.04);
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
