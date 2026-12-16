//! Synth: vintage-modern analog synthesizer studio deck with lush layered
//! harmonic aurora ribbons on a deep recessed OLED display, tactile backlit
//! control strip (rotary filter/resonance knobs, modulation slider, warm amber
//! power LED, and companion voice pips), and a sleek angled polyphonic
//! keyboard (`C D E F G A B` ivory/ebony layout) framed by brushed anodized
//! aluminum cheeks and warm walnut wooden end-caps. Tall frames unfold into a
//! 3D stacked wavetable mountain terrain receding smoothly above the synth deck.

use std::f64::consts::TAU;

use crate::flow::cells::Cells;
use crate::flow::crew::{beckon, failed, resting, Crew};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, clamp, clamp01, hash1, mix, smoothstep};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, blend_px, companion_color, custom_def, ease_tint, hero_tint,
    lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("synth", 162.0, |seed| Box::new(Synth::new(seed)));

const NUM_NOTES: usize = 36; // 3 full chromatic octaves
const MAX_MOTES: usize = 24;
const WHITE_TO_SEMI: [usize; 7] = [0, 2, 4, 5, 7, 9, 11];
const HAS_SHARP: [bool; 7] = [true, true, false, true, true, true, false];

/// Dreamy vintage analog synth chord progression (includes white & black keys!).
const CHORDS: [[usize; 5]; 5] = [
    [0, 4, 7, 11, 14],   // Cmaj9
    [9, 12, 16, 19, 23], // Am9
    [5, 9, 12, 16, 19],  // Fmaj7
    [5, 8, 12, 15, 19],  // Fm9 (lights G# & D# black keys!)
    [7, 11, 14, 18, 21], // Gmaj9 (lights F# black key!)
];

#[derive(Clone, Copy, Debug)]
struct Mote {
    u: f64,
    v: f64, // 1.0 = bottom of OLED near keyboard, 0.0 = top of OLED
    vu: f64,
    vv: f64,
    life: f64,
    bright: bool,
    color: Option<u32>,
}

#[derive(Debug)]
struct Synth {
    ps: PixelScene,
    seed: f64,
    crew: Crew,
    phase: f64,
    filter_phase: f64,
    terrain_z: f64,
    motion_t: f64,
    amp: f64,
    note_glow: [f64; NUM_NOTES],
    chord_idx: usize,
    arp_idx: usize,
    step_accum: f64,
    motes: Vec<Mote>,
    mote_seq: f64,
    k_smoke: f64,
    k_blue: f64,
}

struct Pal {
    wood_a: u32,
    wood_b: u32,
    wood_hi: u32,
    chassis_hi: u32,
    chassis: u32,
    chassis_dark: u32,
    ctrl_bg: u32,
    knob_body: u32,
    knob_ring: u32,
    knob_ptr: u32,
    glass_center: u32,
    glass_edge: u32,
    glass_lip: u32,
    reticle: u32,
    spec_echo: u32,
    wave_pri: u32,
    wave_hi: u32,
    wave_lo: u32,
    wave_shimmer: u32,
    wave_hot: u32,
    white_top: u32,
    white_face: u32,
    white_seam: u32,
    white_lip: u32,
    black_hi: u32,
    black_body: u32,
    key_glow: u32,
    key_glow_hi: u32,
    led_amber: u32,
    led_amber_dim: u32,
    smoke: u32,
}

impl Synth {
    fn new(seed: f64) -> Self {
        let mut note_glow = [0.0; NUM_NOTES];
        note_glow[12] = 0.26; // Calm tonic middle C resting glow
        Self {
            ps: PixelScene::new(seed),
            seed,
            crew: Crew::new(4, 24.0, 32.0),
            phase: seed * 2.3,
            filter_phase: seed * 1.1,
            terrain_z: seed * 4.7,
            motion_t: 0.0,
            amp: 0.0,
            note_glow,
            chord_idx: ((seed * 17.0) as usize) % CHORDS.len(),
            arp_idx: 0,
            step_accum: 0.0,
            motes: Vec::new(),
            mote_seq: seed * 31.0,
            k_smoke: 0.0,
            k_blue: 0.0,
        }
    }

    fn palette(&self, d: &PixelDials) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let hi_hue = hue.map(|h| shift_hue(h, 36.0));
        let lo_hue = hue.map(|h| shift_hue(h, -32.0));
        let shim_hue = hue.map(|h| shift_hue(h, 18.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;

        // Warm natural honey-walnut end-cheeks in Day; deep espresso walnut in Night
        let wood_a = apply_tints(mix(0x8f592e, 0x26170d, n), s, b, 0x3b3836, 0.78, 0.62);
        let wood_b = apply_tints(mix(0x693e1d, 0x170d07, n), s, b, 0x2b2928, 0.78, 0.64);
        let wood_hi = apply_tints(mix(0xb87a46, 0x3a2415, n), s, b, 0x4e4b48, 0.76, 0.58);

        // Brushed silver-titanium anodized chassis (Day) vs near-black darkroom deck (Night)
        let chassis_hi = apply_tints(
            mix(
                wash_tint(0xd0d5de, hue, 0.20, 0.03),
                wash_tint(0x2d3340, hue, 0.30, 0.04),
                n,
            ),
            s,
            b,
            mix(0x7c8086, 0x24262b, n),
            0.76,
            0.60,
        );
        let chassis = apply_tints(
            mix(
                wash_tint(0xa6adb8, hue, 0.24, 0.04),
                wash_tint(0x181c24, hue, 0.30, 0.04),
                n,
            ),
            s,
            b,
            mix(0x666a70, 0x1a1c20, n),
            0.76,
            0.62,
        );
        let chassis_dark = apply_tints(
            mix(
                wash_tint(0x626975, hue, 0.28, 0.04),
                wash_tint(0x0c0e13, hue, 0.28, 0.03),
                n,
            ),
            s,
            b,
            mix(0x42454a, 0x101215, n),
            0.78,
            0.64,
        );
        let ctrl_bg = apply_tints(
            mix(
                wash_tint(0x3a424f, hue, 0.30, 0.05),
                wash_tint(0x0d1017, hue, 0.34, 0.04),
                n,
            ),
            s,
            b,
            mix(0x34373c, 0x111317, n),
            0.78,
            0.66,
        );
        let knob_body = apply_tints(mix(0x232830, 0x141821, n), s, b, 0x282a2e, 0.72, 0.56);
        let knob_ring = apply_tints(mix(0x7d8594, 0x353c4c, n), s, b, 0x52555b, 0.74, 0.58);

        // Deep satin slate-teal recessed OLED glass (NEVER drab beige paper!)
        let glass_center = apply_tints(
            mix(
                wash_tint(0x132833, hue, 0.84, 0.09),
                wash_tint(0x050e14, hue, 0.78, 0.06),
                n,
            ),
            s,
            b,
            mix(0x2c3035, 0x101216, n),
            0.84,
            0.78,
        );
        let glass_edge = apply_tints(
            mix(
                wash_tint(0x0b1820, lo_hue, 0.82, 0.07),
                wash_tint(0x020609, lo_hue, 0.72, 0.04),
                n,
            ),
            s,
            b,
            mix(0x1f2226, 0x080a0d, n),
            0.84,
            0.80,
        );
        let glass_lip = apply_tints(
            mix(wash_tint(0x081016, hue, 0.65, 0.04), 0x020305, n),
            s,
            b,
            0x14161a,
            0.80,
            0.72,
        );
        let reticle = apply_tints(
            mix(
                wash_tint(0x254856, hue, 0.78, 0.08),
                wash_tint(0x0f2430, hue, 0.74, 0.06),
                n,
            ),
            s,
            b,
            mix(0x45494e, 0x202328, n),
            0.84,
            0.76,
        );
        let spec_echo = apply_tints(
            mix(
                hero_tint(0x1d7564, lo_hue, 0.14),
                hero_tint(0x146358, lo_hue, 0.15),
                n,
            ),
            s,
            b,
            0x3d4146,
            0.86,
            0.80,
        );

        // Luminous velvety multi-tone harmonic wave ribbons (Blue tint = crystalline cobalt/cyan!)
        let wave_pri = if b > 0.01 {
            let nat = hero_tint(0x28eba8, hue, 0.21);
            mix(
                apply_tints(nat, s, 0.0, 0x8d9298, 0.86, 0.0),
                0x2892ff,
                b * 0.92,
            )
        } else {
            apply_tints(hero_tint(0x28eba8, hue, 0.21), s, 0.0, 0x8d9298, 0.86, 0.0)
        };
        let wave_hi = if b > 0.01 {
            let nat = hero_tint(0x2ed6f7, hi_hue, 0.20);
            mix(
                apply_tints(nat, s, 0.0, 0x9aa0a6, 0.86, 0.0),
                0x76ecff,
                b * 0.94,
            )
        } else {
            apply_tints(
                hero_tint(0x2ed6f7, hi_hue, 0.20),
                s,
                0.0,
                0x9aa0a6,
                0.86,
                0.0,
            )
        };
        let wave_lo = if b > 0.01 {
            let nat = hero_tint(0x36c770, lo_hue, 0.19);
            mix(
                apply_tints(nat, s, 0.0, 0x71767c, 0.86, 0.0),
                0x1d54db,
                b * 0.92,
            )
        } else {
            apply_tints(
                hero_tint(0x36c770, lo_hue, 0.19),
                s,
                0.0,
                0x71767c,
                0.86,
                0.0,
            )
        };
        let wave_shimmer = if b > 0.01 {
            mix(0xbef7ff, 0xd8f8ff, b)
        } else {
            apply_tints(
                mix(hero_tint(0x70f8d0, shim_hue, 0.18), 0xffffff, 0.42),
                s,
                0.0,
                0xb0b5ba,
                0.86,
                0.0,
            )
        };
        let wave_hot = if b > 0.01 {
            mix(0xf4fffc, 0xe8fbff, b)
        } else {
            apply_tints(mix(wave_pri, 0xf7fffd, 0.78), s, 0.0, 0xc8ccd0, 0.84, 0.0)
        };
        let knob_ptr = mix(wave_pri, 0xffffff, 0.45);

        // Keyboard ivory/ebony: sunlit crisp ivory (Day) vs dark matte backlit keys (Night)!
        let white_top = apply_tints(
            mix(0xe5e2d9, 0x2c323e, n),
            s,
            b,
            mix(0x9a9c9e, 0x282b30, n),
            0.76,
            0.46,
        );
        let white_face = apply_tints(
            mix(0xf6f3eb, 0x3b4252, n),
            s,
            b,
            mix(0xb0b2b5, 0x32353b, n),
            0.76,
            0.42,
        );
        let white_seam = apply_tints(
            mix(0xbcb8ad, 0x1b2029, n),
            s,
            b,
            mix(0x7e8084, 0x1a1c20, n),
            0.76,
            0.50,
        );
        let white_lip = apply_tints(
            mix(0xd2cec2, 0x232833, n),
            s,
            b,
            mix(0x8e9094, 0x202226, n),
            0.76,
            0.48,
        );
        let black_hi = apply_tints(mix(0x4b5260, 0x1f2430, n), s, b, 0x3c3f45, 0.74, 0.50);
        let black_body = apply_tints(mix(0x1f232b, 0x0b0d12, n), s, b, 0x1f2125, 0.74, 0.54);

        let key_glow = wave_pri;
        let key_glow_hi = mix(wave_hi, 0xffffff, 0.35);

        let led_amber = if b > 0.01 {
            mix(0xffb444, 0x7eeaff, b * 0.86)
        } else {
            apply_tints(mix(0xf48c2c, 0xffbe4a, n), s, 0.0, 0x86827c, 0.78, 0.0)
        };
        let led_amber_dim = if b > 0.01 {
            mix(0x8a5618, 0x286888, b * 0.85)
        } else {
            apply_tints(0x8a551c, s, 0.0, 0x484642, 0.80, 0.0)
        };

        Pal {
            wood_a,
            wood_b,
            wood_hi,
            chassis_hi,
            chassis,
            chassis_dark,
            ctrl_bg,
            knob_body,
            knob_ring,
            knob_ptr,
            glass_center,
            glass_edge,
            glass_lip,
            reticle,
            spec_echo,
            wave_pri,
            wave_hi,
            wave_lo,
            wave_shimmer,
            wave_hot,
            white_top,
            white_face,
            white_seam,
            white_lip,
            black_hi,
            black_body,
            key_glow,
            key_glow_hi,
            led_amber,
            led_amber_dim,
            smoke: mix(0x7c8085, 0x36393f, n),
        }
    }

    /// Smooth harmonic ribbon sample in `-1.0..=1.0` for layer `0..=3` (zero harsh static!).
    fn ribbon_y(&self, u: f64, layer: usize, work: f64, rest: bool) -> f64 {
        let edge_env = smoothstep(0.0, 0.14, u) * smoothstep(0.0, 0.14, 1.0 - u);
        let center_bell = (-(u - 0.5).powi(2) * 18.0).exp();
        let whisper = if rest {
            0.0
        } else {
            center_bell * (self.motion_t * 0.055 + self.seed).sin() * 0.16
        };

        // Subtle warm vinyl/tape pitch-drift wobble under Smoke tint
        let wobble = if self.k_smoke > 0.02 {
            (u * 9.5 + self.motion_t * 0.11 + layer as f64 * 1.4).sin()
                * 0.08
                * self.k_smoke
                * edge_env
        } else {
            0.0
        };
        let smoke_damp = 1.0 - self.k_smoke * 0.58;
        let a = self.amp * smoke_damp;
        if a < 0.015 {
            return if layer == 2 {
                whisper + wobble * 0.5
            } else {
                wobble * 0.3
            };
        }

        // Gentle FM shimmer lift under Blue crystalline pad tint
        let shimmer_mod = if self.k_blue > 0.05 {
            (u * TAU * 4.0 - self.phase * 0.85).sin() * 0.14 * self.k_blue
        } else {
            0.0
        };

        let ph = self.phase;
        let raw = match layer {
            // Layer 0: deep slow rolling bass swell
            0 => {
                let w1 = (u * TAU * lerp(1.0, 1.35, work) + ph * 0.58 + 2.1).sin();
                let w2 = (u * TAU * 0.75 - ph * 0.36).sin() * 0.38;
                (w1 * 0.72 + w2 * 0.28) * 0.78
            }
            // Layer 1: complementary flowing secondary harmonic
            1 => {
                let fm = (u * TAU * 1.0 + ph * 0.42).sin() * (0.35 + work * 0.55);
                let w1 = (u * TAU * lerp(1.35, 2.05, work) - ph * 0.82 + 0.9 + fm).sin();
                let w2 = (u * TAU * 2.5 + ph * 0.55).sin() * 0.24 * work;
                (w1 * 0.82 + w2) * 0.84
            }
            // Layer 2: hero primary silky analog ribbon
            2 => {
                let fm = (u * TAU * 1.25 - ph * 0.48).sin() * (0.25 + work * 0.65);
                let w1 = (u * TAU * lerp(1.15, 1.85, work) + ph + fm).sin();
                let w2 = (u * TAU * 2.75 - ph * 1.12).sin() * 0.28 * smoothstep(0.28, 0.95, work);
                w1 * 0.86 + w2 + shimmer_mod
            }
            // Layer 3: high overtone choir shimmer (levels 8-10)
            _ => {
                let w1 = (u * TAU * 2.6 + ph * 1.28 + 1.57).sin();
                let w2 = (u * TAU * 3.5 - ph * 0.95).sin() * 0.32;
                (w1 * 0.70 + w2 * 0.30 + shimmer_mod) * 0.72
            }
        };
        let shaped = raw * (0.28 + 0.72 * edge_env) * a + whisper * (1.0 - a) + wobble;
        clamp(shaped, -0.96, 0.96)
    }

    /// Companion chromatic note assignment (`0..36`) and glow color when active.
    fn companion_note(&self, slot: usize, busy: f64) -> usize {
        let chord = CHORDS[self.chord_idx % CHORDS.len()];
        let degree = chord[(slot + 1) % chord.len()];
        let oct = if busy > 0.65 && slot % 2 == 1 { 12 } else { 0 };
        (degree + oct) % NUM_NOTES
    }

    fn companion_key_overlay(&self, semi: usize, rest: bool) -> Option<(u32, f64)> {
        if rest {
            return None;
        }
        let target = semi % NUM_NOTES;
        for m in &self.crew.mates {
            if m.here <= 0.1 || resting(Some(m)) || m.leaving || failed(Some(m)) {
                continue;
            }
            let cn = self.companion_note(m.slot, m.busy);
            if cn == target || (cn % 12 == target % 12 && m.busy > 0.82) {
                let strength = (0.52 + 0.44 * m.busy) * m.here;
                return Some((companion_color(m.slot, m.seed), strength));
            }
        }
        None
    }

    fn draw_cheeks(&self, p: &mut Painter, pal: &Pal, wood_w: usize, alum_w: usize) {
        let total = wood_w + alum_w;
        if total == 0 || p.w <= total * 2 {
            return;
        }
        for y in 0..p.h {
            let fy = y as f64 / p.h.max(1) as f64;
            for side in 0..2 {
                for i in 0..total {
                    let x = if side == 0 { i } else { p.w - 1 - i };
                    let col = if i < wood_w {
                        let grain = ((y as f64 * 0.55 + i as f64 * 2.3 + self.seed * 3.0).sin()
                            * 0.5
                            + 0.5)
                            * 0.65;
                        let base = mix(pal.wood_b, pal.wood_a, grain + 0.25);
                        if (side == 0 && i == 0) || (side == 1 && i == wood_w.saturating_sub(1)) {
                            mix(base, pal.wood_hi, 0.45 * (1.0 - fy * 0.35))
                        } else {
                            mix(base, pal.wood_b, fy * 0.22)
                        }
                    } else if i == wood_w && side == 0 {
                        pal.chassis_hi
                    } else if i == total - 1 {
                        pal.chassis_dark
                    } else {
                        pal.chassis
                    };
                    p.set(x as f64, y as f64, col, false);
                }
            }
        }
    }

    fn draw_oled_ribbons(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        x0: usize,
        y0: usize,
        x1: usize,
        y1: usize,
        work: f64,
        rest: bool,
    ) {
        if x1 <= x0 + 1 || y1 <= y0 + 1 {
            return;
        }
        let sw = (x1 - x0) as f64;
        let sh = (y1 - y0) as f64;
        let mid_y = y0 as f64 + sh * 0.50;
        let max_amp = (sh * 0.42).max(1.2);
        let night = d.night;
        let smoke = self.k_smoke;

        // 1. Deep satin recessed OLED glass gradient + faint horizon reference line
        for y in y0..y1 {
            let ny = ((y as f64 + 0.5) - mid_y) / (sh * 0.5).max(1.0);
            let is_top_lip = sh >= 8.0 && y == y0;
            for x in x0..x1 {
                let nx = ((x as f64 + 0.5 - x0 as f64) / sw) * 2.0 - 1.0;
                let vig = clamp01((nx * nx * 0.48 + ny * ny * 0.72) * 0.76);
                let mut bg = if is_top_lip {
                    pal.glass_lip
                } else {
                    mix(pal.glass_center, pal.glass_edge, vig)
                };
                // Subtle delicate horizontal center hairline in the dark glass
                if !is_top_lip && (y as f64 + 0.5 - mid_y).abs() < 0.52 && sh >= 6.0 {
                    bg = mix(bg, pal.reticle, lerp(0.32, 0.24, night));
                }
                p.set(x as f64, y as f64, bg, false);
            }
        }

        // 2. Subtle vertical stereo spectrum reflection echoes behind the ribbons (levels 5-10)
        if work > 0.36 && sh >= 8.0 && !rest {
            let vis = smoothstep(0.36, 0.92, work) * (1.0 - smoke * 0.65);
            let step_x = if sw >= 56.0 { 3 } else { 2 };
            let mut sx = x0 + 1;
            while sx + 1 < x1 {
                let u = (sx - x0) as f64 / sw;
                let env = (1.0 - (u * 2.0 - 1.0).powi(2)).max(0.0);
                let e = (0.45
                    + 0.35 * (u * 11.0 + self.phase * 0.7).sin()
                    + 0.20 * (u * 19.0 - self.phase * 1.1).cos())
                    * env
                    * vis;
                let half_h = e * sh * 0.40;
                if half_h > 0.45 {
                    let top = (mid_y - half_h).floor().max((y0 + 1) as f64) as usize;
                    let bot = ((mid_y + half_h).ceil() as usize).min(y1);
                    for y in top..bot {
                        let dy = ((y as f64 + 0.5) - mid_y).abs() / half_h.max(0.5);
                        let alpha = (1.0 - dy * dy) * lerp(0.20, 0.28, night);
                        add_px(p, sx as f64, y as f64, pal.spec_echo, alpha);
                    }
                }
                sx += step_x;
            }
        }

        // Steady subtle center ambient aura when idle!
        if rest || self.amp < 0.08 {
            let breath = if rest {
                0.65
            } else {
                0.55 + 0.45 * (d.t * 0.055 + self.seed).sin()
            };
            soft_orb(
                p,
                x0 as f64 + sw * 0.5,
                mid_y,
                (sw * 0.24).clamp(2.5, 14.0),
                pal.wave_pri,
                lerp(0.18, 0.32, night) * breath,
                true,
            );
        }

        // 3. Overlapping velvety translucent harmonic ribbon waves (back-to-front!)
        let vis_lo = smoothstep(0.22, 0.72, work) * smoothstep(0.08, 0.35, self.amp);
        let vis_hi = smoothstep(0.06, 0.52, work) * smoothstep(0.05, 0.30, self.amp);
        let vis_shim = smoothstep(0.66, 0.96, work) * (1.0 - smoke * 0.65);

        let layers: [(usize, u32, f64, f64, f64); 4] = [
            (0, pal.wave_lo, vis_lo, lerp(0.32, 0.44, night), 1.35),
            (1, pal.wave_hi, vis_hi, lerp(0.38, 0.52, night), 1.15),
            (2, pal.wave_pri, 1.0, lerp(0.50, 0.66, night), 0.98),
            (3, pal.wave_shimmer, vis_shim, lerp(0.28, 0.42, night), 0.80),
        ];

        // Track up to 2 peak crests on the hero layer for soft additive bloom orbs!
        let mut best_crest_hi = (x0 as f64 + sw * 0.35, mid_y, 0.0f64);
        let mut best_crest_lo = (x0 as f64 + sw * 0.65, mid_y, 0.0f64);

        for x in x0..x1 {
            let u = (x as f64 + 0.5 - x0 as f64) / sw;
            for &(layer, col, vis, fill_str, thick_scale) in &layers {
                if vis <= 0.015 {
                    continue;
                }
                let s_val = self.ribbon_y(u, layer, work, rest);
                let wy = mid_y - s_val * max_amp;
                if layer == 2 {
                    if s_val > best_crest_hi.2 {
                        best_crest_hi = (x as f64 + 0.5, wy, s_val);
                    }
                    if s_val < best_crest_lo.2 {
                        best_crest_lo = (x as f64 + 0.5, wy, s_val);
                    }
                }
                let span = (wy - mid_y).abs();
                let sigma = (0.72 + (sh / 16.0).min(0.65)) * thick_scale;
                let y_lo = (wy.min(mid_y) - sigma * 2.0).floor().max(y0 as f64) as usize;
                let y_hi = ((wy.max(mid_y) + sigma * 2.0).ceil() as usize).min(y1);

                for y in y_lo..y_hi {
                    let py = y as f64 + 0.5;
                    let dist = (py - wy).abs();
                    // Soft translucent vertical ribbon curtain between curve and horizon mid_y
                    let between = py >= wy.min(mid_y) - 0.15 && py <= wy.max(mid_y) + 0.15;
                    if between && span > 0.35 {
                        let k = 1.0 - clamp01(dist / (span + 0.65));
                        let curtain = k * k * fill_str * vis * lerp(0.55, 0.72, night);
                        add_px(p, x as f64, y as f64, col, curtain);
                    }
                    // Anti-aliased silky glowing ridge line right along the wave curve!
                    if dist < sigma * 2.1 {
                        let ridge = (-(dist * dist) / (sigma * sigma * 0.72)).exp() * vis;
                        let line_col = if layer == 2 && dist < 0.58 {
                            let hot_k = if rest {
                                0.32
                            } else {
                                0.48 + work * 0.44 * (1.0 - smoke * 0.6)
                            };
                            mix(col, pal.wave_hot, hot_k)
                        } else if layer == 1 && dist < 0.50 && work > 0.5 {
                            mix(col, pal.wave_hot, 0.35)
                        } else {
                            col
                        };
                        let boost = if layer == 2 && rest {
                            0.64
                        } else {
                            lerp(0.78, 0.96, night)
                        };
                        add_px(p, x as f64, y as f64, line_col, ridge * boost);
                    }
                }
            }
        }

        // 4. Soft luminous bloom orbs around active wave peak crests!
        if self.amp > 0.10 && !rest {
            let orb_r = (sh * 0.36).clamp(1.8, 5.6);
            let orb_a = lerp(0.18, 0.36, night) * self.amp * (1.0 - smoke * 0.65);
            if best_crest_hi.2 > 0.12 {
                soft_orb(
                    p,
                    best_crest_hi.0,
                    best_crest_hi.1,
                    orb_r,
                    pal.wave_hi,
                    orb_a,
                    true,
                );
            }
            if best_crest_lo.2 < -0.12 {
                soft_orb(
                    p,
                    best_crest_lo.0,
                    best_crest_lo.1,
                    orb_r * 0.9,
                    pal.wave_pri,
                    orb_a * 0.9,
                    true,
                );
            }
        }

        // 5. Companion active voice trace orbs drifting smoothly across the glass
        if !rest && sh >= 6.0 {
            for m in &self.crew.mates {
                if m.here <= 0.12 || resting(Some(m)) || m.leaving || failed(Some(m)) {
                    continue;
                }
                let mc = companion_color(m.slot, m.seed);
                let mu = 0.18
                    + 0.64
                        * (0.5
                            + 0.5 * (d.t * (0.032 + m.slot as f64 * 0.009) + m.seed * 8.0).sin());
                let mv = (mu * TAU * (1.5 + m.slot as f64 * 0.5) + self.phase * 0.7 + m.seed * 6.0)
                    .sin()
                    * 0.55
                    * m.busy;
                let mx = x0 as f64 + mu * sw;
                let my = clamp(mid_y - mv * max_amp, y0 as f64 + 1.0, (y1 - 1) as f64);
                soft_orb(p, mx, my, 1.9, mc, lerp(0.28, 0.46, night) * m.here, true);
                p.set(mx, my, mix(mc, 0xffffff, 0.45), true);
            }
        }

        // 6. Floating soft note-glow motes & delicate overtone braille sparkles (safe above keyboard!)
        let braille_safe_y = y1.saturating_sub(2) * 2;
        for mt in &self.motes {
            let mx = x0 as f64 + mt.u * (sw - 1.0);
            let my = y0 as f64 + mt.v * (sh - 1.0);
            let col = mt
                .color
                .unwrap_or(if mt.bright { pal.wave_hot } else { pal.wave_hi });
            let a = clamp01(mt.life * (1.0 - smoke * 0.55));
            if mt.bright && sh >= 10.0 && my * 2.0 < braille_safe_y as f64 && work > 0.58 {
                p.dot(mx, my * 2.0, mix(pal.glass_center, col, a));
            } else {
                add_px(p, mx, my, col, a * lerp(0.32, 0.54, night));
            }
        }

        // 7. Gentle dusty vinyl/tape haze across the OLED glass under Smoke tint
        if smoke > 0.05 {
            for y in y0..y1 {
                for x in x0..x1 {
                    let h = 0.5
                        + 0.5 * (x as f64 * 0.14 + y as f64 * 0.28 - self.motion_t * 0.025).sin();
                    blend_px(
                        p,
                        x as f64,
                        y as f64,
                        pal.smoke,
                        clamp(smoke * (0.16 + 0.14 * h), 0.0, 0.48),
                        false,
                    );
                }
            }
        }
    }

    fn draw_control_strip(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        x0: usize,
        y0: usize,
        x1: usize,
        y1: usize,
        work: f64,
        rest: bool,
    ) {
        if x1 <= x0 + 6 || y1 <= y0 {
            return;
        }
        let cw = x1 - x0;
        let ch = y1 - y0;

        // Recessed dark anodized aluminum control strip with subtle light spill in Night peak
        for y in y0..y1 {
            let base = if y == y0 && ch >= 3 {
                pal.chassis_dark
            } else if y + 1 == y1 && ch >= 3 {
                mix(pal.ctrl_bg, pal.chassis_dark, 0.45)
            } else {
                pal.ctrl_bg
            };
            for x in x0..x1 {
                p.set(x as f64, y as f64, base, false);
            }
        }
        if work > 0.45 && !rest {
            let spill = (work - 0.45) * lerp(0.16, 0.42, d.night);
            for x in x0..x1 {
                let u = (x - x0) as f64 / cw.max(1) as f64;
                let bell = (1.0 - (u * 2.0 - 1.0).powi(2)).max(0.0);
                add_px(p, x as f64, y0 as f64, pal.wave_pri, spill * bell);
            }
        }

        let mid_y = y0 + ch / 2;

        // Warm amber analog power/tube LED (`p.lamp` exempt from sepia waiting!)
        let breath = if rest {
            0.68
        } else {
            0.85 + 0.15 * (d.t * 0.25).sin()
        };
        let pwr_col = mix(pal.led_amber_dim, pal.led_amber, breath);
        p.lamp((x0 + 1) as f64, mid_y as f64, pwr_col);

        // Delicate tempo sync pip next to power LED
        if cw >= 28 {
            let beat = !rest && ((d.t * (0.14 + work * 0.22)) as usize) % 2 == 0;
            let sc = if beat { pal.wave_hi } else { pal.chassis_dark };
            p.set((x0 + 3) as f64, mid_y as f64, sc, beat);
        }

        // Tactile rotary filter / resonance / envelope knobs!
        let n_knobs = if cw >= 62 {
            4
        } else if cw >= 34 {
            3
        } else {
            2
        };
        let knob_start = x0 + if cw >= 62 { 7 } else { 6 };
        let knob_gap = if cw >= 62 { 5 } else { 4 };
        for ki in 0..n_knobs {
            let kx = knob_start + ki * knob_gap;
            if kx + 2 >= x1.saturating_sub(10) {
                break;
            }
            let ang = self.filter_phase * (0.45 + ki as f64 * 0.17) + ki as f64 * 1.1;
            let ptr_right = ang.cos() >= 0.0;
            let ptr_up = ang.sin() <= 0.0;
            if ch >= 3 {
                // Crisp 2x2 gleaming rotary metallic knob with orbiting bright pointer dot
                let ky = y0 + 1;
                p.set(kx as f64, ky as f64, pal.knob_ring, true);
                p.set((kx + 1) as f64, ky as f64, pal.knob_body, true);
                p.set(kx as f64, (ky + 1) as f64, pal.knob_body, true);
                p.set((kx + 1) as f64, (ky + 1) as f64, pal.knob_ring, true);
                let px = kx + usize::from(ptr_right);
                let py = ky + usize::from(!ptr_up);
                p.set(px as f64, py as f64, pal.knob_ptr, true);
            } else {
                p.set(kx as f64, mid_y as f64, pal.knob_ring, true);
                p.set(
                    (kx + 1) as f64,
                    mid_y as f64,
                    if ptr_right {
                        pal.knob_ptr
                    } else {
                        pal.knob_body
                    },
                    true,
                );
            }
        }

        // Companion 4-voice status LED strip on far right
        let mates_x0 = x1.saturating_sub(9);
        for slot in 0..4 {
            let lx = mates_x0 + slot * 2;
            if lx >= x1.saturating_sub(1) {
                continue;
            }
            if let Some(m) = self.crew.in_slot(slot) {
                if m.waiting && beckon(m, d.t) {
                    p.lamp(lx as f64, mid_y as f64, 0xffe258);
                } else if failed(Some(m)) {
                    p.set(lx as f64, mid_y as f64, 0x4c5057, true);
                } else if resting(Some(m)) || rest {
                    p.set(lx as f64, mid_y as f64, pal.led_amber_dim, true);
                } else {
                    let mc = companion_color(slot, m.seed);
                    p.set(lx as f64, mid_y as f64, mc, true);
                    if d.night > 0.35 {
                        add_px(p, lx as f64, mid_y as f64, mc, 0.35);
                    }
                }
            } else {
                p.set(lx as f64, mid_y as f64, pal.chassis_dark, false);
            }
        }

        // Delicate sliding horizontal modulation / filter-cutoff LED bar between knobs & voice LEDs
        let bar_l = knob_start + n_knobs * knob_gap + 2;
        let bar_r = mates_x0.saturating_sub(3);
        if bar_r > bar_l + 4 {
            let bw = (bar_r - bar_l) as f64;
            let mod_val = if rest {
                0.10
            } else {
                clamp01(0.18 + work * 0.68 + 0.14 * (self.filter_phase * 0.65).sin())
            };
            let thumb = bar_l + ((mod_val * (bw - 1.0)).round() as usize).min(bar_r - bar_l - 1);
            for x in bar_l..bar_r {
                let u = (x - bar_l) as f64 / bw.max(1.0);
                let col = if x == thumb {
                    pal.wave_hot
                } else if x < thumb {
                    mix(pal.wave_lo, pal.wave_hi, u)
                } else {
                    pal.glass_lip
                };
                p.set(x as f64, mid_y as f64, col, x <= thumb);
            }
        }
    }

    fn draw_keyboard(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        x0: usize,
        y0: usize,
        x1: usize,
        y1: usize,
        work: f64,
        rest: bool,
    ) {
        if x1 <= x0 + 2 || y1 <= y0 {
            return;
        }
        let kw = x1 - x0;
        let kh = y1 - y0;
        let pitch: usize = if kw >= 68 {
            4
        } else if kw >= 26 {
            3
        } else {
            2
        };
        let n_white = (kw / pitch).max(1);
        let used_w = n_white * pitch;
        let pad_l = (kw - used_w) / 2;
        let kx0 = x0 + pad_l;
        let kx1 = kx0 + used_w;

        // Recessed dark keybed gutter flanking left/right margins
        for y in y0..y1 {
            for x in x0..kx0 {
                p.set(x as f64, y as f64, pal.chassis_dark, false);
            }
            for x in kx1..x1 {
                p.set(x as f64, y as f64, pal.chassis_dark, false);
            }
        }

        let black_h = if kh >= 9 {
            5
        } else if kh >= 6 {
            3
        } else if kh >= 4 {
            2
        } else {
            1
        };

        // Pass 1: crisp sunlit ivory (or darkroom matte) white keys with backlit note glow!
        for k in 0..n_white {
            let deg = k % 7;
            let semi = ((k / 7) * 12 + WHITE_TO_SEMI[deg]) % NUM_NOTES;
            let base_glow = self.note_glow[semi];
            let mate = self.companion_key_overlay(semi, rest);
            let (glow_col, glow_k) = match mate {
                Some((mc, ms)) => (mc, ms.max(base_glow)),
                None => (
                    if k % 3 == 0 {
                        pal.key_glow_hi
                    } else {
                        pal.key_glow
                    },
                    base_glow,
                ),
            };
            let pressed = glow_k > 0.24 && !rest;
            // Subtle warm OLED reflection washing upper white keytops at high peak
            let ambient_spill = if !rest && work > 0.55 {
                (work - 0.55) * lerp(0.10, 0.28, d.night)
            } else {
                0.0
            };

            let x_start = kx0 + k * pitch;
            for dx in 0..pitch {
                let x = x_start + dx;
                let is_seam = pitch >= 3 && dx + 1 == pitch;
                for dy in 0..kh {
                    let y = y0 + dy;
                    let mut col = if is_seam {
                        pal.white_seam
                    } else if dy == 0 && kh >= 4 {
                        pal.white_top
                    } else if dy + 1 == kh && kh >= 3 {
                        if pressed {
                            mix(pal.white_seam, glow_col, clamp01(glow_k * 0.55))
                        } else {
                            pal.white_lip
                        }
                    } else {
                        pal.white_face
                    };
                    if ambient_spill > 0.01 && dy <= 1 {
                        col = mix(col, pal.wave_pri, ambient_spill * (1.0 - dy as f64 * 0.45));
                    }
                    if glow_k > 0.03 {
                        let v_fade = if kh >= 3 {
                            lerp(1.0, 0.66, dy as f64 / (kh - 1) as f64)
                        } else {
                            1.0
                        };
                        let strength = clamp01(glow_k * v_fade * lerp(0.84, 0.96, d.night));
                        let target = if is_seam {
                            mix(glow_col, pal.chassis_dark, 0.35)
                        } else {
                            glow_col
                        };
                        col = mix(col, target, strength);
                    }
                    p.set(
                        x as f64,
                        y as f64,
                        col,
                        glow_k > 0.18 || (kh == 2 && !is_seam),
                    );
                }
            }

            // Soft backlit night halo spilling gently onto dark neighbor keys & control bezel!
            if d.night > 0.35 && glow_k > 0.35 && !rest {
                let cx = x_start as f64 + (pitch as f64 - 1.0) * 0.5;
                if y0 > 0 {
                    add_px(p, cx, (y0 - 1) as f64, glow_col, glow_k * d.night * 0.30);
                }
            }
        }

        // Pass 2: ebony black sharp/flat keys (`2-3-2-3` iconic piano rhythm!)
        for k in 0..n_white {
            let deg = k % 7;
            if !HAS_SHARP[deg] || k + 1 >= n_white {
                continue;
            }
            let semi = ((k / 7) * 12 + WHITE_TO_SEMI[deg] + 1) % NUM_NOTES;
            let base_glow = self.note_glow[semi];
            let mate = self.companion_key_overlay(semi, rest);
            let (glow_col, glow_k) = match mate {
                Some((mc, ms)) => (mc, ms.max(base_glow)),
                None => (pal.key_glow_hi, base_glow),
            };

            let (bx0, bw) = match pitch {
                4 => (kx0 + k * 4 + 2, 2),
                3 => (kx0 + k * 3 + 2, 1),
                _ => (kx0 + k * 2 + 1, 1),
            };
            for dy in 0..black_h.min(kh) {
                let y = y0 + dy;
                for dx in 0..bw {
                    let x = bx0 + dx;
                    if x >= kx1 {
                        continue;
                    }
                    let mut col = if dy == 0 && black_h >= 2 {
                        pal.black_hi
                    } else {
                        pal.black_body
                    };
                    if glow_k > 0.06 {
                        let k_lit = clamp01(glow_k * lerp(0.82, 0.96, d.night));
                        col = mix(col, glow_col, k_lit);
                    }
                    p.set(x as f64, y as f64, col, true);
                }
            }
        }
    }

    fn render_band(&self, p: &mut Painter, d: &PixelDials, pal: &Pal, work: f64, rest: bool) {
        let w = p.w;
        let h = p.h;
        // Warm walnut wooden end-caps on wide frames (`w >= 40`); sleek anodized cheeks below!
        let (wood_w, alum_w) = if w >= 120 {
            (4, 2)
        } else if w >= 68 {
            (3, 1)
        } else if w >= 40 {
            (2, 1)
        } else if w >= 20 {
            (0, 1)
        } else {
            (0, 0)
        };
        let side_w = wood_w + alum_w;
        let in_l = side_w.min(w / 4);
        let in_r = w.saturating_sub(in_l).max(in_l + 2).min(w);

        self.draw_cheeks(p, pal, wood_w, alum_w);

        // Vertical deck layout: crisp anodized bezel -> glowing OLED -> backlit control strip -> keys
        let top_bezel = if h >= 12 { 1 } else { 0 };
        let kb_h = if h >= 22 {
            6
        } else if h >= 10 {
            4
        } else {
            2.min(h.saturating_sub(2))
        };
        let ctrl_h = if h >= 20 {
            3
        } else if h >= 12 {
            2
        } else {
            0
        };
        let kb_t = h.saturating_sub(kb_h);
        let ctrl_t = kb_t.saturating_sub(ctrl_h);
        let oled_t = top_bezel.min(ctrl_t);

        // Top brushed silver-titanium / darkroom anodized header lip
        for y in 0..oled_t {
            for x in in_l..in_r {
                p.set(x as f64, y as f64, pal.chassis_hi, false);
            }
        }

        // Hero glowing layered harmonic OLED screen
        self.draw_oled_ribbons(p, d, pal, in_l, oled_t, in_r, ctrl_t, work, rest);

        // Thin backlit hardware control strip (knobs, power lamp, mod slider, companion voice LEDs)
        if ctrl_h > 0 {
            self.draw_control_strip(p, d, pal, in_l, ctrl_t, in_r, kb_t, work, rest);
        } else if ctrl_t > oled_t + 1 {
            // Compact frame power lamp (`p.lamp`) + tiny companion voice pips along OLED lower corner
            let ly = (ctrl_t - 1) as f64;
            let breath = if rest { 0.68 } else { 0.90 };
            p.lamp(
                (in_l + 1) as f64,
                ly,
                mix(pal.led_amber_dim, pal.led_amber, breath),
            );
            if in_r > in_l + 14 {
                for m in &self.crew.mates {
                    let slot = m.slot.min(3);
                    let lx = in_r.saturating_sub(2 + (3 - slot) * 2);
                    if lx > in_l + 3 {
                        if m.waiting && beckon(m, d.t) {
                            p.lamp(lx as f64, ly, 0xffe258);
                        } else if failed(Some(m)) {
                            p.set(lx as f64, ly, 0x4c5057, true);
                        } else if !resting(Some(m)) && !rest {
                            p.set(lx as f64, ly, companion_color(slot, m.seed), true);
                        }
                    }
                }
            }
        }

        // Sleek angled polyphonic synthesizer keyboard
        self.draw_keyboard(p, d, pal, in_l, kb_t, in_r, h, work, rest);
    }

    fn render_tall(&self, p: &mut Painter, d: &PixelDials, pal: &Pal, work: f64, rest: bool) {
        let w = p.w;
        let h = p.h;
        let (wood_w, alum_w) = if w >= 40 {
            (2, 1)
        } else if w >= 20 {
            (0, 1)
        } else {
            (0, 0)
        };
        let in_l = (wood_w + alum_w).min(w / 4);
        let in_r = w.saturating_sub(in_l).max(in_l + 2).min(w);
        let sw = (in_r - in_l) as f64;

        self.draw_cheeks(p, pal, wood_w, alum_w);

        let top_h = if h >= 20 { 2 } else { 1 };
        let kb_h = (h / 10).clamp(3, 10).min(h.saturating_sub(8).max(2));
        let ctrl_h = if h >= 36 {
            8
        } else if h >= 22 {
            4
        } else {
            2
        };
        let kb_t = h.saturating_sub(kb_h);
        let ctrl_t = kb_t.saturating_sub(ctrl_h);
        let sky_t = top_h.min(ctrl_t);
        let screen_h = ctrl_t.saturating_sub(sky_t).max(2);

        // Top brushed metallic header
        for y in 0..sky_t {
            let c = if y == 0 {
                pal.chassis_hi
            } else {
                pal.chassis_dark
            };
            for x in in_l..in_r {
                p.set(x as f64, y as f64, c, false);
            }
        }

        // Deep glass background gradient for the 3D stacked wavetable terrain
        for y in sky_t..ctrl_t {
            let fy = (y - sky_t) as f64 / screen_h as f64;
            let bg = mix(pal.glass_edge, pal.glass_center, clamp01(fy * 1.15));
            for x in in_l..in_r {
                p.set(x as f64, y as f64, bg, false);
            }
        }

        // Soft upper horizon aurora glow behind the distant wavetable peaks
        let horizon_y = sky_t as f64 + screen_h as f64 * 0.16;
        let aura_a = if rest {
            lerp(0.14, 0.24, d.night) * 0.72
        } else {
            lerp(0.22, 0.42, d.night) * (0.4 + work * 0.6) * (1.0 - self.k_smoke * 0.65)
        };
        soft_orb(
            p,
            in_l as f64 + sw * 0.5,
            horizon_y,
            (sw * 0.45).clamp(4.0, 20.0),
            pal.wave_hi,
            aura_a,
            true,
        );

        // 18 silky stacked 3D wavetable mountain ridges (Joy Division / Korg Modwave aesthetic!)
        let n_ridges: usize = if screen_h >= 60 {
            18
        } else if screen_h >= 30 {
            12
        } else {
            6
        };
        let top_base = sky_t as f64 + (screen_h as f64 * 0.12).max(2.0);
        let bot_base = (ctrl_t as f64 - 2.0).max(top_base);
        let smoke_damp = 1.0 - self.k_smoke * 0.56;
        let max_ridge_h = (screen_h as f64 / n_ridges as f64) * lerp(1.9, 2.7, work);

        for r in 0..n_ridges {
            let depth = if n_ridges > 1 {
                r as f64 / (n_ridges - 1) as f64
            } else {
                1.0
            };
            // Perspective vertical spacing: denser in the far distance, deeper in front!
            let base_y = lerp(top_base, bot_base, depth.powf(1.26));
            let row_z = self.terrain_z - depth * 5.4;

            // Harmonious two-tone crest color advancing smoothly from far lo_hue -> pri -> hi_hue
            let crest_base = if depth < 0.5 {
                mix(pal.wave_lo, pal.wave_pri, depth * 2.0)
            } else {
                mix(pal.wave_pri, pal.wave_hi, (depth - 0.5) * 2.0)
            };
            let crest_col = mix(
                pal.reticle,
                crest_base,
                clamp01(0.32 + depth * 0.68) * if rest { 0.62 } else { 1.0 },
            );
            let fill_top = mix(
                pal.glass_edge,
                crest_base,
                (0.14 + depth * 0.24) * if rest { 0.5 } else { 0.85 },
            );
            let fill_bot = mix(pal.glass_edge, pal.glass_center, depth * 0.45);
            let occlude_bot =
                ((base_y + (screen_h as f64 / n_ridges as f64) * 1.45).ceil() as usize).min(ctrl_t);

            for x in in_l..in_r {
                let u = (x as f64 + 0.5 - in_l as f64) / sw;
                // Smooth Gaussian center-mountain silhouette fading cleanly flat to the side edges
                let mtn_env = (-(u - 0.5).powi(2) * 11.5).exp();
                let side_fade = smoothstep(0.0, 0.12, u) * smoothstep(0.0, 0.12, 1.0 - u);

                let breath = (self.motion_t * 0.05 + depth * 2.4 + self.seed).sin() * 0.5 + 0.5;
                let w_idle = (0.12 + 0.10 * breath) * mtn_env;

                let p1 = (-(u - (0.36 + 0.14 * (row_z * 0.42).sin())).powi(2) * 32.0).exp();
                let p2 = (-(u - (0.64 + 0.14 * (row_z * 0.55 + 1.4).cos())).powi(2) * 36.0).exp();
                let swell = 0.5 + 0.5 * (u * TAU * 1.8 + row_z * 0.72).sin();
                let wobble = if self.k_smoke > 0.04 {
                    (u * 10.0 + self.motion_t * 0.1 + r as f64).sin() * 0.08 * self.k_smoke
                } else {
                    0.0
                };
                let w_active = (p1 * 0.62 + p2 * 0.58 + swell * mtn_env * 0.42)
                    * (0.35 + 0.65 * mtn_env)
                    * (0.45 + 0.55 * depth)
                    * self.amp
                    * smoke_damp;

                let elev = ((w_idle * (1.0 - self.amp) + w_active + wobble) * side_fade).max(0.0);
                let ridge_y = (base_y - elev * max_ridge_h).max(sky_t as f64 + 0.5);
                let y_start = ridge_y.floor().max(sky_t as f64) as usize;

                // Painter's occlusion shaded slope down below the ridge curve
                let slope_span = (occlude_bot as f64 - ridge_y).max(1.0);
                for y in y_start..occlude_bot {
                    let dy = (y as f64 + 0.5 - ridge_y).max(0.0);
                    let frac = clamp01(dy / slope_span);
                    let shade = mix(fill_top, fill_bot, frac.sqrt());
                    p.set(x as f64, y as f64, shade, false);
                }

                // Silky glowing anti-aliased ridge crest highlight
                let hot_k = if !rest && depth > 0.62 && elev > 0.42 {
                    clamp01((elev - 0.42) * 1.4 * work * (1.0 - self.k_smoke * 0.6))
                } else {
                    0.0
                };
                let top_c = mix(crest_col, pal.wave_hot, hot_k * 0.78);
                p.set(x as f64, ridge_y, top_c, depth > 0.35 || elev > 0.35);
                if d.night > 0.25 && !rest && (depth > 0.4 || elev > 0.3) {
                    add_px(
                        p,
                        x as f64,
                        ridge_y,
                        crest_base,
                        d.night * 0.28 * (0.4 + elev),
                    );
                }
            }
        }

        // Delicate overtone braille sparkles floating in the open dark sky above far horizon
        if !rest && work > 0.45 && screen_h >= 24 {
            let n_sp = ((work * 14.0) as usize).clamp(3, 14);
            let sky_lim_dy = ((top_base - 1.5).max(sky_t as f64 + 1.0) * 2.0) as usize;
            for i in 0..n_sp {
                let fi = i as f64;
                let sx = in_l as f64 + hash1(fi * 41.3 + self.seed) * sw;
                let sy = (sky_t * 2) as f64
                    + (hash1(fi * 73.7 + self.seed * 2.0) - d.t * 0.012).rem_euclid(1.0)
                        * sky_lim_dy.saturating_sub(sky_t * 2).max(2) as f64;
                let tw = 0.4 + 0.6 * (d.t * 0.09 + fi * 1.9).sin();
                p.dot(sx, sy, mix(pal.glass_edge, pal.wave_hot, tw * work));
            }
        }

        // Active companion voice trace orbs gliding across midground ridges
        if !rest {
            for m in &self.crew.mates {
                if m.here <= 0.12 || resting(Some(m)) || m.leaving || failed(Some(m)) {
                    continue;
                }
                let mc = companion_color(m.slot, m.seed);
                let mu = 0.20 + 0.60 * (0.5 + 0.5 * (d.t * 0.03 + m.seed * 7.0).sin());
                let my = lerp(top_base + 4.0, bot_base - 4.0, 0.28 + m.slot as f64 * 0.16);
                let mx = in_l as f64 + mu * sw;
                soft_orb(p, mx, my, 2.2, mc, lerp(0.30, 0.50, d.night) * m.here, true);
                p.set(mx, my, mix(mc, 0xffffff, 0.45), true);
            }
        }

        // Subtle smoky haze in Smoke tint
        if self.k_smoke > 0.05 {
            for y in sky_t..ctrl_t {
                for x in in_l..in_r {
                    let h_w = 0.5
                        + 0.5 * (x as f64 * 0.16 + y as f64 * 0.18 - self.motion_t * 0.025).sin();
                    blend_px(
                        p,
                        x as f64,
                        y as f64,
                        pal.smoke,
                        clamp(self.k_smoke * (0.16 + 0.14 * h_w), 0.0, 0.46),
                        false,
                    );
                }
            }
        }

        // Glowing synth control deck (stacked 2-row studio panel when `ctrl_h >= 7`)
        if ctrl_h >= 7 {
            for y in ctrl_t..kb_t {
                let c = if y == ctrl_t {
                    pal.chassis_hi
                } else if y + 1 == kb_t {
                    pal.chassis_dark
                } else {
                    pal.ctrl_bg
                };
                for x in in_l..in_r {
                    p.set(x as f64, y as f64, c, false);
                }
            }
            let r_top = ctrl_t + 2;
            let breath = if rest { 0.68 } else { 0.90 };
            p.lamp(
                (in_l + 2) as f64,
                r_top as f64,
                mix(pal.led_amber_dim, pal.led_amber, breath),
            );

            // 3 crisp 2x2 rotary knobs across upper panel row
            for ki in 0..3 {
                let kx = in_l + 9 + ki * 9;
                if kx + 2 >= in_r {
                    break;
                }
                let ang = self.filter_phase * (0.48 + ki as f64 * 0.19) + ki as f64 * 1.2;
                p.set(kx as f64, r_top as f64, pal.knob_ring, true);
                p.set((kx + 1) as f64, r_top as f64, pal.knob_body, true);
                p.set(kx as f64, (r_top + 1) as f64, pal.knob_body, true);
                p.set((kx + 1) as f64, (r_top + 1) as f64, pal.knob_ring, true);
                let px = kx + usize::from(ang.cos() >= 0.0);
                let py = r_top + usize::from(ang.sin() > 0.0);
                p.set(px as f64, py as f64, pal.knob_ptr, true);
            }

            // Lower panel row: smooth backlit modulation slider + 4 companion voice LEDs
            let r_bot = ctrl_t + 5;
            let mates_x0 = in_r.saturating_sub(10);
            let bar_l = in_l + 2;
            let bar_r = mates_x0.saturating_sub(3);
            if bar_r > bar_l + 4 {
                let bw = (bar_r - bar_l) as f64;
                let mv = if rest {
                    0.12
                } else {
                    clamp01(0.20 + work * 0.66 + 0.14 * (self.filter_phase * 0.65).sin())
                };
                let thumb = bar_l + ((mv * (bw - 1.0)).round() as usize).min(bar_r - bar_l - 1);
                for x in bar_l..bar_r {
                    let u = (x - bar_l) as f64 / bw.max(1.0);
                    let c = if x == thumb {
                        pal.wave_hot
                    } else if x < thumb {
                        mix(pal.wave_lo, pal.wave_hi, u)
                    } else {
                        pal.glass_lip
                    };
                    p.set(x as f64, r_bot as f64, c, x <= thumb);
                }
            }
            for slot in 0..4 {
                let lx = mates_x0 + slot * 2;
                if lx >= in_r.saturating_sub(1) {
                    continue;
                }
                if let Some(m) = self.crew.in_slot(slot) {
                    if m.waiting && beckon(m, d.t) {
                        p.lamp(lx as f64, r_bot as f64, 0xffe258);
                    } else if failed(Some(m)) {
                        p.set(lx as f64, r_bot as f64, 0x4c5057, true);
                    } else if resting(Some(m)) || rest {
                        p.set(lx as f64, r_bot as f64, pal.led_amber_dim, true);
                    } else {
                        p.set(lx as f64, r_bot as f64, companion_color(slot, m.seed), true);
                    }
                } else {
                    p.set(lx as f64, r_bot as f64, pal.chassis_dark, false);
                }
            }
        } else {
            self.draw_control_strip(p, d, pal, in_l, ctrl_t, in_r, kb_t, work, rest);
        }

        // Miniature angled polyphonic keyboard at bottom of the tall spine!
        self.draw_keyboard(p, d, pal, in_l, kb_t, in_r, h, work, rest);
    }

    fn spawn_mote(&mut self, note: usize, bright: bool, color: Option<u32>) {
        if self.motes.len() >= MAX_MOTES {
            return;
        }
        self.mote_seq += 1.0;
        let u_base = (note % NUM_NOTES) as f64 / (NUM_NOTES - 1) as f64;
        let jitter = (hash1(self.mote_seq * 19.7) - 0.5) * 0.08;
        self.motes.push(Mote {
            u: clamp(u_base + jitter, 0.06, 0.94),
            v: if bright {
                0.28 + hash1(self.mote_seq * 31.1) * 0.36
            } else {
                0.92
            },
            vu: (hash1(self.mote_seq * 47.3) - 0.5) * 0.004,
            vv: -(0.016 + hash1(self.mote_seq * 61.9) * 0.018),
            life: 0.78 + hash1(self.mote_seq * 83.3) * 0.22,
            bright,
            color,
        });
    }

    fn render(&self, p: &mut Painter, d: &PixelDials) {
        if p.w == 0 || p.h == 0 {
            return;
        }
        let work = work_factor(&self.ps.dials, d.level);
        let rest = self.ps.dials.at_rest();
        let pal = self.palette(d);
        if d.tall {
            self.render_tall(p, d, &pal, work, rest);
        } else {
            self.render_band(p, d, &pal, work, rest);
        }
    }
}

impl Scene for Synth {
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
        let target_amp = if rest { 0.0 } else { 0.30 + work * 0.70 };
        self.amp = approach(self.amp, target_amp, if rest { 0.12 } else { 0.09 });
        if rest && self.amp < 0.002 {
            self.amp = 0.0;
        }

        // Idle and waiting hold the oscillators, knobs, terrain, and haze still.
        if !rest {
            self.phase = (self.phase + 0.068 + work * 0.135) % TAU;
            self.filter_phase = (self.filter_phase + 0.032 + work * 0.075) % TAU;
            self.terrain_z += 0.045 + work * 0.115;
            self.motion_t += 1.0;
        }

        // Smooth polyphonic key-glow sustain decay
        let decay = if rest { 0.86 } else { lerp(0.90, 0.935, work) };
        for (idx, g) in self.note_glow.iter_mut().enumerate() {
            if rest && idx == 12 {
                continue;
            }
            *g *= decay;
            if *g < 0.01 {
                *g = 0.0;
            }
        }

        if rest {
            // One calm resting tonic key glow (middle C) holds steady once settled
            self.note_glow[12] = approach(self.note_glow[12], 0.26, 0.12);
            if (self.note_glow[12] - 0.26).abs() < 0.002 {
                self.note_glow[12] = 0.26;
            }
        } else {
            // Musical arpeggio / chord progression scaling smoothly from level 2 -> 10
            let rate = lerp(0.06, 0.24, work);
            self.step_accum += rate;
            if self.step_accum >= 1.0 || self.note_glow.iter().all(|&v| v < 0.15) {
                self.step_accum = self.step_accum.fract();
                let chord = CHORDS[self.chord_idx % CHORDS.len()];
                let primary = (chord[self.arp_idx % chord.len()]
                    + if self.arp_idx >= chord.len() { 12 } else { 0 })
                    % NUM_NOTES;
                self.note_glow[primary] = 1.0;
                self.spawn_mote(primary, false, None);

                if work >= 0.42 {
                    // Rich 3-note warm polyphonic chord voicings (levels 6-8)
                    let n_a = chord[0] % NUM_NOTES;
                    let n_b = chord[2] % NUM_NOTES;
                    self.note_glow[n_a] = self.note_glow[n_a].max(0.76);
                    self.note_glow[n_b] = self.note_glow[n_b].max(0.72);
                }
                if work >= 0.78 {
                    // Lush full-keyboard overdrive harmonic bloom + shimmering overtones (levels 9-10)
                    let hi = (chord[(self.arp_idx + 2) % chord.len()] + 12) % NUM_NOTES;
                    let ext = (chord[4] + 12) % NUM_NOTES;
                    self.note_glow[hi] = self.note_glow[hi].max(0.95);
                    self.note_glow[ext] = self.note_glow[ext].max(0.84);
                    self.spawn_mote(hi, true, None);
                }

                // Gentle colored companion note motes
                let mut mate_spawns = [(0usize, 0u32); 4];
                let mut n_spawn = 0usize;
                for m in &self.crew.mates {
                    if !resting(Some(m))
                        && !m.leaving
                        && !failed(Some(m))
                        && self.arp_idx % 2 == m.slot % 2
                        && n_spawn < mate_spawns.len()
                    {
                        let cn = self.companion_note(m.slot, m.busy);
                        let mc = companion_color(m.slot, m.seed);
                        mate_spawns[n_spawn] = (cn, mc);
                        n_spawn += 1;
                    }
                }
                for &(cn, mc) in &mate_spawns[..n_spawn] {
                    self.spawn_mote(cn, false, Some(mc));
                }

                self.arp_idx += 1;
                if self.arp_idx >= 8 {
                    self.arp_idx = 0;
                    self.chord_idx = (self.chord_idx + 1) % CHORDS.len();
                }
            }
        }

        // Drift note-glow motes & overtone sparkles softly upward
        for mt in &mut self.motes {
            mt.u = clamp(mt.u + mt.vu, 0.02, 0.98);
            mt.v += mt.vv;
            mt.life -= if mt.bright { 0.055 } else { 0.036 };
        }
        self.motes.retain(|mt| mt.life > 0.0 && mt.v > 0.02);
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
                let mut s = Synth::new(11.0);
                s.ensure(columns, rows);
                s.dials().night = night;
                s.dials().strength = 1.0;
                s.step();
                let fresh = s.grid().words.clone();
                for _ in 0..120 {
                    s.step();
                    assert_eq!(s.grid().words, fresh, "{size}: fresh idle moved");
                }

                // A busy session plays ribbons, keys, knobs, and terrain, then settles still.
                s.dials().strength = 10.0;
                for _ in 0..200 {
                    s.step();
                }
                assert_ne!(s.grid().words, fresh, "{size}: busy synth should animate");

                s.dials().strength = 1.0;
                for _ in 0..70 {
                    s.step();
                }
                let settled = s.grid().words.clone();
                for _ in 0..120 {
                    s.step();
                    assert_eq!(s.grid().words, settled, "{size}: settled idle moved");
                }

                // Smoke tint also settles completely still at rest once eased in.
                s.dials().tint = Tint::Smoke;
                for _ in 0..90 {
                    s.step();
                }
                let smoke_settled = s.grid().words.clone();
                for _ in 0..80 {
                    s.step();
                    assert_eq!(
                        s.grid().words,
                        smoke_settled,
                        "{size}: smoke idle moved"
                    );
                }
                s.dials().tint = Tint::Normal;

                // Waiting pauses mid-play: the tone pulses, the clocks hold.
                s.dials().strength = 10.0;
                for _ in 0..120 {
                    s.step();
                }
                s.dials().waiting = true;
                s.dials().strength = 2.0;
                let clocks = (s.phase, s.filter_phase, s.terrain_z, s.motion_t);
                for _ in 0..60 {
                    s.step();
                }
                assert_eq!(
                    (s.phase, s.filter_phase, s.terrain_z, s.motion_t),
                    clocks,
                    "{size}: waiting advanced clocks"
                );

                s.dials().waiting = false;
                s.dials().strength = 8.0;
                s.step();
                assert!(s.terrain_z > clocks.2, "{size}: work should resume");
                assert!(s.motion_t > clocks.3, "{size}: motion_t should resume");
            }
        }
    }
}
