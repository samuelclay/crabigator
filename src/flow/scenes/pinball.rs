//! Pinball: miniature retro arcade table with real 2D velocity, gravity,
//! pop-bumper bounce physics, expanding flash rings, snapping flippers, and
//! multiball jackpots at peak load. Day renders a warm 1960s wood-rail parlor
//! cabinet; night turns into a pitch-black neon arcade blackroom.

use std::f64::consts::TAU;

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, resting, Crew};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, clamp01, mix, noise1};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, blend_px, companion_color, custom_def, dot_line, dot_ring,
    ease_tint, hero_tint, lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("pinball", 315.0, |seed| Box::new(Pinball::new(seed)));

#[derive(Clone, Debug)]
struct Ball {
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    trail: [(f64, f64); 3],
    active: bool,
    color: Option<u32>,
}

impl Ball {
    fn parked() -> Self {
        let pos = (0.91, 0.80);
        Self {
            x: pos.0,
            y: pos.1,
            vx: 0.0,
            vy: 0.0,
            trail: [pos; 3],
            active: false,
            color: None,
        }
    }

    fn push_trail(&mut self) {
        self.trail[2] = self.trail[1];
        self.trail[1] = self.trail[0];
        self.trail[0] = (self.x, self.y);
    }

    fn reset_trail(&mut self) {
        self.trail = [(self.x, self.y); 3];
    }
}

#[derive(Clone, Copy, Debug)]
struct Bumper {
    x: f64,
    y: f64,
    r: f64,
    flash: f64,
}

#[derive(Clone, Debug)]
struct Spark {
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    life: f64,
    col: u32,
}

#[derive(Debug)]
struct Pinball {
    ps: PixelScene,
    seed: f64,
    rng: Rng,
    crew: Crew,
    balls: [Ball; 3],
    mate_balls: [Ball; 4],
    bumpers: [Bumper; 3],
    sparks: Vec<Spark>,
    flip_l: f64,
    flip_r: f64,
    flip_l_t: f64,
    flip_r_t: f64,
    chase_t: f64,
    smoke_t: f64,
    k_smoke: f64,
    k_blue: f64,
    was_rest: bool,
}

struct Pal {
    field_top: u32,
    field_bot: u32,
    field_lane: u32,
    wood_rail: u32,
    wood_hi: u32,
    neon_rail: u32,
    neon_alt: u32,
    bumper_a: u32,
    bumper_b: u32,
    bumper_hi: u32,
    jewel_warm: u32,
    flipper: u32,
    chrome: u32,
    trail: u32,
    glass: u32,
    smoke: u32,
}

struct TableCtx<'a> {
    bumpers: &'a mut [Bumper; 3],
    sparks: &'a mut Vec<Spark>,
    rng: &'a mut Rng,
    flip_l_t: &'a mut f64,
    flip_r_t: &'a mut f64,
    tilt: bool,
    aspect_x: f64,
}

impl Pinball {
    fn new(seed: f64) -> Self {
        let mate_balls = [
            Ball::parked(),
            Ball::parked(),
            Ball::parked(),
            Ball::parked(),
        ];
        Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 61.0 + 23.0),
            crew: Crew::new(4, 24.0, 32.0),
            balls: [Ball::parked(), Ball::parked(), Ball::parked()],
            mate_balls,
            bumpers: [
                Bumper {
                    x: 0.30,
                    y: 0.31,
                    r: 0.095,
                    flash: 0.0,
                },
                Bumper {
                    x: 0.64,
                    y: 0.31,
                    r: 0.095,
                    flash: 0.0,
                },
                Bumper {
                    x: 0.47,
                    y: 0.51,
                    r: 0.095,
                    flash: 0.0,
                },
            ],
            sparks: Vec::new(),
            flip_l: 0.0,
            flip_r: 0.0,
            flip_l_t: 0.0,
            flip_r_t: 0.0,
            chase_t: seed * 2.5,
            smoke_t: seed * 3.1,
            k_smoke: 0.0,
            k_blue: 0.0,
            was_rest: true,
        }
    }

    fn palette(&self, d: &PixelDials) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let field_hue = hue.map(|h| shift_hue(h, -38.0));
        let alt_hue = hue.map(|h| shift_hue(h, 48.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;

        // Day = warm sunlit 1960s cherry-and-teal wood-rail parlor table
        // (distinct from both 305 violet and 85 gold!).
        // Night = pitch-black arcade room where neon rails & chrome pop.
        let day_top = wash_tint(0x28566b, field_hue, 0.72, 0.11);
        let day_bot = wash_tint(0x1b3a4a, field_hue, 0.70, 0.10);
        let night_top = wash_tint(0x090814, field_hue, 0.56, 0.07);
        let night_bot = wash_tint(0x04040a, field_hue, 0.48, 0.05);

        let field_top = apply_tints(mix(day_top, night_top, n), s, b, 0x3a3d42, 0.80, 0.72);
        let field_bot = apply_tints(mix(day_bot, night_bot, n), s, b, 0x26282c, 0.80, 0.74);
        let field_lane = apply_tints(
            mix(
                wash_tint(0x3a7085, field_hue, 0.66, 0.11),
                wash_tint(0x14172b, field_hue, 0.55, 0.08),
                n,
            ),
            s,
            b,
            0x45484d,
            0.78,
            0.68,
        );

        let wood_rail = apply_tints(mix(0x7c4e29, 0x161422, n), s, b, 0x454444, 0.76, 0.66);
        let wood_hi = apply_tints(mix(0xb07543, 0x29253d, n), s, b, 0x5c5b5b, 0.74, 0.62);

        let rail_base = hero_tint(0xe84836, hue, 0.21);
        let alt_base = hero_tint(0x36c7b8, alt_hue, 0.19);
        let neon_rail = apply_tints(
            mix(rail_base, mix(rail_base, 0xffffff, 0.14), n),
            s,
            b,
            0x78797c,
            0.85,
            0.70,
        );
        let neon_alt = apply_tints(alt_base, s, b, 0x707276, 0.85, 0.70);

        let bumper_a = neon_rail;
        let bumper_b = neon_alt;
        let bumper_hi = if b > 0.01 {
            mix(0xfff5dc, 0xc2f0ff, b * 0.85)
        } else {
            0xfff5dc
        };
        let jewel_warm = if b > 0.01 {
            mix(0xffc95a, 0x7ee0ff, b * 0.82)
        } else {
            0xffc95a
        };
        let flipper = apply_tints(
            mix(
                hero_tint(0xf4c44e, alt_hue, 0.17),
                mix(neon_rail, 0xffffff, 0.25),
                n * 0.45,
            ),
            s,
            b,
            0x6c6e72,
            0.76,
            0.56,
        );
        let chrome = if b > 0.01 {
            mix(0xf4f7fc, 0xccefff, b * 0.55)
        } else {
            0xf4f7fc
        };
        let trail = apply_tints(mix(neon_rail, 0xffffff, 0.35), s, b, 0x868a90, 0.82, 0.62);

        Pal {
            field_top,
            field_bot,
            field_lane,
            wood_rail,
            wood_hi,
            neon_rail,
            neon_alt,
            bumper_a,
            bumper_b,
            bumper_hi,
            jewel_warm,
            flipper,
            chrome,
            trail,
            glass: mix(0xd8eef8, 0x7c96d8, n),
            smoke: 0x6c7076,
        }
    }

    fn launch_ball(&mut self, idx: usize, work: f64, from_shooter: bool) {
        let spd = 0.028 + work * 0.022;
        let b = &mut self.balls[idx];
        b.active = true;
        if from_shooter {
            b.x = 0.88;
            b.y = 0.68;
            b.vx = -(0.016 + self.rng.f() * 0.018);
            b.vy = -(spd * (1.15 + self.rng.f() * 0.35));
        } else {
            b.x = 0.20 + self.rng.f() * 0.56;
            b.y = 0.14 + self.rng.f() * 0.12;
            b.vx = (self.rng.f() - 0.5) * spd * 1.9;
            b.vy = spd * (0.4 + self.rng.f() * 0.5);
        }
        b.reset_trail();
    }

    fn step_ball_physics(ball: &mut Ball, ctx: &mut TableCtx<'_>, work: f64, spark_col: u32) {
        let tilt = ctx.tilt;
        let aspect_x = ctx.aspect_x;
        ball.push_trail();
        let speed_scale = 0.72 + work * 0.72;
        let grav = 0.00185 * speed_scale;
        ball.vy += grav;
        ball.vx *= 0.996;
        ball.vy *= 0.996;

        let max_s = 0.056 * speed_scale;
        let cur_s = (ball.vx * ball.vx + ball.vy * ball.vy).sqrt();
        if cur_s > max_s && cur_s > 1e-6 {
            ball.vx = ball.vx / cur_s * max_s;
            ball.vy = ball.vy / cur_s * max_s;
        }

        ball.x += ball.vx;
        ball.y += ball.vy;

        // Curved top arch deflection & side wall rails
        if ball.x < 0.08 {
            ball.x = 0.08;
            ball.vx = ball.vx.abs() * 0.88 + 0.004;
        } else if ball.x > 0.86 {
            ball.x = 0.86;
            ball.vx = -(ball.vx.abs() * 0.88 + 0.004);
        }
        if ball.y < 0.10 {
            ball.y = 0.10;
            ball.vy = ball.vy.abs() * 0.84 + 0.004;
            // Subtle arch curve pushes corners inward
            ball.vx += (0.47 - ball.x) * 0.032;
        }

        // Angled lower side slingshot bumpers guide ball cleanly onto flippers
        if ball.y > 0.64 && ball.y < 0.84 {
            let left_wall = lerp(0.08, 0.25, (ball.y - 0.64) / 0.20);
            let right_wall = lerp(0.86, 0.69, (ball.y - 0.64) / 0.20);
            if ball.x < left_wall {
                ball.x = left_wall;
                ball.vx = ball.vx.abs().max(0.012) * 0.95;
                ball.vy -= if tilt { 0.0 } else { 0.014 * speed_scale };
            } else if ball.x > right_wall {
                ball.x = right_wall;
                ball.vx = -(ball.vx.abs().max(0.012) * 0.95);
                ball.vy -= if tilt { 0.0 } else { 0.014 * speed_scale };
            }
        }

        // Real circle-circle pop-bumper bounces with kick impulse & ring flash!
        let ball_r = 0.035;
        for bm in ctx.bumpers.iter_mut() {
            let dx = (ball.x - bm.x) * aspect_x;
            let dy = ball.y - bm.y;
            let dist = (dx * dx + dy * dy).sqrt();
            let min_d = bm.r + ball_r;
            if dist < min_d {
                let (nx, ny) = if dist > 1e-4 {
                    (dx / dist, dy / dist)
                } else {
                    (0.0, -1.0)
                };
                ball.x = bm.x + (nx * (min_d + 0.004)) / aspect_x.max(0.5);
                ball.y = bm.y + ny * (min_d + 0.004);
                let kick = if tilt {
                    0.012
                } else {
                    (0.028 + work * 0.020)
                        .max((ball.vx * ball.vx + ball.vy * ball.vy).sqrt() * 1.12)
                };
                let jitter = (ctx.rng.f() - 0.5) * 0.28;
                let (cj, sj) = (jitter.cos(), jitter.sin());
                let rx = nx * cj - ny * sj;
                let ry = nx * sj + ny * cj;
                ball.vx = rx * kick / aspect_x.max(0.6);
                ball.vy = ry * kick;
                bm.flash = 1.0;

                if ctx.sparks.len() < 32 && !tilt {
                    for _ in 0..3 {
                        let a = ctx.rng.f() * TAU;
                        let sp = 0.012 + ctx.rng.f() * 0.020;
                        ctx.sparks.push(Spark {
                            x: bm.x + nx * bm.r * 0.85 / aspect_x.max(0.5),
                            y: bm.y + ny * bm.r * 0.85,
                            vx: a.cos() * sp / aspect_x.max(0.5),
                            vy: a.sin() * sp,
                            life: 0.7 + ctx.rng.f() * 0.3,
                            col: spark_col,
                        });
                    }
                }
            }
        }

        // Twin snapping bottom flippers (disabled / limp under TILT smoke!)
        if !tilt && ball.vy > 0.0 && ball.y >= 0.78 && ball.y <= 0.92 {
            if ball.x >= 0.16 && ball.x <= 0.48 {
                *ctx.flip_l_t = 7.0;
                ball.y = 0.77;
                ball.vy = -(0.036 + work * 0.020 + ctx.rng.f() * 0.010);
                ball.vx = (0.48 - ball.x) * 0.065 + (ctx.rng.f() - 0.42) * 0.026;
            } else if ball.x > 0.48 && ball.x <= 0.78 {
                *ctx.flip_r_t = 7.0;
                ball.y = 0.77;
                ball.vy = -(0.036 + work * 0.020 + ctx.rng.f() * 0.010);
                ball.vx = -(ball.x - 0.46) * 0.065 + (ctx.rng.f() - 0.58) * 0.026;
            }
        }

        // Anti-stall & auto-plunge ball save
        if ball.y > 0.93 {
            if tilt {
                ball.y = 0.91;
                ball.vy = -ball.vy.abs() * 0.35;
                ball.vx *= 0.75;
            } else {
                ball.x = 0.84;
                ball.y = 0.72;
                ball.vx = -(0.018 + ctx.rng.f() * 0.018);
                ball.vy = -(0.042 + work * 0.018);
                ball.reset_trail();
            }
        } else if !tilt && cur_s < 0.008 {
            ball.vy -= 0.024;
            ball.vx += (0.47 - ball.x) * 0.04 + (ctx.rng.f() - 0.5) * 0.015;
        }
    }

    fn lock_pocket(slot: usize) -> (f64, f64) {
        match slot % 4 {
            0 => (0.11, 0.24),
            1 => (0.83, 0.24),
            2 => (0.11, 0.50),
            _ => (0.83, 0.50),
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
        let pad_x = if w >= 24.0 { 1.0 } else { 0.0 };
        let pad_y = if h >= 8.0 { 1.0 } else { 0.0 };
        let in_l = pad_x;
        let in_r = (w - pad_x).max(in_l + 2.0);
        let in_t = pad_y;
        let in_b = (h - pad_y).max(in_t + 2.0);
        let iw = (in_r - in_l).max(1.0);
        let ih = (in_b - in_t).max(1.0);

        let to_px =
            |nx: f64, ny: f64| -> (f64, f64) { (in_l + nx * (iw - 1.0), in_t + ny * (ih - 1.0)) };

        // 1. Playfield deck with subtle center combo lane stripe & angled parlor glass sheen
        let band_sheen = !d.tall && w >= 26.0;
        for y in 0..p.h {
            let fy = y as f64 / h.max(1.0);
            let base = mix(pal.field_top, pal.field_bot, fy);
            for x in 0..p.w {
                let xf = x as f64;
                let nx = (xf - in_l) / iw;
                let mut col = base;
                // Painted geometric playfield center V-lanes / chevrons
                let center_d = (nx - 0.47).abs();
                if center_d < 0.07 || (center_d > 0.22 && center_d < 0.27 && fy < 0.65) {
                    col = mix(col, pal.field_lane, if d.night > 0.5 { 0.35 } else { 0.65 });
                }
                // Shooter lane channel on right edge
                if nx > 0.87 && w >= 24.0 {
                    col = mix(col, 0x06080f, 0.38);
                }
                // Subtle diagonal glass sheen reflection
                if band_sheen {
                    let diag = ((xf * 0.45 + y as f64 * 1.5) - w * 0.22).abs();
                    if diag < 1.8 {
                        col = mix(col, pal.glass, (1.0 - diag / 1.8) * (0.14 - d.night * 0.08));
                    }
                }
                p.set(xf, y as f64, col, false);
            }
        }

        // 2. Cabinet rails (day wood-rail + night chasing neon LED tubes!)
        let chase_phase = self.chase_t;
        let chase_k = if self.ps.dials.at_rest() {
            0.15
        } else {
            0.45 + work * 0.55
        };
        for x in 0..p.w {
            let xf = x as f64;
            let lit = ((xf * 0.38 - chase_phase).sin() * 0.5 + 0.5) > (0.72 - work * 0.38);
            let top_c = if lit && (work > 0.12 || d.night > 0.35) {
                mix(pal.neon_rail, pal.bumper_hi, 0.25 * chase_k)
            } else {
                mix(pal.wood_hi, pal.neon_rail, d.night * 0.55)
            };
            p.set(xf, 0.0, top_c, true);
            p.set(xf, h - 1.0, pal.wood_rail, true);
        }
        for y in 0..p.h {
            let yf = y as f64;
            let lit = ((yf * 0.72 - chase_phase).sin() * 0.5 + 0.5) > (0.68 - work * 0.35);
            let side_c = if lit && (work > 0.22 || d.night > 0.45) {
                if y % 2 == 0 {
                    pal.neon_rail
                } else {
                    pal.neon_alt
                }
            } else {
                mix(pal.wood_rail, pal.neon_alt, d.night * 0.42)
            };
            p.set(0.0, yf, side_c, true);
            p.set(w - 1.0, yf, side_c, true);
        }

        // Inner shooter-lane divider & plunger spring
        if w >= 24.0 {
            let (dx, dy0) = to_px(0.87, 0.26);
            let (_, dy1) = to_px(0.87, 0.96);
            dot_line(
                p,
                dx,
                dy0 * 2.0,
                dx,
                dy1 * 2.0,
                mix(pal.wood_hi, pal.neon_alt, 0.45 + d.night * 0.4),
            );
            let (px, py) = to_px(0.92, 0.92);
            let plunger_y = if self.ps.dials.at_rest() {
                py
            } else {
                (py - 0.5).max(in_t)
            };
            p.set(px, plunger_y, pal.flipper, true);
        }

        // 3. Lower angled slingshot guide walls + top drop targets
        let (sl0x, sl0y) = to_px(0.06, 0.64);
        let (sl1x, sl1y) = to_px(0.24, 0.85);
        let (sr0x, sr0y) = to_px(0.85, 0.64);
        let (sr1x, sr1y) = to_px(0.69, 0.85);
        let guide_c = mix(pal.neon_alt, pal.neon_rail, 0.35);
        dot_line(p, sl0x, sl0y * 2.0, sl1x, sl1y * 2.0, guide_c);
        dot_line(p, sr0x, sr0y * 2.0, sr1x, sr1y * 2.0, guide_c);

        // Chasing top combo target pips
        if w >= 24.0 && h >= 10.0 {
            for t_i in 0..4 {
                let (tx, ty) = to_px(0.24 + t_i as f64 * 0.15, 0.11);
                let active = !self.ps.dials.at_rest() && (self.chase_t as usize + t_i) % 4 == 0;
                let tc = if active {
                    pal.bumper_hi
                } else {
                    mix(pal.field_lane, pal.neon_rail, 0.55)
                };
                p.set(tx, ty, tc, true);
            }
        }

        // 4. Three glowing round pop-bumpers (expanding braille flash ring on hit!)
        let rest_pulse = 0.72 + 0.28 * (d.t * 0.08 + self.seed).sin();
        for (i, bm) in self.bumpers.iter().enumerate() {
            let (bx, by) = to_px(bm.x, bm.y);
            let skirt = if i == 2 { pal.bumper_b } else { pal.bumper_a };
            let f = bm.flash;
            let glow_r = (iw.min(ih * 2.0) * 0.14).clamp(1.8, 6.2) + f * 2.5;
            if d.night > 0.12 || f > 0.05 {
                soft_orb(
                    p,
                    bx,
                    by,
                    glow_r,
                    if f > 0.3 { pal.bumper_hi } else { skirt },
                    (d.night * 0.24 * rest_pulse + f * 0.65).min(0.85),
                    true,
                );
            }
            // Bumper skirt disk (aspect-corrected visually round)
            let br_x = (iw * bm.r * 0.62).clamp(0.8, 3.8);
            let br_y = (br_x * 0.50).clamp(0.45, 2.0);
            if br_x >= 1.25 {
                let x0 = (bx - br_x).floor().max(in_l) as usize;
                let x1 = ((bx + br_x).ceil() as usize).min(p.w);
                let y0 = (by - br_y).floor().max(in_t) as usize;
                let y1 = ((by + br_y).ceil() as usize).min(p.h);
                let cap_c = mix(skirt, pal.bumper_hi, f * 0.85);
                for y in y0..y1 {
                    let dy = (y as f64 + 0.5 - by) / br_y;
                    for x in x0..x1 {
                        let dx = (x as f64 + 0.5 - bx) / br_x;
                        if dx * dx + dy * dy <= 1.08 {
                            p.set(x as f64, y as f64, cap_c, true);
                        }
                    }
                }
            } else {
                p.set(bx - 1.0, by, mix(skirt, pal.bumper_hi, f * 0.8), true);
                p.set(bx + 1.0, by, mix(skirt, pal.bumper_hi, f * 0.8), true);
            }
            // Glowing exempt center bumper jewel (`p.lamp` survives sepia waiting!)
            let jewel_c = if f > 0.2 {
                pal.bumper_hi
            } else if self.ps.dials.at_rest() {
                mix(skirt, pal.jewel_warm, 0.58 * rest_pulse + 0.25)
            } else {
                mix(pal.jewel_warm, pal.bumper_hi, 0.25 + work * 0.35)
            };
            p.lamp(bx, by, jewel_c);

            // Expanding crisp braille ring on hit!
            if f > 0.06 {
                let ring_r = br_x + (1.0 - f) * (if d.tall { 5.2 } else { 3.6 });
                dot_ring(p, bx, by * 2.0, ring_r, mix(skirt, pal.bumper_hi, f));
            }
        }

        // 5. Twin snapping bottom flippers (limp & drooped under Smoke TILT)
        let droop = self.k_smoke * 0.35;
        let (fl0x, fl0y) = to_px(0.24, 0.86);
        let fl_tip_y = lerp(
            0.93 + droop * 0.05,
            0.74,
            self.flip_l * (1.0 - self.k_smoke * 0.8),
        );
        let (fl1x, fl1y) = to_px(0.43, fl_tip_y.clamp(0.65, 0.97));
        let (fr0x, fr0y) = to_px(0.70, 0.86);
        let fr_tip_y = lerp(
            0.93 + droop * 0.05,
            0.74,
            self.flip_r * (1.0 - self.k_smoke * 0.8),
        );
        let (fr1x, fr1y) = to_px(0.51, fr_tip_y.clamp(0.65, 0.97));
        let flip_c = if self.flip_l > 0.4 || self.flip_r > 0.4 {
            mix(pal.flipper, 0xffffff, 0.32)
        } else {
            pal.flipper
        };
        dot_line(p, fl0x, fl0y * 2.0, fl1x, fl1y * 2.0, flip_c);
        dot_line(p, fr0x, fr0y * 2.0, fr1x, fr1y * 2.0, flip_c);
        p.set(fl0x, fl0y, pal.flipper, true);
        p.set(fr0x, fr0y, pal.flipper, true);

        // 6. Companion colored-trail multiball spheres & lock pockets (Crew)
        for m in &self.crew.mates {
            let slot = m.slot.min(3);
            let mc = companion_color(slot, m.seed);
            let (pkx, pky) = Self::lock_pocket(slot);
            let (lpx, lpy) = to_px(pkx, pky);

            if resting(Some(m)) || self.ps.dials.at_rest() || m.leaving {
                // Tucked cleanly inside glowing side lock saucer pocket
                if m.waiting && beckon(m, d.t) {
                    p.lamp(lpx, lpy, 0xffe266);
                    dot_ring(p, lpx, lpy * 2.0, 2.0, 0xffe266);
                } else {
                    p.lamp(lpx, lpy, mix(mc, pal.chrome, 0.25));
                }
                if failed(Some(m)) {
                    p.dot(lpx, lpy * 2.0 - 1.5, 0x808388);
                }
            } else {
                // Dim saucer outline while companion ball is out on the table
                p.dot(lpx, lpy * 2.0, mix(pal.field_bot, mc, 0.45));
                let mb = &self.mate_balls[slot];
                for (ti, &(tx, ty)) in mb.trail.iter().enumerate() {
                    let (dtx, dty) = to_px(tx, ty);
                    let fade = 0.78 - ti as f64 * 0.24;
                    p.dot(dtx, dty * 2.0, mix(pal.field_bot, mc, fade));
                }
                let (bx, by) = to_px(mb.x, mb.y);
                p.set(bx, by, mix(mc, pal.chrome, 0.45), true);
                if d.night > 0.3 {
                    add_px(p, bx, by, mc, 0.35);
                }
            }
        }

        // 7. Hero chrome ball + multiball bonus spheres with crisp 3-dot braille trails
        for (bi, ball) in self.balls.iter().enumerate() {
            if bi > 0 && !ball.active {
                continue;
            }
            let t_col = ball
                .color
                .unwrap_or(if bi == 0 { pal.trail } else { pal.neon_alt });
            if ball.active && !self.ps.dials.at_rest() {
                for (ti, &(tx, ty)) in ball.trail.iter().enumerate() {
                    let (dtx, dty) = to_px(tx, ty);
                    let fade = 0.85 - ti as f64 * 0.26;
                    p.dot(dtx, dty * 2.0, mix(pal.field_bot, t_col, fade));
                }
            }
            let (bx, by) = to_px(ball.x, ball.y);
            p.set(bx, by, pal.chrome, true);
            if bi == 0 && d.wait > 0.1 {
                p.lamp(bx, by, pal.chrome);
            }
            if d.night > 0.25 && ball.active {
                add_px(p, bx, by, t_col, 0.3);
            }
        }

        // 8. Jackpot / bumper hit star sparkles
        for sp in &self.sparks {
            let (sx, sy) = to_px(sp.x, sp.y);
            p.dot(
                sx,
                sy * 2.0,
                mix(pal.field_bot, sp.col, clamp01(sp.life * 1.4)),
            );
        }

        // 9. TILT dimmed grey smoke wisps under Smoke tint
        if self.k_smoke > 0.05 {
            for y in 0..p.h {
                for x in 0..p.w {
                    let n = noise1(
                        x as f64 * 0.15 + self.smoke_t + y as f64 * 0.45,
                        self.seed + 41.0,
                    );
                    blend_px(
                        p,
                        x as f64,
                        y as f64,
                        pal.smoke,
                        self.k_smoke * (0.24 + 0.30 * n),
                        false,
                    );
                }
            }
        }
    }
}

impl Scene for Pinball {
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
        let tilt = self.k_smoke > 0.60;
        self.smoke_t += 0.024;
        if !rest {
            self.chase_t += 0.10 + work * 0.42;
        }

        // Decay bumper flash rings
        for bm in &mut self.bumpers {
            bm.flash = (bm.flash - 0.11).max(0.0);
        }

        // Compute normalized physics aspect ratio from table geometry
        let aspect_x = if d.tall { 0.85 } else { 1.35 };
        let spark_col = if self.k_blue > 0.4 {
            0x9ceaff
        } else {
            0xfff0a8
        };

        if rest {
            // Park hero chrome ball cleanly in shooter lane; tuck multiballs away
            self.balls[0].x = approach(self.balls[0].x, 0.92, 0.12);
            self.balls[0].y = approach(self.balls[0].y, 0.80, 0.12);
            self.balls[0].vx = 0.0;
            self.balls[0].vy = 0.0;
            self.balls[0].active = false;
            self.balls[0].reset_trail();
            self.balls[1].active = false;
            self.balls[2].active = false;
            self.flip_l_t = 0.0;
            self.flip_r_t = 0.0;
            self.was_rest = true;
        } else {
            if self.was_rest || !self.balls[0].active {
                self.launch_ball(0, work, true);
                self.was_rest = false;
            }
            // Multiball at levels 8-10!
            let want_balls = if work >= 0.88 {
                3
            } else if work >= 0.72 {
                2
            } else {
                1
            };
            for i in 1..3 {
                if i < want_balls && !self.balls[i].active {
                    self.launch_ball(i, work, false);
                } else if i >= want_balls {
                    self.balls[i].active = false;
                }
            }

            let mut ctx = TableCtx {
                bumpers: &mut self.bumpers,
                sparks: &mut self.sparks,
                rng: &mut self.rng,
                flip_l_t: &mut self.flip_l_t,
                flip_r_t: &mut self.flip_r_t,
                tilt,
                aspect_x,
            };
            for ball in &mut self.balls {
                if ball.active {
                    Self::step_ball_physics(ball, &mut ctx, work, spark_col);
                }
            }

            // Step active companion multiball spheres
            for m in &self.crew.mates {
                let slot = m.slot.min(3);
                let busy = !resting(Some(m)) && !m.leaving;
                if busy {
                    if !self.mate_balls[slot].active {
                        let (pkx, pky) = Self::lock_pocket(slot);
                        let mb = &mut self.mate_balls[slot];
                        mb.x = pkx;
                        mb.y = pky;
                        mb.vx = if pkx < 0.5 { 0.022 } else { -0.022 };
                        mb.vy = -0.018 - ctx.rng.f() * 0.015;
                        mb.active = true;
                        mb.color = Some(companion_color(slot, m.seed));
                        mb.reset_trail();
                    }
                    let mc = companion_color(slot, m.seed);
                    Self::step_ball_physics(&mut self.mate_balls[slot], &mut ctx, work * 0.9, mc);
                } else {
                    self.mate_balls[slot].active = false;
                }
            }

            // Occasional peak jackpot corner sparkles
            if work > 0.86 && !tilt && self.sparks.len() < 34 && self.rng.f() < 0.35 {
                let a = self.rng.f() * TAU;
                self.sparks.push(Spark {
                    x: 0.14 + self.rng.f() * 0.68,
                    y: 0.12 + self.rng.f() * 0.25,
                    vx: a.cos() * 0.014,
                    vy: a.sin() * 0.014,
                    life: 0.65,
                    col: spark_col,
                });
            }
        }

        // Flipper snap spring decay
        if self.flip_l_t > 0.0 {
            self.flip_l_t -= 1.0;
            self.flip_l = approach(self.flip_l, 1.0, 0.58);
        } else {
            self.flip_l = approach(self.flip_l, 0.0, 0.28);
        }
        if self.flip_r_t > 0.0 {
            self.flip_r_t -= 1.0;
            self.flip_r = approach(self.flip_r, 1.0, 0.58);
        } else {
            self.flip_r = approach(self.flip_r, 0.0, 0.28);
        }

        // Advance sparks
        for sp in &mut self.sparks {
            sp.x += sp.vx;
            sp.y += sp.vy;
            sp.vy += 0.0008;
            sp.life -= 0.09;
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
