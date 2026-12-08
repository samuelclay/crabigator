//! Vinyl: warm analog turntable playing the session's own color-pressed LP.
//! Rests motionless on a walnut plinth with the silver tonearm parked on its
//! side rest and a softly breathing amber strobe dot; spins up to 33⅓ RPM with
//! glinting concentric grooves, swinging tonearm, bouncing analog VU meters,
//! rising EQ mist, and a glowing tube-amp corner at level 10. Night casts a
//! warm amber needle-spotlight cone across shadow walnut. `Blue` applies a
//! classic Blue Note midnight jazz cobalt wash.

use std::f64::consts::{PI, TAU};

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, finished, resting, Crew};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, clamp01, hash1, mix, noise1};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, apply_tints, blend_px, companion_color, custom_def, dot_line, dot_ring, ease_tint,
    hero_tint, lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("vinyl", 28.0, |seed| Box::new(Vinyl::new(seed)));

#[derive(Clone, Debug)]
struct GrooveSpark {
    ang: f64,
    rad: f64,
    life: f64,
}

#[derive(Debug)]
struct Vinyl {
    ps: PixelScene,
    seed: f64,
    rng: Rng,
    crew: Crew,
    spin_angle: f64,
    rpm: f64,
    arm_pos: f64,
    vu_l: f64,
    vu_r: f64,
    eq: [f64; 8],
    k_smoke: f64,
    k_blue: f64,
    sparks: Vec<GrooveSpark>,
}

struct Pal {
    room_top: u32,
    room_bot: u32,
    walnut: u32,
    walnut_hi: u32,
    walnut_dark: u32,
    platter_rim: u32,
    vinyl_base: u32,
    vinyl_groove: u32,
    vinyl_sheen: u32,
    label: u32,
    label_ring: u32,
    label_hi: u32,
    spindle: u32,
    arm: u32,
    arm_hi: u32,
    strobe: u32,
    spot_warm: u32,
    vu_face: u32,
    vu_border: u32,
    vu_needle: u32,
    vu_peak: u32,
    eq_low: u32,
    eq_hi: u32,
    tube_glow: u32,
    dust: u32,
}

impl Vinyl {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 97.0 + 23.0),
            crew: Crew::new(4, 24.0, 32.0),
            spin_angle: seed * 1.2,
            rpm: 0.0,
            arm_pos: 0.0,
            vu_l: 0.0,
            vu_r: 0.0,
            eq: [0.0; 8],
            k_smoke: 0.0,
            k_blue: 0.0,
            sparks: Vec::new(),
        }
    }

    fn palette(&self, d: &PixelDials) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let room_hue = hue.map(|h| shift_hue(h, -24.0));
        let eq_hue = hue.map(|h| shift_hue(h, 34.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;

        let room_top = mix(
            wash_tint(0xd8ccb8, room_hue, 0.68, 0.11),
            wash_tint(0x070810, room_hue, 0.46, 0.05),
            n,
        );
        let room_bot = mix(
            wash_tint(0xbfb099, room_hue, 0.66, 0.10),
            wash_tint(0x10111c, room_hue, 0.48, 0.05),
            n,
        );

        let walnut = mix(
            wash_tint(0x7c4b2b, room_hue, 0.52, 0.08),
            wash_tint(0x1a110c, room_hue, 0.34, 0.04),
            n,
        );
        let walnut_hi = mix(
            wash_tint(0xa66a42, room_hue, 0.48, 0.08),
            wash_tint(0x2d1e15, room_hue, 0.32, 0.04),
            n,
        );
        let walnut_dark = mix(wash_tint(0x4a2a16, room_hue, 0.45, 0.06), 0x0b0705, n);

        let label = hero_tint(0xe85a2a, hue, 0.21);
        let label_ring = hero_tint(0xf5c842, eq_hue, 0.18);
        let label_hi = mix(label, 0xfff8ec, 0.48);

        // Translucent color-pressed vinyl sheen!
        let vinyl_base = mix(
            wash_tint(0x18191f, hue, 0.32, 0.04),
            wash_tint(0x0b0c12, hue, 0.28, 0.03),
            n,
        );
        let vinyl_groove = mix(
            wash_tint(0x2e313b, hue, 0.48, 0.07),
            wash_tint(0x1a1e2a, hue, 0.45, 0.06),
            n,
        );
        let vinyl_sheen = mix(hero_tint(0x6e7c94, hue, 0.16), 0xedf4ff, 0.42 - n * 0.14);

        let eq_low = hero_tint(0x3ad496, eq_hue, 0.18);
        let eq_hi = hero_tint(0xffb83b, hue, 0.20);

        let vu_face = mix(
            wash_tint(0xf5e9cc, room_hue, 0.25, 0.04),
            0x452d10,
            n * 0.85,
        );
        let vu_needle = mix(0x241d18, 0xffe096, n * 0.88);
        let spot_warm = mix(0xffc966, 0x4ca8ff, b * 0.82);
        let strobe = mix(0xff9628, 0x52d4ff, b * 0.85);

        // Blue Note iconic midnight cobalt jazz wash on Tint::Blue!
        let bn = |c: u32, sa: f64, ba: f64| {
            let t = apply_tints(c, s, b, 0x625f5a, sa, ba);
            if b > 0.01 {
                mix(t, mix(t, 0x1644a8, 0.42), b * ba)
            } else {
                t
            }
        };

        Pal {
            room_top: bn(room_top, 0.56, 0.82),
            room_bot: bn(room_bot, 0.56, 0.82),
            walnut: bn(walnut, 0.54, 0.72),
            walnut_hi: bn(walnut_hi, 0.50, 0.68),
            walnut_dark: bn(walnut_dark, 0.50, 0.68),
            platter_rim: bn(mix(0xcfd6de, 0x566070, n * 0.66), 0.36, 0.45),
            vinyl_base: bn(vinyl_base, 0.42, 0.62),
            vinyl_groove: bn(vinyl_groove, 0.42, 0.65),
            vinyl_sheen: bn(vinyl_sheen, 0.48, 0.70),
            label: bn(label, 0.58, 0.72),
            label_ring: bn(label_ring, 0.58, 0.70),
            label_hi: bn(label_hi, 0.46, 0.56),
            spindle: mix(0xf5f8fc, 0x9aa4b2, n * 0.4),
            arm: bn(mix(0xd6dde6, 0x707b8c, n * 0.58), 0.35, 0.42),
            arm_hi: bn(mix(0xffffff, 0xc4d0e0, n * 0.45), 0.30, 0.35),
            strobe,
            spot_warm,
            vu_face: bn(vu_face, 0.48, 0.68),
            vu_border: bn(mix(0x52463a, 0x201c1a, n * 0.72), 0.40, 0.52),
            vu_needle: mix(vu_needle, 0xb8ecff, b * 0.75),
            vu_peak: mix(0xf24636, 0x52dcff, b * 0.85),
            eq_low: bn(eq_low, 0.60, 0.72),
            eq_hi: bn(eq_hi, 0.60, 0.72),
            tube_glow: mix(0xff9c30, 0x52c4ff, b * 0.85),
            dust: mix(0x9a9690, 0x62605d, n * 0.5),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_vu_meter(
        &self,
        p: &mut Painter,
        pal: &Pal,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        val: f64,
        night: f64,
    ) {
        if w < 3.0 || h < 1.8 {
            return;
        }
        p.rect(x, y, w, h, pal.vu_border, true);
        if w >= 5.0 && h >= 2.5 {
            p.rect(
                x + 0.8,
                y + 0.6,
                (w - 1.6).max(1.0),
                (h - 1.2).max(1.0),
                pal.vu_face,
                true,
            );
            // Warm backlit glow inside VU meter at night
            if night > 0.15 {
                soft_orb(
                    p,
                    x + w * 0.5,
                    y + h * 0.5,
                    w * 0.6,
                    pal.spot_warm,
                    night * 0.25,
                    true,
                );
            }
        } else {
            p.rect(
                x + 0.4,
                y + 0.2,
                (w - 0.8).max(1.0),
                (h - 0.4).max(0.8),
                pal.vu_face,
                true,
            );
        }
        // Subtle red peak zone tick on right side
        p.set(x + w - 1.5, y + 0.7, pal.vu_peak, true);
        // Sweeping braille needle pivoted at bottom center
        let piv_x = x + w * 0.5;
        let piv_y = (y + h - 0.3) * 2.0;
        let r = (w * 0.44).min(h * 1.75).max(1.6);
        let ang = lerp(PI * 0.82, PI * 0.18, clamp01(val));
        dot_line(
            p,
            piv_x,
            piv_y,
            piv_x + ang.cos() * r,
            piv_y - ang.sin() * r,
            if val > 0.82 {
                pal.vu_peak
            } else {
                pal.vu_needle
            },
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_record(
        &self,
        p: &mut Painter,
        pal: &Pal,
        cx: f64,
        cy: f64,
        rx: f64,
        ry: f64,
        d: &PixelDials,
        work: f64,
        top_down: bool,
    ) {
        // Metallic machined platter bevel edge beneath record (for 3/4 band depth)
        if !top_down && ry >= 1.4 {
            let y0 = (cy - ry + 0.5).floor().max(0.0) as usize;
            let y1 = ((cy + ry + 1.0).ceil() as usize).min(p.h.saturating_sub(1));
            let x0 = (cx - rx - 0.5).floor().max(0.0) as usize;
            let x1 = ((cx + rx + 0.5).ceil() as usize).min(p.w.saturating_sub(1));
            for y in y0..=y1 {
                let dy = (y as f64 + 0.5 - (cy + 0.55)) / ry.max(0.5);
                for x in x0..=x1 {
                    let dx = (x as f64 + 0.5 - cx) / (rx + 0.4).max(0.5);
                    if dx * dx + dy * dy <= 1.0 && dy > 0.0 {
                        let rim_c = if x % 2 == 0 {
                            pal.platter_rim
                        } else {
                            pal.walnut_dark
                        };
                        p.set(x as f64, y as f64, rim_c, true);
                    }
                }
            }
        }

        // Grooved LP disc + rotating diagonal specular sheen + glowing hero_tint center label!
        let sheen_ang = self.spin_angle * 0.35 + 0.65;
        let label_r = 0.34;
        let y0 = (cy - ry - 0.5).floor().max(0.0) as usize;
        let y1 = ((cy + ry + 0.5).ceil() as usize).min(p.h.saturating_sub(1));
        let x0 = (cx - rx - 0.5).floor().max(0.0) as usize;
        let x1 = ((cx + rx + 0.5).ceil() as usize).min(p.w.saturating_sub(1));

        for y in y0..=y1 {
            let dy = (y as f64 + 0.5 - cy) / ry.max(0.5);
            for x in x0..=x1 {
                let dx = (x as f64 + 0.5 - cx) / rx.max(0.5);
                let r = (dx * dx + dy * dy).sqrt();
                if r > 1.0 {
                    continue;
                }
                let ang = dy.atan2(dx);
                let col = if r < label_r {
                    // Iconic session-colored center record label with spinning text-arc notch!
                    let spin_diff = (ang - self.spin_angle + PI).rem_euclid(TAU) - PI;
                    if r > label_r * 0.78 {
                        pal.label_ring
                    } else if spin_diff.abs() < 0.42 && r > label_r * 0.35 {
                        pal.label_hi
                    } else {
                        pal.label
                    }
                } else if r > 0.94 {
                    pal.platter_rim
                } else {
                    // Opposing twin diagonal specular sheen lobes (classic vinyl butterfly glint!)
                    let lobe = ((ang - sheen_ang) * 2.0).cos().max(0.0).powf(4.0);
                    let groove_ring = ((r * 18.0).sin() * 0.5 + 0.5) * 0.6;
                    let mut gc = mix(pal.vinyl_base, pal.vinyl_groove, groove_ring);
                    let sheen_k = lobe * (0.28 + self.rpm * 0.48 + work * 0.16);
                    gc = mix(gc, pal.vinyl_sheen, clamp01(sheen_k));
                    gc
                };
                p.set(x as f64, y as f64, col, true);
            }
        }

        // Crisp concentric braille groove arcs
        let rings = if top_down { 5 } else { 3 };
        for ri in 1..=rings {
            let rf = lerp(label_r + 0.10, 0.90, ri as f64 / rings as f64);
            if top_down {
                dot_ring(p, cx, cy * 2.0, rx * rf, pal.vinyl_groove);
                // Bright glinting specular arc sliding around groove
                let a0 = sheen_ang - 0.32;
                for k in 0..=4 {
                    let a = a0 + k as f64 * 0.16;
                    let gc = mix(pal.vinyl_groove, pal.vinyl_sheen, 0.45 + self.rpm * 0.45);
                    p.dot(cx + a.cos() * rx * rf, cy * 2.0 + a.sin() * rx * rf, gc);
                    p.dot(cx - a.cos() * rx * rf, cy * 2.0 - a.sin() * rx * rf, gc);
                }
            } else {
                let steps = (rx * rf * 5.0).clamp(10.0, 42.0) as usize;
                for k in 0..steps {
                    let a = (k as f64 / steps as f64) * TAU;
                    let lobe = ((a - sheen_ang) * 2.0).cos();
                    if lobe > 0.62 {
                        let gx = cx + a.cos() * rx * rf;
                        let gy = cy * 2.0 + a.sin() * ry * 2.0 * rf;
                        p.dot(
                            gx,
                            gy,
                            mix(pal.vinyl_groove, pal.vinyl_sheen, (lobe - 0.62) * 2.1),
                        );
                    }
                }
            }
        }

        // Center chrome spindle dot
        p.dot(cx, cy * 2.0, pal.spindle);
        if rx >= 6.0 {
            p.set(cx, cy, pal.spindle, true);
        }

        // High-load spinning sparkle glints across the grooves
        for sp in &self.sparks {
            let sx = cx + (sp.ang + self.spin_angle).cos() * rx * sp.rad;
            let sy = cy * 2.0
                + (sp.ang + self.spin_angle).sin()
                    * (if top_down { rx } else { ry * 2.0 })
                    * sp.rad;
            p.dot(
                sx,
                sy,
                mix(pal.vinyl_sheen, 0xffffff, clamp01(sp.life * 1.4)),
            );
        }

        // Smoke tint: dusty vinyl crackle pops across grooves!
        if self.k_smoke > 0.16 {
            let ticks = (self.k_smoke * 14.0) as usize;
            for i in 0..ticks {
                let fi = i as f64;
                let frame = (d.t * 0.6).floor();
                let a = hash1(fi * 43.0 + frame * 17.0 + self.seed) * TAU;
                let rf = 0.36 + hash1(fi * 81.0 + frame * 29.0) * 0.56;
                let dx = cx + a.cos() * rx * rf;
                let dy = cy * 2.0 + a.sin() * (if top_down { rx } else { ry * 2.0 }) * rf;
                p.dot(dx, dy, pal.dust);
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

        // Listening-room backdrop gradient
        let h_den = p.h.max(1) as f64;
        for y in 0..p.h {
            let fy = y as f64 / h_den;
            p.rect(
                0.0,
                y as f64,
                w,
                1.0,
                mix(pal.room_top, pal.room_bot, fy),
                false,
            );
        }

        let breath = 0.52 + 0.48 * (d.t * 0.08 + self.seed).sin();
        let strobe_col = if at_rest {
            mix(0x522806, pal.strobe, 0.45 + 0.45 * breath)
        } else {
            mix(pal.strobe, 0xfff0cc, 0.30 + work * 0.35)
        };

        if d.tall {
            self.render_tall(p, d, &pal, work, at_rest, strobe_col);
        } else {
            self.render_band(p, d, &pal, work, at_rest, strobe_col);
        }
    }

    fn render_band(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        work: f64,
        at_rest: bool,
        strobe_col: u32,
    ) {
        let w = p.w as f64;
        let h = p.h as f64;
        let has_meters = w >= 36.0;
        let deck_x = (w * 0.04).clamp(1.0, 4.0);
        let deck_w = if has_meters {
            (w * 0.56).clamp(16.0, w - 16.0)
        } else {
            (w * 0.78).clamp(8.0, (w - 3.0).max(8.0))
        };
        let deck_top = (h * 0.16).clamp(1.0, 4.0);
        let deck_h = (h - deck_top - (h * 0.10).clamp(0.5, 2.0)).max(3.5);
        let front_h = (deck_h * 0.24).clamp(1.0, 3.0);

        // Rising translucent warm harmonic EQ mist behind the right panel
        if !at_rest && work > 0.05 && w >= 24.0 {
            let eq_x0 = deck_x + deck_w + 1.5;
            let eq_w = (w - eq_x0 - 1.0).max(2.0);
            let n_bars = if eq_w >= 16.0 { 8 } else { 4 };
            let bw = (eq_w / n_bars as f64).max(1.0);
            let max_bh = (h * 0.46).max(2.0);
            let eq_base = if has_meters {
                (h * 0.48).max(2.0)
            } else {
                deck_top + deck_h
            };
            for i in 0..n_bars {
                let ev = self.eq[i % 8];
                let bh = (ev * max_bh).max(0.0);
                let bx = eq_x0 + i as f64 * bw;
                let rows = bh.ceil() as usize;
                for ry in 0..rows {
                    let f = ry as f64 / max_bh.max(1.0);
                    let py = eq_base - 1.0 - ry as f64;
                    if py >= 0.0 {
                        let ec = mix(pal.eq_low, pal.eq_hi, clamp01(f * 1.2));
                        blend_px(p, bx, py, ec, 0.55 + d.night * 0.30, true);
                        if bw >= 2.2 {
                            blend_px(p, bx + 1.0, py, ec, 0.42 + d.night * 0.28, true);
                        }
                    }
                }
            }
        }

        // Walnut 3/4-perspective turntable plinth with subtle wood grain
        let top_h = (deck_h - front_h).max(2.0);
        for y in (deck_top as usize)..((deck_top + top_h).ceil() as usize).min(p.h) {
            for x in (deck_x as usize)..((deck_x + deck_w).ceil() as usize).min(p.w) {
                let g = noise1(x as f64 * 0.22 + y as f64 * 2.5, self.seed + 15.0);
                p.set(
                    x as f64,
                    y as f64,
                    mix(pal.walnut, pal.walnut_hi, g * 0.42),
                    true,
                );
            }
        }
        p.rect(deck_x, deck_top, deck_w, 0.8, pal.walnut_hi, true);
        p.rect(
            deck_x,
            deck_top + top_h,
            deck_w,
            front_h,
            pal.walnut_dark,
            true,
        );

        // 3/4-perspective elliptical vinyl LP platter
        let rx = (deck_w * 0.39).clamp(3.0, (top_h * 1.55).max(4.0));
        let ry = (top_h * 0.43).clamp(1.2, (rx * 0.38).max(1.2));
        let pcx = deck_x + deck_w * 0.43;
        let pcy = deck_top + top_h * 0.50;
        self.draw_record(p, pal, pcx, pcy, rx, ry, d, work, false);

        // Brushed-silver tonearm on right corner of plinth (parked straight at idle, swings into groove!)
        let piv_x = (deck_x + deck_w - (deck_w * 0.11).clamp(1.6, 4.5)).min(w - 1.5);
        let piv_y = deck_top + top_h * 0.24;
        p.set(piv_x, piv_y, pal.arm_hi, true);
        let tip_x = lerp(
            piv_x - 0.3,
            pcx + lerp(rx * 0.86, rx * 0.44, self.arm_pos),
            clamp01(self.arm_pos * 1.8),
        );
        let tip_y = lerp(
            deck_top + top_h * 0.82,
            pcy + ry * 0.38,
            clamp01(self.arm_pos * 1.4),
        );
        let elbow_x = lerp(piv_x, tip_x, 0.55) + 0.6;
        let elbow_y = lerp(piv_y, tip_y, 0.55);
        dot_line(p, piv_x, piv_y * 2.0, elbow_x, elbow_y * 2.0, pal.arm);
        dot_line(p, elbow_x, elbow_y * 2.0, tip_x, tip_y * 2.0, pal.arm_hi);
        // Cartridge headshell dot
        p.dot(tip_x, tip_y * 2.0, pal.spindle);

        // Night: warm amber needle-spotlight cone illuminating the moving groove edge!
        if d.night > 0.08 {
            soft_orb(
                p,
                tip_x,
                tip_y,
                (rx * 0.48).clamp(2.2, 8.0),
                pal.spot_warm,
                d.night * (0.42 + self.rpm * 0.26),
                true,
            );
            // Soft label glow at midnight
            soft_orb(
                p,
                pcx,
                pcy,
                (rx * 0.38).max(2.0),
                pal.label,
                d.night * 0.24,
                true,
            );
            if !at_rest {
                p.lamp(tip_x, tip_y, mix(pal.spot_warm, 0xffffff, 0.25));
            }
        }

        // Front-left warm amber strobe dot (exempt waiting lamp!)
        let strobe_x = deck_x + (deck_w * 0.10).clamp(1.2, 3.5);
        let strobe_y = (deck_top + top_h + front_h * 0.35).min(h - 0.4);
        p.lamp(strobe_x, strobe_y, strobe_col);

        // Right-side twin vintage bouncing analog VU meters + vacuum-tube amp corner + LP crate
        if has_meters {
            let rx0 = deck_x + deck_w + 2.0;
            let rw = (w - rx0 - 1.5).max(6.0);
            let vu_y = (h * 0.50).max(deck_top + 1.0);
            let vu_h = (deck_top + deck_h - vu_y).clamp(2.0, 7.0);
            let twin_vu = rw >= 14.0;
            if twin_vu {
                let mw = (rw - 1.5) * 0.5;
                self.draw_vu_meter(p, pal, rx0, vu_y, mw, vu_h, self.vu_l, d.night);
                self.draw_vu_meter(p, pal, rx0 + mw + 1.5, vu_y, mw, vu_h, self.vu_r, d.night);
            } else {
                self.draw_vu_meter(
                    p,
                    pal,
                    rx0,
                    vu_y,
                    rw,
                    vu_h,
                    (self.vu_l + self.vu_r) * 0.5,
                    d.night,
                );
            }

            // Glowing vacuum-tube amp corner burning bright at high load!
            if work > 0.60 && vu_y >= 2.5 {
                let tx = (w - 3.0).max(rx0 + 1.0);
                let ty = (vu_y - 1.4).max(0.8);
                let tg = (work - 0.60) / 0.40;
                p.lamp(tx, ty, mix(pal.strobe, pal.tube_glow, tg));
                soft_orb(
                    p,
                    tx,
                    ty,
                    2.5 + tg * 1.5,
                    pal.tube_glow,
                    0.26 + tg * 0.32,
                    true,
                );
            }
        }

        // Companions: thin stacked colored LP spines peeking from crate beside/below player!
        if !self.crew.mates.is_empty() && w >= 22.0 {
            let crate_x = if has_meters {
                deck_x + deck_w + 2.0
            } else {
                (deck_x + deck_w + 0.8).min(w - 2.0)
            };
            let crate_w = (w - crate_x - 0.8).max(1.5);
            let spine_base = (deck_top + deck_h).min(h - 0.3);
            let step = (crate_w / 4.0).clamp(0.8, 3.2);
            for m in &self.crew.mates {
                let sx = crate_x + m.slot as f64 * step;
                if sx >= w - 0.2 {
                    continue;
                }
                let sc = companion_color(m.slot, m.seed);
                let slide = if resting(Some(m)) {
                    0.0
                } else {
                    (0.5 + 0.5 * (d.t * 0.16 + m.seed * TAU).sin()) * 1.6 * m.busy
                };
                let sh = ((2.0 + slide) * m.here).clamp(0.8, 4.2);
                let sy = if has_meters {
                    (deck_top + 0.5 + (2.4 - sh).max(0.0)).max(0.5)
                } else {
                    (spine_base - sh).max(0.5)
                };
                p.rect(sx, sy, (step * 0.72).clamp(0.9, 1.8), sh, sc, true);
                if m.waiting && beckon(m, d.t) {
                    p.lamp(sx, sy, pal.spot_warm);
                }
                if finished(Some(m)) {
                    p.dot(sx, (sy - 0.6).max(0.0) * 2.0, pal.label_hi);
                }
                if failed(Some(m)) {
                    p.dot(sx, (sy - 0.8).max(0.0) * 2.0, pal.dust);
                }
            }
        }
    }

    fn render_tall(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        work: f64,
        at_rest: bool,
        strobe_col: u32,
    ) {
        let w = p.w as f64;
        let h = p.h as f64;
        let cx = w * 0.5;

        // Top translucent rising EQ mist band above record player
        let eq_bot = (h * 0.19).clamp(4.0, 18.0);
        if !at_rest && work > 0.05 {
            let bw = ((w - 4.0) / 8.0).max(1.5);
            for i in 0..8 {
                let bh = self.eq[i] * (eq_bot - 1.5);
                let bx = 2.0 + i as f64 * bw;
                let rows = bh.ceil() as usize;
                for ry in 0..rows {
                    let f = ry as f64 / (eq_bot - 1.5).max(1.0);
                    let ec = mix(pal.eq_low, pal.eq_hi, f);
                    p.rect(
                        bx,
                        eq_bot - 1.0 - ry as f64,
                        (bw - 0.6).max(1.0),
                        1.0,
                        ec,
                        false,
                    );
                }
            }
        }

        // Crisp TOP-DOWN SQUARE RECORD PLAYER walnut plinth (visually square: height_px = width_px * 0.5!)
        let pad_w = (w - 4.0).clamp(10.0, 40.0);
        let pad_h = (pad_w * 0.56).clamp(8.0, (h * 0.44).max(8.0));
        let px0 = cx - pad_w * 0.5;
        let py0 = (eq_bot + 2.0).min((h - pad_h - 4.0).max(1.0));
        for y in (py0 as usize)..((py0 + pad_h).ceil() as usize).min(p.h) {
            for x in (px0 as usize)..((px0 + pad_w).ceil() as usize).min(p.w) {
                let g = noise1(x as f64 * 0.25 + y as f64 * 1.9, self.seed + 15.0);
                p.set(
                    x as f64,
                    y as f64,
                    mix(pal.walnut, pal.walnut_hi, g * 0.36),
                    true,
                );
            }
        }
        p.rect(px0, py0, pad_w, 1.0, pal.walnut_hi, true);
        p.rect(px0, py0 + pad_h - 1.0, pad_w, 1.0, pal.walnut_dark, true);

        // Visually round LP (in quadrant px: rx = r_dot, ry = r_dot * 0.5!)
        let r_dot = (pad_w * 0.38).min(pad_h * 0.82).max(3.5);
        let lcx = px0 + pad_w * 0.44;
        let lcy = py0 + pad_h * 0.50;
        self.draw_record(p, pal, lcx, lcy, r_dot, r_dot * 0.5, d, work, true);

        // Sweeping curved S-shaped brushed-silver tonearm from top-right gimbal pivot!
        let piv_x = px0 + pad_w * 0.87;
        let piv_y = py0 + pad_h * 0.22;
        dot_ring(p, piv_x, piv_y * 2.0, 1.6, pal.arm_hi);
        p.set(piv_x, piv_y, pal.arm, true);

        let rest_x = piv_x - 0.5;
        let rest_y = py0 + pad_h * 0.78;
        let play_r = lerp(r_dot * 0.88, r_dot * 0.42, self.arm_pos);
        let play_ang: f64 = 0.42;
        let tip_x = lerp(
            rest_x,
            lcx + play_ang.cos() * play_r,
            clamp01(self.arm_pos * 2.0),
        );
        let tip_y = lerp(
            rest_y,
            lcy + play_ang.sin() * play_r * 0.5,
            clamp01(self.arm_pos * 1.6),
        );
        let steps = 14;
        let mut prev_x = piv_x;
        let mut prev_y = piv_y * 2.0;
        for si in 1..=steps {
            let f = si as f64 / steps as f64;
            let s_curve = (f * TAU * 0.65).sin() * 1.4 * (1.0 - (f - 0.5).abs() * 1.8).max(0.0);
            let nx = lerp(piv_x, tip_x, f) + s_curve;
            let ny = lerp(piv_y, tip_y, f) * 2.0;
            dot_line(
                p,
                prev_x,
                prev_y,
                nx,
                ny,
                if si > steps - 3 { pal.arm_hi } else { pal.arm },
            );
            prev_x = nx;
            prev_y = ny;
        }

        // Night warm amber needle spotlight cone
        if d.night > 0.08 {
            soft_orb(
                p,
                tip_x,
                tip_y,
                (r_dot * 0.42).max(2.5),
                pal.spot_warm,
                d.night * 0.46,
                true,
            );
            soft_orb(p, lcx, lcy, r_dot * 0.36, pal.label, d.night * 0.25, true);
            if !at_rest {
                p.lamp(tip_x, tip_y, pal.spot_warm);
            }
        }

        // Strobe dot front-left corner
        p.lamp(px0 + 2.5, py0 + pad_h - 2.0, strobe_col);

        // Twin stacked analog VU meters below the turntable
        let vu_top = py0 + pad_h + 3.0;
        if vu_top + 6.0 < h {
            let mw = (pad_w - 2.0) * 0.5;
            let mh = (h * 0.10).clamp(3.0, 8.0);
            self.draw_vu_meter(p, pal, px0, vu_top, mw, mh, self.vu_l, d.night);
            self.draw_vu_meter(p, pal, px0 + mw + 2.0, vu_top, mw, mh, self.vu_r, d.night);
            if work > 0.60 {
                let ty = vu_top + mh + 2.5;
                if ty < h - 3.0 {
                    p.lamp(px0 + 3.0, ty, pal.tube_glow);
                    p.lamp(px0 + pad_w - 3.0, ty, pal.tube_glow);
                    soft_orb(p, px0 + 3.0, ty, 3.0, pal.tube_glow, 0.35, true);
                    soft_orb(p, px0 + pad_w - 3.0, ty, 3.0, pal.tube_glow, 0.35, true);
                }
            }
        }

        // Wooden record crate with colored companion LP spines at bottom
        let crate_y = (h - 7.0).max(vu_top + 2.0);
        if crate_y + 2.0 < h {
            p.rect(
                px0,
                crate_y + 3.0,
                pad_w,
                (h - crate_y - 3.0).max(1.0),
                pal.walnut_dark,
                true,
            );
            let step = pad_w / 4.0;
            for m in &self.crew.mates {
                let sx = px0 + m.slot as f64 * step + 1.0;
                let sc = companion_color(m.slot, m.seed);
                let pop = if resting(Some(m)) { 0.0 } else { 2.0 * m.busy };
                p.rect(
                    sx,
                    (crate_y - pop).max(0.5),
                    (step - 2.0).max(1.5),
                    3.2 + pop,
                    sc,
                    true,
                );
                if m.waiting && beckon(m, d.t) {
                    p.lamp(sx + 0.5, (crate_y - pop).max(0.5), pal.spot_warm);
                }
                if finished(Some(m)) {
                    p.dot(sx + 0.5, (crate_y - pop - 0.8).max(0.0) * 2.0, pal.label_hi);
                }
                if failed(Some(m)) {
                    p.dot(sx + 0.5, (crate_y - pop - 0.8).max(0.0) * 2.0, pal.dust);
                }
            }
        }
    }
}

impl Scene for Vinyl {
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

        if at_rest {
            // Platter rests motionless, tonearm parked cleanly on its side rest!
            self.rpm = approach(self.rpm, 0.0, 0.07);
            self.arm_pos = approach(self.arm_pos, 0.0, 0.06);
            self.vu_l = approach(self.vu_l, 0.0, 0.14);
            self.vu_r = approach(self.vu_r, 0.0, 0.14);
            for v in &mut self.eq {
                *v = approach(*v, 0.0, 0.14);
            }
        } else {
            let smoke_drag = 1.0 - self.k_smoke * 0.45;
            self.rpm = approach(self.rpm, (0.55 + work * 0.45) * smoke_drag, 0.05);
            self.spin_angle = (self.spin_angle + self.rpm * (0.08 + work * 0.11)) % TAU;
            // Under heavy Smoke crackle, tonearm hovers slightly pulled back near rim
            let track_prog = 0.25 + ((d.t * 0.0018) % 0.68);
            let arm_goal = if self.k_smoke > 0.55 {
                0.14
            } else {
                track_prog
            };
            self.arm_pos = approach(self.arm_pos, arm_goal, 0.05);

            // Warm analog bouncing VU meters
            let beat = 0.5 + 0.5 * (d.t * (0.24 + work * 0.20) + self.seed).sin();
            let sub = 0.5 + 0.5 * (d.t * (0.41 + work * 0.28) + self.seed * 2.1).cos();
            let target_l = clamp01((0.18 + work * 0.72) * (0.55 + 0.45 * beat) * smoke_drag);
            let target_r = clamp01((0.18 + work * 0.72) * (0.55 + 0.45 * sub) * smoke_drag);
            self.vu_l = approach(self.vu_l, target_l, 0.24);
            self.vu_r = approach(self.vu_r, target_r, 0.24);

            for (i, v) in self.eq.iter_mut().enumerate() {
                let fi = i as f64;
                let w1 = (d.t * (0.19 + fi * 0.045) + fi * 1.1 + self.seed).sin() * 0.5 + 0.5;
                let shape = 1.0 - ((fi - 3.0) / 5.5).abs() * 0.42;
                let g = clamp01((0.14 + work * 0.86) * w1 * shape * smoke_drag);
                *v = approach(*v, g, 0.22);
            }
        }

        // High-load spinning groove glints
        if !at_rest && work > 0.72 && self.rng.f() < (work - 0.65) * 0.55 && self.sparks.len() < 16
        {
            self.sparks.push(GrooveSpark {
                ang: self.rng.f() * TAU,
                rad: 0.40 + self.rng.f() * 0.48,
                life: 0.55 + self.rng.f() * 0.35,
            });
        }
        for sp in &mut self.sparks {
            sp.life -= 0.045;
        }
        self.sparks.retain(|sp| sp.life > 0.0);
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
