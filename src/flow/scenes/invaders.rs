//! Invaders: full-screen Galaga / Space Invaders DX golden-age arcade cabinet.
//! Renders a 3-layer parallax scrolling starfield, drifting glowing nebula clouds,
//! a curved distant planetary horizon rim, crisp 2-frame pure-QUAD Squid / Crab /
//! Octopus formations, a blinking crimson-gold mystery UFO mothership, sculpted
//! curved-arch destructible bunkers with hit-flash and wave regeneration sweeps,
//! an inertial banking winged starfighter with flickering dual thruster flames,
//! cubic Bézier Galaga dive squadrons with dotted trails, a boss tractor-beam
//! shimmer cone at peak, twin/triple spread-shot beams, multi-frame fiery
//! explosions with expanding shockwave rings, and companion wingman fighters.

use std::f64::consts::{PI, TAU};

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, finished, resting, Crew};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, clamp01, hash, hash1, mix, smoothstep};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, blend_px, companion_color, custom_def, ease_tint, hero_tint,
    lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("invaders", 145.0, |seed| Box::new(Invaders::new(seed)));

#[derive(Clone, Copy, PartialEq, Eq)]
enum SpriteSize {
    Tiny,
    Compact,
    Full,
}

#[inline]
fn put_i(p: &mut Painter, x: i32, y: i32, color: u32, keep: bool) {
    if x >= 0 && y >= 0 && (x as usize) < p.w && (y as usize) < p.h {
        p.set(x as f64, y as f64, color, keep);
    }
}

/// Place a braille dot ONLY when its 2x2 terminal cell contains no solid `keep` geometry,
/// keeping every alien sprite, bunker arch, UFO, bezel rail, and starfighter razor-sharp.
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

#[inline]
fn cubic_bez(p0: f64, p1: f64, p2: f64, p3: f64, u: f64) -> f64 {
    let m = 1.0 - u;
    m * m * m * p0 + 3.0 * m * m * u * p1 + 3.0 * m * u * u * p2 + u * u * u * p3
}

#[derive(Clone, Debug)]
struct Alien {
    col: usize,
    row: usize,
    /// `0` = Squid (top), `1` = Crab (mid), `2` = Octopus (front).
    kind: u8,
    alive: bool,
    /// `> 0.0` while carving a Galaga-style cubic Bézier swooping dive loop (`0..1`).
    dive: f64,
    dive_side: f64,
    dive_depth: f64,
}

#[derive(Clone, Debug)]
struct Shot {
    x: f64,
    /// Braille dot Y (`0..dh`).
    y: f64,
    vx: f64,
    vy: f64,
    friendly: bool,
    color_override: Option<u32>,
}

#[derive(Clone, Debug)]
struct Burst {
    x: f64,
    /// Braille dot Y (`0..dh`).
    y: f64,
    age: f64,
    /// `0` = squid, `1` = crab, `2` = octopus, `3` = UFO bonus, `4` = EMP deflection.
    kind: u8,
    big: bool,
}

#[derive(Debug)]
struct Invaders {
    ps: PixelScene,
    seed: f64,
    rng: Rng,
    crew: Crew,
    gw: usize,
    gh: usize,
    tall: bool,
    cols_n: usize,
    rows_n: usize,
    aliens: Vec<Alien>,
    /// Bunker pixel health (`0` destroyed, `1` chipped, `2` intact).
    bunkers: Vec<u8>,
    bunker_flash: Vec<f64>,
    bunker_regen: f64,
    bunker_n: usize,
    bw: usize,
    bh: usize,
    march_x: f64,
    march_y: f64,
    march_dir: f64,
    march_acc: f64,
    anim_frame: u8,
    ship_x: f64,
    ship_vx: f64,
    fire_cd: f64,
    enemy_cd: f64,
    ufo_active: bool,
    ufo_x: f64,
    ufo_dir: f64,
    ufo_cd: f64,
    star_t: f64,
    scroll_t: f64,
    nebula_t: f64,
    emp_phase: f64,
    k_smoke: f64,
    k_blue: f64,
    shots: Vec<Shot>,
    bursts: Vec<Burst>,
}

struct Pal {
    bg_top: u32,
    bg_mid: u32,
    bg_bot: u32,
    scanline: u32,
    nebula_a: u32,
    nebula_b: u32,
    planet_body: u32,
    planet_rim: u32,
    rail: u32,
    rail_hi: u32,
    star_far: u32,
    star_mid: u32,
    star_near: u32,
    hero: u32,
    hero_hi: u32,
    hero_dark: u32,
    cockpit: u32,
    beam: u32,
    bunker_top: u32,
    bunker_hi: u32,
    bunker_dark: u32,
    bunker_chip: u32,
    squid: u32,
    squid_hi: u32,
    crab: u32,
    crab_hi: u32,
    octo: u32,
    octo_hi: u32,
    eye: u32,
    ufo: u32,
    ufo_dome: u32,
    bolt: u32,
    flame_core: u32,
    flame_tip: u32,
    tractor_a: u32,
    tractor_b: u32,
    emp: u32,
    emp_hi: u32,
    static_grey: u32,
}

impl Invaders {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 73.0 + 19.0),
            crew: Crew::new(4, 24.0, 30.0),
            gw: 0,
            gh: 0,
            tall: false,
            cols_n: 0,
            rows_n: 0,
            aliens: Vec::new(),
            bunkers: Vec::new(),
            bunker_flash: Vec::new(),
            bunker_regen: 1.0,
            bunker_n: 0,
            bw: 0,
            bh: 0,
            march_x: 0.0,
            march_y: 0.0,
            march_dir: 1.0,
            march_acc: 0.0,
            anim_frame: 0,
            ship_x: 15.0,
            ship_vx: 0.0,
            fire_cd: 6.0,
            enemy_cd: 16.0,
            ufo_active: false,
            ufo_x: -6.0,
            ufo_dir: 1.0,
            ufo_cd: 36.0,
            star_t: seed * 1.5,
            scroll_t: seed * 0.8,
            nebula_t: seed * 1.1,
            emp_phase: 0.0,
            k_smoke: 0.0,
            k_blue: 0.0,
            shots: Vec::new(),
            bursts: Vec::new(),
        }
    }

    fn sprite_size(w: usize, h: usize) -> SpriteSize {
        if w < 22 || h < 8 {
            SpriteSize::Tiny
        } else if h <= 12 || w <= 34 {
            SpriteSize::Compact
        } else {
            SpriteSize::Full
        }
    }

    fn has_bezel(w: usize) -> bool {
        w >= 28
    }

    fn rebuild_wave(&mut self, reset_bunkers: bool, sweep_regen: bool) {
        let w = self.gw;
        let h = self.gh;
        if w == 0 || h == 0 {
            return;
        }
        let sz = Self::sprite_size(w, h);
        self.cols_n = match sz {
            SpriteSize::Tiny => (w / 4).clamp(2, 4),
            SpriteSize::Compact => {
                if w >= 180 {
                    20
                } else if w >= 110 {
                    14
                } else if w >= 56 {
                    9
                } else {
                    5
                }
            }
            SpriteSize::Full => {
                if self.tall {
                    ((w.saturating_sub(6)) / 6).clamp(5, 8)
                } else if w >= 120 {
                    13
                } else if w >= 72 {
                    9
                } else {
                    6
                }
            }
        };
        self.rows_n = if self.tall {
            5
        } else if sz == SpriteSize::Full && h >= 20 {
            3
        } else if sz == SpriteSize::Tiny {
            1
        } else {
            2
        };

        self.aliens.clear();
        for r in 0..self.rows_n {
            let kind = if self.tall {
                match r {
                    0 => 0,
                    1 | 2 => 1,
                    _ => 2,
                }
            } else if self.rows_n == 2 {
                if r == 0 {
                    0
                } else {
                    2
                }
            } else {
                (r % 3) as u8
            };
            for c in 0..self.cols_n {
                self.aliens.push(Alien {
                    col: c,
                    row: r,
                    kind,
                    alive: true,
                    dive: 0.0,
                    dive_side: if (c + r) % 2 == 0 { 1.0 } else { -1.0 },
                    dive_depth: 0.85,
                });
            }
        }
        self.march_x = 0.0;
        self.march_y = 0.0;
        self.march_dir = 1.0;

        if reset_bunkers {
            self.bunker_n = if w >= 180 {
                8
            } else if w >= 100 {
                5
            } else if w >= 42 {
                4
            } else if w >= 24 {
                3
            } else {
                2
            };
            self.bw = if (self.tall && w >= 40) || (w >= 72 && h >= 20) {
                7
            } else if sz == SpriteSize::Full || w >= 160 {
                5
            } else if sz == SpriteSize::Compact {
                3
            } else {
                2
            };
            self.bh = if self.tall && h >= 60 {
                4
            } else if h >= 20 {
                3
            } else if h >= 14 {
                2
            } else {
                1
            };
            let total = self.bunker_n * self.bw * self.bh;
            self.bunkers = vec![2; total];
            self.bunker_flash = vec![0.0; total];
            self.bunker_regen = if sweep_regen { 0.0 } else { 1.0 };

            // Carve realistic rounded dome top corners & concave underside arch notch!
            if self.bh >= 2 && self.bw >= 3 {
                let mid = self.bw / 2;
                for b in 0..self.bunker_n {
                    let base = b * self.bw * self.bh;
                    // Underside arch notch
                    self.bunkers[base + (self.bh - 1) * self.bw + mid] = 0;
                    if self.bw >= 7 {
                        self.bunkers[base + (self.bh - 1) * self.bw + mid - 1] = 0;
                        self.bunkers[base + (self.bh - 1) * self.bw + mid + 1] = 0;
                        if self.bh >= 3 {
                            self.bunkers[base + (self.bh - 2) * self.bw + mid] = 0;
                        }
                    }
                    // Rounded upper dome shoulders
                    if self.bw >= 5 {
                        self.bunkers[base] = 0;
                        self.bunkers[base + self.bw - 1] = 0;
                    }
                }
            }
        }
    }

    fn bunker_layout(&self) -> (f64, f64, f64) {
        let w = self.gw as f64;
        let h = self.gh as f64;
        let by = if self.tall {
            (h - 16.0).max(8.0)
        } else if h <= 8.0 {
            (h - 3.0).max(3.0)
        } else if h <= 12.0 {
            (h - 3.0).max(4.0)
        } else {
            (h - (self.bh as f64 + 4.0)).max(5.0)
        };
        let pad = if Self::has_bezel(self.gw) { 4.0 } else { 2.0 };
        let span = (w - pad * 2.0).max(4.0);
        let step = span / self.bunker_n.max(1) as f64;
        let start = pad + step * 0.5;
        (start, step, by)
    }

    fn ship_y(&self) -> f64 {
        let h = self.gh as f64;
        if self.tall {
            (h - 7.0).max(2.0)
        } else if h >= 14.0 {
            (h - 2.0).max(1.0)
        } else {
            (h - 1.0).max(0.0)
        }
    }

    fn alien_base_pos(&self, a: &Alien) -> (f64, f64) {
        let w = self.gw as f64;
        let h = self.gh as f64;
        let sz = Self::sprite_size(self.gw, self.gh);
        let margin = match sz {
            SpriteSize::Tiny => 3.0,
            SpriteSize::Compact => 6.0,
            SpriteSize::Full => {
                if self.tall {
                    6.5
                } else {
                    10.0
                }
            }
        };
        let spacing_x = if self.cols_n <= 1 {
            0.0
        } else {
            ((w - margin * 2.0) / (self.cols_n - 1) as f64).clamp(
                match sz {
                    SpriteSize::Tiny => 2.5,
                    SpriteSize::Compact => 4.2,
                    SpriteSize::Full => 6.0,
                },
                if self.gw >= 180 { 11.5 } else { 10.0 },
            )
        };
        let spacing_y = if self.tall {
            ((h * 0.28) / self.rows_n.max(1) as f64).clamp(4.4, 6.2)
        } else if sz == SpriteSize::Full && h >= 20.0 {
            4.0
        } else if sz == SpriteSize::Full {
            3.6
        } else if h >= 10.0 {
            2.4
        } else {
            2.0
        };
        let form_w = (self.cols_n.saturating_sub(1)) as f64 * spacing_x;
        let base_x = (w - form_w) * 0.5 + a.col as f64 * spacing_x + self.march_x;
        let top_pad = if self.tall {
            10.0
        } else if sz == SpriteSize::Full && h >= 20.0 {
            4.0
        } else if sz == SpriteSize::Full {
            2.5
        } else if h >= 10.0 {
            1.2
        } else {
            0.0
        };
        let base_y = top_pad + a.row as f64 * spacing_y + self.march_y;
        (base_x, base_y)
    }

    /// Evaluate alien position at an arbitrary dive parameter `t` (`0.0` = in formation,
    /// `0.0..1.0` = smooth two-segment cubic Bézier Galaga swooping loop arc!).
    fn alien_pos_at(&self, a: &Alien, t: f64) -> (f64, f64) {
        let (base_x, base_y) = self.alien_base_pos(a);
        if t <= 0.0 || t >= 1.0 {
            return (base_x, base_y);
        }
        let w = self.gw as f64;
        let h = self.gh as f64;
        let pad = if Self::has_bezel(self.gw) { 3.0 } else { 2.0 };
        let sweep_x = (w * if self.tall { 0.36 } else { 0.25 }).clamp(4.0, 26.0);
        let side = a.dive_side;
        let low_floor = if self.tall {
            h - 17.0
        } else if h >= 18.0 {
            h - 6.0
        } else {
            h - 3.0
        };
        let low_y = lerp(base_y + 2.0, low_floor.max(base_y + 2.0), a.dive_depth);
        let apex_x = (base_x + side * sweep_x).clamp(pad, (w - pad).max(pad));

        let (x, y) = if t < 0.5 {
            let u = t * 2.0;
            let hook_y = (base_y - if self.tall { 6.0 } else { 1.6 }).max(1.0);
            let cx1 = base_x + side * sweep_x * 1.1;
            let cx2 = base_x - side * sweep_x * 0.55;
            let cy2 = lerp(base_y, low_y, 0.72);
            (
                cubic_bez(base_x, cx1, cx2, apex_x, u),
                cubic_bez(base_y, hook_y, cy2, low_y, u),
            )
        } else {
            let u = (t - 0.5) * 2.0;
            let dip_y = (low_y + if self.tall { 5.5 } else { 1.1 }).min(h - 2.0);
            let cx1 = apex_x + side * sweep_x * 0.65;
            let cx2 = base_x + side * sweep_x * 0.95;
            let cy2 = lerp(base_y, low_y, 0.22);
            (
                cubic_bez(apex_x, cx1, cx2, base_x, u),
                cubic_bez(low_y, dip_y, cy2, base_y, u),
            )
        };
        (
            x.clamp(pad, (w - pad).max(pad)),
            y.clamp(1.0, (h - 2.0).max(1.0)),
        )
    }

    fn alien_pos(&self, a: &Alien) -> (f64, f64) {
        self.alien_pos_at(a, a.dive)
    }

    fn palette(&self, d: &PixelDials) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let bg_hue = hue.map(|h| shift_hue(h, -28.0));
        let neb_hue_b = hue.map(|h| shift_hue(h, 48.0));
        let enemy_hue = hue.map(|h| shift_hue(h, -52.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;
        let at = |c: u32, sa: f64, ba: f64| apply_tints(c, s, b, 0x4a4d54, sa, ba);

        // Day = vivid twilight-arcade royal cobalt cabinet screen
        // Night = pitch-black glowing vintage CRT phosphor cavern
        let bg_top = at(
            mix(
                wash_tint(0x111f47, bg_hue, 0.74, 0.12),
                wash_tint(0x02030a, bg_hue, 0.44, 0.05),
                n,
            ),
            0.70,
            0.78,
        );
        let bg_mid = at(
            mix(
                wash_tint(0x1b2f64, hue, 0.68, 0.11),
                wash_tint(0x060818, hue, 0.48, 0.06),
                n,
            ),
            0.70,
            0.78,
        );
        let bg_bot = at(
            mix(
                wash_tint(0x0d1838, bg_hue, 0.72, 0.10),
                wash_tint(0x030510, bg_hue, 0.46, 0.05),
                n,
            ),
            0.70,
            0.80,
        );
        let scanline = at(mix(bg_top, 0x010206, 0.78), 0.70, 0.80);

        let nebula_a = at(hero_tint(mix(0x3a6be0, 0x6238ff, n), hue, 0.20), 0.72, 0.76);
        let nebula_b = at(
            hero_tint(mix(0xa848d6, 0xff2e9a, n), neb_hue_b, 0.20),
            0.72,
            0.76,
        );
        let planet_body = at(
            mix(
                wash_tint(0x162b58, hue, 0.70, 0.11),
                wash_tint(0x09112b, hue, 0.65, 0.09),
                n,
            ),
            0.68,
            0.78,
        );
        let planet_rim = at(
            hero_tint(mix(0x5ec8ff, 0x42f0ff, n), neb_hue_b, 0.20),
            0.66,
            0.72,
        );
        let rail = at(
            mix(
                wash_tint(0xb6c4df, bg_hue, 0.42, 0.07),
                wash_tint(0x30426b, hue, 0.64, 0.11),
                n,
            ),
            0.62,
            0.72,
        );
        let rail_hi = mix(rail, 0xffffff, 0.62);

        // Hero starfighter, beams, and curved arch bunkers wear the curated session hue!
        let hero = at(hero_tint(mix(0x3bf080, 0x48ff94, n), hue, 0.21), 0.54, 0.52);
        let hero_hi = mix(hero, 0xffffff, lerp(0.46, 0.66, n));
        let hero_dark = mix(hero, 0x07101c, 0.48);
        let cockpit = if b > 0.45 { 0xd8faff } else { 0xfff3ad };
        let beam = mix(hero_hi, 0xffffff, 0.42);

        let bunker_hi = at(hero_tint(mix(0x30db72, 0x38ff88, n), hue, 0.19), 0.64, 0.58);
        let bunker_top = mix(bunker_hi, 0xffffff, 0.48);
        let bunker_dark = mix(bunker_hi, bg_bot, 0.54);
        let bunker_chip = mix(bunker_hi, bg_bot, 0.48);

        // Classic iconic 3-tier retro enemy sprites: distinct silhouettes & colors harmonized to cabinet!
        let squid = at(
            mix(
                wash_tint(0xf74eb4, enemy_hue, 0.34, 0.19),
                wash_tint(0xff3ce2, enemy_hue, 0.32, 0.21),
                n,
            ),
            0.64,
            0.66,
        );
        let crab = at(
            mix(
                wash_tint(0x2ce0f5, neb_hue_b, 0.34, 0.19),
                wash_tint(0x28faff, neb_hue_b, 0.32, 0.21),
                n,
            ),
            0.64,
            0.54,
        );
        let octo = at(
            mix(
                wash_tint(0xf7b92c, enemy_hue, 0.30, 0.19),
                wash_tint(0xa8ff38, enemy_hue, 0.28, 0.21),
                n,
            ),
            0.64,
            0.68,
        );

        Pal {
            bg_top,
            bg_mid,
            bg_bot,
            scanline,
            nebula_a,
            nebula_b,
            planet_body,
            planet_rim,
            rail,
            rail_hi,
            star_far: at(mix(0x6e85b8, 0x4b5c8a, n), 0.72, 0.62),
            star_mid: at(mix(0xb6caf2, 0xa8beee, n), 0.68, 0.55),
            star_near: at(mix(0xf4f8ff, 0xffffff, n), 0.64, 0.45),
            hero,
            hero_hi,
            hero_dark,
            cockpit,
            beam,
            bunker_top,
            bunker_hi,
            bunker_dark,
            bunker_chip,
            squid,
            squid_hi: mix(squid, 0xffffff, 0.48),
            crab,
            crab_hi: mix(crab, 0xffffff, 0.48),
            octo,
            octo_hi: mix(octo, 0xffffff, 0.48),
            eye: bg_top,
            ufo: at(mix(0xf0364c, 0xff2950, n), 0.58, 0.66),
            ufo_dome: at(mix(0xffd24d, 0xffe46b, n), 0.58, 0.62),
            bolt: at(mix(0xffcb4d, 0xfff26b, n), 0.60, 0.48),
            flame_core: 0xfff4b0,
            flame_tip: 0xff6e24,
            tractor_a: at(hero_tint(0x38f2ff, neb_hue_b, 0.20), 0.65, 0.50),
            tractor_b: at(hero_tint(0xc05cff, hue, 0.20), 0.65, 0.50),
            emp: 0x42efff,
            emp_hi: 0xd8fbff,
            static_grey: 0x7a7f88,
        }
    }

    /// Hand-crafted pure-`QUAD` (`keep: true`) 2-frame pixel-art invaders — zero `p.dot`!
    #[allow(clippy::too_many_arguments)]
    fn draw_alien(
        p: &mut Painter,
        pal: &Pal,
        x: f64,
        y: f64,
        kind: u8,
        frame: u8,
        sz: SpriteSize,
        night: f64,
        diving: bool,
    ) {
        let (base, hi) = match kind {
            0 => (pal.squid, pal.squid_hi),
            1 => (pal.crab, pal.crab_hi),
            _ => (pal.octo, pal.octo_hi),
        };
        let dark = mix(base, pal.bg_bot, 0.42);
        if night > 0.30 && diving {
            soft_orb(p, x, y, 3.2, base, night * 0.36, true);
        }
        let cx = x.round() as i32;
        let cy = y.round() as i32;
        match sz {
            SpriteSize::Tiny => {
                put_i(p, cx - 1, cy, base, true);
                put_i(p, cx, cy, hi, true);
                put_i(p, cx + 1, cy, if frame == 0 { base } else { dark }, true);
            }
            SpriteSize::Compact => {
                // Crisp 3x2 two-frame icons so 15x4 & 120x5 aliens NEVER break into dots!
                match kind {
                    0 => {
                        // Squid 3x2
                        put_i(p, cx, cy, hi, true);
                        put_i(p, cx - 1, cy + 1, base, true);
                        put_i(p, cx + 1, cy + 1, base, true);
                        if frame == 0 {
                            put_i(p, cx - 1, cy, dark, true);
                            put_i(p, cx + 1, cy, dark, true);
                        } else {
                            put_i(p, cx, cy + 1, hi, true);
                        }
                    }
                    1 => {
                        // Crab 3x2
                        put_i(p, cx, cy, hi, true);
                        put_i(p, cx, cy + 1, base, true);
                        if frame == 0 {
                            put_i(p, cx - 1, cy, base, true);
                            put_i(p, cx + 1, cy, base, true);
                            put_i(p, cx - 1, cy + 1, dark, true);
                            put_i(p, cx + 1, cy + 1, dark, true);
                        } else {
                            put_i(p, cx - 1, cy + 1, base, true);
                            put_i(p, cx + 1, cy + 1, base, true);
                        }
                    }
                    _ => {
                        // Octopus 3x2
                        put_i(p, cx - 1, cy, base, true);
                        put_i(p, cx, cy, hi, true);
                        put_i(p, cx + 1, cy, base, true);
                        if frame == 0 {
                            put_i(p, cx - 1, cy + 1, base, true);
                            put_i(p, cx + 1, cy + 1, base, true);
                        } else {
                            put_i(p, cx, cy + 1, base, true);
                        }
                    }
                }
            }
            SpriteSize::Full => {
                // Bold iconic 5x3 two-frame pixel-art sprites!
                match kind {
                    0 => {
                        // Squid boss (magenta/rose): pointed crown, eyes, flaring/crossed tentacles
                        if frame == 0 {
                            put_i(p, cx, cy - 1, hi, true);
                            put_i(p, cx - 1, cy, base, true);
                            put_i(p, cx, cy, hi, true);
                            put_i(p, cx + 1, cy, base, true);
                            put_i(p, cx - 2, cy + 1, base, true);
                            put_i(p, cx, cy + 1, base, true);
                            put_i(p, cx + 2, cy + 1, base, true);
                        } else {
                            put_i(p, cx - 1, cy - 1, hi, true);
                            put_i(p, cx, cy - 1, hi, true);
                            put_i(p, cx + 1, cy - 1, hi, true);
                            put_i(p, cx - 2, cy, base, true);
                            put_i(p, cx - 1, cy, pal.eye, true);
                            put_i(p, cx, cy, base, true);
                            put_i(p, cx + 1, cy, pal.eye, true);
                            put_i(p, cx + 2, cy, base, true);
                            put_i(p, cx - 1, cy + 1, base, true);
                            put_i(p, cx + 1, cy + 1, base, true);
                        }
                    }
                    1 => {
                        // Crab (electric cyan): unmistakable raising & lowering pincers!
                        if frame == 0 {
                            put_i(p, cx - 2, cy - 1, hi, true);
                            put_i(p, cx, cy - 1, hi, true);
                            put_i(p, cx + 2, cy - 1, hi, true);
                            put_i(p, cx - 2, cy, base, true);
                            put_i(p, cx - 1, cy, hi, true);
                            put_i(p, cx, cy, base, true);
                            put_i(p, cx + 1, cy, hi, true);
                            put_i(p, cx + 2, cy, base, true);
                            put_i(p, cx - 1, cy + 1, base, true);
                            put_i(p, cx + 1, cy + 1, base, true);
                        } else {
                            put_i(p, cx - 1, cy - 1, hi, true);
                            put_i(p, cx, cy - 1, hi, true);
                            put_i(p, cx + 1, cy - 1, hi, true);
                            put_i(p, cx - 2, cy, base, true);
                            put_i(p, cx - 1, cy, pal.eye, true);
                            put_i(p, cx, cy, base, true);
                            put_i(p, cx + 1, cy, pal.eye, true);
                            put_i(p, cx + 2, cy, base, true);
                            put_i(p, cx - 2, cy + 1, base, true);
                            put_i(p, cx + 2, cy + 1, base, true);
                        }
                    }
                    _ => {
                        // Octopus (bright lime/gold): rounded dome + alternating splayed legs
                        put_i(p, cx - 1, cy - 1, hi, true);
                        put_i(p, cx, cy - 1, hi, true);
                        put_i(p, cx + 1, cy - 1, hi, true);
                        put_i(p, cx - 2, cy, base, true);
                        put_i(p, cx - 1, cy, if frame == 0 { pal.eye } else { hi }, true);
                        put_i(p, cx, cy, base, true);
                        put_i(p, cx + 1, cy, if frame == 0 { pal.eye } else { hi }, true);
                        put_i(p, cx + 2, cy, base, true);
                        if frame == 0 {
                            put_i(p, cx - 2, cy + 1, base, true);
                            put_i(p, cx, cy + 1, hi, true);
                            put_i(p, cx + 2, cy + 1, base, true);
                        } else {
                            put_i(p, cx - 1, cy + 1, base, true);
                            put_i(p, cx + 1, cy + 1, base, true);
                        }
                    }
                }
            }
        }
    }

    fn render(&self, p: &mut Painter, d: &PixelDials) {
        if p.w == 0 || p.h == 0 {
            return;
        }
        let w = p.w as f64;
        let h = p.h as f64;
        let n = d.night;
        let work = work_factor(&self.ps.dials, d.level);
        let at_rest = self.ps.dials.at_rest();
        let pal = self.palette(d);
        let sz = Self::sprite_size(p.w, p.h);
        let bezel = Self::has_bezel(p.w);

        // 1. Deep space gradient + subtle vintage CRT scanlines in Night mode
        let h_den = p.h.max(1) as f64;
        for y in 0..p.h {
            let fy = y as f64 / h_den;
            let grad = if fy < 0.55 {
                mix(pal.bg_top, pal.bg_mid, fy / 0.55)
            } else {
                mix(pal.bg_mid, pal.bg_bot, (fy - 0.55) / 0.45)
            };
            let row_c = if n > 0.25 && y % 2 == 1 {
                mix(grad, pal.scanline, n * 0.52)
            } else {
                grad
            };
            for x in 0..p.w {
                p.set(x as f64, y as f64, row_c, false);
            }
        }

        // 2. Drifting translucent glowing space nebula clouds (`soft_orb`)
        let neb_count = if self.tall { 5 } else { 3 };
        for i in 0..neb_count {
            let fi = i as f64;
            let base_x = hash1(fi * 41.3 + self.seed * 2.1);
            let base_y = hash1(fi * 67.9 + self.seed * 3.7);
            let (nx, ny) = if self.tall {
                (
                    (base_x + (self.nebula_t * 0.08 + fi * 1.4).sin() * 0.14).rem_euclid(1.0) * w,
                    (base_y + self.nebula_t * 0.022 * (0.7 + fi * 0.12)).rem_euclid(1.2) * h
                        - h * 0.1,
                )
            } else {
                (
                    (base_x + self.nebula_t * 0.018 * if i % 2 == 0 { 1.0 } else { -0.75 })
                        .rem_euclid(1.2)
                        * w
                        - w * 0.1,
                    (0.18 + base_y * 0.56 + (self.nebula_t * 0.10 + fi).sin() * 0.05) * h,
                )
            };
            let radius = if self.tall {
                (w * 0.48).clamp(8.0, 26.0)
            } else {
                (w * 0.26).clamp(6.0, 28.0)
            };
            let ncol = if i % 2 == 0 {
                pal.nebula_a
            } else {
                pal.nebula_b
            };
            let alpha =
                lerp(0.18, 0.24, n) * (0.85 + 0.15 * (self.nebula_t * 0.25 + fi * 1.7).sin());
            soft_orb(p, nx, ny, radius, ncol, alpha, n > 0.35);
        }

        // 3. Curved luminous distant planetary horizon rim sweeping along bottom!
        let limb_base = if self.tall {
            h - 4.6
        } else if p.h >= 16 {
            h - 2.3
        } else {
            h - 1.1
        };
        let curve_drop = if self.tall {
            5.0
        } else {
            (h * 0.16).clamp(1.0, 3.6)
        };
        let rim_start_y = (limb_base - 1.5).floor().max(0.0) as usize;
        for x in 0..p.w {
            let nx = (x as f64 + 0.5 - w * 0.5) / (w * 0.5).max(1.0);
            let limb_y = limb_base + nx * nx * curve_drop;
            for y in rim_start_y..p.h {
                let dy = y as f64 - limb_y;
                if (-1.2..=0.7).contains(&dy) {
                    let g = clamp01(1.0 - (dy + 0.15).abs() / 1.05).powi(2);
                    let glow_k = g * lerp(0.46, 0.58, n) * (0.65 + 0.35 * (1.0 - nx * nx * 0.55));
                    if n > 0.4 {
                        add_px(p, x as f64, y as f64, pal.planet_rim, glow_k);
                    } else {
                        blend_px(p, x as f64, y as f64, pal.planet_rim, glow_k, false);
                    }
                } else if dy > 0.7 {
                    let deep = clamp01((dy - 0.7) / 2.5);
                    blend_px(
                        p,
                        x as f64,
                        y as f64,
                        mix(pal.planet_rim, pal.planet_body, 0.55 + deep * 0.45),
                        0.62,
                        false,
                    );
                }
            }
        }

        // 4. Sweeping glowing Boss Tractor-Beam shimmer cone (levels 9..10!)
        if !at_rest && work > 0.80 && p.h >= 16 {
            if let Some(boss) = self
                .aliens
                .iter()
                .find(|a| a.alive && a.kind == 0 && a.dive > 0.24 && a.dive < 0.74)
            {
                let (bx, by) = self.alien_pos(boss);
                let beam_h = if self.tall {
                    18.0
                } else {
                    (h - by - 1.0).clamp(4.0, 10.0)
                };
                let y_start = (by + 1.5).ceil().max(0.0) as usize;
                let y_end = ((by + beam_h).ceil() as usize).min(p.h);
                for y in y_start..y_end {
                    let frac = (y as f64 - by) / beam_h.max(1.0);
                    let half_w = 0.8 + frac * if self.tall { 5.8 } else { 4.4 };
                    let ring = (frac * 14.0 - d.t * 0.45).sin() * 0.5 + 0.5;
                    let col = if ((y as f64 - d.t * 0.35).floor() as i32) % 2 == 0 {
                        pal.tractor_a
                    } else {
                        pal.tractor_b
                    };
                    let alpha = (0.16 + ring * 0.28) * (1.0 - frac * 0.55);
                    let x0 = (bx - half_w).floor().max(0.0) as usize;
                    let x1 = ((bx + half_w).ceil() as usize).min(p.w);
                    for x in x0..x1 {
                        let edge = 1.0 - ((x as f64 - bx).abs() / half_w.max(0.5)).powi(2);
                        add_px(p, x as f64, y as f64, col, alpha * edge.max(0.0));
                    }
                }
            }
        }

        // 5. Additive explosion light blooms (behind sprites so silhouettes stay crisp!)
        for br in &self.bursts {
            if br.age < 0.45 {
                let fade = 1.0 - br.age / 0.45;
                let r = if br.big { 5.2 } else { 2.8 };
                let col = match br.kind {
                    3 => 0xffe46b,
                    4 => pal.emp,
                    _ => {
                        if br.age < 0.16 {
                            0xffffff
                        } else {
                            pal.flame_tip
                        }
                    }
                };
                soft_orb(
                    p,
                    br.x,
                    br.y * 0.5,
                    r,
                    col,
                    fade * lerp(0.32, 0.62, n),
                    true,
                );
            }
        }

        // 6. Gleaming silver side bezel rails (day & night trim + top corner cabinet LEDs!)
        if bezel {
            for y in 0..p.h {
                let shim = ((y as f64 * 0.25 - self.star_t * 0.4).sin() * 0.5 + 0.5).powi(4);
                let rc = mix(pal.rail, pal.rail_hi, shim * 0.38);
                put_i(p, 0, y as i32, rc, true);
                put_i(p, (p.w - 1) as i32, y as i32, rc, true);
            }
            let led = mix(pal.rail_hi, 0xffe694, 0.45);
            p.lamp(0.0, 0.0, led);
            p.lamp((p.w - 1) as f64, 0.0, led);
        }

        // 7. Blinking Crimson / Gold Mystery UFO Mothership with chasing dome lights!
        if self.ufo_active {
            let ux = self.ufo_x.round() as i32;
            let uy = if self.tall {
                4
            } else if p.h >= 20 {
                1
            } else {
                0
            };
            if n > 0.2 {
                soft_orb(p, self.ufo_x, uy as f64, 4.4, pal.ufo, n * 0.36, true);
            }
            if p.w >= 46 && p.h >= 14 {
                // Detailed 7x2 mothership saucer
                put_i(p, ux - 1, uy, pal.ufo_dome, true);
                put_i(p, ux, uy, mix(pal.ufo_dome, 0xffffff, 0.5), true);
                put_i(p, ux + 1, uy, pal.ufo_dome, true);
                for dx in -3..=3 {
                    let c = if dx == -3 || dx == 3 {
                        mix(pal.ufo, 0xffffff, 0.32)
                    } else {
                        pal.ufo
                    };
                    put_i(p, ux + dx, uy + 1, c, true);
                }
                let phase = (d.t as usize / 2) % 3;
                let chase = [-2, 0, 2];
                let lights = [0xffe866, 0x5ef7ff, 0xffffff];
                for k in 0..3 {
                    let col = lights[(k + phase) % 3];
                    p.lamp((ux + chase[k]) as f64, (uy + 1) as f64, col);
                }
            } else {
                // Compact 5x1 saucer
                for dx in -2..=2 {
                    put_i(p, ux + dx, uy, pal.ufo, true);
                }
                let strobe = ((d.t as usize / 2) % 3) as i32 - 1;
                p.lamp((ux + strobe) as f64, uy as f64, 0xfff08a);
            }
        }

        // 8. Alien formation & swooping Galaga dive attackers (pure `QUAD`, `keep: true`!)
        for a in &self.aliens {
            if !a.alive {
                continue;
            }
            let (ax, ay) = self.alien_pos(a);
            Self::draw_alien(
                p,
                &pal,
                ax,
                ay,
                a.kind,
                self.anim_frame,
                sz,
                n,
                a.dive > 0.0,
            );
        }

        // 9. Sculpted curved-arch destructible pixel bunkers (+ hit flash & wave regen shimmer!)
        if self.bunker_n > 0 && self.bw > 0 && self.bh > 0 {
            let (start, step, by) = self.bunker_layout();
            let by_i = by.round() as i32;
            let regen_x = self.bunker_regen * w;
            for b in 0..self.bunker_n {
                let bx0 = (start + b as f64 * step - self.bw as f64 * 0.5).round() as i32;
                let base = b * self.bw * self.bh;
                for r in 0..self.bh {
                    for c in 0..self.bw {
                        let idx = base + r * self.bw + c;
                        let hp = self.bunkers.get(idx).copied().unwrap_or(0);
                        if hp == 0 {
                            continue;
                        }
                        let px = bx0 + c as i32;
                        if self.bunker_regen < 1.0 && px as f64 > regen_x {
                            continue;
                        }
                        let scan = if self.bunker_regen < 1.0 {
                            clamp01(1.0 - (regen_x - px as f64) / 3.5)
                        } else {
                            0.0
                        };
                        let fl = self.bunker_flash.get(idx).copied().unwrap_or(0.0);
                        let flicker = if self.k_smoke > 0.55
                            && hash(px as f64, r as f64, (d.t * 0.4).floor()) > 0.86
                        {
                            0.45
                        } else {
                            0.0
                        };
                        let mut col = if hp >= 2 {
                            if r == 0 {
                                pal.bunker_top
                            } else if r + 1 == self.bh && self.bh >= 3 {
                                pal.bunker_dark
                            } else {
                                pal.bunker_hi
                            }
                        } else {
                            pal.bunker_chip
                        };
                        if flicker > 0.0 {
                            col = mix(col, pal.static_grey, flicker * self.k_smoke);
                        }
                        if fl > 0.05 || scan > 0.05 {
                            col = mix(col, 0xffffff, fl.max(scan * 0.88));
                        }
                        put_i(p, px, by_i + r as i32, col, true);
                    }
                }
            }
        }

        // 10. Companion Galaga wingman fighters flying tight flanking formation!
        let ship_y = self.ship_y();
        let sy_i = ship_y.round() as i32;
        let min_x = if bezel { 2.0 } else { 1.0 };
        let max_x = (w - if bezel { 3.0 } else { 2.0 }).max(min_x);
        for m in &self.crew.mates {
            let wc = companion_color(m.slot, m.seed);
            let wc_hi = mix(wc, 0xffffff, 0.48);
            let rest = resting(Some(m)) || at_rest;
            let inner = if sz == SpriteSize::Full { 5.2 } else { 3.6 };
            let outer = if sz == SpriteSize::Full { 9.2 } else { 6.6 };
            let offset = match m.slot % 4 {
                0 => -inner,
                1 => inner,
                2 => -outer,
                _ => outer,
            };
            let target_x = (self.ship_x + offset).clamp(min_x, max_x);
            let entry_x = if offset < 0.0 { min_x } else { max_x };
            let wx = lerp(entry_x, target_x, m.here);
            let bob_y = if finished(Some(m)) {
                -(1.0 - m.here) * (h * 0.65)
            } else if rest {
                0.0
            } else {
                (d.t * 0.16 + m.seed * TAU).sin() * 0.45 * m.busy
            };
            let wy = (ship_y + bob_y).clamp(0.0, ship_y).round() as i32;
            let wxi = wx.round() as i32;

            if !failed(Some(m)) {
                put_i(p, wxi, wy, wc_hi, true);
                if sz == SpriteSize::Full {
                    put_i(p, wxi - 1, wy, wc, true);
                    put_i(p, wxi + 1, wy, wc, true);
                    if wy >= 1 {
                        put_i(p, wxi, wy - 1, wc_hi, true);
                    }
                }
            } else {
                put_i(p, wxi, wy, pal.static_grey, true);
            }

            if m.waiting && beckon(m, d.t) {
                p.lamp(wxi as f64, (wy - 1).max(0) as f64, 0xffd24d);
            }
        }

        // 11. Hero Starfighter: bold winged arrowhead, cockpit lamp, banking & dual thruster flames!
        let sx = self.ship_x.round() as i32;
        let bank: i32 = if at_rest || self.ship_vx.abs() < 0.22 {
            0
        } else if self.ship_vx > 0.0 {
            1
        } else {
            -1
        };
        if n > 0.25 {
            soft_orb(p, self.ship_x, ship_y, 3.8, pal.hero, n * 0.28, true);
        }
        let left_wing_c = if bank < 0 { pal.hero_hi } else { pal.hero };
        let right_wing_c = if bank > 0 { pal.hero_hi } else { pal.hero };
        if self.tall && p.w >= 32 {
            // Heroic 7x3 TATE winged arrowhead starfighter!
            put_i(p, sx, sy_i - 2, pal.hero_hi, true);
            put_i(p, sx - 1, sy_i - 1, left_wing_c, true);
            put_i(p, sx, sy_i - 1, pal.cockpit, true);
            put_i(p, sx + 1, sy_i - 1, right_wing_c, true);
            put_i(p, sx - 3, sy_i, pal.hero_hi, true);
            put_i(p, sx - 2, sy_i, left_wing_c, true);
            put_i(p, sx - 1, sy_i, pal.hero_dark, true);
            put_i(p, sx, sy_i, pal.hero, true);
            put_i(p, sx + 1, sy_i, pal.hero_dark, true);
            put_i(p, sx + 2, sy_i, right_wing_c, true);
            put_i(p, sx + 3, sy_i, pal.hero_hi, true);
            p.lamp(sx as f64, (sy_i - 1) as f64, pal.cockpit);
            // Animated dual thruster flame plumes!
            let flick = (d.t as usize) % 3;
            if at_rest {
                p.lamp((sx - 1) as f64, (sy_i + 1) as f64, pal.flame_core);
                p.lamp((sx + 1) as f64, (sy_i + 1) as f64, pal.flame_core);
            } else {
                let len = 1 + (work * 2.2) as i32 + i32::from(flick == 0);
                for fl in 1..=len {
                    let fc = if fl == 1 {
                        pal.flame_core
                    } else {
                        pal.flame_tip
                    };
                    put_i(p, sx - 1, sy_i + fl, fc, true);
                    put_i(p, sx + 1, sy_i + fl, fc, true);
                }
            }
        } else if sz == SpriteSize::Full {
            // Bold 5x2 winged arrowhead fighter (24x8, 40x12)
            put_i(p, sx, sy_i - 1, pal.hero_hi, true);
            put_i(p, sx - 2, sy_i, left_wing_c, true);
            put_i(p, sx - 1, sy_i, left_wing_c, true);
            put_i(p, sx, sy_i, pal.cockpit, true);
            put_i(p, sx + 1, sy_i, right_wing_c, true);
            put_i(p, sx + 2, sy_i, right_wing_c, true);
            if bank != 0 {
                put_i(p, sx + bank * 2, sy_i - 1, pal.hero_hi, true);
            }
            p.lamp(sx as f64, sy_i as f64, pal.cockpit);
            // Dual animated thruster flames right underneath (`y = h - 1`)
            if sy_i + 1 < p.h as i32 {
                let fc = if at_rest {
                    mix(pal.flame_core, pal.flame_tip, 0.35)
                } else if (d.t as usize) % 2 == 0 {
                    pal.flame_core
                } else {
                    pal.flame_tip
                };
                put_i(p, sx - 1, sy_i + 1, fc, true);
                put_i(p, sx + 1, sy_i + 1, fc, true);
            }
        } else {
            // Compact crisp 3x2 fighter (15x4, 120x5, 6x3)
            put_i(p, sx - 1, sy_i, left_wing_c, true);
            put_i(p, sx, sy_i, pal.cockpit, true);
            put_i(p, sx + 1, sy_i, right_wing_c, true);
            if sy_i >= 1 {
                put_i(p, sx, sy_i - 1, pal.hero_hi, true);
            }
            p.lamp(sx as f64, sy_i as f64, pal.cockpit);
        }

        // 12. EMP electric-cyan parabolic protective shield dome glow (Blue tint!)
        if self.k_blue > 0.12 {
            let dome_y_px = h - 0.6;
            let rx = (w * 0.47).max(4.0);
            let ry = if self.tall { 19.0 } else { (h * 0.36).max(2.6) };
            let pulse = 0.68 + 0.32 * self.emp_phase.sin();
            let steps = (rx * 2.4).ceil().max(12.0) as usize;
            for i in 0..=steps {
                let ang = lerp(-PI * 0.96, -PI * 0.04, i as f64 / steps as f64);
                let ex = w * 0.5 + ang.cos() * rx;
                let ey_px = dome_y_px + ang.sin() * ry;
                if ey_px >= 0.0 && ey_px < h {
                    add_px(p, ex, ey_px, pal.emp, self.k_blue * 0.24 * pulse);
                }
            }
        }

        // 13. Smoke tint static interference cloud strips
        if self.k_smoke > 0.08 {
            let strip_n = ((p.w * p.h) / 90).clamp(4, 34);
            let salt = (d.t * 0.45).floor();
            for i in 0..strip_n {
                let fi = i as f64;
                let sx_n = hash(fi, salt, self.seed + 3.0) * w;
                let sy_n = hash(fi, salt, self.seed + 9.0) * h;
                let len = 1 + (hash(fi, salt, self.seed + 15.0) * 3.0) as usize;
                for dx in 0..len {
                    blend_px(
                        p,
                        sx_n + dx as f64,
                        sy_n,
                        pal.static_grey,
                        self.k_smoke * 0.42,
                        false,
                    );
                }
            }
        }

        // === BRAILLE OVERLAY PASS (strictly over empty non-`keep` cells via `safe_dot`!) ===

        // 14. 3-Layer parallax scrolling starfield (stationary twinkling at idle!)
        let base_stars = ((d.columns * d.rows) / 6).clamp(6, 72);
        let dw_f = p.dw as f64;
        let dh_f = p.dh as f64;
        for i in 0..base_stars {
            let fi = i as f64;
            let layer = i % 3; // 0 = far slow, 1 = mid, 2 = near bright
            let speed = match layer {
                0 => 0.22,
                1 => 0.55,
                _ => 1.05,
            };
            let ox = hash1(fi * 29.3 + self.seed * 1.7) * dw_f;
            let oy = hash1(fi * 61.7 + self.seed * 3.1) * dh_f;
            let (sx_d, sy_d) = if self.tall {
                (ox, (oy + self.scroll_t * speed).rem_euclid(dh_f))
            } else {
                // Subtle outward panoramic drift across deep cosmic space on band frames
                let dir = if ox < dw_f * 0.5 { -0.45 } else { 0.45 };
                (
                    (ox + self.scroll_t * speed * dir).rem_euclid(dw_f),
                    (oy + self.scroll_t * speed * 0.14).rem_euclid(dh_f),
                )
            };
            let rate = 0.35 + hash1(fi * 17.3) * 0.65;
            let tw = 0.48 + 0.52 * (self.star_t * rate + fi * 2.3).sin();
            let base_c = match layer {
                0 => pal.star_far,
                1 => pal.star_mid,
                _ => pal.star_near,
            };
            let vis = lerp(0.55, 0.96, n) * tw;
            safe_dot(p, sx_d, sy_d, mix(pal.bg_top, base_c, vis));
        }

        // 15. Subtle faint dotted Bézier dive trails behind swooping Galaga attackers!
        for a in &self.aliens {
            if !a.alive || a.dive <= 0.02 {
                continue;
            }
            let base = match a.kind {
                0 => pal.squid_hi,
                1 => pal.crab_hi,
                _ => pal.octo_hi,
            };
            for k in 1..=6 {
                let past = a.dive - k as f64 * 0.026;
                if past <= 0.0 {
                    break;
                }
                let (tx, ty) = self.alien_pos_at(a, past);
                let fade = (1.0 - k as f64 / 7.0) * lerp(0.45, 0.72, n);
                safe_dot(p, tx, ty * 2.0, mix(pal.bg_mid, base, fade));
            }
        }

        // 16. EMP dome crisp electric crest dots on Blue tint
        if self.k_blue > 0.12 {
            let dome_y_d = (h - 0.6) * 2.0;
            let rx = (w * 0.47).max(4.0);
            let ry_d = if self.tall { 38.0 } else { (h * 0.72).max(5.2) };
            let pulse = 0.65 + 0.35 * self.emp_phase.sin();
            let steps = (rx * 2.6).ceil().max(14.0) as usize;
            for i in 0..=steps {
                let ang = lerp(-PI * 0.96, -PI * 0.04, i as f64 / steps as f64);
                let ex = w * 0.5 + ang.cos() * rx;
                let ey = dome_y_d + ang.sin() * ry_d;
                let col = if (i + (d.t as usize)) % 5 == 0 {
                    pal.emp_hi
                } else {
                    pal.emp
                };
                safe_dot(p, ex, ey, mix(pal.bg_bot, col, self.k_blue * pulse));
            }
        }

        // 17. Player single/twin/triple spread-shot beams & enemy zigzag braille bolts
        for sh in &self.shots {
            if sh.friendly {
                let col = sh.color_override.unwrap_or(pal.beam);
                safe_dot(p, sh.x, sh.y, 0xffffff);
                safe_dot(p, sh.x - sh.vx * 0.5, sh.y + 1.1, col);
                safe_dot(p, sh.x - sh.vx, sh.y + 2.2, mix(pal.bg_mid, col, 0.55));
            } else {
                let zig = if (sh.y as i32) % 2 == 0 { -0.55 } else { 0.55 };
                safe_dot(p, sh.x + zig, sh.y, 0xffffff);
                safe_dot(p, sh.x - zig, sh.y - 1.1, pal.bolt);
                safe_dot(
                    p,
                    sh.x + zig * 0.6,
                    sh.y - 2.1,
                    mix(pal.bg_mid, pal.bolt, 0.55),
                );
            }
        }

        // 18. Multi-frame fiery orange -> gold -> white pixel explosions + expanding shockwave rings!
        for br in &self.bursts {
            let fade = clamp01(1.0 - br.age);
            let max_r = if br.big { 6.2 } else { 4.2 };
            let r = 0.6 + br.age * max_r;
            let tint_c = match br.kind {
                0 => pal.squid_hi,
                1 => pal.crab_hi,
                2 => pal.octo_hi,
                3 => 0xffe666,
                _ => pal.emp_hi,
            };
            let spark_c = if br.kind == 4 {
                mix(pal.bg_bot, pal.emp_hi, fade)
            } else if br.age < 0.22 {
                0xffffff
            } else if br.age < 0.48 {
                mix(0xffe46b, 0xff8c24, (br.age - 0.22) / 0.26)
            } else if br.age < 0.72 {
                mix(0xff5b1f, tint_c, (br.age - 0.48) / 0.24)
            } else {
                mix(pal.bg_bot, tint_c, fade * 2.4)
            };
            let rays = if br.big { 12 } else { 8 };
            for k in 0..rays {
                let ang = (k as f64 / rays as f64) * TAU + br.x * 0.7 + br.age * 0.55;
                let jitter = 0.78 + 0.34 * hash1(k as f64 * 13.7 + br.x);
                let rr = r * jitter;
                safe_dot(p, br.x + ang.cos() * rr, br.y + ang.sin() * rr, spark_c);
                if br.big && br.age < 0.65 {
                    safe_dot(
                        p,
                        br.x + ang.cos() * rr * 0.52,
                        br.y + ang.sin() * rr * 0.52,
                        0xfff2a8,
                    );
                }
            }
            if br.big || br.kind == 4 {
                let ring_c = if br.kind == 4 {
                    mix(pal.bg_bot, pal.emp, fade)
                } else {
                    mix(
                        pal.bg_bot,
                        if br.kind == 3 { 0xffe46b } else { 0xffa638 },
                        fade * 0.85,
                    )
                };
                safe_dot_ring(p, br.x, br.y, r * 0.92, ring_c);
            }
        }

        // 19. Companion failed smoke puff sparks
        for m in &self.crew.mates {
            if failed(Some(m)) {
                let inner = if sz == SpriteSize::Full { 5.2 } else { 3.6 };
                let outer = if sz == SpriteSize::Full { 9.2 } else { 6.6 };
                let off = match m.slot % 4 {
                    0 => -inner,
                    1 => inner,
                    2 => -outer,
                    _ => outer,
                };
                let wx = (self.ship_x + off).clamp(min_x, max_x);
                let wy_d = ship_y * 2.0 - 1.6;
                safe_dot(p, wx + (d.t * 0.5).sin() * 1.4, wy_d, pal.static_grey);
                safe_dot(p, wx - (d.t * 0.4).cos() * 1.2, wy_d - 1.1, pal.flame_tip);
            }
        }
    }
}

impl Scene for Invaders {
    fn dials(&mut self) -> &mut Dials {
        &mut self.ps.dials
    }

    fn ensure(&mut self, columns: usize, rows: usize) {
        if self.ps.ensure(columns, rows) {
            let d = self.ps.frame_dials();
            self.gw = columns * 2;
            self.gh = rows * 2;
            self.tall = d.tall;
            self.ship_x = self.gw as f64 * 0.5;
            self.ship_vx = 0.0;
            self.shots.clear();
            self.bursts.clear();
            self.ufo_active = false;
            self.rebuild_wave(true, false);
        }
    }

    fn step(&mut self) {
        let d = self.ps.step();
        if d.columns == 0 || d.rows == 0 {
            return;
        }
        if self.gw != d.columns * 2 || self.gh != d.rows * 2 {
            self.gw = d.columns * 2;
            self.gh = d.rows * 2;
            self.tall = d.tall;
            self.ship_x = self.gw as f64 * 0.5;
            self.rebuild_wave(true, false);
        }
        let w = self.gw as f64;
        let h = self.gh as f64;
        let dh = h * 2.0;
        let work = work_factor(&self.ps.dials, d.level);
        let rest = self.ps.dials.at_rest();
        self.crew
            .update(&self.ps.dials.agents, self.ps.dials.coverage_boost);
        self.k_smoke = ease_tint(self.k_smoke, d.tint == Tint::Smoke);
        self.k_blue = ease_tint(self.k_blue, d.tint == Tint::Blue);

        self.star_t += if rest { 0.04 } else { 0.09 + work * 0.11 };
        self.nebula_t += if rest { 0.03 } else { 0.08 + work * 0.14 };
        if !rest {
            self.scroll_t += if self.tall {
                0.16 + work * 0.52
            } else {
                0.08 + work * 0.24
            };
        }
        self.emp_phase += 0.16;
        for fl in &mut self.bunker_flash {
            *fl = (*fl - 0.18).max(0.0);
        }
        if self.bunker_regen < 1.0 {
            self.bunker_regen = (self.bunker_regen + 0.045).min(1.0);
        }

        if self.ps.dials.waiting {
            return;
        }
        if rest {
            self.ship_vx = 0.0;
            self.ship_x = approach(self.ship_x, w * 0.5, 0.14);
            self.march_x = approach(self.march_x, 0.0, 0.14);
            self.march_y = approach(self.march_y, 0.0, 0.14);
            self.shots.clear();
            self.bursts.clear();
            self.ufo_active = false;
            if self.aliens.iter().any(|a| !a.alive || a.dive > 0.0) {
                self.rebuild_wave(true, false);
            }
            return;
        }

        // Respawn fresh wave & smoothly regenerate bunkers in a shimmering sweep when cleared!
        if !self.aliens.iter().any(|a| a.alive) {
            self.rebuild_wave(true, true);
        }

        // Classic stepped 2-frame formation march (quickens as intensity rises & fleet thins!)
        let alive_count = self.aliens.iter().filter(|a| a.alive).count().max(1);
        let thin_boost = 1.0 + (1.0 - alive_count as f64 / self.aliens.len().max(1) as f64) * 0.55;
        let step_rate = (0.048 + work * 0.17) * thin_boost;
        self.march_acc += step_rate;
        if self.march_acc >= 1.0 {
            self.march_acc -= 1.0;
            self.anim_frame ^= 1;
            let max_shift = (w * 0.10).clamp(1.2, 8.5);
            let stride = if w <= 34.0 { 0.6 } else { 1.0 };
            self.march_x += self.march_dir * stride;
            if self.march_x.abs() >= max_shift {
                self.march_x = self.march_x.clamp(-max_shift, max_shift);
                self.march_dir = -self.march_dir;
                let max_drop = if self.tall {
                    h * 0.24
                } else if h <= 12.0 {
                    0.5
                } else {
                    h * 0.13
                };
                self.march_y = (self.march_y + 0.42).min(max_drop);
            }
        }

        // Galaga-style swooping dive squadrons! (level 6..8: 1-2, level 9..10: 3-ship squadron!)
        let dive_cap = if work > 0.80 {
            3
        } else if work > 0.62 {
            2
        } else if work > 0.46 {
            1
        } else {
            0
        };
        let active_dives = self
            .aliens
            .iter()
            .filter(|a| a.alive && a.dive > 0.0)
            .count();
        if active_dives < dive_cap && self.rng.f() < smoothstep(0.44, 0.96, work) * 0.16 {
            // Prefer peeling off upper rows (Squid / Crab) for dramatic swoops!
            let mut candidates: Vec<usize> = self
                .aliens
                .iter()
                .enumerate()
                .filter(|(_, a)| a.alive && a.dive == 0.0 && a.row <= 1)
                .map(|(i, _)| i)
                .collect();
            if candidates.is_empty() {
                candidates = self
                    .aliens
                    .iter()
                    .enumerate()
                    .filter(|(_, a)| a.alive && a.dive == 0.0)
                    .map(|(i, _)| i)
                    .collect();
            }
            if !candidates.is_empty() {
                let side = if self.rng.f() < 0.5 { -1.0 } else { 1.0 };
                let pick = candidates[(self.rng.int() as usize) % candidates.len()];
                self.aliens[pick].dive = 0.002;
                self.aliens[pick].dive_side = side;
                self.aliens[pick].dive_depth = 0.72 + self.rng.f() * 0.26;
                // Launch paired escort at levels 9..10 for dramatic synchronized Galaga squadron!
                if work > 0.80 && active_dives + 1 < dive_cap && candidates.len() >= 2 {
                    let pick2 = candidates[(self.rng.int() as usize) % candidates.len()];
                    if pick2 != pick {
                        self.aliens[pick2].dive = 0.001;
                        self.aliens[pick2].dive_side = side;
                        self.aliens[pick2].dive_depth = 0.62 + self.rng.f() * 0.24;
                    }
                }
            }
        }
        let dive_speed = 0.013 + work * 0.015;
        for a in &mut self.aliens {
            if a.alive && a.dive > 0.0 {
                a.dive += dive_speed;
                if a.dive >= 1.0 {
                    a.dive = 0.0;
                }
            }
        }

        // Mystery Crimson / Gold UFO Mothership gliding overhead (levels 4..10)
        if self.ufo_active {
            self.ufo_x += self.ufo_dir * (0.36 + work * 0.44);
            if self.ufo_x < -5.0 || self.ufo_x > w + 5.0 {
                self.ufo_active = false;
                self.ufo_cd = 52.0 + self.rng.f() * 48.0;
            }
        } else if work > 0.30 {
            self.ufo_cd -= 0.8 + work * 1.1;
            if self.ufo_cd <= 0.0 {
                self.ufo_active = true;
                self.ufo_dir = if self.rng.f() < 0.5 { 1.0 } else { -1.0 };
                self.ufo_x = if self.ufo_dir > 0.0 { -3.0 } else { w + 3.0 };
            }
        }

        // Smooth inertial dodging & targeting for hero starfighter!
        let min_x = if Self::has_bezel(self.gw) { 4.0 } else { 2.0 };
        let max_x = (w - min_x - 1.0).max(min_x);
        let mut goal_x = w * 0.5;
        let threat = self
            .shots
            .iter()
            .filter(|s| !s.friendly && s.y > dh * 0.54 && (s.x - self.ship_x).abs() < 4.6)
            .max_by(|a, b| a.y.total_cmp(&b.y));
        if let Some(t) = threat {
            goal_x = if t.x >= self.ship_x {
                (t.x - 6.5).max(min_x)
            } else {
                (t.x + 6.5).min(max_x)
            };
        } else if self.ufo_active && self.ufo_x > min_x && self.ufo_x < max_x && work > 0.45 {
            goal_x = self.ufo_x + self.ufo_dir * 2.5;
        } else if let Some(((tx, _), _)) = self
            .aliens
            .iter()
            .filter(|a| a.alive)
            .map(|a| (self.alien_pos(a), a.dive > 0.0))
            .min_by(|&((ax, _), ad), &((bx, _), bd)| {
                let da = (ax - self.ship_x).abs() - if ad { 5.0 } else { 0.0 };
                let db = (bx - self.ship_x).abs() - if bd { 5.0 } else { 0.0 };
                da.total_cmp(&db)
            })
        {
            goal_x = tx + (d.t * 0.09).sin() * 1.3;
        }
        let clamped_goal = goal_x.clamp(min_x, max_x);
        let accel = lerp(0.06, 0.14, work);
        self.ship_vx = self.ship_vx * 0.68 + (clamped_goal - self.ship_x) * accel;
        let max_v = lerp(0.75, 1.85, work);
        self.ship_vx = self.ship_vx.clamp(-max_v, max_v);
        self.ship_x = (self.ship_x + self.ship_vx).clamp(min_x, max_x);

        // Player laser fire: single (2..8), twin-linked (9), triple spread-shot (10)!
        let sy_d = (self.ship_y() - 1.2).max(0.5) * 2.0;
        self.fire_cd -= 0.85 + work * 2.0;
        if self.fire_cd <= 0.0 && self.shots.len() < 42 {
            if work > 0.90 {
                // Triple spread-shot climax!
                for vx in [-0.26, 0.0, 0.26] {
                    self.shots.push(Shot {
                        x: self.ship_x + vx * 4.0,
                        y: sy_d,
                        vx,
                        vy: -1.55,
                        friendly: true,
                        color_override: None,
                    });
                }
                self.fire_cd = 7.5;
            } else if work > 0.76 {
                // Rapid twin-linked energy beams!
                for dx in [-1.3, 1.3] {
                    self.shots.push(Shot {
                        x: self.ship_x + dx,
                        y: sy_d,
                        vx: 0.0,
                        vy: -1.48,
                        friendly: true,
                        color_override: None,
                    });
                }
                self.fire_cd = 7.0;
            } else {
                self.shots.push(Shot {
                    x: self.ship_x,
                    y: sy_d,
                    vx: 0.0,
                    vy: -(0.98 + work * 0.48),
                    friendly: true,
                    color_override: None,
                });
                self.fire_cd = lerp(21.0, 9.0, work);
            }
        }

        // Companion Galaga wingmen fire independent colored laser bolts when busy
        let sz = Self::sprite_size(self.gw, self.gh);
        for m in &self.crew.mates {
            if !resting(Some(m))
                && m.here > 0.7
                && self.shots.len() < 46
                && self.rng.f() < 0.048 * m.busy
            {
                let inner = if sz == SpriteSize::Full { 5.2 } else { 3.6 };
                let outer = if sz == SpriteSize::Full { 9.2 } else { 6.6 };
                let offset = match m.slot % 4 {
                    0 => -inner,
                    1 => inner,
                    2 => -outer,
                    _ => outer,
                };
                let wx = (self.ship_x + offset).clamp(min_x, max_x);
                self.shots.push(Shot {
                    x: wx,
                    y: sy_d,
                    vx: 0.0,
                    vy: -1.2,
                    friendly: true,
                    color_override: Some(companion_color(m.slot, m.seed)),
                });
            }
        }

        // Enemy zigzag bolts (diving attackers fire slightly more aggressively)
        self.enemy_cd -= 0.55 + work * 1.45;
        if self.enemy_cd <= 0.0 && self.shots.len() < 44 {
            let live: Vec<usize> = self
                .aliens
                .iter()
                .enumerate()
                .filter(|(_, a)| a.alive)
                .map(|(i, _)| i)
                .collect();
            if !live.is_empty() {
                let idx = live[(self.rng.int() as usize) % live.len()];
                let (ax, ay) = self.alien_pos(&self.aliens[idx]);
                self.shots.push(Shot {
                    x: ax,
                    y: (ay + 1.0) * 2.0,
                    vx: 0.0,
                    vy: 0.48 + work * 0.44,
                    friendly: false,
                    color_override: None,
                });
            }
            self.enemy_cd = lerp(32.0, 10.5, work);
        }

        // Advance shots & resolve hits against UFO, aliens, EMP dome, and destructible bunkers
        let (b_start, b_step, b_y) = self.bunker_layout();
        let prev_shots = std::mem::take(&mut self.shots);
        let mut next_shots = Vec::with_capacity(prev_shots.len());
        let emp_active = self.k_blue > 0.35;
        let emp_ry = if self.tall { 19.0 } else { (h * 0.36).max(2.6) };
        let emp_rx = (w * 0.47).max(4.0);
        let ufo_y_max = if self.tall {
            6.2
        } else if h >= 20.0 {
            3.2
        } else {
            1.9
        };
        let hit_rx = if sz == SpriteSize::Full { 2.3 } else { 1.4 };
        let hit_ry = if sz == SpriteSize::Full { 1.5 } else { 1.1 };

        for mut sh in prev_shots {
            sh.x += sh.vx;
            sh.y += sh.vy;
            if sh.y < 0.0 || sh.y >= dh || sh.x < 0.0 || sh.x >= w {
                continue;
            }
            let sy_px = sh.y * 0.5;
            let mut hit = false;

            if sh.friendly {
                // Mystery UFO mothership reward burst!
                if self.ufo_active && (sh.x - self.ufo_x).abs() < 3.4 && sy_px <= ufo_y_max {
                    self.ufo_active = false;
                    self.ufo_cd = 70.0 + self.rng.f() * 40.0;
                    self.bursts.push(Burst {
                        x: self.ufo_x,
                        y: sy_px * 2.0,
                        age: 0.0,
                        kind: 3,
                        big: true,
                    });
                    hit = true;
                }
                if !hit {
                    for i in 0..self.aliens.len() {
                        if !self.aliens[i].alive {
                            continue;
                        }
                        let (ax, ay) = self.alien_pos(&self.aliens[i]);
                        if (sh.x - ax).abs() <= hit_rx && (sy_px - ay).abs() <= hit_ry {
                            let kind = self.aliens[i].kind;
                            let was_diving = self.aliens[i].dive > 0.0;
                            self.aliens[i].alive = false;
                            self.aliens[i].dive = 0.0;
                            self.bursts.push(Burst {
                                x: ax,
                                y: ay * 2.0,
                                age: 0.0,
                                kind,
                                big: was_diving || work > 0.80,
                            });
                            hit = true;
                            break;
                        }
                    }
                }
            } else {
                // EMP parabolic energy dome deflects enemy bolts in crackling cyan sparks!
                if emp_active {
                    let nx = (sh.x - w * 0.5) / emp_rx;
                    if nx.abs() < 0.98 {
                        let dome_y = (h - 0.6) - (1.0 - nx * nx).sqrt() * emp_ry;
                        if sy_px >= dome_y {
                            self.bursts.push(Burst {
                                x: sh.x,
                                y: dome_y * 2.0,
                                age: 0.12,
                                kind: 4,
                                big: false,
                            });
                            hit = true;
                        }
                    }
                }
                // Chip sculpted curved-arch destructible bunkers with white hit-flash!
                if !hit && self.bunker_n > 0 && sy_px >= b_y && sy_px < b_y + self.bh as f64 {
                    let r = (sy_px - b_y).floor() as usize;
                    for b in 0..self.bunker_n {
                        let bx0 = (b_start + b as f64 * b_step - self.bw as f64 * 0.5).round();
                        if sh.x >= bx0 && sh.x < bx0 + self.bw as f64 {
                            let c = (sh.x - bx0).floor() as usize;
                            let idx = b * self.bw * self.bh + r * self.bw + c;
                            if let Some(cell) = self.bunkers.get_mut(idx) {
                                if *cell > 0 {
                                    *cell -= 1;
                                    if let Some(fl) = self.bunker_flash.get_mut(idx) {
                                        *fl = 1.0;
                                    }
                                    hit = true;
                                    break;
                                }
                            }
                        }
                    }
                }
            }

            if !hit {
                next_shots.push(sh);
            }
        }
        self.shots = next_shots;

        // Flicker & lightly chip shields under Smoke tint
        if self.k_smoke > 0.5 && !self.bunkers.is_empty() && self.rng.f() < 0.08 {
            let idx = (self.rng.int() as usize) % self.bunkers.len();
            if self.bunkers[idx] > 1 {
                self.bunkers[idx] = 1;
            }
        }

        for br in &mut self.bursts {
            br.age += if br.big { 0.068 } else { 0.088 };
        }
        self.bursts.retain(|br| br.age < 1.0);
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
