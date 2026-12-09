//! Vinyl: lush Japanese *jazz kissa* (audiophile hi-fi listening room) credenza.
//! Vertical slatted acoustic walnut wall shaded by a warm overhead listening-lamp
//! glow, resting above an oiled-walnut credenza with a leaning Blue Note / Bauhaus
//! "Now Playing" LP jacket, a Technics-style turntable with marching strobe pitch
//! dots, swirling translucent marbled vinyl, rotating dual bow-tie specular glare,
//! two-tone spinning printed center label, sculpted chrome S-shaped tonearm with
//! warm stylus cue spotlight, and a McIntosh-inspired glowing vacuum-tube amp with
//! backlit dual analog VU meters and peak-hold LEDs. `Smoke` evokes dusty vintage
//! vinyl crackle and smoky haze; `Blue` applies an iconic Blue Note midnight
//! cobalt wash.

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

#[derive(Clone, Debug)]
struct WarmMote {
    x_norm: f64,
    rise: f64,
    vy: f64,
    phase: f64,
    life: f64,
    max_life: f64,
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
    peak_l: f64,
    peak_r: f64,
    bass: f64,
    wave_phase: f64,
    k_smoke: f64,
    k_blue: f64,
    sparks: Vec<GrooveSpark>,
    motes: Vec<WarmMote>,
}

struct Pal {
    slat_hi: u32,
    slat_mid: u32,
    slat_gap: u32,
    wall_glow: u32,
    cred_top: u32,
    cred_hi: u32,
    cred_front: u32,
    cred_recess: u32,
    cred_shadow: u32,
    walnut: u32,
    walnut_hi: u32,
    walnut_dark: u32,
    alu_top: u32,
    alu_hi: u32,
    alu_rim: u32,
    skirt_dark: u32,
    strobe_dot: u32,
    foot_rubber: u32,
    vinyl_base: u32,
    vinyl_groove: u32,
    vinyl_marble: u32,
    vinyl_sheen: u32,
    label_a: u32,
    label_b: u32,
    label_ring: u32,
    label_hi: u32,
    spindle: u32,
    arm: u32,
    arm_hi: u32,
    arm_dark: u32,
    strobe: u32,
    spot_warm: u32,
    tube_glass: u32,
    tube_glow: u32,
    tube_core: u32,
    tube_dim: u32,
    amp_body: u32,
    amp_trim: u32,
    vu_border: u32,
    vu_face: u32,
    vu_face_hi: u32,
    vu_scale: u32,
    vu_needle: u32,
    vu_peak: u32,
    vu_peak_dim: u32,
    jacket_bg: u32,
    jacket_a: u32,
    jacket_b: u32,
    jacket_band: u32,
    jacket_edge: u32,
    spk_cab: u32,
    spk_baffle: u32,
    spk_cone: u32,
    spk_rim: u32,
    wave_col: u32,
    spark_col: u32,
    dust: u32,
    smoke_haze: u32,
    spines: [u32; 4],
}

impl Vinyl {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 97.0 + 23.0),
            crew: Crew::new(4, 24.0, 32.0),
            spin_angle: seed * 1.15,
            rpm: 0.0,
            arm_pos: 0.0,
            vu_l: 0.0,
            vu_r: 0.0,
            peak_l: 0.0,
            peak_r: 0.0,
            bass: 0.0,
            wave_phase: 0.0,
            k_smoke: 0.0,
            k_blue: 0.0,
            sparks: Vec::new(),
            motes: Vec::new(),
        }
    }

    fn palette(&self, d: &PixelDials) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let wall_hue = hue.map(|h| shift_hue(h, -22.0));
        let analog_hue = hue.map(|h| shift_hue(h, 48.0));
        let vu_hue = hue.map(|h| shift_hue(h, 16.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;

        // Blue Note iconic midnight cobalt jazz wash on Tint::Blue!
        let bn = |c: u32, sa: f64, ba: f64| {
            let t = apply_tints(c, s, b, 0x5c5852, sa, ba);
            if b > 0.01 {
                mix(t, mix(t, 0x1240a8, 0.48), clamp01(b * ba))
            } else {
                t
            }
        };

        // Acoustic vertical slatted teak/walnut wood-panel wall (never flat empty cream!)
        let slat_hi = mix(
            wash_tint(0xc49462, wall_hue, 0.56, 0.10),
            wash_tint(0x281e1a, wall_hue, 0.44, 0.05),
            n,
        );
        let slat_mid = mix(
            wash_tint(0x9a6d43, wall_hue, 0.56, 0.10),
            wash_tint(0x1a1312, wall_hue, 0.44, 0.05),
            n,
        );
        let slat_gap = mix(
            wash_tint(0x4d331d, wall_hue, 0.48, 0.07),
            wash_tint(0x0a080a, wall_hue, 0.36, 0.03),
            n,
        );
        let wall_glow_base = mix(
            wash_tint(0xffe9be, hue, 0.24, 0.06),
            wash_tint(0xffb454, hue, 0.18, 0.08),
            n,
        );
        let wall_glow = mix(wall_glow_base, 0x3b8eff, b * 0.86);

        // Dark polished oiled-walnut credenza surface & lower record cubby
        let cred_top = mix(
            wash_tint(0x693e22, wall_hue, 0.44, 0.07),
            wash_tint(0x18100d, wall_hue, 0.34, 0.04),
            n,
        );
        let cred_hi = mix(
            wash_tint(0x965e38, wall_hue, 0.42, 0.07),
            wash_tint(0x2c1d16, wall_hue, 0.32, 0.04),
            n,
        );
        let cred_front = mix(
            wash_tint(0x472815, wall_hue, 0.42, 0.06),
            wash_tint(0x0f0907, wall_hue, 0.30, 0.03),
            n,
        );
        let cred_recess = mix(wash_tint(0x24140a, wall_hue, 0.30, 0.04), 0x060507, n);
        let cred_shadow = mix(0x2a170c, 0x050406, n);

        // Turntable walnut plinth & brushed-silver aluminum deck
        let walnut = mix(
            wash_tint(0x7d4928, wall_hue, 0.42, 0.07),
            wash_tint(0x22150e, wall_hue, 0.32, 0.04),
            n,
        );
        let walnut_hi = mix(
            wash_tint(0xad6d42, wall_hue, 0.40, 0.07),
            wash_tint(0x3a2419, wall_hue, 0.30, 0.04),
            n,
        );
        let walnut_dark = mix(wash_tint(0x452613, wall_hue, 0.38, 0.05), 0x0b0705, n);
        let alu_top = mix(
            wash_tint(0x8e97a3, wall_hue, 0.16, 0.03),
            wash_tint(0x363d48, wall_hue, 0.18, 0.03),
            n,
        );
        let alu_hi = mix(0xc4ccd6, 0x626e80, n);
        let alu_rim = mix(0xa9b2be, 0x525c6d, n);

        // Swirling translucent obsidian + session-hue audiophile LP pressing
        let vinyl_base = mix(
            wash_tint(0x14151c, hue, 0.36, 0.05),
            wash_tint(0x090a10, hue, 0.30, 0.04),
            n,
        );
        let vinyl_groove = mix(
            wash_tint(0x2c303c, hue, 0.50, 0.08),
            wash_tint(0x1a1f2c, hue, 0.48, 0.07),
            n,
        );
        let vinyl_marble = mix(
            wash_tint(0x4a3328, hue, 0.88, 0.16),
            wash_tint(0x2c1d18, hue, 0.86, 0.14),
            n,
        );
        let vinyl_sheen_base = mix(hero_tint(0x8899b5, hue, 0.15), 0xf4f8ff, 0.54 - n * 0.16);
        let vinyl_sheen = mix(vinyl_sheen_base, 0x9ce2ff, b * 0.82);

        // Two-tone spinning printed center label (hero_tint + analogous +48° wedge!)
        let label_a = hero_tint(0xe65328, hue, 0.22);
        let label_b = hero_tint(0xf2be32, analog_hue, 0.20);
        let label_ring = mix(label_b, 0xfff4d8, 0.35);
        let label_hi = mix(label_a, 0xfffaf0, 0.62);

        // Glowing warm amber tubes & cue spotlight -> sapphire cobalt under Blue Note tint
        let spot_warm = mix(0xffca62, 0x52b4ff, b * 0.88);
        let strobe = mix(0xff8e24, 0x4ad8ff, b * 0.88);
        let tube_glow = mix(0xff8420, 0x3aa8ff, b * 0.90);
        let tube_core = mix(0xffe8a0, 0xc8f0ff, b * 0.88);
        let tube_dim = mix(0x6e2e0a, 0x163c6e, b * 0.85);
        let tube_glass = mix(mix(0x5a6572, 0x262d38, n), 0x244c88, b * 0.7);

        // McIntosh-inspired tube amp & backlit dual analog VU meters
        let amp_body = mix(0x1f2228, 0x0e1016, n * 0.72);
        let amp_trim = mix(0xc6ced8, 0x5c6674, n * 0.62);
        let vu_face_day = wash_tint(0xf7e6be, vu_hue, 0.32, 0.07);
        let vu_face_night = wash_tint(0x9c6018, vu_hue, 0.28, 0.10);
        let vu_face = mix(
            mix(vu_face_day, vu_face_night, n * 0.82),
            0x1652a8,
            b * 0.85,
        );
        let vu_face_hi = mix(mix(0xfff5dc, 0xf2b24c, n * 0.76), 0x4eb4ff, b * 0.85);
        let vu_scale = mix(mix(0x523b24, 0x3b220a, n), 0x0a2552, b * 0.8);
        let vu_needle = mix(mix(0x1c1410, 0xfff0c8, n * 0.90), 0xe6f8ff, b * 0.85);
        let vu_peak = mix(0xf53e30, 0x6ae8ff, b * 0.85);
        let vu_peak_dim = mix(0x5a1814, 0x123856, b * 0.85);

        // Blue Note / Bauhaus geometric leaning album jacket
        let jacket_bg = mix(
            wash_tint(0x202736, wall_hue, 0.45, 0.08),
            wash_tint(0x121622, wall_hue, 0.42, 0.06),
            n * 0.55,
        );
        let jacket_a = mix(hero_tint(0xe85a2a, hue, 0.22), 0x1c68d4, b * 0.85);
        let jacket_b = mix(hero_tint(0xf0b830, analog_hue, 0.20), 0x70c8ff, b * 0.85);
        let jacket_band = mix(mix(0xf4ead6, 0xbfb29c, n * 0.42), 0xd8ecff, b * 0.72);
        let jacket_edge = mix(0x121010, 0x070608, n);

        // Decorative background LP spines in credenza cubby
        let spines = [
            bn(
                mix(wash_tint(0x8e4c36, hue, 0.45, 0.09), 0x341c16, n * 0.65),
                0.55,
                0.70,
            ),
            bn(
                mix(
                    wash_tint(0xc4b08c, wall_hue, 0.35, 0.06),
                    0x423a2e,
                    n * 0.65,
                ),
                0.55,
                0.70,
            ),
            bn(
                mix(
                    wash_tint(0x3a5a68, analog_hue, 0.45, 0.08),
                    0x18262e,
                    n * 0.65,
                ),
                0.55,
                0.70,
            ),
            bn(
                mix(
                    wash_tint(0x9a7838, analog_hue, 0.40, 0.08),
                    0x382c16,
                    n * 0.65,
                ),
                0.55,
                0.70,
            ),
        ];

        Pal {
            slat_hi: bn(slat_hi, 0.60, 0.84),
            slat_mid: bn(slat_mid, 0.60, 0.84),
            slat_gap: bn(slat_gap, 0.55, 0.82),
            wall_glow,
            cred_top: bn(cred_top, 0.56, 0.78),
            cred_hi: bn(cred_hi, 0.52, 0.76),
            cred_front: bn(cred_front, 0.56, 0.78),
            cred_recess: bn(cred_recess, 0.48, 0.74),
            cred_shadow: bn(cred_shadow, 0.48, 0.74),
            walnut: bn(walnut, 0.54, 0.74),
            walnut_hi: bn(walnut_hi, 0.50, 0.70),
            walnut_dark: bn(walnut_dark, 0.50, 0.70),
            alu_top: bn(alu_top, 0.42, 0.58),
            alu_hi: bn(alu_hi, 0.38, 0.50),
            alu_rim: bn(alu_rim, 0.38, 0.52),
            skirt_dark: bn(mix(0x282c34, 0x12151c, n * 0.6), 0.40, 0.55),
            strobe_dot: mix(mix(0xf2f6fc, 0xb8c8dc, n * 0.35), 0x8be2ff, b * 0.72),
            foot_rubber: mix(0x161414, 0x060608, n),
            vinyl_base: bn(vinyl_base, 0.44, 0.66),
            vinyl_groove: bn(vinyl_groove, 0.44, 0.68),
            vinyl_marble: bn(vinyl_marble, 0.54, 0.76),
            vinyl_sheen: apply_tints(vinyl_sheen, s, 0.0, 0x8e8b85, 0.46, 0.0),
            label_a: bn(label_a, 0.58, 0.72),
            label_b: bn(label_b, 0.58, 0.70),
            label_ring: bn(label_ring, 0.50, 0.64),
            label_hi: bn(label_hi, 0.44, 0.54),
            spindle: mix(0xf8fbff, 0xb4c0d0, n * 0.32),
            arm: bn(mix(0xd8dfe8, 0x7e8a9c, n * 0.52), 0.34, 0.42),
            arm_hi: bn(mix(0xffffff, 0xd0dce8, n * 0.38), 0.28, 0.34),
            arm_dark: bn(mix(0x464c56, 0x1e222a, n * 0.60), 0.38, 0.48),
            strobe,
            spot_warm,
            tube_glass: apply_tints(tube_glass, s, 0.0, 0x585856, 0.5, 0.0),
            tube_glow: apply_tints(tube_glow, s, 0.0, 0x9c7b58, 0.48, 0.0),
            tube_core: apply_tints(tube_core, s, 0.0, 0xc8b8a0, 0.42, 0.0),
            tube_dim: apply_tints(tube_dim, s, 0.0, 0x484038, 0.5, 0.0),
            amp_body: bn(amp_body, 0.45, 0.60),
            amp_trim: bn(amp_trim, 0.38, 0.48),
            vu_border: bn(mix(0x3c342e, 0x181518, n * 0.65), 0.40, 0.55),
            vu_face: apply_tints(vu_face, s, 0.0, 0x8c8478, 0.52, 0.0),
            vu_face_hi: apply_tints(vu_face_hi, s, 0.0, 0xb0a89a, 0.46, 0.0),
            vu_scale,
            vu_needle,
            vu_peak,
            vu_peak_dim,
            jacket_bg: bn(jacket_bg, 0.55, 0.78),
            jacket_a: apply_tints(jacket_a, s, 0.0, 0x867c72, 0.60, 0.0),
            jacket_b: apply_tints(jacket_b, s, 0.0, 0xa89f92, 0.58, 0.0),
            jacket_band: apply_tints(jacket_band, s, 0.0, 0xaba69c, 0.50, 0.0),
            jacket_edge,
            spk_cab: bn(mix(walnut, walnut_dark, 0.35), 0.52, 0.72),
            spk_baffle: bn(mix(0x282422, 0x100f12, n * 0.65), 0.48, 0.62),
            spk_cone: bn(mix(0x46413e, 0x222026, n * 0.58), 0.45, 0.58),
            spk_rim: bn(mix(0x887e74, 0x444048, n * 0.55), 0.40, 0.52),
            wave_col: mix(
                mix(hero_tint(0xffe09c, analog_hue, 0.14), 0xfff2d2, 0.45),
                0x7ad4ff,
                b * 0.85,
            ),
            spark_col: mix(0xffe296, 0x9ce8ff, b * 0.85),
            dust: mix(0xc4b8a4, 0x76726e, n * 0.45),
            smoke_haze: mix(0x7c7972, 0x34363c, n * 0.68),
            spines,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_slatted_wall(
        &self,
        p: &mut Painter,
        pal: &Pal,
        d: &PixelDials,
        wall_h: usize,
        lamp_cx: f64,
        lamp_cy: f64,
        work: f64,
    ) {
        let limit_y = wall_h.min(p.h);
        if limit_y == 0 || p.w == 0 {
            return;
        }
        let wf = p.w.max(1) as f64;
        let hf = limit_y.max(1) as f64;
        // Rib pitch: 3px wide on normal/wide views, 2px on tiny widths so ribs always read!
        let pitch = if p.w >= 24 { 3 } else { 2 };

        for y in 0..limit_y {
            let fy = y as f64 / hf;
            // Subtle vertical shading (warmer above mid, soft shadow near credenza seam)
            let edge_shade = if y == 0 && limit_y >= 8 {
                0.28
            } else {
                (fy * fy) * 0.24
            };
            for x in 0..p.w {
                let fx = (x as f64 + 0.5) / wf;
                let vig = ((fx - 0.5) * 1.45).powi(2) * 0.30;
                let slot = x % pitch;
                let base = if slot == 0 {
                    pal.slat_gap
                } else if slot == 1 {
                    let grain = hash1((x / pitch) as f64 * 19.3 + y as f64 * 0.35 + self.seed);
                    mix(pal.slat_hi, pal.slat_mid, grain * 0.42)
                } else {
                    pal.slat_mid
                };
                let shaded = mix(base, pal.slat_gap, clamp01(edge_shade + vig));
                p.set(x as f64, y as f64, shaded, false);
            }
        }

        // Warm listening-lamp glow vignette in upper center
        let breath = 0.90 + 0.10 * (d.t * 0.06 + self.seed).sin();
        let glow_r = (wf * 0.46).clamp(6.0, (hf * 2.3).max(8.0));
        let glow_a =
            lerp(0.18, 0.26, d.night) * (0.85 + work * 0.25) * breath * (1.0 - self.k_smoke * 0.42);
        soft_orb(p, lamp_cx, lamp_cy, glow_r, pal.wall_glow, glow_a, true);

        // Soft top-wall subtle warm brass sconce halo point when spacious
        if limit_y >= 8 {
            soft_orb(
                p,
                lamp_cx,
                (lamp_cy * 0.45).max(0.5),
                (glow_r * 0.38).max(2.5),
                pal.wall_glow,
                lerp(0.16, 0.30, d.night) * breath,
                true,
            );
        }

        // Extra rhythmic warm sconce pools along ultra-wide panoramic walls
        if p.w >= 110 && limit_y >= 4 {
            for frac in [0.16, 0.84] {
                let sx = wf * frac;
                soft_orb(
                    p,
                    sx,
                    lamp_cy,
                    (hf * 2.1).clamp(5.0, 22.0),
                    pal.wall_glow,
                    lerp(0.14, 0.24, d.night) * breath,
                    true,
                );
                if limit_y >= 6 {
                    p.lamp(sx, 0.6, mix(pal.wall_glow, 0xfff4d6, 0.4));
                }
            }
        }

        // Smoke tint: drifting vintage jazz-club haze ribbon across upper wall
        if self.k_smoke > 0.12 {
            let bands = limit_y.clamp(1, 14);
            for y in 0..bands {
                let yf = y as f64;
                let fy = yf / bands as f64;
                let env = (1.0 - fy * 0.72) * self.k_smoke * 0.34;
                for x in 0..p.w {
                    let wave = noise1(x as f64 * 0.11 + d.t * 0.025 + yf * 1.3, self.seed + 7.0);
                    if wave > 0.46 {
                        blend_px(
                            p,
                            x as f64,
                            yf,
                            pal.smoke_haze,
                            (wave - 0.46) * env * 1.9,
                            false,
                        );
                    }
                }
            }
        }
    }

    fn draw_credenza(&self, p: &mut Painter, pal: &Pal, top_y: f64, cubby_y: f64) {
        let w = p.w as f64;
        let h = p.h as f64;
        let ty = top_y.floor().max(0.0) as usize;
        let cy = if h <= ty as f64 {
            h as usize
        } else {
            cubby_y.floor().clamp(ty as f64, h) as usize
        };

        // Polished oiled-walnut top deck
        for y in ty..cy.min(p.h) {
            let is_rim = y + 1 == cy && cy > ty + 1;
            for x in 0..p.w {
                let g = noise1(x as f64 * 0.16 + y as f64 * 3.1, self.seed + 41.0);
                let c = if is_rim {
                    mix(pal.cred_hi, pal.cred_top, g * 0.35)
                } else {
                    mix(pal.cred_top, pal.cred_hi, g * 0.28)
                };
                p.set(x as f64, y as f64, c, false);
            }
        }
        // Subtle bevel highlight line along credenza wall seam
        if top_y >= 1.0 && top_y < h {
            for x in 0..p.w {
                let g = noise1(x as f64 * 0.18, self.seed + 53.0);
                p.set(
                    x as f64,
                    top_y,
                    mix(pal.cred_top, pal.cred_hi, 0.35 + g * 0.35),
                    false,
                );
            }
        }

        // Front apron + open wooden record storage cubby underneath
        if cy < p.h {
            p.rect(0.0, cy as f64, w, (p.h - cy) as f64, pal.cred_front, false);
            let rem = p.h.saturating_sub(cy);
            if rem >= 2 && p.w >= 18 {
                let pad = (w * 0.04).clamp(1.0, 4.0);
                let rec_x = pad;
                let rec_w = (w - pad * 2.0).max(4.0);
                let rec_y = (cy as f64 + 0.9).min(h - 1.0);
                let rec_h = (h - rec_y - if rem >= 4 { 0.8 } else { 0.0 }).max(1.0);
                p.rect(rec_x, rec_y, rec_w, rec_h, pal.cred_recess, false);

                // Subtle vertical decorative vintage vinyl spines stacked on left/center bays
                let bay_x0 = (rec_x + 1.0) as usize;
                let bay_x1 = ((rec_x + rec_w * 0.62) as usize).min(p.w.saturating_sub(1));
                for x in bay_x0..bay_x1 {
                    let hval = hash1(x as f64 * 13.7 + self.seed);
                    if hval > 0.26 {
                        let sc = pal.spines[(hval * 16.0) as usize % pal.spines.len()];
                        let top_off = if hval > 0.72 { 0.0 } else { 0.35 };
                        let sy = rec_y + top_off;
                        let sh = (rec_h - top_off).max(0.8);
                        p.rect(x as f64, sy, 1.0, sh, sc, false);
                    }
                }
                // Wooden vertical cubby dividers
                if rec_w >= 24.0 {
                    for frac in [0.33, 0.66] {
                        let dx = (rec_x + rec_w * frac).round();
                        p.rect(dx, rec_y, 1.0, rec_h, pal.cred_front, false);
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_album_jacket(
        &self,
        p: &mut Painter,
        pal: &Pal,
        sx: f64,
        sy: f64,
        sw: f64,
        sh: f64,
        variant: usize,
    ) {
        if sw < 5.0 || sh < 2.5 {
            return;
        }
        let col_a = if variant % 2 == 0 {
            pal.jacket_a
        } else {
            pal.jacket_b
        };
        let col_b = if variant % 2 == 0 {
            pal.jacket_b
        } else {
            pal.jacket_a
        };
        let tilt = if sw >= 9.0 && sh >= 4.5 { 0.75 } else { 0.0 };

        // Subtle soft shadow behind/under leaning jacket
        p.rect(sx + 0.6, sy + sh - 0.2, sw, 0.9, pal.cred_shadow, false);

        // Tiny peeking black vinyl crescent slipping gently out of upper-right sleeve lip!
        if sw >= 10.0 && sh >= 4.8 {
            let vx = sx + sw * 0.68 + tilt;
            let vy = sy + 0.5;
            let vrx = (sw * 0.28).clamp(2.0, 5.5);
            let vry = (vrx * 0.42).clamp(1.0, 2.2);
            let y0 = (vy - vry).floor().max(0.0) as usize;
            let y1 = (sy.ceil() as usize).min(p.h);
            let x0 = (vx - vrx).floor().max(0.0) as usize;
            let x1 = ((vx + vrx).ceil() as usize).min(p.w);
            for y in y0..y1 {
                let dy = (y as f64 + 0.5 - vy) / vry.max(0.5);
                for x in x0..x1 {
                    let dx = (x as f64 + 0.5 - vx) / vrx.max(0.5);
                    let r = (dx * dx + dy * dy).sqrt();
                    if r <= 1.0 {
                        let vc = if r > 0.78 {
                            pal.vinyl_groove
                        } else {
                            pal.vinyl_base
                        };
                        p.set(x as f64, y as f64, vc, true);
                    }
                }
            }
        }

        // Bold geometric mid-century Blue Note / Bauhaus color-block sleeve face
        let y0 = sy.floor().max(0.0) as usize;
        let y1 = ((sy + sh).ceil() as usize).min(p.h);
        for y in y0..y1 {
            let fy = ((y as f64 + 0.5 - sy) / sh.max(0.5)).clamp(0.0, 1.0);
            let row_shift = (1.0 - fy) * tilt;
            let rx0 = (sx + row_shift).floor().max(0.0) as usize;
            let rx1 = ((sx + row_shift + sw).ceil() as usize).min(p.w);
            for x in rx0..rx1 {
                let fx = ((x as f64 + 0.5 - (sx + row_shift)) / sw.max(0.5)).clamp(0.0, 1.0);
                let col = if fx < 0.08 {
                    pal.jacket_edge
                } else if fy < 0.24 {
                    // Iconic Blue Note crisp top cream title band
                    if fx > 0.76 {
                        col_a
                    } else {
                        pal.jacket_band
                    }
                } else if variant % 2 == 0 {
                    // Bauhaus circle overlapping bold diagonal triangle
                    let cdx = (fx - 0.39) * 1.15;
                    let cdy = (fy - 0.62) * 1.10;
                    let cd = (cdx * cdx + cdy * cdy).sqrt();
                    if cd < 0.27 {
                        if sw >= 12.0 && cd < 0.11 {
                            pal.jacket_band
                        } else {
                            col_b
                        }
                    } else if fx + (fy - 0.20) * 0.92 > 0.92 {
                        col_a
                    } else {
                        pal.jacket_bg
                    }
                } else {
                    // Alternate sleeve: bold split vertical color-blocks & rising arch
                    let adx = (fx - 0.56) * 1.25;
                    let ady = (fy - 0.86) * 1.10;
                    if adx * adx + ady * ady < 0.14 {
                        col_b
                    } else if fx < 0.44 {
                        col_a
                    } else {
                        pal.jacket_bg
                    }
                };
                p.set(x as f64, y as f64, col, true);
            }
        }

        // Tiny crisp braille typography marks inside the top cream band on spacious sleeves
        if sw >= 11.0 && sh >= 5.5 {
            let ty = (sy + sh * 0.11) * 2.0;
            let tx0 = sx + tilt + sw * 0.18;
            let tx1 = sx + tilt + sw * 0.62;
            let steps = ((tx1 - tx0) as usize).clamp(2, 6);
            for i in 0..steps {
                if i % 2 == 0 {
                    p.dot(tx0 + i as f64, ty, pal.jacket_bg);
                }
            }
        }

        // Tiny wooden display easel pegs holding the leaning sleeve upright
        let peg_y = (sy + sh - 0.3).min((p.h.saturating_sub(1)) as f64);
        p.set(sx + sw * 0.20, peg_y, pal.walnut_hi, true);
        p.set(sx + sw * 0.80, peg_y, pal.walnut_hi, true);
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
        let rx_safe = rx.max(1.0);
        let ry_safe = ry.max(0.6);

        // Beveled Technics SL-1200 machined platter skirt with MARCHING strobe pitch dots!
        if !top_down && ry_safe >= 1.1 {
            let skirt_drop = (ry_safe * 0.32).clamp(0.65, 1.45);
            let y0 = (cy + ry_safe * 0.05).floor().max(0.0) as usize;
            let y1 = ((cy + ry_safe + skirt_drop + 0.5).ceil() as usize).min(p.h);
            let x0 = (cx - rx_safe - 0.8).floor().max(0.0) as usize;
            let x1 = ((cx + rx_safe + 0.8).ceil() as usize).min(p.w);
            let strobe_teeth = (rx_safe * 2.6).clamp(10.0, 34.0);
            for y in y0..y1 {
                let dy = (y as f64 + 0.5 - (cy + skirt_drop)) / ry_safe;
                for x in x0..x1 {
                    let dx = (x as f64 + 0.5 - cx) / (rx_safe + 0.55);
                    if dx * dx + dy * dy <= 1.0 && dy > 0.0 {
                        let ang = dy.atan2(dx);
                        let march = ((ang - self.spin_angle * 0.72) * strobe_teeth).cos();
                        // Front-left warm amber strobe lamp gleam on the dots!
                        let near_lamp = (dx + 0.65).abs() < 0.34 && dy > 0.42;
                        let col = if march > 0.25 {
                            if near_lamp {
                                mix(pal.strobe_dot, pal.strobe, 0.62)
                            } else {
                                pal.strobe_dot
                            }
                        } else if dy > 0.82 {
                            pal.alu_rim
                        } else {
                            pal.skirt_dark
                        };
                        p.set(x as f64, y as f64, col, true);
                    }
                }
            }
        }

        // Rotating dual diagonal specular bow-tie glare reflection + marble swirl + two-tone label!
        let sheen_ang = self.spin_angle * 0.52 + 0.68;
        let label_r = 0.36;
        let vinyl_outer = if top_down { 0.90 } else { 0.94 };
        let strobe_teeth_td = (rx_safe * 2.2).clamp(14.0, 36.0);

        let y0 = (cy - ry_safe - 0.6).floor().max(0.0) as usize;
        let y1 = ((cy + ry_safe + 0.6).ceil() as usize).min(p.h);
        let x0 = (cx - rx_safe - 0.6).floor().max(0.0) as usize;
        let x1 = ((cx + rx_safe + 0.6).ceil() as usize).min(p.w);

        for y in y0..y1 {
            let dy = (y as f64 + 0.5 - cy) / ry_safe;
            for x in x0..x1 {
                let dx = (x as f64 + 0.5 - cx) / rx_safe;
                let r = (dx * dx + dy * dy).sqrt();
                if r > 1.0 {
                    continue;
                }
                let ang = dy.atan2(dx);
                let col = if r > vinyl_outer {
                    if top_down {
                        // Top-down circular Technics strobe pitch dots ring!
                        let dot_v = ((ang - self.spin_angle) * strobe_teeth_td).cos();
                        if dot_v > 0.30 && r < 0.985 {
                            pal.strobe_dot
                        } else if r >= 0.97 {
                            pal.alu_rim
                        } else {
                            pal.skirt_dark
                        }
                    } else {
                        pal.alu_rim
                    }
                } else if r < label_r {
                    // Vibrant two-tone spinning printed center label (unmistakably rotates!)
                    let rel = (ang - self.spin_angle + PI).rem_euclid(TAU) - PI;
                    if r > label_r * 0.82 {
                        pal.label_ring
                    } else if rel.abs() < 0.26 && r > label_r * 0.24 {
                        pal.label_hi
                    } else if rel > 0.26 && rel < 2.15 {
                        pal.label_b
                    } else {
                        pal.label_a
                    }
                } else {
                    // Glossy translucent obsidian pressing with swirling colored marble sheen!
                    let swirl = ((ang - self.spin_angle) * 2.0 + r * 6.5).sin() * 0.5 + 0.5;
                    let inner_band = 1.0 - ((r - 0.60) / 0.28).powi(2).min(1.0);
                    let groove = ((r * 24.0).sin() * 0.5 + 0.5) * 0.52;
                    let mut gc = mix(pal.vinyl_base, pal.vinyl_groove, groove);
                    gc = mix(
                        gc,
                        pal.vinyl_marble,
                        swirl * inner_band * (0.48 + work * 0.14),
                    );

                    // Restrained twin diagonal specular bow-tie glare kept inside the dark outer lip
                    // so the spinning black vinyl record always reads as one unbroken round disc.
                    let rim_mask =
                        clamp01((vinyl_outer - 0.04 - r) / 0.16) * clamp01((r - label_r) / 0.08);
                    let bow_cos = ((ang - sheen_ang) * 2.0).cos().max(0.0);
                    let bow_wide = bow_cos.powi(5);
                    let bow_sharp = bow_cos.powi(12);
                    let sheen_k = (bow_wide * (0.18 + self.rpm * 0.22)
                        + bow_sharp * (0.22 + self.rpm * 0.18 + work * 0.08))
                        * rim_mask;
                    gc = mix(gc, pal.vinyl_sheen, clamp01(sheen_k).min(0.56));

                    // Faint dead-wax runout gloss right outside the label
                    if r < label_r + 0.055 {
                        gc = mix(gc, pal.vinyl_groove, 0.35);
                    }
                    gc
                };
                p.set(x as f64, y as f64, col, true);
            }
        }

        // Fine concentric braille groove sheen arcs strictly inside the disc face
        if rx_safe >= 6.0 && ry_safe >= 2.1 {
            let rings = if top_down { 5 } else { 3 };
            let r_lo = label_r + 0.12;
            let r_hi = vinyl_outer - 0.08;
            for ri in 0..rings {
                let f = if rings == 1 {
                    0.5
                } else {
                    ri as f64 / (rings - 1) as f64
                };
                let rf = lerp(r_lo, r_hi, f);
                if top_down {
                    // Delicate concentric groove dot ring + bright twin specular bow-tie arcs
                    let steps = (rx_safe * rf * 5.2).clamp(18.0, 72.0) as usize;
                    for k in 0..steps {
                        let a = (k as f64 / steps as f64) * TAU;
                        let bow = ((a - sheen_ang) * 2.0).cos();
                        if bow > 0.58 || (k % 3 == 0 && ri % 2 == 0) {
                            let gx = cx + a.cos() * rx_safe * rf;
                            let gy = cy * 2.0 + a.sin() * ry_safe * 2.0 * rf;
                            let c = if bow > 0.58 {
                                mix(
                                    pal.vinyl_groove,
                                    pal.vinyl_sheen,
                                    clamp01((bow - 0.55) * 2.1),
                                )
                            } else {
                                pal.vinyl_groove
                            };
                            p.dot(gx, gy, c);
                        }
                    }
                } else {
                    let steps = (rx_safe * rf * 4.5).clamp(12.0, 48.0) as usize;
                    for k in 0..steps {
                        let a = (k as f64 / steps as f64) * TAU;
                        let bow = ((a - sheen_ang) * 2.0).cos();
                        if bow > 0.66 {
                            let gx = cx + a.cos() * rx_safe * rf;
                            let gy = cy * 2.0 + a.sin() * ry_safe * 2.0 * rf;
                            p.dot(
                                gx,
                                gy,
                                mix(
                                    pal.vinyl_groove,
                                    pal.vinyl_sheen,
                                    clamp01((bow - 0.64) * 2.5),
                                ),
                            );
                        }
                    }
                }
            }
        }

        // Gleaming silver center spindle
        if rx_safe >= 5.0 {
            p.set(cx, cy, pal.spindle, true);
        }
        p.dot(cx, cy * 2.0, pal.spindle);

        // Spinning high-load groove sparkle glints (levels 8–10)
        for sp in &self.sparks {
            let a = sp.ang + self.spin_angle;
            let sx = cx + a.cos() * rx_safe * sp.rad;
            let sy = cy * 2.0 + a.sin() * ry_safe * 2.0 * sp.rad;
            p.dot(
                sx,
                sy,
                mix(pal.vinyl_sheen, pal.spark_col, clamp01(sp.life * 1.4)),
            );
        }

        // Smoke tint: dusty vintage vinyl crackle static ticks popping across grooves!
        if self.k_smoke > 0.14 {
            let ticks = (self.k_smoke * 16.0) as usize;
            let frame = (d.t * 0.55).floor();
            for i in 0..ticks {
                let fi = i as f64;
                let a = hash1(fi * 43.0 + frame * 17.0 + self.seed) * TAU;
                let rf = 0.39 + hash1(fi * 81.0 + frame * 29.0 + self.seed) * 0.46;
                let dx = cx + a.cos() * rx_safe * rf;
                let dy = cy * 2.0 + a.sin() * ry_safe * 2.0 * rf;
                p.dot(dx, dy, pal.dust);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_tonearm(
        &self,
        p: &mut Painter,
        pal: &Pal,
        piv_x: f64,
        piv_y: f64,
        rest_x: f64,
        rest_y: f64,
        play_x: f64,
        play_y: f64,
        d: &PixelDials,
        at_rest: bool,
        work: f64,
        top_down: bool,
    ) {
        let swing_x = clamp01(self.arm_pos * 2.2);
        let swing_y = clamp01(self.arm_pos * 1.6);
        let tip_x = lerp(rest_x, play_x, swing_x);
        let tip_y = lerp(rest_y, play_y, swing_y);

        // Dark armrest clip on parked side
        p.set(rest_x + 0.3, lerp(piv_y, rest_y, 0.58), pal.arm_dark, true);

        // Rear cylindrical brushed-chrome counterweight & gimbal base pedestal
        let dir_x = tip_x - piv_x;
        let dir_y = tip_y - piv_y;
        let len = (dir_x * dir_x + dir_y * dir_y).sqrt().max(0.5);
        let back_x = piv_x - (dir_x / len) * if top_down { 2.0 } else { 1.1 };
        let back_y = piv_y - (dir_y / len) * if top_down { 1.0 } else { 0.55 };
        p.set(back_x, back_y, pal.arm, true);
        p.set(piv_x, piv_y, pal.arm_dark, true);
        if top_down {
            dot_ring(p, piv_x, piv_y * 2.0, 1.8, pal.arm_hi);
        } else {
            p.set(piv_x + 0.4, piv_y, pal.arm_hi, true);
        }

        // Stylus cue spotlight halo (cast BEFORE crisp headshell dot!)
        let cue_vis = if at_rest {
            d.night * 0.24
        } else {
            lerp(0.18, 0.54, d.night) * (0.72 + work * 0.28)
        };
        if cue_vis > 0.08 {
            soft_orb(
                p,
                tip_x,
                tip_y,
                if top_down { 4.8 } else { 3.2 },
                pal.spot_warm,
                cue_vis,
                true,
            );
        }

        // Sculpted brushed-chrome S-shaped braille arm tube
        let s_amp = if top_down { 1.65 } else { 0.95 };
        let steps = if top_down { 14 } else { 9 };
        let mut prev_x = piv_x;
        let mut prev_y = piv_y * 2.0;
        for si in 1..=steps {
            let f = si as f64 / steps as f64;
            let env = (1.0 - (f - 0.5).abs() * 1.9).max(0.0);
            let s_bend = (f * PI * 2.0).sin() * s_amp * env;
            let nx = lerp(piv_x, tip_x, f) + s_bend;
            let ny = lerp(piv_y, tip_y, f) * 2.0;
            let col = if si > steps - 2 || si % 2 == 0 {
                pal.arm_hi
            } else {
                pal.arm
            };
            dot_line(p, prev_x, prev_y, nx, ny, col);
            prev_x = nx;
            prev_y = ny;
        }

        // Cartridge headshell & glowing stylus cue spotlight pin
        let head_col = if !at_rest && d.night > 0.12 {
            mix(pal.spot_warm, 0xffffff, 0.45)
        } else {
            pal.spindle
        };
        p.dot(tip_x, tip_y * 2.0, head_col);
        p.dot(tip_x - 0.6, tip_y * 2.0 + 0.5, pal.arm_hi);
        if !at_rest && (d.night > 0.14 || work > 0.45) {
            p.lamp(tip_x, tip_y, mix(pal.spot_warm, 0xfff8e4, 0.35));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_vacuum_tube(
        &self,
        p: &mut Painter,
        pal: &Pal,
        cx: f64,
        base_y: f64,
        tw: f64,
        th: f64,
        heat: f64,
        breath: f64,
        night: f64,
    ) {
        if th < 1.2 || tw < 1.2 {
            return;
        }
        let fil_y = base_y - th * 0.48;
        let pulse = clamp01(heat * (0.86 + 0.14 * self.bass) + (1.0 - heat) * 0.16 * breath);

        // Warm cozy orange/cobalt radial bloom spilling onto the slatted wood behind!
        let orb_r = (tw * 2.0 + th * 0.95).clamp(2.4, 11.0);
        let orb_a = lerp(0.10, 0.42, pulse) * lerp(0.70, 1.30, night) * (1.0 - self.k_smoke * 0.35);
        soft_orb(p, cx, fil_y, orb_r, pal.tube_glow, clamp01(orb_a), true);

        // Glass dome envelope (translucent dark rim with tapered top tip)
        let x0 = (cx - tw * 0.5).floor().max(0.0) as usize;
        let x1 = ((cx + tw * 0.5).ceil() as usize).min(p.w);
        let y0 = (base_y - th).floor().max(0.0) as usize;
        let y1 = (base_y.ceil() as usize).min(p.h);
        for y in y0..y1 {
            let fy = ((base_y - (y as f64 + 0.5)) / th.max(0.5)).clamp(0.0, 1.0);
            let half_w = if fy > 0.78 {
                tw * 0.5 * (1.0 - (fy - 0.78) * 2.4).max(0.28)
            } else {
                tw * 0.5
            };
            for x in x0..x1 {
                let dx = (x as f64 + 0.5 - cx).abs();
                if dx <= half_w {
                    let is_left_glint =
                        (x as f64 + 0.5) < cx && dx > half_w * 0.45 && fy > 0.18 && fy < 0.82;
                    let glass_c = if is_left_glint {
                        mix(pal.tube_glass, pal.alu_hi, 0.52)
                    } else {
                        mix(pal.tube_glass, pal.tube_glow, pulse * 0.32)
                    };
                    blend_px(p, x as f64, y as f64, glass_c, 0.76, true);
                }
            }
        }

        // Internal heater filament rod & exempt warm glowing core
        let fil_col = mix(pal.tube_dim, pal.tube_glow, clamp01(pulse * 1.15));
        let core_col = mix(fil_col, pal.tube_core, clamp01(heat * 0.78));
        if th >= 3.2 {
            p.set(cx, base_y - th * 0.65, fil_col, true);
            p.set(cx, base_y - th * 0.32, fil_col, true);
        }
        p.lamp(cx, fil_y, core_col);

        // Specular glass highlight dot on left side of dome
        if tw >= 2.4 && th >= 2.6 {
            p.dot(cx - tw * 0.32, (base_y - th * 0.72) * 2.0, pal.arm_hi);
        }

        // Socket base collar resting on amp chassis
        p.rect(
            cx - tw * 0.52,
            (base_y - 0.6).max(0.0),
            (tw * 1.04).max(1.2),
            0.8,
            pal.amp_trim,
            true,
        );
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
        peak: f64,
        night: f64,
    ) {
        if w < 2.5 || h < 1.8 {
            return;
        }
        p.rect(x, y, w, h, pal.vu_border, true);
        let pad_x = if w >= 5.5 { 0.7 } else { 0.35 };
        let pad_y = if h >= 3.2 { 0.55 } else { 0.25 };
        let ix = x + pad_x;
        let iy = y + pad_y;
        let iw = (w - pad_x * 2.0).max(1.0);
        let ih = (h - pad_y * 2.0).max(0.9);
        p.rect(ix, iy, iw, ih, pal.vu_face, true);

        // Luminous top-center backlit face hotspot
        if iw >= 3.0 && ih >= 2.0 {
            let hx = ix + iw * 0.22;
            let hw = (iw * 0.56).max(1.2);
            p.rect(hx, iy, hw, (ih * 0.55).max(0.8), pal.vu_face_hi, true);
        }
        if night > 0.12 {
            soft_orb(
                p,
                x + w * 0.5,
                y + h * 0.45,
                (w * 0.68).max(2.0),
                pal.vu_face_hi,
                night * 0.28,
                true,
            );
        }

        // Red peak-zone band at upper right inside meter face
        let rz_w = (iw * 0.26).clamp(0.9, 2.6);
        p.rect(
            ix + iw - rz_w,
            iy,
            rz_w,
            (ih * 0.30).clamp(0.6, 1.0),
            pal.vu_peak,
            true,
        );

        // Curved analog dB scale tick marks on roomy meters
        if iw >= 6.0 && ih >= 3.6 {
            let piv_x = ix + iw * 0.5;
            let piv_y = (iy + ih - 0.15) * 2.0;
            let sr = (iw * 0.44).min(ih * 1.45);
            for ti in 0..=4 {
                let a = lerp(PI * 0.80, PI * 0.20, ti as f64 / 4.0);
                p.dot(
                    piv_x + a.cos() * sr,
                    piv_y - a.sin() * sr,
                    if ti == 4 { pal.vu_peak } else { pal.vu_scale },
                );
            }
        }

        // Swinging analog braille needle pivoting at bottom center
        let piv_x = ix + iw * 0.5;
        let piv_y = (iy + ih - 0.15) * 2.0;
        let nr = (iw * 0.46).min(ih * 1.72).max(1.4);
        let ang = lerp(PI * 0.83, PI * 0.16, clamp01(val));
        dot_line(
            p,
            piv_x,
            piv_y,
            piv_x + ang.cos() * nr,
            piv_y - ang.sin() * nr,
            if val > 0.82 {
                pal.vu_peak
            } else {
                pal.vu_needle
            },
        );

        // Tiny red peak-hold LED perched on right bezel corner
        let led_x = (x + w - 0.6).min((p.w.saturating_sub(1)) as f64);
        let led_y = y + 0.2;
        if peak > 0.74 {
            p.lamp(led_x, led_y, pal.vu_peak);
        } else if w >= 5.0 {
            p.set(led_x, led_y, pal.vu_peak_dim, true);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_tube_amp(
        &self,
        p: &mut Painter,
        pal: &Pal,
        ax: f64,
        ay: f64,
        aw: f64,
        ah: f64,
        tube_h: f64,
        d: &PixelDials,
        work: f64,
        at_rest: bool,
        breath: f64,
    ) {
        if aw < 4.0 || ah < 2.2 {
            return;
        }
        let heat = if at_rest {
            0.0
        } else {
            clamp01((0.36 + work * 0.64) * (1.0 - self.k_smoke * 0.35))
        };

        // Twin glowing glass vacuum tubes standing proudly atop the amp chassis!
        if tube_h >= 1.4 {
            let twin_tubes = aw >= 8.5;
            let tw = (aw * if twin_tubes { 0.18 } else { 0.34 }).clamp(1.6, 4.6);
            if twin_tubes {
                self.draw_vacuum_tube(
                    p,
                    pal,
                    ax + aw * 0.28,
                    ay,
                    tw,
                    tube_h,
                    heat,
                    breath,
                    d.night,
                );
                self.draw_vacuum_tube(
                    p,
                    pal,
                    ax + aw * 0.72,
                    ay,
                    tw,
                    tube_h,
                    heat,
                    breath,
                    d.night,
                );
            } else {
                self.draw_vacuum_tube(
                    p,
                    pal,
                    ax + aw * 0.50,
                    ay,
                    tw,
                    tube_h,
                    heat,
                    breath,
                    d.night,
                );
            }
        }

        // Cast shadow under amp
        p.rect(
            ax + 0.4,
            ay + ah,
            (aw - 0.4).max(1.0),
            0.7,
            pal.cred_shadow,
            false,
        );

        // Dark brushed-metal McIntosh-style chassis with gleaming silver top/bottom rails
        p.rect(ax, ay, aw, ah, pal.amp_body, true);
        p.rect(ax, ay, aw, 0.8, pal.amp_trim, true);
        if ah >= 4.0 {
            p.rect(ax, ay + ah - 0.7, aw, 0.7, pal.amp_trim, true);
        }

        // Luminous backlit dual analog VU meter faces
        let has_knobs = ah >= 6.2;
        let vu_y = ay + 0.9;
        let vu_h = (ah - if has_knobs { 2.6 } else { 1.5 }).clamp(1.6, 8.5);
        let pad = if aw >= 12.0 { 1.0 } else { 0.5 };
        if aw >= 11.0 {
            let gap = if aw >= 22.0 { 2.0 } else { 1.0 };
            let mw = ((aw - pad * 2.0 - gap) * 0.5).max(3.0);
            self.draw_vu_meter(
                p,
                pal,
                ax + pad,
                vu_y,
                mw,
                vu_h,
                self.vu_l,
                self.peak_l,
                d.night,
            );
            self.draw_vu_meter(
                p,
                pal,
                ax + pad + mw + gap,
                vu_y,
                mw,
                vu_h,
                self.vu_r,
                self.peak_r,
                d.night,
            );
        } else {
            let mw = (aw - pad * 2.0).max(2.5);
            self.draw_vu_meter(
                p,
                pal,
                ax + pad,
                vu_y,
                mw,
                vu_h,
                (self.vu_l + self.vu_r) * 0.5,
                self.peak_l.max(self.peak_r),
                d.night,
            );
        }

        // Brushed-silver rotary control knobs along lower faceplate
        if has_knobs {
            let ky = ay + ah - 1.4;
            p.set(ax + aw * 0.22, ky, pal.amp_trim, true);
            p.set(ax + aw * 0.78, ky, pal.amp_trim, true);
            // Tiny power pilot dot center
            let pwr_c = if at_rest {
                mix(pal.tube_dim, pal.strobe, 0.4 + 0.4 * breath)
            } else {
                pal.strobe
            };
            p.lamp(ax + aw * 0.50, ky, pwr_c);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_speaker(
        &self,
        p: &mut Painter,
        pal: &Pal,
        sx: f64,
        sy: f64,
        sw: f64,
        sh: f64,
        pulse: f64,
    ) {
        if sw < 4.0 || sh < 4.0 {
            return;
        }
        p.rect(sx, sy, sw, sh, pal.spk_cab, true);
        p.rect(sx, sy, sw, 0.8, pal.walnut_hi, true);
        p.rect(
            sx + 0.7,
            sy + 0.8,
            (sw - 1.4).max(2.0),
            (sh - 1.4).max(2.0),
            pal.spk_baffle,
            true,
        );

        let cx = sx + sw * 0.5;
        let has_tweeter = sh >= 8.5;
        let wy = sy + sh * if has_tweeter { 0.66 } else { 0.54 };
        let wrx = ((sw - 1.8) * 0.44 * (1.0 + pulse * 0.08)).clamp(1.2, 5.0);
        let wry = (wrx * 0.54).clamp(0.8, (sh * 0.28).max(0.8));

        let y0 = (wy - wry - 0.5).floor().max(0.0) as usize;
        let y1 = ((wy + wry + 0.5).ceil() as usize).min(p.h);
        let x0 = (cx - wrx - 0.5).floor().max(0.0) as usize;
        let x1 = ((cx + wrx + 0.5).ceil() as usize).min(p.w);
        for y in y0..y1 {
            let dy = (y as f64 + 0.5 - wy) / wry.max(0.4);
            for x in x0..x1 {
                let dx = (x as f64 + 0.5 - cx) / wrx.max(0.4);
                let r = (dx * dx + dy * dy).sqrt();
                if r <= 1.0 {
                    let c = if r > 0.72 {
                        pal.spk_rim
                    } else if r < 0.30 {
                        mix(pal.spk_rim, pal.alu_hi, 0.25 + pulse * 0.35)
                    } else {
                        mix(pal.spk_cone, pal.spk_rim, pulse * 0.20)
                    };
                    p.set(x as f64, y as f64, c, true);
                }
            }
        }
        if has_tweeter {
            let ty = sy + sh * 0.26;
            p.set(cx, ty, pal.spk_rim, true);
            p.dot(cx, ty * 2.0, pal.alu_rim);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_sound_waves(
        &self,
        p: &mut Painter,
        pal: &Pal,
        ox: f64,
        oy: f64,
        max_r: f64,
        max_y_px: f64,
        work: f64,
        night: f64,
    ) {
        if work <= 0.46 || max_y_px < 1.2 || max_r < 3.0 {
            return;
        }
        let intensity = clamp01((work - 0.46) / 0.54) * (1.0 - self.k_smoke * 0.55);
        let max_dy = max_y_px * 2.0;
        for wi in 0..3 {
            let phase = (self.wave_phase + wi as f64 * 0.333) % 1.0;
            let r = lerp(2.2, max_r, phase);
            let fade = (1.0 - phase) * phase * 3.8 * intensity;
            if fade < 0.14 {
                continue;
            }
            let steps = (r * 2.2).clamp(6.0, 26.0) as usize;
            for k in 0..=steps {
                let a = lerp(-PI * 0.80, -PI * 0.20, k as f64 / steps as f64);
                let dx = ox + a.cos() * r;
                let dy = oy * 2.0 + a.sin() * r * 0.85;
                if dy >= 0.5 && dy < max_dy && dx >= 1.0 && dx < (p.dw as f64 - 1.0) {
                    let bg = p.get(dx, dy * 0.5);
                    let col = mix(bg, pal.wave_col, clamp01(fade * lerp(0.50, 0.78, night)));
                    p.dot(dx, dy, col);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_atmosphere_motes(
        &self,
        p: &mut Painter,
        pal: &Pal,
        x0: f64,
        x1: f64,
        y0: f64,
        y1: f64,
        d: &PixelDials,
    ) {
        if x1 - x0 < 4.0 || y1 - y0 < 1.4 {
            return;
        }
        // 2–3 calm, ultra-slow drifting sunlit/lamplit dust motes (even at idle!)
        let count = if x1 - x0 >= 40.0 { 3 } else { 2 };
        for i in 0..count {
            let fi = i as f64;
            let base_x = hash1(fi * 29.7 + self.seed * 3.1);
            let base_y = hash1(fi * 53.3 + self.seed * 5.7);
            let mx =
                lerp(x0 + 1.0, x1 - 1.0, base_x) + (d.t * 0.022 + fi * 2.1 + self.seed).sin() * 1.8;
            let my = lerp(
                y0 + 0.4,
                y1 - 0.3,
                (base_y + d.t * 0.0018 * (0.7 + fi * 0.2)) % 1.0,
            );
            let tw = 0.5 + 0.5 * (d.t * 0.055 + fi * 2.8).sin();
            if tw > 0.35 && mx >= x0 && mx <= x1 && my >= y0 && my < y1 {
                let bg = p.get(mx, my);
                let mc = mix(bg, pal.wall_glow, (0.35 + 0.35 * d.night) * tw);
                p.dot(mx, my * 2.0, mc);
            }
        }

        // Peak 9–10 tiny golden warmth sparks blooming upward above the deck
        for m in &self.motes {
            let k = clamp01(m.life / m.max_life.max(1.0));
            let mx = lerp(x0 + 2.0, x1 - 2.0, m.x_norm) + (d.t * 0.14 + m.phase).sin() * 1.2;
            let my = y1 - m.rise * (y1 - y0);
            if my >= y0 && my < y1 && mx >= x0 && mx <= x1 {
                p.dot(mx, my * 2.0, mix(pal.wall_glow, pal.spark_col, k));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_companion_spines(
        &self,
        p: &mut Painter,
        pal: &Pal,
        x0: f64,
        y0: f64,
        slot_w: f64,
        slot_h: f64,
        d: &PixelDials,
    ) {
        if self.crew.mates.is_empty() || slot_w < 3.0 || slot_h < 0.8 {
            return;
        }
        let step = (slot_w / 4.0).clamp(0.9, 5.5);
        let thick = (step * 0.68).clamp(0.9, 3.0);
        for m in &self.crew.mates {
            if m.here <= 0.05 {
                continue;
            }
            let sx = x0 + (m.slot % 4) as f64 * step;
            if sx >= p.w as f64 - 0.3 {
                continue;
            }
            let sc = companion_color(m.slot, m.seed);
            let active_pull = if resting(Some(m)) {
                0.0
            } else {
                (0.45 + 0.55 * (d.t * 0.14 + m.seed * TAU).sin())
                    * (slot_h * 0.55).clamp(0.6, 2.6)
                    * m.busy
            };
            let sy = (y0 - active_pull * m.here).max(0.4);
            let sh = (slot_h + active_pull * m.here).clamp(0.9, 6.0) * m.here;
            let spine_col = if failed(Some(m)) {
                mix(sc, pal.dust, 0.72)
            } else if resting(Some(m)) {
                mix(sc, pal.cred_front, 0.38)
            } else {
                sc
            };
            p.rect(sx, sy, thick, sh.max(0.8), spine_col, true);
            // Tiny bright top sleeve pip when working!
            if !resting(Some(m)) && !failed(Some(m)) && !m.waiting {
                p.set(sx, sy, mix(sc, 0xffffff, 0.45), true);
            }
            if m.waiting && beckon(m, d.t) {
                p.lamp(sx, sy, pal.spot_warm);
            } else if finished(Some(m)) {
                p.dot(sx + thick * 0.35, (sy - 0.5).max(0.0) * 2.0, pal.label_hi);
            } else if failed(Some(m)) {
                p.dot(sx + thick * 0.35, (sy - 0.6).max(0.0) * 2.0, pal.dust);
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
        let breath = 0.52 + 0.48 * (d.t * 0.08 + self.seed).sin();
        let strobe_col = if at_rest {
            mix(pal.tube_dim, pal.strobe, 0.42 + 0.48 * breath)
        } else {
            mix(pal.strobe, 0xfff2d2, 0.28 + work * 0.38)
        };

        if d.tall {
            self.render_tall(p, d, &pal, work, at_rest, breath, strobe_col);
        } else {
            self.render_band(p, d, &pal, work, at_rest, breath, strobe_col);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_band(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        work: f64,
        at_rest: bool,
        breath: f64,
        strobe_col: u32,
    ) {
        let w = p.w as f64;
        let h = p.h as f64;

        // Vertical room split: acoustic slatted walnut wall above oiled-walnut credenza
        let cred_h = if h >= 20.0 {
            6.0
        } else if h >= 14.0 {
            4.0
        } else if h >= 8.0 {
            2.0
        } else {
            1.4
        };
        let cred_top = (h - cred_h).max(2.0);
        let cubby_y = (cred_top + if cred_h >= 4.0 { 1.2 } else { 0.8 }).min(h);

        // Panoramic guard (e.g. 120×5 => w=240, h=10): keep core hi-fi cluster sleek & centered!
        let max_cluster = if w <= 24.0 {
            w
        } else {
            (h * 6.8).clamp(24.0, w)
        };
        let is_panoramic = w > max_cluster + 24.0;
        let cx_off = if is_panoramic {
            (w - max_cluster) * 0.5
        } else {
            0.0
        };
        let cw = if is_panoramic { max_cluster } else { w };

        // 1. Warm slatted acoustic walnut wall with listening-lamp vignette
        self.draw_slatted_wall(
            p,
            pal,
            d,
            (cred_top.ceil() as usize).min(p.h),
            w * 0.48,
            (cred_top * 0.26).max(0.8),
            work,
        );

        // 2. Oiled-walnut credenza deck & recessed vinyl cubby below
        self.draw_credenza(p, pal, cred_top, cubby_y);

        // Optional flanking vintage hi-fi speakers & extra leaning jazz sleeves on panoramic banners
        if is_panoramic {
            let spk_w = (h * 0.85).clamp(5.0, 12.0);
            let spk_h = (cred_top * 0.82).clamp(4.0, 12.0);
            let spk_y = (cred_top - spk_h + 0.4).max(0.6);
            let left_wing = cx_off;
            if left_wing >= spk_w + 4.0 {
                self.draw_speaker(
                    p,
                    pal,
                    (left_wing * 0.20).max(2.0),
                    spk_y,
                    spk_w,
                    spk_h,
                    self.bass,
                );
                let rw_x = w - (left_wing * 0.20).max(2.0) - spk_w;
                self.draw_speaker(p, pal, rw_x, spk_y, spk_w, spk_h, self.bass);
            }
            let extra_sw = (h * 0.92).clamp(7.0, 14.0);
            let extra_sh = (extra_sw * 0.52).clamp(3.2, (cred_top - 1.2).max(3.2));
            if left_wing >= spk_w + extra_sw + 10.0 {
                let lx = cx_off - extra_sw - 4.0;
                let rx = cx_off + cw + 4.0;
                self.draw_album_jacket(
                    p,
                    pal,
                    lx,
                    cred_top - extra_sh + 0.2,
                    extra_sw,
                    extra_sh,
                    1,
                );
                self.draw_album_jacket(
                    p,
                    pal,
                    rx,
                    cred_top - extra_sh + 0.2,
                    extra_sw,
                    extra_sh,
                    0,
                );
            }
        }

        // 3. Horizontal layout across active cluster width `cw`
        let has_album = cw >= 46.0 && cred_top >= 4.5;
        let has_amp = cw >= 26.0;
        let has_corner_spk = !is_panoramic && cw >= 72.0 && cred_top >= 8.0;

        let margin = (cw * 0.025).clamp(0.8, 2.5);
        let gap = (cw * 0.024).clamp(0.9, 2.2);

        let alb_w = if has_album {
            (cw * 0.165).clamp(7.5, 15.0)
        } else {
            0.0
        };
        let spk_w = if has_corner_spk {
            (cw * 0.075).clamp(5.0, 9.0)
        } else {
            0.0
        };
        let amp_w = if has_amp {
            if cw >= 34.0 {
                (cw * 0.255).clamp(10.5, 24.0)
            } else {
                (cw * 0.22).clamp(5.5, 8.0)
            }
        } else {
            0.0
        };

        let left_used = margin + if has_album { alb_w + gap } else { 0.0 };
        let right_used = margin
            + if has_amp { amp_w + gap } else { 0.0 }
            + if has_corner_spk {
                spk_w + gap * 0.7
            } else {
                0.0
            };
        let deck_x = cx_off + left_used;
        let deck_w = (cw - left_used - right_used).max(8.0);

        // Turntable vertical geometry resting snugly on credenza top with tiny isolation feet
        let feet_h = if h >= 12.0 { 0.7 } else { 0.0 };
        let deck_h = (cred_top * 0.66).clamp(3.2, (deck_w * 0.42).max(3.2));
        let deck_top = (cred_top - deck_h - feet_h + 0.5).max(0.8);
        let front_h = (deck_h * 0.22).clamp(0.8, 2.8);
        let top_h = (deck_h - front_h).max(2.0);
        let deck_bot = deck_top + deck_h;

        // 4. Open-wall atmosphere: calm dust motes, curving sound-wave arcs (6–10), warm sparks (9–10)
        let wall_clear_y = (deck_top - 0.5).max(0.5);
        self.draw_atmosphere_motes(p, pal, 0.5, w - 0.5, 0.3, wall_clear_y, d);
        self.draw_sound_waves(
            p,
            pal,
            deck_x + deck_w * 0.46,
            deck_top + 0.5,
            (deck_w * 0.55).clamp(4.0, 20.0),
            wall_clear_y,
            work,
            d.night,
        );

        // 5. Leaning "Now Playing" Blue Note / Bauhaus LP jacket on wooden easel (w >= 46)
        if has_album {
            let alb_x = cx_off + margin;
            let alb_h = (alb_w * 0.54).clamp(3.2, (cred_top - 1.2).max(3.2));
            let alb_y = (cred_top - alb_h + 0.3).max(0.6);
            self.draw_album_jacket(p, pal, alb_x, alb_y, alb_w, alb_h, 0);
        }

        // 6. Hero Turntable: shadow, rubber isolation feet, beveled walnut + brushed-silver plinth
        p.rect(
            deck_x + 0.6,
            deck_bot + feet_h * 0.4,
            (deck_w - 0.8).max(2.0),
            0.9,
            pal.cred_shadow,
            false,
        );
        if feet_h > 0.0 {
            let fw = (deck_w * 0.08).clamp(1.2, 2.8);
            p.rect(
                deck_x + 1.2,
                deck_bot - 0.1,
                fw,
                feet_h + 0.3,
                pal.foot_rubber,
                true,
            );
            p.rect(
                deck_x + deck_w - 1.2 - fw,
                deck_bot - 0.1,
                fw,
                feet_h + 0.3,
                pal.foot_rubber,
                true,
            );
        }

        // Walnut outer plinth rim + subtle wood grain
        let ty0 = deck_top.floor().max(0.0) as usize;
        let ty1 = ((deck_top + top_h).ceil() as usize).min(p.h);
        let tx0 = deck_x.floor().max(0.0) as usize;
        let tx1 = ((deck_x + deck_w).ceil() as usize).min(p.w);
        for y in ty0..ty1 {
            for x in tx0..tx1 {
                let g = noise1(x as f64 * 0.22 + y as f64 * 2.3, self.seed + 15.0);
                p.set(
                    x as f64,
                    y as f64,
                    mix(pal.walnut, pal.walnut_hi, g * 0.38),
                    true,
                );
            }
        }
        p.rect(deck_x, deck_top, deck_w, 0.75, pal.walnut_hi, true);

        // Brushed-silver aluminum inset top plate (Technics SL-1200 touch!)
        if deck_w >= 14.0 && top_h >= 3.2 {
            let inset_x = (deck_w * 0.055).clamp(0.8, 1.8);
            let inset_y = (top_h * 0.12).clamp(0.45, 0.95);
            let ax0 = (deck_x + inset_x).floor().max(0.0) as usize;
            let ax1 = ((deck_x + deck_w - inset_x).ceil() as usize).min(p.w);
            let ay0 = (deck_top + inset_y).floor().max(0.0) as usize;
            let ay1 = ((deck_top + top_h - inset_y * 0.7).ceil() as usize).min(p.h);
            for y in ay0..ay1 {
                for x in ax0..ax1 {
                    let brush = noise1(x as f64 * 0.45 + y as f64 * 11.0, self.seed + 71.0);
                    p.set(
                        x as f64,
                        y as f64,
                        mix(pal.alu_top, pal.alu_hi, brush * 0.26),
                        true,
                    );
                }
            }
            p.rect(
                deck_x + inset_x,
                deck_top + inset_y,
                (deck_w - inset_x * 2.0).max(2.0),
                0.55,
                pal.alu_hi,
                true,
            );
        }

        // Front deep walnut fascia & thin brushed aluminum trim strip
        p.rect(
            deck_x,
            deck_top + top_h,
            deck_w,
            front_h,
            pal.walnut_dark,
            true,
        );
        if front_h >= 1.5 {
            p.rect(
                deck_x + 0.6,
                deck_top + top_h,
                (deck_w - 1.2).max(1.0),
                0.55,
                pal.alu_rim,
                true,
            );
        }

        // Tiny pitch slider rail on right deck edge when spacious
        if deck_w >= 26.0 && top_h >= 5.5 {
            let px = deck_x + deck_w - 2.2;
            let py0 = deck_top + top_h * 0.46;
            let py1 = deck_top + top_h * 0.86;
            p.rect(px, py0, 0.8, (py1 - py0).max(1.0), pal.arm_dark, true);
            p.set(px, lerp(py1 - 0.5, py0 + 0.5, work), pal.alu_hi, true);
        }

        // Hero 3/4-perspective elliptical vinyl LP platter
        let rx = (deck_w * 0.39).clamp(3.2, (top_h * 2.15).max(3.6));
        let ry = (top_h * 0.43).clamp(1.1, (rx * 0.36).max(1.1));
        let pcx = deck_x + deck_w * 0.43;
        let pcy = deck_top + top_h * 0.47;
        self.draw_record(p, pal, pcx, pcy, rx, ry, d, work, false);

        // Soft midnight center-label ambient reflection
        if d.night > 0.14 {
            soft_orb(
                p,
                pcx,
                pcy,
                (rx * 0.36).max(2.0),
                pal.label_a,
                d.night * 0.22,
                true,
            );
        }

        // Sculpted brushed-chrome S-shaped tonearm + warm stylus cue spotlight
        let piv_x = (deck_x + deck_w - (deck_w * 0.12).clamp(1.6, 4.6)).min(w - 1.2);
        let piv_y = deck_top + top_h * 0.24;
        let rest_x = piv_x - 0.35;
        let rest_y = deck_top + top_h * 0.84;
        let groove_r = lerp(rx * 0.86, rx * 0.43, self.arm_pos);
        let play_x = pcx + groove_r;
        let play_y = pcy + ry * 0.34;
        self.draw_tonearm(
            p, pal, piv_x, piv_y, rest_x, rest_y, play_x, play_y, d, at_rest, work, false,
        );

        // Front-left glowing warm amber strobe pilot lamp (exempt waiting lamp!)
        let strobe_x = deck_x + (deck_w * 0.09).clamp(1.0, 3.2);
        let strobe_y = (deck_top + top_h + front_h * 0.42).min(h - 0.4);
        p.lamp(strobe_x, strobe_y, strobe_col);
        if d.night > 0.12 {
            soft_orb(p, strobe_x, strobe_y, 2.2, strobe_col, d.night * 0.26, true);
        }
        // Tiny square silver start/stop button beside strobe lamp
        if deck_w >= 20.0 {
            p.set(strobe_x + 2.0, strobe_y, pal.alu_hi, true);
        }

        // 7. McIntosh-style glowing vacuum-tube amp & backlit dual VU meters
        if has_amp {
            let amp_x = deck_x + deck_w + gap;
            let amp_h = (deck_h * 0.72).clamp(2.6, 8.6);
            let amp_y = (cred_top - amp_h + 0.4).max(1.2);
            let tube_h = (amp_y - 0.8).clamp(0.0, (amp_h * 0.68).clamp(1.6, 5.2));
            // Subtle warm oiled-walnut credenza reflection pool beneath backlit tube amp at night
            if d.night > 0.14 {
                soft_orb(
                    p,
                    amp_x + amp_w * 0.5,
                    (cred_top + 0.5).min(h - 0.5),
                    (amp_w * 0.45).max(2.0),
                    pal.tube_glow,
                    d.night * (0.14 + work * 0.16),
                    true,
                );
            }
            self.draw_tube_amp(
                p, pal, amp_x, amp_y, amp_w, amp_h, tube_h, d, work, at_rest, breath,
            );
        }

        // 8. Corner vintage hi-fi speaker enclosure with pulsing woofer cone
        if has_corner_spk {
            let spk_x = deck_x + deck_w + gap + amp_w + gap * 0.7;
            let spk_h = (cred_top * 0.64).clamp(5.0, 13.0);
            let spk_y = (cred_top - spk_h + 0.4).max(0.8);
            self.draw_speaker(p, pal, spk_x, spk_y, spk_w, spk_h, self.bass);
        }

        // 9. Companions: stacked colored LP spines sliding from wooden credenza record slot!
        let rem_h = h - cubby_y;
        if rem_h >= 1.8 && w >= 18.0 {
            let slot_x = cx_off + cw * 0.65;
            let slot_w = (cw * 0.30).clamp(4.0, 22.0);
            let slot_y = cubby_y + 0.7;
            let slot_h = (h - slot_y - if rem_h >= 4.0 { 0.6 } else { 0.0 }).max(1.0);
            self.draw_companion_spines(p, pal, slot_x, slot_y, slot_w, slot_h, d);
        } else if w >= 16.0 {
            let slot_x = if w <= 6.0 {
                1.0
            } else {
                (deck_x + deck_w * 0.56).clamp(1.0, w - 5.0)
            };
            let slot_w = (w - slot_x - 1.0).clamp(3.0, 10.0);
            self.draw_companion_spines(p, pal, slot_x, (h - 1.1).max(0.5), slot_w, 1.0, d);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_tall(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        work: f64,
        at_rest: bool,
        breath: f64,
        strobe_col: u32,
    ) {
        let w = p.w as f64;
        let h = p.h as f64;
        let cx = w * 0.5;

        // Vertical room split: slatted wood upper wall down to lower oiled-walnut credenza
        let cred_top = (h * 0.46).clamp(8.0, (h - 14.0).max(8.0));
        let crate_h = (h * 0.13).clamp(3.5, 13.0);
        let cubby_y = if h <= cred_top + 6.0 {
            h
        } else {
            (h - crate_h).clamp(cred_top + 6.0, h)
        };

        // 1. Acoustic vertical slatted walnut wall with cozy listening-lamp vignette
        self.draw_slatted_wall(
            p,
            pal,
            d,
            (cred_top.ceil() as usize).min(p.h),
            cx,
            (cred_top * 0.24).max(2.0),
            work,
        );
        // Subtle glowing brass wall sconce pip near very top
        if cred_top >= 16.0 {
            p.set(cx - 1.0, 1.5, pal.walnut_hi, true);
            p.set(cx + 1.0, 1.5, pal.walnut_hi, true);
            p.lamp(cx, 2.0, mix(pal.wall_glow, 0xfff6dc, 0.35 * breath));
        }

        // 2. Oiled-walnut credenza surface holding the top-down square deck
        self.draw_credenza(p, pal, cred_top, cubby_y);

        // 3. Upper floating walnut gallery ledge + leaning Blue Note / Bauhaus LP album jacket!
        let has_album_shelf = cred_top >= 22.0 && w >= 18.0;
        let amp_h = (cred_top * 0.24).clamp(4.0, 11.0);
        let amp_y = (cred_top - amp_h - 1.2).max(2.5);
        let tube_h = (cred_top * 0.16).clamp(2.2, 7.2);

        if has_album_shelf {
            let ledge_y = (amp_y - tube_h - 3.2).max(6.0);
            let alb_w = (w * 0.50).clamp(10.0, 26.0);
            let alb_h = (alb_w * 0.52).clamp(4.5, (ledge_y - 2.5).max(4.5));
            let alb_x = cx - alb_w * 0.5;
            let alb_y = (ledge_y - alb_h + 0.2).max(2.0);

            // Dust motes & subtle harmonic sound waves above album shelf
            self.draw_atmosphere_motes(p, pal, 1.0, w - 1.0, 1.0, (alb_y - 0.5).max(1.5), d);
            self.draw_sound_waves(
                p,
                pal,
                cx,
                alb_y + 0.5,
                (w * 0.40).max(5.0),
                alb_y,
                work,
                d.night,
            );

            // Floating walnut shelf rail
            let sw = (alb_w + 6.0).min(w - 2.0);
            p.rect(cx - sw * 0.5, ledge_y, sw, 1.0, pal.cred_hi, true);
            p.rect(
                cx - sw * 0.5,
                ledge_y + 1.0,
                sw,
                0.8,
                pal.cred_shadow,
                false,
            );

            self.draw_album_jacket(p, pal, alb_x, alb_y, alb_w, alb_h, 0);
        } else {
            self.draw_atmosphere_motes(
                p,
                pal,
                1.0,
                w - 1.0,
                0.5,
                (amp_y - tube_h - 0.5).max(1.0),
                d,
            );
        }

        // 4. Twin glowing glass vacuum tubes + wide backlit dual analog VU meter amp bar!
        let amp_w = (w - 6.0).clamp(10.0, 42.0);
        let amp_x = cx - amp_w * 0.5;
        let safe_tube_h = (amp_y - 1.0).clamp(0.0, tube_h);
        self.draw_tube_amp(
            p,
            pal,
            amp_x,
            amp_y,
            amp_w,
            amp_h,
            safe_tube_h,
            d,
            work,
            at_rest,
            breath,
        );

        // 5. Lower Hero Stage: Top-down visually square Technics-style turntable deck!
        let avail_h = (cubby_y - cred_top - 2.0).max(8.0);
        let pad_w = (w - 4.0).clamp(12.0, 46.0);
        let pad_h = (pad_w * 0.62).clamp(8.0, avail_h);
        let px0 = cx - pad_w * 0.5;
        let py0 = cred_top + (avail_h - pad_h) * 0.5 + 0.6;

        // Subtle credenza shadow under turntable
        p.rect(
            px0 + 0.8,
            py0 + pad_h,
            (pad_w - 0.8).max(4.0),
            1.2,
            pal.cred_shadow,
            false,
        );

        // Oiled-walnut outer frame with gentle wood grain
        let y0 = py0.floor().max(0.0) as usize;
        let y1 = ((py0 + pad_h).ceil() as usize).min(p.h);
        let x0 = px0.floor().max(0.0) as usize;
        let x1 = ((px0 + pad_w).ceil() as usize).min(p.w);
        for y in y0..y1 {
            for x in x0..x1 {
                let g = noise1(x as f64 * 0.24 + y as f64 * 1.9, self.seed + 15.0);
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

        // Brushed-silver machined aluminum inset deck plate
        let bx = (pad_w * 0.06).clamp(1.0, 2.2);
        let by = (pad_h * 0.07).clamp(0.8, 1.6);
        let ix0 = (px0 + bx).floor().max(0.0) as usize;
        let ix1 = ((px0 + pad_w - bx).ceil() as usize).min(p.w);
        let iy0 = (py0 + by).floor().max(0.0) as usize;
        let iy1 = ((py0 + pad_h - by).ceil() as usize).min(p.h);
        for y in iy0..iy1 {
            for x in ix0..ix1 {
                let brush = noise1(x as f64 * 0.4 + y as f64 * 9.0, self.seed + 83.0);
                p.set(
                    x as f64,
                    y as f64,
                    mix(pal.alu_top, pal.alu_hi, brush * 0.24),
                    true,
                );
            }
        }

        // Pitch slider fader along right aluminum deck margin
        if pad_w >= 24.0 && pad_h >= 14.0 {
            let fx = px0 + pad_w - bx - 1.6;
            let fy0 = py0 + pad_h * 0.52;
            let fy1 = py0 + pad_h - by - 1.4;
            p.rect(fx, fy0, 0.9, (fy1 - fy0).max(1.5), pal.arm_dark, true);
            p.set(fx, lerp(fy1 - 0.6, fy0 + 0.6, work), pal.alu_hi, true);
        }

        // Visually ROUND spinning glossy LP disc (rx = r_dot, ry = r_dot * 0.5!)
        let r_dot = (pad_w * 0.365).min((pad_h - by * 2.0) * 0.88).max(3.5);
        let lcx = px0 + pad_w * 0.43;
        let lcy = py0 + pad_h * 0.50;
        self.draw_record(p, pal, lcx, lcy, r_dot, r_dot * 0.5, d, work, true);

        // Soft label ambient bloom at midnight
        if d.night > 0.14 {
            soft_orb(p, lcx, lcy, r_dot * 0.36, pal.label_a, d.night * 0.24, true);
        }

        // Sculpted curved S-shaped brushed-chrome tonearm from top-right gimbal pivot
        let piv_x = px0 + pad_w * 0.85;
        let piv_y = py0 + pad_h * 0.24;
        let rest_x = piv_x - 0.4;
        let rest_y = py0 + pad_h * 0.78;
        let play_r = lerp(r_dot * 0.84, r_dot * 0.42, self.arm_pos);
        let play_ang: f64 = 0.42;
        let play_x = lcx + play_ang.cos() * play_r;
        let play_y = lcy + play_ang.sin() * play_r * 0.5;
        self.draw_tonearm(
            p, pal, piv_x, piv_y, rest_x, rest_y, play_x, play_y, d, at_rest, work, true,
        );

        // Front-left strobe turret lamp + square silver start/stop button
        let st_x = px0 + bx + 1.4;
        let st_y = py0 + pad_h - by - 1.2;
        p.lamp(st_x, st_y, strobe_col);
        if d.night > 0.14 {
            soft_orb(p, st_x, st_y, 3.0, strobe_col, d.night * 0.28, true);
        }
        if pad_w >= 20.0 {
            p.rect(st_x + 2.2, st_y - 0.2, 1.8, 1.0, pal.alu_hi, true);
        }

        // 6. Bottom wooden record storage crate with active companion LP spines!
        if cubby_y + 1.5 < h {
            let slot_x = px0 + pad_w * 0.52;
            let slot_w = (pad_w * 0.44).clamp(6.0, 22.0);
            let slot_y = cubby_y + 1.8;
            let slot_h = (h - slot_y - 1.2).clamp(1.8, 7.0);
            self.draw_companion_spines(p, pal, slot_x, slot_y, slot_w, slot_h, d);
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
            // Platter rests completely motionless, tonearm parked neatly on rest, needles at left peg!
            self.rpm = approach(self.rpm, 0.0, 0.07);
            self.arm_pos = approach(self.arm_pos, 0.0, 0.06);
            self.vu_l = approach(self.vu_l, 0.0, 0.14);
            self.vu_r = approach(self.vu_r, 0.0, 0.14);
            self.peak_l = approach(self.peak_l, 0.0, 0.10);
            self.peak_r = approach(self.peak_r, 0.0, 0.10);
            self.bass = approach(self.bass, 0.0, 0.14);
        } else {
            let smoke_drag = 1.0 - self.k_smoke * 0.52;
            let sputter = if self.k_smoke > 0.25 {
                0.84 + 0.16 * (d.t * 0.43 + self.seed).sin()
            } else {
                1.0
            };
            self.rpm = approach(self.rpm, (0.45 + work * 0.55) * smoke_drag * sputter, 0.055);
            self.spin_angle = (self.spin_angle + self.rpm * (0.09 + work * 0.14)) % TAU;

            // Under heavy Smoke crackle, tonearm pauses slightly lifted near outer rim
            let track_prog = 0.22 + (d.t * 0.0020) % 0.66;
            let arm_goal = if self.k_smoke > 0.52 {
                0.12
            } else {
                track_prog
            };
            self.arm_pos = approach(self.arm_pos, arm_goal, 0.05);

            // Stereo analog VU meters dancing organically with jazz groove & swing!
            let groove_l = 0.5 + 0.5 * (d.t * (0.24 + work * 0.18) + self.seed).sin();
            let over_l = 0.5 + 0.5 * (d.t * (0.57 + work * 0.24) + self.seed * 1.7).cos();
            let groove_r = 0.5 + 0.5 * (d.t * (0.27 + work * 0.19) + self.seed * 2.3 + 1.1).cos();
            let over_r = 0.5 + 0.5 * (d.t * (0.51 + work * 0.26) + self.seed * 0.9).sin();
            let target_l = clamp01(
                (0.16 + work * 0.80) * (0.48 + 0.34 * groove_l + 0.18 * over_l) * smoke_drag,
            );
            let target_r = clamp01(
                (0.16 + work * 0.80) * (0.48 + 0.34 * groove_r + 0.18 * over_r) * smoke_drag,
            );
            self.vu_l = approach(self.vu_l, target_l, 0.26);
            self.vu_r = approach(self.vu_r, target_r, 0.26);

            // Peak-hold LED envelopes (fast attack, smooth decay)
            self.peak_l = if self.vu_l > self.peak_l {
                self.vu_l
            } else {
                (self.peak_l - 0.025).max(0.0)
            };
            self.peak_r = if self.vu_r > self.peak_r {
                self.vu_r
            } else {
                (self.peak_r - 0.025).max(0.0)
            };

            // Warm low-end bass pulse for corner speaker cone & subtle tube filament shimmer
            let thump = (d.t * (0.22 + work * 0.16) + self.seed)
                .sin()
                .max(0.0)
                .powi(3);
            self.bass = approach(self.bass, thump * (0.25 + work * 0.75) * smoke_drag, 0.30);

            // Delicate expanding translucent sound-wave arcs (levels 6–10)
            if work > 0.46 {
                self.wave_phase = (self.wave_phase + 0.018 + work * 0.020) % 1.0;
            }
        }

        // High-load spinning groove specular glints
        if !at_rest && work > 0.68 && self.rng.f() < (work - 0.62) * 0.55 && self.sparks.len() < 16
        {
            self.sparks.push(GrooveSpark {
                ang: self.rng.f() * TAU,
                rad: 0.42 + self.rng.f() * 0.42,
                life: 0.55 + self.rng.f() * 0.35,
            });
        }
        for sp in &mut self.sparks {
            sp.life -= 0.045;
        }
        self.sparks.retain(|sp| sp.life > 0.0);

        // Peak 9–10 tiny golden warmth sparks blooming upward above the deck
        if !at_rest && work > 0.78 && self.rng.f() < (work - 0.74) * 0.45 && self.motes.len() < 10 {
            let max_life = 28.0 + self.rng.f() * 22.0;
            self.motes.push(WarmMote {
                x_norm: 0.18 + self.rng.f() * 0.64,
                rise: 0.02,
                vy: 0.014 + self.rng.f() * 0.016,
                phase: self.rng.f() * TAU,
                life: max_life,
                max_life,
            });
        }
        for m in &mut self.motes {
            m.rise += m.vy;
            m.life -= 1.0;
        }
        self.motes.retain(|m| m.life > 0.0 && m.rise <= 1.05);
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
