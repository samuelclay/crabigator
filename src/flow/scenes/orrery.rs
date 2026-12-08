//! Orrery: brass clockwork solar system with nested Keplerian ellipses,
//! tilted ringed hero planet, moons, parabolic braille comets, peak solar
//! flares and harmonic rings. Day renders a warm walnut-and-brass museum
//! astrolabe with toothed drive gears; night dissolves into an obsidian star
//! chart with faint constellation lines and luminous planetary tracks.

use std::f64::consts::{PI, TAU};

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, finished, resting, Crew};
use crate::flow::night::{NIGHT_HORIZON, NIGHT_ZENITH, STAR, STAR_DIM};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, clamp01, hash1, mix, noise1, smoothstep};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, blend_px, companion_color, custom_def, dot_line, dot_ring,
    ease_tint, hero_tint, lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("orrery", 68.0, |seed| Box::new(Orrery::new(seed)));

#[derive(Clone, Debug)]
struct Comet {
    t: f64,
    speed: f64,
    peri: f64,
    angle: f64,
    dir: f64,
}

#[derive(Clone, Debug)]
struct Meteor {
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    life: f64,
}

#[derive(Debug)]
struct Orrery {
    ps: PixelScene,
    seed: f64,
    rng: Rng,
    crew: Crew,
    orbit_t: f64,
    gear_t: f64,
    spin_k: f64,
    pulse_r: f64,
    k_smoke: f64,
    k_blue: f64,
    comet: Option<Comet>,
    comet_cd: f64,
    meteors: Vec<Meteor>,
}

struct Pal {
    bg_in: u32,
    bg_out: u32,
    brass: u32,
    brass_hi: u32,
    brass_dim: u32,
    orbit: u32,
    orbit_hero: u32,
    constel: u32,
    sun_core: u32,
    sun_glow: u32,
    mercury: u32,
    earth: u32,
    hero_body: u32,
    hero_ring: u32,
    outer: u32,
    comet: u32,
    haze: u32,
}

struct PlanetSpec {
    a: f64,
    ecc: f64,
    phase0: f64,
    omega: f64,
    size: f64,
    is_hero: bool,
    has_moon: bool,
}

const PLANETS: [PlanetSpec; 4] = [
    PlanetSpec {
        a: 0.28,
        ecc: 0.08,
        phase0: 0.9,
        omega: 0.095,
        size: 0.7,
        is_hero: false,
        has_moon: false,
    },
    PlanetSpec {
        a: 0.49,
        ecc: 0.04,
        phase0: 2.6,
        omega: 0.044,
        size: 1.0,
        is_hero: false,
        has_moon: true,
    },
    PlanetSpec {
        a: 0.73,
        ecc: 0.05,
        phase0: 0.25,
        omega: 0.025,
        size: 1.35,
        is_hero: true,
        has_moon: true,
    },
    PlanetSpec {
        a: 0.94,
        ecc: 0.07,
        phase0: 4.15,
        omega: 0.015,
        size: 0.95,
        is_hero: false,
        has_moon: false,
    },
];

impl Orrery {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 53.0 + 17.0),
            crew: Crew::new(4, 28.0, 36.0),
            orbit_t: seed * 1.4,
            gear_t: seed * 0.8,
            spin_k: 0.0,
            pulse_r: 0.0,
            k_smoke: 0.0,
            k_blue: 0.0,
            comet: None,
            comet_cd: 26.0,
            meteors: Vec::new(),
        }
    }

    fn palette(&self, d: &PixelDials) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let bg_hue = hue.map(|h| shift_hue(h, -36.0));
        let ring_hue = hue.map(|h| shift_hue(h, 28.0));
        let orbit_hue = hue.map(|h| shift_hue(h, 14.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;

        // Day = warm walnut-and-brass museum tabletop astrolabe;
        // Night = obsidian celestial star chart with glowing paths.
        let day_in = wash_tint(0x4a3322, bg_hue, 0.72, 0.09);
        let day_out = wash_tint(0x281a11, bg_hue, 0.70, 0.08);
        let night_in = wash_tint(mix(NIGHT_HORIZON, 0x101c34, 0.7), bg_hue, 0.56, 0.07);
        let night_out = wash_tint(NIGHT_ZENITH, bg_hue, 0.42, 0.05);

        let bg_in = apply_tints(mix(day_in, night_in, n), s, b, 0x454341, 0.75, 0.70);
        let bg_out = apply_tints(mix(day_out, night_out, n), s, b, 0x2b2a29, 0.75, 0.72);

        let brass_day = wash_tint(0xc69b49, orbit_hue, 0.42, 0.08);
        let brass_hi_day = wash_tint(0xf0ce7a, orbit_hue, 0.36, 0.07);
        let brass = apply_tints(mix(brass_day, 0x3b4e73, n), s, b, 0x736f68, 0.75, 0.65);
        let brass_hi = apply_tints(mix(brass_hi_day, 0x9ab8e8, n), s, b, 0x99948c, 0.70, 0.58);
        let brass_dim = apply_tints(mix(0x6e5128, 0x1e2c47, n), s, b, 0x4e4b47, 0.78, 0.68);

        let orbit_day = wash_tint(0x8c7046, orbit_hue, 0.52, 0.07);
        let orbit_night = wash_tint(0x4e6691, orbit_hue, 0.58, 0.09);
        let orbit = apply_tints(mix(orbit_day, orbit_night, n), s, b, 0x646260, 0.74, 0.64);

        let hero_orb_nat = mix(0xe5b85c, 0x7ee0ff, n);
        let orbit_hero = apply_tints(
            hero_tint(hero_orb_nat, hue, 0.19),
            s,
            b,
            0x8a8782,
            0.76,
            0.58,
        );
        let constel = apply_tints(
            wash_tint(0x283a5c, bg_hue, 0.50, 0.06),
            s,
            b,
            0x4d4e50,
            0.75,
            0.55,
        );

        // Sun shifts to blazing Rigel-blue supergiant on Blue tint.
        let sun_core = if b > 0.01 {
            mix(0xfff0a3, 0xd4f4ff, b * 0.90)
        } else {
            mix(0xffe27a, 0xfff3b8, n * 0.5)
        };
        let sun_glow_nat = if b > 0.01 {
            mix(0xffa732, 0x4dbbff, b * 0.95)
        } else {
            mix(0xffa732, 0xffc65c, n * 0.4)
        };
        let sun_glow = apply_tints(
            wash_tint(sun_glow_nat, hue, 0.30, 0.10),
            s,
            b,
            0x9c8b70,
            0.68,
            0.75,
        );

        let mercury = apply_tints(
            mix(0xcbb69e, 0xdde3ee, n * 0.45),
            s,
            b,
            0x8a8784,
            0.75,
            0.55,
        );
        let earth = apply_tints(
            wash_tint(0x4a9ee0, bg_hue, 0.48, 0.12),
            s,
            b,
            0x6f757a,
            0.78,
            0.60,
        );
        let outer = apply_tints(
            wash_tint(0xd96443, ring_hue, 0.56, 0.14),
            s,
            b,
            0x7a7470,
            0.78,
            0.60,
        );

        let hero_body = apply_tints(hero_tint(0xeb9c44, hue, 0.21), s, b, 0x8d8983, 0.80, 0.62);
        let hero_ring = apply_tints(
            hero_tint(mix(0xf7e1a4, 0xe8f4ff, n * 0.4), ring_hue, 0.17),
            s,
            b,
            0xb0ada6,
            0.78,
            0.55,
        );
        let comet = apply_tints(hero_tint(0xffe8a8, hue, 0.18), s, b, 0xaaa8a4, 0.78, 0.48);

        Pal {
            bg_in,
            bg_out,
            brass,
            brass_hi,
            brass_dim,
            orbit,
            orbit_hero,
            constel,
            sun_core,
            sun_glow,
            mercury,
            earth,
            hero_body,
            hero_ring,
            outer,
            comet,
            haze: 0x6e6a64,
        }
    }

    fn draw_ellipse_dots(
        p: &mut Painter,
        center: (f64, f64),
        radii: (f64, f64),
        ecc_off: f64,
        color: u32,
        dashed: bool,
    ) {
        let (cx, cy_dot) = center;
        let (rx, ry_dot) = radii;
        let perim = PI
            * (3.0 * (rx + ry_dot) - ((3.0 * rx + ry_dot) * (rx + 3.0 * ry_dot)).max(0.0).sqrt());
        let steps = (perim * 1.15).ceil().clamp(16.0, 140.0) as usize;
        for i in 0..steps {
            if dashed && i % 3 == 2 {
                continue;
            }
            let a = (i as f64 / steps as f64) * TAU;
            let x = cx + ecc_off + a.cos() * rx;
            let y = cy_dot + a.sin() * ry_dot;
            p.dot(x, y, color);
        }
    }

    fn draw_gear(
        p: &mut Painter,
        center: (f64, f64),
        r: f64,
        teeth: usize,
        ang: f64,
        colors: (u32, u32),
    ) {
        let (cx, cy) = center;
        let (col, hi) = colors;
        let ry = (r * 0.52).max(0.8);
        let x0 = (cx - r - 1.5).floor().max(0.0) as usize;
        let x1 = ((cx + r + 1.5).ceil() as usize).min(p.w);
        let y0 = (cy - ry - 1.0).floor().max(0.0) as usize;
        let y1 = ((cy + ry + 1.0).ceil() as usize).min(p.h);
        for y in y0..y1 {
            let dy = (y as f64 + 0.5 - cy) / ry;
            for x in x0..x1 {
                let dx = (x as f64 + 0.5 - cx) / r.max(0.5);
                let dist = (dx * dx + dy * dy).sqrt();
                let theta = dy.atan2(dx) + ang;
                let tooth = if (theta * teeth as f64).cos() > 0.2 {
                    0.14
                } else {
                    0.0
                };
                if dist <= 1.0 + tooth && dist >= 0.45 {
                    let c = if dist > 0.88 { hi } else { col };
                    blend_px(p, x as f64, y as f64, c, 0.55, false);
                } else if dist < 0.24 {
                    blend_px(p, x as f64, y as f64, hi, 0.65, false);
                }
            }
        }
    }

    fn draw_planet(&self, p: &mut Painter, pos: (f64, f64), idx: usize, pal: &Pal, d: &PixelDials) {
        let (px, py) = pos;
        let spec = &PLANETS[idx];
        let color = match idx {
            0 => pal.mercury,
            1 => pal.earth,
            2 => pal.hero_body,
            _ => pal.outer,
        };
        let ring_col = pal.hero_ring;
        let w = p.w as f64;
        let h = p.h as f64;
        let orbit_t = self.orbit_t;
        let night = d.night;
        let blue = self.k_blue;
        let big = w >= 42.0 && h >= 14.0;
        let r = if big {
            spec.size
        } else {
            (spec.size * 0.65).max(0.45)
        };

        if spec.is_hero {
            // Back half of tilted ring
            let ring_rx = (r * 2.25).clamp(1.6, 5.0);
            let ring_ry = (r * 0.55).clamp(0.45, 1.4);
            let tilt = -0.28_f64;
            let (ct, st) = (tilt.cos(), tilt.sin());
            let steps = 14usize;
            for i in 0..=steps {
                let a = PI + (i as f64 / steps as f64) * PI;
                let lx = a.cos() * ring_rx;
                let ly = a.sin() * ring_ry;
                let rx = px + lx * ct - ly * st;
                let ry = py * 2.0 + (lx * st + ly * ct) * 1.4;
                p.dot(rx, ry, mix(ring_col, 0x99d8ff, blue * 0.45));
            }
        }

        // Planet body disk (aspect-corrected visually round)
        if r >= 0.95 {
            let rx = r;
            let ry = (r * 0.52).max(0.5);
            let x0 = (px - rx).floor().max(0.0) as usize;
            let x1 = ((px + rx).ceil() as usize).min(p.w);
            let y0 = (py - ry).floor().max(0.0) as usize;
            let y1 = ((py + ry).ceil() as usize).min(p.h);
            for y in y0..y1 {
                let dy = (y as f64 + 0.5 - py) / ry;
                for x in x0..x1 {
                    let dx = (x as f64 + 0.5 - px) / rx;
                    if dx * dx + dy * dy <= 1.15 {
                        let lit = if dx < 0.0 && dy < 0.1 {
                            mix(color, 0xffffff, 0.28)
                        } else if dx > 0.35 {
                            mix(color, 0x090b14, 0.36)
                        } else {
                            color
                        };
                        p.set(x as f64, y as f64, lit, true);
                    }
                }
            }
        } else {
            p.set(px, py, color, true);
        }

        if spec.is_hero {
            // Crisp quadrant ring ears on tiny/medium boxes so ringed silhouette pops even at 15x4!
            if !big {
                p.set(px - 1.0, py, ring_col, true);
                p.set(px + 1.0, py, ring_col, true);
                p.set(px, py, color, true);
            } else {
                let ring_rx = (r * 2.25).clamp(1.6, 5.0);
                let ring_ry = (r * 0.55).clamp(0.45, 1.4);
                let tilt = -0.28_f64;
                let (ct, st) = (tilt.cos(), tilt.sin());
                let steps = 14usize;
                for i in 0..=steps {
                    let a = (i as f64 / steps as f64) * PI;
                    let lx = a.cos() * ring_rx;
                    let ly = a.sin() * ring_ry;
                    let rx = px + lx * ct - ly * st;
                    let ry = py * 2.0 + (lx * st + ly * ct) * 1.4;
                    p.dot(rx, ry, mix(ring_col, 0xffffff, night * 0.25));
                }
            }
            // Keep hero planet softly glowing on waiting sepia
            p.lamp(px, py, mix(color, 0xfff5d6, 0.18));
        }

        // Tiny orbiting moon
        if spec.has_moon && w >= 30.0 && h >= 10.0 {
            let ma = orbit_t * (if spec.is_hero { 0.18 } else { 0.24 }) + spec.phase0 * 3.0;
            let mr = if spec.is_hero {
                r * 2.5 + 0.9
            } else {
                r * 1.9 + 0.8
            };
            let mx = px + ma.cos() * mr;
            let my = py * 2.0 + ma.sin() * (mr * 0.55);
            p.dot(mx, my, mix(0xd9d4c7, 0xf2f6ff, night));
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
        let cy = if d.tall { h * 0.48 } else { h * 0.47 };

        // 1. Radial tabletop walnut (day) <-> obsidian star-chart (night) backdrop
        let rad_x = (w * 0.62).max(1.0);
        let rad_y = (h * 0.62).max(1.0);
        for y in 0..p.h {
            let dy = (y as f64 + 0.5 - cy) / rad_y;
            for x in 0..p.w {
                let dx = (x as f64 + 0.5 - cx) / rad_x;
                let dist = clamp01((dx * dx + dy * dy).sqrt());
                let mut col = mix(pal.bg_in, pal.bg_out, dist.powf(0.85));
                // Subtle wood-grain sheen in day museum mode
                if d.night < 0.75 {
                    let grain =
                        (noise1(x as f64 * 0.08 + y as f64 * 0.75, self.seed + 3.0) - 0.5) * 0.14;
                    if grain > 0.0 {
                        col = mix(col, pal.brass_dim, grain * (1.0 - d.night));
                    }
                }
                p.set(x as f64, y as f64, col, false);
            }
        }

        // 2. Day: faint toothed clockwork brass drive gears under the ecliptic base
        if d.night < 0.78 && !d.tall && h >= 10.0 {
            let day_k = 1.0 - d.night;
            let gc = mix(pal.bg_out, pal.brass_dim, day_k);
            let gh = mix(pal.bg_out, pal.brass, day_k * 0.85);
            Self::draw_gear(
                p,
                (w * 0.24, h * 0.90),
                (h * 0.34).clamp(2.2, 6.5),
                8,
                self.gear_t,
                (gc, gh),
            );
            Self::draw_gear(
                p,
                (w * 0.50, h * 0.96),
                (h * 0.42).clamp(2.8, 8.0),
                10,
                -self.gear_t * 0.8 + 0.3,
                (gc, gh),
            );
            Self::draw_gear(
                p,
                (w * 0.76, h * 0.90),
                (h * 0.34).clamp(2.2, 6.5),
                8,
                self.gear_t,
                (gc, gh),
            );
        }

        // 3. Night: starfield + faint constellation geometry lines
        if d.night > 0.08 {
            let n_stars = ((d.columns * d.rows) / 8).clamp(5, 56);
            let mut pts = Vec::new();
            for i in 0..n_stars {
                let fi = i as f64;
                let sx = hash1(fi * 37.3 + self.seed * 2.1) * p.dw as f64;
                let sy = hash1(fi * 61.9 + self.seed * 5.7) * p.dh as f64;
                if i < 10 {
                    pts.push((sx, sy));
                }
                let tw = 0.5 + 0.5 * (d.t * (0.04 + hash1(fi * 19.0) * 0.05) + fi * 2.4).sin();
                let base = if i % 4 == 0 && tw > 0.65 {
                    STAR
                } else {
                    STAR_DIM
                };
                p.dot(
                    sx,
                    sy,
                    mix(pal.bg_out, base, d.night * tw * (1.0 - self.k_smoke * 0.6)),
                );
            }
            if d.night > 0.30 && w >= 28.0 && self.k_smoke < 0.7 {
                for i in 0..pts.len().saturating_sub(1) {
                    let (x0, y0) = pts[i];
                    let (x1, y1) = pts[i + 1];
                    let dist = ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt();
                    if dist > 4.0 && dist < (p.dw as f64 * 0.38).max(12.0) {
                        dot_line(
                            p,
                            x0,
                            y0,
                            x1,
                            y1,
                            mix(pal.bg_out, pal.constel, d.night * 0.75),
                        );
                    }
                }
            }
        }

        // Orbit scale: band = 3/4 flattened tilted ecliptic; tall = visually circular top-down star map
        let max_rx = if d.tall {
            (w * 0.42).min(h * 0.34 * 1.9).max(3.5)
        } else {
            (w * 0.43).clamp(4.0, 90.0)
        };
        let max_ry = if d.tall {
            (max_rx * 0.50).min(h * 0.34).max(2.0)
        } else {
            (h * 0.40).min(max_rx * 0.42).max(1.8)
        };

        // 4. Outer brass astrolabe dial ring & cardinal ticks (tall mode + medium day bands)
        if d.tall {
            let dial_r = (max_rx * 1.07).min(w * 0.47);
            dot_ring(p, cx, cy * 2.0, dial_r, pal.brass);
            for k in 0..12 {
                let a = (k as f64 / 12.0) * TAU;
                let inner = if k % 3 == 0 {
                    dial_r - 2.0
                } else {
                    dial_r - 1.0
                };
                dot_line(
                    p,
                    cx + a.cos() * inner,
                    cy * 2.0 + a.sin() * inner,
                    cx + a.cos() * (dial_r + 0.6),
                    cy * 2.0 + a.sin() * (dial_r + 0.6),
                    pal.brass_hi,
                );
            }
            // Mini moon-phase bar at bottom of tall star map
            if h >= 28.0 {
                let bar_y = (h * 0.90).min(h - 3.0);
                for ph in 0..5 {
                    let bx = lerp(w * 0.18, w * 0.82, ph as f64 / 4.0);
                    let lit_frac = match ph {
                        0 => 0.15,
                        1 => 0.45,
                        2 => 1.0,
                        3 => 0.55,
                        _ => 0.2,
                    };
                    let mc = mix(pal.brass_dim, mix(0xf0e8cc, 0xdfeaff, d.night), lit_frac);
                    p.set(bx, bar_y, mc, true);
                    if ph == 2 {
                        p.set(bx - 1.0, bar_y, mix(pal.brass_dim, mc, 0.7), true);
                        p.set(bx + 1.0, bar_y, mix(pal.brass_dim, mc, 0.7), true);
                    }
                }
            }
        } else if w >= 24.0 && h >= 8.0 {
            // Subtle corner brass pins for tabletop instrument frame
            let pin = mix(pal.brass, pal.constel, d.night);
            p.set(0.0, 0.0, pin, false);
            p.set(w - 1.0, 0.0, pin, false);
            p.set(0.0, h - 1.0, pin, false);
            p.set(w - 1.0, h - 1.0, pin, false);
        }

        // 5. Delicate braille Keplerian orbital ellipses
        for spec in &PLANETS {
            if w < 20.0 && spec.a > 0.85 {
                continue;
            }
            let rx = max_rx * spec.a;
            let ry_dot = max_ry * spec.a * 2.0;
            let ecc_off = rx * spec.ecc;
            let col = if spec.is_hero {
                mix(pal.orbit, pal.orbit_hero, 0.55 + work * 0.45)
            } else {
                pal.orbit
            };
            Self::draw_ellipse_dots(
                p,
                (cx, cy * 2.0),
                (rx, ry_dot),
                ecc_off,
                col,
                !spec.is_hero && w >= 32.0,
            );
        }

        // 6. Harmonic resonance pulse rings at high work (levels 8-10)
        if work > 0.68 {
            let hk = smoothstep(0.68, 1.0, work);
            let r_norm = self.pulse_r;
            let alpha = (1.0 - r_norm) * hk;
            if alpha > 0.05 {
                let col = mix(pal.bg_in, pal.orbit_hero, alpha * 0.85);
                Self::draw_ellipse_dots(
                    p,
                    (cx, cy * 2.0),
                    (max_rx * r_norm, max_ry * r_norm * 2.0),
                    0.0,
                    col,
                    true,
                );
            }
        }

        // Compute planet positions + split behind/in-front of sun for crisp 3D depth
        let mut behind = Vec::new();
        let mut front = Vec::new();
        for (idx, spec) in PLANETS.iter().enumerate() {
            if w < 20.0 && spec.a > 0.85 {
                continue;
            }
            let m_anom = spec.phase0 + self.seed * (idx as f64 + 1.0) + self.orbit_t * spec.omega;
            // First-order Kepler equation approximation for authentic perihelion speedup
            let ang = m_anom + 2.0 * spec.ecc * m_anom.sin();
            let rx = max_rx * spec.a;
            let ry = max_ry * spec.a;
            let px = cx + rx * spec.ecc + ang.cos() * rx;
            let py = cy + ang.sin() * ry;
            // Fading orbital wake arc when busy
            if self.spin_k > 0.25 && w >= 24.0 {
                let wake_col = if spec.is_hero {
                    pal.orbit_hero
                } else {
                    pal.brass_hi
                };
                for k in 1..=3 {
                    let wa = ang - k as f64 * (0.09 + work * 0.08);
                    let wx = cx + rx * spec.ecc + wa.cos() * rx;
                    let wy = (cy + wa.sin() * ry) * 2.0;
                    p.dot(
                        wx,
                        wy,
                        mix(pal.bg_in, wake_col, (1.0 - k as f64 * 0.28) * self.spin_k),
                    );
                }
            }
            if ang.sin() < 0.0 {
                behind.push((idx, px, py));
            } else {
                front.push((idx, px, py));
            }
        }

        // 7. Far-side planets
        for &(idx, px, py) in &behind {
            self.draw_planet(p, (px, py), idx, &pal, d);
        }

        // 8. Central golden sun (dim warm shimmer at rest, blazing flares at peak, eclipse under Smoke)
        let shimmer = 0.88 + 0.12 * (d.t * 0.09 + self.seed).sin();
        let sun_glow_r = (w.min(h * 2.0) * (0.14 + work * 0.14)).clamp(2.2, 11.0);
        soft_orb(
            p,
            cx,
            cy,
            sun_glow_r,
            pal.sun_glow,
            (0.28 + work * 0.42 + d.night * 0.15) * shimmer * (1.0 - self.k_smoke * 0.45),
            true,
        );

        // Peak solar flare tendrils licking outward
        if work > 0.66 && w >= 24.0 {
            let fk = smoothstep(0.66, 1.0, work);
            let flares = 6usize;
            for i in 0..flares {
                let fi = i as f64;
                let a = fi * (TAU / flares as f64) + d.t * 0.045;
                let len = (2.0 + fk * 4.5) * (0.65 + 0.35 * (d.t * 0.24 + fi * 2.1).sin());
                dot_line(
                    p,
                    cx + a.cos() * 1.4,
                    cy * 2.0 + a.sin() * 1.4,
                    cx + a.cos() * len,
                    cy * 2.0 + a.sin() * len,
                    mix(pal.sun_glow, pal.sun_core, fk * 0.6),
                );
            }
        }

        let sun_r = if w >= 40.0 && h >= 14.0 {
            1.7 + work * 0.45
        } else {
            1.0 + work * 0.2
        };
        let sun_ry = (sun_r * 0.52).max(0.55);
        let sx0 = (cx - sun_r).floor().max(0.0) as usize;
        let sx1 = ((cx + sun_r).ceil() as usize).min(p.w);
        let sy0 = (cy - sun_ry).floor().max(0.0) as usize;
        let sy1 = ((cy + sun_ry).ceil() as usize).min(p.h);
        for y in sy0..sy1 {
            let dy = (y as f64 + 0.5 - cy) / sun_ry;
            for x in sx0..sx1 {
                let dx = (x as f64 + 0.5 - cx) / sun_r;
                let dist = (dx * dx + dy * dy).sqrt();
                if dist <= 1.05 {
                    let c = if self.k_smoke > 0.52 && dist < 0.65 {
                        // Solar eclipse occulting disk during Smoke haze!
                        mix(pal.sun_glow, 0x161414, (self.k_smoke - 0.52) * 2.0)
                    } else if dist < 0.55 {
                        pal.sun_core
                    } else {
                        mix(pal.sun_core, pal.sun_glow, (dist - 0.55) / 0.5)
                    };
                    p.set(x as f64, y as f64, c, true);
                }
            }
        }
        p.lamp(
            cx,
            cy,
            if self.k_smoke > 0.65 {
                pal.sun_glow
            } else {
                pal.sun_core
            },
        );

        // 9. Near-side planets
        for &(idx, px, py) in &front {
            self.draw_planet(p, (px, py), idx, &pal, d);
        }

        // 10. Companion inclined orbiting satellites / brass probes (Crew)
        for m in &self.crew.mates {
            let incl = (m.slot as f64 * 0.55 - 0.85) * 0.85;
            let (ci, si) = (incl.cos(), incl.sin());
            let r_base = max_rx * (0.38 + m.slot as f64 * 0.14);
            let r_mul = if finished(Some(m)) {
                // Clean slingshot escape outward!
                1.0 + (1.0 - m.here) * 1.4
            } else {
                lerp(1.45, 1.0, m.here)
            };
            let rx = r_base * r_mul;
            let ry = (r_base * if d.tall { 0.42 } else { 0.30 }) * r_mul;
            let ang = if resting(Some(m)) || self.ps.dials.at_rest() {
                m.seed * TAU
            } else {
                m.seed * TAU + self.orbit_t * (0.048 + m.busy * 0.045)
            };
            let lx = ang.cos() * rx;
            let ly = ang.sin() * ry;
            let sx = cx + lx * ci - ly * si;
            let sy = cy + (lx * si * 0.45 + ly * ci);
            if sx < 0.0 || sx >= w || sy < 0.0 || sy >= h {
                continue;
            }
            let mc = companion_color(m.slot, m.seed);
            // Tiny trail dots when working
            if !resting(Some(m)) && !self.ps.dials.at_rest() {
                for k in 1..=2 {
                    let ta = ang - k as f64 * 0.16;
                    let tlx = ta.cos() * rx;
                    let tly = ta.sin() * ry;
                    p.dot(
                        cx + tlx * ci - tly * si,
                        (cy + tlx * si * 0.45 + tly * ci) * 2.0,
                        mix(pal.bg_in, mc, 0.7 - k as f64 * 0.25),
                    );
                }
            }
            p.set(sx, sy, mc, true);
            if m.waiting && beckon(m, d.t) {
                p.lamp(sx, sy, 0xffe26a);
                dot_ring(p, sx, sy * 2.0, 2.0, 0xffe26a);
            }
            if failed(Some(m)) {
                p.dot(sx + 1.0, sy * 2.0 - 1.0, 0x7b7d80);
                p.dot(sx - 1.0, sy * 2.0 + 1.0, 0x5c5e60);
            }
        }

        // 11. Fanning parabolic braille comet
        if let Some(cm) = &self.comet {
            let (ca, sa) = (cm.angle.cos(), cm.angle.sin());
            let scale = max_rx * 0.72;
            let eval = |u: f64| -> (f64, f64) {
                let lx = (cm.peri - u * u * 0.65) * scale;
                let ly = u * cm.dir * scale * 0.72;
                let rx = cx + lx * ca - ly * sa;
                let ry = cy * 2.0 + (lx * sa + ly * ca) * if d.tall { 1.0 } else { 0.58 };
                (rx, ry)
            };
            let (hx, hy) = eval(cm.t);
            for k in (1..=8).rev() {
                let (tx, ty) = eval(cm.t - k as f64 * 0.085);
                let fade = 1.0 - k as f64 / 9.0;
                let tc = mix(pal.bg_in, pal.comet, fade * 0.9);
                p.dot(tx, ty, tc);
                if k >= 3 {
                    let spread = (k as f64 - 2.0) * 0.22;
                    p.dot(tx, ty - spread, mix(pal.bg_in, pal.comet, fade * 0.45));
                    p.dot(tx, ty + spread, mix(pal.bg_in, pal.comet, fade * 0.45));
                }
            }
            p.dot(hx, hy, 0xffffff);
            if hx >= 0.0 && hx < w && hy * 0.5 >= 0.0 && hy * 0.5 < h {
                add_px(p, hx, hy * 0.5, pal.comet, 0.55);
            }
        }

        // 12. Peak meteor shower streaks
        for mt in &self.meteors {
            let mx = mt.x * p.dw as f64;
            let my = mt.y * p.dh as f64;
            let tx = mx - mt.vx * p.dw as f64 * 2.5;
            let ty = my - mt.vy * p.dh as f64 * 2.5;
            let col = mix(pal.bg_in, pal.comet, clamp01(mt.life * 1.4));
            dot_line(p, tx, ty, mx, my, col);
        }

        // 13. Dusty asteroid haze under Smoke tint
        if self.k_smoke > 0.05 {
            for y in 0..p.h {
                for x in 0..p.w {
                    let n = noise1(
                        x as f64 * 0.14 + d.t * 0.015 + y as f64 * 0.5,
                        self.seed + 99.0,
                    );
                    blend_px(
                        p,
                        x as f64,
                        y as f64,
                        pal.haze,
                        self.k_smoke * (0.18 + 0.28 * n),
                        false,
                    );
                }
            }
        }
    }
}

impl Scene for Orrery {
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
        let target_spin = if rest { 0.0 } else { 0.32 + work * 0.68 };
        self.spin_k = approach(self.spin_k, target_spin, 0.06);

        if self.spin_k > 0.005 {
            let step_sz = self.spin_k * (0.45 + work * 2.2);
            self.orbit_t += step_sz;
            self.gear_t += step_sz * 0.075;
        }
        if work > 0.68 {
            self.pulse_r = (self.pulse_r + 0.018 + (work - 0.68) * 0.03) % 1.0;
        } else {
            self.pulse_r = 0.0;
        }

        // Parabolic comet traversal
        if let Some(cm) = &mut self.comet {
            cm.t += cm.speed * (0.5 + self.spin_k * 0.8);
            if cm.t > 2.3 {
                self.comet = None;
            }
        } else if !rest && work > 0.28 {
            self.comet_cd -= 0.5 + work * 1.4;
            if self.comet_cd <= 0.0 {
                self.comet = Some(Comet {
                    t: -2.1,
                    speed: 0.045 + work * 0.045,
                    peri: 0.30 + self.rng.f() * 0.35,
                    angle: self.rng.f() * TAU,
                    dir: if self.rng.f() > 0.5 { 1.0 } else { -1.0 },
                });
                self.comet_cd = 26.0 + self.rng.f() * 48.0 * (1.1 - work);
            }
        } else {
            self.comet_cd = self.comet_cd.min(28.0);
        }

        // Peak meteor shower streaks
        if !rest && work > 0.80 && self.meteors.len() < 8 && self.rng.f() < (work - 0.75) * 0.75 {
            self.meteors.push(Meteor {
                x: self.rng.f() * 0.85,
                y: self.rng.f() * 0.35,
                vx: 0.032 + self.rng.f() * 0.025,
                vy: 0.022 + self.rng.f() * 0.020,
                life: 0.85 + self.rng.f() * 0.35,
            });
        }
        for mt in &mut self.meteors {
            mt.x += mt.vx;
            mt.y += mt.vy;
            mt.life -= 0.08;
        }
        self.meteors
            .retain(|mt| mt.life > 0.0 && mt.x <= 1.1 && mt.y <= 1.1);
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
