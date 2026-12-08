//! Clockwork: an open-heart skeleton Swiss tourbillon watch movement and
//! regulator pendulum. Motionless brass plates with a gentle bevel glint at idle;
//! crisp discrete-smoothed escapement tick-tock, counter-rotating spoked gears,
//! breathing braille hairspring, golden chime arcs at peak; Super-LumiNova dark
//! mode at night; standing grandfather regulator clock when tall.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use crate::flow::cells::Cells;
use crate::flow::crew::{beckon, failed, finished, resting, Crew};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, mix, noise1, smoothstep};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, blend_px, companion_color, custom_def, dot_line, dot_ring,
    ease_tint, hero_tint, lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("clockwork", 78.0, |seed| Box::new(Clockwork::new(seed)));

#[derive(Debug)]
struct Clockwork {
    ps: PixelScene,
    seed: f64,
    crew: Crew,
    /// Discrete escapement tick accumulator (each integer = one anchor click).
    tick_acc: f64,
    /// Slow beveled-metal sheen & ambient clock (stays alive gently at idle).
    glint_t: f64,
    /// Smoothed pendulum swing amplitude (0 at idle, wider as work climbs).
    pend_amp: f64,
    /// Expanding chime wave phase at peak intensity.
    chime_t: f64,
    k_smoke: f64,
    k_blue: f64,
}

struct Pal {
    bg_outer: u32,
    plate: u32,
    plate_hi: u32,
    case_wood: u32,
    brass: u32,
    brass_hi: u32,
    brass_dark: u32,
    steel: u32,
    steel_dark: u32,
    bridge: u32,
    hand_sec: u32,
    jewel: u32,
    lume: u32,
    lume_hi: u32,
    chime: u32,
    oil_mist: u32,
}

impl Clockwork {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            crew: Crew::new(4, 28.0, 32.0),
            tick_acc: seed * 3.0,
            glint_t: seed * 1.3,
            pend_amp: 0.0,
            chime_t: 0.0,
            k_smoke: 0.0,
            k_blue: 0.0,
        }
    }

    fn palette(&self, d: &PixelDials) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let plate_hue = hue.map(|h| shift_hue(h, 28.0));
        let lume_hue = hue.map(|h| shift_hue(h, -24.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;

        // Day brushed brass skeleton movement -> Night deep obsidian Super-LumiNova!
        let bg_outer = mix(
            wash_tint(0x1f1913, plate_hue, 0.62, 0.07),
            0x05070d,
            n * 0.88,
        );
        let plate = mix(
            wash_tint(0x362c20, plate_hue, 0.68, 0.09),
            wash_tint(0x0c101a, plate_hue, 0.56, 0.06),
            n,
        );
        let plate_hi = mix(
            wash_tint(0x544532, plate_hue, 0.66, 0.10),
            wash_tint(0x182032, plate_hue, 0.56, 0.07),
            n,
        );
        let case_wood = mix(
            wash_tint(0x4a2f1d, plate_hue, 0.55, 0.08),
            0x0d0f18,
            n * 0.84,
        );

        let brass = mix(wash_tint(0xd6a642, hue, 0.56, 0.13), 0x1c212c, n * 0.82);
        let brass_hi = mix(wash_tint(0xf7dc8c, hue, 0.45, 0.10), 0x364156, n * 0.78);
        let brass_dark = mix(
            wash_tint(0x7c5c1d, plate_hue, 0.54, 0.09),
            0x10141d,
            n * 0.85,
        );

        // Thermally blued steel under Blue context tint
        let steel_base = if b > 0.08 {
            mix(0xb6c0cc, 0x4890ff, b * 0.85)
        } else {
            0xb6c0cc
        };
        let steel = mix(steel_base, 0x202938, n * 0.78);
        let steel_dark = mix(0x616b78, 0x121824, n * 0.82);

        // Hero anodized balance bridge, second hand, ruby bearing & Super-LumiNova pigment
        let bridge_base = hero_tint(0xc48b2c, hue, 0.19);
        let bridge = mix(bridge_base, 0x161f30, n * 0.74);
        let hand_sec = if b > 0.2 {
            mix(0xe83b5c, 0x5cb6ff, b)
        } else {
            hero_tint(0xe83b5c, hue, 0.21)
        };
        let jewel = if b > 0.2 {
            mix(0xff2e63, 0x5ce1ff, b)
        } else {
            hero_tint(0xff2e63, hue, 0.21)
        };
        let lume = if b > 0.2 {
            mix(0x46ffbe, 0x52c8ff, b)
        } else {
            hero_tint(0x46ffbe, lume_hue, 0.21)
        };
        let lume_hi = mix(lume, 0xffffff, 0.45);

        let at = |c: u32, sa: f64, ba: f64| apply_tints(c, s, b, 0x504c42, sa, ba);
        Pal {
            bg_outer: at(bg_outer, 0.72, 0.76),
            plate: at(plate, 0.76, 0.80),
            plate_hi: at(plate_hi, 0.74, 0.78),
            case_wood: at(case_wood, 0.72, 0.76),
            brass: at(brass, 0.74, 0.68),
            brass_hi: at(brass_hi, 0.72, 0.62),
            brass_dark: at(brass_dark, 0.76, 0.72),
            steel: at(steel, 0.72, 0.35),
            steel_dark: at(steel_dark, 0.74, 0.55),
            bridge: at(bridge, 0.68, 0.64),
            hand_sec: at(hand_sec, 0.52, 0.35),
            jewel: at(jewel, 0.45, 0.30),
            lume: at(lume, 0.55, 0.30),
            lume_hi: at(lume_hi, 0.52, 0.28),
            chime: at(mix(0xffe594, lume_hi, n), 0.62, 0.45),
            oil_mist: mix(0x5e5c55, 0x262a33, n * 0.6),
        }
    }

    /// Mechanical escapement angle: crisp discrete tick with tiny spring bounce.
    fn tick_angle(&self) -> f64 {
        let whole = self.tick_acc.floor();
        let frac = self.tick_acc - whole;
        let snap = smoothstep(0.0, 0.34, frac);
        let bounce =
            (frac * PI * 3.0).sin() * (-frac * 7.5).exp() * 0.08 * (1.0 - self.k_smoke * 0.5);
        (whole + (snap + bounce).clamp(0.0, 1.08)) * (TAU / 24.0)
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_gear(
        &self,
        p: &mut Painter,
        cx: f64,
        cy: f64,
        r: f64,
        teeth: usize,
        angle: f64,
        rim_col: u32,
        hi_col: u32,
        dark_col: u32,
        jewel_col: u32,
        spokes: usize,
        lamp_hub: bool,
    ) {
        if r < 1.3 {
            return;
        }
        let ry = (r * 0.5).max(0.75);
        let x0 = (cx - r - 0.5).floor().max(0.0) as usize;
        let x1 = ((cx + r + 0.5).ceil() as usize).min(p.w);
        let y0 = (cy - ry - 0.5).floor().max(0.0) as usize;
        let y1 = ((cy + ry + 0.5).ceil() as usize).min(p.h);
        let inner = if r >= 4.0 { 0.66 } else { 0.52 };
        let glint_ang = self.glint_t * 0.42;
        let gx = glint_ang.cos();
        let gy = glint_ang.sin();

        // Solid chamfered brass/steel wheel rim on quadrant pixels
        for y in y0..y1 {
            let dy = (y as f64 - cy) / ry;
            for x in x0..x1 {
                let dx = (x as f64 - cx) / r;
                let d2 = dx * dx + dy * dy;
                if d2 <= 1.0 && d2 >= inner * inner {
                    let sheen = dx * gx + dy * gy;
                    let col = if sheen > 0.42 {
                        hi_col
                    } else if sheen < -0.42 {
                        dark_col
                    } else {
                        rim_col
                    };
                    p.set(x as f64, y as f64, col, false);
                }
            }
        }

        // Square-dot braille gear teeth & rotating radial spokes
        let dcy = cy * 2.0;
        let tooth_r = r + 0.7;
        for i in 0..teeth {
            let a = angle + (i as f64 / teeth.max(1) as f64) * TAU;
            let tx = cx + a.cos() * tooth_r;
            let ty = dcy + a.sin() * tooth_r;
            p.dot(tx, ty, if i % 2 == 0 { hi_col } else { rim_col });
        }
        if r >= 2.8 {
            for s in 0..spokes {
                let a = angle + (s as f64 / spokes.max(1) as f64) * TAU;
                dot_line(
                    p,
                    cx + a.cos() * 0.8,
                    dcy + a.sin() * 0.8,
                    cx + a.cos() * (r * inner * 0.96),
                    dcy + a.sin() * (r * inner * 0.96),
                    rim_col,
                );
            }
        }

        // Ruby/accent jewel bearing at the center pivot
        if lamp_hub {
            p.lamp(cx.round(), cy.round(), jewel_col);
        } else {
            p.set(cx.round(), cy.round(), jewel_col, true);
        }
    }

    fn draw_hairspring(
        &self,
        p: &mut Painter,
        pal: &Pal,
        cx: f64,
        cy: f64,
        max_r: f64,
        work: f64,
        night: f64,
    ) {
        if max_r < 2.0 {
            return;
        }
        // Concentric Archimedean spiral that breathes radially with the balance wheel
        let breath = if self.ps.dials.at_rest() {
            1.0
        } else {
            1.0 + (self.tick_acc * PI).sin() * (0.08 + work * 0.16)
        };
        let turns = if max_r >= 5.5 { 2.6 } else { 1.8 };
        let steps = (max_r * 10.0).ceil().max(16.0) as usize;
        let col = mix(pal.steel, pal.lume, night * 0.88);
        let dcy = cy * 2.0;
        for i in 2..=steps {
            let f = i as f64 / steps as f64;
            let a = f * turns * TAU + (breath - 1.0) * 3.0;
            let r = f * max_r * lerp(0.86, 1.08, (breath - 0.8) / 0.4);
            let c = if f > 0.82 && night > 0.3 {
                pal.lume_hi
            } else {
                col
            };
            p.dot(cx + a.cos() * r, dcy + a.sin() * r, c);
        }
    }

    fn draw_pendulum(
        &self,
        p: &mut Painter,
        pal: &Pal,
        px: f64,
        py: f64,
        len_dot: f64,
        bob_r: f64,
        night: f64,
    ) {
        if len_dot < 2.5 {
            return;
        }
        let swing = (self.tick_acc * PI).sin() * self.pend_amp;
        let end_x = px + swing.sin() * len_dot;
        let end_dy = py * 2.0 + swing.cos() * len_dot;
        let end_y = end_dy * 0.5;

        // Crisp braille pendulum rod
        dot_line(
            p,
            px,
            py * 2.0,
            end_x,
            end_dy,
            mix(pal.brass_hi, pal.steel, night * 0.5),
        );

        // Lenticular brushed brass pendulum bob with gentle bevel glint
        let r = bob_r.max(1.2);
        let ry = (r * 0.52).max(0.75);
        let x0 = (end_x - r).floor().max(0.0) as usize;
        let x1 = ((end_x + r).ceil() as usize).min(p.w);
        let y0 = (end_y - ry).floor().max(0.0) as usize;
        let y1 = ((end_y + ry).ceil() as usize).min(p.h);
        let sheen_x = (self.glint_t * 0.55).sin() * 0.6;
        for y in y0..y1 {
            let dy = (y as f64 - end_y) / ry;
            for x in x0..x1 {
                let dx = (x as f64 - end_x) / r;
                if dx * dx + dy * dy <= 1.0 {
                    let c = if (dx - sheen_x).abs() < 0.35 && dy < 0.25 {
                        pal.brass_hi
                    } else if dy > 0.35 {
                        pal.brass_dark
                    } else {
                        pal.brass
                    };
                    p.set(x as f64, y as f64, c, true);
                }
            }
        }
        // Center jewel / Super-LumiNova bob pip
        if night > 0.3 {
            soft_orb(p, end_x, end_y, r + 2.0, pal.lume, night * 0.35, true);
            p.lamp(end_x.round(), end_y.round(), pal.lume_hi);
        } else {
            p.lamp(end_x.round(), end_y.round(), pal.jewel);
        }
    }

    fn draw_complications(
        &self,
        p: &mut Painter,
        pal: &Pal,
        d: &PixelDials,
        spots: &[(f64, f64, f64)],
    ) {
        for m in &self.crew.mates {
            if m.slot >= spots.len() {
                continue;
            }
            let (sx, sy, sr) = spots[m.slot];
            if sx < 1.0 || sx >= p.w as f64 - 1.0 || sy < 1.0 || sy >= p.h as f64 - 1.0 {
                continue;
            }
            let cc = companion_color(m.slot, m.seed);
            let rest = resting(Some(m)) || self.ps.dials.at_rest();
            let ring_r = (sr * m.here).max(1.2);
            // Subtle recessed dial well
            let rim_c = mix(pal.brass_dark, cc, 0.35 + d.night * 0.45);
            dot_ring(p, sx, sy * 2.0, ring_r, rim_c);

            // Sweeping complication sub-hand (parked at 12 o'clock when idle)
            let ang = if failed(Some(m)) {
                -FRAC_PI_2 + 0.85
            } else if finished(Some(m)) || rest {
                -FRAC_PI_2
            } else {
                -FRAC_PI_2 + d.t * (0.09 + m.slot as f64 * 0.025) * m.busy + m.seed * TAU
            };
            dot_line(
                p,
                sx,
                sy * 2.0,
                sx + ang.cos() * (ring_r * 0.88),
                sy * 2.0 + ang.sin() * (ring_r * 0.88),
                mix(cc, 0xffffff, if d.night > 0.3 { 0.4 } else { 0.18 }),
            );
            if m.waiting && beckon(m, d.t) {
                p.lamp(sx.round(), sy.round(), 0xffd84d);
                dot_ring(p, sx, sy * 2.0, ring_r + 1.1, 0xffd84d);
            } else {
                p.lamp(sx.round(), sy.round(), cc);
            }
            if finished(Some(m)) {
                p.dot(sx, sy * 2.0 - ring_r - 1.0, pal.chime);
            }
            if failed(Some(m)) {
                p.dot(sx + 1.0, sy * 2.0 - ring_r, pal.oil_mist);
            }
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
        let theta = self.tick_angle();
        let compact = d.rows <= 5 || d.columns <= 16;
        let wide = !d.tall && p.w >= 48;

        // 1. Satin brushed movement backdrop + diagonal bevel sheen
        let dial_cx = w * 0.5;
        let dial_cy = if d.tall {
            h * 0.28
        } else if compact {
            h * 0.44
        } else {
            h * 0.45
        };
        let case_rx = if d.tall {
            (w * 0.44).max(4.0)
        } else if wide {
            w * 0.47
        } else {
            (w * 0.44).max(4.0)
        };
        let case_ry = if d.tall {
            (case_rx * 0.5).min(h * 0.24).max(2.5)
        } else {
            (h * 0.46).max(2.2)
        };
        let sweep = ((self.glint_t * 0.22).rem_euclid(2.6)) - 1.3;

        for y in 0..p.h {
            let fy = y as f64;
            for x in 0..p.w {
                let fx = x as f64;
                if d.tall && fy > dial_cy + case_ry * 0.85 {
                    // Standing grandfather regulator wooden pendulum case below dial
                    let in_box = (fx - dial_cx).abs() < case_rx * 0.72 && fy < h - 1.0;
                    let is_frame = (fx - dial_cx).abs() < case_rx * 0.88;
                    let c = if in_box {
                        if (x + y) % 6 == 0 {
                            pal.plate
                        } else {
                            pal.bg_outer
                        }
                    } else if is_frame {
                        if (fx - dial_cx).abs() > case_rx * 0.78 {
                            pal.brass_dark
                        } else {
                            pal.case_wood
                        }
                    } else {
                        pal.bg_outer
                    };
                    p.set(fx, fy, c, false);
                } else {
                    let dx = (fx - dial_cx) / case_rx;
                    let dy = (fy - dial_cy) / case_ry;
                    let rad = (dx * dx + dy * dy).sqrt();
                    let col = if rad > 1.05 {
                        pal.bg_outer
                    } else if rad > 0.94 {
                        // Chamfered brass watch bezel ring with moving specular glint
                        let g = 1.0 - ((dx * 0.7 + dy * 0.7 - sweep).abs() * 3.0).min(1.0);
                        mix(pal.brass, pal.brass_hi, g * 0.85)
                    } else {
                        // Brushed Geneva-stripe watch plate
                        let stripe = if (x / 3) % 2 == 0 {
                            pal.plate_hi
                        } else {
                            pal.plate
                        };
                        let g = (1.0 - ((dx * 0.65 - dy * 0.65 - sweep).abs() * 4.2)).max(0.0);
                        mix(stripe, pal.brass_hi, g * lerp(0.18, 0.08, d.night))
                    };
                    p.set(fx, fy, col, false);
                }
            }
        }

        // Tall grandfather clock twin brass counterweights hanging on thin braille chains
        if d.tall && p.h >= 24 {
            let w_top = (dial_cy + case_ry * 0.85) * 2.0;
            let drop_a = (self.tick_acc * 0.015).fract() * (h * 0.35);
            let drop_b = (1.0 - (self.tick_acc * 0.015).fract()) * (h * 0.35);
            for &(side, drop) in &[(-0.48, drop_a), (0.48, drop_b)] {
                let wx = dial_cx + side * case_rx;
                let wy = dial_cy + case_ry + 4.0 + drop;
                if wy < h - 3.0 {
                    dot_line(p, wx, w_top, wx, wy * 2.0, pal.brass_dark);
                    p.rect(wx - 0.8, wy, 2.0, 2.5, pal.brass, false);
                }
            }
        }

        // Horizontal anodized balance bridge beam across the main aperture
        if !compact {
            let br_l = (dial_cx - case_rx * 0.75).max(1.0);
            let br_w = (case_rx * 1.5).min(w - 2.0);
            p.rect(br_l, dial_cy - 0.4, br_w, 1.0, pal.bridge, false);
        }

        // 2. Super-LumiNova soft radial ambient aura in Night mode
        let main_r = if d.tall {
            (case_rx * 0.68).clamp(3.0, 12.0)
        } else if compact {
            (h * 0.62).min(w * 0.24).clamp(2.2, 5.0)
        } else {
            (case_ry * 1.48).min(case_rx * 0.56).clamp(3.5, 11.0)
        };
        if d.night > 0.2 {
            soft_orb(
                p,
                dial_cx,
                dial_cy,
                main_r * 1.25,
                pal.lume,
                d.night * 0.20,
                true,
            );
        }

        // 3. Meshing counter-rotating gear train (exact inverse tooth ratios!)
        let side_r = (main_r * 0.64).max(1.8);
        let side_dist = main_r + side_r + 0.6;
        let ratio_side = main_r / side_r;
        let side_teeth = ((side_r * 2.6).round() as usize).clamp(6, 16);
        let main_teeth = ((main_r * 2.6).round() as usize).clamp(8, 22);

        // Left & right meshing steel/brass wheels
        if dial_cx - side_dist > 1.0 && dial_cx + side_dist < w - 1.0 {
            let left_ang = -theta * ratio_side + PI / side_teeth as f64;
            let right_ang = -theta * ratio_side;
            self.draw_gear(
                p,
                dial_cx - side_dist,
                dial_cy,
                side_r,
                side_teeth,
                left_ang,
                pal.steel,
                pal.brass_hi,
                pal.steel_dark,
                pal.jewel,
                4,
                !compact,
            );
            self.draw_gear(
                p,
                dial_cx + side_dist,
                dial_cy,
                side_r,
                side_teeth,
                right_ang,
                pal.brass,
                pal.brass_hi,
                pal.brass_dark,
                pal.jewel,
                4,
                !compact,
            );
        }

        // Extra horizontal barrel & tourbillon wheels on wide band (`w >= 48`)
        if wide {
            let far_r = (side_r * 0.78).max(2.0);
            let far_dist = side_dist + side_r + far_r + 0.6;
            let far_teeth = ((far_r * 2.6).round() as usize).clamp(6, 14);
            let far_ang = theta * (main_r / far_r);
            if dial_cx - far_dist > 1.5 && dial_cx + far_dist < w - 1.5 {
                self.draw_gear(
                    p,
                    dial_cx - far_dist,
                    dial_cy,
                    far_r,
                    far_teeth,
                    far_ang,
                    pal.brass,
                    pal.brass_hi,
                    pal.brass_dark,
                    pal.jewel,
                    3,
                    true,
                );
                self.draw_gear(
                    p,
                    dial_cx + far_dist,
                    dial_cy,
                    far_r,
                    far_teeth,
                    far_ang + 0.3,
                    pal.steel,
                    pal.brass_hi,
                    pal.steel_dark,
                    pal.jewel,
                    3,
                    true,
                );
            }
        }

        // Tall grandfather clock vertical upper crown escape wheel
        if d.tall && dial_cy - main_r * 0.85 > 2.5 {
            let esc_r = (main_r * 0.45).max(1.8);
            self.draw_gear(
                p,
                dial_cx,
                (dial_cy - main_r * 0.5 - esc_r * 0.5 - 0.5).max(2.0),
                esc_r,
                8,
                -theta * (main_r / esc_r),
                pal.steel,
                pal.brass_hi,
                pal.steel_dark,
                pal.jewel,
                3,
                false,
            );
        }

        // Central hero tourbillon / main wheel
        self.draw_gear(
            p,
            dial_cx,
            dial_cy,
            main_r,
            main_teeth,
            theta,
            pal.brass,
            pal.brass_hi,
            pal.brass_dark,
            pal.jewel,
            5,
            true,
        );

        // 4. Breathing concentric braille hairspring spiral inside the main wheel
        self.draw_hairspring(p, &pal, dial_cx, dial_cy, main_r * 0.62, work, d.night);

        // 5. Rocking anchor escapement pallet fork at the top of the main wheel
        if !compact {
            let fork_y = (dial_cy - main_r * 0.52).max(1.0) * 2.0;
            let rock = if self.ps.dials.at_rest() {
                0.0
            } else {
                (self.tick_acc * PI).sin() * 0.42
            };
            let arm = (main_r * 0.42).clamp(2.0, 4.5);
            let fcol = mix(pal.brass_hi, pal.lume, d.night * 0.65);
            dot_line(
                p,
                dial_cx,
                fork_y - 1.5,
                dial_cx - arm,
                fork_y + rock * 2.2,
                fcol,
            );
            dot_line(
                p,
                dial_cx,
                fork_y - 1.5,
                dial_cx + arm,
                fork_y - rock * 2.2,
                fcol,
            );
        }

        // 6. Luminous Super-LumiNova hour indices around the main dial (razor sharp at night!)
        let idx_r = if d.tall {
            case_rx * 0.88
        } else {
            (main_r + 1.6).min(case_ry * 1.85)
        };
        if idx_r >= 2.8 {
            let count = if compact { 4 } else { 12 };
            for i in 0..count {
                let a = (i as f64 / count as f64) * TAU - FRAC_PI_2;
                let ix = dial_cx + a.cos() * idx_r;
                let iy_dot = dial_cy * 2.0 + a.sin() * idx_r;
                let cardinal = compact || i % 3 == 0;
                if d.night > 0.25 && cardinal {
                    p.lamp(ix.round(), (iy_dot * 0.5).round(), pal.lume_hi);
                } else if d.night > 0.25 {
                    p.dot(ix, iy_dot, pal.lume);
                } else if cardinal {
                    p.set(ix.round(), (iy_dot * 0.5).round(), pal.brass_hi, true);
                }
            }
        }

        // 7. Sweeping skeleton watch hands (minute + crisp ticking second hand)
        let dcy = dial_cy * 2.0;
        let min_ang = -FRAC_PI_2 + theta * 0.14;
        let sec_ang = -FRAC_PI_2 + theta * 1.0;
        let hand_col = if d.night > 0.3 {
            pal.lume_hi
        } else if self.k_blue > 0.2 {
            0x5cb6ff
        } else {
            pal.brass_hi
        };
        let sec_col = if d.night > 0.3 {
            pal.lume
        } else {
            pal.hand_sec
        };
        dot_line(
            p,
            dial_cx,
            dcy,
            dial_cx + min_ang.cos() * (main_r * 0.65),
            dcy + min_ang.sin() * (main_r * 0.65),
            hand_col,
        );
        dot_line(
            p,
            dial_cx - sec_ang.cos() * (main_r * 0.22),
            dcy - sec_ang.sin() * (main_r * 0.22),
            dial_cx + sec_ang.cos() * (main_r * 0.96),
            dcy + sec_ang.sin() * (main_r * 0.96),
            sec_col,
        );
        // Ruby pivot dot + warm halo at peak chronograph speed
        if work > 0.65 {
            soft_orb(
                p,
                dial_cx,
                dial_cy,
                2.8,
                pal.jewel,
                (work - 0.65) * 0.85,
                true,
            );
        }
        p.lamp(
            dial_cx.round(),
            dial_cy.round(),
            if d.night > 0.45 {
                pal.lume_hi
            } else {
                pal.jewel
            },
        );

        // 8. Regulator pendulum (long mahogany-case swing in tall; compact bottom drop in band)
        if d.tall {
            let piv_y = dial_cy + main_r * 0.48;
            let len_dot = ((h - piv_y - 4.0) * 2.0).max(6.0);
            self.draw_pendulum(
                p,
                &pal,
                dial_cx,
                piv_y,
                len_dot,
                (case_rx * 0.24).clamp(2.2, 4.5),
                d.night,
            );
        } else if h >= 7.0 {
            let piv_y = dial_cy + main_r * 0.22;
            let len_dot = ((h - piv_y - 1.2) * 2.0).clamp(2.5, 10.0);
            self.draw_pendulum(
                p,
                &pal,
                dial_cx,
                piv_y,
                len_dot,
                if compact { 1.1 } else { 1.8 },
                d.night,
            );
        }

        // 9. Delicate golden chime arcs pulsing off the gong wire at peak load (8..10)
        if work > 0.62 && self.k_smoke < 0.5 {
            let ck = smoothstep(0.62, 0.98, work);
            let gong_x = (dial_cx + main_r * 0.9).min(w - 2.0);
            let gong_dy = (dial_cy * 2.0 - main_r * 0.65).max(2.0);
            for ring_i in 0..2 {
                let r = 2.0
                    + (self.chime_t + ring_i as f64 * 0.5).fract()
                        * (main_r * 1.1).clamp(4.0, 12.0);
                let fade = 1.0 - (self.chime_t + ring_i as f64 * 0.5).fract();
                if fade > 0.12 {
                    let c = mix(pal.plate, pal.chime, fade * ck);
                    // Partial arc wave radiating outward-right
                    let steps = (r * 2.8).ceil().max(6.0) as usize;
                    for s in 0..=steps {
                        let a = lerp(-1.1, 0.7, s as f64 / steps as f64);
                        p.dot(gong_x + a.cos() * r, gong_dy + a.sin() * r, c);
                    }
                    add_px(p, gong_x, gong_dy * 0.5, pal.chime, ck * 0.25);
                }
            }
        }

        // 10. Companions (`Crew`): mini complication subdials arrayed around the plate
        let sub_r = if compact { 1.5 } else { 2.6 };
        let spots: [(f64, f64, f64); 4] = if d.tall {
            [
                (w * 0.22, h * 0.09, sub_r),
                (w * 0.78, h * 0.09, sub_r),
                (w * 0.22, h * 0.48, sub_r),
                (w * 0.78, h * 0.48, sub_r),
            ]
        } else {
            [
                (w * 0.14, h * 0.26, sub_r),
                (w * 0.86, h * 0.26, sub_r),
                (w * 0.14, h * 0.74, sub_r),
                (w * 0.86, h * 0.74, sub_r),
            ]
        };
        self.draw_complications(p, &pal, d, &spots);

        // 11. Tarnished grey oil mist haze under Smoke tint
        if self.k_smoke > 0.05 {
            for y in 0..p.h {
                for x in 0..p.w {
                    let m = noise1(
                        x as f64 * 0.20 + y as f64 * 0.35 + self.glint_t * 0.18,
                        self.seed + 41.0,
                    );
                    blend_px(
                        p,
                        x as f64,
                        y as f64,
                        pal.oil_mist,
                        self.k_smoke * (0.20 + 0.28 * m),
                        false,
                    );
                }
            }
        }
    }
}

impl Scene for Clockwork {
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

        // Slow metallic bevel glint stays gently alive even while parked at rest
        self.glint_t += if rest { 0.032 } else { 0.06 + work * 0.07 };

        let goal_amp = if rest { 0.0 } else { lerp(0.14, 0.48, work) };
        self.pend_amp = approach(self.pend_amp, goal_amp, 0.055);

        if !rest {
            // Hesitant sputtering/jammed escapement tick when tarnished under Smoke tint
            let stutter = if self.k_smoke > 0.35 && (d.t as usize / 7) % 3 == 0 {
                0.15
            } else {
                1.0 - self.k_smoke * 0.4
            };
            self.tick_acc += (0.048 + work * 0.21) * stutter;
            self.chime_t = (self.chime_t + 0.025 + work * 0.035).fract();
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
