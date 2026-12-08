//! Biplane: vintage open-cockpit stunt biplane barnstorming over patchwork
//! farms and layered cloud canyons. Parked beside a wooden hangar and softly
//! fluttering windsock at rest; climbs into air-mail cruise, banks through
//! clouds, and carves circular braille skywriting loop-the-loops at level 10!

use std::f64::consts::{PI, TAU};

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, finished, resting, Crew};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, clamp01, hash1, mix, smoothstep};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, blend_px, companion_color, custom_def, dot_line,
    draw_night_sky, ease_tint, hero_tint, lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("biplane", 235.0, |seed| Box::new(Biplane::new(seed)));

#[derive(Clone, Debug)]
struct TrailPt {
    x: f64, // braille dot coords
    y: f64,
    age: f64,
    max_age: f64,
    oil: bool,
}

#[derive(Debug)]
struct Biplane {
    ps: PixelScene,
    seed: f64,
    rng: Rng,
    crew: Crew,
    flight: f64,
    ground_x: f64,
    cloud_x: f64,
    prop_phase: f64,
    maneuver_t: f64,
    loop_prog: f64,
    loop_active: bool,
    loop_cooldown: f64,
    plane_x: f64, // quadrant pixel coords
    plane_y: f64,
    plane_ang: f64,
    roll: f64,
    trail: Vec<TrailPt>,
    wing_trails: [Vec<(f64, f64, f64)>; 4],
    k_smoke: f64,
    k_blue: f64,
    w: usize,
    h: usize,
}

struct Pal {
    sky_top: u32,
    sky_bot: u32,
    cloud_hi: u32,
    cloud_lo: u32,
    grass: u32,
    wheat: u32,
    clover: u32,
    earth: u32,
    runway: u32,
    hangar: u32,
    barn: u32,
    silo: u32,
    wing_hi: u32,
    wing_lo: u32,
    fuselage: u32,
    scarf: u32,
    strut: u32,
    smoke: u32,
    oil: u32,
    frost: u32,
}

impl Biplane {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 89.0 + 7.0),
            crew: Crew::new(4, 24.0, 32.0),
            flight: 0.0,
            ground_x: 0.0,
            cloud_x: seed * 17.0,
            prop_phase: 0.0,
            maneuver_t: 0.0,
            loop_prog: 0.0,
            loop_active: false,
            loop_cooldown: 24.0,
            plane_x: 10.0,
            plane_y: 4.0,
            plane_ang: 0.0,
            roll: 0.0,
            trail: Vec::new(),
            wing_trails: [Vec::new(), Vec::new(), Vec::new(), Vec::new()],
            k_smoke: 0.0,
            k_blue: 0.0,
            w: 0,
            h: 0,
        }
    }

    fn reset_size(&mut self, w: usize, h: usize) {
        self.w = w;
        self.h = h;
        self.plane_x = (w as f64) * 0.48;
        self.plane_y = (h as f64 - 2.0).max(1.0);
        self.trail.clear();
        for wt in &mut self.wing_trails {
            wt.clear();
        }
    }

    fn palette(&self, d: &PixelDials) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let sky_hue = hue.map(|h| shift_hue(h, -20.0));
        let scarf_hue = hue.map(|h| shift_hue(h, 48.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;

        let sky_top = mix(
            wash_tint(0x3a78bc, sky_hue, 0.64, 0.11),
            wash_tint(0x060b1d, sky_hue, 0.56, 0.07),
            n,
        );
        let sky_bot = mix(
            wash_tint(0xaad5f2, sky_hue, 0.58, 0.09),
            wash_tint(0x162445, sky_hue, 0.58, 0.08),
            n,
        );
        let cloud_hi = mix(0xf3f7fc, 0x263554, n * 0.80);
        let cloud_lo = mix(wash_tint(0xc4d6e8, sky_hue, 0.35, 0.05), 0x151e34, n * 0.82);

        let grass = mix(wash_tint(0x528e46, sky_hue, 0.25, 0.06), 0x0e1a14, n * 0.84);
        let wheat = mix(
            wash_tint(0xd9b352, scarf_hue, 0.28, 0.07),
            0x1a1912,
            n * 0.86,
        );
        let clover = mix(wash_tint(0x74a654, sky_hue, 0.25, 0.06), 0x122018, n * 0.84);
        let earth = mix(0x88684b, 0x171310, n * 0.84);
        let runway = mix(0x4b5842, 0x111618, n * 0.82);
        let hangar = mix(0x8c523a, 0x221614, n * 0.78);
        let barn = mix(0xb63f34, 0x261314, n * 0.80);
        let silo = mix(0xbec6ce, 0x2a323e, n * 0.78);

        let wing_hi = hero_tint(mix(0xde3b32, 0xb8352e, n * 0.25), hue, 0.21);
        let wing_lo = hero_tint(mix(0x9a201c, 0x6f1a18, n * 0.3), hue, 0.18);
        let fuselage = hero_tint(mix(0xea563e, 0xc44834, n * 0.25), hue, 0.20);
        let scarf = hero_tint(0xfad44c, scarf_hue, 0.21);
        let strut = mix(0xe4d8bc, 0x767c8a, n * 0.55);
        let smoke = mix(0xf5f9fc, 0x8ea8c6, n * 0.42);
        let oil = mix(0x3e4248, 0x1d2026, n * 0.45);

        Pal {
            sky_top: apply_tints(sky_top, s, b, 0x686e75, 0.76, 0.68),
            sky_bot: apply_tints(sky_bot, s, b, 0x8e939a, 0.76, 0.66),
            cloud_hi: apply_tints(cloud_hi, s, b, 0x9aa0a6, 0.65, 0.38),
            cloud_lo: apply_tints(cloud_lo, s, b, 0x6f757c, 0.68, 0.55),
            grass: apply_tints(grass, s, b, 0x525750, 0.72, 0.68),
            wheat: apply_tints(wheat, s, b, 0x7a786f, 0.74, 0.70),
            clover: apply_tints(clover, s, b, 0x5d625a, 0.72, 0.68),
            earth: apply_tints(earth, s, b, 0x585550, 0.72, 0.65),
            runway: apply_tints(runway, s, b, 0x4b4e4c, 0.65, 0.62),
            hangar: apply_tints(hangar, s, b, 0x524e4b, 0.68, 0.60),
            barn: apply_tints(barn, s, b, 0x5d5654, 0.70, 0.65),
            silo: apply_tints(silo, s, b, 0x787c82, 0.55, 0.45),
            wing_hi: apply_tints(wing_hi, s, b, 0x76787e, 0.62, 0.74),
            wing_lo: apply_tints(wing_lo, s, b, 0x4f5258, 0.62, 0.74),
            fuselage: apply_tints(fuselage, s, b, 0x7e8086, 0.62, 0.74),
            scarf: apply_tints(scarf, s, b, 0xa2a4aa, 0.60, 0.65),
            strut: apply_tints(strut, s, b, 0x8d9096, 0.55, 0.45),
            smoke: apply_tints(smoke, s, b, 0x868a90, 0.55, 0.25),
            oil,
            frost: 0xd0f0ff,
        }
    }

    fn draw_cloud(&self, p: &mut Painter, pal: &Pal, cx: f64, cy: f64, r: f64) {
        soft_orb(p, cx, cy + 0.5, r * 1.1, pal.cloud_lo, 0.65, false);
        soft_orb(
            p,
            cx - r * 0.48,
            cy + 0.2,
            r * 0.72,
            pal.cloud_hi,
            0.78,
            false,
        );
        soft_orb(
            p,
            cx + r * 0.48,
            cy + 0.25,
            r * 0.68,
            pal.cloud_hi,
            0.74,
            false,
        );
        soft_orb(p, cx, cy - 0.2, r * 0.85, pal.cloud_hi, 0.88, false);
    }

    fn draw_biplane_sprite(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        cx: f64,
        cy: f64,
        ang: f64,
        roll: f64,
        spinning: bool,
        big: bool,
    ) {
        let ca = ang.cos();
        let sa = ang.sin();
        // Map local plane coords (forward u, down v) to aspect-corrected quadrant pixels (y is ~2x taller).
        let rot = |u: f64, v: f64| -> (f64, f64) {
            (cx + u * ca - v * sa, cy + (u * sa + v * ca) * 0.52)
        };

        // Night conical golden nose headlamp beam (drawn before body so fuselage pops crisp!)
        if d.night > 0.18 && (self.flight > 0.15 || !self.ps.dials.at_rest()) {
            let beam_len = if big { 14.0 } else { 8.0 };
            let steps = beam_len as usize;
            let strength = d.night * (1.0 - self.k_smoke * 0.6) * (0.28 + 0.22 * self.flight);
            for i in 2..=steps {
                let f = i as f64 / beam_len;
                let half_spread = 0.6 + f * (if big { 3.4 } else { 2.0 });
                let mut dv = -half_spread;
                while dv <= half_spread {
                    let (bx, by) = rot(i as f64 + 1.5, dv);
                    let edge = 1.0 - (dv.abs() / (half_spread + 0.1));
                    add_px(p, bx, by, 0xffe498, strength * (1.0 - f * 0.78) * edge);
                    dv += 0.9;
                }
            }
        }

        let fuse_len = if big { 3 } else { 2 };
        // Tail fin & horizontal stabilizer
        let (tx, ty) = rot(-(fuse_len as f64) - 0.8, -1.1);
        p.set(tx, ty, pal.wing_hi, true);
        let (tx2, ty2) = rot(-(fuse_len as f64) - 0.5, 0.0);
        p.set(tx2, ty2, pal.wing_lo, true);

        // Fuselage
        for u in -fuse_len..=fuse_len {
            let (fx, fy) = rot(u as f64, 0.0);
            let col = if u == fuse_len {
                mix(pal.strut, pal.fuselage, 0.35)
            } else if self.k_blue > 0.3 && u == 0 {
                mix(pal.fuselage, pal.frost, self.k_blue * 0.55)
            } else {
                pal.fuselage
            };
            p.set(fx, fy, col, true);
        }

        // Open cockpit & fluttering 2-pixel aviator scarf!
        let (cock_x, cock_y) = rot(-0.3, -0.8);
        p.set(cock_x, cock_y, 0x26201c, true);
        let flutter = if spinning {
            (d.t * 0.65).sin() * 0.9
        } else {
            (d.t * 0.08).sin() * 0.25
        };
        let (s1x, s1y) = rot(-1.4, -1.1 + flutter * 0.5);
        let (s2x, s2y) = rot(-2.4, -1.0 + flutter);
        p.set(s1x, s1y, pal.scarf, true);
        if big || spinning {
            p.set(s2x, s2y, pal.scarf, true);
        }

        // Biplane stacked upper & lower wings (spacing reacts to banking roll!)
        let wing_sep = (if big { 1.85 } else { 1.45 }) * (0.55 + 0.45 * roll.cos().abs());
        let wing_span = if big { 2 } else { 1 };
        for u in -wing_span..=wing_span {
            let uf = u as f64 * 0.9 + 0.5;
            let (ux, uy) = rot(uf, -wing_sep);
            let (lx, ly) = rot(uf, wing_sep * 0.72);
            let hi = if self.k_blue > 0.3 {
                mix(pal.wing_hi, pal.frost, self.k_blue * 0.42)
            } else {
                pal.wing_hi
            };
            p.set(ux, uy, hi, true);
            p.set(lx, ly, pal.wing_lo, true);
        }
        // Strut dot connecting upper & lower wing
        let (stx, sty) = rot(0.9, 0.0);
        p.dot(stx, sty * 2.0, pal.strut);

        // Landing gear wheel when parked or compact altitude
        if self.flight < 0.45 || big {
            let (wx, wy) = rot(1.0, wing_sep + 0.9);
            p.set(wx, wy, 0x1e2024, true);
        }

        // Propeller: stopped blade at idle; spinning bright blur disc while running!
        let nose_u = fuse_len as f64 + 1.0;
        let (nx, ny) = rot(nose_u, 0.0);
        if spinning {
            let p_len = if big { 2.8 } else { 1.9 };
            let spin = self.prop_phase.sin() * p_len;
            let (p1x, p1y) = rot(nose_u + 0.2, -spin);
            let (p2x, p2y) = rot(nose_u + 0.2, spin);
            dot_line(
                p,
                p1x,
                p1y * 2.0,
                p2x,
                p2y * 2.0,
                mix(pal.strut, 0xffffff, 0.45),
            );
        } else {
            dot_line(p, nx, ny * 2.0 - 1.5, nx, ny * 2.0 + 1.5, 0x3b2f24);
        }

        // Crisp red/green night & waiting wingtip nav lamps (`p.lamp` exempt from sepia!)
        if d.night > 0.18 || d.wait > 0.1 {
            let (rx, ry) = rot(0.8, -wing_sep);
            let (gx, gy) = rot(0.8, wing_sep * 0.75);
            let blink = ((d.t as usize) / 8) % 2 == 0;
            p.lamp(rx, ry, if blink { 0xff4c42 } else { 0xcc2c24 });
            if big {
                p.lamp(gx, gy, if blink { 0x4cff82 } else { 0x22b858 });
            }
        }
    }

    fn draw_hangar_and_windsock(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        ground_y: f64,
        offset_x: f64,
    ) {
        let hx = 2.0 - offset_x;
        let hw = if p.w >= 36 { 8.0 } else { 5.0 };
        let hh = if p.h >= 12 { 4.0 } else { 2.0 };
        if hx + hw > 0.0 && hx < p.w as f64 {
            let hy = (ground_y - hh).max(0.0);
            p.rect(hx, hy, hw, hh, pal.hangar, false);
            // Curved corrugated roof
            p.rect(hx - 0.5, hy, hw + 1.0, 1.0, pal.silo, false);
            // Open hangar door shadow
            if hw >= 6.0 && hh >= 3.0 {
                p.rect(hx + 3.0, ground_y - 2.0, 3.0, 2.0, 0x161414, false);
            }
            // Warm exempt lamp window!
            let wx = (hx + 1.0).clamp(0.0, (p.w.saturating_sub(1)) as f64);
            let wy = (hy + 1.0).min((ground_y - 1.0).max(0.0));
            p.lamp(wx, wy, 0xffd272);
        }

        // Windsock pole on the right side of the strip (softly fluttering even at idle!)
        let px = (p.w as f64 * 0.84) - offset_x;
        if px >= 0.0 && px < p.w as f64 {
            let pole_h = if p.h >= 12 { 4.0 } else { 2.0 };
            let top_y = (ground_y - pole_h).max(0.0);
            dot_line(p, px, top_y * 2.0, px, ground_y * 2.0, pal.silo);
            let breeze = (d.t * (0.09 + self.flight * 0.35)).sin();
            let droop = lerp(1.2, 0.1, self.flight) + breeze * 0.35;
            p.set(px + 1.0, top_y + droop * 0.25, pal.wing_hi, true);
            p.set(px + 2.0, top_y + droop * 0.55, 0xf2f4f6, true);
        }

        // Night glowing amber runway flare pots along the strip edge!
        if d.night > 0.2 {
            let step = if p.w >= 36 { 8 } else { 6 };
            let mut fx = 3.0;
            while fx < p.w as f64 - 2.0 {
                let sx = fx - offset_x;
                if sx >= 0.0 && sx < p.w as f64 {
                    let flick = if ((d.t as usize + fx as usize) / 6) % 2 == 0 {
                        0xffb84a
                    } else {
                        0xe89228
                    };
                    p.lamp(sx, ground_y.min((p.h.saturating_sub(1)) as f64), flick);
                }
                fx += step as f64;
            }
        }
    }

    fn draw_trails(&self, p: &mut Painter, pal: &Pal) {
        // Companion wingmen faint colored smoke ribbons first
        for m in &self.crew.mates {
            let mc = companion_color(m.slot, m.seed);
            let ribbon = mix(mc, pal.smoke, 0.48);
            for &(tx, ty, age) in &self.wing_trails[m.slot % 4] {
                let col = if failed(Some(m)) {
                    pal.oil
                } else {
                    mix(ribbon, pal.sky_bot, clamp01(age / 26.0) * 0.65)
                };
                p.dot(tx, ty, col);
            }
        }

        // Primary hero skywriting braille smoke ribbon (or dark sputtering oil rings under Smoke!)
        for pt in &self.trail {
            let fade = clamp01(pt.age / pt.max_age.max(1.0));
            let base = if pt.oil { pal.oil } else { pal.smoke };
            let col = mix(base, pal.sky_bot, fade * 0.62);
            p.dot(pt.x, pt.y, col);
            if pt.oil && fade < 0.5 {
                p.dot(pt.x, pt.y - 1.0, col);
            }
        }
    }

    fn draw_wingmen(&self, p: &mut Painter, d: &PixelDials, tall: bool) {
        for m in &self.crew.mates {
            if m.here <= 0.05 {
                continue;
            }
            let (wx, wy) = self.wingman_pos(m, d.t, tall);
            let mc = companion_color(m.slot, m.seed);
            let col = if failed(Some(m)) {
                0x4a4e54
            } else if resting(Some(m)) {
                mix(mc, 0x353b44, 0.35)
            } else {
                mc
            };
            p.set(wx, wy, col, true);
            if tall {
                p.set(wx - 1.0, wy, mix(col, 0xffffff, 0.2), true);
                p.set(wx + 1.0, wy, mix(col, 0xffffff, 0.2), true);
                p.set(wx, wy + 1.0, col, true);
            } else {
                p.set(wx - 1.0, wy, col, true);
                let rock = if m.waiting {
                    (d.t * 0.4 + m.slot as f64).sin() * 0.6
                } else {
                    0.0
                };
                p.dot(wx, (wy - 0.6 + rock) * 2.0, mix(col, 0xffffff, 0.3));
            }
            if m.waiting && beckon(m, d.t) {
                p.lamp(wx, wy, 0xffe878);
            }
        }
    }

    fn wingman_pos(&self, m: &crate::flow::crew::Mate, t: f64, tall: bool) -> (f64, f64) {
        let rank = (m.slot / 2) as f64 + 1.0;
        let side = if m.slot % 2 == 0 { -1.0 } else { 1.0 };
        let leave_off = if finished(Some(m)) {
            (1.0 - m.here) * -10.0 // peel-off climb!
        } else if failed(Some(m)) {
            (1.0 - m.here) * 8.0 // sputtering oil drop!
        } else {
            (1.0 - m.here) * -12.0
        };
        let bob = if resting(Some(m)) {
            0.0
        } else {
            (t * 0.14 + m.seed * 9.0).sin() * 0.45
        };
        if tall {
            let bx = self.plane_x + side * (rank * 5.0);
            let by = self.plane_y + rank * 5.0 + leave_off + bob;
            (bx, by)
        } else {
            let spread_y = if self.h >= 12 { 2.2 } else { 1.1 };
            let bx = self.plane_x - rank * 5.5 + (1.0 - m.here) * -8.0;
            let by = (self.plane_y + side * rank * spread_y * self.flight + leave_off + bob)
                .clamp(0.5, (self.h as f64 - 1.5).max(0.5));
            (bx, by)
        }
    }

    fn render_band(&self, p: &mut Painter, d: &PixelDials, pal: &Pal, work: f64) {
        let w = p.w as f64;
        let h = p.h as f64;
        let ground_h = if p.h >= 16 {
            3.0
        } else if p.h >= 10 {
            2.0
        } else {
            1.0
        };
        let ground_y = (h - ground_h).max(2.0);
        let sky_u = ground_y.ceil() as usize;

        // 1. Sky gradient & night stars/moon
        for y in 0..sky_u.min(p.h) {
            let fy = y as f64 / ground_y.max(1.0);
            p.rect(
                0.0,
                y as f64,
                w,
                1.0,
                mix(pal.sky_top, pal.sky_bot, fy),
                false,
            );
        }
        if d.night > 0.08 {
            draw_night_sky(
                p,
                d.columns,
                d.rows,
                d.tall,
                sky_u,
                d.night,
                d.t,
                self.seed,
                true,
                self.k_smoke * 0.7,
            );
        }

        // 2. Layered parallax fluffy clouds (denser & freezing blue deck under Blue tint!)
        let n_clouds = if p.w >= 40 { 5 } else { 3 };
        let cloud_span = w + 18.0;
        for i in 0..n_clouds {
            let fi = i as f64;
            let raw = hash1(fi * 41.3 + self.seed) * cloud_span
                - self.cloud_x * (0.45 + (i % 2) as f64 * 0.35);
            let cx = raw.rem_euclid(cloud_span) - 9.0;
            let cy = lerp(
                1.2,
                (ground_y - 2.0).max(1.4),
                hash1(fi * 73.1 + self.seed) * 0.72,
            );
            let r = (2.2 + hash1(fi * 19.7) * if p.h >= 14 { 3.5 } else { 1.8 })
                * (1.0 + self.k_blue * 0.45);
            self.draw_cloud(p, pal, cx, cy, r);
        }
        if self.k_blue > 0.15 {
            // High-altitude freezing cloud deck along lower sky
            let deck_h = (ground_y * 0.32 * self.k_blue).max(1.0);
            let y0 = (ground_y - deck_h).floor().max(0.0) as usize;
            for y in y0..sky_u.min(p.h) {
                let fy = (y as f64 - (ground_y - deck_h)) / deck_h.max(1.0);
                for x in 0..p.w {
                    blend_px(
                        p,
                        x as f64,
                        y as f64,
                        pal.frost,
                        self.k_blue * fy * 0.42,
                        false,
                    );
                }
            }
        }

        // 3. Patchwork farms, tiny red barns & silos scrolling below (or calm airfield strip at idle!)
        for y in (ground_y as usize)..p.h {
            for x in 0..p.w {
                let col = if self.flight < 0.08 {
                    if y == ground_y as usize {
                        pal.runway
                    } else {
                        pal.grass
                    }
                } else {
                    let wx = (x as f64 + self.ground_x) / 9.0;
                    let patch = wx.floor() as i32 + (y as i32) * 3;
                    match patch.rem_euclid(4) {
                        0 => pal.wheat,
                        1 => pal.clover,
                        2 => pal.grass,
                        _ => pal.earth,
                    }
                };
                p.set(x as f64, y as f64, col, false);
            }
        }

        // Tiny passing barns, silos & illuminated night farmstead lights when flying
        if self.flight > 0.18 {
            let chunk_w = 22.0;
            let first = (self.ground_x / chunk_w).floor() as i32 - 1;
            for c in first..=(first + (w / chunk_w).ceil() as i32 + 2) {
                let sx = c as f64 * chunk_w - self.ground_x + 4.0;
                if sx < -3.0 || sx > w + 2.0 {
                    continue;
                }
                let kind = hash1(c as f64 * 17.3 + self.seed);
                if kind > 0.42 {
                    let by = (ground_y - 1.0).max(0.0);
                    p.set(sx, by, pal.barn, false);
                    p.set(sx + 1.0, by, pal.barn, false);
                    if kind > 0.70 {
                        p.set(sx + 2.0, by, pal.silo, false);
                    }
                    if d.night > 0.25 {
                        p.lamp(sx, by, 0xffd06a);
                    }
                }
            }
        }

        // Hangar & softly fluttering windsock (scrolls cleanly left on takeoff)
        if self.flight < 0.65 {
            self.draw_hangar_and_windsock(p, d, pal, ground_y, self.ground_x * 0.9);
        }

        // 4. Skywriting smoke ribbons & circular loop-the-loop trails
        self.draw_trails(p, pal);

        // 5. Companion V-formation wingmen
        self.draw_wingmen(p, d, false);

        // 6. Hero vintage stunt biplane
        let spinning = work > 0.01 || self.flight > 0.12;
        self.draw_biplane_sprite(
            p,
            d,
            pal,
            self.plane_x,
            self.plane_y,
            self.plane_ang,
            self.roll,
            spinning,
            p.w >= 34 && p.h >= 12,
        );
    }

    fn render_tall(&self, p: &mut Painter, d: &PixelDials, pal: &Pal, work: f64) {
        let w = p.w as f64;
        let h = p.h as f64;

        // Top-down / soaring canyon climb: patchwork river valley scrolling downward below!
        for y in 0..p.h {
            let fy = y as f64 / h.max(1.0);
            let sky_base = mix(pal.sky_top, pal.sky_bot, fy);
            for x in 0..p.w {
                let col = if self.flight > 0.15 {
                    let wy = ((y as f64 - self.ground_x) / 10.0).floor() as i32;
                    let wx = (x as f64 / 9.0).floor() as i32;
                    let field = match (wx + wy * 2).rem_euclid(4) {
                        0 => pal.wheat,
                        1 => pal.clover,
                        2 => pal.grass,
                        _ => pal.earth,
                    };
                    mix(sky_base, field, 0.55)
                } else if y as f64 >= h - 14.0 {
                    if (x as f64 - w * 0.5).abs() < w * 0.18 {
                        pal.runway
                    } else {
                        pal.grass
                    }
                } else {
                    sky_base
                };
                p.set(x as f64, y as f64, col, false);
            }
        }

        if d.night > 0.08 && self.flight < 0.5 {
            draw_night_sky(
                p,
                d.columns,
                d.rows,
                d.tall,
                (h - 14.0).max(2.0) as usize,
                d.night,
                d.t,
                self.seed,
                true,
                self.k_smoke * 0.7,
            );
        }

        // Flanking cloud canyon walls along left & right edges
        let n_puffs = 8;
        let span = h + 16.0;
        for i in 0..n_puffs {
            let fi = i as f64;
            let cy =
                (hash1(fi * 37.0 + self.seed) * span + self.cloud_x * 1.1).rem_euclid(span) - 8.0;
            let left = i % 2 == 0;
            let cx = if left { w * 0.10 } else { w * 0.90 };
            self.draw_cloud(p, pal, cx, cy, 4.5 + hash1(fi * 13.0) * 3.2);
        }

        // Vertical runway strip hangar, windsock & flare pots at bottom when parked
        if self.flight < 0.45 {
            let gy = h - 4.0;
            self.draw_hangar_and_windsock(p, d, pal, gy, 0.0);
        }

        self.draw_trails(p, pal);
        self.draw_wingmen(p, d, true);

        // Top-down climbing biplane rotated upward along its vertical Immelmann heading!
        let spinning = work > 0.01 || self.flight > 0.12;
        self.draw_biplane_sprite(
            p,
            d,
            pal,
            self.plane_x,
            self.plane_y,
            self.plane_ang,
            self.roll,
            spinning,
            p.w >= 26,
        );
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

impl Scene for Biplane {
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
        let wf = w as f64;
        let hf = h as f64;
        let dw = wf;
        let dh = (d.rows * 4) as f64;

        let work = work_factor(&self.ps.dials, d.level);
        self.crew
            .update(&self.ps.dials.agents, self.ps.dials.coverage_boost);
        self.k_smoke = ease_tint(self.k_smoke, d.tint == Tint::Smoke);
        self.k_blue = ease_tint(self.k_blue, d.tint == Tint::Blue);

        let rest = self.ps.dials.at_rest();
        self.flight = approach(
            self.flight,
            if rest { 0.0 } else { 1.0 },
            if rest { 0.06 } else { 0.055 },
        );

        let speed = if rest { 0.0 } else { 0.35 + work * 1.15 } * self.flight;
        if rest {
            // Very gentle cloud drift at rest; plane sits motionless on the strip
            self.cloud_x += 0.025;
            if self.flight < 0.05 {
                self.ground_x = approach(self.ground_x, 0.0, 0.08);
            }
            self.loop_active = false;
            self.loop_prog = 0.0;
        } else {
            self.ground_x += speed * 0.95;
            self.cloud_x += 0.14 + speed * 0.42;
            self.prop_phase = (self.prop_phase + 0.95 + work * 1.1) % TAU;
            self.maneuver_t += 0.06 + work * 0.09;
        }

        // Trigger thrilling inside loop-the-loops at high work (level ~9-10)!
        if !rest && work > 0.78 && self.flight > 0.85 {
            if self.loop_active {
                self.loop_prog += 0.13 + work * 0.07;
                if self.loop_prog >= TAU {
                    self.loop_prog = 0.0;
                    self.loop_active = false;
                    self.loop_cooldown = 18.0 + self.rng.f() * 20.0;
                }
            } else {
                self.loop_cooldown -= 1.0;
                if self.loop_cooldown <= 0.0 {
                    self.loop_active = true;
                    self.loop_prog = 0.0;
                }
            }
        } else if self.loop_active {
            self.loop_prog += 0.15;
            if self.loop_prog >= TAU {
                self.loop_active = false;
                self.loop_prog = 0.0;
            }
        }

        let ground_h = if h >= 16 {
            3.0
        } else if h >= 10 {
            2.0
        } else {
            1.0
        };
        let ground_y = (hf - ground_h).max(2.0);
        let sputter = if self.k_smoke > 0.2 && !rest {
            (d.t * 0.9).sin() * 0.25 * self.k_smoke
        } else {
            0.0
        };

        if d.tall {
            let base_x = wf * 0.5;
            let base_y = lerp(hf - 5.5, hf * 0.46, self.flight);
            if self.loop_active {
                let rx = (wf * 0.28).clamp(3.0, 12.0);
                let ry = (hf * 0.14).clamp(4.0, 14.0);
                let a = self.loop_prog;
                self.plane_x = base_x + a.sin() * rx;
                self.plane_y = base_y - (1.0 - a.cos()) * ry * 0.5;
                self.plane_ang = -PI * 0.5 + a;
                self.roll = a.sin() * 0.6;
            } else {
                let sway = if rest {
                    0.0
                } else {
                    self.maneuver_t.sin() * wf * 0.18 * (0.3 + work * 0.7)
                };
                self.plane_x = base_x + sway;
                self.plane_y = base_y + (self.maneuver_t * 1.4).cos() * 2.0 * self.flight;
                self.plane_ang = -PI * 0.5 + self.maneuver_t.cos() * 0.35 * self.flight + sputter;
                self.roll = self.maneuver_t.sin() * smoothstep(0.45, 0.9, work) * 0.85;
            }
        } else {
            let parked_x = (wf * 0.46).clamp(3.0, (wf - 3.0).max(3.0));
            let parked_y = (ground_y - 1.3).max(1.0);
            let cruise_x = (wf * 0.56).clamp(4.0, (wf - 4.0).max(4.0));
            let cruise_y = (ground_y * 0.48).clamp(1.6, (ground_y - 1.5).max(1.6));
            if self.loop_active {
                // Smooth inside loop-the-loop keeping circular smoke trail inside frame!
                let ry = (ground_y * 0.32).clamp(1.1, 7.5);
                let rx = (ry * 1.9).min((wf * 0.26).max(2.0));
                let cy = (ground_y * 0.50).clamp(ry + 1.0, (ground_y - ry - 0.8).max(ry + 1.0));
                let theta = self.loop_prog;
                self.plane_x = cruise_x + theta.sin() * rx;
                self.plane_y = (cy + theta.cos() * ry).clamp(1.0, (ground_y - 1.0).max(1.0));
                self.plane_ang = -theta;
                self.roll = 0.0;
            } else {
                let climb_wave = (self.maneuver_t * 0.85).sin()
                    * (ground_y * 0.16).min(3.5)
                    * (0.25 + work * 0.75)
                    * self.flight;
                self.plane_x = lerp(parked_x, cruise_x, self.flight)
                    + (self.maneuver_t * 0.45).cos() * (wf * 0.04) * self.flight;
                self.plane_y = lerp(parked_y, cruise_y + climb_wave, self.flight)
                    .clamp(1.0, (ground_y - 1.0).max(1.0));
                let pitch = if self.flight < 0.05 {
                    -0.12 // vintage taildragger parked slightly nose-up!
                } else {
                    (self.maneuver_t * 0.85).cos() * 0.24 * (0.3 + work * 0.7) * self.flight
                        + sputter
                };
                self.plane_ang = pitch;
                // Agile wing-rocks / barrel-roll tilt at level 8-9
                self.roll = if work > 0.62 && !rest {
                    (self.maneuver_t * 2.2).sin() * smoothstep(0.62, 0.92, work) * 1.25
                } else {
                    0.0
                };
            }
        }

        // Emit crisp braille skywriting smoke ribbon (scrolls slower during loops so the circle stays clear!)
        let scroll_dx = if d.tall {
            0.0
        } else if self.loop_active {
            -(0.14 + speed * 0.16)
        } else {
            -(0.45 + speed * 0.72)
        };
        let scroll_dy = if d.tall { 0.65 + speed * 1.05 } else { 0.0 };

        for pt in &mut self.trail {
            pt.x += scroll_dx;
            pt.y += scroll_dy + if pt.oil { -0.05 } else { 0.0 };
            pt.age += 1.0;
        }
        self.trail.retain(|pt| {
            pt.age < pt.max_age
                && pt.x >= -2.0
                && pt.x <= dw + 2.0
                && pt.y >= -2.0
                && pt.y <= dh + 2.0
        });

        if self.flight > 0.22 && !rest {
            let ca = self.plane_ang.cos();
            let sa = self.plane_ang.sin();
            let tail_x = self.plane_x - ca * 2.4;
            let tail_y = (self.plane_y - sa * 1.2) * 2.0;
            let is_oil = self.k_smoke > 0.25 && ((d.t as usize) % 3 == 0);
            if self.trail.len() < 110 {
                self.trail.push(TrailPt {
                    x: tail_x,
                    y: tail_y,
                    age: 0.0,
                    max_age: if self.loop_active {
                        62.0
                    } else {
                        32.0 + work * 24.0
                    },
                    oil: is_oil,
                });
            }
        }

        // Update companion wingmen faint smoke trails
        for wt in &mut self.wing_trails {
            for pt in wt.iter_mut() {
                pt.0 += scroll_dx;
                pt.1 += scroll_dy;
                pt.2 += 1.0;
            }
            wt.retain(|pt| pt.2 < 26.0 && pt.0 >= -1.0 && pt.1 <= dh + 1.0);
        }
        if self.flight > 0.25 && !rest && (d.t as usize) % 2 == 0 {
            let positions: Vec<(usize, f64, f64)> = self
                .crew
                .mates
                .iter()
                .filter(|m| m.here > 0.2 && !resting(Some(m)))
                .map(|m| {
                    let (wx, wy) = self.wingman_pos(m, d.t, d.tall);
                    (m.slot % 4, wx - if d.tall { 0.0 } else { 1.2 }, wy * 2.0)
                })
                .collect();
            for (slot, x, y) in positions {
                if self.wing_trails[slot].len() < 18 {
                    self.wing_trails[slot].push((x, y, 0.0));
                }
            }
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
