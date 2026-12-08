//! Tidepool: rocky Pacific basalt shelf pool at the ocean's edge. Calm glassy
//! low tide with closed anemone buds at rest; rolling whitewater surf surges,
//! blooming waving anemones, scuttling hermit crab, and darting sculpins while
//! working; electric bioluminescent dinoflagellate tide after dark!

use std::f64::consts::TAU;

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, finished, resting, Crew};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, clamp01, hash, mix, smoothstep};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, apply_tints, blend_px, companion_color, custom_def, dot_line, draw_night_sky,
    ease_tint, hero_tint, lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("tidepool", 198.0, |seed| Box::new(Tidepool::new(seed)));

#[derive(Clone, Debug)]
struct Sculpin {
    x: f64, // normalized 0..1 inside pool width
    y: f64, // normalized 0..1 inside pool depth
    vx: f64,
    pause: f64,
    tier: usize, // terrace index in tall mode
}

#[derive(Clone, Debug)]
struct Spray {
    x: f64, // braille dot coords
    y: f64,
    vx: f64,
    vy: f64,
    life: f64,
    max_life: f64,
}

#[derive(Clone, Debug)]
struct BioSpark {
    x: f64, // braille dot coords
    y: f64,
    vx: f64,
    vy: f64,
    life: f64,
    max_life: f64,
    alt: bool,
}

#[derive(Debug)]
struct Tidepool {
    ps: PixelScene,
    seed: f64,
    rng: Rng,
    crew: Crew,
    wave_phase: f64,
    pool_level: f64,
    surge_energy: f64,
    bloom: f64,
    crab_u: f64,
    crab_dir: f64,
    foam_t: f64,
    sculpins: Vec<Sculpin>,
    spray: Vec<Spray>,
    bios: Vec<BioSpark>,
    k_smoke: f64,
    k_blue: f64,
    w: usize,
    h: usize,
}

struct Pal {
    sky_top: u32,
    sky_bot: u32,
    ocean_top: u32,
    ocean_bot: u32,
    pool_top: u32,
    pool_bot: u32,
    rock_hi: u32,
    rock_lo: u32,
    moss: u32,
    sand: u32,
    foam: u32,
    anemone: u32,
    anemone_tip: u32,
    starfish: u32,
    crab_shell: u32,
    crab_claw: u32,
    sculpin: u32,
    bio_a: u32,
    bio_b: u32,
    kelp: u32,
}

impl Tidepool {
    fn new(seed: f64) -> Self {
        let mut s = Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 67.0 + 23.0),
            crew: Crew::new(4, 24.0, 32.0),
            wave_phase: seed * 1.7,
            pool_level: 0.0,
            surge_energy: 0.0,
            bloom: 0.0,
            crab_u: 0.56,
            crab_dir: 1.0,
            foam_t: 0.0,
            sculpins: Vec::new(),
            spray: Vec::new(),
            bios: Vec::new(),
            k_smoke: 0.0,
            k_blue: 0.0,
            w: 0,
            h: 0,
        };
        s.seed_sculpins();
        s
    }

    fn seed_sculpins(&mut self) {
        self.sculpins.clear();
        for i in 0..3 {
            self.sculpins.push(Sculpin {
                x: 0.25 + i as f64 * 0.24,
                y: 0.45 + (i % 2) as f64 * 0.25,
                vx: 0.0,
                pause: 12.0 + self.rng.f() * 25.0,
                tier: i,
            });
        }
    }

    fn reset_size(&mut self, w: usize, h: usize) {
        self.w = w;
        self.h = h;
        self.spray.clear();
        self.bios.clear();
    }

    fn palette(&self, d: &PixelDials) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let sky_hue = hue.map(|h| shift_hue(h, -22.0));
        let water_hue = hue.map(|h| shift_hue(h, 24.0));
        let bio_hue = hue.map(|h| shift_hue(h, 46.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;

        let sky_top = mix(
            wash_tint(0x62a0c8, sky_hue, 0.62, 0.09),
            wash_tint(0x040712, sky_hue, 0.54, 0.06),
            n,
        );
        let sky_bot = mix(
            wash_tint(0xc4e2ef, sky_hue, 0.56, 0.08),
            wash_tint(0x0f1a32, sky_hue, 0.56, 0.07),
            n,
        );
        let ocean_top = mix(
            wash_tint(0x288ca6, water_hue, 0.64, 0.11),
            wash_tint(0x07182a, water_hue, 0.52, 0.06),
            n,
        );
        let ocean_bot = mix(wash_tint(0x0e4256, water_hue, 0.60, 0.09), 0x030912, n);
        let pool_top = mix(
            wash_tint(0x3ec2bc, water_hue, 0.66, 0.13),
            wash_tint(0x061624, water_hue, 0.48, 0.05),
            n,
        );
        let pool_bot = mix(wash_tint(0x135966, water_hue, 0.62, 0.10), 0x02070e, n);

        let rock_hi = mix(0x414850, 0x161c24, n * 0.78);
        let rock_lo = mix(0x22272d, 0x0a0d12, n * 0.82);
        let moss = mix(0x416845, 0x12261a, n * 0.78);
        let sand = mix(0x6e7266, 0x141b22, n * 0.80);
        let foam = mix(0xeef8fc, 0x4b7496, n * 0.68);

        let anemone = hero_tint(mix(0xe65282, 0xb83878, n * 0.25), hue, 0.21);
        let anemone_tip = hero_tint(mix(0xffa4c4, 0x52fff4, n * 0.55), bio_hue, 0.20);
        let starfish = hero_tint(mix(0xf46d2c, 0xc85224, n * 0.35), hue, 0.21);
        let crab_shell = mix(0xb57d4a, 0x453120, n * 0.62);
        let crab_claw = hero_tint(0xe65838, bio_hue, 0.18);
        let sculpin = mix(0x889c8a, 0x3a6470, n * 0.55);

        // Electric dinoflagellate bioluminescence at night!
        let bio_a = hero_tint(0x2cf4ff, hue, 0.21);
        let bio_b = hero_tint(0x4affbe, bio_hue, 0.20);
        let kelp = mix(0x3d6d42, 0x6b5f4a, s * 0.85);

        Pal {
            sky_top: apply_tints(sky_top, s, b, 0x6f7375, 0.78, 0.68),
            sky_bot: apply_tints(sky_bot, s, b, 0x8e9192, 0.78, 0.68),
            ocean_top: apply_tints(ocean_top, s, b, 0x585b55, 0.75, 0.72),
            ocean_bot: apply_tints(ocean_bot, s, b, 0x363934, 0.75, 0.76),
            pool_top: apply_tints(pool_top, s, b, 0x696454, 0.80, 0.76),
            pool_bot: apply_tints(pool_bot, s, b, 0x3e3b32, 0.80, 0.78),
            rock_hi: apply_tints(rock_hi, s, b, 0x454644, 0.55, 0.58),
            rock_lo: apply_tints(rock_lo, s, b, 0x262726, 0.55, 0.60),
            moss: apply_tints(moss, s, b, 0x4d4b3f, 0.72, 0.65),
            sand: apply_tints(sand, s, b, 0x635c4e, 0.70, 0.65),
            foam: apply_tints(foam, s, b, 0xaba89e, 0.68, 0.35),
            anemone: apply_tints(anemone, s, b, 0x726e68, 0.68, 0.74),
            anemone_tip: apply_tints(anemone_tip, s, b, 0x9c9890, 0.64, 0.65),
            starfish: apply_tints(starfish, s, b, 0x7a7064, 0.68, 0.74),
            crab_shell: apply_tints(crab_shell, s, b, 0x5d574f, 0.65, 0.62),
            crab_claw: apply_tints(crab_claw, s, b, 0x706962, 0.65, 0.70),
            sculpin: apply_tints(sculpin, s, b, 0x5b5e58, 0.65, 0.65),
            bio_a: apply_tints(bio_a, s, b, 0x8fa6a8, 0.70, 0.52),
            bio_b: apply_tints(bio_b, s, b, 0x8fa8a0, 0.70, 0.52),
            kelp: apply_tints(kelp, s, b, 0x585040, 0.55, 0.68),
        }
    }

    fn draw_anemone(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        cx: f64,
        base_y: f64,
        phase_off: f64,
        is_lamp: bool,
    ) {
        let open = self.bloom;
        // Closed compact bud at idle; glowing base stalk when open
        p.set(cx, base_y, pal.anemone, true);
        if p.w >= 24 {
            p.set(cx + 0.6, base_y, mix(pal.anemone, pal.rock_lo, 0.25), true);
        }
        if open < 0.08 {
            // Subtle closed bud crown; gentle exempt lamp tip at night/idle
            let tip = mix(
                pal.anemone,
                pal.anemone_tip,
                0.35 + 0.25 * (d.t * 0.07 + phase_off).sin(),
            );
            if is_lamp {
                p.lamp(
                    cx,
                    base_y,
                    if d.night > 0.25 {
                        mix(pal.anemone_tip, pal.bio_a, 0.45)
                    } else {
                        tip
                    },
                );
            } else {
                p.set(cx, base_y, tip, true);
            }
            return;
        }

        // Blooming waving tentacles on the square braille grid!
        let n_tent = if p.h >= 12 { 5 } else { 3 };
        let len = lerp(1.2, if p.h >= 14 { 3.6 } else { 2.2 }, open);
        let sway = (d.t * (0.12 + self.surge_energy * 0.14) + phase_off).sin()
            * (0.4 + self.surge_energy * 0.7);
        if d.night > 0.22 {
            soft_orb(
                p,
                cx,
                base_y - 0.8,
                2.2 + open * 1.6,
                pal.bio_a,
                d.night * (0.18 + open * 0.28) * (1.0 - self.k_smoke * 0.6),
                true,
            );
        }
        let dy0 = base_y * 2.0 + 0.5;
        for i in 0..n_tent {
            let f = if n_tent == 1 {
                0.0
            } else {
                (i as f64 / (n_tent - 1) as f64) * 2.0 - 1.0
            };
            let ang = -std::f64::consts::FRAC_PI_2 + f * lerp(0.22, 1.05, open) + sway * 0.32;
            let tx = cx + ang.cos() * len * 1.1;
            let ty = dy0 + ang.sin() * len;
            let tcol = if d.night > 0.35 {
                mix(pal.anemone_tip, pal.bio_a, d.night * 0.72)
            } else {
                pal.anemone_tip
            };
            dot_line(p, cx, dy0, tx, ty, pal.anemone);
            p.dot(tx, ty, tcol);
        }
        if is_lamp {
            let glow = if d.night > 0.25 {
                pal.bio_a
            } else {
                pal.anemone_tip
            };
            p.lamp(cx, base_y, glow);
        }
    }

    fn draw_starfish(&self, p: &mut Painter, pal: &Pal, cx: f64, cy: f64, big: bool) {
        p.set(cx, cy, pal.starfish, true);
        let hi = mix(pal.starfish, 0xfff0d4, 0.25);
        if big {
            p.set(cx - 1.0, cy, pal.starfish, true);
            p.set(cx + 1.0, cy, pal.starfish, true);
            p.set(cx, cy - 1.0, hi, true);
            p.set(cx - 1.0, cy + 1.0, pal.starfish, true);
            p.set(cx + 1.0, cy + 1.0, pal.starfish, true);
        } else {
            p.set(cx - 1.0, cy, pal.starfish, true);
            p.set(cx + 1.0, cy, hi, true);
        }
    }

    fn draw_hermit_crab(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        cx: f64,
        cy: f64,
        active: bool,
    ) {
        // Spiral shell + peeking bright claw pixel
        p.set(cx, cy, pal.crab_shell, true);
        if active {
            let claw_x = cx + self.crab_dir;
            let bob = if ((d.t * 0.3) as usize) % 2 == 0 {
                0.0
            } else {
                -0.5
            };
            p.set(claw_x, cy, pal.crab_claw, true);
            p.dot(claw_x, (cy + bob) * 2.0 + 1.0, pal.crab_claw);
        } else {
            // Tucked neatly inside shell at rest
            p.set(cx + 0.5, cy, mix(pal.crab_shell, pal.crab_claw, 0.35), true);
        }
    }

    fn draw_companions_on_shelves(&self, p: &mut Painter, d: &PixelDials, anchors: &[(f64, f64)]) {
        if anchors.is_empty() {
            return;
        }
        for m in &self.crew.mates {
            if m.here <= 0.06 {
                continue;
            }
            let (ax, ay) = anchors[m.slot % anchors.len()];
            let mc = companion_color(m.slot, m.seed);
            let emerge = if finished(Some(m)) {
                m.here * m.here
            } else {
                m.here
            };
            let scuttle = if !resting(Some(m)) && !m.waiting && !m.leaving {
                (d.t * 0.14 + m.seed * 12.0).sin() * 1.1
            } else {
                0.0
            };
            let mx = (ax + scuttle).clamp(0.0, (p.w.saturating_sub(1)) as f64);
            let my = (ay + (1.0 - emerge) * 1.0).clamp(0.0, (p.h.saturating_sub(1)) as f64);
            if failed(Some(m)) {
                p.set(mx, my, 0x5c6268, true);
                p.dot(mx, (my - 1.0).max(0.0) * 2.0, 0x7b8288);
            } else if m.waiting {
                p.set(mx, my, mc, true);
                if beckon(m, d.t) {
                    // Lift a tiny bright claw pixel to beckon!
                    p.lamp(mx, (my - 1.0).max(0.0), 0xffe67a);
                }
            } else if resting(Some(m)) {
                p.set(mx, my, mix(mc, 0x20262c, 0.45), true);
            } else {
                p.set(mx, my, mc, true);
                if finished(Some(m)) {
                    p.dot(mx, (my - 0.8).max(0.0) * 2.0, 0xeef8fc);
                } else if m.slot % 2 == 0 {
                    // Tiny crab claw dot
                    p.dot(mx + 1.0, my * 2.0, mix(mc, 0xffffff, 0.3));
                }
            }
        }
    }

    fn draw_particles(&self, p: &mut Painter, d: &PixelDials, pal: &Pal) {
        // Flying whitewater sea spray droplets
        for sp in &self.spray {
            let k = clamp01(sp.life / sp.max_life.max(0.01));
            let col = if d.night > 0.45 && k > 0.4 {
                mix(pal.foam, pal.bio_a, d.night * 0.72)
            } else {
                pal.foam
            };
            p.dot(sp.x, sp.y, col);
        }

        // Electric bioluminescent dinoflagellate sparkles at night!
        if d.night > 0.12 {
            let vis = smoothstep(0.12, 0.65, d.night) * (1.0 - self.k_smoke * 0.62);
            for b in &self.bios {
                let k = clamp01(b.life / b.max_life.max(0.01));
                let col = if b.alt { pal.bio_b } else { pal.bio_a };
                if k > 0.48 {
                    let bright = mix(col, 0xe8ffff, (k - 0.48) * 0.8);
                    p.dot(b.x, b.y, mix(pal.pool_bot, bright, vis));
                } else {
                    p.dot(b.x, b.y, mix(pal.pool_bot, col, vis * (k / 0.48)));
                }
            }
        }
    }

    fn render_band(&self, p: &mut Painter, d: &PixelDials, pal: &Pal, work: f64) {
        let w = p.w as f64;
        let h = p.h as f64;
        let horizon_y = (h * 0.44).round().clamp(2.0, (h - 3.0).max(2.0));
        let horizon_u = horizon_y as usize;

        // 1. Coastal sky gradient (fills down past basin lip so low-tide air never shows CLEAR)
        for y in 0..p.h {
            let fy = clamp01(y as f64 / (horizon_y + 2.0).max(1.0));
            let col = mix(pal.sky_top, pal.sky_bot, fy);
            p.rect(0.0, y as f64, w, 1.0, col, false);
        }
        if d.night > 0.08 {
            draw_night_sky(
                p,
                d.columns,
                d.rows,
                d.tall,
                horizon_u,
                d.night,
                d.t,
                self.seed,
                true,
                self.k_smoke * 0.8,
            );
        } else if horizon_u >= 3 && self.k_smoke < 0.7 {
            let cx = ((w * 0.28 + d.t * 0.03 * (0.2 + work)) % (w + 8.0)) - 4.0;
            soft_orb(
                p,
                cx,
                horizon_y * 0.38,
                (w * 0.16).clamp(3.0, 10.0),
                0xf4f9fc,
                0.24 * (1.0 - d.night),
                false,
            );
        }

        // 2. Geometry for rocky basalt shelf cutaway facing incoming right-hand surf
        let lip_x = (w * 0.75).round().clamp(4.0, (w - 2.0).max(4.0));
        let lip_y = (horizon_y + (h - horizon_y) * 0.14)
            .round()
            .min((h - 2.0).max(1.0));
        let left_wall_x = (w * 0.12).round().max(1.0);
        let floor_y = (h - if p.h >= 14 { 2.0 } else { 1.0 })
            .max(lip_y + 1.0)
            .min(h - 1.0);

        // Pool waterline rises during surges & under submerged Blue king-tide!
        let low_water_y = lerp(lip_y, floor_y, 0.46);
        let high_water_y = (lip_y - 0.8 - self.k_blue * 1.4).max(horizon_y - 1.0);
        let water_y = lerp(
            low_water_y,
            high_water_y,
            clamp01(self.pool_level + self.k_blue * 0.65),
        );

        // 3. Incoming open ocean on the right side
        for x in (lip_x as usize)..p.w {
            let xf = x as f64;
            let dist_lip = xf - lip_x;
            let swell = (self.wave_phase - dist_lip * 0.24).sin();
            let king = work * (0.45 + 0.55 * smoothstep(0.65, 1.0, work));
            let wave_h = (0.35 + king * (h * 0.34).max(1.6)) * (0.5 + 0.5 * swell);
            let crest_y = (lip_y + 0.6 - wave_h - self.k_blue * 1.2).max(0.0);
            for y in (crest_y.floor() as usize)..p.h {
                let fy = clamp01((y as f64 - crest_y) / (h - crest_y).max(1.0));
                let mut col = mix(pal.ocean_top, pal.ocean_bot, fy);
                if y as f64 <= crest_y + 0.8 && (work > 0.1 || self.surge_energy > 0.08) {
                    let f_amt = clamp01(0.35 + self.surge_energy * 0.65);
                    col = mix(col, pal.foam, f_amt);
                }
                p.set(xf, y as f64, col, false);
            }
            if d.night > 0.25 && self.surge_energy > 0.15 {
                blend_px(
                    p,
                    xf,
                    crest_y,
                    pal.bio_a,
                    d.night * self.surge_energy * 0.58,
                    false,
                );
            }
        }

        // 4. Pool water inside the basalt basin
        let x_start = (left_wall_x as usize).min(p.w);
        let x_end = (lip_x as usize + 1).min(p.w);
        let pool_w = (lip_x - left_wall_x).max(1.0);
        for x in x_start..x_end {
            let xf = x as f64;
            let u = (xf - left_wall_x) / pool_w;
            let ripple = (u * 8.0 + self.foam_t * 0.35).sin() * (0.08 + self.surge_energy * 0.55);
            let sy = (water_y + ripple).clamp(0.0, floor_y);
            for y in (sy.floor() as usize)..(floor_y.ceil() as usize).min(p.h) {
                let fy = clamp01((y as f64 - sy) / (floor_y - sy).max(1.0));
                let mut col = mix(pal.pool_top, pal.pool_bot, fy.powf(0.85));
                // Subtle aerated emerald/foam turbulence during active surge
                if self.surge_energy > 0.12 && y as f64 <= sy + 1.5 {
                    let turb = 0.5 + 0.5 * (xf * 0.6 - self.foam_t * 0.7 + y as f64).sin();
                    let right_bias = smoothstep(0.1, 1.0, u);
                    col = mix(
                        col,
                        pal.foam,
                        self.surge_energy * turb * (0.28 + 0.5 * right_bias),
                    );
                }
                // Murky drifting kelp strands under Smoke tint
                if self.k_smoke > 0.18
                    && hash(xf.floor(), y as f64 + (d.t * 0.05).floor(), 9.0) > 0.84
                {
                    col = mix(col, pal.kelp, self.k_smoke * 0.55);
                }
                p.set(xf, y as f64, col, false);
            }
            // Night moon reflection or gentle idle waterline gleam
            if self.ps.dials.at_rest()
                && ((u - 0.42).abs() < 0.08 || (d.night > 0.3 && (u - 0.62).abs() < 0.07))
            {
                let gleam = 0.45 + 0.35 * (d.t * 0.06 + xf * 0.4).sin();
                p.dot(
                    xf,
                    sy * 2.0,
                    mix(
                        pal.pool_top,
                        if d.night > 0.3 { 0xdfe9ff } else { pal.foam },
                        gleam,
                    ),
                );
            }
        }

        // Spillover whitewater cascade pouring over the outer right lip into the pool!
        if self.surge_energy > 0.08 {
            let spill_len = (pool_w * (0.25 + self.surge_energy * 0.72)).max(2.0);
            let bio_k = d.night * (1.0 - self.k_smoke * 0.65);
            if bio_k > 0.2 {
                soft_orb(
                    p,
                    lip_x - 1.5,
                    lip_y,
                    3.0 + self.surge_energy * 4.0,
                    pal.bio_a,
                    bio_k * self.surge_energy * 0.48,
                    true,
                );
            }
            let steps = spill_len.ceil() as usize;
            for i in 0..steps {
                let f = i as f64 / spill_len.max(1.0);
                let sx = lip_x - i as f64;
                let curve_y = lerp(lip_y - 0.3, water_y + 0.4, f.powf(0.7));
                let braid = (i as f64 * 0.9 - self.foam_t * 0.9).sin() * 0.9;
                let fcol = if bio_k > 0.3 && ((i + d.t as usize) % 3 == 0) {
                    mix(pal.foam, pal.bio_a, bio_k * 0.85)
                } else {
                    pal.foam
                };
                p.dot(sx, (curve_y * 2.0 + braid).max(0.0), fcol);
                if self.surge_energy > 0.45 {
                    p.dot(sx, (curve_y * 2.0 - braid + 1.0).max(0.0), fcol);
                }
            }
        }

        // 5. Cutaway dark wet Pacific basalt shelf walls & sandy pebble floor
        for x in 0..p.w {
            let xf = x as f64;
            let rock_top = if xf < left_wall_x {
                // Left sloped headland wall
                let t = xf / left_wall_x.max(1.0);
                lerp(horizon_y - 0.5, lip_y + 0.5, t * t)
            } else if xf <= lip_x - 1.5 {
                // Curved tidepool bowl floor
                let u = (xf - left_wall_x) / (lip_x - left_wall_x).max(1.0);
                let bowl = (1.0 - (u * 2.0 - 1.0).powi(2)).max(0.0);
                floor_y - (1.0 - bowl) * if p.h >= 12 { 1.4 } else { 0.6 }
            } else if xf <= lip_x + 1.5 {
                // Outer basalt rim separating pool from surf
                lip_y + (xf - lip_x).abs() * 0.4
            } else {
                // Steep outer underwater reef drop-off
                let t = clamp01((xf - lip_x - 1.5) / (w - lip_x).max(2.0));
                lerp(lip_y + 1.5, h, t.powf(0.8))
            };

            let y0 = rock_top.floor().max(0.0) as usize;
            for y in y0..p.h {
                let depth = y - y0;
                let grain = hash(xf, y as f64, self.seed + 5.0);
                let is_floor = xf >= left_wall_x && xf <= lip_x - 1.5 && depth == 0;
                let col = if is_floor {
                    mix(pal.sand, pal.rock_hi, if grain > 0.5 { 0.45 } else { 0.15 })
                } else if depth == 0 && xf < left_wall_x + 1.0 && grain > 0.45 {
                    pal.moss
                } else if depth == 0 {
                    pal.rock_hi
                } else if grain > 0.78 {
                    mix(pal.rock_lo, pal.rock_hi, 0.35)
                } else {
                    pal.rock_lo
                };
                p.set(xf, y as f64, col, false);
            }
        }

        // 6. Tidepool life: blooming anemones, crisp bright starfish, hermit crab, sculpins!
        let a1_x = left_wall_x + pool_w * 0.24;
        let a2_x = left_wall_x + pool_w * 0.74;
        let life_y = (floor_y - 1.0).max(water_y.floor());
        self.draw_anemone(p, d, pal, a1_x, life_y, 0.0, true);
        if pool_w >= 10.0 {
            self.draw_anemone(p, d, pal, a2_x, life_y, 2.3, false);
        }
        if pool_w >= 26.0 {
            self.draw_anemone(p, d, pal, left_wall_x + pool_w * 0.50, life_y, 4.1, false);
        }

        let star_x = (left_wall_x + pool_w * 0.44).round();
        let star_y = (floor_y - 0.5).clamp(1.0, p.h.saturating_sub(1).max(1) as f64);
        self.draw_starfish(p, pal, star_x, star_y, p.w >= 34 && p.h >= 14);

        let crab_x = left_wall_x + pool_w * self.crab_u;
        self.draw_hermit_crab(p, d, pal, crab_x, (floor_y - 1.0).max(0.0), work > 0.04);

        // Darting tiny sculpins zipping between stones when working
        if work > 0.08 && pool_w >= 8.0 && floor_y - water_y >= 2.0 {
            for sc in &self.sculpins {
                let sx = left_wall_x + 1.0 + sc.x * (pool_w - 2.0).max(1.0);
                let sy = water_y + 0.7 + sc.y * (floor_y - water_y - 1.4).max(0.5);
                p.set(sx, sy, pal.sculpin, true);
                let tail_dx = if sc.vx >= 0.0 { -1.0 } else { 1.0 };
                p.dot(sx + tail_dx, sy * 2.0 + 1.0, pal.sculpin);
            }
        }

        // 7. Companions: tiny crabs & sea stars emerging from rock shelves
        let anchors = [
            ((left_wall_x - 1.0).max(0.0), lip_y),
            (left_wall_x + pool_w * 0.12, (floor_y - 1.0).max(0.0)),
            (lip_x - 1.0, (lip_y + 1.0).min(floor_y)),
            (left_wall_x + pool_w * 0.86, (floor_y - 1.0).max(0.0)),
        ];
        self.draw_companions_on_shelves(p, d, &anchors);

        // 8. Spray & neon bioluminescent sparkles
        self.draw_particles(p, d, pal);
    }

    fn render_tall(&self, p: &mut Painter, d: &PixelDials, pal: &Pal, work: f64) {
        let w = p.w as f64;
        let h = p.h as f64;
        let sky_h = (h * 0.14).round().clamp(3.0, 14.0);

        // 1. Top strip: coastal sky + starry night sky
        for y in 0..(sky_h as usize).min(p.h) {
            let fy = y as f64 / sky_h.max(1.0);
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
                sky_h as usize,
                d.night,
                d.t,
                self.seed,
                true,
                self.k_smoke * 0.8,
            );
        }

        // 2. Dark basalt terraced cliffside background
        for y in (sky_h as usize)..p.h {
            for x in 0..p.w {
                let g = hash(x as f64, y as f64, self.seed + 13.0);
                let col = if g > 0.84 {
                    pal.moss
                } else if g > 0.56 {
                    pal.rock_hi
                } else {
                    pal.rock_lo
                };
                p.set(x as f64, y as f64, col, false);
            }
        }

        // 3. Incoming surf crest at top rim cascading downward through 3 scalloped pools
        let ocean_end = (sky_h + 6.0 + self.pool_level * 2.5).min(h * 0.30);
        for y in (sky_h as usize)..(ocean_end as usize).min(p.h) {
            let fy = (y as f64 - sky_h) / (ocean_end - sky_h).max(1.0);
            let mut col = mix(pal.ocean_bot, pal.ocean_top, fy);
            if y as f64 >= ocean_end - 1.5 {
                col = mix(col, pal.foam, 0.45 + self.surge_energy * 0.55);
            }
            p.rect(0.0, y as f64, w, 1.0, col, false);
        }

        let tiers = 3usize;
        let span = (h - ocean_end - 2.0).max(12.0);
        let tier_h = span / tiers as f64;
        let mut anchors = Vec::new();

        for t_i in 0..tiers {
            let cy = ocean_end + (t_i as f64 + 0.52) * tier_h;
            let cx = w * (0.5 + if t_i % 2 == 0 { -0.06 } else { 0.06 });
            let rx = (w * 0.38).max(4.0);
            let ry = (tier_h * 0.38).max(3.0);

            // Fill scalloped top-down basalt tidepool terrace
            let y0 = (cy - ry - 1.0).floor().max(sky_h) as usize;
            let y1 = ((cy + ry + 1.0).ceil() as usize).min(p.h);
            let x0 = (cx - rx - 1.0).floor().max(0.0) as usize;
            let x1 = ((cx + rx + 1.0).ceil() as usize).min(p.w);
            for y in y0..y1 {
                let dy = (y as f64 - cy) / ry;
                for x in x0..x1 {
                    let dx = (x as f64 - cx) / rx;
                    let ang = dy.atan2(dx);
                    let edge = 1.0 + 0.12 * (ang * 3.0 + t_i as f64 * 2.1 + self.seed).sin();
                    let r = (dx * dx + dy * dy).sqrt() / edge;
                    if r <= 1.0 {
                        let depth = smoothstep(1.0, 0.2, r);
                        let mut col = mix(pal.pool_top, pal.pool_bot, depth);
                        if r > 0.84 && self.surge_energy > 0.12 {
                            col = mix(col, pal.foam, self.surge_energy * 0.65);
                        }
                        if d.night > 0.3 && r > 0.78 && self.surge_energy > 0.15 {
                            col = mix(col, pal.bio_a, d.night * self.surge_energy * 0.55);
                        }
                        p.set(x as f64, y as f64, col, false);
                    }
                }
            }

            // Cascading whitewater spillway from previous terrace into this pool
            let spill_top = if t_i == 0 {
                ocean_end - 1.0
            } else {
                ocean_end + (t_i as f64 - 0.12) * tier_h
            };
            let spill_bot = cy - ry * 0.45;
            if self.surge_energy > 0.06 || work > 0.05 {
                let sw = (1.5 + self.surge_energy * 4.5).max(1.0);
                let steps = ((spill_bot - spill_top).max(1.0) * 2.0) as usize;
                for s_i in 0..=steps {
                    let sy = spill_top * 2.0 + s_i as f64;
                    let wave = (sy * 0.6 - self.foam_t * 1.1 + t_i as f64).sin() * sw * 0.4;
                    let col = if d.night > 0.35 && (s_i + d.t as usize) % 2 == 0 {
                        pal.bio_a
                    } else {
                        pal.foam
                    };
                    p.dot(cx + wave, sy, col);
                    if self.surge_energy > 0.4 {
                        p.dot(cx - wave, sy, pal.foam);
                    }
                }
                if d.night > 0.25 {
                    soft_orb(
                        p,
                        cx,
                        spill_bot,
                        3.2 + self.surge_energy * 3.0,
                        pal.bio_b,
                        d.night * self.surge_energy * 0.42,
                        true,
                    );
                }
            }

            // Blooming anemone & starfish per terrace
            self.draw_anemone(
                p,
                d,
                pal,
                cx - rx * 0.35,
                cy + ry * 0.15,
                t_i as f64 * 1.9,
                t_i == 0,
            );
            self.draw_starfish(p, pal, cx + rx * 0.36, cy + ry * 0.1, t_i == 1 && p.w >= 26);

            if t_i == 1 {
                let crab_x = cx + (self.crab_u - 0.5) * rx * 1.1;
                self.draw_hermit_crab(p, d, pal, crab_x, cy + ry * 0.42, work > 0.04);
            }

            // Darting sculpin inside this terrace
            if work > 0.08 {
                for sc in self.sculpins.iter().filter(|s| s.tier == t_i) {
                    let sx = cx + (sc.x - 0.5) * rx * 1.1;
                    let sy = cy + (sc.y - 0.5) * ry * 0.9;
                    p.set(sx, sy, pal.sculpin, true);
                }
            }

            anchors.push((cx - rx * 0.85, cy));
            if t_i == 1 {
                anchors.push((cx + rx * 0.85, cy - ry * 0.2));
            }
        }

        self.draw_companions_on_shelves(p, d, &anchors);
        self.draw_particles(p, d, pal);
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

impl Scene for Tidepool {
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
        let dw = wf;
        let dh = (d.rows * 4) as f64;

        let work = work_factor(&self.ps.dials, d.level);
        self.crew
            .update(&self.ps.dials.agents, self.ps.dials.coverage_boost);
        self.k_smoke = ease_tint(self.k_smoke, d.tint == Tint::Smoke);
        self.k_blue = ease_tint(self.k_blue, d.tint == Tint::Blue);

        let rest = self.ps.dials.at_rest();
        if rest {
            self.wave_phase = (self.wave_phase + 0.025) % TAU;
            self.pool_level = approach(self.pool_level, 0.0, 0.05);
            self.surge_energy = approach(self.surge_energy, 0.0, 0.06);
            self.bloom = approach(self.bloom, 0.0, 0.05);
            // Tiny serene dinoflagellate breath at idle night
            if d.night > 0.3 && self.bios.len() < 4 && self.rng.f() < 0.04 {
                self.bios.push(BioSpark {
                    x: wf * (0.2 + self.rng.f() * 0.5),
                    y: dh * (0.68 + self.rng.f() * 0.2),
                    vx: 0.0,
                    vy: -0.02,
                    life: 24.0 + self.rng.f() * 18.0,
                    max_life: 42.0,
                    alt: self.rng.f() > 0.5,
                });
            }
        } else {
            self.wave_phase = (self.wave_phase + 0.075 + work * 0.145) % TAU;
            self.foam_t += 0.22 + work * 0.55;
            let crest = (0.5 + 0.5 * self.wave_phase.sin()).powf(1.6);
            let target_surge = clamp01(crest * (0.22 + work * 0.95));
            self.surge_energy = approach(self.surge_energy, target_surge, 0.16);
            let target_level = clamp01(0.18 + work * 0.45 + self.surge_energy * 0.42);
            self.pool_level = approach(self.pool_level, target_level, 0.08);
            self.bloom = approach(self.bloom, clamp01(0.28 + work * 0.78), 0.06);

            // Scuttling hermit crab along the sandy pool floor
            self.crab_u += self.crab_dir * (0.0028 + work * 0.0062);
            if self.crab_u > 0.78 {
                self.crab_u = 0.78;
                self.crab_dir = -1.0;
            } else if self.crab_u < 0.22 {
                self.crab_u = 0.22;
                self.crab_dir = 1.0;
            }

            // Tiny darting sculpins
            for sc in &mut self.sculpins {
                if sc.pause > 0.0 {
                    sc.pause -= 0.7 + work * 1.4;
                    sc.vx *= 0.8;
                } else {
                    if sc.vx.abs() < 0.005 {
                        sc.vx =
                            (if self.rng.f() > 0.5 { 1.0 } else { -1.0 }) * (0.015 + work * 0.032);
                    }
                    sc.x += sc.vx;
                    if sc.x < 0.08 || sc.x > 0.92 {
                        sc.x = sc.x.clamp(0.08, 0.92);
                        sc.vx = -sc.vx * 0.6;
                        sc.pause = 10.0 + self.rng.f() * 24.0 * (1.2 - work * 0.6);
                    } else if self.rng.f() < 0.04 {
                        sc.pause = 8.0 + self.rng.f() * 20.0;
                    }
                }
            }

            // King-tide flying spray droplets off outer lip / cascades
            let spray_rate = self.surge_energy * (0.18 + work * 0.62);
            if self.spray.len() < 42 && self.rng.f() < spray_rate {
                let burst = if work > 0.78 { 2 } else { 1 };
                for _ in 0..burst {
                    let (sx, sy, vx, vy) = if d.tall {
                        (
                            wf * (0.38 + self.rng.f() * 0.24),
                            dh * (0.22 + self.rng.f() * 0.55),
                            (self.rng.f() - 0.5) * 0.7,
                            -0.35 - self.rng.f() * 0.6,
                        )
                    } else {
                        (
                            wf * 0.74 + (self.rng.f() - 0.5) * 2.0,
                            dh * 0.50,
                            -(0.35 + self.rng.f() * (0.65 + work * 0.85)),
                            -(0.45 + self.rng.f() * (0.65 + work * 0.85)),
                        )
                    };
                    self.spray.push(Spray {
                        x: sx,
                        y: sy,
                        vx,
                        vy,
                        life: 14.0 + self.rng.f() * 18.0,
                        max_life: 32.0,
                    });
                }
            }

            // Bioluminescent dinoflagellate sparkles ignited by splash, anemones & crab!
            if d.night > 0.15 {
                let bio_rate = (0.15 + self.surge_energy * 0.75 + work * 0.35) * d.night;
                let max_bios = if d.tall { 64 } else { 44 };
                if self.bios.len() < max_bios && self.rng.f() < bio_rate {
                    let burst = if self.surge_energy > 0.55 { 2 } else { 1 };
                    for _ in 0..burst {
                        let (bx, by) = if d.tall {
                            (
                                wf * (0.20 + self.rng.f() * 0.60),
                                dh * (0.26 + self.rng.f() * 0.66),
                            )
                        } else {
                            let u = if self.rng.f() < 0.6 {
                                0.35 + self.rng.f() * 0.44 // splash swirl
                            } else {
                                0.14 + self.crab_u * 0.62 // crab/anemone agitation
                            };
                            (wf * u, dh * (0.54 + self.rng.f() * 0.34))
                        };
                        self.bios.push(BioSpark {
                            x: bx,
                            y: by,
                            vx: -(0.08 + self.rng.f() * 0.24) * self.surge_energy,
                            vy: (self.rng.f() - 0.5) * 0.14,
                            life: 18.0 + self.rng.f() * 26.0,
                            max_life: 44.0,
                            alt: self.rng.f() > 0.55,
                        });
                    }
                }
            }
        }

        for sp in &mut self.spray {
            sp.x += sp.vx;
            sp.y += sp.vy;
            sp.vy += 0.085;
            sp.life -= 1.0;
        }
        self.spray
            .retain(|sp| sp.life > 0.0 && sp.x >= -1.0 && sp.x <= dw + 1.0 && sp.y <= dh + 1.0);

        for b in &mut self.bios {
            b.x += b.vx;
            b.y += b.vy;
            b.vx *= 0.94;
            b.life -= 1.0;
        }
        self.bios
            .retain(|b| b.life > 0.0 && b.x >= 0.0 && b.x <= dw && b.y >= 0.0 && b.y <= dh);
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
