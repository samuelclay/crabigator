//! Lighthouse: sculptural coastal headland beacon rising over golden dawn or
//! vibrant Atlantic azure skies, puffy shadowed cumulus clouds, 4 layered
//! parallax rolling ocean swells with foaming curling crests and breaker spray,
//! a slow stately dual rotating Fresnel beam illuminating both clouds and waves,
//! keeper's cottage, distant island & passing ship, companion trawlers, harbor
//! bell-buoy, and gliding gulls (zero lightning flashes).

use std::f64::consts::TAU;

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, resting, Crew};
use crate::flow::night::{moon_pixel, NIGHT_HORIZON, NIGHT_ZENITH};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, clamp01, hash1, luma, mix, noise1, smoothstep};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, blend_px, companion_color, custom_def, draw_night_sky,
    ease_tint, hero_tint, lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("lighthouse", 242.0, |seed| Box::new(Lighthouse::new(seed)));

#[derive(Clone, Debug)]
struct Splash {
    /// Position in braille dot coordinates.
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    life: f64,
}

#[derive(Debug)]
struct Lighthouse {
    ps: PixelScene,
    seed: f64,
    rng: Rng,
    crew: Crew,
    beam_angle: f64,
    beam_power: f64,
    wave_phase: f64,
    cloud_scroll: f64,
    ship_scroll: f64,
    fog_t: f64,
    k_smoke: f64,
    k_blue: f64,
    splashes: Vec<Splash>,
}

struct Pal {
    sky_top: u32,
    sky_bot: u32,
    sun_core: u32,
    sun_glow: u32,
    cloud_top: u32,
    cloud_shade: u32,
    island: u32,
    ship_hull: u32,
    ship_sail: u32,
    sea: [u32; 4],
    sea_deep: u32,
    sea_lip: u32,
    foam: u32,
    foam_shade: u32,
    ice_sheen: u32,
    rock_hi: u32,
    rock: u32,
    rock_dark: u32,
    tower_white_hi: u32,
    tower_white: u32,
    tower_white_shade: u32,
    stripe_hi: u32,
    stripe: u32,
    stripe_shade: u32,
    iron: u32,
    brass: u32,
    cottage_hi: u32,
    cottage: u32,
    roof_hi: u32,
    roof_shade: u32,
    lamp_warm: u32,
    beam: u32,
    buoy_red: u32,
    gull: u32,
    fog: u32,
    smoke_wisp: u32,
}

struct CloudSpec {
    x_off: f64,
    y_frac: f64,
    rx: f64,
    ry: f64,
    speed: f64,
}

const CLOUDS: [CloudSpec; 6] = [
    CloudSpec {
        x_off: 4.0,
        y_frac: 0.24,
        rx: 5.4,
        ry: 1.55,
        speed: 0.55,
    },
    CloudSpec {
        x_off: 20.0,
        y_frac: 0.44,
        rx: 4.2,
        ry: 1.25,
        speed: 0.42,
    },
    CloudSpec {
        x_off: 34.0,
        y_frac: 0.19,
        rx: 6.2,
        ry: 1.70,
        speed: 0.85,
    },
    CloudSpec {
        x_off: 50.0,
        y_frac: 0.36,
        rx: 4.8,
        ry: 1.40,
        speed: 0.72,
    },
    CloudSpec {
        x_off: 64.0,
        y_frac: 0.28,
        rx: 5.6,
        ry: 1.50,
        speed: 1.00,
    },
    CloudSpec {
        x_off: 78.0,
        y_frac: 0.48,
        rx: 3.9,
        ry: 1.15,
        speed: 0.62,
    },
];

const CLOUD_PERIOD: f64 = 90.0;

#[inline]
fn cell_is_solid(p: &Painter, cx: usize, cy: usize) -> bool {
    let cols = p.w >> 1;
    let rows = p.h >> 1;
    if cx >= cols || cy >= rows {
        return true;
    }
    let cell = cy * cols + cx;
    if p.lamps[cell] >= 0 {
        return true;
    }
    let k0 = (cy * 2) * p.w + cx * 2;
    p.keep[k0] != 0 || p.keep[k0 + 1] != 0 || p.keep[k0 + p.w] != 0 || p.keep[k0 + p.w + 1] != 0
}

#[inline]
fn safe_dot(p: &mut Painter, dx: f64, dy: f64, color: u32) {
    if !dx.is_finite() || !dy.is_finite() || dx < 0.0 || dy < 0.0 {
        return;
    }
    if dx >= p.dw as f64 || dy >= p.dh as f64 {
        return;
    }
    let ix = dx as usize;
    let iy = dy as usize;
    if cell_is_solid(p, ix >> 1, iy >> 2) {
        return;
    }
    p.dot(dx, dy, color);
}

#[inline]
fn clear_dot_px(p: &mut Painter, px: usize, py: usize) {
    let cols = p.w >> 1;
    if cols == 0 || px >= p.w || py >= p.h {
        return;
    }
    p.dots[(py >> 1) * cols + (px >> 1)] = 0;
}

fn clear_dots_on_solid(p: &mut Painter) {
    let cols = p.w >> 1;
    let rows = p.h >> 1;
    for r in 0..rows {
        for c in 0..cols {
            let cell = r * cols + c;
            if p.dots[cell] != 0 && cell_is_solid(p, c, r) {
                p.dots[cell] = 0;
            }
        }
    }
}

/// Draw a crisp flat-bottomed 3-dome puffy cumulus cloud with sunlit top and cool underside.
#[allow(clippy::too_many_arguments)]
fn draw_cumulus(
    p: &mut Painter,
    cx: f64,
    cy: f64,
    rx: f64,
    ry: f64,
    limit_y: usize,
    top_col: u32,
    shade_col: u32,
    alpha: f64,
) {
    if alpha <= 0.02 || rx < 0.8 || ry < 0.45 {
        return;
    }
    let y_bot = cy + ry * 0.44;
    let x0 = (cx - rx * 1.12).floor().max(0.0) as usize;
    let x1 = ((cx + rx * 1.12).ceil() as usize).min(p.w);
    let y0 = (cy - ry * 1.12).floor().max(0.0) as usize;
    let y1 = ((y_bot + 0.6).ceil() as usize).min(limit_y.min(p.h));
    let domes = [
        (cx - rx * 0.46, cy + ry * 0.14, rx * 0.56, ry * 0.72),
        (cx, cy - ry * 0.08, rx * 0.66, ry * 0.98),
        (cx + rx * 0.48, cy + ry * 0.15, rx * 0.53, ry * 0.68),
    ];
    for y in y0..y1 {
        let yf = y as f64 + 0.5;
        if yf > y_bot + 0.25 {
            continue;
        }
        let bot_fade = clamp01((y_bot + 0.25 - yf) * 2.4);
        let shade_k = smoothstep(cy - ry * 0.02, cy + ry * 0.30, yf);
        let col = mix(top_col, shade_col, shade_k);
        for x in x0..x1 {
            let xf = x as f64 + 0.5;
            let mut best = 2.0_f64;
            for &(dcx, dcy, drx, dry) in &domes {
                let dx = (xf - dcx) / drx;
                let dy = (yf - dcy) / dry;
                let r2 = dx * dx + dy * dy;
                if r2 < best {
                    best = r2;
                }
            }
            if best < 1.0 {
                let cov = clamp01((1.0 - best) * 2.8) * bot_fade;
                let a = cov * alpha;
                if a > 0.03 {
                    blend_px(p, x as f64, y as f64, col, a, false);
                    if a > 0.38 {
                        clear_dot_px(p, x, y);
                    }
                }
            }
        }
    }
}

impl Lighthouse {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 19.0 + 3.0),
            crew: Crew::new(4, 34.0, 42.0),
            beam_angle: 0.38,
            beam_power: f64::NAN,
            wave_phase: seed * 1.7,
            cloud_scroll: seed * 13.0,
            ship_scroll: seed * 29.0,
            fog_t: 0.0,
            k_smoke: 0.0,
            k_blue: 0.0,
            splashes: Vec::new(),
        }
    }

    fn palette(&self, d: &PixelDials, work: f64) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let sky_hue = hue.map(|h| shift_hue(h, -12.0));
        let sea_hue = hue.map(|h| shift_hue(h, 16.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;

        // Idle (1) = serene golden coastal dawn; active (2..10) = vibrant Atlantic azure day
        let day_prog = smoothstep(0.0, 0.52, work);

        let dawn_top = 0x5c8bcc;
        let dawn_bot = 0xf8c391;
        let active_top = mix(0x2473cc, 0x1a54a8, smoothstep(0.55, 1.0, work));
        let active_bot = mix(0xa2daf8, 0x7fc4ee, smoothstep(0.55, 1.0, work));

        let day_top = wash_tint(mix(dawn_top, active_top, day_prog), sky_hue, 0.54, 0.11);
        let day_bot = wash_tint(mix(dawn_bot, active_bot, day_prog), sky_hue, 0.50, 0.10);
        let night_top = wash_tint(NIGHT_ZENITH, sky_hue, 0.44, 0.05);
        let night_bot = wash_tint(mix(NIGHT_HORIZON, 0x0e1d36, 0.58), sky_hue, 0.52, 0.07);

        let sky_top = mix(day_top, night_top, n);
        let sky_bot = mix(day_bot, night_bot, n);

        let sun_core = mix(0xfff0c6, 0xfff8df, day_prog);
        let sun_glow = wash_tint(mix(0xffa963, 0xffe096, day_prog), sky_hue, 0.22, 0.06);

        // Crisp puffy clouds: pure sunlit white top + pale blue-grey flat underside
        let c_top_day = mix(0xfff4e8, 0xf8fcff, day_prog);
        let c_shd_day = mix(0xdfbdb3, 0xc0d5e8, day_prog);
        let cloud_top = mix(
            wash_tint(c_top_day, sky_hue, 0.14, 0.03),
            wash_tint(0x2c3b54, sky_hue, 0.36, 0.05),
            n,
        );
        let cloud_shade = mix(
            wash_tint(c_shd_day, sky_hue, 0.30, 0.05),
            wash_tint(0x162134, sky_hue, 0.38, 0.05),
            n,
        );

        // 4 lush turquoise -> teal -> indigo parallax wave layers
        let dawn_sea = [0x52b6c8, 0x399db8, 0x267f9f, 0x165b7b];
        let active_sea = [0x30a2cc, 0x1f84b4, 0x136696, 0x0b4570];
        let night_sea = [0x0f324a, 0x0b263b, 0x071b2d, 0x04101e];
        let mut sea = [0u32; 4];
        for i in 0..4 {
            let d_col = wash_tint(
                mix(dawn_sea[i], active_sea[i], day_prog),
                sea_hue,
                0.56,
                0.11,
            );
            let n_col = wash_tint(night_sea[i], sea_hue, 0.48, 0.07);
            sea[i] = apply_tints(mix(d_col, n_col, n), s, b, 0x56626c, 0.72, 0.72);
        }
        let sea_deep_base = mix(
            wash_tint(mix(0x0c344d, 0x06203d, day_prog), sea_hue, 0.52, 0.09),
            wash_tint(0x020711, sea_hue, 0.40, 0.05),
            n,
        );
        let sea_lip_base = mix(
            wash_tint(mix(0x88e0ea, 0x62d4ee, day_prog), sea_hue, 0.48, 0.11),
            wash_tint(0x2f7c92, sea_hue, 0.42, 0.07),
            n,
        );

        let foam_base = mix(0xf7fcff, 0xc4d8ea, n * 0.44);
        let foam_shade_base = mix(0xc2e0ed, 0x6c89a4, n * 0.50);

        let island_base = mix(
            wash_tint(mix(0x7d7a8b, 0x42667a, day_prog), sky_hue, 0.40, 0.05),
            0x0c1322,
            n * 0.90,
        );

        // Bold 3D-shaded white-and-accent striped tower (crisp whites kept untinted!)
        let stripe_nat = hero_tint(0xdc382c, hue, 0.21);
        let stripe_day = stripe_nat;
        let stripe = mix(stripe_day, mix(stripe_day, 0x101826, 0.46), n);
        let stripe_hi = mix(
            mix(stripe_day, 0xfff0e8, 0.22),
            mix(stripe, 0x6b7c96, 0.16),
            n,
        );
        let stripe_shade = mix(stripe, 0x090d16, 0.42);

        let tower_white_hi = mix(0xfcfaf4, 0x9aa8bf, n * 0.68);
        let tower_white = mix(0xeae7df, 0x738199, n * 0.74);
        let tower_white_shade = mix(0xaab3c2, 0x3b465a, n * 0.78);

        let rock_hi = mix(0x7c8089, 0x2e3748, n * 0.78);
        let rock = mix(0x4a4f59, 0x19202c, n * 0.84);
        let rock_dark = mix(0x2a2e37, 0x0c1019, n * 0.88);

        // Golden Fresnel beam; freezing cobalt-cyan beam on Blue context tint
        let beam_nat = mix(0xfff4c4, 0xffdb7a, n);
        let beam = if b > 0.01 {
            mix(beam_nat, 0x70dcff, b * 0.90)
        } else {
            beam_nat
        };
        let lamp_warm = if b > 0.01 {
            mix(0xffd266, 0x8ce4ff, b * 0.65)
        } else {
            0xffd266
        };

        let blue_sky_top = 0x182b4d;
        let blue_sky_bot = 0x486e9c;
        let mut st = apply_tints(sky_top, s, b, 0x727b84, 0.76, 0.68);
        let mut sb = apply_tints(sky_bot, s, b, 0x9aa3ac, 0.80, 0.68);
        if b > 0.01 {
            st = mix(st, blue_sky_top, b * 0.42 * (1.0 - n * 0.6));
            sb = mix(sb, blue_sky_bot, b * 0.38 * (1.0 - n * 0.6));
        }

        Pal {
            sky_top: st,
            sky_bot: sb,
            sun_core: apply_tints(sun_core, s, b, 0xd4d8dc, 0.75, 0.65),
            sun_glow: apply_tints(sun_glow, s, b, 0xb0b8c0, 0.78, 0.70),
            cloud_top: apply_tints(cloud_top, s, b, 0xc2c8ce, 0.72, 0.50),
            cloud_shade: apply_tints(cloud_shade, s, b, 0x848c94, 0.75, 0.55),
            island: apply_tints(island_base, s, b, 0x687078, 0.68, 0.58),
            ship_hull: mix(0x2d3a4b, 0x0b111c, n * 0.75),
            ship_sail: apply_tints(
                mix(0xf4f4f0, 0x7e90a8, n * 0.65),
                s,
                b,
                0xb6bec6,
                0.55,
                0.40,
            ),
            sea,
            sea_deep: apply_tints(sea_deep_base, s, b, 0x333c44, 0.68, 0.76),
            sea_lip: apply_tints(sea_lip_base, s, b, 0x7d8a94, 0.68, 0.55),
            foam: apply_tints(foam_base, s, b, 0xc4ccd2, 0.50, 0.35),
            foam_shade: apply_tints(foam_shade_base, s, b, 0x8e98a2, 0.55, 0.45),
            ice_sheen: mix(0xd8f4ff, 0x8ac4e6, n * 0.45),
            rock_hi: apply_tints(rock_hi, s, b, 0x686e75, 0.42, 0.46),
            rock: apply_tints(rock, s, b, 0x474c52, 0.42, 0.44),
            rock_dark: apply_tints(rock_dark, s, b, 0x2e3238, 0.40, 0.42),
            tower_white_hi: apply_tints(tower_white_hi, s, b, 0xcad0d6, 0.42, 0.32),
            tower_white: apply_tints(tower_white, s, b, 0xb8bec4, 0.42, 0.34),
            tower_white_shade: apply_tints(tower_white_shade, s, b, 0x828890, 0.42, 0.38),
            stripe_hi: apply_tints(stripe_hi, s, b, 0x7c8086, 0.55, 0.52),
            stripe: apply_tints(stripe, s, b, 0x6a6e74, 0.55, 0.52),
            stripe_shade: apply_tints(stripe_shade, s, b, 0x464a50, 0.55, 0.52),
            iron: mix(0x232a36, 0x0e121a, n * 0.72),
            brass: mix(0xebc65a, 0x99803c, n * 0.45),
            cottage_hi: apply_tints(
                mix(0xf4efe3, 0x768296, n * 0.72),
                s,
                b,
                0xb6bcc2,
                0.42,
                0.32,
            ),
            cottage: apply_tints(
                mix(0xd8d2c5, 0x525d70, n * 0.76),
                s,
                b,
                0x969ca2,
                0.42,
                0.35,
            ),
            roof_hi: apply_tints(stripe, s, b, 0x62676d, 0.50, 0.48),
            roof_shade: apply_tints(stripe_shade, s, b, 0x44494f, 0.50, 0.48),
            lamp_warm,
            beam: apply_tints(beam, s, b, 0xdce2e8, 0.42, 0.16),
            buoy_red: 0xff3b30,
            gull: mix(0xf6f9fc, 0x90a4bd, n * 0.55),
            fog: mix(0xd2dae0, 0x445264, n * 0.72),
            smoke_wisp: mix(0xe6ecf2, 0x7d8a9e, n * 0.62),
        }
    }

    fn sea_base_for(h: f64, work: f64, tall: bool) -> f64 {
        if tall {
            let frac = lerp(0.76, 0.63, work);
            (h * frac).clamp(4.0, (h - 4.0).max(4.0))
        } else {
            // Swells gracefully upward from serene ~32% dawn tide to lush ~47% rolling waves
            let frac = lerp(0.68, 0.53, work);
            (h * frac).clamp(2.5, (h - 2.0).max(2.5))
        }
    }

    /// Asymmetric rolling ocean swell traveling smoothly leftward toward the headland.
    fn wave_surface(&self, x: f64, base_y: f64, work: f64, layer: usize) -> (f64, f64) {
        let (freq, speed, amp_scale, phase_off) = match layer {
            0 => (0.085, 0.46, 0.42, 0.8),
            1 => (0.112, 0.68, 0.68, 2.3),
            2 => (0.138, 0.92, 0.94, 4.1),
            _ => (0.168, 1.18, 1.18, 1.5),
        };
        let amp = (0.10 + work * 1.18) * amp_scale;
        let ph = x * freq + self.wave_phase * speed + phase_off + self.seed * 0.7;
        // Steepened front face + graceful long back slope (smooth sinusoid harmonics)
        let primary = ph.sin() + 0.24 * (ph * 2.0 - 0.55).sin();
        let swell = (x * (freq * 0.48) + self.wave_phase * (speed * 0.42) + self.seed).cos()
            * (0.06 + work * 0.42)
            * amp_scale;
        let y = base_y + primary * amp + swell;
        // Approximate x-slope (positive means downward to right -> left face is sunlit!)
        let slope = (ph.cos() + 0.48 * (ph * 2.0 - 0.55).cos()) * amp * freq;
        (y, slope)
    }

    fn render(&self, p: &mut Painter, d: &PixelDials) {
        if p.w == 0 || p.h == 0 {
            return;
        }
        let w = p.w as f64;
        let h = p.h as f64;
        let work = work_factor(&self.ps.dials, d.level);
        let at_rest = self.ps.dials.at_rest();
        let pal = self.palette(d, work);
        let day_prog = smoothstep(0.0, 0.52, work);

        let bp_raw = if self.beam_power.is_nan() {
            if at_rest {
                0.0
            } else {
                0.42 + work * 0.58
            }
        } else {
            self.beam_power
        };
        let bp = bp_raw * (1.0 - self.k_smoke * 0.38);

        let sea_base = Self::sea_base_for(h, work, d.tall);
        let sky_bottom_py = ((sea_base + 2.5).ceil() as usize).min(p.h);
        let horizon_py = (sea_base.floor() as usize).clamp(1, p.h);

        // 1. Smooth coastal sky gradient (warm golden dawn at idle -> crisp Atlantic azure)
        for y in 0..sky_bottom_py {
            let fy = clamp01(y as f64 / sea_base.max(1.0));
            let row_sky = mix(pal.sky_top, pal.sky_bot, fy.powf(0.82));
            for x in 0..p.w {
                p.set(x as f64, y as f64, row_sky, false);
            }
        }

        // 2. Low golden dawn sun (lifts & brightens as day wakes; hides smoothly at night)
        let sun_vis = (1.0 - d.night) * (1.0 - self.k_smoke * 0.72);
        let sun_x = if d.tall { w * 0.76 } else { w * 0.73 };
        let sun_y = if d.tall {
            lerp(sea_base - 4.0, h * 0.16, day_prog)
        } else {
            lerp(
                (sea_base - 1.0).max(1.0),
                (sea_base * 0.34).max(1.0),
                day_prog,
            )
        };
        if sun_vis > 0.04 && sea_base >= 2.5 {
            let glow_r = lerp(6.8, 5.2, day_prog) * (if d.tall { 1.35 } else { 1.0 });
            soft_orb(
                p,
                sun_x,
                sun_y,
                glow_r,
                pal.sun_glow,
                sun_vis * lerp(0.62, 0.36, day_prog),
                false,
            );
            let disc_r = if d.tall {
                2.4
            } else {
                (h * 0.11).clamp(1.2, 2.2)
            };
            let x0 = (sun_x - disc_r - 1.0).floor().max(0.0) as usize;
            let x1 = ((sun_x + disc_r + 1.0).ceil() as usize).min(p.w);
            let y0 = (sun_y - disc_r * 0.6 - 1.0).floor().max(0.0) as usize;
            let y1 = ((sun_y + disc_r * 0.6 + 1.0).ceil() as usize).min(horizon_py);
            for y in y0..y1 {
                for x in x0..x1 {
                    let dx = x as f64 + 0.5 - sun_x;
                    let dy = (y as f64 + 0.5 - sun_y) * 2.0;
                    let dist = (dx * dx + dy * dy).sqrt();
                    if dist < disc_r + 0.5 {
                        let cov = clamp01(disc_r + 0.5 - dist) * sun_vis;
                        blend_px(p, x as f64, y as f64, pal.sun_core, cov, false);
                    }
                }
            }
        }

        // 3. Crisp serene night stars & shared Flow moon
        let sky_dim = (self.k_smoke * 0.85).min(0.92);
        draw_night_sky(
            p,
            d.columns,
            d.rows,
            d.tall,
            horizon_py,
            d.night,
            d.t,
            self.seed,
            !d.tall || d.rows >= 6,
            sky_dim,
        );

        // 4. Multi-layer scrolling puffy shadowed cumulus clouds across 100% of sky width
        let cloud_alpha = lerp(0.88, 0.42, d.night) * (1.0 - self.k_smoke * 0.45);
        let size_scale = if d.tall {
            (w / 40.0).clamp(0.75, 1.35)
        } else {
            (sea_base / 10.5).clamp(0.50, 1.35)
        };
        let tiles = ((w + 24.0) / CLOUD_PERIOD).ceil().max(1.0) as i32;
        for cl in &CLOUDS {
            let cy = if d.tall {
                2.0 + cl.y_frac * (sea_base * 0.46)
            } else {
                0.7 + cl.y_frac * (sea_base * 0.58)
            };
            let rx = cl.rx * size_scale * (if d.tall { 1.15 } else { 1.0 });
            let ry = (cl.ry * size_scale).clamp(0.65, (sea_base * 0.30).max(0.65));
            let base_x = (cl.x_off - self.cloud_scroll * cl.speed + self.seed * 7.0)
                .rem_euclid(CLOUD_PERIOD);
            for tile in -1..=tiles {
                let cx = base_x + tile as f64 * CLOUD_PERIOD;
                if cx + rx * 1.2 < 0.0 || cx - rx * 1.2 > w {
                    continue;
                }
                draw_cumulus(
                    p,
                    cx,
                    cy,
                    rx,
                    ry,
                    horizon_py,
                    pal.cloud_top,
                    pal.cloud_shade,
                    cloud_alpha,
                );
            }
        }

        // 5. Distant low coastal headland / island silhouette along far horizon
        if !d.tall && w >= 26.0 && sea_base >= 3.5 {
            let isl_max_h = (sea_base * 0.22).clamp(1.0, 3.2);
            let draw_island =
                |p: &mut Painter, center_x: f64, half_w: f64, max_h: f64, salt: f64| {
                    let x0 = (center_x - half_w).floor().max(0.0) as usize;
                    let x1 = ((center_x + half_w).ceil() as usize).min(p.w);
                    for x in x0..x1 {
                        let nx = (x as f64 + 0.5 - center_x) / half_w.max(1.0);
                        if nx.abs() >= 1.0 {
                            continue;
                        }
                        let dome = (1.0 - nx * nx).powf(1.35);
                        let und = 0.72 + 0.28 * noise1(nx * 3.8 + self.seed, salt);
                        let ih = dome * und * max_h;
                        let top_y = (sea_base - ih).floor().max(0.0) as usize;
                        for y in top_y..sky_bottom_py.min(horizon_py + 1) {
                            let fade = if y == top_y { 0.58 } else { 0.78 };
                            blend_px(p, x as f64, y as f64, pal.island, fade, false);
                            clear_dot_px(p, x, y);
                        }
                    }
                };
            draw_island(p, w * 0.68, (w * 0.14).clamp(4.0, 18.0), isl_max_h, 31.0);
            if w >= 110.0 {
                draw_island(p, w * 0.91, 14.0, isl_max_h * 0.78, 67.0);
            }
        }

        // 6. Tower & headland geometry (bold, unmistakable silhouettes across all sizes)
        let (tower_x, cliff_l, cliff_r, cliff_top) = if d.tall {
            let cx = w * 0.5;
            let half = (w * 0.34).clamp(4.0, (w * 0.42).clamp(4.0, 15.0));
            let ct = (sea_base - (h * 0.085).clamp(1.6, 8.0)).max(3.0);
            (cx, cx - half, cx + half, ct)
        } else {
            let cw = (w * 0.26).clamp(4.5, 24.0);
            let tx = (cw * 0.45).clamp(2.0, (cw - 1.8).max(2.0));
            let ct = (sea_base - (h * 0.14).clamp(1.1, 4.2)).max(2.4);
            (tx, 0.0, cw, ct)
        };

        let tower_h = if d.tall {
            (cliff_top - h * 0.18).clamp(5.0, (h * 0.58).max(5.0))
        } else {
            (cliff_top - (h * 0.22).max(1.2)).clamp(2.6, (h * 0.48).max(2.6))
        };
        let min_lantern_y: f64 = if d.tall {
            3.0
        } else if h >= 18.0 {
            3.4
        } else if h >= 12.0 {
            2.4
        } else {
            1.2
        };
        let lantern_y = (cliff_top - tower_h).max(min_lantern_y.min((cliff_top - 2.0).max(1.0)));
        let base_half_w = if d.tall {
            (w * 0.125).clamp(2.0, 5.6)
        } else {
            (tower_h * 0.27).clamp(1.35, 3.6)
        };
        let top_half_w = (base_half_w * 0.60).max(0.95);

        // 7. Distant slow-moving passing silhouette sailboat / cargo ship on far horizon
        if !d.tall && w >= 30.0 && sea_base >= 3.5 {
            let water_span = (w - cliff_r + 12.0).max(18.0);
            let trip = self.ship_scroll % (water_span * 2.0);
            let is_sail = trip < water_span;
            let sx = if is_sail {
                w + 4.0 - trip
            } else {
                cliff_r - 2.0 + (trip - water_span)
            };
            if sx > cliff_r + 3.5 && sx < w - 2.5 {
                let sy = (sea_base - 0.6).floor();
                if is_sail {
                    p.set(sx - 1.0, sy, pal.ship_hull, true);
                    p.set(sx, sy, pal.ship_hull, true);
                    p.set(sx + 1.0, sy, pal.ship_hull, true);
                    if sy >= 1.0 {
                        p.set(sx, sy - 1.0, pal.ship_sail, true);
                        p.set(sx + 1.0, sy - 1.0, pal.ship_sail, false);
                    }
                    if sy >= 2.0 && h >= 12.0 {
                        p.set(sx, sy - 2.0, pal.ship_sail, true);
                    }
                } else {
                    for dx in -2..=2 {
                        p.set(sx + dx as f64, sy, pal.ship_hull, true);
                    }
                    if sy >= 1.0 {
                        p.set(sx - 1.0, sy - 1.0, pal.ship_sail, true);
                        p.set(sx, sy - 1.0, pal.ship_hull, true);
                        if d.night > 0.3 {
                            p.lamp(sx - 1.0, sy - 1.0, 0xffe296);
                        }
                    }
                }
            }
        }

        // 8. Wide, slow, stately dual rotating Fresnel beam (illuminates passing clouds too!)
        let cos_a = self.beam_angle.cos();
        let sin_a = self.beam_angle.sin();
        if bp > 0.02 {
            let fog_spread = 1.0 + self.k_smoke * 0.9;
            let reach = w * (0.72 + 0.36 * bp) * (0.42 + 0.58 * cos_a.abs());
            let beam_alpha = (0.20 + 0.44 * d.night + 0.12 * work) * bp;
            for dir in [-1.0_f64, 1.0_f64] {
                let side_len = reach * if (dir * cos_a) >= 0.0 { 1.0 } else { 0.70 };
                if side_len < 1.5 {
                    continue;
                }
                let slope = 0.032 + 0.026 * sin_a * dir;
                let x_start = if dir > 0.0 {
                    tower_x
                } else {
                    (tower_x - side_len).max(0.0)
                };
                let x_end = if dir > 0.0 {
                    (tower_x + side_len).min(w - 1.0)
                } else {
                    tower_x
                };
                let xi0 = x_start.floor().max(0.0) as usize;
                let xi1 = (x_end.ceil() as usize).min(p.w.saturating_sub(1));
                for xi in xi0..=xi1 {
                    let dist = (xi as f64 - tower_x).abs();
                    if dist < top_half_w * 0.45 || dist > side_len {
                        continue;
                    }
                    let t_d = dist / side_len;
                    let half_spread = (0.65 + t_d * (2.6 + tower_h * 0.32)) * fog_spread;
                    let cy = lantern_y + dist * slope;
                    let y0 = (cy - half_spread - 0.5).floor().max(0.0) as usize;
                    let y1 = ((cy + half_spread + 0.5).ceil() as usize).min(sky_bottom_py);
                    let along = (1.0 - t_d).powf(1.18);
                    for yi in y0..y1 {
                        let dy = (yi as f64 - cy).abs() / half_spread.max(0.5);
                        if dy < 1.0 {
                            let core = (1.0 - dy * dy).powf(1.38);
                            let under = p.get(xi as f64, yi as f64);
                            // Extra soft scattering lift when the beam sweeps across cumulus clouds
                            let cloud_catch = smoothstep(160.0, 240.0, luma(under)) * 0.24;
                            let lift = beam_alpha * along * core * (1.0 + cloud_catch);
                            add_px(p, xi as f64, yi as f64, pal.beam, lift);
                        }
                    }
                }
            }
            // Gentle smooth warm Fresnel halo when rotating lens crosses front angle
            let toward = smoothstep(0.65, 1.0, sin_a.abs());
            let halo_k = (toward * 0.34 + self.k_smoke * 0.28) * bp;
            if halo_k > 0.015 {
                let hr = (2.6 + toward * (2.8 + d.night * 1.4)) * fog_spread;
                soft_orb(p, tower_x, lantern_y, hr, pal.beam, halo_k, true);
            }
        }

        // 9. Graceful gliding daylight gull flock across clear bright sky
        if d.night < 0.62 && w >= 26.0 && sea_base >= 4.0 && self.k_smoke < 0.72 {
            let n_gulls = ((w / 32.0).round() as usize).clamp(2, 6);
            let span_dw = (p.dw as f64 + 10.0).max(16.0);
            for i in 0..n_gulls {
                let fi = i as f64;
                let gx = (self.cloud_scroll * (1.55 + hash1(fi * 9.0) * 0.45)
                    + fi * (span_dw / n_gulls as f64)
                    + self.seed * 7.0)
                    .rem_euclid(span_dw)
                    - 4.0;
                if (gx - tower_x).abs() < base_half_w + 3.0 {
                    continue;
                }
                let gy = (sea_base * (0.48 + (fi % 3.0) * 0.28)
                    + (d.t * 0.036 + fi * 2.1).sin() * 1.1)
                    .clamp(2.0, (sea_base * 1.72).max(2.0));
                let wing = if (d.t * 0.11 + fi * 2.7).sin() > 0.0 {
                    -1.0
                } else {
                    0.0
                };
                let gc = mix(pal.gull, pal.sky_bot, d.night * 0.65);
                safe_dot(p, gx - 1.0, gy + wing, gc);
                safe_dot(p, gx, gy, gc);
                safe_dot(p, gx + 1.0, gy + wing, gc);
            }
        }

        // 10. Four lush layered parallax rolling ocean swells + dual beam & sun/moon shimmer
        let deep_span = (h - sea_base).max(1.5);
        let (moon_x, _) = moon_pixel(d.columns as f64, d.rows as f64);
        let beam_hit_a = tower_x + cos_a * w * 0.62;
        let beam_hit_b = tower_x - cos_a * w * 0.42;
        let layer_offsets = [0.0, 0.18, 0.40, 0.64];

        for layer in 0..4 {
            let l_base = sea_base + deep_span * layer_offsets[layer];
            let l_next = if layer < 3 {
                pal.sea[layer + 1]
            } else {
                pal.sea_deep
            };
            let l_span = (h - l_base).max(1.2);
            let foam_thick = if layer >= 2 && h >= 14.0 && work > 0.48 {
                2usize
            } else {
                1usize
            };

            for x in 0..p.w {
                let xf = x as f64;
                let (sy, slope) = self.wave_surface(xf, l_base, work, layer);
                let y_top = sy.floor().max(0.0) as usize;
                if y_top >= p.h {
                    continue;
                }
                let crest = clamp01((l_base - sy) / (0.24 + work * (0.48 + layer as f64 * 0.24)));
                // Left-facing front face catches crisp sunlit translucent turquoise glow
                let face_lit = clamp01(slope * 3.8 + 0.25) * (0.25 + work * 0.75);

                for y in y_top..p.h {
                    let dy = (y - y_top) as f64;
                    let df = clamp01((y as f64 - sy) / l_span);
                    let mut col = mix(pal.sea[layer], l_next, df.powf(0.85));

                    // Translucent sunlit wave face band right under the crest
                    if dy <= 2.0 && work > 0.10 {
                        let band = (1.0 - dy / 2.6) * face_lit * (0.28 + crest * 0.45);
                        col = mix(col, pal.sea_lip, clamp01(band));
                    }

                    // Crisp foaming curling crest (subtle glassy ripple line at idle)
                    if y < y_top + foam_thick {
                        let crest_gate = if layer == 0 {
                            smoothstep(0.42, 0.92, crest) * (0.14 + work * 0.48)
                        } else {
                            (0.08 + smoothstep(0.18, 0.85, crest) * (0.22 + layer as f64 * 0.16))
                                * (0.16 + work * 0.88)
                        };
                        let f_col = if y == y_top {
                            if self.k_blue > 0.15 {
                                mix(pal.foam, pal.ice_sheen, self.k_blue * 0.72)
                            } else {
                                pal.foam
                            }
                        } else {
                            pal.foam_shade
                        };
                        col = mix(col, f_col, clamp01(crest_gate));
                    } else if y == y_top + foam_thick && work > 0.35 && crest > 0.58 {
                        col = mix(col, pal.foam_shade, (crest - 0.58) * work * 0.85);
                    }

                    // Rising dawn sun reflection column (day)
                    if sun_vis > 0.08 {
                        let sd = (xf - sun_x).abs();
                        let sp = 1.6 + (layer as f64) * 1.4 + df * 3.2 + work * 1.8;
                        if sd < sp {
                            let shim = 0.52
                                + 0.48 * (xf * 0.36 + y as f64 * 1.9 + self.wave_phase * 0.8).sin();
                            let k = (1.0 - sd / sp)
                                * lerp(0.40, 0.22, day_prog)
                                * sun_vis
                                * shim
                                * (1.0 - df * 0.45);
                            col = mix(col, pal.sun_core, clamp01(k));
                        }
                    }

                    // Serene moonlight reflection path (night)
                    if d.night > 0.15 && sky_dim < 0.88 {
                        let md = (xf - moon_x).abs();
                        let sp = 1.5 + (layer as f64) * 1.2 + df * 3.0 + work * 1.6;
                        if md < sp {
                            let shim = 0.55
                                + 0.45
                                    * (xf * 0.40 + y as f64 * 1.7 + self.wave_phase * 0.75).sin();
                            let k = (1.0 - md / sp)
                                * 0.32
                                * d.night
                                * (1.0 - sky_dim)
                                * shim
                                * (1.0 - df * 0.4);
                            col = mix(col, 0xf2eed6, clamp01(k));
                        }
                    }

                    // Silky shimmering golden Fresnel beam reflection across ALL 4 wave layers
                    if bp > 0.04 {
                        let spread = 3.2 + bp * 8.5 + (layer as f64) * 1.8 + df * 3.5;
                        let da = (xf - beam_hit_a).abs();
                        let db = (xf - beam_hit_b).abs();
                        let ka = if da < spread {
                            (1.0 - da / spread).powf(1.3)
                        } else {
                            0.0
                        };
                        let kb = if db < spread * 0.72 {
                            (1.0 - db / (spread * 0.72)).powf(1.4) * 0.48
                        } else {
                            0.0
                        };
                        let k_beam = (ka + kb).min(1.0);
                        if k_beam > 0.005 {
                            let shim = 0.48
                                + 0.52
                                    * (xf * 0.32 + self.wave_phase * 0.95 + y as f64 * 1.3).sin();
                            let strength = (0.20 + 0.22 * d.night) * bp * (1.0 - df * 0.45);
                            col = mix(col, pal.beam, clamp01(k_beam * strength * shim));
                        }
                    }

                    // Idle calm horizontal glassy ripples
                    if work < 0.25 && y > y_top {
                        let rip = (xf * 0.22 + y as f64 * 2.4 + self.wave_phase * 0.45).sin();
                        if rip > 0.90 {
                            col = mix(col, pal.sea_lip, (0.25 - work) * 0.65);
                        }
                    }

                    p.set(xf, y as f64, col, false);
                }

                // Fine braille foam fizz trailing off active curling crests (plain water cells only)
                if layer >= 1 && work > 0.22 && crest > 0.70 {
                    let fy_dot = (sy * 2.0 - 0.4).clamp(0.0, p.dh as f64 - 1.0);
                    safe_dot(
                        p,
                        xf,
                        fy_dot,
                        mix(pal.sea_lip, pal.foam, 0.58 + work * 0.36),
                    );
                }
            }

            // Place chunky companion trawlers & harbor bell-buoy between layer 1 and layer 2
            if layer == 1 {
                self.draw_companions(p, d, &pal, work, sea_base, deep_span, cliff_l, cliff_r);
                self.draw_buoy(p, d, &pal, work, sea_base, deep_span, cliff_r);
            }
        }

        // 11. Stepped dark basalt sea-wall & rocky headland cliff
        let cl0 = cliff_l.floor().max(0.0) as usize;
        let cr1 = (cliff_r.ceil() as usize).min(p.w);
        for x in cl0..cr1 {
            let xf = x as f64;
            let (edge_frac, wall_zone) = if d.tall {
                let half = ((cliff_r - cliff_l) * 0.5).max(1.0);
                let df = ((xf - tower_x).abs() / half).clamp(0.0, 1.0);
                (df, df > 0.62)
            } else {
                let df = (xf / cliff_r.max(1.0)).clamp(0.0, 1.0);
                (df, df > 0.68)
            };
            // Sculpted stepped sea-wall terrace near the water's edge
            let slope = smoothstep(0.56, 1.0, edge_frac) * (sea_base - cliff_top + 1.8);
            let step_drop = if wall_zone && h >= 12.0 {
                (slope * 1.4).floor() * 0.65
            } else {
                slope
            };
            let crag = (noise1(xf * 0.42, self.seed + 41.0) - 0.5) * 0.9;
            let top_y = (cliff_top + step_drop + crag).floor().max(0.0) as usize;
            let (wave_hit_y, _) = self.wave_surface(xf, sea_base + deep_span * 0.25, work, 2);
            let surf_y = wave_hit_y.floor().max(0.0) as usize;
            for y in top_y..p.h {
                let is_ledge = y == top_y || (wall_zone && (y - top_y) % 3 == 0 && y < surf_y);
                let is_dark = (y > surf_y + 1)
                    || (hash1(xf * 17.0 + y as f64 * 23.0 + self.seed) > 0.72 && y > top_y);
                let mut rc = if is_ledge {
                    pal.rock_hi
                } else if is_dark {
                    pal.rock_dark
                } else {
                    pal.rock
                };
                // White surging surf collar wrapping the base of the sea-wall
                if edge_frac > 0.72 && y >= surf_y.saturating_sub(1) && y <= surf_y + 1 {
                    let wash = (0.35 + work * 0.60)
                        * smoothstep(0.72, 1.0, edge_frac)
                        * (0.65 + 0.35 * (self.wave_phase * 1.1 + xf * 0.6).sin());
                    rc = mix(rc, pal.foam, clamp01(wash));
                }
                p.set(xf, y as f64, rc, true);
            }
        }

        // 12. Cozy shingled keeper's cottage beside tower (with chimney smoke curl when busy!)
        let show_cottage = !d.tall && (cliff_r - tower_x) >= base_half_w + 3.0 && w >= 26.0;
        if show_cottage {
            let cx0 = (tower_x + base_half_w + 0.7).round();
            let avail = (cliff_r - cx0 - 0.8).max(2.0);
            let cw = if w >= 64.0 {
                avail.clamp(3.0, 6.0)
            } else if w >= 40.0 {
                avail.clamp(3.0, 4.0)
            } else {
                avail.clamp(2.0, 3.0)
            }
            .round();
            let ch = if h >= 20.0 {
                3.0
            } else if h >= 12.0 {
                2.0
            } else {
                1.0
            };
            let cy0 = (cliff_top - ch).round();
            // Walls with sunlit left / shaded right
            for dy in 0..(ch as usize) {
                for dx in 0..(cw as usize) {
                    let wall_c = if dx + 1 == cw as usize && cw >= 3.0 {
                        pal.cottage
                    } else {
                        pal.cottage_hi
                    };
                    p.set(cx0 + dx as f64, cy0 + dy as f64, wall_c, true);
                }
            }
            // Pitched accent roof
            let roof_y = (cy0 - 1.0).max(0.0);
            for dx in 0..(cw as usize) {
                let rc = if (dx as f64) < cw * 0.5 {
                    pal.roof_hi
                } else {
                    pal.roof_shade
                };
                p.set(cx0 + dx as f64, roof_y, rc, true);
            }
            if cw >= 4.0 && roof_y >= 1.0 && h >= 16.0 {
                p.rect(cx0 + 1.0, roof_y - 1.0, cw - 2.0, 1.0, pal.roof_hi, true);
            }
            // Tiny stone chimney & gentle curling smoke when busy
            let chim_x = cx0 + cw - 1.0;
            if roof_y >= 1.0 && w >= 28.0 {
                p.set(chim_x, roof_y - 1.0, pal.rock_hi, true);
                if !at_rest && work > 0.12 {
                    let start_dy = (roof_y - 1.5) * 2.0;
                    for k in 0..4 {
                        let kf = k as f64;
                        let rise = (d.t * 0.038 + kf * 2.2) % 8.5;
                        let sx = chim_x + rise * 0.28 + (rise * 0.55 + d.t * 0.03).sin() * 0.7;
                        let sy = start_dy - rise;
                        let fade = (1.0 - rise / 8.5) * (0.35 + work * 0.42);
                        safe_dot(p, sx, sy, mix(pal.sky_bot, pal.smoke_wisp, fade));
                    }
                }
            }
            // Warm glowing multi-pane keeper's window (always exempt from waiting sepia!)
            let breathe = 0.5 + 0.5 * (d.t * 0.04 + self.seed).sin();
            let win_col = mix(0xffb446, 0xffe48c, 0.38 + 0.62 * breathe);
            if cw >= 5.0 {
                p.lamp(cx0 + 1.0, cy0 + ch - 1.0, win_col);
                p.lamp(cx0 + cw - 2.0, cy0 + ch - 1.0, win_col);
            } else {
                p.lamp(cx0 + (cw * 0.5).floor(), cy0 + ch - 1.0, win_col);
            }
        }

        // 13. Sculptural tapered striped lighthouse tower (true 3D cylindrical shading!)
        let stripes = if d.tall {
            7.0
        } else if tower_h >= 10.0 {
            5.0
        } else {
            3.0
        };
        let y_top = (lantern_y + 1.0).floor().max(0.0) as usize;
        let y_bot = (cliff_top.ceil() as usize).min(p.h);
        for y in y_top..y_bot {
            let f = clamp01((y as f64 - lantern_y) / tower_h.max(1.0));
            let hw = lerp(top_half_w, base_half_w, f);
            let band = ((f * stripes).floor() as i32) % 2 == 1;
            let x0 = (tower_x - hw).round().max(0.0) as usize;
            let x1 = ((tower_x + hw).round() as usize).min(p.w.saturating_sub(1));
            for x in x0..=x1 {
                let side = if hw > 0.9 {
                    (x as f64 - tower_x) / hw
                } else {
                    0.0
                };
                let col = if band {
                    if side < -0.28 {
                        pal.stripe_hi
                    } else if side > 0.34 {
                        pal.stripe_shade
                    } else {
                        pal.stripe
                    }
                } else if side < -0.28 {
                    pal.tower_white_hi
                } else if side > 0.34 {
                    pal.tower_white_shade
                } else {
                    pal.tower_white
                };
                p.set(x as f64, y as f64, col, true);
            }
            // Sequential spiral warm staircase windows on tall island beacon (plus 1 on big band)
            if d.tall && y > y_top + 2 && y + 2 < y_bot && (y - y_top) % 6 == 0 {
                let step_idx = ((y - y_top) / 6) as f64;
                let slit_x = tower_x + (step_idx * 1.15).sin() * (hw * 0.46);
                let wave_lit = 0.5 + 0.5 * (self.beam_angle * 0.7 - step_idx * 0.75).sin();
                let bright = smoothstep(0.25, 0.9, wave_lit);
                if bright > 0.15 || d.night > 0.45 {
                    let k = clamp01(0.25 + bright * (0.45 + bp * 0.45) + d.night * 0.25);
                    p.lamp(slit_x.round(), y as f64, mix(0x7e5a24, pal.lamp_warm, k));
                }
            } else if !d.tall && tower_h >= 10.0 && y == (y_top + y_bot) / 2 {
                p.lamp(
                    tower_x.round(),
                    y as f64,
                    mix(0x88642c, pal.lamp_warm, 0.40 + d.night * 0.45),
                );
            }
        }

        // Overhanging dark iron gallery walkway
        let gal_y = (lantern_y + 1.0).floor();
        let gal_hw = (top_half_w + 0.85).min(base_half_w + 1.2);
        let gal_x0 = (tower_x - gal_hw).round();
        let gal_w = (gal_hw * 2.0 + 1.0).round();
        p.rect(gal_x0, gal_y, gal_w, 1.0, pal.iron, true);

        // Gleaming glass lantern cupola (2 rows tall when room permits)
        let cupola_rows = if (d.tall && h >= 40.0) || (!d.tall && tower_h >= 12.0) {
            2
        } else {
            1
        };
        let lx0 = (tower_x - top_half_w * 0.68).round();
        let lw = (top_half_w * 1.36 + 0.6).round().max(1.0);
        let bulb_col = if bp > 0.04 {
            mix(
                pal.lamp_warm,
                0xfffde8,
                clamp01(bp * 0.64 + sin_a.abs() * 0.26),
            )
        } else {
            // Soft resting pilot ember at idle
            let breathe = 0.55 + 0.45 * (d.t * 0.035 + self.seed).sin();
            mix(
                0x5a4526,
                pal.lamp_warm,
                0.38 + breathe * 0.26 + d.night * 0.18,
            )
        };
        let glass_rim = mix(pal.tower_white_shade, bulb_col, 0.45 + bp * 0.45);
        for dr in 0..cupola_rows {
            let ly = lantern_y.floor() - dr as f64;
            if ly < 0.0 {
                continue;
            }
            for dx in 0..(lw as usize) {
                let is_center = lw <= 2.0 || (dx > 0 && dx + 1 < lw as usize);
                if is_center {
                    p.lamp(lx0 + dx as f64, ly, bulb_col);
                } else {
                    p.set(lx0 + dx as f64, ly, glass_rim, true);
                }
            }
        }
        // Subtle gallery rail posts flanking cupola in open sky cells
        let rail_dy = (gal_y - 0.4) * 2.0;
        safe_dot(p, gal_x0, rail_dy, pal.iron);
        safe_dot(p, gal_x0 + gal_w - 1.0, rail_dy, pal.iron);

        // Conical painted dome roof + tiny brass lightning-rod finial
        let dome_y = lantern_y.floor() - cupola_rows as f64;
        if dome_y >= 0.0 {
            p.rect(lx0, dome_y, lw, 1.0, pal.stripe_shade, true);
            if lw >= 2.0 {
                p.set(lx0, dome_y, pal.stripe_hi, true);
            }
            if dome_y >= 1.0 {
                if lw >= 4.0 {
                    p.rect(lx0 + 1.0, dome_y - 1.0, lw - 2.0, 1.0, pal.stripe, true);
                    if dome_y >= 2.0 {
                        p.set(tower_x.round(), dome_y - 2.0, pal.brass, true);
                    }
                } else {
                    p.set(tower_x.round(), dome_y - 1.0, pal.brass, true);
                }
            }
        }

        // 14. Graceful sparkling breaker spray lifting off the stepped basalt sea-wall
        for sp in &self.splashes {
            let alpha = clamp01(sp.life * 1.9);
            if alpha > 0.06 {
                let col = mix(pal.sea_lip, pal.foam, alpha);
                safe_dot(p, sp.x, sp.y, col);
            }
        }

        // 15. Silky rolling white-grey coastal sea-fog banks on Smoke tint
        if self.k_smoke > 0.04 {
            let fog_top = (sea_base - 3.0 - self.k_smoke * 2.6).max(0.0) as usize;
            for y in fog_top..p.h {
                let fy = clamp01((y - fog_top) as f64 / (p.h - fog_top).max(1) as f64);
                let env = smoothstep(0.0, 0.35, fy) * (1.0 - fy * 0.25);
                for x in 0..p.w {
                    let xf = x as f64;
                    let n1 = noise1(xf * 0.09 + self.fog_t + y as f64 * 0.45, self.seed + 77.0);
                    let n2 = noise1(
                        xf * 0.17 - self.fog_t * 0.65 + y as f64 * 0.8,
                        self.seed + 113.0,
                    );
                    let bank = n1 * 0.65 + n2 * 0.35;
                    let a = self.k_smoke * env * (0.24 + 0.42 * bank);
                    blend_px(p, xf, y as f64, pal.fog, a, false);
                }
            }
        }

        // Ensure no background star/spray dot ever flattens a solid QUAD hero cell or lamp
        clear_dots_on_solid(p);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_companions(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        work: f64,
        sea_base: f64,
        deep_span: f64,
        cliff_l: f64,
        cliff_r: f64,
    ) {
        let w = p.w as f64;
        let bay_l = if d.tall {
            2.0
        } else {
            (cliff_r + 3.5).min(w - 6.0)
        };
        let bay_r = (w - 5.5).max(bay_l + 2.0);
        let chunky = w >= 42.0 && !d.tall;

        for m in &self.crew.mates {
            if d.tall && m.slot >= 2 {
                continue;
            }
            let frac = (m.slot as f64 + 0.5) / self.crew.capacity.max(1) as f64;
            let target_x = if d.tall {
                if m.slot == 0 {
                    (cliff_l - 3.2).max(2.5)
                } else {
                    (cliff_r + 3.2).min(w - 3.5)
                }
            } else {
                bay_l + (bay_r - bay_l) * (0.10 + frac * 0.78)
            };
            let entry_x = if d.tall && m.slot == 0 { -3.0 } else { w + 3.5 };
            let drift = if !m.leaving && m.busy > 0.2 && !self.ps.dials.at_rest() {
                (d.t * 0.022 + m.seed * TAU).sin() * 2.6 * m.busy
            } else {
                0.0
            };
            let bx = lerp(entry_x, target_x + drift, m.here);
            if bx < 1.0 || bx > w - 1.5 {
                continue;
            }
            let (wy, _) = self.wave_surface(bx, sea_base + deep_span * 0.17, work * 0.76, 1);
            let by = wy.round();
            let raw_hull = companion_color(m.slot, m.seed);
            let hull_c = mix(raw_hull, mix(raw_hull, 0x0b1018, 0.42), d.night);
            let hull_dark = mix(hull_c, 0x060a10, 0.35);

            if chunky {
                // 5 px trawler hull with white wheelhouse & prow
                p.set(bx - 2.0, by, hull_dark, true);
                p.set(bx - 1.0, by, hull_c, true);
                p.set(bx, by, hull_c, true);
                p.set(bx + 1.0, by, hull_c, true);
                p.set(bx + 2.0, by, hull_dark, true);
                p.set(bx - 1.0, by - 1.0, pal.tower_white_hi, true);
                p.set(bx, by - 1.0, pal.tower_white, true);
                p.set(bx + 2.0, by - 1.0, hull_c, true);
            } else {
                p.set(bx - 1.0, by, hull_dark, true);
                p.set(bx, by, hull_c, true);
                p.set(bx + 1.0, by, hull_c, true);
                p.set(bx, by - 1.0, pal.tower_white_hi, true);
            }

            if m.waiting && beckon(m, d.t) {
                // Blinking amber Morse mast light
                p.lamp(bx, (by - 2.0).max(0.0), 0xffc83b);
            } else if !resting(Some(m)) || d.night > 0.3 {
                let cabin_l = if resting(Some(m)) { 0xc89a40 } else { 0xffe48c };
                p.lamp(if chunky { bx - 1.0 } else { bx }, by - 1.0, cabin_l);
            }

            // Foaming trailing bow & stern wakes when busy
            if m.busy > 0.35 && !self.ps.dials.at_rest() {
                let tail = if chunky { 3.0 } else { 2.0 };
                let wake_y = by * 2.0 + 1.2;
                safe_dot(p, bx - tail, wake_y, pal.foam);
                safe_dot(p, bx - tail - 1.0, wake_y, mix(pal.sea[1], pal.foam, 0.55));
                safe_dot(p, bx - tail - 2.0, wake_y, mix(pal.sea[1], pal.foam, 0.28));
                safe_dot(p, bx + tail, wake_y - 0.5, pal.foam);
            }

            // Diesel smoke puff on failure
            if failed(Some(m)) {
                let rise = (1.0 - m.here) * 5.0;
                safe_dot(p, bx, by * 2.0 - 4.0 - rise, 0x5c6168);
                safe_dot(p, bx - 1.0, by * 2.0 - 5.5 - rise, 0x454a50);
            }
        }
    }

    fn draw_buoy(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        work: f64,
        sea_base: f64,
        deep_span: f64,
        cliff_r: f64,
    ) {
        let w = p.w as f64;
        if w < 24.0 || (d.tall && cliff_r + 3.0 >= w) {
            return;
        }
        let buoy_x = (w * 0.88).min(w - 2.5).round();
        let (wy, _) = self.wave_surface(buoy_x, sea_base + deep_span * 0.18, work * 0.85, 1);
        let buoy_y = wy.round();
        p.set(buoy_x, buoy_y, pal.buoy_red, true);
        if w >= 40.0 {
            p.set(buoy_x + 1.0, buoy_y, pal.iron, true);
        }
        let top_y = (buoy_y - 1.0).max(0.0);
        let blink = (d.t * 0.042 + self.seed).sin() > 0.18;
        if blink {
            p.lamp(buoy_x, top_y, pal.buoy_red);
        } else {
            p.set(buoy_x, top_y, 0x5c1f1e, true);
        }
    }
}

impl Scene for Lighthouse {
    fn dials(&mut self) -> &mut Dials {
        &mut self.ps.dials
    }

    fn ensure(&mut self, columns: usize, rows: usize) {
        self.ps.ensure(columns, rows);
    }

    fn step(&mut self) {
        let d = self.ps.step();
        let work = work_factor(&self.ps.dials, d.level);
        let at_rest = self.ps.dials.at_rest();
        self.crew
            .update(&self.ps.dials.agents, self.ps.dials.coverage_boost);
        self.k_smoke = ease_tint(self.k_smoke, d.tint == Tint::Smoke);
        self.k_blue = ease_tint(self.k_blue, d.tint == Tint::Blue);

        // Smooth, unhurried coastal swells, drifting cumulus clouds & distant passing ship
        self.wave_phase += if at_rest { 0.018 } else { 0.032 + work * 0.088 };
        self.cloud_scroll += if at_rest { 0.016 } else { 0.036 + work * 0.115 };
        self.ship_scroll += if at_rest { 0.018 } else { 0.032 + work * 0.048 };
        self.fog_t += 0.014;

        let target_power = if at_rest { 0.0 } else { 0.42 + work * 0.58 };
        if self.beam_power.is_nan() {
            self.beam_power = target_power;
        } else {
            self.beam_power = approach(self.beam_power, target_power, 0.045);
        }

        // SLOW, SMOOTH, STATELY lighthouse rotation (hard user rule!)
        if self.beam_power > 0.02 {
            self.beam_angle = (self.beam_angle + 0.010 + work * 0.024) % TAU;
        }

        // Graceful breaker spray arcs where rolling swells strike the stepped basalt sea-wall
        if d.columns > 0 && d.rows > 0 {
            let w = (d.columns * 2) as f64;
            let h = (d.rows * 2) as f64;
            let sea_base = Self::sea_base_for(h, work, d.tall);
            let deep_span = (h - sea_base).max(1.5);
            let cliff_r = if d.tall {
                w * 0.5 + (w * 0.34).clamp(4.0, (w * 0.42).clamp(4.0, 15.0))
            } else {
                (w * 0.26).clamp(4.5, 24.0)
            };
            let (wy, _) = self.wave_surface(cliff_r, sea_base + deep_span * 0.22, work, 2);
            let crest_hit = clamp01((sea_base + deep_span * 0.22 - wy) / (0.3 + work * 0.9));
            if work > 0.22
                && crest_hit > 0.45
                && self.rng.f() < (work * 0.34 * crest_hit)
                && self.splashes.len() < 36
            {
                let burst = 2 + (work * 3.0) as usize;
                let on_left_tall = d.tall && self.rng.f() < 0.45;
                let origin_x = if on_left_tall { w - cliff_r } else { cliff_r };
                let dir_x = if on_left_tall { -1.0 } else { 1.0 };
                for _ in 0..burst {
                    self.splashes.push(Splash {
                        x: origin_x + (self.rng.f() - 0.5) * 1.8,
                        y: wy * 2.0,
                        vx: dir_x * (0.12 + self.rng.f() * (0.28 + work * 0.42))
                            - dir_x * self.rng.f() * 0.22,
                        vy: -(0.42 + self.rng.f() * (0.58 + work * 0.72)),
                        life: 0.52 + self.rng.f() * 0.48,
                    });
                }
            }
        }
        for sp in &mut self.splashes {
            sp.x += sp.vx;
            sp.y += sp.vy;
            sp.vy += 0.062;
            sp.life -= 0.026;
        }
        self.splashes.retain(|s| s.life > 0.0);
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
