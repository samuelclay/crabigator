//! Tesla: Art-Deco high-voltage copper Tesla coil and glass vacuum-tube
//! console. Serene and silent with barely-breathing warm tungsten tube
//! filaments at idle; ignites St. Elmo's corona, jagged sparks, branching
//! plasma tendrils, and symmetrical white-core lightning with pulsing halo
//! rings at level 10. Wide band features twin opposing coils slinging long
//! horizontal plasma bridges; tall spine raises a soaring Wardenclyffe spire.

use std::f64::consts::{PI, TAU};

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, finished, resting, Crew};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, clamp01, hash1, mix};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, blend_px, companion_color, custom_def, dot_line, dot_ring,
    ease_tint, hero_tint, lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("tesla", 288.0, |seed| Box::new(Tesla::new(seed)));

#[derive(Clone, Debug)]
struct ArcBolt {
    /// 0 = bridge between twin coils, 1 = left side rod/corner, 2 = right side rod/corner,
    /// 3 = upward radial corona fork.
    kind: u8,
    /// Angle or vertical endpoint jitter in -1..1.
    spread: f64,
    seed: f64,
    life: f64,
    max_life: f64,
    branch: bool,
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
    ring_prog: f64,
    k_smoke: f64,
    k_blue: f64,
    arcs: Vec<ArcBolt>,
    ozone: Vec<OzonePuff>,
}

struct Pal {
    wall_top: u32,
    wall_bot: u32,
    wall_rib: u32,
    mahogany: u32,
    mahogany_hi: u32,
    copper: u32,
    copper_dark: u32,
    copper_hi: u32,
    porcelain: u32,
    toroid: u32,
    toroid_hi: u32,
    toroid_shade: u32,
    brass: u32,
    glass: u32,
    filament_dim: u32,
    filament_hot: u32,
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
            ring_prog: 0.0,
            k_smoke: 0.0,
            k_blue: 0.0,
            arcs: Vec::new(),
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
        // Dynamic arc flash illuminates hidden copper & walls in dark night powerhouse!
        let lit = clamp01(self.flash * 0.72 + self.charge * 0.20);
        let dark_k = clamp01(n * (1.0 - lit * 0.62));

        let wall_top = mix(
            wash_tint(0x283242, wall_hue, 0.72, 0.11),
            wash_tint(0x04050a, wall_hue, 0.48, 0.05),
            dark_k,
        );
        let wall_bot = mix(
            wash_tint(0x3a4659, wall_hue, 0.70, 0.11),
            wash_tint(0x080a12, wall_hue, 0.48, 0.05),
            dark_k,
        );
        let wall_rib = mix(wall_top, 0x020306, 0.36);

        let mahogany = mix(
            wash_tint(0x4f2918, wall_hue, 0.25, 0.03),
            0x0c0705,
            dark_k * 0.88,
        );
        let mahogany_hi = mix(0x7c4328, 0x1a100b, dark_k * 0.84);

        let copper = mix(0xb86432, 0x1e110a, dark_k * 0.86);
        let copper_dark = mix(0x6e3618, 0x0e0805, dark_k * 0.88);
        let copper_hi = mix(0xf0a668, 0x452716, dark_k * 0.75);
        let porcelain = mix(0xe8e3da, 0x262830, dark_k * 0.85);
        let toroid = mix(0xc8c3bc, 0x24262e, dark_k * 0.84);
        let toroid_hi = mix(0xf5f2eb, 0x484d5e, dark_k * 0.76);
        let toroid_shade = mix(0x76736e, 0x12141a, dark_k * 0.86);
        let brass = mix(0xd4a448, 0x2c2210, dark_k * 0.84);
        let glass = mix(0x8fa8ba, 0x1f2836, dark_k * 0.76);

        // Plasma arc & corona shift freely around OKLCH via hero_tint; Cherenkov blue under Blue!
        let arc_mid_nat = hero_tint(0xa855ff, hue, 0.21);
        let arc_halo_nat = hero_tint(0x6b38f5, halo_hue, 0.19);
        let arc_mid = mix(arc_mid_nat, 0x2ca8ff, b);
        let arc_halo = mix(arc_halo_nat, 0x1068e8, b);
        let arc_core = mix(arc_mid, 0xffffff, 0.78);

        let at = |c: u32, sa: f64, ba: f64| apply_tints(c, s, b, 0x4d4e52, sa, ba);
        Pal {
            wall_top: at(wall_top, 0.56, 0.72),
            wall_bot: at(wall_bot, 0.56, 0.72),
            wall_rib: at(wall_rib, 0.50, 0.65),
            mahogany: at(mahogany, 0.50, 0.55),
            mahogany_hi: at(mahogany_hi, 0.50, 0.55),
            copper: at(copper, 0.45, 0.48),
            copper_dark: at(copper_dark, 0.45, 0.48),
            copper_hi: at(copper_hi, 0.40, 0.45),
            porcelain: at(porcelain, 0.42, 0.45),
            toroid: at(toroid, 0.40, 0.45),
            toroid_hi: at(toroid_hi, 0.35, 0.40),
            toroid_shade: at(toroid_shade, 0.42, 0.48),
            brass: at(brass, 0.48, 0.50),
            glass: at(glass, 0.40, 0.55),
            filament_dim: mix(0x9e4b10, 0x2494e8, b * 0.85),
            filament_hot: mix(0xffb444, 0x8ce8ff, b * 0.85),
            arc_core,
            arc_mid: apply_tints(arc_mid, s, 0.0, 0xd47838, 0.65, 0.0),
            arc_halo: apply_tints(arc_halo, s, 0.0, 0x8a522c, 0.65, 0.0),
            smoke_col: mix(0x7d8088, 0x353840, n * 0.65),
        }
    }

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
        jitter: f64,
        alpha: f64,
        branch: bool,
    ) {
        let dx = x1 - x0;
        let dy = y1 - y0;
        let len = (dx * dx + dy * dy).sqrt().max(1.0);
        let nx = -dy / len;
        let ny = dx / len;
        let segs = (len / 2.6).clamp(3.0, 14.0) as usize;
        let mut px = x0;
        let mut py = y0;
        let core_c = mix(pal.arc_mid, pal.arc_core, clamp01(alpha * 1.15));
        for i in 1..=segs {
            let f = i as f64 / segs as f64;
            let env = (f * PI).sin();
            let off = if i == segs {
                0.0
            } else {
                (hash1(seed + i as f64 * 23.7) - 0.5) * 2.0 * jitter * env
            };
            let qx = x0 + dx * f + nx * off;
            let qy = y0 + dy * f + ny * off;
            dot_line(p, px, py, qx, qy, core_c);
            add_px(
                p,
                (px + qx) * 0.5,
                (py + qy) * 0.25,
                pal.arc_halo,
                alpha * 0.34,
            );

            if branch && (i == segs / 3 || i == (segs * 2) / 3) {
                let side = if hash1(seed + i as f64 * 53.1) > 0.5 {
                    1.0
                } else {
                    -1.0
                };
                let blen = len * (0.22 + hash1(seed + i as f64 * 71.0) * 0.20);
                let bx = qx + (dx / len) * blen * 0.55 + nx * side * blen * 0.72;
                let by = qy + (dy / len) * blen * 0.55 + ny * side * blen * 0.72;
                let midx = (qx + bx) * 0.5 + (hash1(seed + i as f64 * 89.0) - 0.5) * 1.6;
                let midy = (qy + by) * 0.5 + (hash1(seed + i as f64 * 97.0) - 0.5) * 1.6;
                dot_line(p, qx, qy, midx, midy, pal.arc_mid);
                dot_line(p, midx, midy, bx, by, pal.arc_halo);
            }
            px = qx;
            py = qy;
        }
    }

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
        flash_k: f64,
    ) {
        let shaft_h = (base_y - top_y - tor_ry * 1.4).max(1.5);
        let shaft_top = base_y - shaft_h;
        let hw = (coil_w * 0.5).max(0.8);

        // White porcelain insulator collar at base
        let ins_h = (shaft_h * 0.22).clamp(0.8, 2.5);
        p.rect(
            cx - hw * 1.25,
            base_y - ins_h,
            hw * 2.5,
            ins_h,
            pal.porcelain,
            true,
        );

        // Stacked ribbed copper secondary windings (catch plasma flash highlights!)
        let rows = (shaft_h - ins_h).max(1.0).ceil() as usize;
        for ry in 0..rows {
            let py = shaft_top + ry as f64;
            let rib = if ry % 2 == 0 {
                pal.copper
            } else {
                pal.copper_dark
            };
            let lit_rib = mix(rib, pal.arc_mid, flash_k * 0.30);
            p.rect(cx - hw, py, (hw * 2.0).max(1.4), 1.0, lit_rib, true);
            if hw >= 1.5 && ry % 2 == 0 {
                let spec = mix(pal.copper_hi, pal.arc_core, flash_k * 0.45);
                p.set(cx - hw * 0.45, py, spec, true);
            }
        }

        // Porcelain neck ring right under toroid
        if shaft_h >= 4.0 {
            p.rect(cx - hw * 1.1, shaft_top, hw * 2.2, 0.9, pal.porcelain, true);
        }

        // Smooth polished donut toroid cap
        let tcy = (shaft_top - tor_ry * 0.85).max(0.6);
        let y0 = (tcy - tor_ry).floor().max(0.0) as usize;
        let y1 = ((tcy + tor_ry).ceil() as usize).min(p.h.saturating_sub(1));
        let x0 = (cx - tor_rx).floor().max(0.0) as usize;
        let x1 = ((cx + tor_rx).ceil() as usize).min(p.w.saturating_sub(1));
        for y in y0..=y1 {
            let dy = (y as f64 + 0.5 - tcy) / tor_ry.max(0.45);
            for x in x0..=x1 {
                let dx = (x as f64 + 0.5 - cx) / tor_rx.max(0.6);
                let r2 = dx * dx + dy * dy;
                if r2 <= 1.0 {
                    let c = if dy < -0.25 && dx < 0.35 {
                        mix(pal.toroid_hi, pal.arc_core, flash_k * 0.55)
                    } else if dy > 0.32 {
                        mix(pal.toroid_shade, pal.arc_halo, flash_k * 0.30)
                    } else {
                        mix(pal.toroid, pal.arc_mid, flash_k * 0.32)
                    };
                    p.set(x as f64, y as f64, c, true);
                }
            }
        }
    }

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
    ) {
        let th = tube_h.max(1.2);
        let top = (base_y - th).max(0.0);
        // Brass socket & glass dome outline
        p.set(cx, (base_y - 0.3).max(0.0), pal.brass, true);
        if th >= 2.2 {
            dot_line(
                p,
                cx - 0.8,
                (base_y - 0.5) * 2.0,
                cx - 0.8,
                top * 2.0 + 0.8,
                pal.glass,
            );
            dot_line(
                p,
                cx + 0.8,
                (base_y - 0.5) * 2.0,
                cx + 0.8,
                top * 2.0 + 0.8,
                pal.glass,
            );
            p.dot(cx, top * 2.0 + 0.2, pal.glass);
        }
        let fil_y = (base_y - th * 0.56).max(0.2);
        let fil_col = match tint {
            Some(tc) => mix(pal.filament_dim, tc, clamp01(glow_k)),
            None => mix(pal.filament_dim, pal.filament_hot, clamp01(glow_k)),
        };
        if lamp_on {
            p.lamp(cx, fil_y, fil_col);
        } else {
            p.set(cx, fil_y, fil_col, true);
        }
        if glow_k > 0.35 {
            add_px(p, cx, fil_y, fil_col, (glow_k - 0.3) * 0.45);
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
            (h * 0.09).clamp(2.5, 8.0)
        } else {
            (h * 0.18).clamp(1.0, 3.2)
        };
        let base_y = (h - base_h).max(2.0);
        let base_py = (base_y.floor() as usize).min(p.h);

        // Art-Deco fluted wall background
        let rib_step = if w >= 48.0 { 10 } else { 6 };
        let wall_den = base_py.max(1) as f64;
        for y in 0..base_py {
            let fy = y as f64 / wall_den;
            let row = mix(pal.wall_top, pal.wall_bot, fy);
            for x in 0..p.w {
                let c = if h >= 10.0 && x % rib_step == 0 {
                    mix(row, pal.wall_rib, 0.55)
                } else {
                    row
                };
                p.set(x as f64, y as f64, c, false);
            }
        }

        // Cherenkov radiation blue aura on Blue tint
        if self.k_blue > 0.10 {
            soft_orb(
                p,
                w * 0.5,
                base_y * 0.52,
                (w * 0.38).max(4.0),
                0x1f92ff,
                self.k_blue * (0.28 + self.charge * 0.25),
                true,
            );
        }

        // Dark mahogany Art-Deco console base with brass trim line
        if base_py < p.h {
            p.rect(0.0, base_py as f64, w, 1.0, pal.mahogany_hi, true);
            if base_py + 1 < p.h {
                p.rect(
                    0.0,
                    (base_py + 1) as f64,
                    w,
                    (p.h - base_py - 1) as f64,
                    pal.mahogany,
                    true,
                );
            }
            if w >= 24.0 {
                dot_line(
                    p,
                    2.0,
                    (base_py as f64 + 0.5) * 2.0,
                    w - 2.0,
                    (base_py as f64 + 0.5) * 2.0,
                    pal.brass,
                );
            }
        }

        let breath = 0.52 + 0.48 * (self.hum_t * 0.65 + self.seed).sin();
        let fil_glow = if at_rest {
            0.22 + breath * 0.25
        } else {
            0.60 + self.charge * 0.40
        };
        let flash_k = clamp01(self.flash + self.charge * 0.28);

        let twin = !d.tall && w >= 46.0;
        let mut tor_pts: [(f64, f64); 2] = [(w * 0.5, base_y * 0.35); 2];
        let n_coils = if twin { 2 } else { 1 };

        if twin {
            // Wide band: TWIN OPPOSING COILS slinging long horizontal plasma bridges!
            let lx = w * 0.24;
            let rx = w * 0.76;
            let top_y = (base_y * 0.24).max(1.0);
            let coil_w = (w * 0.06).clamp(2.4, 5.2);
            let tor_rx = (coil_w * 1.35).clamp(2.6, 6.8);
            let tor_ry = (tor_rx * 0.42).clamp(0.9, 2.4);
            let tcy = (top_y + tor_ry * 0.55).max(1.0);
            tor_pts = [(lx, tcy), (rx, tcy)];

            // Soft fuzzy St. Elmo's corona around both toroids
            if self.charge > 0.04 {
                let cr = tor_rx * (1.8 + self.charge * 1.5 + self.flash * 0.8);
                let ca = clamp01(self.charge * (0.42 + d.night * 0.30));
                soft_orb(p, lx, tcy, cr, pal.arc_halo, ca, true);
                soft_orb(p, rx, tcy, cr, pal.arc_halo, ca, true);
            }

            self.draw_coil(p, &pal, lx, base_y, top_y, coil_w, tor_rx, tor_ry, flash_k);
            self.draw_coil(p, &pal, rx, base_y, top_y, coil_w, tor_rx, tor_ry, flash_k);

            // Outer flanking vacuum tubes with warm glowing tungsten filaments (exempt lamps!)
            let th = (base_y * 0.36).clamp(1.6, 4.4);
            self.draw_vacuum_tube(
                p,
                &pal,
                (lx - tor_rx - 4.0).max(2.0),
                base_y,
                th,
                None,
                fil_glow,
                true,
            );
            self.draw_vacuum_tube(
                p,
                &pal,
                (rx + tor_rx + 4.0).min(w - 2.0),
                base_y,
                th,
                None,
                fil_glow,
                true,
            );

            // Grounded brass collector knobs at outer corners
            let knob_y = (base_y * 0.42).max(1.5);
            p.set(1.5, knob_y, pal.brass, true);
            p.set(w - 2.5, knob_y, pal.brass, true);
            dot_line(p, 1.5, base_y * 2.0, 1.5, knob_y * 2.0, pal.toroid_shade);
            dot_line(
                p,
                w - 2.5,
                base_y * 2.0,
                w - 2.5,
                knob_y * 2.0,
                pal.toroid_shade,
            );

            // Active arcs: horizontal plasma bridge + side discharge + upward forks
            for a in &self.arcs {
                let k = clamp01(a.life / a.max_life.max(0.1));
                let jit = 2.0 + work * 3.8;
                match a.kind {
                    0 => {
                        let y_off = a.spread * tor_ry * 1.4;
                        self.draw_jagged_bolt(
                            p,
                            &pal,
                            lx + tor_rx * 0.8,
                            (tcy + y_off) * 2.0,
                            rx - tor_rx * 0.8,
                            (tcy - y_off * 0.6) * 2.0,
                            a.seed,
                            jit,
                            k,
                            a.branch,
                        );
                    }
                    1 => {
                        self.draw_jagged_bolt(
                            p,
                            &pal,
                            lx - tor_rx * 0.8,
                            tcy * 2.0,
                            1.5,
                            (knob_y + a.spread * 1.5).clamp(0.5, base_y) * 2.0,
                            a.seed,
                            jit * 0.75,
                            k,
                            a.branch,
                        );
                    }
                    2 => {
                        self.draw_jagged_bolt(
                            p,
                            &pal,
                            rx + tor_rx * 0.8,
                            tcy * 2.0,
                            w - 2.5,
                            (knob_y + a.spread * 1.5).clamp(0.5, base_y) * 2.0,
                            a.seed,
                            jit * 0.75,
                            k,
                            a.branch,
                        );
                    }
                    _ => {
                        let cx = if a.spread < 0.0 { lx } else { rx };
                        let ex = (cx + a.spread * w * 0.22).clamp(1.0, w - 1.0);
                        self.draw_jagged_bolt(
                            p,
                            &pal,
                            cx,
                            (tcy - tor_ry * 0.7) * 2.0,
                            ex,
                            0.6,
                            a.seed,
                            jit * 0.6,
                            k,
                            false,
                        );
                    }
                }
            }
        } else {
            // Compact band OR soaring tall Wardenclyffe spire!
            let cx = w * 0.5;
            let top_y = if d.tall {
                (h * 0.24).max(3.0)
            } else {
                (base_y * 0.20).max(0.8)
            };
            let coil_w = if d.tall {
                (w * 0.22).clamp(3.0, 9.0)
            } else {
                (w * 0.14).clamp(2.0, 5.2)
            };
            let tor_rx = if d.tall {
                (w * 0.30).clamp(4.0, 13.0)
            } else {
                (coil_w * 1.38).clamp(2.5, 6.2)
            };
            let tor_ry = (tor_rx * 0.45).clamp(0.9, if d.tall { 5.2 } else { 2.0 });
            let tcy = (top_y + tor_ry * 0.6).max(1.0);
            tor_pts[0] = (cx, tcy);

            if self.charge > 0.04 {
                let cr = tor_rx * (1.7 + self.charge * 1.6 + self.flash * 0.7);
                let ca = clamp01(self.charge * (0.44 + d.night * 0.32));
                soft_orb(p, cx, tcy, cr, pal.arc_halo, ca, true);
            }

            // Extra Art-Deco concentric copper rings along Wardenclyffe spire in tall layout
            self.draw_coil(p, &pal, cx, base_y, top_y, coil_w, tor_rx, tor_ry, flash_k);
            if d.tall {
                for r_idx in 1..=3 {
                    let ry = lerp(top_y + tor_ry * 2.2, base_y - 3.0, r_idx as f64 / 4.0);
                    let rhw = coil_w * (0.58 + r_idx as f64 * 0.10);
                    p.rect(cx - rhw, ry, rhw * 2.0, 1.0, pal.brass, true);
                }
            }

            // Grounded side brass terminal spheres & flanking glass vacuum tubes
            let rod_l = (w * 0.10).max(1.2);
            let rod_r = (w * 0.90).min(w - 1.8);
            let rod_y = if d.tall {
                tcy + tor_ry * 1.8
            } else {
                (base_y * 0.48).max(1.5)
            };
            dot_line(p, rod_l, base_y * 2.0, rod_l, rod_y * 2.0, pal.toroid_shade);
            dot_line(p, rod_r, base_y * 2.0, rod_r, rod_y * 2.0, pal.toroid_shade);
            p.set(rod_l, rod_y, pal.brass, true);
            p.set(rod_r, rod_y, pal.brass, true);

            let th = (base_y * (if d.tall { 0.12 } else { 0.38 })).clamp(1.4, 5.2);
            let tl = lerp(rod_l, cx - coil_w * 0.6, 0.45);
            let tr = lerp(rod_r, cx + coil_w * 0.6, 0.45);
            self.draw_vacuum_tube(p, &pal, tl, base_y, th, None, fil_glow, true);
            self.draw_vacuum_tube(p, &pal, tr, base_y, th, None, fil_glow, true);

            // Active arcs firing to side rods and corners!
            for a in &self.arcs {
                let k = clamp01(a.life / a.max_life.max(0.1));
                let jit = 1.6 + work * 3.4;
                let (ex, ey, sx) = match a.kind {
                    0 | 1 => (
                        rod_l,
                        (rod_y + a.spread * (if d.tall { 10.0 } else { 2.0 }))
                            .clamp(0.8, base_y - 0.5),
                        cx - tor_rx * 0.85,
                    ),
                    2 => (
                        rod_r,
                        (rod_y + a.spread * (if d.tall { 10.0 } else { 2.0 }))
                            .clamp(0.8, base_y - 0.5),
                        cx + tor_rx * 0.85,
                    ),
                    _ => (
                        (cx + a.spread * w * 0.45).clamp(1.0, w - 1.0),
                        if d.tall { 1.5 } else { 0.4 },
                        cx + a.spread * tor_rx * 0.4,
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
                    jit,
                    k,
                    a.branch,
                );
            }
        }

        // Level 10 pulsing radial electromagnetic halo rings!
        if !at_rest && work > 0.80 && self.k_smoke < 0.5 {
            let intensity = (work - 0.80) / 0.20;
            let ring_r = lerp(2.2, (w * 0.28).clamp(4.0, 22.0), self.ring_prog);
            let fade = (1.0 - self.ring_prog) * intensity;
            let rc = mix(pal.wall_top, pal.arc_halo, clamp01(fade * 0.85));
            for ci in 0..n_coils {
                let (tcx, tcy) = tor_pts[ci];
                dot_ring(p, tcx, tcy * 2.0, ring_r, rc);
            }
        }

        // Companions: mini Nixie/vacuum tubes arrayed along the mahogany console base
        // catching thin sympathy sparks from the main toroid while working!
        if w >= 22.0 {
            let span_x0 = if twin { w * 0.34 } else { w * 0.20 };
            let span_x1 = if twin { w * 0.66 } else { w * 0.80 };
            let step = (span_x1 - span_x0).max(4.0) / 4.0;
            let mini_h = (if d.tall { 3.5_f64 } else { 2.0_f64 })
                .min(base_y - 1.0)
                .max(1.2);
            for m in &self.crew.mates {
                let mx = span_x0 + (m.slot as f64 + 0.5) * step;
                let mc = companion_color(m.slot, m.seed);
                let mg = if resting(Some(m)) {
                    0.25
                } else {
                    0.65 + 0.35 * (self.hum_t * 2.1 + m.seed * TAU).sin().abs()
                } * m.here;
                let is_wait = m.waiting && beckon(m, d.t);
                self.draw_vacuum_tube(
                    p,
                    &pal,
                    mx,
                    base_y,
                    mini_h * m.here.max(0.3),
                    Some(if is_wait { 0xffd25a } else { mc }),
                    if is_wait { 1.0 } else { mg },
                    is_wait || (m.busy > 0.5 && !m.leaving),
                );
                // Thin sympathy spark from nearest toroid when subagent actively works
                if m.busy > 0.55 && !m.leaving && !at_rest && (d.t as usize + m.slot * 5) % 9 < 3 {
                    let (tcx, tcy) = if twin && m.slot >= 2 {
                        tor_pts[1]
                    } else {
                        tor_pts[0]
                    };
                    let midx =
                        (tcx + mx) * 0.5 + (hash1(d.t.floor() + m.slot as f64 * 17.0) - 0.5) * 2.4;
                    let midy = tcy + base_y - mini_h;
                    dot_line(p, tcx, tcy * 2.0, midx, midy, mc);
                    dot_line(p, midx, midy, mx, (base_y - mini_h) * 2.0, mc);
                }
                if finished(Some(m)) {
                    dot_ring(
                        p,
                        mx,
                        (base_y - mini_h * 0.5) * 2.0,
                        (1.0 - m.here) * 3.0 + 0.8,
                        mc,
                    );
                }
                if failed(Some(m)) {
                    p.dot(mx, (base_y - mini_h - 1.0).max(0.0) * 2.0, pal.smoke_col);
                    p.dot(mx + 0.8, (base_y - mini_h - 0.5).max(0.0) * 2.0, 0xff7828);
                }
            }
        }

        // Blown capacitor grey ozone smoke & dull orange sputter pop (Smoke tint)
        for oz in &self.ozone {
            let ox = oz.x * w;
            let oy = (base_y - oz.y * base_y * 0.88) * 2.0;
            let oc = if oz.ember { 0xff7b28 } else { pal.smoke_col };
            p.dot(ox, oy, mix(pal.wall_top, oc, clamp01(oz.life * 1.5)));
            if !oz.ember && oz.life > 0.45 {
                blend_px(p, ox, oy * 0.5, pal.smoke_col, oz.life * 0.22, false);
            }
        }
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

        self.hum_t += if at_rest { 0.05 } else { 0.14 + work * 0.30 };
        let goal_charge = if at_rest {
            0.0
        } else {
            (0.24 + work * 0.76) * (1.0 - self.k_smoke * 0.55)
        };
        self.charge = approach(self.charge, goal_charge, 0.09);
        self.flash = (self.flash - 0.14).max(0.0);

        if !at_rest && work > 0.80 {
            self.ring_prog = (self.ring_prog + 0.045 + (work - 0.80) * 0.12) % 1.0;
        } else {
            self.ring_prog = 0.0;
        }

        // Update & spawn high-voltage plasma arcs (zero arcs at idle!)
        for a in &mut self.arcs {
            a.life -= 1.0;
            // Crackling jitter re-seed every 2 frames
            if (d.t as usize) % 2 == 0 {
                a.seed += 7.3;
            }
        }
        self.arcs.retain(|a| a.life > 0.0);

        if !at_rest {
            let max_arcs = if work > 0.85 {
                6
            } else if work > 0.58 {
                4
            } else {
                2
            };
            let spawn_p = (0.09 + work * 0.62) * (1.0 - self.k_smoke * 0.65);
            if self.arcs.len() < max_arcs && self.rng.f() < spawn_p {
                let roll = self.rng.f();
                let kind = if roll < 0.38 {
                    0
                } else if roll < 0.64 {
                    1
                } else if roll < 0.90 {
                    2
                } else {
                    3
                };
                let dur = 3.0 + work * 4.0 + self.rng.f() * 3.0;
                self.arcs.push(ArcBolt {
                    kind,
                    spread: self.rng.f() * 2.0 - 1.0,
                    seed: self.rng.f() * 999.0,
                    life: dur,
                    max_life: dur,
                    branch: work > 0.52 && self.rng.f() < 0.65,
                });
                self.flash = (self.flash + 0.45 + work * 0.35).min(1.0);
            }
            // At level 10, fire symmetrical twin blasts for peak spectacle!
            if work > 0.86 && self.arcs.len() < 5 && self.rng.f() < 0.25 && self.k_smoke < 0.4 {
                let s = self.rng.f() * 999.0;
                self.arcs.push(ArcBolt {
                    kind: 1,
                    spread: -0.35,
                    seed: s,
                    life: 4.0,
                    max_life: 4.0,
                    branch: true,
                });
                self.arcs.push(ArcBolt {
                    kind: 2,
                    spread: 0.35,
                    seed: s + 111.0,
                    life: 4.0,
                    max_life: 4.0,
                    branch: true,
                });
                self.flash = 1.0;
            }
        } else {
            self.arcs.clear();
        }

        // Blown-capacitor ozone smoke & sputter sparks under Smoke tint
        if self.k_smoke > 0.20 && self.rng.f() < 0.55 * self.k_smoke && self.ozone.len() < 30 {
            let ember = self.rng.f() < 0.22;
            self.ozone.push(OzonePuff {
                x: 0.35 + self.rng.f() * 0.30,
                y: 0.0,
                vx: (self.rng.f() - 0.5) * 0.012,
                vy: if ember {
                    0.032 + self.rng.f() * 0.02
                } else {
                    0.014 + self.rng.f() * 0.016
                },
                life: if ember {
                    0.35
                } else {
                    0.78 + self.rng.f() * 0.30
                },
                ember,
            });
        }
        for oz in &mut self.ozone {
            oz.x += oz.vx;
            oz.y += oz.vy;
            oz.life -= 0.025;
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
