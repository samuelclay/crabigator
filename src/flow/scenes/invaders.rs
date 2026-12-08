//! Invaders: a retro pixel-art arcade fleet marching above destructible bunker
//! shields with an autonomous dodging defender, bonus UFO, radial braille confetti
//! bursts, Galaga-style swooping dive loops at peak, companion wingmen, CRT neon
//! phosphor night mode, and vertical TATE cabinet layout when tall.

use std::f64::consts::{PI, TAU};

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, finished, resting, Crew};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, hash, hash1, mix, smoothstep};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, blend_px, companion_color, custom_def, ease_tint, hero_tint,
    lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("invaders", 145.0, |seed| Box::new(Invaders::new(seed)));

#[derive(Clone, Debug)]
struct Alien {
    col: usize,
    row: usize,
    kind: u8,
    alive: bool,
    /// > 0.0 while executing a Galaga-style swooping dive loop (0..1).
    dive: f64,
    dive_side: f64,
}

#[derive(Clone, Debug)]
struct Shot {
    x: f64,
    /// Braille dot Y (`0..dh`).
    y: f64,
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
    /// 0 = squid, 1 = crab, 2 = octopus, 3 = UFO, 4 = EMP deflection.
    kind: u8,
}

#[derive(Debug)]
struct Invaders {
    ps: PixelScene,
    seed: f64,
    rng: Rng,
    crew: Crew,
    /// Cached dimensions in quadrant pixels.
    gw: usize,
    gh: usize,
    tall: bool,
    cols_n: usize,
    rows_n: usize,
    aliens: Vec<Alien>,
    /// Bunker count, each `bw * bh` health (`0` destroyed, `1` chipped, `2` intact).
    bunkers: Vec<u8>,
    bunker_n: usize,
    bw: usize,
    bh: usize,
    march_x: f64,
    march_y: f64,
    march_dir: f64,
    march_acc: f64,
    anim_frame: u8,
    ship_x: f64,
    fire_cd: f64,
    enemy_cd: f64,
    ufo_active: bool,
    ufo_x: f64,
    ufo_dir: f64,
    ufo_cd: f64,
    star_t: f64,
    emp_phase: f64,
    k_smoke: f64,
    k_blue: f64,
    shots: Vec<Shot>,
    bursts: Vec<Burst>,
}

struct Pal {
    bg_top: u32,
    bg_bot: u32,
    scanline: u32,
    star: u32,
    star_dim: u32,
    hero: u32,
    hero_hi: u32,
    beam: u32,
    bunker_hi: u32,
    bunker_chip: u32,
    squid: u32,
    crab: u32,
    octo: u32,
    ufo: u32,
    bolt: u32,
    thruster: u32,
    emp: u32,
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
            bunker_n: 0,
            bw: 0,
            bh: 0,
            march_x: 0.0,
            march_y: 0.0,
            march_dir: 1.0,
            march_acc: 0.0,
            anim_frame: 0,
            ship_x: 15.0,
            fire_cd: 6.0,
            enemy_cd: 18.0,
            ufo_active: false,
            ufo_x: -6.0,
            ufo_dir: 1.0,
            ufo_cd: 45.0,
            star_t: seed * 1.5,
            emp_phase: 0.0,
            k_smoke: 0.0,
            k_blue: 0.0,
            shots: Vec::new(),
            bursts: Vec::new(),
        }
    }

    fn rebuild_wave(&mut self, reset_bunkers: bool) {
        let w = self.gw;
        let h = self.gh;
        if w == 0 || h == 0 {
            return;
        }
        let compact = h <= 10 || w <= 32;
        self.cols_n = if w >= 120 {
            11
        } else if w >= 64 {
            8
        } else if w >= 36 {
            6
        } else if w >= 24 {
            5
        } else {
            3
        };
        self.rows_n = if self.tall {
            5
        } else if h >= 20 {
            3
        } else if compact && h <= 6 {
            1
        } else {
            2
        };
        self.aliens.clear();
        for r in 0..self.rows_n {
            for c in 0..self.cols_n {
                self.aliens.push(Alien {
                    col: c,
                    row: r,
                    kind: (r % 3) as u8,
                    alive: true,
                    dive: 0.0,
                    dive_side: if (c + r) % 2 == 0 { 1.0 } else { -1.0 },
                });
            }
        }
        self.march_x = 0.0;
        self.march_y = 0.0;
        self.march_dir = 1.0;

        if reset_bunkers {
            self.bunker_n = if w >= 90 {
                5
            } else if w >= 36 {
                4
            } else if w >= 20 {
                3
            } else {
                2
            };
            self.bw = if compact { 3 } else { 5 };
            self.bh = if h <= 8 {
                1
            } else if compact {
                2
            } else {
                3
            };
            self.bunkers = vec![2; self.bunker_n * self.bw * self.bh];
            // Carve classic underside notch on taller bunkers
            if self.bh >= 2 && self.bw >= 3 {
                let mid = self.bw / 2;
                for b in 0..self.bunker_n {
                    let base = b * self.bw * self.bh;
                    self.bunkers[base + (self.bh - 1) * self.bw + mid] = 0;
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
            (h - 9.0).max(4.0)
        } else if h <= 8.0 {
            (h - 2.6).max(2.0)
        } else {
            (h - (self.bh as f64 + 2.8)).max(3.0)
        };
        let span = (w - 6.0).max(4.0);
        let step = span / self.bunker_n.max(1) as f64;
        let start = (w - span) * 0.5 + step * 0.5;
        (start, step, by)
    }

    fn alien_pos(&self, a: &Alien) -> (f64, f64) {
        let w = self.gw as f64;
        let h = self.gh as f64;
        let compact = h <= 10.0 || w <= 32.0;
        let spacing_x = if compact {
            ((w - 6.0) / self.cols_n.max(1) as f64).clamp(3.0, 6.0)
        } else {
            ((w - 12.0) / self.cols_n.max(1) as f64).clamp(5.0, 10.5)
        };
        let spacing_y = if self.tall {
            4.5
        } else if h >= 20.0 {
            3.2
        } else {
            1.7
        };
        let form_w = (self.cols_n.saturating_sub(1)) as f64 * spacing_x;
        let base_x = (w - form_w) * 0.5 + a.col as f64 * spacing_x + self.march_x;
        let top_pad = if self.tall {
            6.0
        } else if compact {
            1.0
        } else {
            2.6
        };
        let base_y = top_pad + a.row as f64 * spacing_y + self.march_y;

        if a.dive > 0.0 {
            // Smooth Galaga-style looping dive arc sweeping down toward defender!
            let t = a.dive;
            let drop = (t * PI).sin().powf(0.85) * (h - base_y - 3.0).max(2.0);
            let loop_x = (t * TAU).sin() * a.dive_side * (w * 0.24).clamp(4.0, 16.0);
            let loop_y = (t * TAU * 2.0).sin() * if self.tall { 3.5 } else { 1.2 };
            (
                (base_x + loop_x).clamp(2.0, (w - 3.0).max(2.0)),
                (base_y + drop + loop_y).clamp(1.0, (h - 2.0).max(1.0)),
            )
        } else {
            (base_x, base_y)
        }
    }

    fn palette(&self, d: &PixelDials) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let bg_hue = hue.map(|h| shift_hue(h, 36.0));
        let enemy_hue = hue.map(|h| shift_hue(h, -48.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;

        // Day = warm sunlit retro tabletop LCD cabinet tone; Night = pitch-black CRT glass!
        let bg_top = mix(
            wash_tint(0x2d3f39, bg_hue, 0.68, 0.10),
            wash_tint(0x04050c, bg_hue, 0.35, 0.04),
            n,
        );
        let bg_bot = mix(
            wash_tint(0x1f2d2b, bg_hue, 0.65, 0.09),
            wash_tint(0x090b18, bg_hue, 0.42, 0.05),
            n,
        );
        let scanline = mix(wash_tint(0x253531, bg_hue, 0.65, 0.08), 0x020308, n);

        // Hero defender ship, beams, and bunker shields wear the curated session hue
        let hero_base = hero_tint(0x3ef07a, hue, 0.21);
        let hero = mix(hero_base, mix(hero_base, 0xffffff, 0.14), n);
        let hero_hi = mix(hero_base, 0xffffff, lerp(0.40, 0.65, n));
        let beam = mix(hero_hi, 0xffffff, 0.35);
        let bunker_hi = mix(hero_tint(0x2bd668, hue, 0.19), hero_base, n * 0.5);
        let bunker_chip = mix(bunker_hi, bg_bot, 0.45);

        // Distinct classic retro enemy rows gently harmonized to the cabinet wash
        let squid = mix(
            wash_tint(0xf052b8, enemy_hue, 0.34, 0.16),
            wash_tint(0xff4ce2, enemy_hue, 0.32, 0.20),
            n,
        );
        let crab = mix(
            wash_tint(0x42d4eb, bg_hue, 0.32, 0.15),
            wash_tint(0x3af7ff, bg_hue, 0.30, 0.19),
            n,
        );
        let octo = mix(
            wash_tint(0xf5b638, enemy_hue, 0.28, 0.15),
            wash_tint(0xffd23f, enemy_hue, 0.26, 0.19),
            n,
        );

        let at = |c: u32, sa: f64, ba: f64| apply_tints(c, s, b, 0x56595c, sa, ba);
        Pal {
            bg_top: at(bg_top, 0.72, 0.80),
            bg_bot: at(bg_bot, 0.72, 0.82),
            scanline: at(scanline, 0.72, 0.82),
            star: at(mix(0xd8e8dc, 0xf2f6ff, n), 0.68, 0.50),
            star_dim: at(mix(0x6c8076, 0x5b698a, n), 0.72, 0.60),
            hero: at(hero, 0.52, 0.42),
            hero_hi: at(hero_hi, 0.50, 0.38),
            beam: at(beam, 0.52, 0.32),
            bunker_hi: at(bunker_hi, 0.64, 0.45),
            bunker_chip: at(bunker_chip, 0.72, 0.55),
            squid: at(squid, 0.62, 0.58),
            crab: at(crab, 0.62, 0.45),
            octo: at(octo, 0.62, 0.62),
            ufo: at(mix(0xe83b4a, 0xff2e52, n), 0.58, 0.62),
            bolt: at(mix(0xffc95c, 0xfff078, n), 0.60, 0.45),
            thruster: 0xffc84d,
            emp: 0x52f2ff,
            static_grey: 0x767a80,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_alien(
        &self,
        p: &mut Painter,
        pal: &Pal,
        x: f64,
        y: f64,
        kind: u8,
        frame: u8,
        compact: bool,
        night: f64,
        diving: bool,
    ) {
        let base = match kind {
            0 => pal.squid,
            1 => pal.crab,
            _ => pal.octo,
        };
        let hi = mix(base, 0xffffff, lerp(0.28, 0.50, night));
        if night > 0.35 && diving {
            soft_orb(p, x, y, 2.8, base, night * 0.32, true);
        }
        if compact {
            // Crisp 3x1 two-frame pixel-art alien sprite
            p.set(x, y, hi, true);
            p.set(x - 1.0, y, base, true);
            p.set(x + 1.0, y, base, true);
            if frame == 1 {
                p.dot(x - 1.0, y * 2.0 + 1.5, base);
                p.dot(x + 1.0, y * 2.0 + 1.5, base);
            }
            return;
        }
        // Classic 2-frame quadrant pixel invaders (squid, crab, octopus)
        let cx = x.round();
        let cy = y.round();
        match kind {
            0 => {
                // Squid: pointed crown + alternating tentacles
                p.set(cx, cy - 1.0, hi, true);
                p.set(cx - 1.0, cy, base, true);
                p.set(cx, cy, base, true);
                p.set(cx + 1.0, cy, base, true);
                if frame == 0 {
                    p.dot(cx - 1.0, (cy + 0.6) * 2.0, hi);
                    p.dot(cx + 1.0, (cy + 0.6) * 2.0, hi);
                } else {
                    p.dot(cx, (cy + 0.7) * 2.0, hi);
                    p.dot(cx - 1.6, cy * 2.0, base);
                    p.dot(cx + 1.6, cy * 2.0, base);
                }
            }
            1 => {
                // Crab: raised/lowered pincers + wide body
                let arm_y = if frame == 0 { cy - 1.0 } else { cy + 0.6 };
                p.set(cx - 1.0, cy, hi, true);
                p.set(cx, cy, base, true);
                p.set(cx + 1.0, cy, hi, true);
                p.set(cx - 1.0, cy - 1.0, base, true);
                p.set(cx + 1.0, cy - 1.0, base, true);
                p.set(cx - 2.0, arm_y.round(), base, true);
                p.set(cx + 2.0, arm_y.round(), base, true);
            }
            _ => {
                // Octopus: broad rounded dome + alternating legs
                p.rect(cx - 1.0, cy - 1.0, 3.0, 1.0, hi, true);
                p.rect(cx - 2.0, cy, 5.0, 1.0, base, true);
                if frame == 0 {
                    p.dot(cx - 2.0, (cy + 0.8) * 2.0, base);
                    p.dot(cx, (cy + 0.8) * 2.0, hi);
                    p.dot(cx + 2.0, (cy + 0.8) * 2.0, base);
                } else {
                    p.dot(cx - 1.0, (cy + 0.8) * 2.0, base);
                    p.dot(cx + 1.0, (cy + 0.8) * 2.0, base);
                }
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
        let compact = p.h <= 10 || p.w <= 32;

        // 1. Arcade cabinet screen gradient + faint CRT scanline depth in Night mode
        for y in 0..p.h {
            let k = y as f64 / p.h.max(1) as f64;
            let row_c = if d.night > 0.25 && y % 2 == 1 {
                mix(mix(pal.bg_top, pal.bg_bot, k), pal.scanline, d.night * 0.55)
            } else {
                mix(pal.bg_top, pal.bg_bot, k)
            };
            for x in 0..p.w {
                p.set(x as f64, y as f64, row_c, false);
            }
        }

        // 2. Twinkling retro starfield (braille dots; scrolls slowly in tall TATE mode when busy)
        let star_n = ((d.columns * d.rows) / 8).clamp(4, 48);
        let scroll = if self.tall && !self.ps.dials.at_rest() {
            d.t * (0.12 + work * 0.35)
        } else {
            0.0
        };
        for i in 0..star_n {
            let fi = i as f64;
            let sx = hash1(fi * 29.3 + self.seed) * p.dw as f64;
            let sy = (hash1(fi * 61.7 + self.seed) * p.dh as f64 + scroll).rem_euclid(p.dh as f64);
            let tw = 0.5 + 0.5 * (self.star_t * (0.45 + hash1(fi * 17.0) * 0.5) + fi * 2.1).sin();
            let col = if tw > 0.72 { pal.star } else { pal.star_dim };
            p.dot(sx, sy, mix(pal.bg_top, col, lerp(0.45, 0.92, d.night) * tw));
        }

        // 3. Crimson bonus UFO saucer cruising overhead during spikes
        if self.ufo_active {
            let ux = self.ufo_x;
            let uy = if self.tall { 2.0 } else { 0.8 };
            if d.night > 0.25 {
                soft_orb(p, ux, uy, 3.6, pal.ufo, d.night * 0.32, true);
            }
            p.rect((ux - 2.0).round(), uy.round(), 5.0, 1.0, pal.ufo, true);
            p.set(
                ux.round(),
                (uy - 0.8).max(0.0).round(),
                mix(pal.ufo, 0xffffff, 0.55),
                true,
            );
            let strobe = ((d.t as usize / 2) % 3) as f64 - 1.0;
            p.lamp((ux + strobe).round(), uy.round(), 0xfff2a6);
        }

        // 4. Alien formation (+ Galaga swooping dive trails!)
        for a in &self.aliens {
            if !a.alive {
                continue;
            }
            let (ax, ay) = self.alien_pos(a);
            self.draw_alien(
                p,
                &pal,
                ax,
                ay,
                a.kind,
                self.anim_frame,
                compact,
                d.night,
                a.dive > 0.0,
            );
        }

        // 5. Destructible pixel bunker shields
        if self.bunker_n > 0 && self.bw > 0 && self.bh > 0 {
            let (start, step, by) = self.bunker_layout();
            for b in 0..self.bunker_n {
                let bx0 = (start + b as f64 * step - self.bw as f64 * 0.5).round();
                let base = b * self.bw * self.bh;
                for r in 0..self.bh {
                    for c in 0..self.bw {
                        let hp = self
                            .bunkers
                            .get(base + r * self.bw + c)
                            .copied()
                            .unwrap_or(0);
                        if hp > 0 {
                            let col = if hp >= 2 {
                                pal.bunker_hi
                            } else {
                                pal.bunker_chip
                            };
                            p.set(bx0 + c as f64, by + r as f64, col, true);
                        }
                    }
                }
            }
        }

        // 6. EMP electric cyan protective shield dome on Blue tint
        if self.k_blue > 0.12 {
            let dome_y = (h - 0.8) * 2.0;
            let rx = (w * 0.48).max(4.0);
            let ry = if self.tall { 14.0 } else { (h * 0.55).max(3.5) };
            let pulse = 0.65 + 0.35 * self.emp_phase.sin();
            let steps = (rx * 2.2).ceil().max(12.0) as usize;
            for i in 0..=steps {
                let a = lerp(-PI * 0.96, -PI * 0.04, i as f64 / steps as f64);
                let ex = w * 0.5 + a.cos() * rx;
                let ey = dome_y + a.sin() * ry;
                if ey >= 0.0 {
                    p.dot(ex, ey, mix(pal.bg_bot, pal.emp, self.k_blue * pulse));
                    if i % 3 == 0 {
                        add_px(p, ex, ey * 0.5, pal.emp, self.k_blue * 0.22 * pulse);
                    }
                }
            }
        }

        // 7. Player laser beams & enemy zigzag braille bolts
        for sh in &self.shots {
            if sh.friendly {
                let col = sh.color_override.unwrap_or(pal.beam);
                p.dot(sh.x, sh.y, col);
                p.dot(sh.x, (sh.y + 1.0).min(p.dh.saturating_sub(1) as f64), col);
                if d.night > 0.35 {
                    add_px(p, sh.x, sh.y * 0.5, col, d.night * 0.22);
                }
            } else {
                let zig = if (sh.y as i32) % 2 == 0 { -0.5 } else { 0.5 };
                p.dot(sh.x + zig, sh.y, pal.bolt);
                p.dot(sh.x - zig, (sh.y - 1.0).max(0.0), pal.bolt);
            }
        }

        // 8. Radial braille confetti explosion bursts
        for br in &self.bursts {
            let r = 0.6 + br.age * 3.8;
            let fade = 1.0 - br.age;
            if br.age < 0.35 && d.night > 0.2 {
                soft_orb(
                    p,
                    br.x,
                    br.y * 0.5,
                    2.2,
                    0xffffff,
                    fade * d.night * 0.45,
                    true,
                );
            }
            let base_c = match br.kind {
                0 => pal.squid,
                1 => pal.crab,
                2 => pal.octo,
                3 => pal.ufo,
                _ => pal.emp,
            };
            let c = if br.age < 0.25 {
                0xffffff
            } else {
                mix(pal.bg_bot, base_c, fade)
            };
            for k in 0..6 {
                let a = (k as f64 / 6.0) * TAU + br.x;
                p.dot(br.x + a.cos() * r, br.y + a.sin() * r, c);
            }
        }

        // 9. Companion Galaga wingman fighters (`Crew`) flanking the hero defender
        let ship_y = (h - 1.0).max(0.0);
        for m in &self.crew.mates {
            let wc = companion_color(m.slot, m.seed);
            let rest = resting(Some(m)) || self.ps.dials.at_rest();
            let offset = match m.slot % 4 {
                0 => -4.5,
                1 => 4.5,
                2 => -8.0,
                _ => 8.0,
            };
            let target_x = (self.ship_x + offset).clamp(1.0, (w - 2.0).max(1.0));
            let bob_y = if finished(Some(m)) {
                -(1.0 - m.here) * (h * 0.65)
            } else if rest {
                0.0
            } else {
                (d.t * 0.14 + m.seed * TAU).sin() * 0.4 * m.busy
            };
            let entry_x = if offset < 0.0 { 0.0 } else { w - 1.0 };
            let wx = lerp(entry_x, target_x, m.here);
            let wy = (ship_y + bob_y).clamp(0.0, ship_y);

            p.set(wx, wy, wc, true);
            if !compact {
                p.set(wx - 0.8, wy, mix(wc, 0x10141c, 0.3), true);
                p.set(wx + 0.8, wy, mix(wc, 0x10141c, 0.3), true);
            }
            p.dot(wx, (wy * 2.0 - 0.8).max(0.0), mix(wc, 0xffffff, 0.45));

            if m.waiting && beckon(m, d.t) {
                // Amber distress beacon pixel
                p.lamp(wx, (wy - 1.0).max(0.0), 0xffd24d);
            }
            if failed(Some(m)) {
                p.dot(
                    wx + (d.t * 0.4).sin() * 1.5,
                    (wy * 2.0 - 1.5).max(0.0),
                    pal.static_grey,
                );
            }
        }

        // 10. Hero Defender Ship (crisp classic pixel cannon silhouette + glowing thruster lamp)
        let sx = self.ship_x.round();
        if d.night > 0.3 {
            soft_orb(p, sx, ship_y, 3.2, pal.hero, d.night * 0.26, true);
        }
        p.set(sx - 1.0, ship_y, pal.hero, true);
        p.set(sx, ship_y, pal.hero_hi, true);
        p.set(sx + 1.0, ship_y, pal.hero, true);
        if !compact {
            p.set(sx - 2.0, ship_y, pal.hero, true);
            p.set(sx + 2.0, ship_y, pal.hero, true);
        }
        if ship_y >= 1.0 {
            p.set(sx, ship_y - 1.0, pal.hero_hi, true);
        }
        // Warm exempt thruster dot (holds bright under sepia waiting pause!)
        p.lamp(
            sx,
            ship_y,
            if self.ps.dials.waiting {
                pal.thruster
            } else {
                pal.hero_hi
            },
        );

        // 11. Chipped grey static clouds under Smoke tint
        if self.k_smoke > 0.06 {
            let static_n = ((p.w * p.h) as f64 * 0.08 * self.k_smoke).clamp(6.0, 90.0) as usize;
            let frame_salt = (d.t * 0.5).floor();
            for i in 0..static_n {
                let fi = i as f64;
                let nx = hash(fi, frame_salt, self.seed + 3.0) * w;
                let ny = hash(fi, frame_salt, self.seed + 9.0) * h;
                blend_px(p, nx, ny, pal.static_grey, self.k_smoke * 0.55, false);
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
            self.shots.clear();
            self.bursts.clear();
            self.ufo_active = false;
            self.rebuild_wave(true);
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
            self.rebuild_wave(true);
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

        self.star_t += if rest { 0.04 } else { 0.09 + work * 0.10 };
        self.emp_phase += 0.16;

        if self.ps.dials.waiting {
            // Freeze mid-battle in warm sepia hush with steady defender thruster lamp
            return;
        }
        if rest {
            // Calm idle patrol: center defender, intact bunkers, frozen clean ranks, zero shots
            self.ship_x = approach(self.ship_x, w * 0.5, 0.12);
            self.march_x = approach(self.march_x, 0.0, 0.12);
            self.march_y = approach(self.march_y, 0.0, 0.12);
            self.shots.clear();
            self.bursts.clear();
            self.ufo_active = false;
            if self.aliens.iter().any(|a| !a.alive || a.dive > 0.0) {
                self.rebuild_wave(true);
            }
            return;
        }

        // Respawn fresh wave & smoothly rebuild chipped bunkers when cleared
        if !self.aliens.iter().any(|a| a.alive) {
            self.rebuild_wave(true);
        }

        // Classic stepped 2-frame formation march
        let step_rate = 0.045 + work * 0.17;
        self.march_acc += step_rate;
        if self.march_acc >= 1.0 {
            self.march_acc -= 1.0;
            self.anim_frame ^= 1;
            let max_shift = (w * 0.14).clamp(1.5, 10.0);
            let stride = if w <= 32.0 { 0.7 } else { 1.1 };
            self.march_x += self.march_dir * stride;
            if self.march_x.abs() >= max_shift {
                self.march_x = self.march_x.clamp(-max_shift, max_shift);
                self.march_dir = -self.march_dir;
                let max_drop = if self.tall {
                    h * 0.24
                } else if h <= 10.0 {
                    0.6
                } else {
                    h * 0.18
                };
                self.march_y = (self.march_y + 0.45).min(max_drop);
            }
        }

        // Galaga-style swooping dive loops at high intensity (levels 7..10)
        let dive_cap = if work > 0.88 {
            3
        } else if work > 0.68 {
            2
        } else if work > 0.52 {
            1
        } else {
            0
        };
        let active_dives = self
            .aliens
            .iter()
            .filter(|a| a.alive && a.dive > 0.0)
            .count();
        if active_dives < dive_cap && self.rng.f() < smoothstep(0.50, 1.0, work) * 0.14 {
            let candidates: Vec<usize> = self
                .aliens
                .iter()
                .enumerate()
                .filter(|(_, a)| a.alive && a.dive == 0.0)
                .map(|(i, _)| i)
                .collect();
            if !candidates.is_empty() {
                let pick = candidates
                    [(self.rng.f() * candidates.len() as f64) as usize % candidates.len()];
                self.aliens[pick].dive = 0.001;
                self.aliens[pick].dive_side = if self.rng.f() < 0.5 { -1.0 } else { 1.0 };
            }
        }
        let dive_speed = 0.016 + work * 0.018;
        for a in &mut self.aliens {
            if a.alive && a.dive > 0.0 {
                a.dive += dive_speed;
                if a.dive >= 1.0 {
                    a.dive = 0.0;
                }
            }
        }

        // Bonus crimson UFO saucer overhead during mid/high work spikes
        if self.ufo_active {
            self.ufo_x += self.ufo_dir * (0.38 + work * 0.42);
            if self.ufo_x < -4.0 || self.ufo_x > w + 4.0 {
                self.ufo_active = false;
                self.ufo_cd = 65.0 + self.rng.f() * 55.0;
            }
        } else if work > 0.30 {
            self.ufo_cd -= 0.7 + work * 0.9;
            if self.ufo_cd <= 0.0 {
                self.ufo_active = true;
                self.ufo_dir = if self.rng.f() < 0.5 { 1.0 } else { -1.0 };
                self.ufo_x = if self.ufo_dir > 0.0 { -2.0 } else { w + 2.0 };
            }
        }

        // Smart autonomous defender steering: dodge close enemy bolts, else line up a live alien
        let mut goal_x = w * 0.5;
        let threat = self
            .shots
            .iter()
            .filter(|s| !s.friendly && s.y > dh * 0.55 && (s.x - self.ship_x).abs() < 4.5)
            .max_by(|a, b| a.y.total_cmp(&b.y));
        if let Some(t) = threat {
            goal_x = if t.x >= self.ship_x {
                (t.x - 6.0).max(2.0)
            } else {
                (t.x + 6.0).min((w - 3.0).max(2.0))
            };
        } else if let Some(target) = self
            .aliens
            .iter()
            .filter(|a| a.alive)
            .map(|a| self.alien_pos(a))
            .min_by(|a, b| {
                (a.0 - self.ship_x)
                    .abs()
                    .total_cmp(&(b.0 - self.ship_x).abs())
            })
        {
            goal_x = target.0 + (d.t * 0.09).sin() * 1.4;
        }
        let ship_speed = 0.09 + work * 0.14;
        self.ship_x = approach(
            self.ship_x,
            goal_x.clamp(2.0, (w - 3.0).max(2.0)),
            ship_speed,
        );

        // Player cannon firing (rapid twin beams at peak 9..10!)
        self.fire_cd -= 0.8 + work * 1.9;
        if self.fire_cd <= 0.0 && self.shots.len() < 34 {
            let sy = (h - 1.5).max(0.5) * 2.0;
            if work > 0.82 {
                self.shots.push(Shot {
                    x: self.ship_x - 1.2,
                    y: sy,
                    vy: -1.45,
                    friendly: true,
                    color_override: None,
                });
                self.shots.push(Shot {
                    x: self.ship_x + 1.2,
                    y: sy,
                    vy: -1.45,
                    friendly: true,
                    color_override: None,
                });
                self.fire_cd = 6.5;
            } else {
                self.shots.push(Shot {
                    x: self.ship_x,
                    y: sy,
                    vy: -(0.95 + work * 0.45),
                    friendly: true,
                    color_override: None,
                });
                self.fire_cd = lerp(22.0, 9.0, work);
            }
        }

        // Active companion wingmen fire independent colored braille shots
        for m in &self.crew.mates {
            if !resting(Some(m))
                && m.here > 0.7
                && self.shots.len() < 38
                && self.rng.f() < 0.045 * m.busy
            {
                let offset = match m.slot % 4 {
                    0 => -4.5,
                    1 => 4.5,
                    2 => -8.0,
                    _ => 8.0,
                };
                let wx = (self.ship_x + offset).clamp(1.0, (w - 2.0).max(1.0));
                self.shots.push(Shot {
                    x: wx,
                    y: (h - 1.5).max(0.5) * 2.0,
                    vy: -1.15,
                    friendly: true,
                    color_override: Some(companion_color(m.slot, m.seed)),
                });
            }
        }

        // Enemy zigzag bolts
        self.enemy_cd -= 0.5 + work * 1.4;
        if self.enemy_cd <= 0.0 && self.shots.len() < 36 {
            let live: Vec<usize> = self
                .aliens
                .iter()
                .enumerate()
                .filter(|(_, a)| a.alive)
                .map(|(i, _)| i)
                .collect();
            if !live.is_empty() {
                let idx = live[(self.rng.f() * live.len() as f64) as usize % live.len()];
                let (ax, ay) = self.alien_pos(&self.aliens[idx]);
                self.shots.push(Shot {
                    x: ax,
                    y: (ay + 0.8) * 2.0,
                    vy: 0.48 + work * 0.42,
                    friendly: false,
                    color_override: None,
                });
            }
            self.enemy_cd = lerp(34.0, 11.0, work);
        }

        // Advance shots & resolve hits against aliens, UFO, and destructible bunkers
        let (b_start, b_step, b_y) = self.bunker_layout();
        let prev_shots = std::mem::take(&mut self.shots);
        let mut next_shots = Vec::with_capacity(prev_shots.len());
        let emp_active = self.k_blue > 0.4;
        for mut sh in prev_shots {
            sh.y += sh.vy;
            if sh.y < 0.0 || sh.y >= dh {
                continue;
            }
            let sy_px = sh.y * 0.5;
            let mut hit = false;

            if sh.friendly {
                // UFO bonus check
                if self.ufo_active
                    && (sh.x - self.ufo_x).abs() < 2.6
                    && sy_px < if self.tall { 3.2 } else { 1.8 }
                {
                    self.ufo_active = false;
                    self.ufo_cd = 75.0;
                    self.bursts.push(Burst {
                        x: sh.x,
                        y: sh.y,
                        age: 0.0,
                        kind: 3,
                    });
                    hit = true;
                }
                if !hit {
                    let hit_r = if h <= 10.0 { 1.4 } else { 1.8 };
                    for i in 0..self.aliens.len() {
                        if !self.aliens[i].alive {
                            continue;
                        }
                        let (ax, ay) = self.alien_pos(&self.aliens[i]);
                        if (sh.x - ax).abs() <= hit_r && (sy_px - ay).abs() <= 1.2 {
                            let kind = self.aliens[i].kind;
                            self.aliens[i].alive = false;
                            self.aliens[i].dive = 0.0;
                            self.bursts.push(Burst {
                                x: ax,
                                y: ay * 2.0,
                                age: 0.0,
                                kind,
                            });
                            hit = true;
                            break;
                        }
                    }
                }
            } else {
                // EMP shield dome deflects enemy bolts
                if emp_active && sy_px >= h - 3.0 {
                    self.bursts.push(Burst {
                        x: sh.x,
                        y: sh.y,
                        age: 0.15,
                        kind: 4,
                    });
                    hit = true;
                }
                // Chip destructible bunkers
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

        // Crumble shields slightly under Smoke tint
        if self.k_smoke > 0.5 && !self.bunkers.is_empty() && self.rng.f() < 0.08 {
            let idx = (self.rng.f() * self.bunkers.len() as f64) as usize % self.bunkers.len();
            if self.bunkers[idx] > 1 {
                self.bunkers[idx] = 1;
            }
        }

        for br in &mut self.bursts {
            br.age += 0.085;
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
