//! Breakout: ultra-crisp autonomous brick-breaker mosaic. Rests with a calm
//! geometric canopy, centered paddle, and gleaming ball parked magnetically
//! on top of the paddle with a gentle slow sheen; launches into predictive
//! rallies, crumbling braille crumbs, falling power-up pills, edge paddle
//! lasers, and multiball waves at level 10. Day renders sunlit Bauhaus
//! Mediterranean ceramic tiles; night turns into obsidian synthwave glass
//! bricks radiating neon underside bloom.

use std::f64::consts::PI;

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, finished, resting, Crew};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, clamp01, mix};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, blend_px, companion_color, custom_def, ease_tint, hero_tint,
    lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("breakout", 205.0, |seed| Box::new(Breakout::new(seed)));

const BCOLS: usize = 8;
const BROWS: usize = 6;
const PADDLE_Y: f64 = 0.89;
const NAT_BRICKS_DAY: [u32; 5] = [0xd95638, 0xe8a832, 0x3b8ea5, 0x52a66e, 0xc9748f];
const NAT_BRICKS_NIGHT: [u32; 5] = [0xff3b7f, 0xffb830, 0x26e2ff, 0x38f29c, 0x9c5eff];
const HUE_OFFSETS: [f64; 5] = [-46.0, -22.0, 0.0, 24.0, 50.0];

#[derive(Clone, Debug)]
struct Ball {
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    trail: [(f64, f64); 4],
    hero: bool,
}

#[derive(Clone, Debug)]
struct MateBall {
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    launched: bool,
}

#[derive(Clone, Debug)]
struct Crumb {
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    life: f64,
    band: usize,
}

#[derive(Clone, Debug)]
struct Pill {
    x: f64,
    y: f64,
    band: usize,
}

#[derive(Clone, Debug)]
struct Laser {
    x: f64,
    y: f64,
}

#[derive(Debug)]
struct Breakout {
    ps: PixelScene,
    rng: Rng,
    crew: Crew,
    bricks: [u8; BCOLS * BROWS],
    brick_flash: [f64; BCOLS * BROWS],
    wave_drop: f64,
    sheen_t: f64,
    paddle_x: f64,
    paddle_flash: f64,
    balls: Vec<Ball>,
    mate_balls: [MateBall; 4],
    crumbs: Vec<Crumb>,
    pills: Vec<Pill>,
    lasers: Vec<Laser>,
    laser_cd: f64,
    was_resting: bool,
    k_smoke: f64,
    k_blue: f64,
}

struct Pal {
    bg_top: u32,
    bg_bot: u32,
    grid_line: u32,
    rail: u32,
    bricks: [u32; 5],
    bricks_hi: [u32; 5],
    bricks_dark: [u32; 5],
    paddle: u32,
    paddle_hi: u32,
    ball: u32,
    ball_glow: u32,
    laser: u32,
    smoke_brick: u32,
    frost: u32,
}

impl Breakout {
    fn new(seed: f64) -> Self {
        let mut s = Self {
            ps: PixelScene::new(seed),
            rng: Rng::new(seed * 83.0 + 11.0),
            crew: Crew::new(4, 20.0, 28.0),
            bricks: [0; BCOLS * BROWS],
            brick_flash: [0.0; BCOLS * BROWS],
            wave_drop: 0.0,
            sheen_t: seed * 1.6,
            paddle_x: 0.5,
            paddle_flash: 0.0,
            balls: vec![Ball {
                x: 0.5,
                y: PADDLE_Y - 0.06,
                vx: 0.014,
                vy: -0.022,
                trail: [(0.5, PADDLE_Y - 0.06); 4],
                hero: true,
            }],
            mate_balls: [
                MateBall {
                    x: 0.42,
                    y: PADDLE_Y - 0.06,
                    vx: -0.014,
                    vy: -0.020,
                    launched: false,
                },
                MateBall {
                    x: 0.58,
                    y: PADDLE_Y - 0.06,
                    vx: 0.015,
                    vy: -0.021,
                    launched: false,
                },
                MateBall {
                    x: 0.46,
                    y: PADDLE_Y - 0.06,
                    vx: -0.011,
                    vy: -0.023,
                    launched: false,
                },
                MateBall {
                    x: 0.54,
                    y: PADDLE_Y - 0.06,
                    vx: 0.012,
                    vy: -0.022,
                    launched: false,
                },
            ],
            crumbs: Vec::new(),
            pills: Vec::new(),
            lasers: Vec::new(),
            laser_cd: 18.0,
            was_resting: true,
            k_smoke: 0.0,
            k_blue: 0.0,
        };
        s.seed_canopy(false);
        s
    }

    fn seed_canopy(&mut self, full_tall: bool) {
        for r in 0..BROWS {
            for c in 0..BCOLS {
                let idx = r * BCOLS + c;
                let band = ((r + (c / 2) % 2) % 5) as u8 + 1;
                // Tidy geometric canopy (chevron cutout on lower tall rows)
                let present = if !full_tall {
                    r < 3
                } else {
                    r < 4 || (c + r) % 2 == 0
                };
                self.bricks[idx] = if present { band } else { 0 };
                self.brick_flash[idx] = 0.0;
            }
        }
        self.wave_drop = 0.0;
    }

    fn palette(&self, d: &PixelDials) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let bg_hue = hue.map(|h| shift_hue(h, -20.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;

        // Day = sunlit Mediterranean Bauhaus limestone plaster;
        // Night = deep obsidian synthwave glass backdrop!
        let bg_top = mix(
            wash_tint(0xe8dfd0, bg_hue, 0.66, 0.11),
            wash_tint(0x060812, bg_hue, 0.48, 0.06),
            n,
        );
        let bg_bot = mix(
            wash_tint(0xd4c6b0, bg_hue, 0.64, 0.10),
            wash_tint(0x11162c, bg_hue, 0.50, 0.07),
            n,
        );
        let grid_line = mix(
            mix(bg_top, 0x8a7d68, 0.16),
            mix(bg_bot, hero_tint(0x4a66ff, hue, 0.14), 0.24),
            n,
        );
        let rail = mix(
            wash_tint(0x786e60, bg_hue, 0.36, 0.05),
            wash_tint(0x28324d, bg_hue, 0.45, 0.07),
            n,
        );

        let at = |c: u32, sa: f64, ba: f64| apply_tints(c, s, b, 0x62656b, sa, ba);
        let mut bricks = [0u32; 5];
        let mut bricks_hi = [0u32; 5];
        let mut bricks_dark = [0u32; 5];
        for i in 0..5 {
            let nat = mix(NAT_BRICKS_DAY[i], NAT_BRICKS_NIGHT[i], n);
            let shifted = match hue {
                Some(h) => hero_tint(nat, Some(shift_hue(h, HUE_OFFSETS[i])), 0.19),
                None => nat,
            };
            let bc = at(shifted, 0.72, 0.72);
            bricks[i] = bc;
            bricks_hi[i] = mix(bc, 0xffffff, 0.45 + n * 0.22);
            bricks_dark[i] = mix(
                bc,
                if n > 0.5 { 0x05060f } else { 0x2c2218 },
                0.46 + n * 0.24,
            );
        }

        let paddle_base = hero_tint(mix(0x1f7ec9, 0x38d0ff, n), hue, 0.21);
        let paddle = at(paddle_base, 0.62, 0.70);
        let paddle_hi = mix(paddle, 0xffffff, 0.55);
        let ball_glow = at(hero_tint(0x4cc8ff, hue, 0.20), 0.55, 0.55);
        let ball_day = mix(paddle, 0x161a24, 0.52);
        let ball_night = mix(ball_glow, 0xffffff, 0.72);
        let ball = mix(ball_day, ball_night, n);
        let laser = mix(
            hero_tint(0xff5268, hue.map(|h| shift_hue(h, 40.0)), 0.20),
            0x8ce8ff,
            b,
        );

        Pal {
            bg_top: at(bg_top, 0.56, 0.70),
            bg_bot: at(bg_bot, 0.56, 0.70),
            grid_line: at(grid_line, 0.50, 0.62),
            rail: at(rail, 0.48, 0.56),
            bricks,
            bricks_hi,
            bricks_dark,
            paddle,
            paddle_hi,
            ball,
            ball_glow,
            laser,
            smoke_brick: mix(0x6e7178, 0x2d3038, n * 0.6),
            frost: 0x9ceeff,
        }
    }

    fn visible_rows(tall: bool, h: f64) -> usize {
        if tall {
            BROWS
        } else if h <= 8.5 {
            2
        } else {
            3
        }
    }

    fn brick_zone_bottom(tall: bool, h: f64) -> f64 {
        if tall {
            0.46
        } else if h <= 8.5 {
            0.34
        } else {
            0.40
        }
    }

    fn count_live(&self, vis_rows: usize) -> usize {
        let mut n = 0;
        for r in 0..vis_rows.min(BROWS) {
            for c in 0..BCOLS {
                if self.bricks[r * BCOLS + c] != 0 {
                    n += 1;
                }
            }
        }
        n
    }

    fn hit_brick(&mut self, r: usize, c: usize, work: f64, zone_bot: f64, vis_rows: usize) {
        let idx = r * BCOLS + c;
        let bval = self.bricks[idx];
        if bval == 0 {
            return;
        }
        let band = ((bval - 1) as usize) % 5;
        self.bricks[idx] = 0;
        self.brick_flash[idx] = 1.0;

        let bx = (c as f64 + 0.5) / BCOLS as f64;
        let by = 0.05 + ((r as f64 + 0.5) / vis_rows.max(1) as f64) * (zone_bot - 0.05);

        // Shatter into sparkling braille pixel crumbs!
        let count = if work > 0.75 { 5 } else { 3 };
        for _ in 0..count {
            if self.crumbs.len() < 44 {
                self.crumbs.push(Crumb {
                    x: bx + (self.rng.f() - 0.5) * 0.06,
                    y: by + (self.rng.f() - 0.5) * 0.03,
                    vx: (self.rng.f() - 0.5) * 0.022,
                    vy: (self.rng.f() - 0.72) * 0.024,
                    life: 0.55 + self.rng.f() * 0.42,
                    band,
                });
            }
        }
        // Occasional falling power-up pill
        if work > 0.25 && self.pills.len() < 3 && self.rng.f() < 0.14 {
            self.pills.push(Pill { x: bx, y: by, band });
        }
        // Level 10 chain-reaction neighbor spark!
        if work > 0.88 && self.rng.f() < 0.30 && c + 1 < BCOLS && self.bricks[idx + 1] != 0 {
            self.bricks[idx + 1] = 0;
            self.brick_flash[idx + 1] = 1.0;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn step_ball_collide(
        &mut self,
        bx: f64,
        by: f64,
        bvx: f64,
        bvy: f64,
        work: f64,
        vis_rows: usize,
        zone_bot: f64,
        pw: f64,
    ) -> (f64, f64, f64, f64, bool) {
        let mut x = bx + bvx;
        let mut y = by + bvy;
        let mut vx = bvx;
        let mut vy = bvy;
        let mut hit_pad = false;

        // Side & top rails
        if x < 0.03 {
            x = 0.03;
            vx = vx.abs();
        } else if x > 0.97 {
            x = 0.97;
            vx = -vx.abs();
        }
        if y < 0.03 {
            y = 0.03;
            vy = vy.abs();
        }

        // Brick collision
        let top_y = 0.04 + self.wave_drop;
        let row_h = ((zone_bot - 0.04) / vis_rows.max(1) as f64).max(0.03);
        if y >= top_y && y < top_y + row_h * vis_rows as f64 {
            let r = ((y - top_y) / row_h).floor() as usize;
            let c = (x * BCOLS as f64).floor().clamp(0.0, (BCOLS - 1) as f64) as usize;
            if r < vis_rows && self.bricks[r * BCOLS + c] != 0 {
                self.hit_brick(r, c, work, zone_bot, vis_rows);
                // Decide vertical vs horizontal rebound
                let prev_r = ((by - top_y) / row_h).floor() as i32;
                if prev_r != r as i32 {
                    vy = -vy;
                } else {
                    vx = -vx;
                }
            }
        }

        // Paddle bounce (autonomous forgiving rebound near bottom so rallies stay silky)
        if vy > 0.0 && y >= PADDLE_Y - 0.035 && y <= PADDLE_Y + 0.05 {
            let off = x - self.paddle_x;
            if off.abs() <= pw * 0.72 {
                y = PADDLE_Y - 0.036;
                let speed = (vx * vx + vy * vy).sqrt().max(0.018);
                let ang = (off / (pw * 0.72).max(0.05)).clamp(-0.85, 0.85) * (PI * 0.34);
                vx = ang.sin() * speed;
                vy = -(ang.cos() * speed).abs().max(0.010);
                hit_pad = true;
            }
        }

        // Bottom safety bounce back off paddle/floor (never loses the hero ball awkwardly)
        if y > 0.97 {
            y = PADDLE_Y - 0.04;
            x = self.paddle_x;
            vy = -vy.abs().max(0.018);
            vx = if (self.sheen_t * 3.0).sin() >= 0.0 {
                0.014
            } else {
                -0.014
            };
            hit_pad = true;
        }
        (x, y, vx, vy, hit_pad)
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
        let pad_margin = if w >= 22.0 { 1.0 } else { 0.0 };
        let fx0 = pad_margin;
        let fw = (w - pad_margin * 2.0).max(4.0);

        // Backdrop gradient (sunlit Bauhaus plaster by day, synthwave grid by night!)
        let h_den = p.h.max(1) as f64;
        let grid_step = if d.tall { 8 } else { 6 };
        for y in 0..p.h {
            let fy = y as f64 / h_den;
            let base = mix(pal.bg_top, pal.bg_bot, fy);
            let h_grid = d.night > 0.25 && h >= 10.0 && y % 4 == 0 && fy > 0.42;
            for x in 0..p.w {
                let v_grid = d.night > 0.25 && w >= 28.0 && x % grid_step == 0 && fy > 0.42;
                let c = if h_grid || v_grid {
                    mix(base, pal.grid_line, d.night * 0.48)
                } else {
                    base
                };
                p.set(x as f64, y as f64, c, false);
            }
        }

        // Side arcade frame rails
        if pad_margin > 0.0 {
            p.rect(0.0, 0.0, 1.0, h, pal.rail, true);
            p.rect(w - 1.0, 0.0, 1.0, h, pal.rail, true);
        }

        // Draw geometric brick canopy
        let vis_rows = Self::visible_rows(d.tall, h);
        let zone_bot = Self::brick_zone_bottom(d.tall, h);
        let top_py = (0.04 + self.wave_drop) * h;
        let zone_h = ((zone_bot - 0.04) * h).max(2.0);
        let cell_h = zone_h / vis_rows.max(1) as f64;
        let cell_w = fw / BCOLS as f64;
        let gap_x = if cell_w >= 4.0 { 0.7 } else { 0.0 };
        let gap_y = if cell_h >= 2.6 { 0.5 } else { 0.0 };

        // Night synthwave neon underside bloom cast below active rows!
        if d.night > 0.14 {
            let bloom_y = top_py + zone_h + 0.8;
            for c in 0..BCOLS {
                let has_any = (0..vis_rows).any(|r| self.bricks[r * BCOLS + c] != 0);
                if has_any {
                    let bcx = fx0 + (c as f64 + 0.5) * cell_w;
                    let bcol = pal.bricks[c % 5];
                    soft_orb(
                        p,
                        bcx,
                        bloom_y,
                        (cell_w * 0.95).clamp(2.0, 8.0),
                        bcol,
                        d.night * (0.18 + work * 0.16),
                        true,
                    );
                }
            }
        }

        // Slow diagonal specular sheen sweeping smoothly across the tiles (alive even at idle!)
        let sheen_pos = (self.sheen_t * 0.22).rem_euclid(2.2) - 0.4;
        for r in 0..vis_rows {
            let by = top_py + r as f64 * cell_h;
            let bh = (cell_h - gap_y).max(1.0);
            for c in 0..BCOLS {
                let idx = r * BCOLS + c;
                let bx = fx0 + c as f64 * cell_w;
                let bw = (cell_w - gap_x).max(1.0);
                let fl = self.brick_flash[idx];
                let bval = self.bricks[idx];
                if bval == 0 {
                    if fl > 0.08 {
                        let fc = if self.k_blue > 0.4 {
                            pal.frost
                        } else {
                            0xffffff
                        };
                        blend_px(p, bx + bw * 0.5, by + bh * 0.5, fc, fl * 0.65, false);
                    }
                    continue;
                }
                let band = ((bval - 1) as usize) % 5;
                let diag = (c as f64 / BCOLS as f64) + (r as f64 / vis_rows.max(1) as f64) * 0.42;
                let sheen = (1.0 - ((diag - sheen_pos).abs() / 0.16).min(1.0)).powf(2.0);
                let mut col = if self.k_smoke > 0.45 && (r + c) % 3 == 0 {
                    pal.smoke_brick
                } else {
                    pal.bricks[band]
                };
                if sheen > 0.05 {
                    col = mix(col, pal.bricks_hi[band], sheen * 0.52);
                }

                if d.night > 0.55 && bw >= 3.0 && bh >= 2.0 {
                    // Night synthwave glass brick: bright neon bevel rim + luminous tinted dark core!
                    let core = mix(pal.bg_top, col, 0.36 + sheen * 0.25);
                    p.rect(bx, by, bw, bh, core, true);
                    p.rect(bx, by, bw, 1.0, pal.bricks_hi[band], true);
                    p.set(bx, by + bh - 1.0, col, true);
                    p.set(bx + bw - 1.0, by + bh - 1.0, col, true);
                } else {
                    // Sunlit Bauhaus matte ceramic tile with bevel edge
                    p.rect(bx, by, bw, bh, col, true);
                    if bh >= 2.0 {
                        p.rect(bx, by + bh - 1.0, bw, 1.0, pal.bricks_dark[band], true);
                    }
                    if bw >= 3.0 {
                        p.set(bx, by, pal.bricks_hi[band], true);
                    }
                }
                // Cracked dust line under Smoke tint
                if self.k_smoke > 0.38 && (r + c) % 2 == 0 {
                    p.dot(bx + bw * 0.5, (by + bh * 0.5) * 2.0, pal.bricks_dark[band]);
                }
            }
        }

        // Falling glowing power-up pills
        for pill in &self.pills {
            let px = fx0 + pill.x * fw;
            let py = pill.y * h;
            let pc = pal.bricks_hi[pill.band % 5];
            p.rect(px - 0.8, py, 1.8, 0.9, pc, true);
            if d.night > 0.25 {
                add_px(p, px, py, pc, 0.35);
            }
        }

        // Edge paddle lasers firing slender braille bolts (levels 7-10!)
        for lz in &self.lasers {
            let lx = fx0 + lz.x * fw;
            let ly = lz.y * h * 2.0;
            p.dot(lx, ly, pal.laser);
            p.dot(lx, (ly + 1.4).min(p.dh as f64 - 0.5), 0xffffff);
            if d.night > 0.25 {
                add_px(p, lx, lz.y * h, pal.laser, 0.32);
            }
        }

        // Shattered braille brick crumbs (+ icy sapphire sparkle on Blue!)
        for cr in &self.crumbs {
            let cx = fx0 + cr.x * fw;
            let cy = cr.y * h * 2.0;
            let cc = if self.k_smoke > 0.45 {
                pal.smoke_brick
            } else if self.k_blue > 0.45 {
                pal.frost
            } else {
                pal.bricks_hi[cr.band % 5]
            };
            p.dot(cx, cy, mix(pal.bg_bot, cc, clamp01(cr.life * 1.5)));
        }

        // Hero paddle along bottom
        let pw_norm = if d.tall { 0.28 } else { 0.20 + work * 0.04 };
        let pw = (pw_norm * fw).clamp(4.0, (fw * 0.42).max(4.0));
        let pcx = fx0 + self.paddle_x * fw;
        let px0 = (pcx - pw * 0.5).clamp(fx0, (fx0 + fw - pw).max(fx0));
        let py = (PADDLE_Y * h).min(h - 1.0);
        let pad_c = mix(pal.paddle, 0xffffff, self.paddle_flash * 0.55);
        p.rect(px0, py, pw, 1.0, pad_c, true);
        p.set(px0, py, pal.paddle_hi, true);
        p.set(px0 + pw - 1.0, py, pal.paddle_hi, true);
        // Edge laser turrets visible at levels 7-10
        if !at_rest && work > 0.56 {
            p.dot(px0 + 0.5, (py * 2.0 - 0.9).max(0.0), pal.laser);
            p.dot(px0 + pw - 0.5, (py * 2.0 - 0.9).max(0.0), pal.laser);
        }
        if d.night > 0.18 {
            soft_orb(
                p,
                px0 + pw * 0.5,
                py + 0.4,
                pw * 0.72,
                pal.ball_glow,
                d.night * 0.30,
                true,
            );
        }

        // Companions: extra colored mini-balls launching off paddle (docking neatly when idle!)
        for m in &self.crew.mates {
            let mc = companion_color(m.slot, m.seed);
            let mb = &self.mate_balls[m.slot % 4];
            let (mx, my) = if mb.launched && !resting(Some(m)) && !at_rest && !m.leaving {
                (fx0 + mb.x * fw, mb.y * h)
            } else {
                let off = (m.slot as f64 - 1.5) * (pw * 0.20).clamp(1.0, 2.5);
                (
                    (px0 + pw * 0.5 + off).clamp(fx0 + 0.5, fx0 + fw - 0.5),
                    (py - 0.75).max(0.5),
                )
            };
            if m.waiting && beckon(m, d.t) {
                p.lamp(mx, my, 0xffe066);
            } else if finished(Some(m)) {
                p.dot(mx, (my - (1.0 - m.here) * 3.0).max(0.0) * 2.0, mc);
            } else if failed(Some(m)) {
                p.dot(mx, my * 2.0, pal.smoke_brick);
            } else {
                p.dot(mx, my * 2.0, mc);
                p.set(mx, my, mix(pal.bg_bot, mc, m.here), true);
            }
        }

        // Hero & multiball spheres with glowing rebound trails!
        for b in &self.balls {
            if !at_rest {
                for (ti, &(tx, ty)) in b.trail.iter().enumerate() {
                    let f = (1.0 - ti as f64 / 4.0) * 0.75;
                    let tc = if self.k_blue > 0.45 {
                        pal.frost
                    } else {
                        pal.ball_glow
                    };
                    p.dot(fx0 + tx * fw, ty * h * 2.0, mix(pal.bg_bot, tc, f));
                }
            }
            let bx = fx0 + b.x * fw;
            let by = if at_rest && b.hero {
                (py - 0.85).max(0.5)
            } else {
                b.y * h
            };
            if d.night > 0.16 || work > 0.65 {
                soft_orb(p, bx, by, 2.4, pal.ball_glow, 0.28 + d.night * 0.30, true);
            }
            if b.hero {
                // Hero ball stays crisp & bright as a waiting-exempt lamp!
                p.lamp(bx, by, pal.ball);
            } else {
                p.set(bx, by, pal.ball, true);
            }
            p.dot(bx, by * 2.0, 0xffffff);
        }
    }
}

impl Scene for Breakout {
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

        self.sheen_t += if at_rest { 0.035 } else { 0.08 + work * 0.12 };
        self.paddle_flash = (self.paddle_flash - 0.12).max(0.0);
        self.wave_drop = approach(self.wave_drop, 0.0, 0.12);
        for fl in &mut self.brick_flash {
            *fl = (*fl - 0.12).max(0.0);
        }

        let h = (d.rows * 2).max(6) as f64;
        let vis_rows = Self::visible_rows(d.tall, h);
        let zone_bot = Self::brick_zone_bottom(d.tall, h);
        let pw = if d.tall { 0.28 } else { 0.20 + work * 0.04 };

        if at_rest {
            // Smoothly return paddle to center, dock ball magnetically right on top!
            self.paddle_x = approach(self.paddle_x, 0.5, 0.12);
            self.balls.truncate(1);
            if let Some(hb) = self.balls.first_mut() {
                hb.x = self.paddle_x;
                hb.y = PADDLE_Y - 0.06;
                hb.trail = [(hb.x, hb.y); 4];
            }
            for mb in &mut self.mate_balls {
                mb.launched = false;
            }
            self.lasers.clear();
            self.pills.clear();
            if !self.was_resting {
                self.seed_canopy(d.tall);
            }
            self.was_resting = true;
        } else {
            if self.was_resting {
                // Launch crisp angled rally!
                let dir = if self.rng.f() < 0.5 { -1.0 } else { 1.0 };
                if let Some(hb) = self.balls.first_mut() {
                    hb.vx = dir * (0.015 + self.rng.f() * 0.008);
                    hb.vy = -0.024;
                }
                self.was_resting = false;
            }

            // Multiball split at high work (levels 7-10)
            let want_balls = if work > 0.84 {
                3
            } else if work > 0.60 {
                2
            } else {
                1
            };
            while self.balls.len() < want_balls {
                let sign = if self.balls.len() % 2 == 0 { 1.0 } else { -1.0 };
                let x = self.paddle_x;
                let y = PADDLE_Y - 0.06;
                self.balls.push(Ball {
                    x,
                    y,
                    vx: sign * (0.016 + self.rng.f() * 0.007),
                    vy: -(0.022 + self.rng.f() * 0.006),
                    trail: [(x, y); 4],
                    hero: false,
                });
            }
            if self.balls.len() > want_balls {
                self.balls.truncate(want_balls);
            }

            // Predictive smooth paddle tracking toward lowest descending ball
            let mut target_x = 0.5;
            let mut best_score = -1.0;
            for b in &self.balls {
                let score = if b.vy > 0.0 { b.y + 0.6 } else { b.y * 0.4 };
                if score > best_score {
                    best_score = score;
                    if b.vy > 0.001 {
                        let dt = ((PADDLE_Y - b.y) / b.vy).clamp(0.0, 22.0);
                        let mut pred = b.x + b.vx * dt;
                        for _ in 0..4 {
                            if pred < 0.0 {
                                pred = -pred;
                            } else if pred > 1.0 {
                                pred = 2.0 - pred;
                            } else {
                                break;
                            }
                        }
                        target_x = pred;
                    } else {
                        target_x = b.x;
                    }
                }
            }
            let track_k = lerp(0.14, 0.34, work);
            self.paddle_x = approach(
                self.paddle_x,
                target_x.clamp(pw * 0.5, 1.0 - pw * 0.5),
                track_k,
            );

            // Step balls scaled by activity speed
            let speed_scale = lerp(0.72, 1.65, work);
            let ball_count = self.balls.len();
            for bi in 0..ball_count {
                let b = self.balls[bi].clone();
                let mut tr = b.trail;
                tr[3] = tr[2];
                tr[2] = tr[1];
                tr[1] = tr[0];
                tr[0] = (b.x, b.y);
                let (nx, ny, nvx, nvy, hp) = self.step_ball_collide(
                    b.x,
                    b.y,
                    b.vx * speed_scale,
                    b.vy * speed_scale,
                    work,
                    vis_rows,
                    zone_bot,
                    pw,
                );
                let inv = 1.0 / speed_scale.max(0.1);
                let slot = &mut self.balls[bi];
                slot.x = nx;
                slot.y = ny;
                slot.vx = nvx * inv;
                slot.vy = nvy * inv;
                slot.trail = tr;
                if hp {
                    self.paddle_flash = 0.85;
                }
            }

            // Step companion mini-balls
            for slot in 0..4 {
                let active_mate = self
                    .crew
                    .in_slot(slot)
                    .is_some_and(|m| !m.leaving && m.busy >= 0.5);
                if active_mate {
                    if !self.mate_balls[slot].launched {
                        let sign = if slot % 2 == 0 { -1.0 } else { 1.0 };
                        self.mate_balls[slot] = MateBall {
                            x: self.paddle_x,
                            y: PADDLE_Y - 0.06,
                            vx: sign * (0.012 + slot as f64 * 0.002),
                            vy: -0.020,
                            launched: true,
                        };
                    } else {
                        let mb = self.mate_balls[slot].clone();
                        let (nx, ny, nvx, nvy, _) = self.step_ball_collide(
                            mb.x,
                            mb.y,
                            mb.vx,
                            mb.vy,
                            work * 0.6,
                            vis_rows,
                            zone_bot,
                            pw * 1.2,
                        );
                        self.mate_balls[slot].x = nx;
                        self.mate_balls[slot].y = ny;
                        self.mate_balls[slot].vx = nvx;
                        self.mate_balls[slot].vy = nvy;
                    }
                } else {
                    self.mate_balls[slot].launched = false;
                }
            }

            // Edge paddle lasers at levels 7-10
            if work > 0.56 {
                self.laser_cd -= 1.0 + (work - 0.56) * 2.5;
                if self.laser_cd <= 0.0 && self.lasers.len() < 8 {
                    self.lasers.push(Laser {
                        x: (self.paddle_x - pw * 0.44).clamp(0.04, 0.96),
                        y: PADDLE_Y - 0.04,
                    });
                    self.lasers.push(Laser {
                        x: (self.paddle_x + pw * 0.44).clamp(0.04, 0.96),
                        y: PADDLE_Y - 0.04,
                    });
                    self.laser_cd = lerp(22.0, 9.0, (work - 0.56) / 0.44);
                }
            }
            let top_y = 0.04 + self.wave_drop;
            let row_h = ((zone_bot - 0.04) / vis_rows.max(1) as f64).max(0.03);
            let mut keep_lasers = Vec::with_capacity(self.lasers.len());
            let old_lasers = std::mem::take(&mut self.lasers);
            for mut lz in old_lasers {
                lz.y -= 0.048;
                let mut hit = false;
                if lz.y >= top_y && lz.y < top_y + row_h * vis_rows as f64 {
                    let r = ((lz.y - top_y) / row_h).floor() as usize;
                    let c = (lz.x * BCOLS as f64).floor().clamp(0.0, (BCOLS - 1) as f64) as usize;
                    if r < vis_rows && self.bricks[r * BCOLS + c] != 0 {
                        self.hit_brick(r, c, work, zone_bot, vis_rows);
                        hit = true;
                    }
                }
                if !hit && lz.y > 0.02 {
                    keep_lasers.push(lz);
                }
            }
            self.lasers = keep_lasers;

            // Falling power-up pills
            for pill in &mut self.pills {
                pill.y += 0.015;
                if pill.y >= PADDLE_Y - 0.02 && (pill.x - self.paddle_x).abs() <= pw * 0.65 {
                    self.paddle_flash = 1.0;
                    pill.y = 2.0;
                }
            }
            self.pills.retain(|pl| pl.y < 1.0);

            // Regenerate fresh wave gliding smoothly down when nearly cleared!
            let total = vis_rows * BCOLS;
            if self.count_live(vis_rows) <= (total / 4).max(2) {
                self.seed_canopy(d.tall);
                self.wave_drop = -0.09;
            }
        }

        // Crumbs fall smoothly with gravity
        for cr in &mut self.crumbs {
            cr.x += cr.vx;
            cr.y += cr.vy;
            cr.vy += 0.0018;
            cr.life -= 0.036;
        }
        self.crumbs.retain(|cr| cr.life > 0.0 && cr.y < 1.02);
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
