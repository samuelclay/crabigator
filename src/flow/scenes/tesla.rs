//! Tesla: monumental Art-Deco high-voltage power hall with riveted steel
//! pilasters, overhead insulated copper busbars with ceramic suspension cones,
//! hanging industrial warm pendant lamps that swell in sympathy with each
//! discharge, live glowing brass kilovolt wall meters, 3D-shaded ribbed copper
//! Tesla coils with fluted white-porcelain insulators and gleaming toroids, a
//! spinning brass rotary spark-gap flywheel throwing amber commutation sparks,
//! and a mahogany vacuum-tube / companion Nixie console.

use std::f64::consts::{PI, TAU};

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, finished, resting, Crew};
use crate::flow::js::i32_of;
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, clamp01, hash1, mix, smoothstep};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, blend_px, companion_color, custom_def, ease_tint, hero_tint,
    lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("tesla", 288.0, |seed| Box::new(Tesla::new(seed)));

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
    let steps = (r * TAU * 1.35).ceil().max(10.0) as usize;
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
struct ArcBolt {
    /// 0 = chamber bridge, 1 = left terminal/sphere, 2 = right terminal/sphere,
    /// 3 = upward busbar corona fork, 4 = extra lower tier (tall spire) / second chamber.
    kind: u8,
    spread: f64,
    phase: f64,
    seed: f64,
    life: f64,
    max_life: f64,
    branch: bool,
}

#[derive(Clone, Debug)]
struct CommSpark {
    /// Relative offset from flywheel gap center in braille dots.
    side: f64,
    dx: f64,
    dy: f64,
    vx: f64,
    vy: f64,
    life: f64,
    max_life: f64,
}

#[derive(Clone, Debug)]
struct OzonePuff {
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    life: f64,
    ember: bool,
}

#[derive(Debug)]
struct Tesla {
    ps: PixelScene,
    seed: f64,
    rng: Rng,
    crew: Crew,
    hum_t: f64,
    charge: f64,
    flash: f64,
    lamp_surge: f64,
    kv_meter: f64,
    wheel_ang: f64,
    wheel_vel: f64,
    ring_a: f64,
    ring_b: f64,
    k_smoke: f64,
    k_blue: f64,
    arcs: Vec<ArcBolt>,
    comm_sparks: Vec<CommSpark>,
    ozone: Vec<OzonePuff>,
}

struct Pal {
    wall_top: u32,
    wall_bot: u32,
    wall_rib: u32,
    wall_bevel: u32,
    girder: u32,
    iron: u32,
    iron_hi: u32,
    iron_dark: u32,
    mahogany: u32,
    mahogany_hi: u32,
    mahogany_dark: u32,
    copper: u32,
    copper_dark: u32,
    copper_hi: u32,
    porcelain: u32,
    porcelain_shade: u32,
    toroid: u32,
    toroid_hi: u32,
    toroid_shade: u32,
    brass: u32,
    brass_hi: u32,
    brass_dark: u32,
    glass: u32,
    glass_hi: u32,
    dial_face: u32,
    dial_hot: u32,
    needle: u32,
    pendant_shade: u32,
    pendant_bulb: u32,
    pendant_glow: u32,
    filament_dim: u32,
    filament_hot: u32,
    comm_spark: u32,
    arc_core: u32,
    arc_mid: u32,
    arc_halo: u32,
    smoke_col: u32,
}

impl Tesla {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 73.0 + 19.0),
            crew: Crew::new(4, 22.0, 30.0),
            hum_t: seed * 1.1,
            charge: 0.0,
            flash: 0.0,
            lamp_surge: 0.0,
            kv_meter: 0.04,
            wheel_ang: seed * 2.1,
            wheel_vel: 0.0,
            ring_a: 0.0,
            ring_b: 0.5,
            k_smoke: 0.0,
            k_blue: 0.0,
            arcs: Vec::new(),
            comm_sparks: Vec::new(),
            ozone: Vec::new(),
        }
    }

    fn palette(&self, d: &PixelDials) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let wall_hue = hue.map(|h| shift_hue(h, -30.0));
        let halo_hue = hue.map(|h| shift_hue(h, 24.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;

        // Smooth ambient lift on discharges — dramatic in pitch-black night hall, NEVER harsh white strobe!
        let lit = clamp01(self.flash * 0.42 + self.charge * 0.24);
        let dark_k = clamp01(n * (1.0 - lit * 0.48));

        let wall_top = mix(
            wash_tint(0x253042, wall_hue, 0.58, 0.09),
            wash_tint(0x030408, wall_hue, 0.44, 0.04),
            dark_k,
        );
        let wall_bot = mix(
            wash_tint(0x36445c, wall_hue, 0.58, 0.09),
            wash_tint(0x070a13, wall_hue, 0.46, 0.05),
            dark_k,
        );
        let wall_rib = mix(wall_top, 0x020306, 0.46);
        let wall_bevel = mix(wall_bot, 0x7a8ca6, 0.22 * (1.0 - dark_k * 0.72));
        let girder = mix(wall_top, 0x10141c, 0.52);

        let iron = mix(0x3d434d, 0x0e1118, dark_k * 0.84);
        let iron_hi = mix(0x646e7d, 0x1c212c, dark_k * 0.80);
        let iron_dark = mix(0x1f232a, 0x06080c, dark_k * 0.88);

        let mahogany = mix(
            wash_tint(0x522818, wall_hue, 0.22, 0.03),
            0x0c0604,
            dark_k * 0.86,
        );
        let mahogany_hi = mix(0x88482a, 0x1c0f09, dark_k * 0.80);
        let mahogany_dark = mix(0x2d150c, 0x060302, dark_k * 0.90);

        let copper = mix(0xc66b34, 0x22120a, dark_k * 0.82);
        let copper_dark = mix(0x6c3314, 0x0e0704, dark_k * 0.86);
        let copper_hi = mix(0xf8b272, 0x4f2c18, dark_k * 0.72);

        let porcelain = mix(0xefeae0, 0x2a2d38, dark_k * 0.82);
        let porcelain_shade = mix(0xa8a69e, 0x151820, dark_k * 0.86);

        let toroid = mix(0xd2cbc2, 0x262934, dark_k * 0.80);
        let toroid_hi = mix(0xfcf9f2, 0x565c70, dark_k * 0.72);
        let toroid_shade = mix(0x736f6a, 0x12151d, dark_k * 0.86);

        let brass = mix(0xd8a846, 0x322510, dark_k * 0.80);
        let brass_hi = mix(0xf8dc82, 0x5c4720, dark_k * 0.72);
        let brass_dark = mix(0x7b5c1f, 0x171107, dark_k * 0.86);

        let glass = mix(0x96b2c6, 0x202a3a, dark_k * 0.72);
        let glass_hi = mix(0xe6f4ff, 0x4a607a, dark_k * 0.65);

        let dial_face = mix(0xf5ead0, 0x625740, dark_k * 0.65);
        let dial_hot = mix(0xe04632, 0x7d261c, dark_k * 0.55);
        let needle = 0x1c1512;

        let pendant_shade = mix(0x2a313a, 0x0c0f16, dark_k * 0.82);
        let p_hot = clamp01(0.32 + self.lamp_surge * 0.68);
        let pendant_bulb = mix(
            mix(0xc47e28, 0xfff0be, p_hot),
            mix(0x4cb8ff, 0xdcf7ff, p_hot),
            b * 0.88,
        );
        let pendant_glow = mix(0xffb44c, 0x2aa8ff, b * 0.90);

        // Curated vivid OKLCH plasma arc & corona; Cherenkov blue under Blue tint
        let arc_mid_nat = hero_tint(0xb05cff, hue, 0.21);
        let arc_halo_nat = hero_tint(0x6d3cf5, halo_hue, 0.19);
        let arc_mid = mix(arc_mid_nat, 0x2cb8ff, b);
        let arc_halo = mix(arc_halo_nat, 0x0e6ef2, b);
        let arc_core = mix(arc_mid, 0xffffff, 0.82);

        let at = |c: u32, sa: f64, ba: f64| apply_tints(c, s, b, 0x4b4a4f, sa, ba);
        Pal {
            wall_top: at(wall_top, 0.54, 0.72),
            wall_bot: at(wall_bot, 0.54, 0.72),
            wall_rib: at(wall_rib, 0.50, 0.66),
            wall_bevel: at(wall_bevel, 0.50, 0.66),
            girder: at(girder, 0.50, 0.65),
            iron: at(iron, 0.45, 0.55),
            iron_hi: at(iron_hi, 0.42, 0.52),
            iron_dark: at(iron_dark, 0.46, 0.58),
            mahogany: at(mahogany, 0.48, 0.54),
            mahogany_hi: at(mahogany_hi, 0.46, 0.52),
            mahogany_dark: at(mahogany_dark, 0.48, 0.56),
            copper: at(copper, 0.42, 0.48),
            copper_dark: at(copper_dark, 0.42, 0.48),
            copper_hi: at(copper_hi, 0.36, 0.44),
            porcelain: at(porcelain, 0.40, 0.44),
            porcelain_shade: at(porcelain_shade, 0.42, 0.46),
            toroid: at(toroid, 0.38, 0.45),
            toroid_hi: at(toroid_hi, 0.32, 0.40),
            toroid_shade: at(toroid_shade, 0.40, 0.48),
            brass: at(brass, 0.44, 0.48),
            brass_hi: at(brass_hi, 0.40, 0.44),
            brass_dark: at(brass_dark, 0.46, 0.50),
            glass: at(glass, 0.38, 0.55),
            glass_hi: at(glass_hi, 0.34, 0.45),
            dial_face: at(dial_face, 0.46, 0.45),
            dial_hot: at(dial_hot, 0.52, 0.68),
            needle,
            pendant_shade: at(pendant_shade, 0.45, 0.55),
            pendant_bulb,
            pendant_glow,
            filament_dim: mix(0xa84e10, 0x208ce8, b * 0.90),
            filament_hot: mix(0xffbe48, 0x94ecff, b * 0.90),
            comm_spark: mix(0xffca54, 0x7ce6ff, b * 0.88),
            arc_core,
            arc_mid: apply_tints(arc_mid, s, 0.0, 0xd87c38, 0.66, 0.0),
            arc_halo: apply_tints(arc_halo, s, 0.0, 0x8f552d, 0.66, 0.0),
            smoke_col: mix(0x888480, 0x3b3836, n * 0.60),
        }
    }

    /// Riveted Art-Deco fluted steel wall backdrop with horizontal girder bands & ceiling cornice.
    fn draw_hall_backdrop(&self, p: &mut Painter, pal: &Pal, base_py: usize, d: &PixelDials) {
        let w = p.w as f64;
        let rib_step = if p.w >= 72 {
            10
        } else if p.w >= 40 {
            8
        } else {
            6
        };
        let wall_den = base_py.max(1) as f64;
        let mid_girder = if p.h >= 14 {
            (base_py as f64 * 0.56).round() as usize
        } else {
            usize::MAX
        };
        let tall_girders = d.tall && p.h >= 40;

        for y in 0..base_py.min(p.h) {
            let fy = y as f64 / wall_den;
            let row = mix(pal.wall_top, pal.wall_bot, fy);
            let is_girder = y == mid_girder || (tall_girders && (y % 20 == 12));
            let is_girder_hi = y + 1 == mid_girder || (tall_girders && ((y + 1) % 20 == 12));
            let is_rivet_row = (p.h >= 16 && (y == 3 || y == base_py.saturating_sub(2)))
                || (tall_girders && y % 20 == 13);

            for x in 0..p.w {
                let ex = ((x as f64 / w.max(1.0)) * 2.0 - 1.0).abs();
                let mut c = mix(row, 0x020306, ex * ex * 0.24);
                let xm = x % rib_step;
                if is_girder {
                    c = pal.girder;
                    if x % 4 == 1 && p.h >= 16 {
                        c = mix(c, pal.wall_bevel, 0.45);
                    }
                } else if is_girder_hi {
                    c = mix(c, pal.wall_bevel, 0.35);
                } else if p.h >= 8 && xm == 0 {
                    c = mix(c, pal.wall_rib, 0.65);
                } else if p.h >= 12 && xm == 1 {
                    c = mix(c, pal.wall_bevel, 0.28);
                } else if is_rivet_row && (xm == 2 || xm == rib_step.saturating_sub(1)) {
                    c = mix(c, pal.wall_bevel, 0.40);
                }
                p.set(x as f64, y as f64, c, false);
            }
        }

        // Art-Deco stepped corner vault brackets framing tall & wide power halls
        if p.w >= 44 && base_py >= 11 {
            let bw = if d.tall { 5 } else { 4 };
            for s in 0..bw {
                let span = (bw - s) as f64;
                p.rect(0.0, s as f64, span, 1.0, pal.iron_dark, false);
                p.rect(w - span, s as f64, span, 1.0, pal.iron_dark, false);
            }
        }
    }

    /// Overhead horizontal insulated copper busbar carrying ceramic insulator cones.
    fn draw_overhead_busbar(&self, p: &mut Painter, pal: &Pal, bar_y: f64, d: &PixelDials) {
        if bar_y < 0.0 || bar_y as usize >= p.h {
            return;
        }
        let w = p.w as f64;
        // Double gleaming copper rail (compact gets a single crisp bar)
        p.rect(0.0, bar_y, w, 1.0, pal.copper_hi, true);
        if p.h >= 18 && bar_y + 1.0 < p.h as f64 {
            p.rect(0.0, bar_y + 1.0, w, 1.0, pal.copper_dark, true);
        }
        // Ceramic white-porcelain suspension insulator cones bolted to ceiling girder
        let step = if p.w >= 80 {
            16
        } else if p.w >= 44 {
            12
        } else {
            9
        };
        let mut x = step / 2;
        while x < p.w.saturating_sub(2) {
            let xf = x as f64;
            if bar_y >= 1.0 {
                p.set(xf, bar_y - 1.0, pal.porcelain, true);
                if p.w >= 44 {
                    p.set(xf - 1.0, bar_y - 1.0, pal.porcelain_shade, true);
                    p.set(xf + 1.0, bar_y - 1.0, pal.porcelain, true);
                }
            }
            if bar_y >= 2.0 {
                p.set(xf, bar_y - 2.0, pal.iron_hi, true);
            }
            p.set(xf, bar_y, pal.brass_hi, true);
            if self.charge > 0.55 && d.night > 0.25 && self.k_smoke < 0.5 {
                add_px(p, xf, bar_y + 1.0, pal.arc_halo, (self.charge - 0.5) * 0.28);
            }
            x += step;
        }
    }

    /// Hanging industrial enameled pendant bulb whose warm glow swells with discharges.
    fn draw_pendant_lamp(
        &self,
        p: &mut Painter,
        pal: &Pal,
        cx: f64,
        top_y: f64,
        bulb_y: f64,
        d: &PixelDials,
    ) {
        if cx < 1.0 || cx >= p.w as f64 - 1.0 || bulb_y >= p.h as f64 {
            return;
        }
        // Downward vertical conduit cord
        let y0 = top_y.floor().max(0.0) as usize;
        let shade_y = (bulb_y - 1.0).max(top_y);
        for yi in y0..(shade_y.floor() as usize).min(p.h) {
            p.set(cx, yi as f64, pal.iron_dark, true);
        }
        // Soft downward radial warm lamp halo swelling smoothly with voltage surge
        let idle_glow = 0.14 + d.night * 0.16;
        let surge_glow = self.lamp_surge * (0.24 + d.night * 0.22);
        let rad = (3.6 + self.lamp_surge * 3.8).min(9.0);
        soft_orb(
            p,
            cx,
            bulb_y + 1.4,
            rad,
            pal.pendant_glow,
            clamp01((idle_glow + surge_glow) * (1.0 - self.k_smoke * 0.55)),
            true,
        );
        // Wide conical enameled industrial shade
        p.set(cx - 1.0, shade_y, pal.pendant_shade, true);
        p.set(cx, shade_y, pal.iron_hi, true);
        p.set(cx + 1.0, shade_y, pal.pendant_shade, true);
        // Exempt glowing bulb pixel
        p.lamp(cx, bulb_y, pal.pendant_bulb);
    }

    /// Glowing round brass analog kilovolt wall meter with live inertial needle.
    #[allow(clippy::too_many_arguments)]
    fn draw_kv_meter(
        &self,
        p: &mut Painter,
        pal: &Pal,
        cx: f64,
        cy: f64,
        rx: f64,
        ry: f64,
        val: f64,
        d: &PixelDials,
    ) {
        let x0 = (cx - rx - 0.5).floor().max(0.0) as usize;
        let x1 = ((cx + rx + 0.8).ceil() as usize).min(p.w);
        let y0 = (cy - ry - 0.5).floor().max(0.0) as usize;
        let y1 = ((cy + ry + 0.8).ceil() as usize).min(p.h);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let glow_col = if self.k_blue > 0.25 {
            0x3caeff
        } else {
            0xffd078
        };
        let glow_a = (0.10 + d.night * 0.18 + self.lamp_surge * 0.10) * (1.0 - self.k_smoke * 0.6);
        soft_orb(p, cx, cy, rx * 1.5, glow_col, glow_a, true);

        for yi in y0..y1 {
            let dy = (yi as f64 + 0.5 - cy) / ry.max(0.75);
            for xi in x0..x1 {
                let dx = (xi as f64 + 0.5 - cx) / rx.max(1.1);
                let r = (dx * dx + dy * dy).sqrt();
                if r <= 1.06 {
                    if r > 0.64 {
                        let c = if dx < -0.15 && dy < 0.15 {
                            pal.brass_hi
                        } else if dx > 0.25 && dy > 0.25 {
                            pal.brass_dark
                        } else {
                            pal.brass
                        };
                        p.set(xi as f64, yi as f64, c, true);
                    } else {
                        let hot = dx > 0.24 && dy < 0.12;
                        let face = if hot {
                            mix(pal.dial_face, pal.dial_hot, 0.58)
                        } else {
                            pal.dial_face
                        };
                        p.set(xi as f64, yi as f64, face, false);
                    }
                }
            }
        }
        let v = clamp01(val);
        let ang = lerp(PI * 1.24, -PI * 0.24, v);
        let ncol = if v > 0.78 { pal.dial_hot } else { pal.needle };
        if rx >= 3.8 && ry >= 2.1 {
            let nx = cx + ang.cos() * (rx * 0.58);
            let ny = cy * 2.0 - ang.sin() * (ry * 1.12);
            safe_dot_line(p, cx, cy * 2.0, nx, ny, ncol);
            p.set(
                cx + ang.cos() * (rx * 0.44),
                cy - ang.sin() * (ry * 0.44),
                ncol,
                true,
            );
            p.set(cx, cy, pal.brass_dark, true);
        } else {
            let tx = cx + ang.cos() * (rx * 0.46);
            let ty = cy - ang.sin() * (ry * 0.46);
            p.set(tx, ty, ncol, true);
            p.set(cx, cy, pal.brass_dark, true);
        }
    }

    /// Monumental 3D-shaded ribbed copper Tesla coil with cast-iron plinth, fluted
    /// white-porcelain insulator stack, primary copper cage, and gleaming doughnut toroid.
    /// `lit_dir`: `+1.0` illuminates right inner edge, `-1.0` left inner edge, `0.0` both.
    #[allow(clippy::too_many_arguments)]
    fn draw_coil(
        &self,
        p: &mut Painter,
        pal: &Pal,
        cx: f64,
        base_y: f64,
        top_y: f64,
        coil_w: f64,
        tor_rx: f64,
        tor_ry: f64,
        lit_dir: f64,
        flash_k: f64,
        tall_spire: bool,
    ) {
        let shaft_h = (base_y - top_y - tor_ry * 1.35).max(1.8);
        let shaft_top = base_y - shaft_h;
        let hw = (coil_w * 0.5).max(1.0);

        // 1. Heavy stepped dark cast-iron plinth with tiny brass bolts
        let plinth_h = if tall_spire {
            3.0
        } else if shaft_h >= 7.0 {
            1.6
        } else {
            1.0
        };
        let plinth_y = (base_y - plinth_h).max(shaft_top);
        let p_hw = hw * 1.52;
        p.rect(
            cx - p_hw,
            plinth_y,
            p_hw * 2.0,
            plinth_h,
            pal.iron_dark,
            true,
        );
        p.rect(
            cx - p_hw * 0.92,
            plinth_y,
            p_hw * 1.84,
            0.9,
            pal.iron_hi,
            true,
        );
        if p_hw >= 2.8 {
            p.set(cx - p_hw + 0.6, base_y - 0.8, pal.brass, true);
            p.set(cx + p_hw - 0.8, base_y - 0.8, pal.brass, true);
        }

        // 2. Stacked fluted white-porcelain base insulators
        let ins_h = if tall_spire {
            5.0
        } else {
            (shaft_h * 0.22).clamp(1.0, 2.8)
        };
        let ins_top = (plinth_y - ins_h).max(shaft_top);
        let ins_rows = (plinth_y - ins_top).ceil().max(1.0) as usize;
        for ri in 0..ins_rows {
            let py = ins_top + ri as f64;
            let flute = if ri % 2 == 0 { 1.38 } else { 1.12 };
            let f_hw = hw * flute;
            let xl = (cx - f_hw).floor().max(0.0) as usize;
            let xr = ((cx + f_hw).ceil() as usize).min(p.w);
            for xi in xl..xr {
                let dx = (xi as f64 + 0.5 - cx) / f_hw.max(0.8);
                let mut c = if dx < 0.2 && ri % 2 == 0 {
                    pal.porcelain
                } else {
                    pal.porcelain_shade
                };
                if dx * lit_dir > 0.25 {
                    c = mix(c, pal.arc_mid, flash_k * 0.30);
                }
                p.set(xi as f64, py, c, true);
            }
        }

        // 3. 3D-shaded ribbed copper secondary windings (bright inner facing edge!)
        let wind_h = (ins_top - shaft_top).max(1.0);
        let wind_rows = wind_h.ceil() as usize;
        for ri in 0..wind_rows {
            let py = shaft_top + ri as f64;
            let frac_down = ri as f64 / wind_rows.max(1) as f64;
            // Subtle conical taper on Wardenclyffe cathedral spire
            let row_hw = if tall_spire {
                hw * lerp(0.84, 1.18, frac_down)
            } else {
                hw
            };
            let is_ridge = ri % 2 == 0;
            let xl = (cx - row_hw).floor().max(0.0) as usize;
            let xr = ((cx + row_hw).ceil() as usize).min(p.w);
            for xi in xl..xr {
                let dx = (xi as f64 + 0.5 - cx) / row_hw.max(0.8);
                // Cylindrical shading + inner discharge-side specular gleam
                let facing = if lit_dir.abs() < 0.1 {
                    1.0 - dx.abs()
                } else {
                    clamp01(0.5 + dx * lit_dir * 0.65)
                };
                let mut c = if is_ridge {
                    if facing > 0.72 {
                        pal.copper_hi
                    } else if facing < 0.26 {
                        pal.copper_dark
                    } else {
                        mix(pal.copper_dark, pal.copper, facing)
                    }
                } else {
                    mix(pal.copper_dark, pal.copper, facing * 0.32)
                };
                // Facing copper ribs catch vivid reflected plasma light when arcs fire!
                let refl = if lit_dir.abs() < 0.1 {
                    (0.25 + 0.55 * (1.0 - dx.abs())) * flash_k
                } else {
                    clamp01(dx * lit_dir + 0.25) * flash_k
                };
                if is_ridge {
                    c = mix(c, pal.arc_mid, refl * 0.42);
                    if facing > 0.78 && flash_k > 0.3 {
                        c = mix(c, pal.arc_core, (flash_k - 0.3) * 0.55);
                    }
                } else {
                    c = mix(c, pal.arc_halo, refl * 0.24);
                }
                p.set(xi as f64, py, c, true);
            }
        }

        // 4. Flaring primary helical copper cage bands hugging lower base
        if wind_h >= 4.5 {
            let cage_rows = if tall_spire { 4 } else { 2 };
            for ci in 0..cage_rows {
                let fy = ins_top - 1.0 - ci as f64 * if tall_spire { 3.2 } else { 1.4 };
                if fy <= shaft_top + 1.0 {
                    break;
                }
                let chw = hw * (1.28 + (cage_rows - 1 - ci) as f64 * 0.14);
                p.set(cx - chw, fy, pal.brass_hi, true);
                p.set(cx + chw, fy, pal.brass, true);
                if tall_spire {
                    p.rect(cx - chw, fy, chw * 2.0, 0.9, pal.copper_hi, true);
                }
            }
        }

        // 5. Tiered Art-Deco brass corona rings along tall Wardenclyffe spire
        if tall_spire {
            for r_idx in 1..=3 {
                let ry = lerp(shaft_top + 4.0, ins_top - 14.0, r_idx as f64 / 4.0);
                let rhw = hw * (1.26 + r_idx as f64 * 0.18);
                p.rect(cx - rhw, ry, rhw * 2.0, 1.0, pal.brass, true);
                p.set(cx - rhw, ry, pal.brass_hi, true);
                p.set(cx + rhw - 0.5, ry, pal.brass_hi, true);
            }
        }

        // 6. Upper porcelain neck collar directly beneath the toroid
        if shaft_h >= 3.5 {
            p.rect(
                cx - hw * 1.15,
                shaft_top,
                hw * 2.3,
                0.95,
                pal.porcelain,
                true,
            );
        }

        // 7. Huge gleaming polished silver-copper doughnut toroid cap
        let tcy = (shaft_top - tor_ry * 0.78).max(tor_ry * 0.7);
        let y0 = (tcy - tor_ry - 0.5).floor().max(0.0) as usize;
        let y1 = ((tcy + tor_ry + 0.8).ceil() as usize).min(p.h);
        let x0 = (cx - tor_rx - 0.5).floor().max(0.0) as usize;
        let x1 = ((cx + tor_rx + 0.8).ceil() as usize).min(p.w);
        for yi in y0..y1 {
            let dy = (yi as f64 + 0.5 - tcy) / tor_ry.max(0.5);
            for xi in x0..x1 {
                let dx = (xi as f64 + 0.5 - cx) / tor_rx.max(0.8);
                // Softly squared superellipse feels like a true machined torus profile!
                let r2 = dx * dx + dy * dy * (1.0 + 0.22 * dx * dx);
                if r2 <= 1.04 {
                    let dimple = tor_ry >= 2.2 && dx.abs() < 0.36 && dy > -0.62 && dy < -0.18;
                    let spec = dy < -0.18 && ((dx + 0.18).abs() < 0.58) && !dimple;
                    let rim_lit = if lit_dir.abs() < 0.1 {
                        dx.abs() > 0.65
                    } else {
                        dx * lit_dir > 0.45
                    };
                    let mut c = if dimple {
                        mix(pal.toroid_shade, pal.copper_dark, 0.25)
                    } else if spec {
                        mix(pal.toroid_hi, pal.arc_core, flash_k * 0.48)
                    } else if dy > 0.34 {
                        mix(pal.toroid_shade, pal.copper_dark, 0.22)
                    } else {
                        mix(pal.toroid, pal.copper_hi, 0.18 * (1.0 - dy.abs()))
                    };
                    if rim_lit {
                        c = mix(c, pal.arc_core, flash_k * 0.58 + self.charge * 0.18);
                    } else {
                        c = mix(c, pal.arc_mid, flash_k * 0.22);
                    }
                    p.set(xi as f64, yi as f64, c, true);
                }
            }
        }
    }

    /// Grounded brass terminal collector sphere on an insulated porcelain-collared stanchion.
    fn draw_collector_rod(
        &self,
        p: &mut Painter,
        pal: &Pal,
        x: f64,
        base_y: f64,
        knob_y: f64,
        flash_k: f64,
    ) {
        let y0 = knob_y.floor().max(0.0) as usize;
        let y1 = (base_y.floor() as usize).min(p.h);
        for yi in y0..y1 {
            let is_ins = yi + 1 == y1 || (y1 > y0 + 4 && yi == y0 + 2);
            p.set(
                x,
                yi as f64,
                if is_ins { pal.porcelain } else { pal.iron },
                true,
            );
        }
        let kc = mix(pal.brass_hi, pal.arc_core, flash_k * 0.35);
        p.set(x, knob_y, kc, true);
        if p.w >= 38 {
            p.set((x - 1.0).max(0.0), knob_y, pal.brass, true);
            p.set(
                (x + 1.0).min(p.w as f64 - 1.0),
                knob_y,
                pal.brass_dark,
                true,
            );
        }
    }

    /// Spinning center brass rotary spark-gap flywheel with stationary electrodes & commutation sparks.
    fn draw_rotary_spark_gap(
        &self,
        p: &mut Painter,
        pal: &Pal,
        cx: f64,
        base_y: f64,
        rx: f64,
        ry: f64,
        d: &PixelDials,
    ) {
        let cy = (base_y - ry - 0.8).max(2.0);
        // Dark recessed circular housing cavity (`keep: false` inside so braille rotor spins cleanly!)
        let x0 = (cx - rx - 0.5).floor().max(0.0) as usize;
        let x1 = ((cx + rx + 0.8).ceil() as usize).min(p.w);
        let y0 = (cy - ry - 0.5).floor().max(0.0) as usize;
        let y1 = ((cy + ry + 0.8).ceil() as usize).min(p.h);
        for yi in y0..y1 {
            let dy = (yi as f64 + 0.5 - cy) / ry.max(0.8);
            for xi in x0..x1 {
                let dx = (xi as f64 + 0.5 - cx) / rx.max(1.2);
                let r = (dx * dx + dy * dy).sqrt();
                if r <= 1.02 {
                    p.set(xi as f64, yi as f64, pal.iron_dark, false);
                    if r <= 0.90 {
                        p.keep[yi * p.w + xi] = 0;
                    }
                }
            }
        }

        // Cast-iron base pedestal & opposing stationary tungsten spark-gap electrodes
        p.rect(
            cx - rx * 1.15,
            base_y - 1.0,
            rx * 2.3,
            1.0,
            pal.iron_hi,
            true,
        );
        let elec_l = (cx - rx - 1.0).max(0.0);
        let elec_r = (cx + rx + 0.6).min(p.w as f64 - 1.0);
        p.set(elec_l, cy, pal.porcelain, true);
        p.set(elec_r, cy, pal.porcelain, true);
        p.set(cx - rx + 0.1, cy, pal.brass_hi, true);
        p.set(cx + rx - 0.3, cy, pal.brass_hi, true);

        // Spinning toothed brass disc + spokes in square braille dots (and QUAD gleam on smaller sizes)
        let r_dot = (rx * 0.84).min(ry * 1.65);
        safe_dot_ring(p, cx, cy * 2.0, r_dot, pal.brass);
        let n_spokes = 6usize;
        for i in 0..n_spokes {
            let ang = self.wheel_ang + (i as f64 / n_spokes as f64) * TAU;
            let sx = cx + ang.cos() * r_dot;
            let sy = cy * 2.0 + ang.sin() * r_dot;
            let sc = if i % 2 == 0 { pal.brass_hi } else { pal.brass };
            safe_dot_line(p, cx, cy * 2.0, sx, sy, sc);
            // Protruding brass contact tooth
            let tx = cx + ang.cos() * (r_dot + 0.85);
            let ty = cy * 2.0 + ang.sin() * (r_dot + 0.85);
            safe_dot(p, tx, ty, pal.brass_hi);
        }
        // Subtle QUAD moving tooth highlight so rotation also pops crisply at 24×8
        if self.wheel_vel > 0.01 && rx < 3.6 {
            for k in 0..2 {
                let a = self.wheel_ang + k as f64 * PI;
                let qx = cx + a.cos() * (rx * 0.62);
                let qy = cy + a.sin() * (ry * 0.62);
                p.set(qx, qy, pal.brass_hi, false);
            }
        }
        // Warm commutation flash at electrode gaps as teeth whip past!
        if self.wheel_vel > 0.03 && self.k_smoke < 0.7 {
            let align = (self.wheel_ang * n_spokes as f64).cos().abs();
            if align > 0.72 {
                let flash = (align - 0.72) / 0.28 * clamp01(self.charge + 0.25);
                add_px(
                    p,
                    cx - rx,
                    cy,
                    pal.comm_spark,
                    flash * (0.65 + d.night * 0.35),
                );
                add_px(
                    p,
                    cx + rx,
                    cy,
                    pal.comm_spark,
                    flash * (0.65 + d.night * 0.35),
                );
                p.lamp(cx, cy, mix(pal.brass_hi, pal.comm_spark, flash * 0.55));
            } else {
                p.set(cx, cy, pal.brass_hi, false);
            }
        } else {
            p.set(cx, cy, pal.brass, false);
        }

        // Flying crisp tiny amber commutation sparks
        for sp in &self.comm_sparks {
            let k = clamp01(sp.life / sp.max_life.max(0.05));
            let gx = cx + sp.side * rx + sp.dx;
            let gy = cy * 2.0 + sp.dy;
            let col = mix(pal.copper_dark, pal.comm_spark, k);
            safe_dot(p, gx, gy, col);
        }
    }

    /// Domed glass vacuum tube or colored companion Nixie tube in solid QUAD glass (no braille clash!).
    #[allow(clippy::too_many_arguments)]
    fn draw_vacuum_tube(
        &self,
        p: &mut Painter,
        pal: &Pal,
        cx: f64,
        base_y: f64,
        tube_h: f64,
        tint: Option<u32>,
        glow_k: f64,
        lamp_on: bool,
        wide: bool,
    ) {
        let th = tube_h.max(1.2);
        let top = (base_y - th).max(0.0);
        // Brass socket collar
        p.set(cx, (base_y - 0.5).max(0.0), pal.brass, true);
        if wide {
            p.set(cx - 1.0, (base_y - 0.5).max(0.0), pal.brass_dark, true);
            p.set(cx + 1.0, (base_y - 0.5).max(0.0), pal.brass_dark, true);
        }
        // Subtle solid glass envelope dome (`keep: true` only on specular cap)
        let y0 = top.floor().max(0.0) as usize;
        let y1 = ((base_y - 0.6).ceil() as usize).min(p.h);
        for yi in y0..y1 {
            let yf = yi as f64;
            let is_cap = yi == y0;
            if wide {
                blend_px(
                    p,
                    cx - 1.0,
                    yf,
                    pal.glass_hi,
                    if is_cap { 0.35 } else { 0.52 },
                    !is_cap,
                );
                blend_px(
                    p,
                    cx + 1.0,
                    yf,
                    pal.glass,
                    if is_cap { 0.28 } else { 0.44 },
                    !is_cap,
                );
                blend_px(
                    p,
                    cx,
                    yf,
                    if is_cap { pal.glass_hi } else { pal.glass },
                    if is_cap { 0.62 } else { 0.24 },
                    is_cap,
                );
            } else {
                blend_px(
                    p,
                    cx,
                    yf,
                    if is_cap { pal.glass_hi } else { pal.glass },
                    if is_cap { 0.60 } else { 0.34 },
                    is_cap,
                );
            }
        }
        let fil_y = (base_y - th * 0.55).max(0.2);
        let fil_col = match tint {
            Some(tc) => mix(mix(tc, 0x16141a, 0.68), tc, clamp01(glow_k)),
            None => mix(pal.filament_dim, pal.filament_hot, clamp01(glow_k)),
        };
        if glow_k > 0.18 {
            soft_orb(
                p,
                cx,
                fil_y,
                2.0 + glow_k * 1.4,
                fil_col,
                glow_k * 0.26,
                true,
            );
        }
        if lamp_on {
            p.lamp(cx, fil_y, fil_col);
        } else {
            p.set(cx, fil_y, fil_col, true);
        }
    }

    /// Layered smooth organic high-voltage arc: wide translucent `hero_tint` halo + crisp white core.
    #[allow(clippy::too_many_arguments)]
    fn draw_jagged_bolt(
        &self,
        p: &mut Painter,
        pal: &Pal,
        x0: f64,
        y0: f64,
        x1: f64,
        y1: f64,
        seed: f64,
        phase: f64,
        jitter: f64,
        alpha: f64,
        branch: bool,
        thick: bool,
    ) {
        let dx = x1 - x0;
        let dy = y1 - y0;
        let len = (dx * dx + dy * dy).sqrt().max(1.0);
        let nx = -dy / len;
        let ny = dx / len;
        let segs = (len / 2.4).clamp(4.0, 18.0) as usize;
        let mut px = x0;
        let mut py = y0;
        let core_c = mix(pal.arc_mid, pal.arc_core, clamp01(alpha * 1.15));
        for i in 1..=segs {
            let f = i as f64 / segs as f64;
            let env = (f * PI).sin();
            let off = if i == segs {
                0.0
            } else {
                // Smooth undulating wave blended with subtle organic crackle
                let wave = (f * TAU * 1.5 + phase).sin() * jitter * 0.55;
                let crack = (hash1(seed + i as f64 * 23.7) - 0.5) * 1.35 * jitter;
                (wave + crack) * env
            };
            let qx = x0 + dx * f + nx * off;
            let qy = y0 + dy * f + ny * off;
            // Wide soft translucent glow halo in QUAD layer
            let mx = (px + qx) * 0.5;
            let my = (py + qy) * 0.25;
            add_px(
                p,
                mx,
                my,
                pal.arc_halo,
                alpha * if thick { 0.48 } else { 0.32 },
            );
            if thick {
                add_px(p, mx, my - 0.8, pal.arc_halo, alpha * 0.22);
                add_px(p, mx, my + 0.8, pal.arc_halo, alpha * 0.22);
                safe_dot_line(p, px, py + 0.9, qx, qy + 0.9, pal.arc_mid);
            }
            // Razor-sharp bright white-core bolt over plain dark air cells
            safe_dot_line(p, px, py, qx, qy, core_c);

            if branch && (i == segs / 3 || i == (segs * 2) / 3) {
                let side = if hash1(seed + i as f64 * 53.1) > 0.5 {
                    1.0
                } else {
                    -1.0
                };
                let blen = len * (0.20 + hash1(seed + i as f64 * 71.0) * 0.18);
                let bx = qx + (dx / len) * blen * 0.52 + nx * side * blen * 0.72;
                let by = qy + (dy / len) * blen * 0.52 + ny * side * blen * 0.72;
                let midx = (qx + bx) * 0.5 + (hash1(seed + i as f64 * 89.0) - 0.5) * 1.4;
                let midy = (qy + by) * 0.5 + (hash1(seed + i as f64 * 97.0) - 0.5) * 1.4;
                safe_dot_line(p, qx, qy, midx, midy, pal.arc_mid);
                safe_dot_line(p, midx, midy, bx, by, pal.arc_halo);
                add_px(p, midx, midy * 0.5, pal.arc_halo, alpha * 0.20);
            }
            px = qx;
            py = qy;
        }
    }

    /// Continuous smooth undulating braided plasma bridge spanning opposing coils at high power (`level 8–10`).
    #[allow(clippy::too_many_arguments)]
    fn draw_braided_bridge(
        &self,
        p: &mut Painter,
        pal: &Pal,
        x0: f64,
        y0: f64,
        x1: f64,
        y1: f64,
        strands: usize,
        intensity: f64,
    ) {
        let span = (x1 - x0).abs().max(2.0);
        let steps = (span * 1.6).ceil().max(8.0) as usize;
        for s in 0..strands {
            let fs = s as f64;
            let ph = self.hum_t * (0.95 + fs * 0.35) + fs * (TAU / strands as f64) + self.seed;
            let amp = (1.4 + intensity * 2.2) * if s == 0 { 1.0 } else { 0.85 };
            let col = if s == 0 { pal.arc_core } else { pal.arc_mid };
            let mut prev = (x0, y0);
            for i in 1..=steps {
                let f = i as f64 / steps as f64;
                let env = (f * PI).sin();
                let rise = -env * (0.8 + intensity * 1.6); // hot plasma bows gently upward!
                let w1 = (f * TAU * 1.6 + ph).sin() * amp;
                let w2 = (f * TAU * 3.8 - ph * 1.4).cos() * (amp * 0.34);
                let cx = lerp(x0, x1, f);
                let cy = lerp(y0, y1, f) + rise + (w1 + w2) * env;
                safe_dot_line(p, prev.0, prev.1, cx, cy, col);
                if s == 0 && i % 2 == 0 {
                    add_px(p, cx, cy * 0.5, pal.arc_halo, intensity * 0.32);
                }
                prev = (cx, cy);
            }
        }
    }

    /// Render the mahogany Art-Deco console & brass trim rule.
    fn draw_console(&self, p: &mut Painter, pal: &Pal, base_py: usize) {
        if base_py >= p.h {
            return;
        }
        let w = p.w as f64;
        p.rect(0.0, base_py as f64, w, 1.0, pal.mahogany_hi, true);
        for yi in (base_py + 1)..p.h {
            let is_bot = yi + 1 == p.h && p.h - base_py >= 3;
            for xi in 0..p.w {
                let c = if is_bot {
                    pal.mahogany_dark
                } else if p.w >= 32 && xi % 12 == 0 {
                    pal.brass_dark
                } else {
                    pal.mahogany
                };
                p.set(xi as f64, yi as f64, c, true);
            }
        }
        // Subtle brass front nameplate stripe on thick consoles
        if p.h - base_py >= 2 && p.w >= 28 {
            let cy = (base_py + 1) as f64;
            let bx0 = (w * 0.42).floor();
            let bw = (w * 0.16).clamp(4.0, 14.0);
            p.rect(bx0, cy, bw, 1.0, pal.brass, true);
        }
    }

    /// Companion Nixie / plasma tubes arrayed along the mahogany console catching colored sympathy arcs.
    #[allow(clippy::too_many_arguments)]
    fn draw_companion_nixies(
        &self,
        p: &mut Painter,
        pal: &Pal,
        span_x0: f64,
        span_x1: f64,
        base_y: f64,
        mini_h: f64,
        tor_pts: &[(f64, f64)],
        skip_center: Option<(f64, f64)>,
        at_rest: bool,
        d: &PixelDials,
    ) {
        if span_x1 - span_x0 < 5.0 || tor_pts.is_empty() {
            return;
        }
        for slot in 0..4usize {
            let mx = if let Some((scx, shw)) = skip_center {
                // Split 2 tubes cleanly left & 2 tubes cleanly right of central rotary flywheel
                if slot < 2 {
                    lerp(
                        span_x0,
                        (scx - shw).max(span_x0 + 2.0),
                        (slot as f64 + 0.5) * 0.5,
                    )
                } else {
                    lerp(
                        (scx + shw).min(span_x1 - 2.0),
                        span_x1,
                        ((slot - 2) as f64 + 0.5) * 0.5,
                    )
                }
            } else {
                lerp(span_x0, span_x1, (slot as f64 + 0.5) / 4.0)
            };
            if let Some(m) = self.crew.in_slot(slot) {
                let mc = companion_color(m.slot, m.seed);
                let is_wait = m.waiting && beckon(m, d.t);
                let is_fail = failed(Some(m));
                let is_fin = finished(Some(m));
                let mg = if is_fail {
                    0.12
                } else if resting(Some(m)) {
                    0.26
                } else {
                    0.70 + 0.30 * (self.hum_t * 2.0 + m.seed * TAU).sin().abs()
                } * m.here;
                let tube_col = if is_wait {
                    0xffd65c
                } else if is_fail {
                    pal.smoke_col
                } else if is_fin {
                    mix(mc, 0xffffff, 0.58)
                } else {
                    mc
                };
                self.draw_vacuum_tube(
                    p,
                    pal,
                    mx,
                    base_y,
                    mini_h * m.here.max(0.45),
                    Some(tube_col),
                    if is_wait { 1.0 } else { mg },
                    is_wait || (m.busy > 0.48 && !m.leaving && !is_fail),
                    false,
                );
                if is_wait {
                    soft_orb(p, mx, base_y - mini_h * 0.6, 3.0, 0xffd250, 0.34, true);
                }
                // Pull slender colored sympathy arc straight from nearest toroid while working!
                if m.busy > 0.52
                    && !m.leaving
                    && !at_rest
                    && self.k_smoke < 0.7
                    && (d.t as usize + m.slot * 5) % 8 < 4
                {
                    let (tcx, tcy) = tor_pts
                        .iter()
                        .copied()
                        .min_by(|a, b| {
                            (a.0 - mx)
                                .abs()
                                .partial_cmp(&(b.0 - mx).abs())
                                .unwrap_or(std::cmp::Ordering::Equal)
                        })
                        .unwrap_or(tor_pts[0]);
                    let jitter = (hash1(d.t.floor() + m.slot as f64 * 17.0) - 0.5) * 2.6;
                    let midx = (tcx + mx) * 0.5 + jitter;
                    let midy = tcy + base_y - mini_h;
                    safe_dot_line(p, tcx, tcy * 2.0, midx, midy, mc);
                    safe_dot_line(
                        p,
                        midx,
                        midy,
                        mx,
                        (base_y - mini_h) * 2.0,
                        mix(mc, 0xffffff, 0.4),
                    );
                }
                if is_fin {
                    safe_dot_ring(
                        p,
                        mx,
                        (base_y - mini_h * 0.6) * 2.0,
                        (1.0 - m.here) * 3.2 + 0.9,
                        mc,
                    );
                }
                if is_fail {
                    safe_dot(p, mx, (base_y - mini_h - 1.0).max(0.0) * 2.0, pal.smoke_col);
                    safe_dot(
                        p,
                        mx + 0.9,
                        (base_y - mini_h - 0.4).max(0.0) * 2.0,
                        0xff7828,
                    );
                }
            } else if p.w >= 46 && p.h >= 12 {
                // Sleek unlit brass Nixie socket placeholder ready for subagents
                p.set(mx, (base_y - 0.5).max(0.0), pal.brass_dark, true);
                blend_px(p, mx, (base_y - 1.5).max(0.0), pal.glass, 0.28, false);
            }
        }
    }

    fn render(&self, p: &mut Painter, d: &PixelDials) {
        if p.w == 0 || p.h == 0 {
            return;
        }
        let work = work_factor(&self.ps.dials, d.level);
        let at_rest = self.ps.dials.at_rest();
        let pal = self.palette(d);
        let w = p.w as f64;
        let h = p.h as f64;

        let base_h = if d.tall {
            (h * 0.10).clamp(3.0, 9.0)
        } else if h >= 20.0 {
            3.0
        } else if h >= 12.0 {
            2.0
        } else {
            1.0
        };
        let base_y = (h - base_h).max(3.0);
        let base_py = (base_y.floor() as usize).min(p.h);

        // 1. Art-Deco riveted steel ribbed hall backdrop
        self.draw_hall_backdrop(p, &pal, base_py, d);

        // Cherenkov radiation blazing underwater-blue aura on Blue tint
        if self.k_blue > 0.08 {
            soft_orb(
                p,
                w * 0.5,
                base_y * 0.52,
                (w * 0.46).max(6.0),
                0x1484ff,
                self.k_blue * (0.34 + self.charge * 0.28 + d.night * 0.16),
                true,
            );
        }

        // 2. Overhead insulated copper busbar + hanging warm glass pendant lamps
        let bar_y = if d.tall {
            4.0
        } else if h >= 18.0 {
            2.0
        } else if h >= 12.0 {
            1.0
        } else {
            0.0
        };
        if h >= 8.0 {
            self.draw_overhead_busbar(p, &pal, bar_y, d);
        }

        let breath = 0.52 + 0.48 * (self.hum_t * 0.52 + self.seed).sin();
        let fil_glow = if at_rest {
            0.24 + breath * 0.28
        } else {
            0.62 + self.charge * 0.38
        };
        let flash_k = clamp01(self.flash * 0.72 + self.charge * 0.28);

        let ultra_wide = !d.tall && w >= 124.0;
        let twin = !d.tall && w >= 42.0 && !ultra_wide;
        let mut tor_pts: Vec<(f64, f64)> = Vec::with_capacity(4);

        if ultra_wide {
            // Ultra-wide (`120×5` etc.): 4 monumental opposing coils forming twin plasma chambers!
            let xs = [w * 0.14, w * 0.38, w * 0.62, w * 0.86];
            let dirs = [1.0, -1.0, 1.0, -1.0];
            let top_y = (bar_y + 1.4).min(base_y * 0.32);
            let coil_w = (w * 0.028).clamp(3.6, 6.2);
            let tor_rx = (coil_w * 1.42).clamp(4.4, 7.6);
            let tor_ry = (tor_rx * 0.34).clamp(1.1, (base_y * 0.22).max(1.1));
            let shaft_h = (base_y - top_y - tor_ry * 1.35).max(1.8);
            let tcy = (base_y - shaft_h - tor_ry * 0.78).max(tor_ry * 0.7);

            // 5 hanging warm pendant bulbs between the coil towers
            if h >= 10.0 {
                for frac in [0.05, 0.26, 0.50, 0.74, 0.95] {
                    self.draw_pendant_lamp(p, &pal, w * frac, bar_y, bar_y + 1.8, d);
                }
            }
            for (&cx, &dir) in xs.iter().zip(&dirs) {
                tor_pts.push((cx, tcy));
                if self.charge > 0.04 {
                    let cr = tor_rx * (1.8 + self.charge * 1.6);
                    let ca = clamp01(self.charge * (0.40 + d.night * 0.32));
                    soft_orb(p, cx, tcy, cr, pal.arc_halo, ca, true);
                }
                self.draw_coil(
                    p, &pal, cx, base_y, top_y, coil_w, tor_rx, tor_ry, dir, flash_k, false,
                );
            }
            // Outer grounded brass collectors & warm flanking vacuum tubes
            let knob_y = (base_y * 0.48).max(1.5);
            self.draw_collector_rod(p, &pal, 3.0, base_y, knob_y, flash_k);
            self.draw_collector_rod(p, &pal, w - 4.0, base_y, knob_y, flash_k);
            let th = (base_y * 0.42).clamp(1.8, 4.2);
            for tx in [xs[0] - tor_rx - 4.0, xs[3] + tor_rx + 4.0, w * 0.50] {
                self.draw_vacuum_tube(p, &pal, tx, base_y, th, None, fil_glow, true, false);
            }
            // Braided bridges & crackling arcs across both chambers + center span
            let pairs = [(0usize, 1usize), (2, 3), (1, 2)];
            if !at_rest && work > 0.72 && self.k_smoke < 0.6 {
                let bi = (work - 0.72) / 0.28;
                for (a, b) in pairs {
                    self.draw_braided_bridge(
                        p,
                        &pal,
                        xs[a] + tor_rx * 0.85,
                        tcy * 2.0,
                        xs[b] - tor_rx * 0.85,
                        tcy * 2.0,
                        if work > 0.88 { 3 } else { 2 },
                        bi,
                    );
                }
            }
            for a in &self.arcs {
                let k = clamp01(a.life / a.max_life.max(0.1));
                let jit = 1.8 + work * 3.4;
                let (li, ri) = pairs[(a.kind as usize) % pairs.len()];
                self.draw_jagged_bolt(
                    p,
                    &pal,
                    xs[li] + tor_rx * 0.82,
                    (tcy + a.spread * tor_ry * 0.8) * 2.0,
                    xs[ri] - tor_rx * 0.82,
                    (tcy - a.spread * tor_ry * 0.6) * 2.0,
                    a.seed,
                    a.phase,
                    jit,
                    k,
                    a.branch,
                    work > 0.50,
                );
            }
            self.draw_console(p, &pal, base_py);
            self.draw_companion_nixies(
                p,
                &pal,
                xs[1] + tor_rx + 3.0,
                xs[2] - tor_rx - 3.0,
                base_y,
                (base_y * 0.36).clamp(1.8, 3.6),
                &tor_pts,
                Some((w * 0.50, 3.0)),
                at_rest,
                d,
            );
        } else if twin {
            // Wide band (`24×8` = 48×16, `40×12` = 80×24): TWIN IMPOSING OPPOSING COILS!
            let lx = w * 0.21;
            let rx = w * 0.79;
            let top_y = if h >= 20.0 {
                bar_y + 2.6
            } else {
                (bar_y + 1.8).min(base_y * 0.28)
            };
            let coil_w = (w * 0.088).clamp(4.0, 6.8);
            let tor_rx = (coil_w * 1.24).clamp(4.6, 8.6);
            let tor_ry = (tor_rx * 0.38).clamp(1.4, 3.0);
            let shaft_h = (base_y - top_y - tor_ry * 1.35).max(1.8);
            let tcy = (base_y - shaft_h - tor_ry * 0.78).max(tor_ry * 0.7);
            tor_pts.push((lx, tcy));
            tor_pts.push((rx, tcy));

            // 3 hanging industrial warm pendant lamps in ceiling vault (outer bays + high center)
            if h >= 12.0 {
                let p_drop = if h >= 20.0 { 2.5 } else { 1.6 };
                self.draw_pendant_lamp(
                    p,
                    &pal,
                    (lx - tor_rx - 1.5).max(2.5),
                    bar_y,
                    bar_y + p_drop,
                    d,
                );
                self.draw_pendant_lamp(p, &pal, w * 0.50, bar_y, bar_y + p_drop * 0.85, d);
                self.draw_pendant_lamp(
                    p,
                    &pal,
                    (rx + tor_rx + 1.5).min(w - 2.5),
                    bar_y,
                    bar_y + p_drop,
                    d,
                );
            }

            // Twin round glowing brass analog kilovolt wall meters framing the lower-mid bay
            if h >= 12.0 && w >= 44.0 {
                let big = h >= 20.0 && w >= 66.0;
                let g_rx = if big { 3.8 } else { 2.1 };
                let g_ry = if big { 2.1 } else { 1.2 };
                let gy = if big { base_y - 7.8 } else { base_y - 3.6 };
                let gx_off = if big { 11.5 } else { 6.6 };
                let jitter_v = if at_rest {
                    0.0
                } else {
                    (self.hum_t * 1.7).sin() * 0.03 * self.charge
                };
                self.draw_kv_meter(
                    p,
                    &pal,
                    w * 0.5 - gx_off,
                    gy,
                    g_rx,
                    g_ry,
                    self.kv_meter + jitter_v,
                    d,
                );
                self.draw_kv_meter(
                    p,
                    &pal,
                    w * 0.5 + gx_off,
                    gy,
                    g_rx,
                    g_ry,
                    clamp01(self.kv_meter * 0.94 + self.flash * 0.14),
                    d,
                );
            }

            // Soft velvety St. Elmo's plasma corona blooming around both polished toroids
            if self.charge > 0.04 {
                let cr = tor_rx * (1.85 + self.charge * 1.55 + self.flash * 0.45);
                let ca = clamp01(self.charge * (0.44 + d.night * 0.34));
                soft_orb(p, lx, tcy, cr, pal.arc_halo, ca, true);
                soft_orb(p, rx, tcy, cr, pal.arc_halo, ca, true);
                if self.charge > 0.45 {
                    soft_orb(
                        p,
                        w * 0.5,
                        tcy,
                        (rx - lx) * 0.36,
                        pal.arc_halo,
                        (self.charge - 0.45) * (0.28 + d.night * 0.32),
                        true,
                    );
                }
            }

            // Extra Cherenkov glow hugging each copper shaft on Blue tint
            if self.k_blue > 0.15 {
                soft_orb(
                    p,
                    lx,
                    (tcy + base_y) * 0.5,
                    tor_rx * 1.5,
                    0x2caeff,
                    self.k_blue * 0.30,
                    true,
                );
                soft_orb(
                    p,
                    rx,
                    (tcy + base_y) * 0.5,
                    tor_rx * 1.5,
                    0x2caeff,
                    self.k_blue * 0.30,
                    true,
                );
            }

            self.draw_coil(
                p, &pal, lx, base_y, top_y, coil_w, tor_rx, tor_ry, 1.0, flash_k, false,
            );
            self.draw_coil(
                p, &pal, rx, base_y, top_y, coil_w, tor_rx, tor_ry, -1.0, flash_k, false,
            );

            // Grounded brass collector rods at outer edges + flanking warm glass vacuum tubes
            let knob_y = (base_y * 0.44).max(bar_y + 2.0);
            self.draw_collector_rod(p, &pal, 1.5, base_y, knob_y, flash_k);
            self.draw_collector_rod(p, &pal, w - 2.5, base_y, knob_y, flash_k);
            let th = (base_y * 0.28).clamp(2.0, 4.6);
            let tl = lerp(2.0, lx - coil_w * 0.72, 0.52);
            let tr = lerp(w - 3.0, rx + coil_w * 0.72, 0.52);
            let wide_tube = w >= 68.0;
            self.draw_vacuum_tube(p, &pal, tl, base_y, th, None, fil_glow, true, wide_tube);
            self.draw_vacuum_tube(p, &pal, tr, base_y, th, None, fil_glow, true, wide_tube);

            // Spinning center brass rotary spark-gap flywheel!
            let show_wheel = w >= 46.0 && h >= 12.0;
            let wheel_rx = if h >= 20.0 { 4.2 } else { 2.5 };
            let wheel_ry = if h >= 20.0 { 2.5 } else { 1.5 };
            if show_wheel {
                self.draw_rotary_spark_gap(p, &pal, w * 0.50, base_y, wheel_rx, wheel_ry, d);
            }

            // Smooth undulating braided plasma bridges at peak (`level 8–10`)
            if !at_rest && work > 0.72 && self.k_smoke < 0.6 {
                let bi = (work - 0.72) / 0.28 * (1.0 - self.k_smoke * 0.7);
                self.draw_braided_bridge(
                    p,
                    &pal,
                    lx + tor_rx * 0.85,
                    tcy * 2.0,
                    rx - tor_rx * 0.85,
                    tcy * 2.0,
                    if work > 0.88 { 3 } else { 2 },
                    bi,
                );
            }

            // Graceful probing tendrils (2–4) -> thick glowing branching arcs (5–10)
            for a in &self.arcs {
                let k = clamp01(a.life / a.max_life.max(0.1));
                let jit = 1.4 + work * 3.4;
                let thick = work >= 0.44;
                match a.kind {
                    0 | 4 => {
                        let y_off = a.spread * tor_ry * 1.1;
                        self.draw_jagged_bolt(
                            p,
                            &pal,
                            lx + tor_rx * 0.84,
                            (tcy + y_off) * 2.0,
                            rx - tor_rx * 0.84,
                            (tcy - y_off * 0.65) * 2.0,
                            a.seed,
                            a.phase,
                            jit,
                            k,
                            a.branch,
                            thick,
                        );
                    }
                    1 => {
                        self.draw_jagged_bolt(
                            p,
                            &pal,
                            lx - tor_rx * 0.82,
                            tcy * 2.0,
                            1.8,
                            (knob_y + a.spread * 1.4)
                                .clamp(bar_y + 1.0, (base_y - 1.0).max(bar_y + 1.0))
                                * 2.0,
                            a.seed,
                            a.phase,
                            jit * 0.7,
                            k,
                            a.branch,
                            thick,
                        );
                    }
                    2 => {
                        self.draw_jagged_bolt(
                            p,
                            &pal,
                            rx + tor_rx * 0.82,
                            tcy * 2.0,
                            w - 2.8,
                            (knob_y + a.spread * 1.4)
                                .clamp(bar_y + 1.0, (base_y - 1.0).max(bar_y + 1.0))
                                * 2.0,
                            a.seed,
                            a.phase,
                            jit * 0.7,
                            k,
                            a.branch,
                            thick,
                        );
                    }
                    _ => {
                        let cx = if a.spread < 0.0 { lx } else { rx };
                        let ex = (cx + a.spread * w * 0.22).clamp(2.0, (w - 2.0).max(2.0));
                        self.draw_jagged_bolt(
                            p,
                            &pal,
                            cx,
                            (tcy - tor_ry * 0.72) * 2.0,
                            ex,
                            (bar_y + 0.8) * 2.0,
                            a.seed,
                            a.phase,
                            jit * 0.55,
                            k,
                            false,
                            false,
                        );
                    }
                }
            }

            self.draw_console(p, &pal, base_py);
            self.draw_companion_nixies(
                p,
                &pal,
                lx + coil_w * 0.95,
                rx - coil_w * 0.95,
                base_y,
                (if h >= 20.0 { 3.2_f64 } else { 2.0_f64 }).min(base_y - 1.5),
                &tor_pts,
                if show_wheel {
                    Some((w * 0.50, wheel_rx + 2.2))
                } else {
                    None
                },
                at_rest,
                d,
            );
        } else if d.tall {
            // Tall spine (`22×50` = 44×100): SOARING WARDENCLYFFE CATHEDRAL SPIRE!
            let cx = w * 0.50;
            // Overhead hanging industrial pendant lamps inside vault
            self.draw_pendant_lamp(p, &pal, w * 0.18, bar_y, bar_y + 3.0, d);
            self.draw_pendant_lamp(p, &pal, cx, bar_y, bar_y + 2.4, d);
            self.draw_pendant_lamp(p, &pal, w * 0.82, bar_y, bar_y + 3.0, d);

            // Twin glowing round brass kilovolt meters high in upper cathedral bays
            if w >= 28.0 {
                let g_rx = (w * 0.095).clamp(2.4, 4.0);
                let g_ry = (g_rx * 0.58).clamp(1.4, 2.3);
                let gy = (h * 0.13).clamp(9.0, 14.0);
                self.draw_kv_meter(p, &pal, w * 0.24, gy, g_rx, g_ry, self.kv_meter, d);
                self.draw_kv_meter(
                    p,
                    &pal,
                    w * 0.76,
                    gy,
                    g_rx,
                    g_ry,
                    clamp01(self.kv_meter * 0.95 + self.flash * 0.12),
                    d,
                );
            }

            let top_y = (h * 0.21).max(12.0);
            let coil_w = (w * 0.24).clamp(4.0, 10.5);
            let tor_rx = (w * 0.31).clamp(5.0, 13.5);
            let tor_ry = (tor_rx * 0.40).clamp(1.8, 5.2);
            let shaft_h = (base_y - top_y - tor_ry * 1.35).max(8.0);
            let tcy = (base_y - shaft_h - tor_ry * 0.78).max(tor_ry + 4.0);
            tor_pts.push((cx, tcy));

            if self.charge > 0.04 {
                let cr = tor_rx * (1.7 + self.charge * 1.65 + self.flash * 0.45);
                let ca = clamp01(self.charge * (0.46 + d.night * 0.34));
                soft_orb(p, cx, tcy, cr, pal.arc_halo, ca, true);
            }

            self.draw_coil(
                p, &pal, cx, base_y, top_y, coil_w, tor_rx, tor_ry, 0.0, flash_k, true,
            );

            // Vertical insulated ladder collector rods studded with brass spheres on both walls
            let rod_l = (w * 0.09).max(2.0);
            let rod_r = (w * 0.91).min(w - 2.5);
            let rod_top = (tcy - tor_ry * 0.6).max(bar_y + 4.0);
            self.draw_collector_rod(p, &pal, rod_l, base_y, rod_top, flash_k);
            self.draw_collector_rod(p, &pal, rod_r, base_y, rod_top, flash_k);
            let tiers = [0.22, 0.44, 0.66, 0.84];
            for frac in tiers {
                let sy = lerp(rod_top, base_y - 4.0, frac);
                p.set(rod_l, sy, pal.brass_hi, true);
                p.set(rod_l + 1.0, sy, pal.brass, true);
                p.set(rod_r, sy, pal.brass_hi, true);
                p.set(rod_r - 1.0, sy, pal.brass, true);
            }

            // Multi-tier branching cathedral lightning arcs!
            let rod_bot = (base_y - 6.0).max(rod_top);
            for a in &self.arcs {
                let k = clamp01(a.life / a.max_life.max(0.1));
                let jit = 1.8 + work * 3.8;
                let thick = work >= 0.44;
                let (sx, sy, ex, ey) = match a.kind {
                    0 | 1 => (
                        cx - tor_rx * 0.85,
                        tcy,
                        rod_l + 0.8,
                        (tcy + a.spread * 16.0).clamp(rod_top, rod_bot),
                    ),
                    2 => (
                        cx + tor_rx * 0.85,
                        tcy,
                        rod_r - 0.8,
                        (tcy + a.spread * 16.0).clamp(rod_top, rod_bot),
                    ),
                    4 => {
                        let tier_y = lerp(tcy + tor_ry * 2.5, base_y - 16.0, a.spread.abs());
                        if a.spread < 0.0 {
                            (cx - coil_w * 0.68, tier_y, rod_l + 0.8, tier_y + 2.0)
                        } else {
                            (cx + coil_w * 0.68, tier_y, rod_r - 0.8, tier_y + 2.0)
                        }
                    }
                    _ => (
                        cx + a.spread * tor_rx * 0.45,
                        tcy - tor_ry * 0.75,
                        (cx + a.spread * w * 0.40).clamp(3.0, (w - 3.0).max(3.0)),
                        bar_y + 1.0,
                    ),
                };
                self.draw_jagged_bolt(
                    p,
                    &pal,
                    sx,
                    sy * 2.0,
                    ex,
                    ey * 2.0,
                    a.seed,
                    a.phase,
                    jit,
                    k,
                    a.branch,
                    thick,
                );
            }

            // Flanking warm vacuum tubes + embedded central spinning rotary spark-gap flywheel
            let th = (h * 0.06).clamp(3.0, 5.5);
            self.draw_vacuum_tube(
                p,
                &pal,
                rod_l + 3.2,
                base_y,
                th,
                None,
                fil_glow,
                true,
                w >= 36.0,
            );
            self.draw_vacuum_tube(
                p,
                &pal,
                rod_r - 3.2,
                base_y,
                th,
                None,
                fil_glow,
                true,
                w >= 36.0,
            );
            if w >= 28.0 {
                self.draw_rotary_spark_gap(p, &pal, cx, base_y - 1.0, 3.6, 2.2, d);
            }

            self.draw_console(p, &pal, base_py);
            self.draw_companion_nixies(
                p,
                &pal,
                w * 0.16,
                w * 0.84,
                base_y,
                3.6,
                &tor_pts,
                Some((cx, 5.2)),
                at_rest,
                d,
            );
        } else {
            // Compact band (`15×4` = 30×8, `6×3` = 12×6): ONE BOLD COMMANDING CENTER COIL!
            let cx = w * 0.50;
            let top_y = if h >= 10.0 { 1.2 } else { 0.4 };
            let coil_w = (w * 0.19).clamp(2.4, 5.8);
            let tor_rx = (coil_w * 1.22).clamp(3.0, 6.8);
            let tor_ry = (tor_rx * 0.30).clamp(0.95, (base_y * 0.25).max(0.95));
            let shaft_h = (base_y - top_y - tor_ry * 1.35).max(1.8);
            let tcy = (base_y - shaft_h - tor_ry * 0.78).max(tor_ry * 0.7);
            tor_pts.push((cx, tcy));

            // Warm subtle upper corner pendant lamps so even 15×4 feels like an atmospheric power hall!
            if w >= 22.0 {
                p.lamp(2.5, (bar_y + 0.5).min(1.0), pal.pendant_bulb);
                p.lamp(w - 3.5, (bar_y + 0.5).min(1.0), pal.pendant_bulb);
                soft_orb(
                    p,
                    2.5,
                    1.5,
                    3.0,
                    pal.pendant_glow,
                    0.14 + self.lamp_surge * 0.18,
                    true,
                );
                soft_orb(
                    p,
                    w - 3.5,
                    1.5,
                    3.0,
                    pal.pendant_glow,
                    0.14 + self.lamp_surge * 0.18,
                    true,
                );
            }

            if self.charge > 0.04 {
                let cr = tor_rx * (1.75 + self.charge * 1.65);
                let ca = clamp01(self.charge * (0.46 + d.night * 0.34));
                soft_orb(p, cx, tcy, cr, pal.arc_halo, ca, true);
            }

            self.draw_coil(
                p, &pal, cx, base_y, top_y, coil_w, tor_rx, tor_ry, 0.0, flash_k, false,
            );

            let rod_l = (w * 0.09).max(1.2);
            let rod_r = (w * 0.91).min(w - 1.8);
            let rod_y = (base_y * 0.44).max(1.4);
            self.draw_collector_rod(p, &pal, rod_l, base_y, rod_y, flash_k);
            self.draw_collector_rod(p, &pal, rod_r, base_y, rod_y, flash_k);

            let th = (base_y * 0.38).clamp(1.4, 3.4);
            let tl = lerp(rod_l, cx - coil_w * 0.65, 0.50);
            let tr = lerp(rod_r, cx + coil_w * 0.65, 0.50);
            self.draw_vacuum_tube(p, &pal, tl, base_y, th, None, fil_glow, true, false);
            self.draw_vacuum_tube(p, &pal, tr, base_y, th, None, fil_glow, true, false);

            if !at_rest && work > 0.76 && self.k_smoke < 0.6 && w >= 22.0 {
                let bi = (work - 0.76) / 0.24;
                self.draw_braided_bridge(
                    p,
                    &pal,
                    cx - tor_rx * 0.82,
                    tcy * 2.0,
                    rod_l,
                    rod_y * 2.0,
                    2,
                    bi,
                );
                self.draw_braided_bridge(
                    p,
                    &pal,
                    cx + tor_rx * 0.82,
                    tcy * 2.0,
                    rod_r,
                    rod_y * 2.0,
                    2,
                    bi,
                );
            }
            let rod_hi = (base_y - 0.6).max(0.8);
            for a in &self.arcs {
                let k = clamp01(a.life / a.max_life.max(0.1));
                let jit = 1.4 + work * 2.8;
                let (sx, ex, ey) = match a.kind {
                    0 | 1 | 4 => (
                        cx - tor_rx * 0.82,
                        rod_l,
                        (rod_y + a.spread * 1.4).clamp(0.8, rod_hi),
                    ),
                    2 => (
                        cx + tor_rx * 0.82,
                        rod_r,
                        (rod_y + a.spread * 1.4).clamp(0.8, rod_hi),
                    ),
                    _ => (
                        cx + a.spread * tor_rx * 0.4,
                        (cx + a.spread * w * 0.44).clamp(1.0, (w - 1.0).max(1.0)),
                        0.5,
                    ),
                };
                self.draw_jagged_bolt(
                    p,
                    &pal,
                    sx,
                    tcy * 2.0,
                    ex,
                    ey * 2.0,
                    a.seed,
                    a.phase,
                    jit,
                    k,
                    a.branch,
                    work > 0.50,
                );
            }

            self.draw_console(p, &pal, base_py);
            if w >= 22.0 {
                self.draw_companion_nixies(
                    p,
                    &pal,
                    w * 0.16,
                    w * 0.84,
                    base_y,
                    (base_y * 0.30).clamp(1.2, 2.2),
                    &tor_pts,
                    Some((cx, coil_w * 0.75)),
                    at_rest,
                    d,
                );
            }
        }

        // Expanding circular pulsing harmonic electromagnetic shockwave rings (`level 8–10`)
        if !at_rest && work > 0.76 && self.k_smoke < 0.55 {
            let intensity = (work - 0.76) / 0.24 * (1.0 - self.k_smoke * 0.7);
            let max_r = (w * if ultra_wide { 0.12 } else { 0.28 }).clamp(4.0, 22.0);
            for prog in [self.ring_a, self.ring_b] {
                let ring_r = lerp(2.4, max_r, prog);
                let fade = smoothstep(0.0, 0.14, prog) * (1.0 - prog) * intensity;
                if fade > 0.05 {
                    let rc = mix(pal.wall_top, pal.arc_halo, clamp01(fade * 0.90));
                    for &(tcx, tcy) in &tor_pts {
                        safe_dot_ring(p, tcx, tcy * 2.0, ring_r, rc);
                    }
                }
            }
        }

        // Blown capacitor rolling grey-amber ozone smoke & weak sputter sparks (`Smoke` tint)
        if self.k_smoke > 0.18 {
            for i in 0..3 {
                let fi = i as f64;
                let prog = (d.t * 0.022 + fi * 0.33) % 1.0;
                let ox = w * (0.42 + fi * 0.08) + (prog * TAU + self.seed).sin() * 3.0;
                let oy = lerp(base_y - 1.0, 1.5, prog);
                soft_orb(
                    p,
                    ox,
                    oy,
                    3.0 + prog * 4.5,
                    pal.smoke_col,
                    self.k_smoke * (1.0 - prog * 0.5) * 0.34,
                    false,
                );
            }
        }
        for oz in &self.ozone {
            let ox = oz.x * w;
            let oy = (base_y - oz.y * base_y * 0.88) * 2.0;
            let oc = if oz.ember { 0xff822c } else { pal.smoke_col };
            safe_dot(p, ox, oy, mix(pal.wall_top, oc, clamp01(oz.life * 1.45)));
            if oz.ember && oz.life > 0.2 {
                add_px(p, ox, oy * 0.5, 0xff7824, oz.life * 0.38);
            }
        }

        clear_dots_on_keep(p);
    }
}

impl Scene for Tesla {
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

        self.hum_t += if at_rest { 0.045 } else { 0.13 + work * 0.28 };

        // Smooth inertial charge, ambient discharge glow, pendant surge & kilovolt needle
        let goal_charge = if at_rest {
            0.0
        } else {
            (0.22 + work * 0.78) * (1.0 - self.k_smoke * 0.58)
        };
        self.charge = approach(self.charge, goal_charge, 0.075);
        self.flash = approach(self.flash, 0.0, 0.16);
        let goal_lamp = if at_rest {
            0.08 + 0.06 * (self.hum_t * 0.6 + self.seed).sin()
        } else {
            clamp01(0.22 + self.charge * 0.45 + self.flash * 0.42) * (1.0 - self.k_smoke * 0.6)
        };
        self.lamp_surge = approach(self.lamp_surge, goal_lamp, 0.12);

        let goal_kv = if at_rest {
            0.04
        } else {
            clamp01((0.14 + work * 0.84) * (1.0 - self.k_smoke * 0.65) + self.flash * 0.08)
        };
        self.kv_meter = approach(self.kv_meter, goal_kv, 0.07);

        // Coupled mechanical rotary spark-gap flywheel acceleration & amber commutation sparks
        let goal_vel = if at_rest {
            0.0
        } else {
            (0.06 + work * 0.52) * (1.0 - self.k_smoke * 0.55)
        };
        self.wheel_vel = approach(self.wheel_vel, goal_vel, 0.055);
        self.wheel_ang = (self.wheel_ang + self.wheel_vel) % TAU;

        if self.wheel_vel > 0.05 && self.comm_sparks.len() < 18 && self.k_smoke < 0.7 {
            let sp_p = clamp01(work * 0.55 + 0.08);
            if self.rng.f() < sp_p {
                let side = if self.rng.f() < 0.5 { -1.0 } else { 1.0 };
                let ml = 6.0 + self.rng.f() * 8.0;
                self.comm_sparks.push(CommSpark {
                    side,
                    dx: side * 0.3,
                    dy: (self.rng.f() - 0.5) * 0.8,
                    vx: side * (0.20 + self.rng.f() * (0.35 + work * 0.4)),
                    vy: -(0.22 + self.rng.f() * 0.45),
                    life: ml,
                    max_life: ml,
                });
            }
        }
        for sp in &mut self.comm_sparks {
            sp.dx += sp.vx;
            sp.dy += sp.vy;
            sp.vy += 0.07;
            sp.life -= 1.0;
        }
        self.comm_sparks.retain(|sp| sp.life > 0.0);

        // Dual staggered expanding harmonic rings at level 8–10
        if !at_rest && work > 0.76 {
            let dr = 0.032 + (work - 0.76) * 0.085;
            self.ring_a = (self.ring_a + dr) % 1.0;
            self.ring_b = (self.ring_b + dr) % 1.0;
        } else {
            self.ring_a = 0.0;
            self.ring_b = 0.5;
        }

        // Update & spawn smooth organic high-voltage plasma arcs (zero crackling bolts at idle!)
        for a in &mut self.arcs {
            a.life -= 1.0;
            a.phase += 0.42 + work * 0.35;
            if (d.t as usize) % 3 == 0 {
                a.seed += 5.9;
            }
        }
        self.arcs.retain(|a| a.life > 0.0);

        if !at_rest {
            let max_arcs = if work > 0.82 {
                6
            } else if work > 0.44 {
                4
            } else {
                2
            };
            let spawn_p = (0.07 + work * 0.56) * (1.0 - self.k_smoke * 0.65);
            if self.arcs.len() < max_arcs && self.rng.f() < spawn_p {
                let roll = self.rng.f();
                let kind = if roll < 0.36 {
                    0
                } else if roll < 0.58 {
                    1
                } else if roll < 0.80 {
                    2
                } else if roll < 0.91 {
                    3
                } else {
                    4
                };
                let dur = 4.0 + work * 4.5 + self.rng.f() * 3.5;
                self.arcs.push(ArcBolt {
                    kind,
                    spread: self.rng.f() * 2.0 - 1.0,
                    phase: self.rng.f() * TAU,
                    seed: self.rng.f() * 999.0,
                    life: dur,
                    max_life: dur,
                    branch: work > 0.44 && self.rng.f() < 0.68,
                });
                // Smoothly boost discharge glow (capped cleanly, never jarring blackout strobe)
                self.flash = (self.flash + 0.30 + work * 0.24).min(0.95);
            }
            // Level 9–10 symmetrical twin forked discharges for peak symphony
            if work > 0.85 && self.arcs.len() < 5 && self.rng.f() < 0.22 && self.k_smoke < 0.45 {
                let s = self.rng.f() * 999.0;
                let ph = self.rng.f() * TAU;
                self.arcs.push(ArcBolt {
                    kind: 1,
                    spread: -0.32,
                    phase: ph,
                    seed: s,
                    life: 5.0,
                    max_life: 5.0,
                    branch: true,
                });
                self.arcs.push(ArcBolt {
                    kind: 2,
                    spread: 0.32,
                    phase: ph + PI,
                    seed: s + 111.0,
                    life: 5.0,
                    max_life: 5.0,
                    branch: true,
                });
                self.flash = (self.flash + 0.38).min(1.0);
            }
        } else {
            self.arcs.clear();
        }

        // Blown-capacitor ozone smoke & weak orange sputter sparks under Smoke tint
        if self.k_smoke > 0.18 && self.rng.f() < 0.56 * self.k_smoke && self.ozone.len() < 32 {
            let ember = self.rng.f() < 0.24;
            self.ozone.push(OzonePuff {
                x: 0.34 + self.rng.f() * 0.32,
                y: 0.0,
                vx: (self.rng.f() - 0.5) * 0.011,
                vy: if ember {
                    0.030 + self.rng.f() * 0.022
                } else {
                    0.013 + self.rng.f() * 0.015
                },
                life: if ember {
                    0.38
                } else {
                    0.82 + self.rng.f() * 0.30
                },
                ember,
            });
        }
        for oz in &mut self.ozone {
            oz.x += oz.vx;
            oz.y += oz.vy;
            oz.life -= 0.024;
        }
        self.ozone.retain(|oz| oz.life > 0.0 && oz.y < 1.1);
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
