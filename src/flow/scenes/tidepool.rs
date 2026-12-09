//! Tidepool: full-screen living Pacific rocky tidepool & bioluminescent cove.
//! Warm golden-peach dawn low tide with closed anemone buds at rest; vivid
//! sunlit Pacific azure with puffy shadowed cumulus clouds, gliding distant
//! gulls, huge curling turquoise backlit ocean waves pouring frothy whitewater
//! cascades over a mossy barnacle-studded basalt reef shelf, dancing underwater
//! sunlight caustic nets, long streaming giant kelp fronds, bold sculptural
//! 5-arm starfish, dual-hue blooming sea anemone gardens, a scuttling hermit
//! crab, darting tidepool sculpins, companion shore crabs & baby sea-stars,
//! and electric neon dinoflagellate bioluminescence after dark!

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, finished, resting, Crew};
use crate::flow::js::i32_of;
use crate::flow::night::moon_pixel;
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, clamp01, hash, hash1, mix, noise1, smoothstep};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, apply_tints, blend_px, companion_color, custom_def, draw_night_sky, ease_tint,
    hero_tint, lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("tidepool", 198.0, |seed| Box::new(Tidepool::new(seed)));

#[inline]
fn cell_protected(p: &Painter, dx: i32, dy: i32) -> bool {
    if dx < 0 || dy < 0 || dx as usize >= p.dw || dy as usize >= p.dh {
        return true;
    }
    let cols = p.dw >> 1;
    if cols == 0 {
        return true;
    }
    let c = dx as usize >> 1;
    let r = dy as usize >> 2;
    let cell = r * cols + c;
    if p.lamps[cell] >= 0 {
        return true;
    }
    let k0 = 2 * r * p.w + 2 * c;
    p.keep[k0] != 0 || p.keep[k0 + 1] != 0 || p.keep[k0 + p.w] != 0 || p.keep[k0 + p.w + 1] != 0
}

#[inline]
fn safe_dot(p: &mut Painter, x: f64, y: f64, color: u32) {
    let ix = i32_of(x);
    let iy = i32_of(y);
    if !cell_protected(p, ix, iy) {
        p.dot(x, y, color);
    }
}

fn safe_dot_ring(p: &mut Painter, cx: f64, cy: f64, r: f64, color: u32) {
    if r < 0.45 {
        safe_dot(p, cx, cy, color);
        return;
    }
    let steps = (r * TAU * 1.4).ceil().max(8.0) as usize;
    for i in 0..steps {
        let ang = (i as f64 / steps as f64) * TAU;
        safe_dot(p, cx + ang.cos() * r, cy + ang.sin() * r, color);
    }
}

fn clear_dots_on_keep(p: &mut Painter) {
    let cols = p.dw >> 1;
    let rows = p.dh >> 2;
    for r in 0..rows {
        for c in 0..cols {
            let cell = r * cols + c;
            if p.dots[cell] == 0 {
                continue;
            }
            let k0 = 2 * r * p.w + 2 * c;
            if p.lamps[cell] >= 0
                || p.keep[k0] != 0
                || p.keep[k0 + 1] != 0
                || p.keep[k0 + p.w] != 0
                || p.keep[k0 + p.w + 1] != 0
            {
                p.dots[cell] = 0;
            }
        }
    }
}

#[derive(Clone, Debug)]
struct Sculpin {
    x: f64, // normalized 0..1 inside pool width
    y: f64, // normalized 0..1 inside pool depth
    vx: f64,
    facing: f64,
    pause: f64,
    tier: usize, // terrace index in tall mode
}

#[derive(Clone, Debug)]
struct Spray {
    x: f64, // normalized 0..1 of dw
    y: f64, // normalized 0..1 of dh
    vx: f64,
    vy: f64,
    life: f64,
    max_life: f64,
}

#[derive(Clone, Debug)]
struct Bubble {
    u: f64,     // normalized 0..1 inside pool width
    depth: f64, // normalized 1.0 bottom -> 0.0 surface
    vy: f64,
    phase: f64,
    hollow: bool,
    tier: usize,
}

#[derive(Clone, Debug)]
struct BioSpark {
    x: f64, // normalized 0..1 of dw
    y: f64, // normalized 0..1 of dh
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
    cloud_x: f64,
    pool_level: f64,
    surge_energy: f64,
    surge_flow: f64,
    bloom: f64,
    crab_u: f64,
    crab_dir: f64,
    foam_t: f64,
    sculpins: Vec<Sculpin>,
    spray: Vec<Spray>,
    bubbles: Vec<Bubble>,
    bios: Vec<BioSpark>,
    k_smoke: f64,
    k_blue: f64,
}

struct Pal {
    sky_top: u32,
    sky_bot: u32,
    sun: u32,
    sun_glow: u32,
    cloud_hi: u32,
    cloud_shade: u32,
    headland: u32,
    gull: u32,
    ocean_lip: u32,
    ocean_top: u32,
    ocean_bot: u32,
    pool_top: u32,
    pool_bot: u32,
    caustic: u32,
    rock_wet: u32,
    rock_hi: u32,
    rock_mid: u32,
    rock_lo: u32,
    barnacle: u32,
    moss_hi: u32,
    moss_lo: u32,
    sand_hi: u32,
    sand_lo: u32,
    pebble: u32,
    foam: u32,
    foam_shade: u32,
    anemone_a: u32,
    anemone_tip_a: u32,
    anemone_b: u32,
    anemone_tip_b: u32,
    starfish: u32,
    starfish_hi: u32,
    starfish_lo: u32,
    crab_shell: u32,
    crab_shell_hi: u32,
    crab_claw: u32,
    sculpin: u32,
    sculpin_hi: u32,
    kelp_hi: u32,
    kelp_lo: u32,
    bio_a: u32,
    bio_b: u32,
    fog: u32,
}

impl Tidepool {
    fn new(seed: f64) -> Self {
        let mut s = Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 67.0 + 23.0),
            crew: Crew::new(4, 24.0, 32.0),
            wave_phase: seed * 1.7,
            cloud_x: seed * 9.0,
            pool_level: 0.0,
            surge_energy: 0.0,
            surge_flow: 0.0,
            bloom: 0.0,
            crab_u: 0.56,
            crab_dir: 1.0,
            foam_t: 0.0,
            sculpins: Vec::new(),
            spray: Vec::new(),
            bubbles: Vec::new(),
            bios: Vec::new(),
            k_smoke: 0.0,
            k_blue: 0.0,
        };
        s.seed_life();
        s
    }

    fn seed_life(&mut self) {
        self.sculpins.clear();
        for i in 0..4 {
            let dir = if i % 2 == 0 { 1.0 } else { -1.0 };
            self.sculpins.push(Sculpin {
                x: 0.18 + i as f64 * 0.21,
                y: 0.34 + (i % 2) as f64 * 0.34,
                vx: 0.0,
                facing: dir,
                pause: 8.0 + self.rng.f() * 24.0,
                tier: i % 3,
            });
        }
        self.bubbles.clear();
        for i in 0..10 {
            self.bubbles.push(Bubble {
                u: 0.14 + self.rng.f() * 0.80,
                depth: self.rng.f(),
                vy: 0.014 + self.rng.f() * 0.022,
                phase: self.rng.f() * TAU,
                hollow: i % 3 == 0,
                tier: i % 3,
            });
        }
    }

    fn palette(&self, d: &PixelDials, work: f64) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let sky_hue = hue.map(|h| shift_hue(h, -22.0));
        let water_hue = hue.map(|h| shift_hue(h, 20.0));
        let alt_hue = hue.map(|h| shift_hue(h, 36.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;

        // Warm golden-peach low-tide dawn at idle -> vivid sunlit Pacific azure when surging!
        let day_k = smoothstep(0.0, 0.55, work);
        let day_sky_top = mix(0x5280c4, 0x2078d4, day_k);
        let day_sky_bot = mix(0xf8c596, 0x9cdcf6, day_k);
        let sky_top = mix(
            wash_tint(day_sky_top, sky_hue, 0.50, 0.09),
            wash_tint(0x030611, sky_hue, 0.46, 0.05),
            n,
        );
        let sky_bot = mix(
            wash_tint(day_sky_bot, sky_hue, 0.46, 0.08),
            wash_tint(0x0d1930, sky_hue, 0.50, 0.06),
            n,
        );
        let sun = mix(0xfff0c4, 0xfff8de, day_k);
        let sun_glow = mix(0xffb474, 0xffe49c, day_k);
        let cloud_hi = mix(mix(0xfff4e8, 0xf8fcff, day_k), 0x283652, n);
        let cloud_shade = mix(mix(0xe0b6a6, 0xb8d6ea, day_k), 0x131c30, n);
        let headland = mix(
            wash_tint(mix(0x6c7288, 0x2c5c66, day_k), sky_hue, 0.35, 0.05),
            0x081020,
            n,
        );
        let gull = mix(0x2d3f54, 0x8aa2be, n * 0.5);

        // Glassy sunlit Pacific ocean swells (bright translucent aqua crest like `surf`!)
        let ocean_lip = mix(
            wash_tint(0x6cf0f4, water_hue, 0.55, 0.14),
            wash_tint(0x1f6b84, water_hue, 0.45, 0.07),
            n,
        );
        let ocean_top = mix(
            wash_tint(0x1d98ba, water_hue, 0.58, 0.12),
            wash_tint(0x071d2f, water_hue, 0.48, 0.06),
            n,
        );
        let ocean_bot = mix(wash_tint(0x093c58, water_hue, 0.56, 0.10), 0x020811, n);
        let pool_top = mix(
            wash_tint(0x36d4c8, water_hue, 0.60, 0.14),
            wash_tint(0x051422, water_hue, 0.46, 0.05),
            n,
        );
        let pool_bot = mix(wash_tint(0x0d5466, water_hue, 0.56, 0.11), 0x01060d, n);
        let caustic = mix(
            wash_tint(0xd0fff4, water_hue, 0.35, 0.08),
            0x265470,
            n * 0.85,
        );

        // Textured wet Pacific basalt reef & warm golden sandy floor
        let rock_wet = mix(0x627382, 0x1e2c3d, n * 0.78);
        let rock_hi = mix(0x474f58, 0x151b24, n * 0.80);
        let rock_mid = mix(0x30363e, 0x0d1219, n * 0.82);
        let rock_lo = mix(0x1c2026, 0x070a0f, n * 0.86);
        let barnacle = mix(0xe2ddd2, 0x425060, n * 0.72);
        let moss_hi = mix(0x4aa44e, 0x123220, n * 0.78);
        let moss_lo = mix(0x286234, 0x0a1c14, n * 0.82);
        let sand_hi = mix(0xc8aa74, 0x18232d, n * 0.82);
        let sand_lo = mix(0x94794f, 0x0f161f, n * 0.84);
        let pebble = mix(0x5c5b56, 0x0b1016, n * 0.84);

        let foam = mix(0xf4fcff, 0x608cb0, n * 0.62);
        let foam_shade = mix(0xb6dce8, 0x264662, n * 0.72);

        // Hero reef creatures with vivid OKLCH accent (`hue` + analogous `+36°`)
        let anemone_a = hero_tint(mix(0xeb4b82, 0xb63274, n * 0.25), hue, 0.21);
        let anemone_tip_a = hero_tint(mix(0xffb2ce, 0x62fff6, n * 0.55), alt_hue, 0.20);
        let anemone_b = hero_tint(mix(0x9a5ef2, 0x683ac2, n * 0.25), alt_hue, 0.20);
        let anemone_tip_b = hero_tint(mix(0xffe09c, 0x52ffc8, n * 0.55), hue, 0.19);
        let starfish = hero_tint(mix(0xf56628, 0xc84c1e, n * 0.34), hue, 0.21);
        let starfish_hi = mix(starfish, 0xfff2d6, 0.42);
        let starfish_lo = mix(starfish, 0x3b1208, 0.45);
        let crab_shell = mix(0xc48b50, 0x48321e, n * 0.62);
        let crab_shell_hi = mix(0xebd0a4, 0x765638, n * 0.60);
        let crab_claw = hero_tint(0xf05232, alt_hue, 0.19);
        let sculpin = mix(0x62a88c, 0x2e6472, n * 0.48);
        let sculpin_hi = mix(0xd2f2e4, 0x6ec0cc, n * 0.42);

        let kelp_hi = mix(mix(0x469448, 0x16422c, n * 0.68), 0x826b44, s * 0.82);
        let kelp_lo = mix(mix(0x225a2e, 0x0a2218, n * 0.72), 0x564830, s * 0.82);

        // Electric neon dinoflagellate bioluminescence at night!
        let bio_a = hero_tint(0x1cf4ff, hue, 0.21);
        let bio_b = hero_tint(0x4effbe, alt_hue, 0.20);
        let fog = mix(0xa8b0b4, 0x28303a, n * 0.72);

        // Churned amber-brown wash on Smoke; deep cold-navy king-tide sapphire on Blue
        let at_sky = |c: u32| apply_tints(c, s, b, 0x8a9092, 0.78, 0.70);
        let at_wat = |c: u32| apply_tints(c, s, b, 0x6b5c42, 0.78, 0.84);
        let at_rk = |c: u32| apply_tints(c, s, b, 0x444542, 0.56, 0.60);
        let at_bio = |c: u32| apply_tints(c, s, b, 0x889fa2, 0.68, 0.54);

        Pal {
            sky_top: at_sky(sky_top),
            sky_bot: at_sky(sky_bot),
            sun: apply_tints(sun, s, b, 0xc8c8c2, 0.70, 0.55),
            sun_glow: apply_tints(sun_glow, s, b, 0xa8aaac, 0.72, 0.62),
            cloud_hi: at_sky(cloud_hi),
            cloud_shade: at_sky(cloud_shade),
            headland: at_sky(headland),
            gull: at_sky(gull),
            ocean_lip: at_wat(ocean_lip),
            ocean_top: at_wat(ocean_top),
            ocean_bot: apply_tints(ocean_bot, s, b, 0x3b3528, 0.76, 0.86),
            pool_top: at_wat(pool_top),
            pool_bot: apply_tints(pool_bot, s, b, 0x3f3626, 0.80, 0.88),
            caustic: apply_tints(caustic, s, b, 0x948970, 0.75, 0.65),
            rock_wet: at_rk(rock_wet),
            rock_hi: at_rk(rock_hi),
            rock_mid: at_rk(rock_mid),
            rock_lo: at_rk(rock_lo),
            barnacle: at_rk(barnacle),
            moss_hi: apply_tints(moss_hi, s, b, 0x5c543e, 0.72, 0.68),
            moss_lo: apply_tints(moss_lo, s, b, 0x3d382a, 0.72, 0.68),
            sand_hi: apply_tints(sand_hi, s, b, 0x76674d, 0.72, 0.72),
            sand_lo: apply_tints(sand_lo, s, b, 0x574d3a, 0.72, 0.72),
            pebble: at_rk(pebble),
            foam: apply_tints(foam, s, b, 0xb8b2a2, 0.66, 0.36),
            foam_shade: apply_tints(foam_shade, s, b, 0x868174, 0.68, 0.48),
            anemone_a: apply_tints(anemone_a, s, b, 0x766e64, 0.68, 0.76),
            anemone_tip_a: apply_tints(anemone_tip_a, s, b, 0xa29a8e, 0.64, 0.64),
            anemone_b: apply_tints(anemone_b, s, b, 0x6a686e, 0.68, 0.76),
            anemone_tip_b: apply_tints(anemone_tip_b, s, b, 0x9a9690, 0.64, 0.64),
            starfish: apply_tints(starfish, s, b, 0x7c6f60, 0.66, 0.76),
            starfish_hi: apply_tints(starfish_hi, s, b, 0xa89b8c, 0.64, 0.68),
            starfish_lo: apply_tints(starfish_lo, s, b, 0x46403a, 0.66, 0.76),
            crab_shell: apply_tints(crab_shell, s, b, 0x625a4e, 0.64, 0.66),
            crab_shell_hi: apply_tints(crab_shell_hi, s, b, 0x888074, 0.64, 0.62),
            crab_claw: apply_tints(crab_claw, s, b, 0x746b62, 0.64, 0.72),
            sculpin: apply_tints(sculpin, s, b, 0x5d6056, 0.64, 0.66),
            sculpin_hi: apply_tints(sculpin_hi, s, b, 0x8a8c84, 0.64, 0.60),
            kelp_hi,
            kelp_lo,
            bio_a: at_bio(bio_a),
            bio_b: at_bio(bio_b),
            fog,
        }
    }

    /// Puffy flat-bottomed shadowed white cumulus cloud rendered in smooth solid QUAD pixels.
    fn draw_cumulus(
        &self,
        p: &mut Painter,
        pal: &Pal,
        cx: f64,
        base_y: f64,
        scale: f64,
        alpha: f64,
    ) {
        if alpha <= 0.04 || scale < 0.6 {
            return;
        }
        let lobes = [
            (-1.9 * scale, -0.35 * scale, 1.55 * scale, 0.90 * scale),
            (-0.4 * scale, -0.95 * scale, 2.05 * scale, 1.32 * scale),
            (1.35 * scale, -0.50 * scale, 1.70 * scale, 0.98 * scale),
        ];
        let x0 = (cx - 4.0 * scale).floor().max(0.0) as usize;
        let x1 = ((cx + 4.0 * scale).ceil() as usize).min(p.w);
        let y0 = (base_y - 2.6 * scale).floor().max(0.0) as usize;
        let y1 = ((base_y + 0.5).ceil() as usize).min(p.h);
        for yi in y0..y1 {
            let yf = yi as f64 + 0.5;
            if yf > base_y + 0.2 {
                continue;
            }
            for xi in x0..x1 {
                let xf = xi as f64 + 0.5;
                let mut inside = false;
                let mut top_f = 1.0_f64;
                for (ox, oy, rx, ry) in lobes {
                    let dx = (xf - (cx + ox)) / rx.max(0.5);
                    let dy = (yf - (base_y + oy)) / ry.max(0.4);
                    if dx * dx + dy * dy <= 1.0 {
                        inside = true;
                        top_f = top_f.min((dy + 1.0) * 0.5);
                    }
                }
                if inside {
                    let bottom_shade = smoothstep(base_y - 1.15 * scale, base_y, yf);
                    let col = mix(
                        pal.cloud_hi,
                        pal.cloud_shade,
                        bottom_shade.max(top_f * 0.25),
                    );
                    blend_px(p, xi as f64, yi as f64, col, alpha, false);
                }
            }
        }
    }

    /// Sky gradient + sun/clouds/gliding gulls by day, or `draw_night_sky` stars + moon by night.
    fn draw_sky(&self, p: &mut Painter, d: &PixelDials, pal: &Pal, horizon_y: f64, work: f64) {
        let w = p.w as f64;
        // CRITICAL: fill ALL rows `0..p.h` so low-tide air never exposes a single `CLEAR` gap!
        let grad_h = (horizon_y + 2.0).max(1.0);
        for y in 0..p.h {
            let fy = clamp01(y as f64 / grad_h);
            let col = mix(pal.sky_top, pal.sky_bot, fy.powf(0.88));
            p.rect(0.0, y as f64, w, 1.0, col, false);
        }

        let horizon_u = (horizon_y.ceil() as usize).min(p.h);
        if d.night < 0.92 && horizon_u >= 2 {
            let day_vis = (1.0 - d.night) * (1.0 - self.k_smoke * 0.72);
            // Warm dawn sun rising into bright Pacific morning sky
            let sun_x = w * 0.24;
            let sun_y = lerp(
                horizon_y * 0.76,
                horizon_y * 0.36,
                smoothstep(0.0, 0.65, work),
            )
            .clamp(0.8, (horizon_y - 0.8).max(0.8));
            if day_vis > 0.12 {
                soft_orb(
                    p,
                    sun_x,
                    sun_y,
                    (horizon_y * 1.4).clamp(3.0, 12.0),
                    pal.sun_glow,
                    day_vis * 0.42,
                    true,
                );
                let sr = if horizon_y >= 7.0 { 1.7 } else { 1.0 };
                soft_orb(p, sun_x, sun_y, sr, pal.sun, day_vis * 0.92, false);
            }

            // Puffy shadowed scrolling white cumulus clouds
            if horizon_u >= 3 {
                let c_scale = (horizon_y * 0.28).clamp(0.85, 2.5);
                let wrap = w + 18.0 * c_scale;
                let n_clouds = ((w / 34.0).round() as usize).clamp(2, 6);
                for i in 0..n_clouds {
                    let fi = i as f64;
                    let base_off =
                        (fi / n_clouds as f64) * wrap + hash1(fi * 17.3 + self.seed) * 9.0;
                    let cx = ((base_off + self.cloud_x * (0.65 + (i % 2) as f64 * 0.25)) % wrap)
                        - 9.0 * c_scale;
                    let cy = horizon_y * (0.42 + (i % 3) as f64 * 0.14);
                    let sc = c_scale * (0.78 + hash1(fi * 31.1 + self.seed) * 0.42);
                    let ca = (0.78 + 0.14 * (1.0 - self.k_smoke)) * (1.0 - d.night * 0.75);
                    self.draw_cumulus(p, pal, cx, cy, sc, ca);
                }
            }

            // 2–3 tiny gliding distant sea gulls across upper sky
            if horizon_u >= 5 && p.w >= 30 && self.k_smoke < 0.65 && d.night < 0.45 {
                let n_gulls = if p.w >= 100 {
                    4
                } else if p.w >= 56 {
                    3
                } else {
                    2
                };
                for i in 0..n_gulls {
                    let fi = i as f64;
                    let spd = 0.055 + (i % 2) as f64 * 0.025 + work * 0.04;
                    let gx = ((fi * 29.0 + self.seed * 11.0 + d.t * spd) % (w + 6.0)) - 3.0;
                    let gy = (horizon_y * (0.26 + (i % 3) as f64 * 0.16)) * 2.0
                        + (d.t * 0.08 + fi * 2.3).sin() * 0.8;
                    let flap = (d.t * 0.22 + fi * 1.9).sin();
                    let wy = if flap > 0.0 { -0.9 } else { 0.7 };
                    if gy > 1.0 && gy < (horizon_y - 1.0) * 2.0 {
                        safe_dot(p, gx - 1.2, gy + wy, pal.gull);
                        safe_dot(p, gx, gy, pal.gull);
                        safe_dot(p, gx + 1.2, gy + wy, pal.gull);
                    }
                }
            }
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
                self.k_smoke * 0.78,
            );
        }

        // Drifting marine fog banks across sky/horizon under Smoke tint
        if self.k_smoke > 0.12 {
            let n_fog = ((w / 24.0).ceil() as usize).clamp(2, 8);
            for i in 0..n_fog {
                let fi = i as f64;
                let fx = ((fi * (w / n_fog as f64) + d.t * 0.07) % (w + 16.0)) - 8.0;
                let fy = horizon_y * (0.55 + (i % 2) as f64 * 0.35);
                soft_orb(
                    p,
                    fx,
                    fy,
                    (w * 0.18).clamp(5.0, 18.0),
                    pal.fog,
                    self.k_smoke * 0.34,
                    false,
                );
            }
        }
    }

    /// Dual-angle underwater sunlight caustic net intensity in `0..1`.
    #[inline]
    fn caustic_val(&self, x: f64, y: f64, t: f64) -> f64 {
        let a = (x * 0.42 + y * 0.65 - t * 0.11 + self.seed).sin();
        let b = (x * 0.34 - y * 0.58 + t * 0.08 + self.seed * 1.7).sin();
        let ridge = 1.0 - (a + b).abs() * 0.5;
        let c = clamp01((ridge - 0.52) / 0.48);
        c * c
    }

    /// Long layered swaying giant kelp / sea-grass frond streaming horizontally with every surge wave.
    #[allow(clippy::too_many_arguments)]
    fn draw_kelp_frond(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        base_x: f64,
        base_y: f64,
        height: f64,
        min_y: f64,
        phase: f64,
    ) {
        let steps = (height * 2.2).ceil().max(3.0) as usize;
        let current = self.surge_flow * (1.2 + self.surge_energy * 3.4);
        let bio_k = d.night * self.surge_energy * (1.0 - self.k_smoke * 0.65);

        for i in 0..=steps {
            let f = i as f64 / steps as f64;
            let wave = (d.t * (0.09 + self.surge_energy * 0.12) + phase - f * 3.2).sin();
            let lean = (-current * f * f) + wave * (0.45 + self.surge_energy * 1.15) * f;
            let kx = base_x + lean;
            let ky = (base_y - f * height).max(min_y);
            let mut col = if i % 2 == 0 { pal.kelp_hi } else { pal.kelp_lo };
            if f > 0.62 && bio_k > 0.12 {
                col = mix(col, pal.bio_b, clamp01(bio_k * (f - 0.55) * 1.9));
            }
            blend_px(p, kx, ky, col, 0.72 - f * 0.14, false);
            // Leaf blade flare on taller fronds
            if height >= 4.0 && i > 1 && i % 3 == 0 {
                let side = if (i / 3) % 2 == 0 { 1.0 } else { -1.0 };
                blend_px(p, kx + side * 0.9, ky, pal.kelp_hi, 0.48, false);
            }
        }
    }

    /// Vivid multi-tentacle sea anemone garden: neat rounded glowing bud at idle ->
    /// blooming wide open with gracefully waving curved tentacle crowns during surges!
    #[allow(clippy::too_many_arguments)]
    fn draw_anemone(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        cx: f64,
        base_y: f64,
        phase_off: f64,
        alt_hue: bool,
        is_lamp: bool,
        scale: f64,
    ) {
        let open = self.bloom;
        let body = if alt_hue {
            pal.anemone_b
        } else {
            pal.anemone_a
        };
        let tip_base = if alt_hue {
            pal.anemone_tip_b
        } else {
            pal.anemone_tip_a
        };
        let bio_c = if alt_hue { pal.bio_b } else { pal.bio_a };
        let bio_k = d.night * (1.0 - self.k_smoke * 0.62);

        // Chunky fleshy stalk base (`keep: true`)
        let stalk_hi = mix(body, tip_base, 0.32);
        let stalk_lo = mix(body, pal.rock_lo, 0.30);
        p.set(cx, base_y, body, true);
        if p.w >= 26 {
            p.set((cx - 1.0).max(0.0), base_y, stalk_hi, true);
            p.set((cx + 1.0).min(p.w as f64 - 1.0), base_y, stalk_lo, true);
        }
        if scale >= 1.2 && base_y >= 1.0 {
            p.set(cx, base_y - 0.8, stalk_hi, true);
        }

        if open < 0.08 {
            // Closed neat rounded glowing bud at rest
            let pulse = 0.35 + 0.30 * (d.t * 0.065 + phase_off).sin();
            let tip = mix(body, tip_base, pulse);
            if is_lamp {
                let lc = if d.night > 0.22 {
                    mix(tip_base, bio_c, 0.55)
                } else {
                    tip
                };
                p.lamp(cx, base_y, lc);
                if d.night > 0.3 {
                    soft_orb(
                        p,
                        cx,
                        base_y,
                        2.2,
                        bio_c,
                        d.night * 0.16 * (0.7 + pulse),
                        true,
                    );
                }
            } else {
                p.set(cx, base_y, tip, true);
            }
            return;
        }

        // Electric night bioluminescent bloom halo illuminating surrounding dark cove water!
        if bio_k > 0.18 {
            let gr = (2.6 + open * 2.4 + self.surge_energy * 1.4) * scale;
            let ga = bio_k * (0.20 + open * 0.30 + self.surge_energy * 0.22);
            soft_orb(p, cx, base_y - 1.0 * scale, gr, bio_c, clamp01(ga), true);
        }

        // Curved arching blooming tentacles plotted cleanly over plain water cells!
        let n_tent = if p.h >= 16 {
            7
        } else if p.h >= 10 {
            5
        } else {
            3
        };
        let len = lerp(
            1.6,
            if p.h >= 20 {
                5.2
            } else if p.h >= 12 {
                3.6
            } else {
                2.4
            },
            open,
        ) * scale;
        let sway = -self.surge_flow * (0.35 + self.surge_energy * 0.55)
            + (d.t * (0.11 + self.surge_energy * 0.13) + phase_off).sin()
                * (0.28 + self.surge_energy * 0.42);
        let dy0 = (base_y - 0.4) * 2.0;
        let tcol = if bio_k > 0.25 {
            mix(
                tip_base,
                bio_c,
                clamp01(bio_k * (0.55 + self.surge_energy * 0.45)),
            )
        } else {
            tip_base
        };

        for i in 0..n_tent {
            let f = if n_tent == 1 {
                0.0
            } else {
                (i as f64 / (n_tent - 1) as f64) * 2.0 - 1.0
            };
            let spread = f * lerp(0.25, 1.18, open);
            let ang = -FRAC_PI_2 + spread + sway * 0.38;
            let bend = f * 0.45 + sway * 0.45;
            let segs = (len * 1.5).ceil().max(3.0) as usize;
            for s_i in 1..=segs {
                let sf = s_i as f64 / segs as f64;
                let a_cur = ang + bend * sf * sf * 0.55;
                let tx = cx + a_cur.cos() * len * sf * 1.12;
                let ty = dy0 + a_cur.sin() * len * sf;
                let col = if s_i == segs {
                    mix(tcol, 0xffffff, if bio_k > 0.35 { 0.42 } else { 0.22 })
                } else {
                    mix(body, tcol, sf * 0.58)
                };
                safe_dot(p, tx, ty, col);
            }
        }

        if is_lamp {
            p.lamp(cx, base_y, if bio_k > 0.25 { bio_c } else { tip_base });
        }
    }

    /// Bold sculptural 5-arm starfish (`keep: true`) with warm raised central disc & highlights.
    fn draw_starfish(&self, p: &mut Painter, pal: &Pal, cx: f64, cy: f64, size: u8) {
        match size {
            2 => {
                // Big hero 5-arm sculptural silhouette for 40×12 / tall grotto
                let pts = [
                    (0.0, -2.0, pal.starfish_hi),
                    (0.0, -1.0, pal.starfish_hi),
                    (-2.0, -0.5, pal.starfish_hi),
                    (-1.0, -0.3, pal.starfish),
                    (2.0, -0.5, pal.starfish),
                    (1.0, -0.3, pal.starfish),
                    (-1.0, 0.8, pal.starfish),
                    (-2.0, 1.4, pal.starfish_lo),
                    (1.0, 0.8, pal.starfish),
                    (2.0, 1.4, pal.starfish_lo),
                    (0.0, 0.0, pal.starfish_hi),
                ];
                for (dx, dy, c) in pts {
                    p.set(cx + dx, cy + dy, c, true);
                }
            }
            1 => {
                // Chunky 5-arm silhouette for 24×8
                p.set(cx, cy - 1.0, pal.starfish_hi, true);
                p.set(cx - 1.0, cy, pal.starfish_hi, true);
                p.set(cx, cy, pal.starfish_hi, true);
                p.set(cx + 1.0, cy, pal.starfish, true);
                p.set(cx - 1.0, cy + 1.0, pal.starfish_lo, true);
                p.set(cx + 1.0, cy + 1.0, pal.starfish_lo, true);
            }
            _ => {
                // Compact bold starfish for 15×4
                p.set(cx - 1.0, cy, pal.starfish, true);
                p.set(cx, cy, pal.starfish_hi, true);
                p.set(cx + 1.0, cy, pal.starfish, true);
                if cy >= 1.0 {
                    p.set(cx, cy - 1.0, pal.starfish_hi, true);
                }
            }
        }
    }

    /// Chunky animated hermit crab with coiled warm tan spiral shell & peeking coral claws.
    #[allow(clippy::too_many_arguments)]
    fn draw_hermit_crab(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        cx: f64,
        cy: f64,
        active: bool,
        wide: bool,
    ) {
        let dir = self.crab_dir;
        // Coiled spiral conical shell (`keep: true`)
        p.set(cx, cy, pal.crab_shell, true);
        if wide {
            p.set(cx - dir, cy, pal.crab_shell_hi, true);
            if cy >= 1.0 {
                p.set(cx - dir * 0.4, cy - 0.9, pal.crab_shell_hi, true);
            }
        }
        if active {
            let step_bob = ((d.t * 0.28) as usize) % 2 == 0;
            let claw_x = cx + dir;
            p.set(claw_x, cy, pal.crab_claw, true);
            if wide {
                let reach = claw_x + dir * if step_bob { 1.0 } else { 0.6 };
                p.set(reach, cy, mix(pal.crab_claw, 0xffffff, 0.22), true);
            }
            // Subtle bioluminescent agitation wake around scuttling crab at night!
            if d.night > 0.28 && self.k_smoke < 0.7 {
                soft_orb(
                    p,
                    cx,
                    cy,
                    2.6,
                    pal.bio_b,
                    d.night * (0.16 + self.surge_energy * 0.26),
                    true,
                );
            }
        } else {
            // Tucked quietly inside shell at idle
            p.set(
                cx + dir * 0.7,
                cy,
                mix(pal.crab_shell, pal.crab_claw, 0.40),
                true,
            );
        }
    }

    /// Quick darting translucent emerald/silver tidepool sculpin fish with flicking tail.
    fn draw_sculpin(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        sx: f64,
        sy: f64,
        sc: &Sculpin,
        active: bool,
    ) {
        let dir = sc.facing;
        p.set(sx, sy, pal.sculpin_hi, true);
        if p.w >= 34 {
            p.set(sx - dir, sy, pal.sculpin, true);
        }
        let wag = if active && sc.vx.abs() > 0.004 {
            (d.t * 0.9 + sc.x * 18.0).sin() * 0.7
        } else {
            (d.t * 0.1 + sc.x * 9.0).sin() * 0.25
        };
        let tail_x = sx - dir * if p.w >= 34 { 1.8 } else { 1.0 };
        safe_dot(p, tail_x, sy * 2.0 + 0.6 + wag, pal.sculpin);
        if d.night > 0.35 && active && sc.vx.abs() > 0.008 && self.k_smoke < 0.65 {
            safe_dot(p, tail_x - dir * 1.1, sy * 2.0 + 0.6, pal.bio_a);
        }
    }

    /// Companions: chunky colorful little shore crabs & tiny baby sea-stars on basalt crevices.
    fn draw_companions_on_shelves(&self, p: &mut Painter, d: &PixelDials, anchors: &[(f64, f64)]) {
        if anchors.is_empty() {
            return;
        }
        let big = p.w >= 40;
        for m in &self.crew.mates {
            if m.here <= 0.06 {
                continue;
            }
            let (ax, ay) = anchors[m.slot % anchors.len()];
            let mc = companion_color(m.slot, m.seed);
            let mc_hi = mix(mc, 0xffffff, 0.36);
            let is_crab = m.slot % 2 == 0;
            let emerge = if finished(Some(m)) {
                m.here * m.here
            } else {
                m.here
            };
            let scuttle = if !resting(Some(m)) && !m.waiting && !m.leaving && is_crab {
                (d.t * 0.14 + m.seed * 12.0).sin() * 1.2
            } else {
                0.0
            };
            let mx = (ax + scuttle).clamp(0.0, (p.w.saturating_sub(1)) as f64);
            let my = (ay + (1.0 - emerge) * 0.9).clamp(0.0, (p.h.saturating_sub(1)) as f64);

            if failed(Some(m)) {
                p.set(mx, my, 0x5c6268, true);
                safe_dot(p, mx, (my - 1.1).max(0.0) * 2.0, 0x868c94);
            } else if m.waiting {
                p.set(mx, my, mc, true);
                if big {
                    p.set((mx - 1.0).max(0.0), my, mc, true);
                }
                if beckon(m, d.t) {
                    // Lift a bright golden glowing claw pixel to beckon!
                    let ly = (my - 1.0).max(0.0);
                    p.lamp(mx, ly, 0xffe67a);
                    soft_orb(p, mx, ly, 2.2, 0xffe67a, 0.28, true);
                }
            } else if resting(Some(m)) {
                p.set(mx, my, mix(mc, 0x1e252d, 0.48), true);
            } else {
                let col = if finished(Some(m)) {
                    mix(mc, 0xffffff, 0.55)
                } else {
                    mc
                };
                p.set(mx, my, col, true);
                if big {
                    if is_crab {
                        // Chunky little shore crab body + raised outer claw
                        p.set((mx + 1.0).min(p.w as f64 - 1.0), my, mc_hi, true);
                        safe_dot(p, mx - 0.8, (my - 0.6).max(0.0) * 2.0, mc_hi);
                    } else {
                        // Tiny baby 3-pt sea-star clinging to shelf
                        p.set((mx - 1.0).max(0.0), my, col, true);
                        p.set((mx + 1.0).min(p.w as f64 - 1.0), my, col, true);
                        if my >= 1.0 {
                            p.set(mx, my - 1.0, mc_hi, true);
                        }
                    }
                }
                if finished(Some(m)) {
                    safe_dot(p, mx, (my - 1.0).max(0.0) * 2.0, 0xf2fbff);
                }
            }
        }
    }

    /// Arcing whitewater spray droplets & neon bioluminescent sparkles (`safe_dot` only!).
    fn draw_particles(&self, p: &mut Painter, d: &PixelDials, pal: &Pal) {
        let dw = p.dw as f64;
        let dh = p.dh as f64;
        for sp in &self.spray {
            let k = clamp01(sp.life / sp.max_life.max(0.01));
            let col = if d.night > 0.35 && k > 0.32 && self.k_smoke < 0.7 {
                mix(pal.foam, pal.bio_a, d.night * 0.80)
            } else {
                mix(pal.foam_shade, pal.foam, k)
            };
            safe_dot(p, sp.x * dw, sp.y * dh, col);
        }

        if d.night > 0.12 {
            let vis = smoothstep(0.12, 0.60, d.night) * (1.0 - self.k_smoke * 0.64);
            for b in &self.bios {
                let k = clamp01(b.life / b.max_life.max(0.01));
                let col = if b.alt { pal.bio_b } else { pal.bio_a };
                let out = if k > 0.45 {
                    let bright = mix(col, 0xf0ffff, (k - 0.45) * 0.9);
                    mix(pal.pool_bot, bright, vis)
                } else {
                    mix(pal.pool_bot, col, vis * (k / 0.45))
                };
                safe_dot(p, b.x * dw, b.y * dh, out);
            }
        }
    }

    fn render_band(&self, p: &mut Painter, d: &PixelDials, pal: &Pal, work: f64) {
        let w = p.w as f64;
        let h = p.h as f64;
        let ultra_wide = w >= 120.0;
        let horizon_y = (h * if h >= 16.0 { 0.38 } else { 0.40 })
            .round()
            .clamp(2.0, (h - 4.0).max(2.0));

        // 1. Coastal sky + dawn/azure sun + puffy cumulus clouds + gulls / night stars + moon
        self.draw_sky(p, d, pal, horizon_y, work);

        // Distant misty Pacific coastal headland silhouette above right horizon
        let lip_x = (w * if ultra_wide { 0.62 } else { 0.71 })
            .round()
            .clamp(5.0, (w - 3.0).max(5.0));
        if w >= 42.0 && horizon_y >= 5.0 {
            let hl_start = (lip_x - 4.0).max(w * 0.50);
            for xi in (hl_start as usize)..p.w {
                let u = (xi as f64 - hl_start) / (w - hl_start).max(1.0);
                let ridge = ((u * PI * 1.15).sin().max(0.0)) * (horizon_y * 0.30)
                    + (u * 5.2 + self.seed).sin().max(0.0) * 0.6;
                let ry0 = (horizon_y - ridge).floor().max(0.0) as usize;
                for yi in ry0..(horizon_y.ceil() as usize).min(p.h) {
                    p.set(xi as f64, yi as f64, pal.headland, false);
                }
            }
        }

        // 2. Cutaway basalt shelf geometry (bold readable pool even at 15×4!)
        let lip_y = (horizon_y + (h - horizon_y) * 0.14)
            .round()
            .min((h - 2.0).max(2.0));
        let left_wall_x = (w * if ultra_wide { 0.06 } else { 0.12 })
            .round()
            .clamp(1.0, 12.0);
        let floor_y = (h - if p.h >= 18 { 2.0 } else { 1.0 })
            .max(lip_y + 2.0)
            .min(h - 1.0);
        let pool_w = (lip_x - left_wall_x).max(2.0);

        // Waterline rises dynamically during surges AND floods right over the reef on Blue king-tide!
        let low_water_y = lerp(lip_y, floor_y, 0.42);
        let high_water_y =
            (lip_y - 0.8 - self.k_blue * (h * 0.16).clamp(1.2, 3.0)).max(horizon_y - 1.6);
        let water_y = lerp(
            low_water_y,
            high_water_y,
            clamp01(self.pool_level + self.k_blue * 0.82),
        );

        let bio_k = d.night * (1.0 - self.k_smoke * 0.65);

        // 3. Massive smooth curling turquoise ocean swells rolling in from the right!
        let king = work * (0.42 + 0.58 * smoothstep(0.55, 1.0, work));
        let max_wave_h = (h * if h >= 14.0 { 0.38 } else { 0.34 }).max(1.8);
        let freq = if ultra_wide { 0.11 } else { 0.21 };
        let ocean_start = (lip_x - if self.k_blue > 0.25 { 2.0 } else { 0.0 }).max(0.0) as usize;
        for xi in ocean_start..p.w {
            let xf = xi as f64;
            let dist_lip = (xf - lip_x).max(0.0);
            let ph = self.wave_phase - dist_lip * freq;
            // Trochoidal steep-front wave shape (builds steeper approaching the reef lip!)
            let shoal = 1.0 + 0.34 * (1.0 - smoothstep(0.0, (w - lip_x).max(4.0) * 0.7, dist_lip));
            let raw = 0.5 + 0.5 * (ph + 0.38 * ph.sin()).sin();
            let swell = raw.powf(1.25) * shoal;
            let back_ripple = (ph * 2.1 + 1.1).cos() * 0.18 * (0.3 + work * 0.7);
            let wave_h = (0.35 + king * max_wave_h) * swell + back_ripple;
            let crest_y = (lip_y + 0.7 - wave_h - self.k_blue * 2.0).max(0.5);
            let breaking = raw > 0.62 && (work > 0.12 || self.surge_energy > 0.12);

            for yi in (crest_y.floor() as usize)..p.h {
                let yf = yi as f64;
                let dy_crest = yf - crest_y;
                let fy = clamp01(dy_crest / (h - crest_y).max(1.0));
                let mut col = if dy_crest < 1.6 + king * 1.6 && raw > 0.45 {
                    // Bright translucent backlit aqua sunlit wave face (`surf` look!)
                    mix(
                        pal.ocean_lip,
                        pal.ocean_top,
                        clamp01(dy_crest / (1.8 + king * 1.6)),
                    )
                } else {
                    mix(pal.ocean_top, pal.ocean_bot, fy.powf(0.88))
                };
                if dy_crest <= 0.9 + self.surge_energy * 0.65 && breaking {
                    let f_amt = clamp01(0.45 + self.surge_energy * 0.55);
                    col = mix(col, pal.foam, f_amt);
                } else if dy_crest < 2.4 && breaking && self.surge_energy > 0.35 {
                    let vein = 0.5 + 0.5 * (xf * 0.7 - self.foam_t * 0.6 + yf).sin();
                    col = mix(col, pal.foam_shade, vein * self.surge_energy * 0.35);
                }
                // Electric neon bioluminescent wave lip at night!
                if bio_k > 0.20 && dy_crest <= 1.3 && (self.surge_energy > 0.10 || work > 0.20) {
                    let b_amt =
                        clamp01(bio_k * (0.32 + self.surge_energy * 0.72) * (1.0 - dy_crest / 1.5));
                    col = mix(col, pal.bio_a, b_amt);
                }
                p.set(xf, yf, col, false);
            }
        }

        // Translucent forward-curling barrel lip overhanging just right of the basalt rim at high swell!
        if self.surge_energy > 0.38 && h >= 12.0 {
            let curl_len = (1.6 + self.surge_energy * 3.8).min(pool_w * 0.32);
            let curl_y = (lip_y - 0.6 - self.surge_energy * (h * 0.14).clamp(1.0, 2.8)).max(1.0);
            if bio_k > 0.2 {
                soft_orb(
                    p,
                    lip_x - curl_len * 0.4,
                    curl_y + 0.8,
                    3.5 + self.surge_energy * 4.5,
                    pal.bio_a,
                    bio_k * self.surge_energy * 0.56,
                    true,
                );
            }
            let steps = (curl_len * 1.5).ceil() as usize;
            for i in 0..=steps {
                let f = i as f64 / steps.max(1) as f64;
                let cx = lip_x + 1.0 - f * curl_len;
                let cy = curl_y + f * f * (water_y - curl_y + 0.8).max(0.8);
                let col = if bio_k > 0.32 && f > 0.25 {
                    mix(pal.foam, pal.bio_a, bio_k * 0.82)
                } else if f < 0.35 {
                    pal.ocean_lip
                } else {
                    pal.foam
                };
                blend_px(p, cx, cy, col, 0.85, false);
                if f > 0.2 && self.surge_energy > 0.55 {
                    blend_px(p, cx, cy + 0.8, pal.foam_shade, 0.55, false);
                }
            }
        }

        // 4. Pool water inside the basalt basin with dancing underwater sunlight caustic net!
        let x_start = if self.k_blue > 0.55 {
            0
        } else {
            (left_wall_x as usize).min(p.w)
        };
        let x_end = (lip_x as usize + 1).min(p.w);
        let (moon_x, _) = moon_pixel(d.columns as f64, d.rows as f64);
        for xi in x_start..x_end {
            let xf = xi as f64;
            let u = clamp01((xf - left_wall_x) / pool_w);
            let r1 = (u * 9.0 + self.foam_t * 0.36).sin();
            let r2 = (u * 17.0 - self.foam_t * 0.52 + self.seed).cos() * 0.4;
            let ripple = (r1 + r2) * (0.06 + self.surge_energy * 0.50 + self.k_blue * 0.22);
            let sy = (water_y + ripple).clamp(0.0, floor_y);
            let y0 = sy.floor() as usize;
            let y1 = (floor_y.ceil() as usize + 1).min(p.h);
            for yi in y0..y1 {
                let yf = yi as f64;
                let fy = clamp01((yf - sy) / (floor_y - sy).max(1.0));
                let mut col = mix(pal.pool_top, pal.pool_bot, fy.powf(0.82));

                // Sweeping underwater sunlight caustic net across water column!
                let caus = self.caustic_val(xf + self.surge_flow * 2.4, yf, d.t);
                if caus > 0.08 {
                    let c_str = if d.night > 0.5 {
                        caus * bio_k * (0.08 + self.surge_energy * 0.38)
                    } else {
                        caus * (0.28 + (1.0 - fy) * 0.22) * (1.0 - self.k_smoke * 0.72)
                    };
                    let c_col = if d.night > 0.5 {
                        pal.bio_b
                    } else {
                        pal.caustic
                    };
                    col = mix(col, c_col, clamp01(c_str));
                }

                // Bright shimmering surface meniscus line
                if yf - sy < 0.75 {
                    let surf_c = if bio_k > 0.25 && self.surge_energy > 0.14 {
                        mix(pal.ocean_lip, pal.bio_a, bio_k * self.surge_energy * 0.78)
                    } else {
                        mix(pal.pool_top, pal.foam, 0.28 + self.surge_energy * 0.32)
                    };
                    col = mix(col, surf_c, 0.65);
                }

                // Aerated frothy turquoise-whitewater plume surging left across the basin
                if self.surge_energy > 0.10 && yf <= sy + 1.8 + self.surge_energy * 1.4 {
                    let turb = 0.5 + 0.5 * (xf * 0.55 - self.foam_t * 0.68 + yf * 0.9).sin();
                    let right_bias = smoothstep(0.05, 0.96, u);
                    let f_str = self.surge_energy * turb * (0.26 + 0.56 * right_bias);
                    let fc = if bio_k > 0.28 && turb > 0.55 {
                        mix(pal.foam, pal.bio_a, bio_k * 0.80)
                    } else {
                        pal.foam
                    };
                    col = mix(col, fc, clamp01(f_str));
                }

                // Cold sapphire king-tide swirl bands on Blue tint
                if self.k_blue > 0.18 {
                    let sw = 0.5 + 0.5 * (xf * 0.28 - d.t * 0.16 + yf * 0.8).sin();
                    col = mix(col, 0x1652a8, self.k_blue * sw * 0.32);
                }

                // Churned amber-brown kelp/sand turbidity wash under Smoke tint
                if self.k_smoke > 0.15 {
                    let mud = noise1(xf * 0.22 + d.t * 0.06 + yf * 1.3, self.seed + 19.0);
                    col = mix(col, pal.kelp_lo, self.k_smoke * mud * 0.45);
                }

                p.set(xf, yf, col, false);
            }

            // Calm moon-path shimmer reflection at night or warm sun glint at golden-hour idle
            if d.night > 0.28 && (xf - moon_x).abs() < 3.2 && self.k_smoke < 0.7 {
                let d_m = 1.0 - (xf - moon_x).abs() / 3.2;
                let shim = 0.5 + 0.5 * (d.t * 0.08 + xf * 0.8).sin();
                safe_dot(
                    p,
                    xf,
                    sy * 2.0 + 0.4,
                    mix(pal.pool_top, 0xe8f2ff, d_m * shim * d.night),
                );
            } else if self.ps.dials.at_rest() && d.night < 0.35 && ((u - 0.30).abs() < 0.10) {
                let shim = 0.45 + 0.40 * (d.t * 0.06 + xf * 0.5).sin();
                safe_dot(
                    p,
                    xf,
                    sy * 2.0 + 0.4,
                    mix(pal.pool_top, pal.sun, shim * 0.72),
                );
            }
        }

        // 5. Lush long layered swaying giant kelp fronds streaming inside the pool!
        let pool_depth = (floor_y - water_y).max(1.5);
        let n_kelp = if ultra_wide {
            9
        } else if pool_w >= 40.0 {
            6
        } else if pool_w >= 20.0 {
            4
        } else {
            2
        };
        for ki in 0..n_kelp {
            let kf = ki as f64;
            let ku = lerp(0.09, 0.90, (kf + 0.35) / n_kelp as f64);
            let kx = left_wall_x + ku * pool_w;
            let kh = (pool_depth * (0.62 + hash1(kf * 23.0 + self.seed) * 0.36)).max(1.6);
            self.draw_kelp_frond(
                p,
                d,
                pal,
                kx,
                floor_y - 0.4,
                kh,
                water_y + 0.2,
                kf * 1.45 + self.seed,
            );
        }

        // 6. Textured mossy Pacific basalt reef cutaway, barnacles, wet gloss line & golden sandy floor
        let mid_rock_u = 0.48;
        let bowl_depth = if p.h >= 14 { 1.9 } else { 0.8 };
        let floor_profile = |xf: f64| -> f64 {
            let u = clamp01((xf - left_wall_x) / pool_w);
            let bowl = (1.0 - (u * 2.0 - 1.0).powi(2)).max(0.0);
            let mut fy = floor_y - (1.0 - bowl) * bowl_depth;
            if ultra_wide {
                // Stepping-stone mossy basalt outcrop splitting ultra-wide basin into twin pools!
                let dm = (u - mid_rock_u).abs();
                if dm < 0.045 {
                    let bump = ((1.0 - dm / 0.045) * FRAC_PI_2).sin();
                    fy -= bump * (floor_y - lip_y) * 0.82;
                }
            }
            fy
        };

        for xi in 0..p.w {
            let xf = xi as f64;
            let is_left = xf < left_wall_x;
            let is_lip = xf > lip_x - 1.6 && xf <= lip_x + 1.9;
            let is_outer = xf > lip_x + 1.9;
            let is_pool_floor = !is_left && !is_lip && !is_outer;

            let rock_top = if is_left {
                let t = xf / left_wall_x.max(1.0);
                // Stepped dramatic basalt headland cliff on left
                let step = if t < 0.45 {
                    horizon_y - if p.h >= 14 { 1.4 } else { 0.6 }
                } else {
                    lerp(horizon_y - 0.5, lip_y + 0.8, (t - 0.45) / 0.55)
                };
                step + (noise1(xf * 0.6, self.seed + 2.0) - 0.5) * 0.5
            } else if is_pool_floor {
                floor_profile(xf)
            } else if is_lip {
                lip_y + (xf - lip_x).abs() * 0.36
            } else {
                let t = clamp01((xf - lip_x - 1.9) / (w - lip_x).max(2.0));
                lerp(lip_y + 1.6, h + 0.5, t.powf(0.75))
            };

            let y0 = rock_top.floor().max(0.0) as usize;
            for yi in y0..p.h {
                let yf = yi as f64;
                let depth = yi - y0;
                let grain = hash(xf, yf, self.seed + 5.0);
                let strata = ((xf * 0.35 + yf * 0.95 + self.seed).sin() + 1.0) * 0.5;
                let is_rim = depth == 0;

                let col = if is_pool_floor && depth == 0 {
                    // Warm golden sandy & pebbled pool floor lit by dancing sunlight caustic web!
                    let mut sc = if grain > 0.80 {
                        pal.pebble
                    } else if grain > 0.38 {
                        pal.sand_hi
                    } else {
                        pal.sand_lo
                    };
                    let caus = self.caustic_val(xf + self.surge_flow * 2.0, yf, d.t);
                    if caus > 0.12 && d.night < 0.6 {
                        sc = mix(sc, pal.caustic, caus * 0.48 * (1.0 - self.k_smoke * 0.72));
                    } else if caus > 0.18 && bio_k > 0.25 && self.surge_energy > 0.15 {
                        sc = mix(sc, pal.bio_a, caus * bio_k * self.surge_energy * 0.42);
                    }
                    sc
                } else if is_rim && is_left && grain > 0.42 {
                    // Lush emerald sea-lettuce & moss carpet draping left ledges
                    if grain > 0.72 {
                        pal.moss_hi
                    } else {
                        pal.moss_lo
                    }
                } else if is_rim && is_lip {
                    // Wet glistening glossy basalt waterline lip (lights up neon under night surge!)
                    let mut lc = if grain > 0.78 {
                        pal.barnacle
                    } else if grain > 0.58 {
                        pal.moss_lo
                    } else {
                        pal.rock_wet
                    };
                    if bio_k > 0.25 && self.surge_energy > 0.18 {
                        lc = mix(lc, pal.bio_a, bio_k * self.surge_energy * 0.45);
                    }
                    lc
                } else if depth == 1 && (is_left || is_lip) && grain > 0.84 {
                    // Crisp pale intertidal barnacle / limpet dots
                    pal.barnacle
                } else if is_rim {
                    pal.rock_wet
                } else if strata > 0.68 || grain > 0.80 {
                    pal.rock_hi
                } else if strata > 0.36 {
                    pal.rock_mid
                } else {
                    pal.rock_lo
                };
                let final_col = if self.k_blue > 0.22 && yf >= water_y {
                    mix(col, 0x164a94, self.k_blue * 0.42)
                } else {
                    col
                };
                // Protect rock rims, barnacles, and sandy floor top from braille flattening!
                p.set(xf, yf, final_col, is_rim || (depth == 1 && grain > 0.84));
            }
        }

        // Draping wet emerald moss fringe below left rock ledge corner
        if p.h >= 12 && left_wall_x >= 3.0 {
            let mx = (left_wall_x - 1.0).max(0.0);
            for d_i in 0..2 {
                p.set(
                    mx,
                    (lip_y + 1.0 + d_i as f64).min(floor_y),
                    pal.moss_hi,
                    true,
                );
            }
        }

        // Frothy spillover whitewater cascade sheets pouring over outer lip into the pool!
        if self.surge_energy > 0.08 {
            let spill_len = (pool_w * (0.26 + self.surge_energy * 0.68)).max(3.0);
            if bio_k > 0.18 {
                soft_orb(
                    p,
                    lip_x - 2.0,
                    lip_y + 0.2,
                    3.2 + self.surge_energy * 4.8,
                    pal.bio_a,
                    bio_k * self.surge_energy * 0.54,
                    true,
                );
            }
            let steps = spill_len.ceil() as usize;
            for i in 0..steps {
                let f = i as f64 / spill_len.max(1.0);
                let sx = lip_x - i as f64;
                if sx < left_wall_x {
                    break;
                }
                let curve_y = lerp(lip_y - 0.35, water_y + 0.35, f.powf(0.68));
                let braid = (i as f64 * 0.85 - self.foam_t * 0.95).sin() * 0.95;
                let fcol = if bio_k > 0.25 && ((i + d.t as usize) % 2 == 0) {
                    mix(pal.foam, pal.bio_a, bio_k * 0.88)
                } else {
                    pal.foam
                };
                safe_dot(p, sx, (curve_y * 2.0 + braid).max(0.0), fcol);
                if self.surge_energy > 0.38 {
                    let c2 = if bio_k > 0.3 {
                        pal.bio_b
                    } else {
                        pal.foam_shade
                    };
                    safe_dot(p, sx, (curve_y * 2.0 - braid + 1.0).max(0.0), c2);
                }
            }
        }

        // 7. Rising hollow/crisp aeration bubbles strictly on plain pool water cells!
        if pool_depth >= 1.8 {
            for bub in &self.bubbles {
                let bx = left_wall_x
                    + 1.0
                    + bub.u * (pool_w - 2.0).max(1.0)
                    + (d.t * 0.12 + bub.phase).sin() * 0.45
                    - self.surge_flow * (1.0 - bub.depth) * 1.2;
                let by = lerp(water_y + 0.5, floor_y - 0.7, bub.depth) * 2.0;
                let bcol = if bio_k > 0.30 && self.surge_energy > 0.12 {
                    pal.bio_a
                } else {
                    pal.foam
                };
                if bub.hollow && p.h >= 16 && self.surge_energy > 0.15 {
                    safe_dot_ring(p, bx, by, 0.95, bcol);
                } else if !self.ps.dials.at_rest() || (bub.phase + d.t * 0.05).sin() > 0.45 {
                    safe_dot(p, bx, by, bcol);
                }
            }
        }

        // 8. Tidepool hero life: 3 vivid blooming anemone gardens, bold sculptural starfish,
        //    chunky scuttling hermit crab, darting translucent emerald/silver sculpin fish!
        let a_scale = if p.h >= 20 { 1.25 } else { 1.0 };
        let a1_x = left_wall_x + pool_w * 0.22;
        self.draw_anemone(
            p,
            d,
            pal,
            a1_x,
            (floor_profile(a1_x) - 0.8).max(water_y),
            0.0,
            false,
            true,
            a_scale,
        );
        if pool_w >= 10.0 {
            let a2_x = left_wall_x + pool_w * 0.78;
            self.draw_anemone(
                p,
                d,
                pal,
                a2_x,
                (floor_profile(a2_x) - 0.8).max(water_y),
                2.2,
                true,
                false,
                a_scale,
            );
        }
        if pool_w >= 20.0 {
            let a3_x = left_wall_x + pool_w * if ultra_wide { 0.36 } else { 0.52 };
            self.draw_anemone(
                p,
                d,
                pal,
                a3_x,
                (floor_profile(a3_x) - 0.8).max(water_y),
                4.1,
                false,
                false,
                a_scale * 0.92,
            );
        }
        if ultra_wide {
            let a4_x = left_wall_x + pool_w * 0.64;
            self.draw_anemone(
                p,
                d,
                pal,
                a4_x,
                (floor_profile(a4_x) - 0.8).max(water_y),
                5.3,
                true,
                false,
                a_scale,
            );
        }

        // Bold sculptural 5-arm starfish clinging to left basalt corner & floor rock
        let star_size = if p.w >= 64 && p.h >= 20 {
            2
        } else if p.w >= 38 && p.h >= 13 {
            1
        } else {
            0
        };
        let max_y = (p.h.saturating_sub(1) as f64).max(1.0);
        let sl_x = (left_wall_x + if star_size >= 1 { 2.0 } else { 1.0 }).min(lip_x - 3.0);
        let sl_y = (floor_profile(sl_x) - 0.6).clamp(1.0, max_y);
        self.draw_starfish(p, pal, sl_x, sl_y, star_size);
        if pool_w >= 18.0 {
            let sr_x = (left_wall_x + pool_w * 0.64).round();
            let sr_y = (floor_profile(sr_x) - 0.4).clamp(1.0, max_y);
            self.draw_starfish(p, pal, sr_x, sr_y, star_size.saturating_sub(1));
        }

        // Chunky animated hermit crab scuttling along the warm sandy bowl floor
        let crab_x = left_wall_x + pool_w * self.crab_u;
        let crab_y = (floor_profile(crab_x) - 0.9).max(0.0);
        self.draw_hermit_crab(
            p,
            d,
            pal,
            crab_x,
            crab_y,
            !self.ps.dials.at_rest(),
            p.w >= 38,
        );

        // 2–4 quick darting emerald/silver tidepool sculpin fish
        if pool_w >= 9.0 && floor_y - water_y >= 2.0 {
            let active = !self.ps.dials.at_rest();
            let n_fish = if pool_w >= 44.0 {
                4
            } else if pool_w >= 20.0 {
                3
            } else {
                2
            };
            for sc in self.sculpins.iter().take(n_fish) {
                let sx = left_wall_x + 1.5 + sc.x * (pool_w - 3.0).max(1.0);
                let local_fl = floor_profile(sx);
                let sy = (water_y + 0.7 + sc.y * (local_fl - water_y - 1.5).max(0.5))
                    .clamp(water_y + 0.5, (local_fl - 0.9).max(water_y + 0.5));
                self.draw_sculpin(p, d, pal, sx, sy, sc, active);
            }
        }

        // 9. Companions: colorful shore crabs & tiny baby sea-stars on rock shelf crevices
        let anchors = [
            ((left_wall_x - 1.5).max(0.5), (horizon_y).min(lip_y)),
            (
                left_wall_x + pool_w * 0.13,
                (floor_profile(left_wall_x + pool_w * 0.13) - 1.0).max(0.0),
            ),
            ((lip_x - 0.5).max(1.0), lip_y),
            (
                left_wall_x + pool_w * 0.89,
                (floor_profile(left_wall_x + pool_w * 0.89) - 1.0).max(0.0),
            ),
        ];
        self.draw_companions_on_shelves(p, d, &anchors);

        // 10. Spray & neon dinoflagellate sparkles (`safe_dot` only) + final hygiene sweep
        self.draw_particles(p, d, pal);
        clear_dots_on_keep(p);
    }

    /// Tall (`d.tall`, e.g. `22×50` = `44×100`): vertical 3-tier top-down terraced
    /// coastal rock pools cascading straight down from sunlit surf to a deep starfish grotto!
    fn render_tall(&self, p: &mut Painter, d: &PixelDials, pal: &Pal, work: f64) {
        let w = p.w as f64;
        let h = p.h as f64;
        let sky_h = (h * 0.14).round().clamp(3.0, 14.0);
        let bio_k = d.night * (1.0 - self.k_smoke * 0.65);

        // 1. Coastal sky + clouds + gulls / night stars + moon (fills all rows first so zero CLEAR)
        self.draw_sky(p, d, pal, sky_h, work);

        // 2. Stepped mossy & barnacle-studded Pacific basalt cliffside backdrop
        for yi in (sky_h as usize)..p.h {
            let yf = yi as f64;
            for xi in 0..p.w {
                let xf = xi as f64;
                let g = hash(xf, yf, self.seed + 13.0);
                let strata = ((yf * 0.45 + xf * 0.18 + self.seed).sin() + 1.0) * 0.5;
                let col = if g > 0.88 {
                    pal.moss_hi
                } else if g > 0.78 {
                    pal.moss_lo
                } else if g > 0.74 && strata > 0.6 {
                    pal.barnacle
                } else if strata > 0.62 {
                    pal.rock_hi
                } else if strata > 0.34 {
                    pal.rock_mid
                } else {
                    pal.rock_lo
                };
                p.set(xf, yf, col, false);
            }
        }

        // 3. Incoming top ocean surf band with layered curling backlit turquoise swells
        let ocean_end =
            (sky_h + (h * 0.12).clamp(4.0, 12.0) + self.pool_level * 2.5 + self.k_blue * 3.0)
                .min(h * 0.31);
        for yi in (sky_h as usize)..(ocean_end.ceil() as usize).min(p.h) {
            let yf = yi as f64;
            let fy = clamp01((yf - sky_h) / (ocean_end - sky_h).max(1.0));
            for xi in 0..p.w {
                let xf = xi as f64;
                let swell = (self.wave_phase - fy * 5.2 + (xf * 0.14).sin() * 0.8).sin();
                let mut col = if swell > 0.45 {
                    mix(pal.ocean_top, pal.ocean_lip, (swell - 0.45) / 0.55)
                } else {
                    mix(pal.ocean_bot, pal.ocean_top, fy)
                };
                let edge_wave = (xf * 0.25 + self.foam_t * 0.4).sin() * 0.8;
                if yf >= ocean_end - 1.6 + edge_wave {
                    let fc = if bio_k > 0.25 && self.surge_energy > 0.12 {
                        mix(
                            pal.foam,
                            pal.bio_a,
                            bio_k * (0.4 + self.surge_energy * 0.55),
                        )
                    } else {
                        pal.foam
                    };
                    col = mix(col, fc, clamp01(0.55 + self.surge_energy * 0.45));
                }
                p.set(xf, yf, col, false);
            }
        }

        // 4. Three lush terraced top-down coastal tidepools cascading one into the next!
        let tiers = 3usize;
        let span = (h - ocean_end - 2.0).max(12.0);
        let tier_h = span / tiers as f64;
        let mut anchors: Vec<(f64, f64)> = Vec::with_capacity(4);
        let active = !self.ps.dials.at_rest();

        for t_i in 0..tiers {
            let cy = ocean_end + (t_i as f64 + 0.52) * tier_h;
            let cx = w * (0.50 + if t_i % 2 == 0 { -0.05 } else { 0.05 });
            let rx = (w * (0.39 + if t_i == 2 { 0.03 } else { 0.0 })).max(4.0);
            let ry = (tier_h * 0.40).max(3.0);

            let y0 = (cy - ry - 2.0).floor().max(sky_h) as usize;
            let y1 = ((cy + ry + 2.0).ceil() as usize).min(p.h);
            let x0 = (cx - rx - 2.0).floor().max(0.0) as usize;
            let x1 = ((cx + rx + 2.0).ceil() as usize).min(p.w);

            for yi in y0..y1 {
                let yf = yi as f64;
                let dy = (yf - cy) / ry;
                for xi in x0..x1 {
                    let xf = xi as f64;
                    let dx = (xf - cx) / rx;
                    let ang = dy.atan2(dx);
                    let edge = 1.0
                        + 0.10 * (ang * 3.0 + t_i as f64 * 2.1 + self.seed).sin()
                        + 0.05 * (ang * 5.0 - t_i as f64).cos();
                    let r = (dx * dx + dy * dy).sqrt() / edge;
                    if r <= 1.12 && r > 1.0 {
                        // Carved waterfall spillway notch at upper center rim stays wet & braille-friendly
                        let in_notch = dy < -0.55 && dx.abs() < 0.24;
                        if in_notch && (self.surge_energy > 0.06 || work > 0.04) {
                            let nc = if bio_k > 0.28 && self.surge_energy > 0.12 {
                                mix(pal.ocean_lip, pal.bio_a, bio_k * self.surge_energy * 0.72)
                            } else {
                                mix(pal.ocean_lip, pal.foam, 0.42 + self.surge_energy * 0.45)
                            };
                            p.set(xf, yf, nc, false);
                        } else {
                            // Wet glistening basalt rim with pale barnacles & emerald moss ring
                            let g = hash(xf, yf, self.seed + 31.0);
                            let rim_c = if g > 0.80 {
                                pal.barnacle
                            } else if g > 0.58 {
                                pal.moss_hi
                            } else {
                                pal.rock_wet
                            };
                            p.set(xf, yf, rim_c, true);
                        }
                    } else if r <= 1.0 {
                        let depth = smoothstep(1.0, 0.22, r);
                        let mut col = if r > 0.86 {
                            // Warm golden sandy shallow inner shelf
                            mix(pal.sand_hi, pal.pool_top, 0.55)
                        } else {
                            mix(pal.pool_top, pal.pool_bot, depth)
                        };
                        // Dancing underwater sunlight caustic web inside every terrace!
                        let caus = self.caustic_val(
                            xf + self.surge_flow * 1.8,
                            yf,
                            d.t + t_i as f64 * 7.0,
                        );
                        if caus > 0.10 {
                            let cc = if d.night > 0.5 {
                                pal.bio_b
                            } else {
                                pal.caustic
                            };
                            let ca = if d.night > 0.5 {
                                caus * bio_k * (0.12 + self.surge_energy * 0.42)
                            } else {
                                caus * 0.36 * (1.0 - self.k_smoke * 0.72)
                            };
                            col = mix(col, cc, clamp01(ca));
                        }
                        if r > 0.82 && self.surge_energy > 0.12 {
                            let fc = if bio_k > 0.28 {
                                mix(pal.foam, pal.bio_a, bio_k * 0.84)
                            } else {
                                pal.foam
                            };
                            col = mix(col, fc, self.surge_energy * 0.65);
                        }
                        if self.k_blue > 0.20 {
                            let sw = 0.5 + 0.5 * (xf * 0.25 - d.t * 0.15 + yf * 0.4).sin();
                            col = mix(col, 0x1652a8, self.k_blue * sw * 0.32);
                        }
                        p.set(xf, yf, col, false);
                    }
                }
            }

            // Streaming kelp ribbons swirling inside each terraced basin
            self.draw_kelp_frond(
                p,
                d,
                pal,
                cx - rx * 0.56,
                cy + ry * 0.48,
                (ry * 0.85).max(2.0),
                cy - ry * 0.6,
                t_i as f64 * 2.1,
            );
            self.draw_kelp_frond(
                p,
                d,
                pal,
                cx + rx * 0.54,
                cy + ry * 0.42,
                (ry * 0.78).max(2.0),
                cy - ry * 0.6,
                t_i as f64 * 2.1 + 1.8,
            );

            // Dramatic braided frothy waterfall spillway cascading from previous tier!
            let spill_top = if t_i == 0 {
                ocean_end - 1.2
            } else {
                ocean_end + (t_i as f64 - 0.10) * tier_h
            };
            let spill_bot = cy - ry * 0.38;
            if self.surge_energy > 0.06 || work > 0.04 {
                let sw = (1.6 + self.surge_energy * 4.8).max(1.2);
                let steps = ((spill_bot - spill_top).max(1.5) * 2.2) as usize;
                for s_i in 0..=steps {
                    let sy = spill_top * 2.0 + s_i as f64;
                    let w1 = (sy * 0.55 - self.foam_t * 1.15 + t_i as f64).sin() * sw * 0.38;
                    let col = if bio_k > 0.28 && (s_i + d.t as usize) % 2 == 0 {
                        pal.bio_a
                    } else {
                        pal.foam
                    };
                    safe_dot(p, cx + w1, sy, col);
                    if self.surge_energy > 0.32 {
                        let c2 = if bio_k > 0.32 {
                            pal.bio_b
                        } else {
                            pal.foam_shade
                        };
                        safe_dot(p, cx - w1, sy, c2);
                        safe_dot(p, cx, sy, pal.foam);
                    }
                }
                if bio_k > 0.22 {
                    soft_orb(
                        p,
                        cx,
                        spill_bot,
                        3.8 + self.surge_energy * 3.8,
                        if t_i % 2 == 0 { pal.bio_a } else { pal.bio_b },
                        bio_k * self.surge_energy * 0.52,
                        true,
                    );
                }
            }

            // Rising aeration bubbles inside each pool
            for bub in self.bubbles.iter().filter(|b| b.tier == t_i) {
                let bx = cx + (bub.u - 0.5) * rx * 1.15;
                let by = (cy + (bub.depth - 0.5) * ry * 1.2) * 2.0;
                let bc = if bio_k > 0.3 && self.surge_energy > 0.15 {
                    pal.bio_a
                } else {
                    pal.foam
                };
                if bub.hollow && self.surge_energy > 0.2 {
                    safe_dot_ring(p, bx, by, 0.95, bc);
                } else if active {
                    safe_dot(p, bx, by, bc);
                }
            }

            // Tier-specific signature life:
            // Tier 0: sunlit surge basin (anemones + sculpin)
            // Tier 1: dual-hue blooming anemone garden + scuttling hermit crab on sandy shoal
            // Tier 2: deep lower starfish grotto (hero 5-arm coral star + companion star + anemone!)
            match t_i {
                0 => {
                    self.draw_anemone(
                        p,
                        d,
                        pal,
                        cx - rx * 0.34,
                        cy + ry * 0.16,
                        0.0,
                        false,
                        true,
                        1.15,
                    );
                    self.draw_anemone(
                        p,
                        d,
                        pal,
                        cx + rx * 0.32,
                        cy + ry * 0.22,
                        2.3,
                        true,
                        false,
                        1.0,
                    );
                }
                1 => {
                    self.draw_anemone(
                        p,
                        d,
                        pal,
                        cx - rx * 0.36,
                        cy + ry * 0.05,
                        1.4,
                        true,
                        false,
                        1.2,
                    );
                    self.draw_anemone(
                        p,
                        d,
                        pal,
                        cx + rx * 0.34,
                        cy - ry * 0.02,
                        3.6,
                        false,
                        false,
                        1.1,
                    );
                    let crab_x = cx + (self.crab_u - 0.5) * rx * 1.1;
                    self.draw_hermit_crab(p, d, pal, crab_x, cy + ry * 0.44, active, p.w >= 30);
                }
                _ => {
                    self.draw_starfish(
                        p,
                        pal,
                        cx + rx * 0.18,
                        cy + ry * 0.10,
                        if p.w >= 34 { 2 } else { 1 },
                    );
                    self.draw_starfish(p, pal, cx - rx * 0.38, cy + ry * 0.34, 1);
                    self.draw_anemone(
                        p,
                        d,
                        pal,
                        cx - rx * 0.26,
                        cy - ry * 0.12,
                        4.9,
                        false,
                        false,
                        1.15,
                    );
                }
            }

            // Darting emerald/silver sculpins inside each terrace
            for sc in self.sculpins.iter().filter(|s| s.tier == t_i) {
                let sx = cx + (sc.x - 0.5) * rx * 1.12;
                let sy = cy + (sc.y - 0.5) * ry * 0.85;
                self.draw_sculpin(p, d, pal, sx, sy, sc, active);
            }

            anchors.push(((cx - rx * 0.92).max(1.0), cy));
            if t_i == 1 {
                anchors.push(((cx + rx * 0.92).min(w - 2.0), cy - ry * 0.15));
            }
        }

        self.draw_companions_on_shelves(p, d, &anchors);
        self.draw_particles(p, d, pal);
        clear_dots_on_keep(p);
    }

    fn render(&self, p: &mut Painter, d: &PixelDials) {
        if p.w == 0 || p.h == 0 {
            return;
        }
        let work = work_factor(&self.ps.dials, d.level);
        let pal = self.palette(d, work);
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
        // Gentle coastal breeze drifts cumulus clouds slowly even at rest
        self.cloud_x += if rest { 0.015 } else { 0.035 + work * 0.095 };

        if rest {
            self.wave_phase = (self.wave_phase + 0.024) % TAU;
            self.pool_level = approach(self.pool_level, 0.0, 0.045);
            self.surge_energy = approach(self.surge_energy, 0.0, 0.055);
            self.surge_flow = approach(self.surge_flow, 0.0, 0.06);
            self.bloom = approach(self.bloom, 0.0, 0.045);
            // Tiny serene dinoflagellate breath at idle night
            if d.night > 0.3 && self.bios.len() < 4 && self.rng.f() < 0.045 {
                let ml = 30.0 + self.rng.f() * 18.0;
                self.bios.push(BioSpark {
                    x: 0.18 + self.rng.f() * 0.50,
                    y: 0.66 + self.rng.f() * 0.22,
                    vx: 0.0,
                    vy: -0.0008,
                    life: ml,
                    max_life: ml,
                    alt: self.rng.f() > 0.5,
                });
            }
        } else {
            self.wave_phase = (self.wave_phase + 0.072 + work * 0.135) % TAU;
            self.foam_t += 0.20 + work * 0.50;
            let crest = (0.5 + 0.5 * self.wave_phase.sin()).powf(1.45);
            let target_surge = clamp01(crest * (0.24 + work * 0.92));
            self.surge_energy = approach(self.surge_energy, target_surge, 0.14);
            // Oscillating left-right underwater surge current coupled to incoming wave phase!
            let target_flow = (self.wave_phase - 0.5).sin() * (0.25 + work * 0.85);
            self.surge_flow = approach(self.surge_flow, target_flow, 0.12);
            let target_level = clamp01(0.18 + work * 0.44 + self.surge_energy * 0.42);
            self.pool_level = approach(self.pool_level, target_level, 0.075);
            self.bloom = approach(self.bloom, clamp01(0.32 + work * 0.74), 0.055);

            // Scuttling hermit crab smoothly cruising the curved sandy bowl floor
            self.crab_u += self.crab_dir * (0.0026 + work * 0.0058);
            if self.crab_u > 0.80 {
                self.crab_u = 0.80;
                self.crab_dir = -1.0;
            } else if self.crab_u < 0.20 {
                self.crab_u = 0.20;
                self.crab_dir = 1.0;
            }

            // Darting tidepool sculpin fish with natural pause-and-zip rhythm
            for sc in &mut self.sculpins {
                if sc.pause > 0.0 {
                    sc.pause -= 0.75 + work * 1.45;
                    sc.vx *= 0.82;
                } else {
                    if sc.vx.abs() < 0.005 {
                        let dir = if self.rng.f() > 0.5 { 1.0 } else { -1.0 };
                        sc.facing = dir;
                        sc.vx = dir * (0.016 + work * 0.032);
                    }
                    sc.x += sc.vx;
                    if sc.x < 0.08 || sc.x > 0.92 {
                        sc.x = sc.x.clamp(0.08, 0.92);
                        sc.vx = -sc.vx * 0.6;
                        sc.facing = if sc.vx >= 0.0 { 1.0 } else { -1.0 };
                        sc.pause = 10.0 + self.rng.f() * 24.0 * (1.2 - work * 0.55);
                    } else if self.rng.f() < 0.042 {
                        sc.pause = 8.0 + self.rng.f() * 20.0;
                    }
                }
            }

            // Smooth arcing whitewater sea spray droplets off outer reef lip / waterfall cascades
            let spray_rate = self.surge_energy * (0.20 + work * 0.62);
            if self.spray.len() < 46 && self.rng.f() < spray_rate {
                let burst = if work > 0.75 { 2 } else { 1 };
                for _ in 0..burst {
                    let ml = 16.0 + self.rng.f() * 18.0;
                    let (sx, sy, vx, vy) = if d.tall {
                        (
                            0.40 + self.rng.f() * 0.20,
                            0.24 + self.rng.f() * 0.52,
                            (self.rng.f() - 0.5) * 0.016,
                            -(0.004 + self.rng.f() * 0.006),
                        )
                    } else {
                        let lip_u = if d.columns >= 60 { 0.62 } else { 0.71 };
                        (
                            lip_u + (self.rng.f() - 0.5) * 0.03,
                            0.44 + self.rng.f() * 0.06,
                            -(0.008 + self.rng.f() * (0.014 + work * 0.016)),
                            -(0.016 + self.rng.f() * (0.020 + work * 0.024)),
                        )
                    };
                    self.spray.push(Spray {
                        x: sx,
                        y: sy,
                        vx,
                        vy,
                        life: ml,
                        max_life: ml,
                    });
                }
            }

            // Electric bioluminescent dinoflagellate sparkles ignited by wave, cascade, crab & anemones!
            if d.night > 0.14 {
                let bio_rate = (0.18 + self.surge_energy * 0.78 + work * 0.34) * d.night;
                let max_bios = if d.tall { 68 } else { 52 };
                if self.bios.len() < max_bios && self.rng.f() < bio_rate {
                    let burst = if self.surge_energy > 0.50 { 2 } else { 1 };
                    for _ in 0..burst {
                        let ml = 20.0 + self.rng.f() * 26.0;
                        let (bx, by) = if d.tall {
                            (0.18 + self.rng.f() * 0.64, 0.22 + self.rng.f() * 0.70)
                        } else {
                            let roll = self.rng.f();
                            let u = if roll < 0.55 {
                                0.36 + self.rng.f() * 0.44 // splash & wave lip swirl
                            } else if roll < 0.80 {
                                0.14 + self.crab_u * 0.56 // hermit crab agitation
                            } else {
                                0.16 + self.rng.f() * 0.52 // waving anemone crowns & kelp
                            };
                            (u, 0.50 + self.rng.f() * 0.38)
                        };
                        self.bios.push(BioSpark {
                            x: bx,
                            y: by,
                            vx: -(0.002 + self.rng.f() * 0.005) * (0.4 + self.surge_energy),
                            vy: (self.rng.f() - 0.5) * 0.004,
                            life: ml,
                            max_life: ml,
                            alt: self.rng.f() > 0.52,
                        });
                    }
                }
            }
        }

        // Rising aeration bubbles inside the pool
        let bub_scale = if rest {
            0.25
        } else {
            0.65 + self.surge_energy * 1.4
        };
        for bub in &mut self.bubbles {
            bub.depth -= bub.vy * bub_scale;
            if bub.depth <= 0.0 {
                bub.depth = 0.96 + self.rng.f() * 0.04;
                // Bias new bubbles toward plunging right waterfall lip during surges
                bub.u = if !rest && self.surge_energy > 0.25 && self.rng.f() < 0.55 {
                    0.52 + self.rng.f() * 0.44
                } else {
                    0.12 + self.rng.f() * 0.82
                };
            }
        }

        let grav = if d.tall { 0.0009 } else { 0.0026 };
        for sp in &mut self.spray {
            sp.x += sp.vx;
            sp.y += sp.vy;
            sp.vy += grav;
            sp.life -= 1.0;
        }
        self.spray
            .retain(|sp| sp.life > 0.0 && sp.x >= -0.04 && sp.x <= 1.04 && sp.y <= 1.04);

        for b in &mut self.bios {
            b.x += b.vx;
            b.y += b.vy;
            b.vx *= 0.95;
            b.life -= 1.0;
        }
        self.bios
            .retain(|b| b.life > 0.0 && b.x >= 0.0 && b.x <= 1.0 && b.y >= 0.0 && b.y <= 1.0);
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
