//! Breakout: full-frame high-contrast Arkanoid / Synthwave brick-breaker.
//! Day frames gleaming sunlit enamel bricks and a pearl-gold chrome ball over
//! a rich Mediterranean cobalt-slate diamond mosaic; night transforms into an
//! obsidian Synthwave Outrun glass cabinet with a scrolling perspective horizon
//! grid and additive neon brick bloom. Features an inertial predictive paddle
//! with thruster sparks and bounce recoil, a sliding golden deflector bumper,
//! four power-up capsules (Wide, Multiball, Twin Laser, and Piercing Fireball),
//! tapered comet trails, expanding shockwave rings, and companion mini-balls.

use std::f64::consts::{PI, TAU};

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, finished, resting, Crew};
use crate::flow::palette::tint_to;
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, clamp01, mix};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, companion_color, custom_def, ease_tint, hero_tint, lerp,
    shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("breakout", 205.0, |seed| Box::new(Breakout::new(seed)));

const MAX_COLS: usize = 16;
const MAX_ROWS: usize = 7;
const PADDLE_Y: f64 = 0.89;
const DEFLECTOR_Y: f64 = 0.63;
const TRAIL_LEN: usize = 8;
const MATE_TRAIL_LEN: usize = 5;

const NAT_BRICKS_DAY: [u32; 6] = [
    0xf24f44, // vermilion coral
    0xf79824, // sunlit tangerine
    0xf5cf2c, // gleaming gold
    0x2fd178, // emerald enamel
    0x24bde8, // mediterranean cyan
    0xa566f5, // vivid iris
];

const NAT_BRICKS_NIGHT: [u32; 6] = [
    0xff3377, // outrun magenta
    0xff8a1f, // solar orange
    0xffe135, // laser gold
    0x2eff9b, // neon mint
    0x24ecff, // cyber cyan
    0xb45eff, // ultraviolet
];

const HUE_OFFSETS: [f64; 6] = [-62.0, -34.0, -12.0, 12.0, 38.0, 66.0];

#[inline]
fn put_i(p: &mut Painter, x: i32, y: i32, color: u32, keep: bool) {
    if x >= 0 && y >= 0 && (x as usize) < p.w && (y as usize) < p.h {
        p.set(x as f64, y as f64, color, keep);
    }
}

/// Place a braille dot ONLY when its 2x2 terminal cell contains no solid `keep` geometry.
#[inline]
fn safe_dot(p: &mut Painter, dx: f64, dy: f64, color: u32) {
    if !dx.is_finite() || !dy.is_finite() || dx < 0.0 || dy < 0.0 {
        return;
    }
    let ix = dx as usize;
    let iy = dy as usize;
    if ix >= p.dw || iy >= p.dh {
        return;
    }
    let cx = ix >> 1;
    let cy = iy >> 2;
    let k0 = 2 * cy * p.w + 2 * cx;
    if p.keep[k0] != 0 || p.keep[k0 + 1] != 0 || p.keep[k0 + p.w] != 0 || p.keep[k0 + p.w + 1] != 0
    {
        return;
    }
    p.dot(ix as f64, iy as f64, color);
}

fn safe_dot_ring(p: &mut Painter, cx: f64, cy: f64, r: f64, color: u32) {
    if r < 0.4 {
        safe_dot(p, cx, cy, color);
        return;
    }
    let steps = (r * TAU * 1.35).ceil().max(8.0) as usize;
    for i in 0..steps {
        let ang = (i as f64 / steps as f64) * TAU;
        safe_dot(p, cx + ang.cos() * r, cy + ang.sin() * r, color);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PowerKind {
    Wide,
    Multi,
    Laser,
    Fireball,
}

#[derive(Clone, Debug)]
struct Ball {
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    trail: [(f64, f64); TRAIL_LEN],
    hero: bool,
    fire: bool,
}

#[derive(Clone, Debug)]
struct MateBall {
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    trail: [(f64, f64); MATE_TRAIL_LEN],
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
    fire: bool,
    dust: bool,
}

#[derive(Clone, Debug)]
struct Ring {
    x: f64,
    y: f64,
    r: f64,
    max_r: f64,
    life: f64,
    kind: u8, // 0 = power catch, 1 = fireball smash, 2 = bumper/frost
}

#[derive(Clone, Debug)]
struct Pill {
    x: f64,
    y: f64,
    kind: PowerKind,
    phase: f64,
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
    bcols: usize,
    brows: usize,
    wave_idx: usize,
    bricks: [u8; MAX_COLS * MAX_ROWS],
    brick_flash: [f64; MAX_COLS * MAX_ROWS],
    wave_drop: f64,
    sheen_t: f64,
    grid_scroll: f64,
    paddle_x: f64,
    paddle_vx: f64,
    paddle_w_bonus: f64,
    paddle_flash: f64,
    paddle_recoil: f64,
    deflector_x: f64,
    deflector_dir: f64,
    deflector_flash: f64,
    left_rail_flash: f64,
    left_rail_y: f64,
    right_rail_flash: f64,
    right_rail_y: f64,
    wide_timer: f64,
    laser_timer: f64,
    fire_timer: f64,
    balls: Vec<Ball>,
    mate_balls: [MateBall; 4],
    crumbs: Vec<Crumb>,
    rings: Vec<Ring>,
    pills: Vec<Pill>,
    lasers: Vec<Laser>,
    laser_cd: f64,
    was_resting: bool,
    k_smoke: f64,
    k_blue: f64,
}

struct Pal {
    bg_top: u32,
    bg_mid: u32,
    bg_bot: u32,
    mosaic_hi: u32,
    horizon_glow: u32,
    grid_line: u32,
    rail: u32,
    rail_hi: u32,
    mortar: u32,
    bricks: [u32; 6],
    bricks_hi: [u32; 6],
    bricks_dark: [u32; 6],
    bricks_core: [u32; 6],
    paddle: u32,
    paddle_hi: u32,
    paddle_dark: u32,
    paddle_core: u32,
    deflector: u32,
    deflector_hi: u32,
    ball: u32,
    ball_glow: u32,
    fire_core: u32,
    fire_mid: u32,
    fire_tail: u32,
    laser: u32,
    pill_wide: u32,
    pill_multi: u32,
    pill_laser: u32,
    pill_fire: u32,
    smoke_brick: u32,
    smoke_hi: u32,
    smoke_crack: u32,
    frost: u32,
    frost_hi: u32,
}

impl Breakout {
    fn new(seed: f64) -> Self {
        let mut s = Self {
            ps: PixelScene::new(seed),
            rng: Rng::new(seed * 83.0 + 11.0),
            crew: Crew::new(4, 20.0, 28.0),
            bcols: 10,
            brows: 4,
            wave_idx: 0,
            bricks: [0; MAX_COLS * MAX_ROWS],
            brick_flash: [0.0; MAX_COLS * MAX_ROWS],
            wave_drop: 0.0,
            sheen_t: seed * 1.6,
            grid_scroll: seed * 0.4,
            paddle_x: 0.5,
            paddle_vx: 0.0,
            paddle_w_bonus: 0.0,
            paddle_flash: 0.0,
            paddle_recoil: 0.0,
            deflector_x: 0.5,
            deflector_dir: 1.0,
            deflector_flash: 0.0,
            left_rail_flash: 0.0,
            left_rail_y: 0.5,
            right_rail_flash: 0.0,
            right_rail_y: 0.5,
            wide_timer: 0.0,
            laser_timer: 0.0,
            fire_timer: 0.0,
            balls: vec![Ball {
                x: 0.5,
                y: PADDLE_Y - 0.06,
                vx: 0.013,
                vy: -0.022,
                trail: [(0.5, PADDLE_Y - 0.06); TRAIL_LEN],
                hero: true,
                fire: false,
            }],
            mate_balls: std::array::from_fn(|i| {
                let x = 0.42 + i as f64 * 0.05;
                let y = PADDLE_Y - 0.06;
                MateBall {
                    x,
                    y,
                    vx: if i % 2 == 0 { -0.013 } else { 0.013 },
                    vy: -0.020,
                    trail: [(x, y); MATE_TRAIL_LEN],
                    launched: false,
                }
            }),
            crumbs: Vec::new(),
            rings: Vec::new(),
            pills: Vec::new(),
            lasers: Vec::new(),
            laser_cd: 16.0,
            was_resting: true,
            k_smoke: 0.0,
            k_blue: 0.0,
        };
        s.seed_canopy(10, 4, false, true);
        s
    }

    fn grid_dims(pw: usize, ph: usize, tall: bool) -> (usize, usize) {
        if tall {
            (10, 7)
        } else if pw >= 160 && ph <= 12 {
            (16, 3)
        } else if pw < 18 {
            (6, 2)
        } else if ph <= 10 {
            (10, 3)
        } else {
            (10, 4)
        }
    }

    fn brick_zone_bottom(tall: bool, h: f64) -> f64 {
        if tall {
            0.46
        } else if h <= 8.5 {
            0.43
        } else if h <= 16.5 {
            0.54
        } else {
            0.46
        }
    }

    fn seed_canopy(&mut self, bcols: usize, brows: usize, tall: bool, full_mosaic: bool) {
        self.bcols = bcols.clamp(4, MAX_COLS);
        self.brows = brows.clamp(2, MAX_ROWS);
        self.bricks.fill(0);
        self.brick_flash.fill(0.0);
        let pat = if full_mosaic { 0 } else { self.wave_idx % 4 };
        for r in 0..self.brows {
            for c in 0..self.bcols {
                let idx = r * MAX_COLS + c;
                let dist_mid = ((c as f64 + 0.5) - self.bcols as f64 * 0.5).abs();
                let band = match pat {
                    1 => ((r + (dist_mid as usize)) % 6) as u8 + 1,
                    2 => ((r * 2 + c / 2) % 6) as u8 + 1,
                    3 => ((c + r) % 6) as u8 + 1,
                    _ => ((r + (c / 2) % 2) % 6) as u8 + 1,
                };
                let present = if tall {
                    // Iconic 10x7 chevron tower on tall spine!
                    if r < 4 {
                        true
                    } else {
                        let notch = (r - 3) as f64 * 1.15;
                        dist_mid >= notch || (r == 4 && dist_mid < 0.8)
                    }
                } else if full_mosaic || pat == 0 || self.brows <= 2 {
                    true
                } else {
                    match pat {
                        1 => r < self.brows - 1 || dist_mid >= 1.2,
                        2 => !(r == self.brows - 1 && (c == 0 || c + 1 == self.bcols)),
                        _ => !(r == self.brows - 2 && c % 4 == 2),
                    }
                };
                self.bricks[idx] = if present { band } else { 0 };
            }
        }
        self.wave_drop = 0.0;
    }

    fn palette(&self, d: &PixelDials) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let bg_hue = hue.map(|h| shift_hue(h, -18.0));
        let warm_hue = hue.map(|h| shift_hue(h, 42.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;
        let at = |c: u32, sa: f64, ba: f64| apply_tints(c, s, b, 0x4b4f58, sa, ba);

        // Day = rich sunlit Mediterranean cobalt-slate arcade canvas (high contrast, NO drab beige!)
        // Night = obsidian Synthwave Outrun glass cabinet with glowing perspective horizon!
        let bg_top = at(
            mix(
                wash_tint(0x1b3d62, bg_hue, 0.72, 0.11),
                wash_tint(0x040512, bg_hue, 0.50, 0.06),
                n,
            ),
            0.66,
            0.76,
        );
        let bg_mid = at(
            mix(
                wash_tint(0x153152, hue, 0.68, 0.10),
                wash_tint(0x150d2e, hue, 0.62, 0.10),
                n,
            ),
            0.66,
            0.76,
        );
        let bg_bot = at(
            mix(
                wash_tint(0x0d213a, bg_hue, 0.70, 0.10),
                wash_tint(0x070b1e, bg_hue, 0.52, 0.07),
                n,
            ),
            0.66,
            0.78,
        );
        let mosaic_hi = at(
            mix(
                wash_tint(0x2a5682, hue, 0.72, 0.12),
                wash_tint(0x1a1c3f, hue, 0.60, 0.10),
                n,
            ),
            0.64,
            0.74,
        );
        let horizon_glow = at(hero_tint(0xff429e, warm_hue, 0.21), 0.66, 0.72);
        let grid_line = at(hero_tint(0x4f7cff, hue, 0.20), 0.62, 0.70);
        let rail = at(
            mix(
                hero_tint(0x6e98c4, hue, 0.19),
                hero_tint(0x3a64b0, hue, 0.20),
                n,
            ),
            0.58,
            0.68,
        );
        let rail_hi = mix(rail, 0xffffff, 0.62);
        let mortar = mix(bg_top, 0x050812, 0.65);

        let mut bricks = [0u32; 6];
        let mut bricks_hi = [0u32; 6];
        let mut bricks_dark = [0u32; 6];
        let mut bricks_core = [0u32; 6];
        for i in 0..6 {
            let nat = mix(NAT_BRICKS_DAY[i], NAT_BRICKS_NIGHT[i], n);
            let shifted = match hue {
                Some(h) => tint_to(nat, shift_hue(h, HUE_OFFSETS[i]), 0.20),
                None => nat,
            };
            let bc = at(shifted, 0.72, 0.80);
            bricks[i] = bc;
            bricks_hi[i] = mix(
                bc,
                if b > 0.4 { 0xdcf8ff } else { 0xffffff },
                0.50 + n * 0.18,
            );
            bricks_dark[i] = mix(bc, 0x060914, 0.52 + n * 0.18);
            bricks_core[i] = mix(bg_top, bc, 0.34);
        }

        let paddle = at(hero_tint(mix(0x38b6ff, 0x2ce4ff, n), hue, 0.21), 0.58, 0.68);
        let paddle_hi = mix(paddle, 0xffffff, 0.65);
        let paddle_dark = mix(paddle, 0x081020, 0.48);
        let paddle_core = if b > 0.45 { 0xd8f8ff } else { 0xfff3b8 };

        let deflector = at(mix(0xf4c438, 0xffd84d, n), 0.68, 0.72);
        let deflector_hi = mix(deflector, 0xffffff, 0.68);

        let ball_glow = at(
            mix(
                hero_tint(0xffd466, warm_hue, 0.19),
                hero_tint(0x46e6ff, hue, 0.21),
                n,
            ),
            0.55,
            0.60,
        );
        // Blazing high-contrast gleaming pearl-gold chrome ball by day, bright cyan-white plasma by night!
        let ball = mix(0xfff7dc, mix(ball_glow, 0xffffff, 0.78), n);
        let laser = mix(hero_tint(0xff4c72, warm_hue, 0.21), 0x9ef0ff, b);

        Pal {
            bg_top,
            bg_mid,
            bg_bot,
            mosaic_hi,
            horizon_glow,
            grid_line,
            rail,
            rail_hi,
            mortar,
            bricks,
            bricks_hi,
            bricks_dark,
            bricks_core,
            paddle,
            paddle_hi,
            paddle_dark,
            paddle_core,
            deflector,
            deflector_hi,
            ball,
            ball_glow,
            fire_core: 0xfff6cc,
            fire_mid: 0xff8c1a,
            fire_tail: 0xff3b1f,
            laser,
            pill_wide: at(0x36f092, 0.60, 0.65),
            pill_multi: at(0x66b8ff, 0.60, 0.65),
            pill_laser: at(0xff4d7a, 0.60, 0.65),
            pill_fire: at(0xff9a24, 0.60, 0.65),
            smoke_brick: mix(0x6c707a, 0x363a44, n * 0.55),
            smoke_hi: mix(0x959aa6, 0x5d6270, n * 0.55),
            smoke_crack: mix(0x282b33, 0x15171d, n * 0.55),
            frost: 0x8beeff,
            frost_hi: 0xdffaff,
        }
    }

    fn count_live(&self) -> usize {
        let mut n = 0;
        for r in 0..self.brows {
            for c in 0..self.bcols {
                if self.bricks[r * MAX_COLS + c] != 0 {
                    n += 1;
                }
            }
        }
        n
    }

    fn spawn_dust_puff(&mut self, x: f64, y: f64, count: usize) {
        for _ in 0..count {
            if self.crumbs.len() >= 84 {
                break;
            }
            self.crumbs.push(Crumb {
                x: x + (self.rng.f() - 0.5) * 0.03,
                y: y + (self.rng.f() - 0.5) * 0.02,
                vx: (self.rng.f() - 0.5) * 0.018,
                vy: (self.rng.f() - 0.65) * 0.018,
                life: 0.45 + self.rng.f() * 0.35,
                band: 0,
                fire: false,
                dust: true,
            });
        }
    }

    fn hit_brick(&mut self, r: usize, c: usize, work: f64, zone_bot: f64, fireball: bool) {
        let idx = r * MAX_COLS + c;
        let bval = self.bricks[idx];
        if bval == 0 {
            return;
        }
        let band = ((bval - 1) as usize) % 6;
        self.bricks[idx] = 0;
        self.brick_flash[idx] = 1.0;

        let bx = (c as f64 + 0.5) / self.bcols.max(1) as f64;
        let by = 0.05 + ((r as f64 + 0.5) / self.brows.max(1) as f64) * (zone_bot - 0.05);

        let count = if fireball {
            6
        } else if work > 0.72 {
            5
        } else {
            3
        };
        for _ in 0..count {
            if self.crumbs.len() < 84 {
                self.crumbs.push(Crumb {
                    x: bx + (self.rng.f() - 0.5) * 0.05,
                    y: by + (self.rng.f() - 0.5) * 0.03,
                    vx: (self.rng.f() - 0.5) * if fireball { 0.032 } else { 0.022 },
                    vy: (self.rng.f() - 0.68) * if fireball { 0.030 } else { 0.024 },
                    life: 0.55 + self.rng.f() * 0.45,
                    band,
                    fire: fireball,
                    dust: self.k_smoke > 0.45,
                });
            }
        }
        if (fireball || self.k_blue > 0.55) && self.rings.len() < 8 {
            self.rings.push(Ring {
                x: bx,
                y: by,
                r: 0.6,
                max_r: if fireball { 4.8 } else { 3.2 },
                life: 1.0,
                kind: if fireball { 1 } else { 2 },
            });
        }
        // Drop animated glowing power-up capsule!
        if work > 0.18 && self.pills.len() < 4 && self.rng.f() < (0.13 + work * 0.07) {
            let roll = self.rng.f();
            let kind = if roll < 0.27 {
                PowerKind::Wide
            } else if roll < 0.54 {
                PowerKind::Multi
            } else if roll < 0.78 {
                PowerKind::Laser
            } else {
                PowerKind::Fireball
            };
            self.pills.push(Pill {
                x: bx,
                y: by,
                kind,
                phase: self.rng.f() * TAU,
            });
        }
        // Level 10 fiery chain-reaction spark to adjacent brick!
        if (fireball || work > 0.88) && self.rng.f() < 0.28 && c + 1 < self.bcols {
            let nidx = idx + 1;
            if self.bricks[nidx] != 0 {
                self.bricks[nidx] = 0;
                self.brick_flash[nidx] = 0.9;
            }
        }
    }

    fn apply_power(&mut self, kind: PowerKind, px: f64) {
        self.paddle_flash = 1.0;
        if self.rings.len() < 8 {
            self.rings.push(Ring {
                x: px,
                y: PADDLE_Y - 0.03,
                r: 0.8,
                max_r: 5.5,
                life: 1.0,
                kind: if kind == PowerKind::Fireball { 1 } else { 0 },
            });
        }
        match kind {
            PowerKind::Wide => {
                self.wide_timer = 190.0;
            }
            PowerKind::Multi => {
                while self.balls.len() < 3 {
                    let sign = if self.balls.len() % 2 == 0 { 1.0 } else { -1.0 };
                    let (sx, sy) = self
                        .balls
                        .first()
                        .map_or((self.paddle_x, PADDLE_Y - 0.07), |b| (b.x, b.y));
                    self.balls.push(Ball {
                        x: sx,
                        y: sy,
                        vx: sign * (0.015 + self.rng.f() * 0.007),
                        vy: -(0.021 + self.rng.f() * 0.006),
                        trail: [(sx, sy); TRAIL_LEN],
                        hero: false,
                        fire: false,
                    });
                }
            }
            PowerKind::Laser => {
                self.laser_timer = 180.0;
                self.laser_cd = self.laser_cd.min(4.0);
            }
            PowerKind::Fireball => {
                self.fire_timer = 150.0;
                if let Some(hb) = self.balls.first_mut() {
                    hb.fire = true;
                }
            }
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
        zone_bot: f64,
        pw: f64,
        has_deflector: bool,
        fireball: bool,
    ) -> (f64, f64, f64, f64, bool) {
        let mut x = bx + bvx;
        let mut y = by + bvy;
        let mut vx = bvx;
        let mut vy = bvy;
        let mut hit_pad = false;

        // Glowing metallic side & top bumper rails
        if x < 0.025 {
            x = 0.025;
            vx = vx.abs();
            self.left_rail_flash = 0.9;
            self.left_rail_y = y;
            if self.k_smoke > 0.4 {
                self.spawn_dust_puff(0.03, y, 2);
            }
        } else if x > 0.975 {
            x = 0.975;
            vx = -vx.abs();
            self.right_rail_flash = 0.9;
            self.right_rail_y = y;
            if self.k_smoke > 0.4 {
                self.spawn_dust_puff(0.97, y, 2);
            }
        }
        if y < 0.025 {
            y = 0.025;
            vy = vy.abs();
        }

        // Moving golden-chrome mid-screen deflector bumper bar (levels 5..10)
        if has_deflector {
            let def_hw = 0.085;
            if (x - self.deflector_x).abs() <= def_hw
                && ((by < DEFLECTOR_Y - 0.02 && y >= DEFLECTOR_Y - 0.025 && vy > 0.0)
                    || (by > DEFLECTOR_Y + 0.02 && y <= DEFLECTOR_Y + 0.025 && vy < 0.0))
            {
                if vy > 0.0 {
                    y = DEFLECTOR_Y - 0.028;
                    vy = -vy.abs();
                } else {
                    y = DEFLECTOR_Y + 0.028;
                    vy = vy.abs();
                }
                let off = (x - self.deflector_x) / def_hw;
                vx = (vx + off * 0.008).clamp(-0.032, 0.032);
                self.deflector_flash = 1.0;
                if self.crumbs.len() < 80 {
                    for _ in 0..3 {
                        self.crumbs.push(Crumb {
                            x,
                            y: DEFLECTOR_Y,
                            vx: (self.rng.f() - 0.5) * 0.024,
                            vy: -vy.signum() * (0.006 + self.rng.f() * 0.014),
                            life: 0.45 + self.rng.f() * 0.25,
                            band: 2,
                            fire: false,
                            dust: self.k_smoke > 0.45,
                        });
                    }
                }
            }
        }

        // Brick collision (Fireball PIERCING mode punches straight through entire vertical stacks!)
        let top_y = 0.04 + self.wave_drop;
        let row_h = ((zone_bot - 0.04) / self.brows.max(1) as f64).max(0.03);
        if y >= top_y && y < top_y + row_h * self.brows as f64 {
            let r = ((y - top_y) / row_h).floor() as usize;
            let c = (x * self.bcols as f64)
                .floor()
                .clamp(0.0, (self.bcols.saturating_sub(1)) as f64) as usize;
            if r < self.brows && self.bricks[r * MAX_COLS + c] != 0 {
                self.hit_brick(r, c, work, zone_bot, fireball);
                if !fireball {
                    let prev_r = ((by - top_y) / row_h).floor() as i32;
                    if prev_r != r as i32 {
                        vy = -vy;
                    } else {
                        vx = -vx;
                    }
                }
            }
        }

        // Paddle bounce with smooth angled rebound
        if vy > 0.0 && (PADDLE_Y - 0.036..=PADDLE_Y + 0.055).contains(&y) {
            let off = x - self.paddle_x;
            if off.abs() <= pw * 0.68 {
                y = PADDLE_Y - 0.038;
                let speed = (vx * vx + vy * vy).sqrt().max(0.018);
                let ang = (off / (pw * 0.68).max(0.05)).clamp(-0.86, 0.86) * (PI * 0.35);
                vx = ang.sin() * speed + self.paddle_vx * 0.16;
                vy = -(ang.cos() * speed).abs().max(0.011);
                hit_pad = true;
            }
        }

        // Safety catch near bottom so autonomous rallies stay seamless
        if y > 0.975 {
            y = PADDLE_Y - 0.042;
            x = self.paddle_x;
            vy = -vy.abs().max(0.019);
            vx = if (self.sheen_t * 3.1).sin() >= 0.0 {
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
        let n = d.night;
        let rail_w: usize = if p.w >= 20 { 1 } else { 0 };
        let fx0 = rail_w as f64;
        let fw_i = p.w.saturating_sub(rail_w * 2).max(4);
        let fw = fw_i as f64;

        // 1. Rich high-contrast animated backdrop!
        //    Day: Mediterranean cobalt-slate with drifting geometric diamond mosaic shimmer
        //    Night: Synthwave Outrun void with scrolling perspective horizon grid!
        let horizon_y = if d.tall { 0.48 } else { 0.44 };
        let h_den = p.h.max(1) as f64;
        let drift = self.sheen_t * 0.45;
        for y in 0..p.h {
            let fy = y as f64 / h_den;
            let mut row_c = if fy < horizon_y {
                mix(pal.bg_top, pal.bg_mid, fy / horizon_y.max(0.01))
            } else {
                mix(
                    pal.bg_mid,
                    pal.bg_bot,
                    (fy - horizon_y) / (1.0 - horizon_y).max(0.01),
                )
            };
            // Subtle glowing synthwave horizon line at night
            let h_dist = (fy - horizon_y).abs();
            if n > 0.2 && h_dist < 0.055 {
                let hg = (1.0 - h_dist / 0.055).powi(2) * n * 0.44;
                row_c = mix(row_c, pal.horizon_glow, hg);
            }
            // Perspective scrolling horizontal grid line factor (night)
            let mut h_grid_k = 0.0;
            let depth = if fy > horizon_y + 0.015 {
                (fy - horizon_y) / (1.0 - horizon_y).max(0.01)
            } else {
                0.0
            };
            if n > 0.22 && depth > 0.0 && p.h >= 8 {
                let z = (1.15 / (depth + 0.14)) - self.grid_scroll * 1.4;
                let frac = z.rem_euclid(1.0);
                let line = (frac.min(1.0 - frac) * 7.5).min(1.0);
                h_grid_k = (1.0 - line) * (0.28 + depth * 0.72) * n * 0.56;
            }
            for x in 0..p.w {
                let mut c = row_c;
                if n < 0.88 {
                    // Day sunlit drifting geometric diamond mosaic shimmer
                    let u = x as f64 * 0.26 + drift;
                    let v = y as f64 * 0.52 - drift * 0.45;
                    let du = (u.rem_euclid(2.0) - 1.0).abs();
                    let dv = (v.rem_euclid(2.0) - 1.0).abs();
                    let diamond = ((du + dv) - 0.92).abs();
                    let wave =
                        (x as f64 * 0.11 - y as f64 * 0.18 - self.sheen_t * 0.55).sin() * 0.5 + 0.5;
                    let edge = clamp01(1.0 - diamond * 4.5);
                    let day_vis = (1.0 - n) * (0.14 + wave * 0.18);
                    if edge > 0.02 {
                        c = mix(c, pal.mosaic_hi, edge * day_vis);
                    }
                }
                if n > 0.22 && depth > 0.0 {
                    let v_grid_k = if p.w >= 24 {
                        // Radiating perspective vertical lines from vanishing point!
                        let nx = (x as f64 + 0.5 - w * 0.5) / (w * 0.5).max(1.0);
                        let world_x = nx / (depth + 0.18) * 1.65;
                        let vfrac = world_x.rem_euclid(1.0);
                        let vline = (vfrac.min(1.0 - vfrac) * 9.0).min(1.0);
                        (1.0 - vline) * (0.22 + depth * 0.78) * n * 0.48
                    } else {
                        0.0
                    };
                    let gk = h_grid_k.max(v_grid_k);
                    if gk > 0.02 {
                        let gcol = mix(pal.horizon_glow, pal.grid_line, clamp01(depth * 1.1));
                        c = mix(c, gcol, gk);
                    }
                }
                p.set(x as f64, y as f64, c, false);
            }
        }

        // 2. Night synthwave neon underside bloom bleeding beneath active bricks
        let zone_bot = Self::brick_zone_bottom(d.tall, h);
        let top_py = (0.04 + self.wave_drop) * h;
        let zone_h = ((zone_bot - 0.04) * h).max(2.0);
        let cell_h = zone_h / self.brows.max(1) as f64;
        let cell_w = fw / self.bcols.max(1) as f64;

        if n > 0.16 {
            let bloom_y = top_py + zone_h + 0.8;
            for c in 0..self.bcols {
                let lowest = (0..self.brows)
                    .rev()
                    .find(|&r| self.bricks[r * MAX_COLS + c] != 0);
                if let Some(lr) = lowest {
                    let bval = self.bricks[lr * MAX_COLS + c];
                    let band = ((bval - 1) as usize) % 6;
                    let bcx = fx0 + (c as f64 + 0.5) * cell_w;
                    soft_orb(
                        p,
                        bcx,
                        bloom_y.min(h - 1.0),
                        (cell_w * 0.95).clamp(2.2, 7.5),
                        pal.bricks[band],
                        n * (0.20 + work * 0.16),
                        true,
                    );
                }
            }
        }

        // 3. Soft ball additive bloom (drawn before solid `keep` bricks/paddle so edges stay razor-sharp!)
        for b in &self.balls {
            let bx = fx0 + b.x * fw;
            let by = if at_rest && b.hero {
                ((PADDLE_Y * h).min(h - 1.0) - 1.0).max(0.5)
            } else {
                b.y * h
            };
            if b.fire {
                soft_orb(p, bx, by, 3.6, pal.fire_mid, 0.48 + n * 0.30, true);
            } else if n > 0.14 || work > 0.45 || at_rest {
                soft_orb(
                    p,
                    bx,
                    by,
                    if n > 0.4 { 3.0 } else { 2.1 },
                    pal.ball_glow,
                    if at_rest {
                        0.24 + n * 0.24
                    } else {
                        0.26 + n * 0.32
                    },
                    true,
                );
            }
            // Faint additive glow directly behind ball head along first 3 trail samples
            if !at_rest {
                for (ti, &(tx, ty)) in b.trail.iter().take(3).enumerate() {
                    let f = (1.0 - ti as f64 / 3.5) * if b.fire { 0.42 } else { 0.22 + n * 0.16 };
                    let tc = if b.fire {
                        mix(pal.fire_mid, pal.fire_tail, ti as f64 / 3.0)
                    } else if self.k_blue > 0.45 {
                        pal.frost
                    } else {
                        pal.ball_glow
                    };
                    add_px(p, fx0 + tx * fw, ty * h, tc, f);
                }
            }
        }

        // 4. Sculpted glowing metallic side bumper rails (flash near wall impact point!)
        if rail_w > 0 {
            let ly = self.left_rail_y * h;
            let ry = self.right_rail_y * h;
            for y in 0..p.h {
                let yf = y as f64;
                let shim = ((yf * 0.35 - self.sheen_t * 0.9).sin() * 0.5 + 0.5).powi(4);
                let lhit = self.left_rail_flash * clamp01(1.0 - (yf - ly).abs() / 3.5);
                let rhit = self.right_rail_flash * clamp01(1.0 - (yf - ry).abs() / 3.5);
                let lc = mix(
                    mix(pal.rail, pal.rail_hi, shim * 0.35),
                    0xffffff,
                    lhit * 0.88,
                );
                let rc = mix(
                    mix(pal.rail, pal.rail_hi, shim * 0.35),
                    0xffffff,
                    rhit * 0.88,
                );
                put_i(p, 0, y as i32, lc, true);
                put_i(p, (p.w - 1) as i32, y as i32, rc, true);
            }
            // Top corner cabinet LEDs (exempt from sepia waiting tone)
            let corner = mix(pal.rail_hi, 0xffe48c, 0.45);
            p.lamp(0.0, 0.0, corner);
            p.lamp((p.w - 1) as f64, 0.0, corner);
        }

        // 5. Edge-to-edge sculpted beveled brick canopy (pure integer-aligned `QUAD`, `keep: true`!)
        let sheen_pos = (self.sheen_t * 0.24).rem_euclid(2.3) - 0.45;
        let use_gap_x = fw_i / self.bcols.max(1) >= 6;
        let row_px_f = cell_h;
        for r in 0..self.brows {
            let y0 = (top_py + r as f64 * row_px_f).round() as i32;
            let y1 = (top_py + (r + 1) as f64 * row_px_f).round() as i32;
            let raw_bh = (y1 - y0).max(1);
            let bh = if raw_bh >= 3 { raw_bh - 1 } else { raw_bh };
            if y0 + bh <= 0 || y0 >= p.h as i32 {
                continue;
            }
            for c in 0..self.bcols {
                let idx = r * MAX_COLS + c;
                let x0 = rail_w as i32 + ((c * fw_i) / self.bcols) as i32;
                let x1 = rail_w as i32 + (((c + 1) * fw_i) / self.bcols) as i32;
                let raw_bw = (x1 - x0).max(1);
                let bw = if use_gap_x && c + 1 < self.bcols {
                    (raw_bw - 1).max(1)
                } else {
                    raw_bw
                };
                let fl = self.brick_flash[idx];
                let bval = self.bricks[idx];
                if bval == 0 {
                    if fl > 0.08 {
                        let fc = if self.k_blue > 0.4 {
                            pal.frost_hi
                        } else if self.fire_timer > 0.0 {
                            pal.fire_core
                        } else {
                            0xffffff
                        };
                        let cx = x0 as f64 + bw as f64 * 0.5;
                        let cy = y0 as f64 + bh as f64 * 0.5;
                        soft_orb(
                            p,
                            cx,
                            cy,
                            (bw as f64 * 0.65).clamp(1.2, 4.0),
                            fc,
                            fl * 0.55,
                            true,
                        );
                    }
                    continue;
                }

                let band = ((bval - 1) as usize) % 6;
                let diag = (c as f64 / self.bcols.max(1) as f64)
                    + (r as f64 / self.brows.max(1) as f64) * 0.45;
                let sheen = (1.0 - ((diag - sheen_pos).abs() / 0.19).min(1.0)).powi(2);

                let is_smoke_iron = self.k_smoke > 0.42;
                let is_ice = self.k_blue > 0.42;
                let base_c = if is_smoke_iron && (r + c) % 2 == 0 {
                    pal.smoke_brick
                } else if is_ice {
                    mix(pal.bricks[band], pal.frost, 0.42)
                } else {
                    pal.bricks[band]
                };
                let hi_c = if is_smoke_iron {
                    pal.smoke_hi
                } else if is_ice {
                    pal.frost_hi
                } else {
                    pal.bricks_hi[band]
                };
                let dark_c = if is_smoke_iron {
                    pal.smoke_crack
                } else {
                    pal.bricks_dark[band]
                };
                let col = mix(base_c, hi_c, sheen * if at_rest { 0.68 } else { 0.48 });

                // Crisp mortar shadow gap right/below on tall bricks
                if use_gap_x && c + 1 < self.bcols && n < 0.6 {
                    for dy in 0..bh {
                        put_i(p, x0 + bw, y0 + dy, pal.mortar, false);
                    }
                }
                if raw_bh >= 3 && n < 0.6 {
                    for dx in 0..bw {
                        put_i(p, x0 + dx, y0 + bh, pal.mortar, false);
                    }
                }

                if n > 0.52 && bw >= 3 && bh >= 2 {
                    // Synthwave hollow-rimmed neon glass brick
                    let core = mix(pal.bricks_core[band], hi_c, sheen * 0.35);
                    for dy in 0..bh {
                        for dx in 0..bw {
                            let is_rim = dy == 0 || dx == 0 || dx + 1 == bw || dy + 1 == bh;
                            let px_c = if dy == 0 {
                                hi_c
                            } else if is_rim {
                                col
                            } else {
                                core
                            };
                            put_i(p, x0 + dx, y0 + dy, px_c, true);
                        }
                    }
                } else {
                    // Vivid sunlit enamel tile with gleaming top bevel & crisp drop shadow
                    for dy in 0..bh {
                        for dx in 0..bw {
                            let crack = is_smoke_iron
                                && bw >= 3
                                && dx == bw / 2
                                && (dy + r as i32 + c as i32) % 2 == 0;
                            let px_c = if crack {
                                pal.smoke_crack
                            } else if bh >= 2 && dy == 0 && (dx + 1 < bw || bw <= 2) {
                                hi_c
                            } else if bh >= 2 && dy + 1 == bh {
                                dark_c
                            } else if bw >= 3 && dx == 0 {
                                hi_c
                            } else if bw >= 3 && dx + 1 == bw {
                                dark_c
                            } else {
                                col
                            };
                            put_i(p, x0 + dx, y0 + dy, px_c, true);
                        }
                    }
                }
            }
        }

        // 6. Moving golden-chrome sliding deflector / bonus bumper bar (levels 5..10)
        let has_deflector = !at_rest && work > 0.42 && p.h >= 12;
        if has_deflector {
            let def_w = (fw * 0.16).round().clamp(4.0, 12.0) as i32;
            let def_x0 = (fx0 + self.deflector_x * fw - def_w as f64 * 0.5)
                .round()
                .clamp(fx0, (fx0 + fw - def_w as f64).max(fx0)) as i32;
            let def_y = (DEFLECTOR_Y * h).round() as i32;
            let df_col = mix(pal.deflector, 0xffffff, self.deflector_flash * 0.78);
            let df_hi = mix(pal.deflector_hi, 0xffffff, self.deflector_flash * 0.85);
            if n > 0.25 || self.deflector_flash > 0.1 {
                soft_orb(
                    p,
                    def_x0 as f64 + def_w as f64 * 0.5,
                    def_y as f64,
                    def_w as f64 * 0.7,
                    pal.deflector,
                    0.22 + self.deflector_flash * 0.45,
                    true,
                );
            }
            for dx in 0..def_w {
                let c = if dx == 0 || dx + 1 == def_w || dx == def_w / 2 {
                    df_hi
                } else {
                    df_col
                };
                put_i(p, def_x0 + dx, def_y, c, true);
            }
        }

        // 7. Animated falling glowing power-up capsules (colored blinking 2x1 / 3x1 pills!)
        let pill_w: i32 = if p.w >= 60 { 3 } else { 2 };
        for pill in &self.pills {
            let px0 = (fx0 + pill.x * fw - pill_w as f64 * 0.5).round() as i32;
            let py = (pill.y * h).round() as i32;
            let base = match pill.kind {
                PowerKind::Wide => pal.pill_wide,
                PowerKind::Multi => pal.pill_multi,
                PowerKind::Laser => pal.pill_laser,
                PowerKind::Fireball => pal.pill_fire,
            };
            let blink = if at_rest {
                0.5
            } else {
                0.5 + 0.5 * (d.t * 0.55 + pill.phase).sin()
            };
            let hi = mix(base, 0xffffff, 0.45 + blink * 0.45);
            if n > 0.25 {
                add_px(p, px0 as f64 + 0.5, py as f64, base, 0.35 + blink * 0.2);
            }
            for dx in 0..pill_w {
                put_i(p, px0 + dx, py, if dx == 0 { hi } else { base }, true);
            }
        }

        // 8. Hero gleaming beveled metallic paddle with recoil dip & active power-up cues!
        let base_pw_norm = if d.tall { 0.28 } else { 0.20 + work * 0.03 };
        let pw_norm = (base_pw_norm + self.paddle_w_bonus).clamp(0.18, 0.42);
        let pw_i = (pw_norm * fw).round().clamp(4.0, (fw * 0.46).max(4.0)) as i32;
        let px0 = (fx0 + self.paddle_x * fw - pw_i as f64 * 0.5)
            .round()
            .clamp(fx0, (fx0 + fw - pw_i as f64).max(fx0)) as i32;
        let py_base = (PADDLE_Y * h).round().min(h - 1.0);
        let py_i = (py_base + self.paddle_recoil * if p.h >= 16 { 0.85 } else { 0.35 })
            .round()
            .min(h - 1.0) as i32;
        let pad_base = if self.fire_timer > 0.0 {
            mix(pal.paddle, pal.fire_mid, 0.38)
        } else if self.wide_timer > 0.0 {
            mix(pal.paddle, pal.pill_wide, 0.32)
        } else {
            pal.paddle
        };
        let pad_c = mix(pad_base, 0xffffff, self.paddle_flash * 0.62);
        let lasers_on = !at_rest && (work > 0.56 || self.laser_timer > 0.0);

        if n > 0.16 {
            soft_orb(
                p,
                px0 as f64 + pw_i as f64 * 0.5,
                py_i as f64 + 0.3,
                pw_i as f64 * 0.72,
                if self.fire_timer > 0.0 {
                    pal.fire_mid
                } else {
                    pal.ball_glow
                },
                n * 0.30,
                true,
            );
        }
        let mid_dx = pw_i / 2;
        for dx in 0..pw_i {
            let c = if dx == 0 || dx + 1 == pw_i {
                if lasers_on {
                    pal.laser
                } else {
                    pal.paddle_hi
                }
            } else if (dx - mid_dx).abs() <= if pw_i >= 8 { 1 } else { 0 } {
                mix(pal.paddle_core, 0xffffff, self.paddle_flash * 0.5)
            } else {
                pad_c
            };
            put_i(p, px0 + dx, py_i, c, true);
        }
        // Subtle second thickness underside bevel on taller screens (40x12, 22x50)
        if p.h >= 22 && py_i + 1 < p.h as i32 {
            for dx in 1..(pw_i - 1) {
                put_i(p, px0 + dx, py_i + 1, pal.paddle_dark, true);
            }
        }
        // Tiny solid QUAD laser turret tips when active (tall enough to sit clearly above paddle)
        if lasers_on && p.h >= 16 && py_i >= 2 {
            put_i(p, px0, py_i - 1, pal.laser, true);
            put_i(p, px0 + pw_i - 1, py_i - 1, pal.laser, true);
        }

        // 9. Companion mini-balls (docked neatly in a row on paddle when idle/resting!)
        for m in &self.crew.mates {
            let mc = companion_color(m.slot, m.seed);
            let mb = &self.mate_balls[m.slot % 4];
            let active_flight = mb.launched && !resting(Some(m)) && !at_rest && !m.leaving;
            let (mx, my) = if active_flight {
                (fx0 + mb.x * fw, mb.y * h)
            } else {
                let spacing = ((pw_i as f64 - 2.0) / 4.0).clamp(1.0, 2.5);
                let off = (m.slot as f64 - 1.5) * spacing;
                (
                    (px0 as f64 + pw_i as f64 * 0.5 + off).clamp(fx0 + 0.5, fx0 + fw - 0.5),
                    (py_i as f64 - 1.0).max(0.0),
                )
            };
            if m.waiting && beckon(m, d.t) {
                p.lamp(mx.round(), my.round(), 0xffe066);
            } else if failed(Some(m)) {
                put_i(
                    p,
                    mx.round() as i32,
                    my.round() as i32,
                    pal.smoke_brick,
                    true,
                );
            } else if !finished(Some(m)) {
                let col = mix(pal.bg_bot, mc, m.here);
                put_i(p, mx.round() as i32, my.round() as i32, col, true);
            }
        }

        // 10. Hero & multiball spheres (pure `QUAD` / `p.lamp` — NEVER overwritten by `p.dot`!)
        let max_bx = (fx0 + fw - 1.0).max(fx0);
        for b in &self.balls {
            let bx = (fx0 + b.x * fw).round().clamp(fx0, max_bx);
            let by = if at_rest && b.hero {
                (py_i as f64 - 1.0).max(0.0)
            } else {
                (b.y * h).round()
            };
            let bcol = if b.fire {
                pal.fire_core
            } else if self.k_blue > 0.5 {
                pal.frost_hi
            } else {
                pal.ball
            };
            if b.hero {
                p.lamp(bx, by, bcol);
                // Crisp 2x1 gleaming chrome glint on wide screens
                if p.w >= 64 && bx + 1.0 < fx0 + fw {
                    let glint = if b.fire { pal.fire_mid } else { pal.ball_glow };
                    put_i(p, bx as i32 + 1, by as i32, mix(bcol, glint, 0.45), true);
                }
            } else {
                put_i(p, bx as i32, by as i32, bcol, true);
            }
        }

        // === BRAILLE OVERLAY PASS (strictly over empty non-`keep` cells via `safe_dot`!) ===

        // 11. Subtle paddle thruster engine sparks flaring sideways when accelerating swiftly
        if !at_rest && self.paddle_vx.abs() > 0.008 {
            let dir = -self.paddle_vx.signum();
            let edge_x = if dir < 0.0 {
                px0 as f64 - 0.8
            } else {
                (px0 + pw_i) as f64 + 0.5
            };
            let thr_y = py_i as f64 * 2.0 + 1.0;
            let mag = (self.paddle_vx.abs() * 48.0).clamp(0.4, 2.5);
            safe_dot(p, edge_x + dir * 0.4, thr_y, 0xffe48c);
            safe_dot(
                p,
                edge_x + dir * (0.9 + mag * 0.6),
                thr_y + (d.t * 1.3).sin() * 0.8,
                pal.ball_glow,
            );
        }

        // 12. Companion glowing tinted trails + finished/failed puffs
        for m in &self.crew.mates {
            let mc = companion_color(m.slot, m.seed);
            let mb = &self.mate_balls[m.slot % 4];
            if mb.launched && !resting(Some(m)) && !at_rest && !m.leaving {
                for (ti, &(tx, ty)) in mb.trail.iter().enumerate() {
                    let f = (1.0 - ti as f64 / MATE_TRAIL_LEN as f64) * 0.82;
                    safe_dot(
                        p,
                        fx0 + tx * fw,
                        ty * h * 2.0,
                        mix(pal.bg_bot, mc, f * m.here),
                    );
                }
            } else if finished(Some(m)) {
                let mx = px0 as f64 + pw_i as f64 * 0.5 + (m.slot as f64 - 1.5) * 1.8;
                let my = (py_i as f64 - 1.5 - (1.0 - m.here) * 4.5).max(0.0) * 2.0;
                safe_dot(p, mx, my, mix(mc, 0xffffff, 0.5));
            } else if failed(Some(m)) {
                let mx = px0 as f64 + pw_i as f64 * 0.5 + (m.slot as f64 - 1.5) * 1.8;
                let my = (py_i as f64 - 1.6).max(0.0) * 2.0;
                safe_dot(p, mx + (d.t * 0.4).sin(), my - 0.8, pal.smoke_hi);
            }
        }

        // 13. Tapered luminous glowing comet trails behind every hero/multiball sphere!
        if !at_rest {
            for b in &self.balls {
                for (ti, &(tx, ty)) in b.trail.iter().enumerate() {
                    let frac = ti as f64 / TRAIL_LEN as f64;
                    let fade = (1.0 - frac).powf(1.35) * 0.92;
                    let tc = if b.fire {
                        if frac < 0.35 {
                            pal.fire_core
                        } else if frac < 0.7 {
                            pal.fire_mid
                        } else {
                            pal.fire_tail
                        }
                    } else if self.k_blue > 0.45 {
                        pal.frost_hi
                    } else {
                        mix(0xffffff, pal.ball_glow, frac * 0.85)
                    };
                    let dx = fx0 + tx * fw;
                    let dy = ty * h * 2.0;
                    safe_dot(p, dx, dy, mix(pal.bg_bot, tc, fade));
                    if ti < 3 {
                        let jitter = if b.fire {
                            (d.t * 1.9 + ti as f64 * 2.3).sin() * 0.75
                        } else {
                            0.0
                        };
                        safe_dot(p, dx + jitter, dy + 0.8, mix(pal.bg_bot, tc, fade * 0.75));
                    }
                }
            }
        }

        // 14. Twin wingtip laser cannon bolts (sleek bright vertical braille streaks)
        for lz in &self.lasers {
            let lx = fx0 + lz.x * fw;
            let ly = lz.y * h * 2.0;
            safe_dot(p, lx, ly, 0xffffff);
            safe_dot(p, lx, ly + 1.0, pal.laser);
            safe_dot(p, lx, ly + 2.0, mix(pal.bg_bot, pal.laser, 0.55));
        }

        // 15. Expanding circular shockwave rings (power-up catches & piercing fireball breaks!)
        for rg in &self.rings {
            let col = match rg.kind {
                1 => mix(pal.fire_tail, pal.fire_core, rg.life),
                2 => mix(pal.bg_mid, pal.frost_hi, rg.life),
                _ => mix(pal.bg_mid, 0xfff3a8, rg.life),
            };
            safe_dot_ring(p, fx0 + rg.x * fw, rg.y * h * 2.0, rg.r, col);
        }

        // 16. Tumbling brick shrapnel / icy crystal shards / fiery sparks / smoke dust
        for cr in &self.crumbs {
            let cc = if cr.dust {
                pal.smoke_hi
            } else if cr.fire {
                mix(pal.fire_tail, pal.fire_core, clamp01(cr.life * 1.2))
            } else if self.k_blue > 0.45 {
                pal.frost_hi
            } else {
                pal.bricks_hi[cr.band % 6]
            };
            safe_dot(
                p,
                fx0 + cr.x * fw,
                cr.y * h * 2.0,
                mix(pal.bg_bot, cc, clamp01(cr.life * 1.5)),
            );
        }
    }
}

impl Scene for Breakout {
    fn dials(&mut self) -> &mut Dials {
        &mut self.ps.dials
    }

    fn ensure(&mut self, columns: usize, rows: usize) {
        let changed = self.ps.ensure(columns, rows);
        let d = self.ps.frame_dials();
        let (bc, br) = Self::grid_dims(columns * 2, rows * 2, d.tall);
        if changed || bc != self.bcols || br != self.brows {
            self.seed_canopy(bc, br, d.tall, true);
        }
    }

    fn step(&mut self) {
        let d = self.ps.step();
        if d.columns == 0 || d.rows == 0 {
            return;
        }
        let pw_px = d.columns * 2;
        let ph_px = d.rows * 2;
        let (bc, br) = Self::grid_dims(pw_px, ph_px, d.tall);
        if bc != self.bcols || br != self.brows {
            self.seed_canopy(bc, br, d.tall, true);
        }

        let at_rest = self.ps.dials.at_rest();
        let work = work_factor(&self.ps.dials, d.level);
        self.crew
            .update(&self.ps.dials.agents, self.ps.dials.coverage_boost);
        self.k_smoke = ease_tint(self.k_smoke, d.tint == Tint::Smoke);
        self.k_blue = ease_tint(self.k_blue, d.tint == Tint::Blue);

        // Idle and waiting hold the backdrop, brick sheen and night grid still.
        if !at_rest {
            self.sheen_t += 0.08 + work * 0.12;
            self.grid_scroll += 0.022 + work * 0.048;
        }
        self.paddle_flash = (self.paddle_flash - 0.11).max(0.0);
        self.paddle_recoil = approach(self.paddle_recoil, 0.0, 0.24);
        self.deflector_flash = (self.deflector_flash - 0.12).max(0.0);
        self.left_rail_flash = (self.left_rail_flash - 0.12).max(0.0);
        self.right_rail_flash = (self.right_rail_flash - 0.12).max(0.0);
        self.wave_drop = approach(self.wave_drop, 0.0, 0.11);
        for fl in &mut self.brick_flash {
            *fl = (*fl - 0.11).max(0.0);
        }

        if self.ps.dials.waiting {
            return;
        }

        self.wide_timer = (self.wide_timer - 1.0).max(0.0);
        self.laser_timer = (self.laser_timer - 1.0).max(0.0);
        self.fire_timer = (self.fire_timer - 1.0).max(0.0);
        self.paddle_w_bonus = approach(
            self.paddle_w_bonus,
            if self.wide_timer > 0.0 { 0.11 } else { 0.0 },
            0.12,
        );

        let h = ph_px.max(6) as f64;
        let zone_bot = Self::brick_zone_bottom(d.tall, h);
        let base_pw = if d.tall { 0.28 } else { 0.20 + work * 0.03 };
        let pw = (base_pw + self.paddle_w_bonus).clamp(0.18, 0.42);
        let has_deflector = !at_rest && work > 0.42 && ph_px >= 12;

        if at_rest {
            self.paddle_vx = 0.0;
            self.paddle_recoil = 0.0;
            self.paddle_x = approach(self.paddle_x, 0.5, 0.14);
            self.wide_timer = 0.0;
            self.laser_timer = 0.0;
            self.fire_timer = 0.0;
            self.balls.truncate(1);
            if let Some(hb) = self.balls.first_mut() {
                hb.x = self.paddle_x;
                hb.y = PADDLE_Y - 0.06;
                hb.fire = false;
                hb.trail = [(hb.x, hb.y); TRAIL_LEN];
            }
            for mb in &mut self.mate_balls {
                mb.launched = false;
            }
            self.lasers.clear();
            self.pills.clear();
            if !self.was_resting {
                self.seed_canopy(bc, br, d.tall, true);
            }
            self.was_resting = true;
        } else {
            if self.was_resting {
                let dir = if self.rng.f() < 0.5 { -1.0 } else { 1.0 };
                if let Some(hb) = self.balls.first_mut() {
                    hb.vx = dir * (0.014 + self.rng.f() * 0.007);
                    hb.vy = -0.023;
                    hb.fire = false;
                }
                self.was_resting = false;
            }

            // Slide golden-chrome mid-screen deflector bumper smoothly at levels 5..10
            if has_deflector {
                let def_spd = lerp(0.007, 0.015, (work - 0.42) / 0.58);
                self.deflector_x += self.deflector_dir * def_spd;
                if self.deflector_x < 0.22 {
                    self.deflector_x = 0.22;
                    self.deflector_dir = 1.0;
                } else if self.deflector_x > 0.78 {
                    self.deflector_x = 0.78;
                    self.deflector_dir = -1.0;
                }
            }

            // Periodic peak fireball surge at levels 9..10 (also triggered anytime by Fireball capsule!)
            if work > 0.84 && self.fire_timer <= 0.0 && self.rng.f() < 0.008 {
                self.fire_timer = 110.0;
            }
            if let Some(hb) = self.balls.first_mut() {
                hb.fire = self.fire_timer > 0.0;
            }

            // Baseline multiball escalation at high levels (can also reach 3 early via Multi capsule)
            let min_balls = if work > 0.84 {
                3
            } else if work > 0.58 {
                2
            } else {
                1
            };
            while self.balls.len() < min_balls {
                let sign = if self.balls.len() % 2 == 0 { 1.0 } else { -1.0 };
                let x = self.paddle_x;
                let y = PADDLE_Y - 0.06;
                self.balls.push(Ball {
                    x,
                    y,
                    vx: sign * (0.015 + self.rng.f() * 0.007),
                    vy: -(0.022 + self.rng.f() * 0.005),
                    trail: [(x, y); TRAIL_LEN],
                    hero: false,
                    fire: false,
                });
            }
            if work < 0.25 && self.balls.len() > 1 {
                self.balls.truncate(1);
            }

            // Smooth inertial predictive paddle steering (bias gently toward falling pills when safe!)
            let mut target_x = 0.5;
            let mut best_score = -1.0;
            let mut urgent = false;
            for b in &self.balls {
                let score = if b.vy > 0.0 { b.y + 0.65 } else { b.y * 0.35 };
                if score > best_score {
                    best_score = score;
                    if b.vy > 0.001 {
                        if b.y > 0.52 {
                            urgent = true;
                        }
                        let dt = ((PADDLE_Y - b.y) / b.vy).clamp(0.0, 26.0);
                        let mut pred = b.x + b.vx * dt;
                        for _ in 0..4 {
                            if pred < 0.025 {
                                pred = 0.05 - pred;
                            } else if pred > 0.975 {
                                pred = 1.95 - pred;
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
            if !urgent {
                if let Some(pl) = self
                    .pills
                    .iter()
                    .filter(|pl| pl.y > 0.35 && pl.y < PADDLE_Y)
                    .max_by(|a, b| a.y.total_cmp(&b.y))
                {
                    target_x = lerp(target_x, pl.x, 0.72);
                }
            }
            let clamped_goal = target_x.clamp(pw * 0.5, 1.0 - pw * 0.5);
            let accel = lerp(0.055, 0.145, work);
            let damp = lerp(0.68, 0.58, work);
            self.paddle_vx = self.paddle_vx * damp + (clamped_goal - self.paddle_x) * accel;
            let max_vx = lerp(0.042, 0.088, work);
            self.paddle_vx = self.paddle_vx.clamp(-max_vx, max_vx);
            self.paddle_x = (self.paddle_x + self.paddle_vx).clamp(pw * 0.5, 1.0 - pw * 0.5);

            // Step balls with tapered 8-point trails & fireball piercing
            let speed_scale = lerp(0.74, 1.58, work);
            let ball_count = self.balls.len();
            for bi in 0..ball_count {
                let b = self.balls[bi].clone();
                let mut tr = b.trail;
                tr.copy_within(0..(TRAIL_LEN - 1), 1);
                tr[0] = (b.x, b.y);
                let (nx, ny, nvx, nvy, hp) = self.step_ball_collide(
                    b.x,
                    b.y,
                    b.vx * speed_scale,
                    b.vy * speed_scale,
                    work,
                    zone_bot,
                    pw,
                    has_deflector,
                    b.fire,
                );
                let inv = 1.0 / speed_scale.max(0.1);
                let slot = &mut self.balls[bi];
                slot.x = nx;
                slot.y = ny;
                slot.vx = nvx * inv;
                slot.vy = nvy * inv;
                slot.trail = tr;
                if hp {
                    self.paddle_flash = 0.90;
                    self.paddle_recoil = 1.0;
                }
                if b.fire && self.crumbs.len() < 80 && self.rng.f() < 0.55 {
                    self.crumbs.push(Crumb {
                        x: nx + (self.rng.f() - 0.5) * 0.015,
                        y: ny + (self.rng.f() - 0.5) * 0.015,
                        vx: (self.rng.f() - 0.5) * 0.012,
                        vy: (self.rng.f() - 0.5) * 0.012,
                        life: 0.32 + self.rng.f() * 0.22,
                        band: 1,
                        fire: true,
                        dust: false,
                    });
                }
            }

            // Step companion mini-balls with 5-point tinted trails
            for slot in 0..4 {
                let active_mate = self
                    .crew
                    .in_slot(slot)
                    .is_some_and(|m| !m.leaving && m.busy >= 0.5);
                if active_mate {
                    if !self.mate_balls[slot].launched {
                        let sign = if slot % 2 == 0 { -1.0 } else { 1.0 };
                        let x = self.paddle_x;
                        let y = PADDLE_Y - 0.06;
                        self.mate_balls[slot] = MateBall {
                            x,
                            y,
                            vx: sign * (0.012 + slot as f64 * 0.002),
                            vy: -0.020,
                            trail: [(x, y); MATE_TRAIL_LEN],
                            launched: true,
                        };
                    } else {
                        let mb = self.mate_balls[slot].clone();
                        let mut tr = mb.trail;
                        tr.copy_within(0..(MATE_TRAIL_LEN - 1), 1);
                        tr[0] = (mb.x, mb.y);
                        let (nx, ny, nvx, nvy, _) = self.step_ball_collide(
                            mb.x,
                            mb.y,
                            mb.vx,
                            mb.vy,
                            work * 0.6,
                            zone_bot,
                            pw * 1.18,
                            has_deflector,
                            false,
                        );
                        self.mate_balls[slot].x = nx;
                        self.mate_balls[slot].y = ny;
                        self.mate_balls[slot].vx = nvx;
                        self.mate_balls[slot].vy = nvy;
                        self.mate_balls[slot].trail = tr;
                    }
                } else {
                    self.mate_balls[slot].launched = false;
                }
            }

            // Twin wingtip laser cannons (levels 7..10 OR while Laser power-up active!)
            if work > 0.56 || self.laser_timer > 0.0 {
                let boost = if self.laser_timer > 0.0 { 1.5 } else { 1.0 };
                self.laser_cd -= (1.0 + (work - 0.56).max(0.0) * 2.5) * boost;
                if self.laser_cd <= 0.0 && self.lasers.len() < 10 {
                    self.lasers.push(Laser {
                        x: (self.paddle_x - pw * 0.44).clamp(0.035, 0.965),
                        y: PADDLE_Y - 0.045,
                    });
                    self.lasers.push(Laser {
                        x: (self.paddle_x + pw * 0.44).clamp(0.035, 0.965),
                        y: PADDLE_Y - 0.045,
                    });
                    self.laser_cd = lerp(21.0, 9.0, ((work - 0.56) / 0.44).clamp(0.0, 1.0));
                }
            }
            let top_y = 0.04 + self.wave_drop;
            let row_h = ((zone_bot - 0.04) / self.brows.max(1) as f64).max(0.03);
            let old_lasers = std::mem::take(&mut self.lasers);
            let mut keep_lasers = Vec::with_capacity(old_lasers.len());
            for mut lz in old_lasers {
                lz.y -= 0.052;
                let mut hit = false;
                if lz.y >= top_y && lz.y < top_y + row_h * self.brows as f64 {
                    let r = ((lz.y - top_y) / row_h).floor() as usize;
                    let c = (lz.x * self.bcols as f64)
                        .floor()
                        .clamp(0.0, (self.bcols.saturating_sub(1)) as f64)
                        as usize;
                    if r < self.brows && self.bricks[r * MAX_COLS + c] != 0 {
                        self.hit_brick(r, c, work, zone_bot, false);
                        hit = true;
                    }
                }
                if !hit && lz.y > 0.02 {
                    keep_lasers.push(lz);
                }
            }
            self.lasers = keep_lasers;

            // Advance & catch falling power-up capsules
            let mut caught = Vec::new();
            for pill in &mut self.pills {
                pill.y += 0.014;
                if pill.y >= PADDLE_Y - 0.03 && (pill.x - self.paddle_x).abs() <= pw * 0.65 {
                    caught.push((pill.kind, pill.x));
                    pill.y = 2.0;
                }
            }
            self.pills.retain(|pl| pl.y < 1.0);
            for (kind, px) in caught {
                self.apply_power(kind, px);
            }

            // Smooth animated fresh-wave drop-in curtain whenever < 15% bricks remain!
            let total = (self.brows * self.bcols).max(1);
            if self.count_live() * 100 < total * 15 {
                self.wave_idx = self.wave_idx.wrapping_add(1);
                self.seed_canopy(bc, br, d.tall, false);
                self.wave_drop = -0.22;
            }
        }

        // Advance expanding shockwave rings
        for rg in &mut self.rings {
            rg.r += (rg.max_r - rg.r) * 0.24 + 0.16;
            rg.life -= 0.10;
        }
        self.rings
            .retain(|rg| rg.life > 0.0 && rg.r <= rg.max_r + 1.0);

        // Crumbs fall smoothly with gravity
        for cr in &mut self.crumbs {
            cr.x += cr.vx;
            cr.y += cr.vy;
            cr.vy += if cr.fire {
                -0.0005
            } else if cr.dust {
                0.0004
            } else {
                0.0018
            };
            cr.life -= if cr.fire { 0.065 } else { 0.036 };
        }
        self.crumbs
            .retain(|cr| cr.life > 0.0 && cr.y < 1.02 && cr.y > -0.05);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_settles_to_a_still_frame_and_waiting_only_pulses_its_tone() {
        for (columns, rows) in [(15, 4), (24, 8), (40, 12), (120, 5), (22, 50)] {
            for night in [false, true] {
                let size = format!("{columns}x{rows}, night={night}");
                let mut s = Breakout::new(11.0);
                s.ensure(columns, rows);
                s.dials().night = night;
                s.dials().strength = 1.0;
                s.step();
                let fresh = s.grid().words.clone();
                for _ in 0..120 {
                    s.step();
                    assert_eq!(s.grid().words, fresh, "{size}: fresh idle moved");
                }

                // A busy game parks its paddle and drops its debris, then stops.
                s.dials().strength = 10.0;
                for _ in 0..200 {
                    s.step();
                }
                assert_ne!(s.grid().words, fresh, "{size}: busy game should play");
                s.dials().strength = 1.0;
                for _ in 0..60 {
                    s.step();
                }
                let parked = s.grid().words.clone();
                for _ in 0..120 {
                    s.step();
                    assert_eq!(s.grid().words, parked, "{size}: settled idle moved");
                }

                // Waiting pauses mid-game: the tone pulses, the clocks hold.
                s.dials().strength = 10.0;
                for _ in 0..200 {
                    s.step();
                }
                s.dials().waiting = true;
                s.dials().strength = 2.0;
                let clocks = (s.sheen_t, s.grid_scroll);
                for _ in 0..60 {
                    s.step();
                }
                assert_eq!((s.sheen_t, s.grid_scroll), clocks, "{size}: waiting moved");

                s.dials().waiting = false;
                s.dials().strength = 8.0;
                s.step();
                assert!(s.sheen_t > clocks.0, "{size}: work should resume");
            }
        }
    }
}
