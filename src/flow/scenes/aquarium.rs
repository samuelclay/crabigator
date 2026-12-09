//! Aquarium: serene, slow, full-frame living planted freshwater aquascape.
//! Features a rimless glass tank, glistening continuous rippled water meniscus,
//! sweeping volumetric sunlight god-rays with floor caustics, sculpted multi-tone
//! river sand and Iwagumi Seiryu stones, arched bogwood driftwood with moss tufts,
//! layered swaying Vallisneria / sword / red Rotala plants, a bold sculptural
//! halfmoon betta fish, a cohesive shimmering cardinal-tetra school, grazing
//! cherry shrimp and corydoras catfish, crisp hollow ringed braille bubbles,
//! companion tank-mates, and a dreamy bioluminescent night LED mode.

use std::f64::consts::{PI, SQRT_2, TAU};

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, finished, resting, Crew};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, clamp01, hash1, mix, smoothstep};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, blend_px, companion_color, custom_def, ease_tint, hero_tint,
    lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("aquarium", 192.0, |seed| Box::new(Aquarium::new(seed)));

#[derive(Clone, Debug)]
struct Bubble {
    x: f64,
    y: f64,
    y_start: f64,
    r0: f64,
    vy: f64,
    wobble: f64,
    freq: f64,
    spiral: bool,
    life: f64,
    bright: bool,
}

#[derive(Clone, Debug)]
struct Pop {
    x: f64,
    age: f64,
    big: bool,
}

#[derive(Debug)]
struct Aquarium {
    ps: PixelScene,
    seed: f64,
    rng: Rng,
    crew: Crew,
    /// Slow ambient phase for fin silk waves, surface swells, god-rays, and plant sway.
    phase: f64,
    /// Slow figure-eight betta swim clock (paused while resting).
    swim_t: f64,
    /// Slow synchronized cardinal-tetra school clock.
    school_t: f64,
    /// Leisurely grazing clock for bottom-dwelling shrimp & corydoras.
    critter_t: f64,
    /// Smoothed betta position (normalized 0..1 inside open tank bounds).
    betta_nx: f64,
    betta_ny: f64,
    /// Smoothed horizontal facing (-1.0 left .. +1.0 right).
    betta_dir: f64,
    /// Eased filter current bend factor (0..1).
    current: f64,
    k_smoke: f64,
    k_blue: f64,
    bubbles: Vec<Bubble>,
    pops: Vec<Pop>,
}

struct Pal {
    above: u32,
    water_top: u32,
    water_mid: u32,
    water_bot: u32,
    surface: u32,
    surface_sub: u32,
    glass_rim: u32,
    caustic: u32,
    sand_hi: u32,
    sand_mid: u32,
    sand_lo: u32,
    pebble: u32,
    rock_dark: u32,
    rock: u32,
    rock_hi: u32,
    wood_dark: u32,
    wood: u32,
    wood_hi: u32,
    amphora: u32,
    amphora_hi: u32,
    plant_back: u32,
    plant_dark: u32,
    plant_mid: u32,
    plant_hi: u32,
    rotala_dark: u32,
    rotala_hi: u32,
    moss_glow: u32,
    betta_deep: u32,
    betta: u32,
    betta_hi: u32,
    betta_fin: u32,
    betta_rim: u32,
    tetra_stripe: u32,
    tetra_trail: u32,
    tetra_belly: u32,
    shrimp: u32,
    cory: u32,
    cory_hi: u32,
    led_rim: u32,
    bubble_hi: u32,
    bubble: u32,
    bubble_dim: u32,
    silt: u32,
    silt_dot: u32,
}

#[inline]
fn cell_has_keep(p: &Painter, col: usize, row: usize) -> bool {
    let cols = p.w >> 1;
    let rows = p.h >> 1;
    if col >= cols || row >= rows {
        return true;
    }
    let k0 = 2 * row * p.w + 2 * col;
    (p.keep[k0] | p.keep[k0 + 1] | p.keep[k0 + p.w] | p.keep[k0 + p.w + 1]) != 0
}

/// Place a braille dot only on cells clear of crisp `keep` quadrant silhouettes.
#[inline]
fn safe_dot(p: &mut Painter, dx: f64, dy: f64, color: u32) {
    if !dx.is_finite() || !dy.is_finite() || dx < 0.0 || dy < 0.0 {
        return;
    }
    let xi = dx as usize;
    let yi = dy as usize;
    if xi >= p.dw || yi >= p.dh {
        return;
    }
    if !cell_has_keep(p, xi >> 1, yi >> 2) {
        p.dot(dx, dy, color);
    }
}

/// Hollow ringed braille bubble with up-left specular glint (matching `bubbles.rs`).
#[allow(clippy::too_many_arguments)]
fn draw_bubble_ring(
    p: &mut Painter,
    cx: f64,
    cy: f64,
    r: f64,
    min_y: f64,
    hi: u32,
    mid: u32,
    dim: u32,
) {
    if cy < min_y {
        return;
    }
    if r < 0.78 {
        safe_dot(p, cx, cy, mid);
        return;
    }
    if r < 1.24 {
        // Hollow 4-dot diamond with top-left highlight
        if cy - 1.0 >= min_y {
            safe_dot(p, cx, cy - 1.0, hi);
        }
        safe_dot(p, cx - 1.0, cy, hi);
        safe_dot(p, cx + 1.0, cy, mid);
        safe_dot(p, cx, cy + 1.0, dim);
        return;
    }
    let reach = (r + 0.8).ceil() as i32;
    let bx = cx.floor();
    let by = cy.floor();
    for dy in -reach..=reach {
        let py = by + dy as f64;
        if py < min_y {
            continue;
        }
        for dx in -reach..=reach {
            let px = bx + dx as f64;
            let ox = px + 0.5 - cx;
            let oy = py + 0.5 - cy;
            let dist = (ox * ox + oy * oy).sqrt();
            if (dist - r).abs() <= 0.48 {
                let facing = if dist > 0.0 {
                    -(ox + oy) / (dist * SQRT_2)
                } else {
                    0.0
                };
                let col = if facing > 0.42 {
                    hi
                } else if facing > -0.25 {
                    mid
                } else {
                    dim
                };
                safe_dot(p, px, py, col);
            }
        }
    }
}

impl Aquarium {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 41.0 + 13.0),
            crew: Crew::new(4, 30.0, 34.0),
            phase: seed * 1.7,
            swim_t: seed * 0.9,
            school_t: seed * 2.3,
            critter_t: seed * 3.7,
            betta_nx: 0.46,
            betta_ny: 0.44,
            betta_dir: 1.0,
            current: 0.02,
            k_smoke: 0.0,
            k_blue: 0.0,
            bubbles: Vec::new(),
            pops: Vec::new(),
        }
    }

    fn palette(&self, d: &PixelDials, work: f64) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let water_hue = hue.map(|h| shift_hue(h, 18.0));
        let plant_hue = hue.map(|h| shift_hue(h, -42.0));
        let glow_hue = hue.map(|h| shift_hue(h, 36.0));
        let rotala_hue = hue.map(|h| shift_hue(h, -16.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;
        let mood = smoothstep(0.0, 0.85, work);

        // Warm morning turquoise-gold idle -> lush vibrant crystal emerald-aqua peak.
        let wt_day = wash_tint(mix(0x3caeb0, 0x2ec2d2, mood), water_hue, 0.58, 0.11);
        let wm_day = wash_tint(mix(0x1f7f8c, 0x1386a2, mood), water_hue, 0.56, 0.10);
        let wb_day = wash_tint(mix(0x104c5c, 0x08425e, mood), water_hue, 0.52, 0.09);

        let wt_night = wash_tint(0x0b2144, water_hue, 0.50, 0.08);
        let wm_night = wash_tint(0x06132c, water_hue, 0.48, 0.07);
        let wb_night = wash_tint(0x020816, water_hue, 0.46, 0.06);

        let water_top = mix(wt_day, wt_night, n);
        let water_mid = mix(wm_day, wm_night, n);
        let water_bot = mix(wb_day, wb_night, n);

        let above_day = wash_tint(mix(0x283c42, 0x18303c, mood), water_hue, 0.48, 0.06);
        let above = mix(above_day, 0x040814, n);

        let surface = mix(
            wash_tint(mix(0xfff4d8, 0xe2fcff, mood), water_hue, 0.46, 0.08),
            wash_tint(0x5eb4ff, glow_hue, 0.52, 0.14),
            n,
        );
        let surface_sub = mix(
            wash_tint(0x88ecf2, water_hue, 0.50, 0.10),
            wash_tint(0x275b9e, glow_hue, 0.50, 0.12),
            n,
        );
        let glass_rim = mix(
            wash_tint(0x9ce2ee, water_hue, 0.48, 0.08),
            wash_tint(0x3568a8, water_hue, 0.54, 0.10),
            n,
        );
        let caustic = mix(
            wash_tint(mix(0xfff0c4, 0xe6fff8, mood), glow_hue, 0.46, 0.09),
            wash_tint(0x52b4ff, glow_hue, 0.58, 0.14),
            n,
        );

        let plant_back = mix(
            wash_tint(0x0e4632, plant_hue, 0.48, 0.08),
            wash_tint(0x05181a, plant_hue, 0.46, 0.05),
            n,
        );
        let plant_dark = mix(
            wash_tint(0x16643a, plant_hue, 0.48, 0.10),
            wash_tint(0x082622, plant_hue, 0.48, 0.06),
            n,
        );
        let plant_mid = mix(
            wash_tint(0x2b9c54, plant_hue, 0.48, 0.12),
            wash_tint(0x0e3b36, plant_hue, 0.48, 0.07),
            n,
        );
        let plant_hi = mix(
            wash_tint(0x64d468, plant_hue, 0.48, 0.14),
            wash_tint(0x1b5c4d, plant_hue, 0.48, 0.09),
            n,
        );
        let rotala_dark = mix(
            wash_tint(0x8f2e42, rotala_hue, 0.52, 0.13),
            wash_tint(0x2b1224, rotala_hue, 0.48, 0.07),
            n,
        );
        let rotala_hi = mix(
            wash_tint(0xe05868, rotala_hue, 0.54, 0.17),
            wash_tint(0x54223d, rotala_hue, 0.50, 0.10),
            n,
        );
        let moss_glow = if b > 0.25 {
            mix(0x5ef8ff, 0x90a8ff, b * 0.45)
        } else {
            hero_tint(0x4ef7c8, hue, 0.20)
        };

        // Bold shimmering Halfmoon Betta hero accent (`hero_tint` 0.21!)
        let betta_base = hero_tint(0xf24b6a, hue, 0.21);
        let betta_deep = mix(betta_base, 0x160c1f, lerp(0.34, 0.44, n));
        let betta = mix(betta_base, mix(betta_base, 0x1c2640, 0.16), n);
        let betta_hi = mix(betta_base, 0xfff7ec, lerp(0.42, 0.58, n));
        let betta_fin = mix(
            hero_tint(0xff84a4, glow_hue, 0.20),
            hero_tint(0x98fbff, hue, 0.21),
            n * 0.42,
        );
        let betta_rim = mix(betta_fin, 0xffffff, lerp(0.45, 0.62, n));

        let led_rim = if b > 0.15 {
            mix(0x82ccff, 0x5c8eff, b)
        } else {
            mix(0xfff6dc, wash_tint(0x74ccff, glow_hue, 0.50, 0.14), n)
        };

        // Golden river sand & multi-tone river pebbles
        let sand_hi_d = mix(0xcfa978, 0xc4a274, mood);
        let sand_mid_d = mix(0xa48258, 0x947650, mood);
        let sand_lo_d = 0x624d36;

        let at = |c: u32, sa: f64, ba: f64| apply_tints(c, s, b, 0x635640, sa, ba);
        Pal {
            above: at(above, 0.72, 0.78),
            water_top: at(water_top, 0.74, 0.86),
            water_mid: at(water_mid, 0.76, 0.88),
            water_bot: at(water_bot, 0.76, 0.90),
            surface: at(surface, 0.62, 0.65),
            surface_sub: at(surface_sub, 0.66, 0.72),
            glass_rim: at(glass_rim, 0.65, 0.70),
            caustic: if b > 0.30 {
                mix(at(caustic, 0.68, 0.76), 0x5cb6ff, b * 0.65)
            } else {
                at(caustic, 0.68, 0.76)
            },
            sand_hi: at(mix(sand_hi_d, 0x2c3850, n * 0.76), 0.70, 0.74),
            sand_mid: at(mix(sand_mid_d, 0x1e283b, n * 0.78), 0.70, 0.76),
            sand_lo: at(mix(sand_lo_d, 0x111826, n * 0.82), 0.72, 0.78),
            pebble: at(mix(0x7f7568, 0x273248, n * 0.76), 0.66, 0.74),
            rock_dark: at(mix(0x323d46, 0x111928, n * 0.78), 0.64, 0.74),
            rock: at(mix(0x52616b, 0x1c283d, n * 0.76), 0.64, 0.72),
            rock_hi: at(mix(0x8295a2, 0x354b6e, n * 0.72), 0.62, 0.68),
            wood_dark: at(mix(0x362216, 0x14101a, n * 0.78), 0.62, 0.66),
            wood: at(mix(0x593b27, 0x221b28, n * 0.74), 0.62, 0.64),
            wood_hi: at(mix(0x886042, 0x3c3348, n * 0.70), 0.62, 0.64),
            amphora: at(mix(0xb0623b, 0x3c2934, n * 0.72), 0.66, 0.68),
            amphora_hi: at(mix(0xd8885c, 0x5c4252, n * 0.70), 0.64, 0.66),
            plant_back: at(plant_back, 0.72, 0.76),
            plant_dark: at(plant_dark, 0.70, 0.74),
            plant_mid: at(plant_mid, 0.70, 0.72),
            plant_hi: at(plant_hi, 0.68, 0.70),
            rotala_dark: at(rotala_dark, 0.70, 0.68),
            rotala_hi: at(rotala_hi, 0.68, 0.64),
            moss_glow: at(moss_glow, 0.56, 0.30),
            betta_deep: at(betta_deep, 0.52, 0.54),
            betta: at(betta, 0.50, 0.50),
            betta_hi: at(betta_hi, 0.48, 0.46),
            betta_fin: at(betta_fin, 0.50, 0.48),
            betta_rim: at(betta_rim, 0.48, 0.42),
            tetra_stripe: if b > 0.18 {
                0x6ef6ff
            } else {
                at(mix(0x3ef0ff, 0x72ffff, n), 0.54, 0.35)
            },
            tetra_trail: if b > 0.18 {
                0x2d78c8
            } else {
                at(mix(0x2890c4, 0x2d86dc, n), 0.58, 0.45)
            },
            tetra_belly: at(mix(0xf44d44, 0xff6270, n), 0.56, 0.62),
            shrimp: at(mix(0xef4e3c, 0x8c3544, n * 0.68), 0.60, 0.64),
            cory: at(mix(0x8c775e, 0x2c3648, n * 0.70), 0.60, 0.68),
            cory_hi: at(mix(0xd6c2a2, 0x566882, n * 0.66), 0.58, 0.62),
            led_rim,
            bubble_hi: at(mix(0xffffff, 0xd8f2ff, n * 0.45), 0.58, 0.40),
            bubble: at(mix(0xd0f6ff, 0x8cc8f5, n * 0.55), 0.62, 0.48),
            bubble_dim: at(mix(0x7cc8de, 0x4574a8, n * 0.60), 0.66, 0.56),
            silt: mix(0x706146, 0x333029, n * 0.55),
            silt_dot: mix(0x9c8864, 0x524b3d, n * 0.58),
        }
    }

    fn surface_y(&self, x: f64, base_y: f64, work: f64) -> f64 {
        let amp = lerp(0.05, 0.42, work);
        let w1 = (x * 0.19 - self.phase * (0.42 + work * 0.55)).sin();
        let w2 = (x * 0.38 + self.phase * (0.28 + work * 0.38) + self.seed).sin() * 0.42;
        base_y + (w1 + w2) * amp
    }

    fn ground_y(&self, fx: f64, w: f64, sub_top: f64, h: f64, wide: bool) -> f64 {
        let nx = fx / w.max(1.0);
        let mound = if wide {
            (nx * TAU * 1.2 + self.seed * 0.4).sin() * 0.75 + (nx * 7.5 + self.seed).cos() * 0.42
        } else {
            ((nx - 0.30) * 4.2).cos() * 0.72 + ((nx - 0.78) * 5.0).cos() * 0.45
        };
        (sub_top - mound.max(-0.25)).clamp(1.0, (h - 0.8).max(1.0))
    }

    /// Bold sculptural Halfmoon Betta in pure crisp `QUAD` pixels (`keep: true`).
    #[allow(clippy::too_many_arguments)]
    fn draw_betta(
        &self,
        p: &mut Painter,
        pal: &Pal,
        cx: f64,
        cy: f64,
        facing: f64,
        work: f64,
        d: &PixelDials,
        col_h: f64,
        surf_y: f64,
        sub_top: f64,
    ) {
        let dir = if facing >= 0.0 { 1.0 } else { -1.0 };
        let turn_s = facing.abs().clamp(0.45, 1.0);
        let tiny = p.w <= 16 || p.h <= 6;
        let small = !tiny && (p.w <= 52 || p.h <= 16);

        // Fixed bold proportions readable at 15x4, 24x8, 40x12 with a clear
        // fish silhouette (sleek tapered torso -> pinched waist -> flared fan tail).
        let (body_len, tail_len, raw_fan_ry): (f64, f64, f64) = if tiny {
            (3.4, 2.8, 1.2)
        } else if small {
            if p.w <= 34 {
                (5.4, 4.4, 1.8)
            } else {
                (6.8, 5.4, 2.25)
            }
        } else {
            (8.2, 6.8, 2.75)
        };
        let fan_ry = raw_fan_ry.min((col_h * 0.34).max(1.1));
        let body_rx = (body_len * 0.5) * turn_s;
        let body_ry = (fan_ry * 0.42).clamp(0.6, 1.25);
        let tail_span = tail_len * turn_s;

        // Luminous soft bioluminescent aura hugging the veil fins at night or actinic Blue
        if d.night > 0.12 || self.k_blue > 0.16 {
            let aura = (d.night * 0.28).max(self.k_blue * 0.30);
            soft_orb(
                p,
                cx - dir * tail_span * 0.25,
                cy,
                body_rx + tail_span * 0.72 + 2.2,
                pal.betta_fin,
                aura,
                true,
            );
        }

        let min_y = surf_y + 0.55;
        let max_y = (sub_top - 0.55).max(min_y);
        let set_clamped = |p: &mut Painter, x: f64, y: f64, col: u32| {
            if y >= min_y && y <= max_y {
                p.set(x, y, col, true);
            }
        };

        let silk_t = self.phase * (1.05 + work * 0.65);

        // 1. Flowing halfmoon fan tail flaring outward from a slender pinched waist
        let tail_root_x = cx - dir * (body_rx * 0.96);
        let t_steps = (tail_span * 2.2).ceil().max(4.0) as usize;
        for i in 1..=t_steps {
            let u = i as f64 / t_steps as f64;
            let tx = tail_root_x - dir * (u * tail_span);
            let wave = (silk_t - u * 2.5).sin() * lerp(0.24, 0.68, work) * u;
            // Distinct pinched caudal peduncle at u=0 flaring wide toward u=0.82
            let flare = if u < 0.80 {
                (u / 0.80).powf(0.88)
            } else {
                let back = (u - 0.80) / 0.20;
                (1.0 - back * back * 0.30).max(0.55)
            };
            let spread = lerp(body_ry * 0.24, fan_ry, flare);
            let y_steps = (spread * 1.9).ceil().max(1.0) as i32;
            for sy in -y_steps..=y_steps {
                let ny = sy as f64 / y_steps.max(1) as f64;
                let fy = cy + wave + ny * spread;
                // Gentle forked/scalloped silk notch along trailing edge
                let fork = 0.14 * (1.0 - ny.abs()).powi(2);
                let scallop = 0.06 * (ny * 8.0 + silk_t * 0.3).sin();
                if u + fork + scallop > 1.02 {
                    continue;
                }
                let ray = (ny * 6.5 - u * 1.4).cos();
                let col = if u > 0.76 || ny.abs() > 0.84 {
                    pal.betta_rim
                } else if u < 0.22 {
                    pal.betta_deep
                } else if ray > 0.25 {
                    pal.betta_fin
                } else {
                    pal.betta
                };
                set_clamped(p, tx, fy, col);
            }
        }

        // 2. Swept-back dorsal veil crest arching over the rear half of the torso
        let dorsal_steps = (body_rx * 2.4).ceil().max(3.0) as usize;
        for i in 0..=dorsal_steps {
            let u = i as f64 / dorsal_steps as f64;
            let dx = lerp(
                cx + dir * body_rx * 0.05,
                tail_root_x - dir * tail_span * 0.06,
                u,
            );
            let arch = (u * PI).sin().powf(0.85) * (fan_ry * 0.46);
            let sway = (silk_t - u * 1.8).sin() * 0.20 * u;
            let top_y = cy - body_ry * 0.62 - arch + sway;
            let bot_y = cy - body_ry * 0.35;
            let mut yy = top_y;
            while yy <= bot_y {
                let is_rim = yy < top_y + 0.65;
                set_clamped(
                    p,
                    dx,
                    yy,
                    if is_rim { pal.betta_rim } else { pal.betta_fin },
                );
                yy += 0.75;
            }
        }

        // 3. Swept-back anal / ventral ribbon beneath the rear belly
        for i in 0..=dorsal_steps {
            let u = i as f64 / dorsal_steps as f64;
            let dx = lerp(
                cx - dir * body_rx * 0.05,
                tail_root_x - dir * tail_span * 0.10,
                u,
            );
            let drop = (u * PI * 0.92).sin().powf(0.85) * (fan_ry * 0.42);
            let sway = (silk_t - u * 2.0 + 0.8).sin() * 0.24 * u;
            let top_y = cy + body_ry * 0.35;
            let bot_y = cy + body_ry * 0.60 + drop + sway;
            let mut yy = top_y;
            while yy <= bot_y {
                let is_rim = yy > bot_y - 0.65;
                set_clamped(p, dx, yy, if is_rim { pal.betta_fin } else { pal.betta });
                yy += 0.75;
            }
        }

        // 4. Sleek tapered iridescent torso (`hero_tint` 0.21)
        let bx0 = (cx - body_rx - 0.6).floor().max(0.0) as usize;
        let bx1 = ((cx + body_rx + 0.6).ceil() as usize).min(p.w);
        let by0 = (cy - body_ry - 0.5).floor().max(0.0) as usize;
        let by1 = ((cy + body_ry + 0.5).ceil() as usize).min(p.h);
        for y in by0..by1 {
            let ny = (y as f64 + 0.25 - cy) / body_ry.max(0.45);
            for x in bx0..bx1 {
                let nx = ((x as f64 + 0.25 - cx) / body_rx.max(0.6)) * dir;
                // Slightly fuller chest near head (nx > 0), sleek taper toward tail (nx < 0)
                let taper = if nx < 0.0 {
                    1.0 + nx * 0.32
                } else {
                    1.0 - nx * 0.16
                };
                let adj_y = ny / taper.max(0.35);
                if nx * nx + adj_y * adj_y <= 1.05 {
                    let col = if ny < -0.25 && nx > -0.35 {
                        pal.betta_hi
                    } else if ny > 0.42 {
                        pal.betta_deep
                    } else {
                        pal.betta
                    };
                    set_clamped(p, x as f64, y as f64, col);
                }
            }
        }

        // Shimmering head / dorsal glint (lamp at night so betta glows serenely!)
        let snout_x = cx + dir * (body_rx * 0.78);
        if d.night > 0.30 {
            let ly = cy.clamp(min_y, max_y);
            p.lamp(cx + dir * body_rx * 0.15, ly, pal.betta_hi);
        } else {
            set_clamped(p, snout_x, cy, pal.betta_hi);
        }

        // Tiny crisp dark eye pixel inside solid head QUAD (NO `p.dot()`!)
        if p.h >= 12 && body_rx >= 2.1 {
            let eye_x = cx + dir * (body_rx * 0.56);
            let eye_y = cy - body_ry * 0.22;
            set_clamped(p, eye_x, eye_y, 0x091019);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_plant_blade(
        &self,
        p: &mut Painter,
        base_x: f64,
        base_y: f64,
        blade_h: f64,
        min_y: f64,
        work: f64,
        salt: f64,
        dark: u32,
        mid: u32,
        hi: u32,
        broad: bool,
        rotala: bool,
        glow_tip: Option<u32>,
    ) {
        let steps = blade_h.ceil().max(2.0) as usize;
        let p_phase = hash1(salt * 71.9 + self.seed) * TAU;
        for s_i in 0..steps {
            let frac = s_i as f64 / steps.max(1) as f64;
            let lean = self.current * frac * frac * 3.0;
            let sway = (self.phase * (0.34 + work * 0.36) + p_phase - frac * 2.2).sin()
                * lerp(0.18, 0.88, work)
                * frac
                + (self.phase * 0.19 + p_phase * 1.7 - frac * 1.1).cos() * 0.16 * frac;
            let px = base_x + lean + sway;
            let py = base_y - s_i as f64;
            if py <= min_y {
                break;
            }
            let is_tip = s_i + 1 == steps;
            let col = if frac > 0.66 {
                hi
            } else if frac > 0.32 {
                mid
            } else {
                dark
            };
            if let Some(gc) = glow_tip.filter(|_| is_tip) {
                p.lamp(px, py, gc);
                continue;
            }
            p.set(px, py, col, false);
            if broad && frac > 0.22 && frac < 0.80 && p.w >= 40 {
                let side = if (s_i + salt as usize) % 2 == 0 {
                    1.0
                } else {
                    -1.0
                };
                p.set(
                    px + side * 0.8,
                    py,
                    if frac > 0.55 { hi } else { mid },
                    false,
                );
            } else if rotala && s_i >= 1 && s_i % 2 == 0 && p.w >= 34 {
                // Paired delicate crimson Rotala stem leaves
                p.set(px - 1.0, py, col, false);
                p.set(px + 1.0, py, hi, false);
            }
        }
    }

    fn render(&self, p: &mut Painter, d: &PixelDials) {
        if p.w == 0 || p.h == 0 {
            return;
        }
        let w = p.w as f64;
        let h = p.h as f64;
        let work = work_factor(&self.ps.dials, d.level);
        let rest = self.ps.dials.at_rest();
        let pal = self.palette(d, work);
        let compact = d.rows <= 5 || d.columns <= 16;
        let wide = !d.tall && p.w >= 64;

        let base_surf_y = if d.tall {
            (h * 0.06).clamp(2.0, 5.0)
        } else if h <= 8.0 {
            1.0
        } else if compact {
            1.3
        } else {
            (h * 0.11).clamp(1.5, 3.2)
        };
        let sub_top = if d.tall {
            (h - 7.0).max(base_surf_y + 8.0)
        } else if h <= 6.0 {
            (h - 1.2).max(base_surf_y + 2.6)
        } else if compact {
            (h - 1.8).max(base_surf_y + 3.4)
        } else {
            (h - (h * 0.18).clamp(2.4, 5.0)).max(base_surf_y + 4.0)
        };
        let tank_l = if p.w >= 18 { 1.0 } else { 0.0 };
        let tank_r = if p.w >= 18 { w - 2.0 } else { w - 1.0 };
        let tank_w = (tank_r - tank_l).max(4.0);
        let col_h = (sub_top - base_surf_y).max(2.0);

        // 1. Turquoise-emerald vertical water gradient + rimless header + glistening meniscus
        for x in 0..p.w {
            let fx = x as f64;
            let sy = self.surface_y(fx, base_surf_y, work);
            let sy_i = sy.floor().max(0.0) as usize;
            for y in 0..p.h {
                if y < sy_i {
                    p.set(fx, y as f64, pal.above, false);
                } else {
                    let depth = clamp01((y as f64 - sy) / (sub_top - sy).max(1.0));
                    let col = if depth < 0.42 {
                        mix(pal.water_top, pal.water_mid, depth / 0.42)
                    } else {
                        mix(pal.water_mid, pal.water_bot, (depth - 0.42) / 0.58)
                    };
                    p.set(fx, y as f64, col, false);
                }
            }
            // Continuous glossy specular water meniscus + soft underside reflection
            if sy >= 0.0 && sy < h - 1.0 {
                let slope =
                    ((fx * 0.19 - self.phase * (0.42 + work * 0.55)).cos() * 0.5 + 0.5).powf(1.5);
                let crest = clamp01((base_surf_y - sy) * 1.1 + 0.55);
                let sc = mix(
                    pal.surface_sub,
                    pal.surface,
                    clamp01(0.45 + crest * 0.35 + slope * 0.25),
                );
                let s_row = sy.round();
                p.set(fx, s_row, sc, false);
                if s_row + 1.0 < sub_top {
                    blend_px(p, fx, s_row + 1.0, pal.surface_sub, 0.30 * slope, false);
                }
            }
        }

        // 2. Overhead rimless twilight LED bar (`p.lamp` segments at night)
        if d.rows >= 4 {
            let step = if compact { 4 } else { 5 };
            let start_x = (tank_l + 2.0) as usize;
            let end_x = (tank_r - 1.0).max(tank_l + 2.0) as usize;
            for x in (start_x..end_x).step_by(step) {
                if d.night > 0.22 || self.k_blue > 0.20 {
                    p.lamp(x as f64, 0.0, pal.led_rim);
                } else {
                    blend_px(p, x as f64, 0.0, pal.led_rim, 0.48, false);
                }
            }
            if d.night > 0.18 || self.k_blue > 0.20 {
                let glow_k = (d.night * 0.24).max(self.k_blue * 0.22);
                soft_orb(
                    p,
                    w * 0.5,
                    base_surf_y + 1.0,
                    tank_w * 0.46,
                    pal.led_rim,
                    glow_k,
                    true,
                );
            }
        }

        // 3. Sweeping animated volumetric sunlight god-rays (4–6 shafts spanning 100% width!)
        let ray_count = if wide {
            6
        } else if compact {
            4
        } else {
            5
        };
        let ray_vis = if d.night > 0.4 {
            lerp(0.10, 0.20, d.night) * (1.0 - self.k_smoke * 0.65)
        } else {
            lerp(0.15, 0.36, work) * (1.0 - d.night * 0.45) * (1.0 - self.k_smoke * 0.65)
        };
        let slant = lerp(0.14, 0.32, work);
        let mut floor_caustics: [(f64, f64, f64); 6] = [(0.0, 1.0, 0.0); 6];
        if ray_vis > 0.02 {
            let y0 = (base_surf_y + 0.6).floor().max(0.0) as usize;
            let y1 = (sub_top.ceil() as usize).min(p.h);
            for (r, slot) in floor_caustics.iter_mut().enumerate().take(ray_count) {
                let rf = r as f64;
                let anchor = tank_l + (rf + 0.45) / ray_count as f64 * tank_w;
                let drift = (self.phase * (0.14 + work * 0.18) + rf * 1.85 + self.seed).sin()
                    * (tank_w * 0.075).clamp(1.0, 6.5);
                let rw = lerp(
                    1.2,
                    (tank_w * 0.065).clamp(2.0, 5.2),
                    hash1(rf * 17.3 + self.seed),
                );
                let shimmer = 0.68 + 0.32 * (self.phase * (0.18 + work * 0.22) + rf * 3.1).cos();
                let bot_cx = anchor + drift + col_h * slant;
                *slot = (bot_cx, rw * 1.25, shimmer * ray_vis);
                for y in y0..y1 {
                    let dy = y as f64 - base_surf_y;
                    let fade = (1.0 - dy / col_h * 0.72).powf(1.15);
                    let rx = anchor + drift + dy * slant;
                    let cur_w = rw * (0.78 + dy / col_h * 0.48);
                    let x0 = (rx - cur_w).floor().max(tank_l) as usize;
                    let x1 = ((rx + cur_w).ceil() as usize).min(p.w);
                    for x in x0..x1 {
                        let dist = (x as f64 - rx).abs() / cur_w.max(0.5);
                        if dist < 1.0 {
                            let core = (1.0 - dist * dist) * fade * shimmer * ray_vis;
                            add_px(p, x as f64, y as f64, pal.caustic, core);
                        }
                    }
                }
            }
        }

        // 4. Deep background Vallisneria blades filling lower rear crevices & banks
        let back_n = if wide {
            22
        } else if d.tall {
            10
        } else if compact {
            7
        } else {
            12
        };
        for i in 0..back_n {
            let fi = i as f64;
            let nx = (fi + 0.5) / back_n as f64 + (hash1(fi * 11.7 + self.seed) - 0.5) * 0.05;
            let edge_boost = if !(0.28..=0.72).contains(&nx) {
                1.0
            } else {
                0.45
            };
            let hf = (0.20 + hash1(fi * 31.3 + self.seed) * 0.36) * edge_boost;
            let bx = tank_l + clamp01(nx) * tank_w;
            let by = self.ground_y(bx, w, sub_top, h, wide) - 0.2;
            self.draw_plant_blade(
                p,
                bx,
                by,
                col_h * hf,
                base_surf_y + 0.6,
                work,
                fi + 100.0,
                pal.plant_back,
                pal.plant_back,
                pal.plant_dark,
                false,
                false,
                None,
            );
        }

        // 5. Sculpted multi-tone river sand & pebble substrate + sunlit floor caustics
        for x in 0..p.w {
            let fx = x as f64;
            let top_y = self.ground_y(fx, w, sub_top, h, wide);
            let y0 = top_y.floor().max(0.0) as usize;
            let mut c_lift = 0.0_f64;
            for &(cx, cw, cs) in floor_caustics.iter().take(ray_count) {
                let d_ray = (fx - cx).abs() / cw.max(0.5);
                if d_ray < 1.0 {
                    c_lift = c_lift.max((1.0 - d_ray * d_ray) * cs * 0.85);
                }
            }
            for y in y0..p.h {
                let grain = hash1(fx * 37.0 + y as f64 * 91.0 + self.seed);
                let depth_s = (y - y0) as f64 / p.h.saturating_sub(y0).max(1) as f64;
                let mut c = if y == y0 {
                    if grain > 0.62 {
                        pal.sand_hi
                    } else {
                        pal.sand_mid
                    }
                } else if grain > 0.82 && depth_s < 0.7 {
                    pal.pebble
                } else if grain > 0.48 && depth_s < 0.55 {
                    pal.sand_mid
                } else {
                    pal.sand_lo
                };
                if y == y0 && c_lift > 0.03 {
                    c = mix(c, pal.caustic, clamp01(c_lift));
                }
                p.set(fx, y as f64, c, false);
            }
        }

        // 6. Buried rounded Iwagumi Seiryu dragon-stones
        let stone_spots: &[(f64, f64, f64)] = if wide {
            &[
                (0.16, 4.0, 2.4),
                (0.22, 2.5, 1.6),
                (0.66, 4.8, 3.0),
                (0.74, 3.0, 2.0),
                (0.84, 3.6, 2.2),
            ]
        } else if d.tall {
            &[(0.22, 4.2, 3.2), (0.34, 2.6, 1.9), (0.80, 3.6, 2.6)]
        } else if !compact {
            &[(0.18, 3.0, 1.9), (0.74, 3.8, 2.5), (0.82, 2.4, 1.6)]
        } else if p.w >= 26 {
            &[(0.76, 2.4, 1.4)]
        } else {
            &[]
        };
        for &(nx, rx, ry) in stone_spots {
            let scx = tank_l + nx * tank_w;
            let scy = self.ground_y(scx, w, sub_top, h, wide) + 0.3;
            let x0 = (scx - rx).floor().max(0.0) as usize;
            let x1 = ((scx + rx).ceil() as usize).min(p.w);
            let y0 = (scy - ry).floor().max(0.0) as usize;
            let y1 = ((scy + 0.8).ceil() as usize).min(p.h);
            for y in y0..y1 {
                for x in x0..x1 {
                    let dx = (x as f64 - scx) / rx.max(1.0);
                    let dy = (y as f64 - scy) / ry.max(1.0);
                    // Subtle faceted Seiryu stone ridge line
                    let ridge = 0.14 * (dx * 3.5 + nx * 12.0).sin();
                    if dx * dx + (dy - ridge).powi(2) <= 1.0 {
                        let c = if dy < -0.32 && dx < 0.25 {
                            pal.rock_hi
                        } else if dx > 0.38 || dy > 0.25 {
                            pal.rock_dark
                        } else {
                            pal.rock
                        };
                        p.set(x as f64, y as f64, c, !compact);
                    }
                }
            }
        }

        // Tall mode sunken terracotta amphora resting tilted on the sandy floor
        if d.tall && p.w >= 16 {
            let ax = tank_l + tank_w * 0.62;
            let ay = sub_top - 1.8;
            for dy in -2i32..=2 {
                for dx in -4i32..=3 {
                    let fx = dx as f64 / 3.8;
                    let fy = dy as f64 / 2.1;
                    if fx * fx + fy * fy <= 1.0 {
                        let c = if dy < 0 && dx > -2 {
                            pal.amphora_hi
                        } else if dy > 0 {
                            mix(pal.amphora, 0x160d12, 0.38)
                        } else {
                            pal.amphora
                        };
                        p.set(ax + dx as f64, ay + dy as f64, c, true);
                    }
                }
            }
            // Amphora neck lip & dark hollow mouth
            p.set(ax - 4.0, ay - 0.6, pal.amphora_hi, true);
            p.set(ax - 4.0, ay + 0.6, pal.amphora, true);
            p.set(ax - 4.5, ay, 0x0d090d, true);
            if d.night > 0.28 || self.k_blue > 0.25 {
                p.lamp(ax + 1.0, ay - 2.2, pal.moss_glow);
            } else {
                p.set(ax + 1.0, ay - 2.2, pal.plant_hi, true);
            }
        }

        // 7. Mid red Rotala accent stems + bright foreground lime-emerald sword/kelp forest
        let glow_active = d.night > 0.30 || self.k_blue > 0.25;
        let rotala_spots: &[(f64, f64)] = if wide {
            &[(0.19, 0.56), (0.24, 0.44), (0.76, 0.52), (0.81, 0.42)]
        } else if d.tall {
            &[(0.18, 0.28), (0.82, 0.26)]
        } else if !compact {
            &[(0.21, 0.54), (0.79, 0.48)]
        } else if p.w >= 26 {
            &[(0.20, 0.50)]
        } else {
            &[]
        };
        for (ri, &(nx, hf)) in rotala_spots.iter().enumerate() {
            let bx = tank_l + nx * tank_w;
            let by = self.ground_y(bx, w, sub_top, h, wide) - 0.2;
            self.draw_plant_blade(
                p,
                bx,
                by,
                col_h * hf,
                base_surf_y + 0.7,
                work,
                ri as f64 + 50.0,
                pal.rotala_dark,
                pal.rotala_dark,
                pal.rotala_hi,
                false,
                true,
                None,
            );
        }

        let fg_plants = if wide {
            16
        } else if d.tall {
            8
        } else if compact {
            6
        } else {
            10
        };
        for i in 0..fg_plants {
            let fi = i as f64;
            let left = i % 2 == 0;
            let nx = if d.tall {
                if left {
                    0.05 + hash1(fi * 19.1 + self.seed) * 0.14
                } else {
                    0.81 + hash1(fi * 23.7 + self.seed) * 0.14
                }
            } else if left {
                0.04 + hash1(fi * 19.1 + self.seed) * (if wide { 0.24 } else { 0.22 })
            } else {
                (if wide { 0.73 } else { 0.75 })
                    + hash1(fi * 23.7 + self.seed) * (if wide { 0.23 } else { 0.21 })
            };
            let hf = if d.tall {
                0.48 + hash1(fi * 43.3 + self.seed) * 0.42
            } else if compact {
                0.42 + hash1(fi * 43.3 + self.seed) * 0.36
            } else {
                0.38 + hash1(fi * 43.3 + self.seed) * 0.46
            };
            let bx = tank_l + nx * tank_w;
            let by = self.ground_y(bx, w, sub_top, h, wide) - 0.2;
            let tip_glow = if glow_active && i % 3 == 0 {
                Some(mix(
                    pal.plant_hi,
                    pal.moss_glow,
                    (d.night * 0.85).max(self.k_blue * 0.82),
                ))
            } else {
                None
            };
            self.draw_plant_blade(
                p,
                bx,
                by,
                col_h * hf,
                base_surf_y + 0.6,
                work,
                fi,
                pal.plant_dark,
                pal.plant_mid,
                pal.plant_hi,
                d.tall || i % 3 == 0,
                false,
                tip_glow,
            );
        }

        // 8. Smooth arched textured bogwood driftwood crowned with bright green moss tufts
        let arch_l = tank_l + tank_w * (if wide { 0.27 } else { 0.22 });
        let arch_r = tank_l + tank_w * (if wide { 0.54 } else { 0.60 });
        let arch_h = if d.tall {
            (col_h * 0.14).clamp(3.0, 9.0)
        } else if compact {
            (col_h * 0.36).clamp(1.6, 2.8)
        } else {
            (col_h * 0.34).clamp(2.8, 6.2)
        };
        let arch_steps = ((arch_r - arch_l) * 1.6).ceil().max(6.0) as usize;
        for i in 0..=arch_steps {
            let f = i as f64 / arch_steps as f64;
            let ax = lerp(arch_l, arch_r, f);
            let curve = (f * PI).sin().powf(0.82);
            let ay = sub_top - curve * arch_h;
            p.set(ax, ay, pal.wood_hi, true);
            if ay + 0.9 <= sub_top + 0.4 && (!compact || f < 0.26 || f > 0.74) {
                p.set(ax, ay + 0.9, pal.wood, true);
            }
            if !compact && ay + 1.8 <= sub_top + 0.4 && (f < 0.20 || f > 0.80) {
                p.set(ax, ay + 1.8, pal.wood_dark, true);
            }
            // Small graceful forked driftwood spur
            if !compact && i == (arch_steps * 2) / 5 && ay - 1.8 > base_surf_y {
                p.set(ax - 1.0, ay - 0.9, pal.wood_hi, true);
                p.set(ax - 2.0, ay - 1.7, pal.wood, true);
            }
            // Tiny bright green moss tufts crowning the arch (softly glowing at night!)
            let is_moss = i == arch_steps / 4 || i == arch_steps / 2 || i == (arch_steps * 3) / 4;
            if is_moss && ay - 0.9 > base_surf_y {
                if glow_active && i != arch_steps / 2 {
                    p.lamp(
                        ax,
                        ay - 0.85,
                        mix(pal.plant_hi, pal.moss_glow, d.night.max(self.k_blue)),
                    );
                } else {
                    p.set(ax, ay - 0.85, pal.plant_hi, true);
                }
            }
        }
        // Tall cylinder tank secondary mid-column driftwood branch
        if d.tall && col_h > 26.0 {
            let shelf_y = base_surf_y + col_h * 0.50;
            let shelf_len = tank_w * 0.42;
            for i in 0..(shelf_len.ceil() as usize) {
                let f = i as f64 / shelf_len.max(1.0);
                let sx = tank_l + 1.0 + i as f64;
                let sy = shelf_y - (f * 1.5).sin() * 2.2;
                p.set(sx, sy, pal.wood_hi, true);
                if f < 0.7 {
                    p.set(sx, sy + 1.0, pal.wood, true);
                }
                if glow_active && i == (shelf_len * 0.62) as usize {
                    p.lamp(sx, sy - 1.0, pal.moss_glow);
                } else if i == (shelf_len * 0.35) as usize {
                    p.set(sx, sy - 1.0, pal.plant_hi, true);
                }
            }
        }

        // 9. Bottom-dwelling tank life: grazing cherry shrimp & speckled corydoras catfish!
        if p.w >= 26 && col_h >= 4.0 {
            // Tiny bright red cherry shrimp grazing slowly across the driftwood arch
            let sf = 0.24 + 0.52 * (0.5 + 0.5 * (self.critter_t * 0.85 + self.seed).sin());
            let sdir = if (self.critter_t * 0.85 + self.seed).cos() >= 0.0 {
                1.0
            } else {
                -1.0
            };
            let sh_x = lerp(arch_l, arch_r, sf);
            let sh_y =
                (sub_top - (sf * PI).sin().powf(0.82) * arch_h - 0.85).max(base_surf_y + 1.0);
            p.set(sh_x, sh_y, pal.shrimp, true);
            p.set(
                sh_x - sdir,
                sh_y + 0.2,
                mix(pal.shrimp, 0xffc8bc, 0.35),
                true,
            );
        }
        if p.w >= 40 && col_h >= 6.0 {
            // Cute speckled corydoras catfish scuttling/resting along the sandy floor
            let raw = (self.critter_t * 0.55 + self.seed * 2.1).sin();
            // Slight flat plateau near extremes so it pauses calmly to forage
            let cf = 0.5 + 0.34 * (raw * 1.25).clamp(-1.0, 1.0);
            let cdir = if (self.critter_t * 0.55 + self.seed * 2.1).cos() >= 0.0 {
                1.0
            } else {
                -1.0
            };
            let cx = tank_l + cf * tank_w;
            let cy = (self.ground_y(cx, w, sub_top, h, wide) - 0.8).max(base_surf_y + 1.5);
            p.set(cx + cdir * 0.8, cy, pal.cory_hi, true);
            p.set(cx, cy, pal.cory, true);
            p.set(cx - cdir, cy, pal.cory_hi, true);
            if !compact {
                p.set(cx, (cy - 0.7).max(base_surf_y + 1.2), pal.cory, true);
            }
        }

        // 10. Companion species tank-mates (`Crew`): gourami/danio & striped angelfish!
        let home_x = (arch_l + arch_r) * 0.5;
        let home_y = (sub_top - 1.5).max(base_surf_y + 1.5);
        for m in &self.crew.mates {
            let fc = companion_color(m.slot, m.seed);
            let fc_hi = mix(fc, 0xffffff, 0.42);
            let fc_sh = mix(fc, 0x0a1222, 0.34);
            let slot_nx = match m.slot % 4 {
                0 => 0.24,
                1 => 0.78,
                2 => 0.35,
                _ => 0.66,
            };
            let slot_ny = match m.slot % 4 {
                0 => 0.28,
                1 => 0.56,
                2 => 0.68,
                _ => 0.26,
            };
            let m_rest = resting(Some(m)) || rest;
            let rate = 0.011 + m.slot as f64 * 0.002;
            let ang = d.t * rate + m.seed * TAU;
            let roam_x = if m_rest {
                (self.phase * 0.14 + m.seed * TAU).sin() * 0.35
            } else {
                ang.cos() * (tank_w * 0.16).min(10.0) * m.busy
            };
            let roam_y = (d.t * 0.014 + m.seed * 6.0).sin()
                * if m_rest { 0.18 } else { 0.80 * m.busy + 0.18 };
            let target_x = (tank_l + slot_nx * tank_w + roam_x)
                .clamp(tank_l + 2.5, (tank_r - 2.5).max(tank_l + 2.5));
            let target_y = lerp(
                base_surf_y + 1.6,
                (sub_top - 1.6).max(base_surf_y + 1.6),
                slot_ny,
            ) + roam_y;
            let fx = lerp(home_x, target_x, m.here);
            let fy = lerp(home_y, target_y, m.here)
                .clamp(base_surf_y + 1.2, (sub_top - 1.0).max(base_surf_y + 1.2));
            let fdir = if m_rest {
                if m.slot % 2 == 0 {
                    1.0
                } else {
                    -1.0
                }
            } else if ang.sin() <= 0.0 {
                1.0
            } else {
                -1.0
            };

            // Crisp chunky 4-5 px individual species silhouettes (pure QUAD `keep: true`)
            if !compact && m.slot % 2 == 1 {
                // Tall graceful striped angelfish silhouette
                p.set(fx + fdir, fy, fc_hi, true);
                p.set(fx, fy, fc, true);
                p.set(fx - fdir, fy, fc_sh, true);
                p.set(fx - fdir * 2.0, fy, fc_hi, true);
                p.set(fx, (fy - 1.0).max(base_surf_y + 0.8), fc_hi, true);
                p.set(fx, (fy + 1.0).min(sub_top - 0.6), fc, true);
            } else {
                // Sleek dwarf gourami / gold danio silhouette
                p.set(fx + fdir, fy, fc_hi, true);
                p.set(fx, fy, fc, true);
                p.set(fx - fdir, fy, fc, true);
                p.set(fx - fdir * 2.0, fy, fc_hi, true);
                if !compact {
                    p.set(
                        fx - fdir * 0.5,
                        (fy - 0.8).max(base_surf_y + 0.8),
                        fc_sh,
                        true,
                    );
                }
            }
            if m.waiting && beckon(m, d.t) {
                let ring_y = lerp(
                    fy * 2.0 - 2.5,
                    base_surf_y * 2.0 + 1.5,
                    (d.t * 0.032).fract(),
                );
                draw_bubble_ring(
                    p,
                    fx + fdir * 1.4,
                    ring_y,
                    1.5,
                    base_surf_y * 2.0,
                    0xfff4b0,
                    0xffe066,
                    0xc8a438,
                );
                p.lamp(fx + fdir, fy, 0xffe066);
            } else if d.night > 0.35 && !m_rest {
                p.lamp(fx, fy, mix(fc, 0xffffff, 0.28));
            }
            if finished(Some(m)) {
                safe_dot(p, fx, (fy * 2.0 - 2.0).max(0.0), pal.caustic);
            }
            if failed(Some(m)) {
                safe_dot(
                    p,
                    fx,
                    (fy * 2.0 - 2.0 - (1.0 - m.here) * 5.0).max(0.0),
                    pal.bubble,
                );
            }
        }

        // 11. Subtle curved glass lily-pipe outflow on upper-left wall
        if p.w >= 36 && p.h >= 10 {
            let py = (base_surf_y + 1.2).min(sub_top - 2.0);
            blend_px(p, tank_l + 0.4, py, pal.glass_rim, 0.72, false);
            blend_px(p, tank_l + 1.4, py + 0.5, pal.glass_rim, 0.58, false);
            blend_px(
                p,
                tank_l + 0.4,
                (py - 1.0).max(0.0),
                pal.glass_rim,
                0.55,
                false,
            );
        }

        // 12. Hero Halfmoon Betta fish (bold foreground star!)
        let bx = tank_l + self.betta_nx * tank_w;
        let by = lerp(
            base_surf_y + (if compact { 1.8 } else { 2.6 }),
            (sub_top - (if compact { 1.6 } else { 2.4 })).max(base_surf_y + 1.8),
            self.betta_ny,
        ) + (self.phase * 0.48).sin() * lerp(0.14, 0.30, work);
        self.draw_betta(
            p,
            &pal,
            bx,
            by,
            self.betta_dir,
            work,
            d,
            col_h,
            base_surf_y,
            sub_top,
        );

        // 13. Cohesive shimmering cardinal-tetra school (drawn with `safe_dot` over open water!)
        let max_tetra = if wide && p.w >= 120 {
            18
        } else if wide {
            15
        } else if d.tall {
            13
        } else if p.w >= 40 {
            11
        } else if p.w >= 24 {
            6
        } else {
            3
        };
        let active_tetra = if rest {
            (max_tetra / 3).clamp(2, 6)
        } else {
            (max_tetra as f64 * lerp(0.55, 1.0, work)).round() as usize
        };
        let night_bio = d.night > 0.32 || self.k_blue > 0.35;
        for i in 0..active_tetra {
            let fi = i as f64;
            let (tx, ty, tdir) = if rest {
                // Quiet resting cluster hovering peacefully among the left aquatic leaves
                let rx = tank_l
                    + tank_w * (0.14 + hash1(fi * 13.3 + self.seed) * 0.17)
                    + (self.phase * 0.32 + fi * 1.4).sin() * 0.45;
                let ry = lerp(
                    base_surf_y + 1.8,
                    (sub_top - 1.6).max(base_surf_y + 1.8),
                    0.34 + hash1(fi * 29.7 + self.seed) * 0.38,
                ) + (self.phase * 0.36 + fi * 2.1).cos() * 0.22;
                (rx, ry, 1.0)
            } else {
                // Synchronized wall-to-wall sweeping figure-8 school ribbon!
                let lag = fi * lerp(0.08, 0.14, work);
                let st = self.school_t - lag;
                let amp_x = lerp(0.24, 0.42, work);
                let amp_y = if d.tall {
                    lerp(0.22, 0.34, work)
                } else {
                    lerp(0.14, 0.28, work)
                };
                let spread_x = (hash1(fi * 17.3 + self.seed) - 0.5) * 4.2;
                let spread_y =
                    (hash1(fi * 41.9 + self.seed) - 0.5) * if d.tall { 5.0 } else { 2.4 };
                let rx = tank_l + tank_w * (0.50 + st.sin() * amp_x) + spread_x;
                let ry = lerp(
                    base_surf_y + 1.4,
                    (sub_top - 1.4).max(base_surf_y + 1.4),
                    0.42 + (st * 2.0).sin() * amp_y,
                ) + spread_y
                    + (self.phase * 0.42 + fi * 1.9).sin() * 0.22;
                let dir = if st.cos() >= 0.0 { 1.0 } else { -1.0 };
                (rx, ry, dir)
            };
            let cx = tx.clamp(tank_l + 1.0, (tank_r - 1.0).max(tank_l + 1.0));
            let cy = ty.clamp(base_surf_y + 1.1, (sub_top - 1.0).max(base_surf_y + 1.1));
            let dy = cy * 2.0;
            if night_bio {
                // Bioluminescent neon-cyan dot + faint trailing blue glow
                safe_dot(p, cx, dy, pal.tetra_stripe);
                if !rest {
                    safe_dot(p, cx - tdir * 1.2, dy, pal.tetra_trail);
                    if i % 2 == 0 {
                        let col_i = (cx as usize) >> 1;
                        let row_i = (dy as usize) >> 2;
                        if !cell_has_keep(p, col_i, row_i) {
                            add_px(p, cx, cy, pal.tetra_trail, 0.24 * d.night.max(self.k_blue));
                        }
                    }
                }
            } else {
                // Vivid electric-cyan upper stripe + crimson belly
                safe_dot(p, cx, dy, pal.tetra_stripe);
                safe_dot(p, cx - tdir * 0.9, dy + 1.0, pal.tetra_belly);
            }
        }

        // 14. Slow hollow ringed braille CO2 pearling & lily-pipe bubbles (`safe_dot`)
        let min_dot_y = (base_surf_y * 2.0).max(0.0);
        for b in &self.bubbles {
            let rise = clamp01((b.y_start - b.y) / (b.y_start - min_dot_y).max(4.0));
            let sx = if b.spiral {
                b.x + (rise * TAU * 2.2 + self.phase * 0.55 + b.wobble).sin() * 2.8
            } else {
                b.x + (self.phase * 0.55 * b.freq + b.wobble).sin() * (0.45 + b.r0 * 0.25)
            };
            if sx < tank_l + 0.5 || sx > tank_r - 0.5 || b.y < min_dot_y {
                continue;
            }
            let r = (b.r0 + rise * 0.35).min(2.0);
            let fade = clamp01(b.life * 1.6);
            let hi = if b.bright {
                pal.bubble_hi
            } else {
                mix(pal.water_mid, pal.bubble_hi, fade)
            };
            let mid = mix(pal.water_mid, pal.bubble, fade);
            let dim = mix(pal.water_bot, pal.bubble_dim, fade);
            draw_bubble_ring(p, sx, b.y, r, min_dot_y, hi, mid, dim);
        }

        // Calm surface foam pop sparkles where bubbles meet the meniscus
        for pop in &self.pops {
            let sy = self.surface_y(pop.x, base_surf_y, work) * 2.0;
            let spread = lerp(0.4, if pop.big { 2.4 } else { 1.4 }, pop.age);
            let col = mix(pal.surface, pal.water_top, pop.age * 0.72);
            safe_dot(p, pop.x - spread, sy, col);
            safe_dot(p, pop.x + spread, sy, col);
            if pop.big && pop.age < 0.45 && sy >= 1.0 {
                safe_dot(p, pop.x, sy - 1.0, pal.bubble_hi);
            }
        }

        // 15. Rimless glass tank vertical side reflection edges
        if p.w >= 18 {
            let y0 = base_surf_y.floor().max(0.0) as usize;
            for y in y0..p.h {
                let fy = y as f64;
                blend_px(p, 0.0, fy, pal.glass_rim, 0.54, false);
                blend_px(p, w - 1.0, fy, pal.glass_rim, 0.46, false);
            }
        }

        // 16. Stirred hazy amber-grey substrate silt settling slowly under Smoke tint
        if self.k_smoke > 0.04 {
            let y0 = base_surf_y.floor().max(0.0) as usize;
            for y in y0..p.h {
                let depth = clamp01((y as f64 - base_surf_y) / (h - base_surf_y).max(1.0));
                for x in 0..p.w {
                    let wave = 0.5
                        + 0.5
                            * ((x as f64 * 0.14 + self.phase * 0.18).sin()
                                * (y as f64 * 0.34 - self.phase * 0.12).cos());
                    let a = self.k_smoke * (0.16 + 0.34 * depth) * (0.68 + 0.32 * wave);
                    blend_px(p, x as f64, y as f64, pal.silt, a, false);
                }
            }
            let specks = ((p.w * p.h) as f64 * 0.025 * self.k_smoke).clamp(4.0, 26.0) as usize;
            for i in 0..specks {
                let fi = i as f64;
                let sx = tank_l
                    + (hash1(fi * 23.1 + self.seed) * tank_w + self.phase * 0.25)
                        .rem_euclid(tank_w);
                let sy = lerp(
                    base_surf_y * 2.0 + 2.0,
                    sub_top * 2.0,
                    0.42 + hash1(fi * 61.7 + self.seed) * 0.56,
                ) + (self.phase * 0.22 + fi).sin() * 1.2;
                safe_dot(p, sx, sy, pal.silt_dot);
            }
        }
    }
}

impl Scene for Aquarium {
    fn dials(&mut self) -> &mut Dials {
        &mut self.ps.dials
    }

    fn ensure(&mut self, columns: usize, rows: usize) {
        self.ps.ensure(columns, rows);
    }

    fn step(&mut self) {
        let d = self.ps.step();
        if d.columns == 0 || d.rows == 0 {
            return;
        }
        let work = work_factor(&self.ps.dials, d.level);
        let rest = self.ps.dials.at_rest();
        self.crew
            .update(&self.ps.dials.agents, self.ps.dials.coverage_boost);
        self.k_smoke = ease_tint(self.k_smoke, d.tint == Tint::Smoke);
        self.k_blue = ease_tint(self.k_blue, d.tint == Tint::Blue);

        // Deliberately SLOW, calm, hypnotic real-tank pace!
        self.phase += if rest { 0.010 } else { 0.018 + work * 0.032 };
        self.critter_t += if rest { 0.004 } else { 0.008 + work * 0.014 };
        self.current = approach(
            self.current,
            if rest { 0.02 } else { 0.12 + work * 0.56 },
            0.018,
        );

        if rest {
            // Hover serenely beside the driftwood arch, gently feathering silk fins
            let goal_x = 0.45 + (self.phase * 0.12).sin() * 0.014;
            let goal_y = if d.tall { 0.56 } else { 0.45 };
            self.betta_nx = approach(self.betta_nx, goal_x, 0.014);
            self.betta_ny = approach(self.betta_ny, goal_y, 0.014);
            self.betta_dir = approach(self.betta_dir, 1.0, 0.025);
        } else {
            self.swim_t += 0.008 + work * 0.020;
            self.school_t += 0.007 + work * 0.022;
            let amp_x = lerp(0.16, 0.34, work);
            let amp_y = if d.tall {
                lerp(0.18, 0.34, work)
            } else {
                lerp(0.10, 0.22, work)
            };
            let target_x = 0.50 + self.swim_t.sin() * amp_x;
            let target_y = 0.46 + (self.swim_t * 2.0).sin() * amp_y;
            let dx = target_x - self.betta_nx;
            self.betta_nx = approach(self.betta_nx, target_x, 0.024);
            self.betta_ny = approach(self.betta_ny, target_y, 0.024);
            if dx.abs() > 0.0018 {
                let want_dir = if dx > 0.0 { 1.0 } else { -1.0 };
                self.betta_dir = approach(self.betta_dir, want_dir, 0.055);
            }
        }

        // Slow rising pearling CO2 bubbles & gentle left-corner lily-pipe stream (vy -0.06..-0.18)
        let w = (d.columns * 2) as f64;
        let h = (d.rows * 2) as f64;
        let surf_dot_y = if d.tall {
            (h * 0.06).clamp(2.0, 5.0) * 2.0
        } else if h <= 8.0 {
            2.0
        } else {
            (h * 0.11).clamp(1.5, 3.2) * 2.0
        };
        let allow_rings = d.rows >= 6 && d.columns >= 20;
        let cap = if d.tall { 42 } else { 28 };
        let pearl_p = if rest { 0.009 } else { 0.045 + work * 0.14 };
        if self.rng.f() < pearl_p && self.bubbles.len() < cap {
            let from_amphora = d.tall && self.rng.f() < 0.32;
            let nx = if from_amphora {
                0.52 + self.rng.f() * 0.06
            } else if self.rng.f() < 0.5 {
                0.08 + self.rng.f() * 0.24
            } else {
                0.68 + self.rng.f() * 0.24
            };
            let y_start = if from_amphora {
                (h - 9.0).max(4.0) * 2.0
            } else {
                h * (0.58 + self.rng.f() * 0.26) * 2.0
            };
            let roll = self.rng.f();
            let r0 = if allow_rings && roll > 0.72 {
                1.20 + self.rng.f() * 0.55
            } else if allow_rings && roll > 0.45 {
                0.85 + self.rng.f() * 0.30
            } else {
                0.45
            };
            self.bubbles.push(Bubble {
                x: nx * w,
                y: y_start,
                y_start,
                r0,
                vy: -(0.06 + self.rng.f() * (0.06 + work * 0.05)),
                wobble: self.rng.f() * TAU,
                freq: 0.75 + self.rng.f() * 0.55,
                spiral: from_amphora,
                life: 1.0,
                bright: r0 >= 1.15,
            });
        }

        // Gentle left-corner glass lily-pipe aeration stream
        let lily_k = smoothstep(0.18, 0.90, work);
        if !rest && self.rng.f() < lily_k * 0.18 && self.bubbles.len() < cap {
            let y_start = h * (0.40 + self.rng.f() * 0.38) * 2.0;
            let r0 = if allow_rings && self.rng.f() > 0.58 {
                1.15 + self.rng.f() * 0.55
            } else if allow_rings && self.rng.f() > 0.35 {
                0.88
            } else {
                0.50
            };
            self.bubbles.push(Bubble {
                x: (2.2 + self.rng.f() * 2.6).min((w - 2.0).max(1.0)),
                y: y_start,
                y_start,
                r0,
                vy: -(0.09 + self.rng.f() * 0.09),
                wobble: self.rng.f() * TAU,
                freq: 0.85 + self.rng.f() * 0.5,
                spiral: d.tall,
                life: 1.0,
                bright: true,
            });
        }

        let drift_x = if rest { 0.0 } else { self.current * 0.032 };
        let mut popped: Vec<(f64, bool)> = Vec::new();
        for b in &mut self.bubbles {
            b.y += b.vy;
            b.x += drift_x;
            b.life -= 0.0022;
            if b.y <= surf_dot_y {
                popped.push((b.x, b.r0 >= 1.1));
                b.life = 0.0;
            }
        }
        self.bubbles
            .retain(|b| b.life > 0.0 && b.y > surf_dot_y && b.x >= 0.0 && b.x < w);

        for (px, big) in popped {
            if self.pops.len() < 10 {
                self.pops.push(Pop {
                    x: px,
                    age: 0.0,
                    big,
                });
            }
        }
        for pop in &mut self.pops {
            pop.age += 0.048;
        }
        self.pops.retain(|pop| pop.age < 1.0);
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
