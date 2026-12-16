//! Submarine: full-screen 5-biome deep-ocean expedition led by a sculptural
//! yellow explorer submersible. Bobs in a warm golden-dawn turquoise lagoon at
//! rest beneath puffy cumulus clouds, gulls, god-rays, swaying kelp, and bright
//! coral; dives past a tilted wooden galleon shipwreck, flashing silver fish
//! schools, and a flapping manta ray; illuminates pulsing twilight jellyfish
//! with twin golden volumetric searchlights; traverses a midnight abyss of
//! neon siphonophore ribbons and a stalking anglerfish; and cruises above
//! roaring incandescent Mariana hydrothermal vent chimneys at peak level!

use std::f64::consts::{PI, TAU};

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, Crew, Mate};
use crate::flow::night::{NIGHT_HORIZON, NIGHT_ZENITH};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, clamp01, dist, hash1, mix, noise1, smoothstep};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, blend_px, companion_color, custom_def, draw_night_sky,
    ease_tint, hero_tint, lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("submarine", 220.0, |seed| Box::new(Submarine::new(seed)));

#[inline]
fn quant(k: f64, steps: f64) -> f64 {
    (clamp01(k) * steps).floor() / steps
}

#[inline]
fn clear_dot_px(p: &mut Painter, x: i32, y: i32) {
    if x < 0 || y < 0 || x as usize >= p.w || y as usize >= p.h {
        return;
    }
    let cols = p.w >> 1;
    let cell = (y as usize >> 1) * cols + (x as usize >> 1);
    if cell < p.dots.len() {
        p.dots[cell] = 0;
    }
}

#[inline]
fn set_solid(p: &mut Painter, x: i32, y: i32, color: u32, keep: bool) {
    if x < 0 || y < 0 || x as usize >= p.w || y as usize >= p.h {
        return;
    }
    clear_dot_px(p, x, y);
    p.set(x as f64, y as f64, color, keep);
}

#[inline]
fn safe_dot(p: &mut Painter, dx: f64, dy: f64, color: u32) {
    let ix = dx.floor() as i32;
    let iy = dy.floor() as i32;
    if ix < 0 || iy < 0 || ix as usize >= p.dw || iy as usize >= p.dh {
        return;
    }
    let cols = p.w >> 1;
    let c = ix as usize >> 1;
    let r = iy as usize >> 2;
    let cell = r * cols + c;
    if cell >= p.lamps.len() || p.lamps[cell] >= 0 {
        return;
    }
    let k0 = 2 * r * p.w + 2 * c;
    if k0 + p.w + 1 >= p.px.len() {
        return;
    }
    if p.keep[k0] != 0 || p.keep[k0 + 1] != 0 || p.keep[k0 + p.w] != 0 || p.keep[k0 + p.w + 1] != 0
    {
        return;
    }
    let q0 = p.px[k0];
    if dist(q0, p.px[k0 + 1]) > 1800
        || dist(q0, p.px[k0 + p.w]) > 1800
        || dist(q0, p.px[k0 + p.w + 1]) > 1800
    {
        return;
    }
    p.dot(ix as f64, iy as f64, color);
}

fn safe_ring(p: &mut Painter, cx: f64, cy: f64, r: f64, color: u32, glint: Option<u32>) {
    if r < 0.75 {
        safe_dot(p, cx, cy, glint.unwrap_or(color));
        return;
    }
    let steps = (r * TAU * 1.35).ceil().max(8.0) as usize;
    for i in 0..steps {
        let ang = (i as f64 / steps as f64) * TAU;
        let col = if let Some(g) = glint {
            if ang > PI * 1.08 && ang < PI * 1.48 {
                g
            } else {
                color
            }
        } else {
            color
        };
        safe_dot(p, cx + ang.cos() * r, cy + ang.sin() * r, col);
    }
}

#[derive(Clone, Debug)]
struct Bubble {
    /// Braille dot coordinates (`x` in `0..dw`, `y` in `0..dh`).
    x: f64,
    y: f64,
    r: f64,
    vy: f64,
    phase: f64,
    life: f64,
    murky: bool,
}

#[derive(Clone, Debug)]
struct VentSpark {
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    life: f64,
}

#[derive(Debug)]
struct Submarine {
    ps: PixelScene,
    seed: f64,
    rng: Rng,
    crew: Crew,
    seeded_state: bool,
    /// Normalized dive depth: 0.0 = sunlit lagoon surface, 1.0 = Mariana vents.
    depth: f64,
    pitch: f64,
    speed: f64,
    scroll_x: f64,
    cloud_x: f64,
    prop_t: f64,
    motion_t: f64,
    sonar_r: f64,
    k_smoke: f64,
    k_blue: f64,
    bubbles: Vec<Bubble>,
    vent_sparks: Vec<VentSpark>,
    w: usize,
    h: usize,
}

struct Pal {
    sky_top: u32,
    sky_bot: u32,
    sun_core: u32,
    sun_halo: u32,
    cloud_hi: u32,
    cloud_lo: u32,
    gull: u32,
    water_top: u32,
    water_mid: u32,
    water_bot: u32,
    wave_crest: u32,
    foam: u32,
    god_ray: u32,
    sand_hi: u32,
    sand_lo: u32,
    kelp_hi: u32,
    kelp_lo: u32,
    corals: [u32; 4],
    wreck_hi: u32,
    wreck_lo: u32,
    manta: u32,
    fish: u32,
    jelly: [u32; 3],
    bio_a: u32,
    bio_b: u32,
    bio_c: u32,
    angler: u32,
    lure: u32,
    basalt_far: u32,
    basalt_hi: u32,
    basalt_lo: u32,
    fissure: u32,
    vent_core: u32,
    vent_hot: u32,
    vent_amber: u32,
    vent_smoke_hi: u32,
    vent_smoke_lo: u32,
    hull_hi: u32,
    hull_mid: u32,
    hull_lo: u32,
    stripe: u32,
    brass: u32,
    dome: u32,
    viewport: u32,
    beacon: u32,
    shroud: u32,
    prop_a: u32,
    prop_b: u32,
    claw: u32,
    beam: u32,
    bubble: u32,
    bubble_glint: u32,
    sediment_hi: u32,
    sediment_lo: u32,
    sonar: u32,
    tether: u32,
}

impl Submarine {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 31.0 + 17.0),
            crew: Crew::new(4, 28.0, 34.0),
            seeded_state: false,
            depth: 0.0,
            pitch: 0.0,
            speed: 0.0,
            scroll_x: seed * 19.0,
            cloud_x: seed * 11.0,
            prop_t: 0.0,
            motion_t: 0.0,
            sonar_r: 0.0,
            k_smoke: 0.0,
            k_blue: 0.0,
            bubbles: Vec::new(),
            vent_sparks: Vec::new(),
            w: 0,
            h: 0,
        }
    }

    fn reset_size(&mut self, w: usize, h: usize) {
        self.w = w;
        self.h = h;
        self.bubbles.clear();
        self.vent_sparks.clear();
    }

    fn sub_pos_band(&self, w: usize, h: usize, t: f64) -> (f64, f64, f64) {
        let wf = w as f64;
        let hf = h as f64;
        let z = self.depth;
        let surf_base = if h <= 6 {
            1.6
        } else if h <= 10 {
            2.4
        } else {
            (hf * 0.30).clamp(3.0, 7.5)
        };
        let surf_y = lerp(surf_base, -5.0, smoothstep(0.02, 0.30, z));
        let bob = (t * 0.09 + self.seed).sin() * if h <= 8 { 0.35 } else { 0.75 };
        let sx = wf * if w <= 34 { 0.42 } else { 0.36 };
        let idle_y = (surf_base + if h <= 8 { 1.4 } else { 1.8 }).min(hf - 1.8);
        let dive_y = hf * lerp(0.42, 0.38, smoothstep(0.75, 1.0, z));
        let sy = lerp(idle_y, dive_y, smoothstep(0.0, 0.28, z)) + bob;
        let min_y = if h >= 18 { 3.2 } else { 2.0 };
        let max_y = (hf - if h >= 18 { 3.5 } else { 1.8 }).max(min_y);
        (sx, sy.clamp(min_y, max_y), surf_y)
    }

    fn sub_pos_tall(&self, w: usize, h: usize, t: f64) -> (f64, f64, f64) {
        let wf = w as f64;
        let hf = h as f64;
        let surf_y = (hf * 0.14).clamp(3.0, 14.0);
        let top_sub = surf_y + 1.8;
        let bot_sub = (hf * 0.78).max(top_sub + 2.0);
        let sx = wf * 0.48
            + (t * 0.045 + self.seed).sin() * (wf * 0.16).min(7.0) * (0.2 + self.depth * 0.8);
        let sy = lerp(top_sub, bot_sub, self.depth) + (t * 0.10).sin() * 0.8;
        (sx, sy.clamp(2.5, (hf - 3.0).max(2.5)), surf_y)
    }

    fn palette(&self, d: &PixelDials) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let water_hue = hue.map(|h| shift_hue(h, 18.0));
        let stripe_hue = hue.map(|h| shift_hue(h, -42.0));
        let bio_hue = hue.map(|h| shift_hue(h, -52.0));
        let n = d.night;
        let z = self.depth;
        let s = self.k_smoke;
        let b = self.k_blue;

        let dawn = 1.0 - smoothstep(0.0, 0.18, z);
        let st_day = wash_tint(mix(0x3490e4, 0x5688d0, dawn), water_hue, 0.56, 0.11);
        let sb_day = wash_tint(mix(0xb8e6fc, 0xf7c88a, dawn), water_hue, 0.46, 0.09);

        // 5 ocean depth biomes: lagoon -> shipwreck reef -> twilight -> midnight -> Mariana vent trench
        let (wt_d, wm_d, wb_d) = if z < 0.22 {
            let k = z / 0.22;
            (
                mix(0x24cad4, 0x18a2c8, k),
                mix(0x149ab8, 0x1076a6, k),
                mix(0x0d7298, 0x0a4e80, k),
            )
        } else if z < 0.44 {
            let k = (z - 0.22) / 0.22;
            (
                mix(0x18a2c8, 0x0f5694, k),
                mix(0x1076a6, 0x0b3a72, k),
                mix(0x0a4e80, 0x072452, k),
            )
        } else if z < 0.68 {
            let k = (z - 0.44) / 0.24;
            (
                mix(0x0f5694, 0x061b3c, k),
                mix(0x0b3a72, 0x04122a, k),
                mix(0x072452, 0x020a1a, k),
            )
        } else if z < 0.86 {
            let k = (z - 0.68) / 0.18;
            (
                mix(0x061b3c, 0x040d1e, k),
                mix(0x04122a, 0x030916, k),
                mix(0x020a1a, 0x040710, k),
            )
        } else {
            let k = (z - 0.86) / 0.14;
            (
                mix(0x040d1e, 0x050a16, k),
                mix(0x030916, 0x090a14, k),
                mix(0x040710, 0x220c08, k), // volcanic vent trench underglow!
            )
        };
        let night_surf = (1.0 - z * 0.72) * n;
        let wt_w = wash_tint(
            mix(wt_d, 0x050e20, night_surf * 0.76),
            water_hue,
            0.58,
            0.10,
        );
        let wm_w = wash_tint(
            mix(wm_d, 0x030a18, night_surf * 0.78),
            water_hue,
            0.56,
            0.09,
        );
        let wb_w = wash_tint(
            mix(wb_d, 0x020610, night_surf * 0.80),
            water_hue,
            0.52,
            0.08,
        );

        let t_wat = |c: u32| apply_tints(c, s, b, 0x5c4a34, 0.68, 0.72);
        let t_bio = |c: u32| apply_tints(c, s, b, 0x867c6e, 0.42, 0.35);

        let hull_hi_b = hero_tint(0xffe262, hue, 0.19);
        let hull_mid_b = hero_tint(0xf5c228, hue, 0.21);
        let hull_lo_b = hero_tint(0xa87610, hue, 0.17);
        let stripe_b = hero_tint(0xdc382c, stripe_hue, 0.19);
        let sub_dim = z * 0.12 + n * (1.0 - z) * 0.12;
        let t_hull = |c: u32| apply_tints(mix(c, 0x101826, sub_dim), s, b, 0x8c7e66, 0.36, 0.48);

        let bio_a = hero_tint(0x36f4f0, bio_hue, 0.20);
        let bio_b = hero_tint(0xf672dc, bio_hue.map(|h| shift_hue(h, 96.0)), 0.19);
        let bio_c = hero_tint(0x74ff9a, bio_hue.map(|h| shift_hue(h, -90.0)), 0.18);

        Pal {
            sky_top: apply_tints(
                mix(st_day, wash_tint(NIGHT_ZENITH, water_hue, 0.38, 0.05), n),
                s,
                b,
                0x706a62,
                0.65,
                0.65,
            ),
            sky_bot: apply_tints(
                mix(sb_day, wash_tint(NIGHT_HORIZON, water_hue, 0.42, 0.06), n),
                s,
                b,
                0x82786c,
                0.65,
                0.62,
            ),
            sun_core: apply_tints(0xfff6d2, s, b, 0xd8d4cc, 0.55, 0.4),
            sun_halo: apply_tints(
                mix(0xffd27a, 0xffa652, dawn * 0.6),
                s,
                b,
                0x9e9488,
                0.65,
                0.48,
            ),
            cloud_hi: apply_tints(
                mix(mix(0xffffff, 0xfff0da, dawn * 0.5), 0x1b263d, n),
                s,
                b,
                0x908c84,
                0.58,
                0.32,
            ),
            cloud_lo: apply_tints(
                mix(mix(0xb6c8de, 0xd2b09e, dawn * 0.5), 0x0e1526, n),
                s,
                b,
                0x625e56,
                0.65,
                0.48,
            ),
            gull: mix(0x283648, 0x8ea4c2, n * 0.7),
            water_top: t_wat(wt_w),
            water_mid: t_wat(wm_w),
            water_bot: t_wat(wb_w),
            wave_crest: t_wat(mix(wash_tint(0x4ee6e8, water_hue, 0.42, 0.10), 0x183054, n)),
            foam: apply_tints(
                mix(0xf4fcff, 0x9ab8dc, n * 0.55),
                s,
                b,
                0xaba294,
                0.52,
                0.28,
            ),
            god_ray: apply_tints(mix(0xc4f8ff, 0x76a8e8, n), s, b, 0x9c8e78, 0.62, 0.45),
            sand_hi: t_wat(mix(0xc8b47c, 0x1b2634, n * 0.78)),
            sand_lo: t_wat(mix(0x948050, 0x101824, n * 0.80)),
            kelp_hi: t_wat(mix(0x3ec668, 0x124236, n * 0.72)),
            kelp_lo: t_wat(mix(0x1f8c46, 0x092822, n * 0.75)),
            corals: [
                t_bio(mix(0xf46068, 0x642638, n * 0.55)),
                t_bio(mix(0xf89834, 0x6c4220, n * 0.55)),
                t_bio(mix(0xb86cf0, 0x4c2c72, n * 0.55)),
                t_bio(mix(0xf4d244, 0x6c5e24, n * 0.55)),
            ],
            wreck_hi: t_wat(mix(0x2a3c52, 0x142234, n * 0.5)),
            wreck_lo: t_wat(mix(0x142234, 0x0a1320, n * 0.5)),
            manta: t_wat(mix(0x0b2646, 0x071428, n * 0.5)),
            fish: apply_tints(
                mix(0xd8f4ff, 0x7cb4d8, n * 0.45),
                s,
                b,
                0x9ca0a4,
                0.45,
                0.25,
            ),
            jelly: [t_bio(bio_a), t_bio(bio_b), t_bio(0xb48cff)],
            bio_a: t_bio(bio_a),
            bio_b: t_bio(bio_b),
            bio_c: t_bio(bio_c),
            angler: t_wat(0x0c162c),
            lure: 0x7effec,
            basalt_far: t_wat(0x121520),
            basalt_hi: t_wat(0x282834),
            basalt_lo: t_wat(0x13131c),
            fissure: apply_tints(0xff4a18, s, b, 0x805a3e, 0.42, 0.62),
            vent_core: 0xfff4ae,
            vent_hot: apply_tints(0xff7e18, s, b, 0xb0804c, 0.35, 0.52),
            vent_amber: apply_tints(0xcc3c10, s, b, 0x7a5234, 0.42, 0.58),
            vent_smoke_hi: apply_tints(0x4c403c, s, b, 0x6c5a44, 0.5, 0.6),
            vent_smoke_lo: apply_tints(0x242024, s, b, 0x463a2c, 0.5, 0.6),
            hull_hi: t_hull(hull_hi_b),
            hull_mid: t_hull(hull_mid_b),
            hull_lo: t_hull(hull_lo_b),
            stripe: t_hull(stripe_b),
            brass: 0x463218,
            dome: mix(0xb8f0ff, 0xfff0b0, clamp01(z * 1.1 + n * 0.65)),
            viewport: mix(0xdcfaff, 0xfff2a8, clamp01(z * 1.1 + n * 0.7)),
            beacon: 0xffaa24,
            shroud: 0x2a3444,
            prop_a: 0xf4d678,
            prop_b: 0x9c7c30,
            claw: 0xd0dce8,
            beam: apply_tints(0xffeeb4, s, b, 0xbca27c, 0.45, 0.42),
            bubble: apply_tints(
                mix(0xaadcf8, 0x6ca4d0, z * 0.35),
                s,
                b,
                0x9c8c74,
                0.52,
                0.25,
            ),
            bubble_glint: 0xffffff,
            sediment_hi: 0x886c48,
            sediment_lo: 0x523e28,
            sonar: 0x64f0ff,
            tether: apply_tints(0x5c7c98, s, b, 0x7a6c56, 0.4, 0.2),
        }
    }

    fn sonar_boost(&self, x: f64, y: f64, sx: f64, sy: f64) -> f64 {
        if self.k_blue < 0.20 {
            return 0.0;
        }
        let d_px = ((x - (sx + 4.0)).powi(2) + ((y - sy) * 2.0).powi(2)).sqrt();
        let diff = (d_px - self.sonar_r).abs();
        if diff < 3.6 {
            (1.0 - diff / 3.6) * self.k_blue * 0.85
        } else {
            0.0
        }
    }

    fn draw_sky_and_surface(&self, p: &mut Painter, d: &PixelDials, pal: &Pal, surf_y: f64) {
        let sy_max = (surf_y.ceil() as i32 + 2).min(p.h as i32);
        if sy_max <= 0 {
            return;
        }
        let sky_h = surf_y.max(1.0);
        for y in 0..sy_max.max(0) as usize {
            let k = quant(y as f64 / sky_h, 5.0);
            let col = mix(pal.sky_top, pal.sky_bot, k);
            p.px[y * p.w..(y + 1) * p.w].fill(col);
        }

        let day_vis = (1.0 - d.night) * (1.0 - self.k_smoke * 0.6);
        let sun_x = p.w as f64 * 0.78;
        if day_vis > 0.08 && surf_y >= 2.0 {
            let sun_y = (surf_y - 1.2).max(0.8);
            soft_orb(
                p,
                sun_x,
                sun_y,
                (surf_y * 1.4).clamp(3.0, 9.0),
                pal.sun_halo,
                0.36 * day_vis,
                true,
            );
            blend_px(p, sun_x, sun_y, pal.sun_core, day_vis, false);
            if surf_y >= 4.0 {
                blend_px(p, sun_x - 1.0, sun_y, pal.sun_core, day_vis * 0.85, false);
                blend_px(p, sun_x + 1.0, sun_y, pal.sun_core, day_vis * 0.85, false);
            }
        }

        if d.night > 0.08 && surf_y >= 1.5 {
            draw_night_sky(
                p,
                d.columns,
                d.rows,
                d.tall,
                (surf_y.floor() as usize).max(1),
                d.night,
                self.motion_t,
                self.seed,
                true,
                self.k_smoke * 0.55,
            );
        }

        // Crisp puffy shadowed white cumulus clouds drifting across sky
        if surf_y >= 2.5 {
            let slot_w = 24.0;
            let scroll = self.cloud_x + self.scroll_x * 0.10;
            let c0 = ((scroll - 10.0) / slot_w).floor() as i32;
            let c1 = ((scroll + p.w as f64 + 10.0) / slot_w).ceil() as i32;
            let scale = if surf_y >= 6.0 { 0.85 } else { 0.48 };
            for ci in c0..=c1 {
                if hash1(ci as f64 * 37.3 + self.seed) < 0.25 {
                    continue;
                }
                let cx = ci as f64 * slot_w + hash1(ci as f64 * 17.7) * 10.0 - scroll;
                let cy = (surf_y * 0.45 + (hash1(ci as f64 * 53.1) - 0.5) * 1.2)
                    .clamp(0.8, surf_y - 0.9);
                let bot = cy.round() as i32;
                let rx = 3.8 * scale;
                let ry = 1.4 * scale;
                for y in (cy - ry).floor().max(0.0) as i32..=bot.min(sy_max - 1) {
                    for x in (cx - rx).floor().max(0.0) as i32
                        ..=(cx + rx).ceil().min(p.w as f64 - 1.0) as i32
                    {
                        let dx = (x as f64 - cx) / rx.max(0.8);
                        let dy = (y as f64 - cy) / ry.max(0.5);
                        if dx * dx + dy * dy <= 1.0 {
                            set_solid(
                                p,
                                x,
                                y,
                                if y == bot { pal.cloud_lo } else { pal.cloud_hi },
                                false,
                            );
                        }
                    }
                }
            }
        }

        // Gliding gulls over sunlit lagoon
        if surf_y >= 3.2 && d.night < 0.6 {
            let mt = self.motion_t;
            let g_count = (p.w / 32).clamp(1, 4);
            for gi in 0..g_count {
                let fg = gi as f64;
                let gx = ((fg * 29.0 + mt * (0.14 + fg * 0.03) - self.scroll_x * 0.08)
                    .rem_euclid(p.w as f64 + 8.0)
                    - 4.0)
                    .round() as i32;
                let gy = (surf_y * 0.38 + (mt * 0.08 + fg * 2.1).sin() * 0.8).round() as i32;
                if gy >= 0 && gy < surf_y as i32 {
                    let wing_up = (mt * 0.22 + fg * 1.7).sin() > 0.0;
                    set_solid(p, gx, gy, pal.gull, false);
                    set_solid(
                        p,
                        gx - 1,
                        if wing_up { gy - 1 } else { gy },
                        pal.gull,
                        false,
                    );
                    set_solid(
                        p,
                        gx + 1,
                        if wing_up { gy - 1 } else { gy },
                        pal.gull,
                        false,
                    );
                }
            }
        }
    }

    fn draw_water_fill(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        surf_y: f64,
        is_tall: bool,
    ) {
        let w = p.w as i32;
        let h = p.h as i32;
        let moon_x = p.w as f64 * 0.82;
        let sun_x = p.w as f64 * 0.78;
        let steps = if is_tall {
            14.0
        } else if h <= 8 {
            4.0
        } else {
            7.0
        };

        let mt = self.motion_t;
        for x in 0..w {
            let xf = x as f64;
            let wave = (xf * 0.18 + self.scroll_x * 0.32 + mt * 0.09).sin() * 0.55
                + (xf * 0.34 - mt * 0.13).sin() * 0.28;
            let top_y = (surf_y + wave).round() as i32;
            let y_start = top_y.max(0);
            if y_start >= h {
                continue;
            }
            let span = (h - y_start).max(1) as f64;
            for y in y_start..h {
                let col = if is_tall {
                    // Full 5-biome stacked water column simultaneously visible!
                    let k = quant(
                        (y as f64 - surf_y.max(0.0)) / (h as f64 - surf_y.max(0.0)).max(1.0),
                        steps,
                    );
                    if k < 0.25 {
                        mix(0x1fc2cf, 0x106ba2, k / 0.25)
                    } else if k < 0.56 {
                        mix(0x106ba2, 0x072656, (k - 0.25) / 0.31)
                    } else if k < 0.82 {
                        mix(0x072656, 0x030c1e, (k - 0.56) / 0.26)
                    } else {
                        mix(0x030c1e, 0x200c08, (k - 0.82) / 0.18)
                    }
                } else {
                    let k = quant((y - y_start) as f64 / span, steps);
                    if k < 0.5 {
                        mix(pal.water_top, pal.water_mid, k * 2.0)
                    } else {
                        mix(pal.water_mid, pal.water_bot, (k - 0.5) * 2.0)
                    }
                };
                let mut out = if is_tall {
                    let k_y = clamp01(
                        (y as f64 - surf_y.max(0.0)) / (h as f64 - surf_y.max(0.0)).max(1.0),
                    );
                    let dark_top = (1.0 - k_y * 0.8) * d.night * 0.68;
                    mix(mix(col, 0x040b18, dark_top), pal.water_mid, 0.34)
                } else {
                    col
                };
                // Glassy rolling turquoise wave crest & crisp white foam!
                if y == top_y && surf_y > -1.0 {
                    let crest_foam = wave > 0.32 || (x + (mt * 0.2) as i32).rem_euclid(11) == 0;
                    out = if crest_foam { pal.foam } else { pal.wave_crest };
                    // Sparkling silver moonpath (night) or golden sunpath (idle dawn)
                    if d.night > 0.25 && (xf - moon_x).abs() < 4.5 && (x + mt as i32) % 2 == 0 {
                        out = mix(out, 0xf2f4fc, 0.78 * d.night);
                    } else if d.night < 0.3
                        && self.depth < 0.15
                        && (xf - sun_x).abs() < 5.0
                        && (x + mt as i32) % 2 == 0
                    {
                        out = mix(out, pal.sun_core, 0.70 * (1.0 - d.night));
                    }
                } else if y == top_y + 1 && surf_y > -1.0 {
                    out = mix(out, pal.wave_crest, 0.35);
                    if d.night > 0.25 && (xf - moon_x).abs() < 3.2 && (x + mt as i32 / 2) % 2 == 0 {
                        out = mix(out, 0xdce6f8, 0.45 * d.night);
                    }
                }
                set_solid(p, x, y, out, false);
            }
        }
    }

    /// Slanted animated volumetric sunlight god-ray curtains through shallow turquoise water.
    fn draw_god_rays(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        surf_y: f64,
        weight: f64,
        y_limit: i32,
    ) {
        let vis = weight * (1.0 - self.k_smoke * 0.65) * lerp(0.30, 0.12, d.night);
        if vis <= 0.02 {
            return;
        }
        let ray_sp = 15.0;
        let shift = (self.scroll_x * 0.22 + (self.motion_t * 0.04).sin() * 3.0).rem_euclid(ray_sp);
        let y0 = surf_y.max(0.0).floor() as i32;
        let y1 = y_limit.min(p.h as i32);
        let max_d = (y1 - y0).max(1) as f64;
        let count = (p.w as f64 / ray_sp).ceil() as i32 + 2;
        for ri in -1..=count {
            let rx0 = ri as f64 * ray_sp - shift;
            for y in y0..y1 {
                let dy = (y - y0) as f64;
                let frac = dy / max_d;
                let cx = rx0 + dy * 0.62;
                let hw = 1.1 + frac * 2.4;
                for dx in -(hw.ceil() as i32)..=(hw.ceil() as i32) {
                    let edge = 1.0 - dx.abs() as f64 / (hw + 0.4);
                    let glow = edge * (1.0 - frac * 0.75) * vis;
                    if glow > 0.015 {
                        add_px(p, cx + dx as f64, y as f64, pal.god_ray, glow);
                    }
                }
            }
        }
    }

    /// Biome 0: sandy lagoon floor + colorful branching coral heads + swaying green kelp forests.
    fn draw_lagoon_reef(&self, p: &mut Painter, pal: &Pal, weight: f64) {
        if weight <= 0.05 || p.h < 6 {
            return;
        }
        let w = p.w as i32;
        let h = p.h as i32;
        let base_h = if h >= 20 {
            3.2
        } else if h >= 12 {
            2.2
        } else {
            1.1
        };
        let drop = (1.0 - weight) * 5.0;
        for x in 0..w {
            let u = x as f64 + self.scroll_x * 0.68;
            let fy = (h as f64 - base_h + drop - noise1(u * 0.08, 13.0) * 1.4).round() as i32;
            for y in fy.max(0)..h {
                set_solid(
                    p,
                    x,
                    y,
                    if y == fy { pal.sand_hi } else { pal.sand_lo },
                    false,
                );
            }
        }
        let slot_w = 11.0;
        let scroll = self.scroll_x * 0.68;
        let s0 = ((scroll - 6.0) / slot_w).floor() as i32;
        let s1 = ((scroll + w as f64 + 6.0) / slot_w).ceil() as i32;
        for si in s0..=s1 {
            let sx = (si as f64 * slot_w - scroll).round() as i32;
            let fy = (h as f64 - base_h + drop - noise1(si as f64 * slot_w * 0.08, 13.0) * 1.4)
                .round() as i32;
            if fy >= h + 1 {
                continue;
            }
            if si.rem_euclid(2) == 0 {
                // Swaying tall green kelp frond
                let kh = if h >= 18 {
                    6
                } else if h >= 11 {
                    4
                } else {
                    2
                };
                for dy in 1..=kh {
                    let sway = ((self.motion_t * 0.14 + si as f64 * 1.7 + dy as f64 * 0.55).sin()
                        * 0.9)
                        .round() as i32;
                    let c = if dy % 2 == 0 {
                        pal.kelp_hi
                    } else {
                        pal.kelp_lo
                    };
                    set_solid(p, sx + sway, fy - dy, c, false);
                }
            } else {
                // Colorful branching coral reef head
                let col = pal.corals[si.rem_euclid(4) as usize];
                let hi = mix(col, 0xffffff, 0.25);
                set_solid(p, sx, fy - 1, col, true);
                set_solid(p, sx - 1, fy - 1, col, true);
                set_solid(p, sx + 1, fy - 1, col, true);
                if h >= 10 {
                    set_solid(p, sx - 1, fy - 2, hi, true);
                    set_solid(p, sx + 1, fy - 2, hi, true);
                }
                if h >= 16 {
                    set_solid(p, sx, fy - 2, col, true);
                    set_solid(p, sx, fy - 3, hi, true);
                }
            }
        }
    }

    /// Biome 1: tilted wooden galleon shipwreck, flashing silver reef fish schools, flapping manta ray!
    fn draw_shipwreck_biome(
        &self,
        p: &mut Painter,
        pal: &Pal,
        weight: f64,
        sx_sub: f64,
        sy_sub: f64,
    ) {
        if weight <= 0.05 {
            return;
        }
        let w = p.w as i32;
        let h = p.h as i32;

        // Large dramatic silhouetted wooden galleon shipwreck drifting along far floor
        let period = 92.0;
        let ship_scroll = self.scroll_x * 0.28;
        let g0 = ((ship_scroll - 28.0) / period).floor() as i32;
        let g1 = ((ship_scroll + w as f64 + 28.0) / period).ceil() as i32;
        let floor_y = (h as f64 - 1.0 + (1.0 - weight) * 6.0).round() as i32;
        for gi in g0..=g1 {
            let gx = (gi as f64 * period + 36.0 - ship_scroll).round() as i32;
            let hull_len = if h >= 14 { 20 } else { 13 };
            let hull_h = if h >= 16 { 4 } else { 2 };
            let boost = self.sonar_boost(gx as f64, (floor_y - 2) as f64, sx_sub, sy_sub);
            let w_hi = mix(pal.wreck_hi, pal.sonar, boost * 0.65);
            let w_lo = mix(pal.wreck_lo, pal.sonar, boost * 0.45);
            // Tilted hull + curved stern castle
            for dx in -(hull_len / 2)..=(hull_len / 2) {
                let tilt = dx / 6;
                let stern_lift = if dx < -(hull_len / 4) { 1 } else { 0 };
                let bow_cut = if dx > hull_len / 2 - 2 { 1 } else { 0 };
                let col_h = (hull_h + stern_lift - bow_cut).max(1);
                for dy in 0..col_h {
                    let px = gx + dx;
                    let py = floor_y - dy + tilt;
                    if py >= 0 && py < h {
                        let c = if dy == col_h - 1 { w_hi } else { w_lo };
                        blend_px(p, px as f64, py as f64, c, weight, false);
                    }
                }
            }
            // Broken leaning masts + yardarm + bowsprit
            if h >= 8 {
                let mh = if h >= 18 {
                    8
                } else if h >= 12 {
                    5
                } else {
                    3
                };
                for &mx_off in &[-(hull_len / 5), hull_len / 6] {
                    for dy in 1..=mh {
                        let mx = gx + mx_off + dy / 3;
                        let my = floor_y - hull_h - dy;
                        if my >= 0 && my < h {
                            blend_px(p, mx as f64, my as f64, w_hi, weight, false);
                            if dy == mh - 2 {
                                blend_px(p, (mx - 2) as f64, my as f64, w_hi, weight, false);
                                blend_px(p, (mx - 1) as f64, my as f64, w_hi, weight, false);
                                blend_px(p, (mx + 1) as f64, my as f64, w_hi, weight, false);
                                blend_px(p, (mx + 2) as f64, my as f64, w_hi, weight, false);
                            }
                        }
                    }
                }
                // Angled bowsprit
                for k in 1..=4 {
                    blend_px(
                        p,
                        (gx + hull_len / 2 + k) as f64,
                        (floor_y - hull_h + 1 - k / 2) as f64,
                        w_hi,
                        weight,
                        false,
                    );
                }
            }
        }

        // Huge graceful dark-winged MANTA RAY slowly flapping across background!
        let mt = self.motion_t;
        let m_span = (w as f64 + 34.0).max(52.0);
        let mx = m_span
            - (self.scroll_x * 0.36 + mt * 0.16 + self.seed * 19.0).rem_euclid(m_span)
            - 14.0;
        let my = h as f64 * 0.36 + (mt * 0.06).sin() * (h as f64 * 0.14).min(3.0);
        let flap = (mt * 0.11).sin();
        let m_boost = self.sonar_boost(mx, my, sx_sub, sy_sub);
        let m_col = mix(pal.manta, pal.sonar, m_boost * 0.72);
        let wing: i32 = if w >= 44 { 6 } else { 4 };
        for dx in -wing..=wing {
            let adx = dx.abs() as f64;
            let wy = (my + (adx / wing as f64).powf(1.5) * flap * 1.8).round() as i32;
            blend_px(
                p,
                (mx.round() as i32 + dx) as f64,
                wy as f64,
                m_col,
                weight * 0.92,
                false,
            );
            if dx.abs() <= 2 {
                blend_px(
                    p,
                    (mx.round() as i32 + dx) as f64,
                    (wy + 1) as f64,
                    m_col,
                    weight * 0.85,
                    false,
                );
            }
        }
        // Long trailing whip tail
        for ti in 1..=4 {
            let tw = ((mt * 0.16 - ti as f64 * 0.7).sin() * 0.7).round() as i32;
            blend_px(
                p,
                (mx.round() as i32 + wing + ti) as f64,
                (my.round() as i32 + tw) as f64,
                m_col,
                weight * 0.68,
                false,
            );
        }

        // Schools of 14 flashing silver reef fish!
        let school_x = (w as f64 + 24.0)
            - (self.scroll_x * 0.56 + mt * 0.25).rem_euclid(w as f64 + 28.0)
            - 8.0;
        let school_y = h as f64 * 0.58 + (mt * 0.09).sin() * (h as f64 * 0.14).min(2.5);
        for fi in 0..14 {
            let f = fi as f64;
            let ox = (hash1(f * 19.3) - 0.5) * 18.0 + (mt * 0.18 + f).sin() * 1.2;
            let oy = (hash1(f * 41.7) - 0.5) * (h as f64 * 0.34).min(5.0);
            let fx = (school_x + ox).round() as i32;
            let fy = (school_y + oy).round() as i32;
            if fy >= 1 && fy < h {
                let flash = (mt * 0.35 + f * 1.9).sin() > 0.45;
                let fc = if flash { 0xffffff } else { pal.fish };
                blend_px(p, fx as f64, fy as f64, fc, weight * 0.9, false);
                if flash {
                    blend_px(
                        p,
                        (fx + 1) as f64,
                        fy as f64,
                        pal.fish,
                        weight * 0.65,
                        false,
                    );
                }
            }
        }
    }

    /// Biome 2: large gracefully pulsing translucent glowing jellyfish (QUAD bells + braille tentacles later).
    #[allow(clippy::too_many_arguments)]
    fn draw_jelly_bells(
        &self,
        p: &mut Painter,
        pal: &Pal,
        weight: f64,
        y_min: f64,
        y_max: f64,
        draw_dots: bool,
    ) {
        if weight <= 0.05 || y_max <= y_min + 1.0 {
            return;
        }
        let mt = self.motion_t;
        let layers = [(0.24, 30.0, 1, 17.0), (0.50, 38.0, 2, 73.0)];
        for &(par, slot_w, radius_b, salt) in &layers {
            let scroll = self.scroll_x * par;
            let j0 = ((scroll - 10.0) / slot_w).floor() as i32;
            let j1 = ((scroll + p.w as f64 + 10.0) / slot_w).ceil() as i32;
            for ji in j0..=j1 {
                let fj = ji as f64;
                if hash1(fj * 29.1 + salt + self.seed) < 0.22 {
                    continue;
                }
                let pulse = (mt * 0.13 + fj * 2.3 + salt).sin();
                let jx = fj * slot_w + hash1(fj * 13.7 + salt) * (slot_w * 0.55) - scroll;
                let jy = lerp(y_min + 1.5, y_max - 2.0, hash1(fj * 53.3 + salt)) + pulse * 0.95;
                let col = pal.jelly[ji.rem_euclid(3) as usize];
                let core = mix(col, 0xffffff, 0.55);
                let big_r = if p.h >= 12 { radius_b } else { 1 };
                let rx = (big_r + if pulse > 0.25 && big_r >= 2 { 1 } else { 0 }).min(3);
                let cx = jx.round() as i32;
                let cy = jy.round() as i32;

                if !draw_dots {
                    soft_orb(
                        p,
                        jx,
                        jy,
                        (rx as f64 * 2.6).max(3.0),
                        col,
                        0.28 * weight,
                        true,
                    );
                    for dx in -rx..=rx {
                        blend_px(
                            p,
                            (cx + dx) as f64,
                            cy as f64,
                            if dx == 0 { core } else { col },
                            weight * 0.92,
                            true,
                        );
                        if dx.abs() < rx {
                            blend_px(
                                p,
                                (cx + dx) as f64,
                                (cy - 1) as f64,
                                if dx == 0 { core } else { col },
                                weight * 0.85,
                                true,
                            );
                        }
                    }
                    if weight > 0.45 {
                        p.lamp(cx as f64, cy as f64, core);
                    }
                } else {
                    // Silky undulating trailing braille tentacles!
                    let t_len = if p.h >= 14 { 7 } else { 4 };
                    for strand in -1..=1 {
                        let bx = jx + strand as f64 * (rx as f64 * 0.55);
                        for k in 1..=t_len {
                            let wave =
                                (mt * 0.22 - k as f64 * 0.65 + fj + strand as f64).sin() * 1.1;
                            let ty = (jy + 0.8) * 2.0 + k as f64;
                            safe_dot(p, bx + wave, ty, if k <= 2 { core } else { col });
                        }
                    }
                }
            }
        }
    }

    /// Biome 3: sweeping neon siphonophore light-ribbons & silhouetted deep-sea anglerfish with glowing lure!
    fn draw_midnight_abyss(
        &self,
        p: &mut Painter,
        pal: &Pal,
        weight: f64,
        y_min: f64,
        y_max: f64,
    ) {
        if weight <= 0.05 || y_max <= y_min + 1.0 {
            return;
        }
        let w = p.w as f64;
        let mt = self.motion_t;
        // 2 sweeping serpentine neon siphonophore ribbons
        for ri in 0..2 {
            let fr = ri as f64;
            let period = w + 36.0;
            let rx0 = period
                - (self.scroll_x * (0.32 + fr * 0.12) + mt * 0.14 + fr * 29.0).rem_euclid(period)
                - 14.0;
            let ry0 = lerp(y_min + 1.5, y_max - 1.5, 0.28 + fr * 0.46);
            let segs = if p.w >= 48 { 14 } else { 9 };
            for si in 0..segs {
                let fs = si as f64;
                let sx = rx0 + fs * 1.3;
                let sy = ry0 + (mt * 0.14 - fs * 0.55 + fr * 2.0).sin() * 1.6;
                let col = match (si + ri) % 3 {
                    0 => pal.bio_a,
                    1 => pal.bio_b,
                    _ => pal.bio_c,
                };
                if si % 2 == 0 {
                    blend_px(p, sx, sy, col, weight * 0.88, false);
                } else {
                    add_px(p, sx, sy, col, weight * 0.55);
                }
            }
        }

        // Distant silhouetted deep-sea ANGLERFISH with bright dangling glowing lure!
        let period = (w + 38.0).max(58.0);
        let ax = (period
            - (self.scroll_x * 0.26 + mt * 0.11 + self.seed * 13.0).rem_euclid(period)
            - 10.0)
            .round() as i32;
        let ay = (lerp(y_min + 2.0, y_max - 2.0, 0.55) + (mt * 0.08).sin() * 1.2).round() as i32;
        if ax >= -8 && ax <= p.w as i32 + 8 {
            // Chunky jawed silhouette facing LEFT toward the submarine!
            for dy in -1..=2 {
                let span = if dy == -1 || dy == 2 { 2 } else { 3 };
                for dx in -span..=span {
                    blend_px(
                        p,
                        (ax + dx) as f64,
                        (ay + dy) as f64,
                        pal.angler,
                        weight,
                        true,
                    );
                }
            }
            // Tail fin
            blend_px(
                p,
                (ax + 4) as f64,
                (ay - 1) as f64,
                pal.angler,
                weight,
                false,
            );
            blend_px(
                p,
                (ax + 4) as f64,
                (ay + 1) as f64,
                pal.angler,
                weight,
                false,
            );
            // Tiny pale eye & jaw teeth specks
            blend_px(p, (ax - 2) as f64, ay as f64, 0xd8f0ff, weight, true);
            blend_px(
                p,
                (ax - 3) as f64,
                (ay + 1) as f64,
                0xeef4f8,
                weight * 0.9,
                true,
            );
            // Curved stalk + glowing cyan-gold dangling lure (`p.lamp` + radial glow!)
            let lx = ax - 5;
            let ly = ay - 1 + if (mt * 0.18).sin() > 0.3 { 1 } else { 0 };
            blend_px(
                p,
                (ax - 3) as f64,
                (ay - 2) as f64,
                pal.angler,
                weight,
                false,
            );
            blend_px(
                p,
                (ax - 4) as f64,
                (ay - 2) as f64,
                pal.angler,
                weight,
                false,
            );
            soft_orb(p, lx as f64, ly as f64, 4.2, pal.lure, 0.48 * weight, true);
            if weight > 0.35 {
                p.lamp(lx as f64, ly as f64, pal.lure);
            }
        }
    }

    /// Biome 4: Mariana Hydrothermal Vent Canyon — jagged basalt walls, volcanic fissures,
    /// black-smoker mineral chimneys, and ROARING incandescent vertical columns!
    #[allow(clippy::too_many_arguments)]
    fn draw_hydrothermal_vents(
        &self,
        p: &mut Painter,
        pal: &Pal,
        weight: f64,
        sx_sub: f64,
        sy_sub: f64,
        col_top_y: i32,
    ) {
        if weight <= 0.04 {
            return;
        }
        let w = p.w as i32;
        let h = p.h as i32;
        let drop = (1.0 - weight) * 7.0;
        let mt = self.motion_t;

        // Distant jagged terraced basalt trench ridge
        for x in 0..w {
            let uf = (x as f64 + self.scroll_x * 0.25) * 0.075;
            let ridge = (noise1(uf, 37.0) * 0.65 + noise1(uf * 2.3, 83.0) * 0.35)
                * (if h >= 16 { 6.5 } else { 3.0 });
            let ry = (h as f64 - 1.5 - ridge + drop).round() as i32;
            let boost = self.sonar_boost(x as f64, ry as f64, sx_sub, sy_sub);
            let col = mix(pal.basalt_far, pal.sonar, boost * 0.5);
            for y in ry.max(0)..h {
                blend_px(p, x as f64, y as f64, col, weight * 0.85, false);
            }
        }

        // Foreground basalt floor + glowing red volcanic floor fissures
        for x in 0..w {
            let u = x as f64 + self.scroll_x * 0.68;
            let fh = if h >= 18 {
                2.6
            } else if h >= 10 {
                1.6
            } else {
                1.0
            };
            let fy = (h as f64 - fh + drop - noise1(u * 0.14, 59.0) * 1.1).round() as i32;
            let fissure = (u.floor() as i32).rem_euclid(13) <= 1;
            let pulse = 0.65 + 0.35 * (mt * 0.22 + u * 0.3).sin();
            for y in fy.max(0)..h {
                let c = if fissure && y == h - 1 {
                    mix(pal.vent_amber, pal.fissure, pulse)
                } else if y == fy {
                    pal.basalt_hi
                } else {
                    pal.basalt_lo
                };
                blend_px(p, x as f64, y as f64, c, weight, false);
            }
        }

        // Tall towering black-smoker mineral chimneys + ROARING incandescent vertical columns!
        let v_step = if w >= 60 { 22.0 } else { 15.0 };
        let scroll = self.scroll_x * 0.68;
        let v0 = ((scroll - 8.0) / v_step).floor() as i32;
        let v1 = ((scroll + w as f64 + 8.0) / v_step).ceil() as i32;
        for vi in v0..=v1 {
            let fv = vi as f64;
            let vx = (fv * v_step + hash1(fv * 19.7 + self.seed) * 5.0 - scroll).round() as i32;
            if vx < -8 || vx > w + 8 {
                continue;
            }
            let ch_h = if h >= 20 {
                4 + vi.rem_euclid(3)
            } else if h >= 12 {
                3 + vi.rem_euclid(2)
            } else {
                2
            };
            let rim_y = (h as f64 - 1.0 - ch_h as f64 + drop).round() as i32;

            // Roaring convective vertical hydrothermal plume rising from rim all the way up!
            let plume_h = (rim_y - col_top_y).max(2) as f64;
            for y in col_top_y.max(0)..rim_y.min(h) {
                let dy = (rim_y - y) as f64;
                let frac = dy / plume_h;
                let curl = (dy * 0.42 - mt * 0.34 + fv * 2.1).sin() * (0.6 + frac * 2.2);
                let puff = noise1(dy * 0.28 - mt * 0.26, fv * 17.0);
                let hw = (1.1 + frac * (if h >= 14 { 3.2 } else { 1.8 }) + puff * 1.1).max(0.8);
                let r = hw.ceil() as i32;
                for dx in -r..=r {
                    let px = vx as f64 + curl + dx as f64;
                    let edge = 1.0 - (dx.abs() as f64 / (hw + 0.35));
                    if edge <= 0.05 {
                        continue;
                    }
                    if frac < 0.24 {
                        // Incandescent white-gold -> blazing orange fire column base!
                        let c = if frac < 0.10 && dx.abs() <= 1 {
                            pal.vent_core
                        } else {
                            mix(pal.vent_core, pal.vent_hot, frac / 0.24)
                        };
                        blend_px(p, px, y as f64, c, clamp01(edge * 1.1) * weight, false);
                    } else if frac < 0.50 {
                        // Glowing amber-ember transition!
                        let k = (frac - 0.24) / 0.26;
                        let c = mix(pal.vent_hot, pal.vent_amber, k);
                        blend_px(p, px, y as f64, c, edge * (0.9 - k * 0.3) * weight, false);
                    } else {
                        // Billowing convective black-smoker mineral curls!
                        let k = (frac - 0.50) / 0.50;
                        let c = if puff > 0.55 {
                            pal.vent_smoke_hi
                        } else {
                            pal.vent_smoke_lo
                        };
                        blend_px(p, px, y as f64, c, edge * (0.68 - k * 0.45) * weight, false);
                    }
                }
            }

            // Rugged dark-basalt chimney spire
            for dy in 0..=ch_h {
                let y = rim_y + dy;
                if y < 0 || y >= h {
                    continue;
                }
                let hw = if dy == 0 {
                    1
                } else if dy >= ch_h - 1 && h >= 12 {
                    2
                } else {
                    1
                };
                for dx in -hw..=hw {
                    let c = if dx == -hw {
                        pal.basalt_hi
                    } else {
                        pal.basalt_lo
                    };
                    set_solid(p, vx + dx, y, c, true);
                }
            }
            // Blazing incandescent vent rim lamp + wide warm underglow!
            if rim_y >= 0 && rim_y < h && weight > 0.25 {
                p.lamp(vx as f64, rim_y as f64, pal.vent_core);
                soft_orb(
                    p,
                    vx as f64,
                    rim_y as f64,
                    if h >= 14 { 7.0 } else { 4.2 },
                    pal.vent_hot,
                    0.44 * weight,
                    true,
                );
            }
        }
    }

    /// Dual sweeping conical golden-white volumetric searchlights (illuminate 50%+ of forward screen!).
    fn draw_searchlights(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        sx: f64,
        sy: f64,
        surf_y: f64,
    ) {
        let strength = smoothstep(0.24, 0.52, self.depth).max(
            d.night
                * lerp(
                    0.45,
                    0.92,
                    clamp01(self.depth * 1.4 + if self.ps.dials.at_rest() { 0.0 } else { 0.35 }),
                ),
        );
        if strength <= 0.04 {
            return;
        }
        let nose_x = sx
            + if p.w >= 64 && p.h >= 18 {
                8.0
            } else if p.w < 18 {
                4.0
            } else {
                6.0
            };
        let len = (p.w as f64 * 0.56).clamp(10.0, 48.0);
        let sweep = (self.motion_t * 0.055).sin() * 0.14 - self.pitch * 0.55;
        let y_min = (surf_y + 0.5).max(0.0);

        for &beam_slope in &[sweep - 0.10, sweep + 0.11] {
            let steps = len.ceil() as i32;
            for si in 1..=steps {
                let dist_f = si as f64;
                let frac = dist_f / len;
                let bx = nose_x + dist_f;
                if bx >= p.w as f64 {
                    break;
                }
                let cy = sy + dist_f * beam_slope;
                let half = 0.55 + frac * (if p.h >= 14 { 4.6 } else { 2.4 });
                let r = half.ceil() as i32;
                for dy in -r..=r {
                    let py = cy + dy as f64;
                    if py < y_min || py >= p.h as f64 {
                        continue;
                    }
                    let edge = 1.0 - (dy.abs() as f64 / (half + 0.4));
                    let power = edge * (1.0 - frac * 0.72) * 0.32 * strength;
                    if power > 0.015 {
                        add_px(p, bx, py, pal.beam, power);
                    }
                }
            }
        }
    }

    /// Bold, sculptural yellow explorer submersible sprite (13x5 at 15x4/24x8, 18x6 at 40x12, 8x4 at 6x3).
    fn draw_submarine(&self, p: &mut Painter, pal: &Pal, sx: f64, sy: f64) {
        let tiny = p.w < 18;
        let big = p.w >= 64 && p.h >= 18;
        let rest = self.ps.dials.at_rest();
        let waiting = self.ps.dials.waiting;
        let prop_spin = !rest || (!waiting && self.depth > 0.05);
        let pt = (self.prop_t as usize) % 3;
        let beacon_on = (self.motion_t * 0.18).sin() > -0.15;
        let claw_open = (self.motion_t * 0.10).sin() > 0.0;

        let plot = |p: &mut Painter, lx: f64, ly: f64, col: u32| {
            let shear = -lx * self.pitch * 0.45;
            set_solid(
                p,
                (sx + lx).round() as i32,
                (sy + ly + shear).round() as i32,
                col,
                true,
            );
        };
        let plot_lamp = |p: &mut Painter, lx: f64, ly: f64, col: u32| {
            let shear = -lx * self.pitch * 0.45;
            clear_dot_px(
                p,
                (sx + lx).round() as i32,
                (sy + ly + shear).round() as i32,
            );
            p.lamp((sx + lx).round(), (sy + ly + shear).round(), col);
        };

        if tiny {
            // Compact 8x4 yellow sub for 6x3
            plot(p, 0.0, -2.0, pal.hull_hi);
            plot(p, 1.0, -2.0, pal.brass);
            if beacon_on {
                plot_lamp(p, -1.0, -2.0, pal.beacon);
            }
            for lx in -2..=2 {
                plot(p, lx as f64, -1.0, pal.hull_hi);
                plot(
                    p,
                    lx as f64,
                    0.0,
                    if lx == 0 { pal.viewport } else { pal.stripe },
                );
                plot(p, lx as f64, 1.0, pal.hull_lo);
            }
            plot_lamp(p, 0.0, 0.0, pal.viewport);
            plot(p, 3.0, 0.0, pal.dome);
            plot(p, -3.0, 0.0, pal.shroud);
            plot(
                p,
                -4.0,
                if prop_spin && pt == 0 { -1.0 } else { 0.0 },
                pal.prop_a,
            );
            return;
        }

        if big {
            // Grand 18x6 research submersible for 40x12!
            // Twin angled periscope & antenna masts + slow-pulsing amber beacon
            plot(p, -1.0, -4.0, pal.shroud);
            plot(p, 2.0, -4.0, pal.claw);
            plot(p, 3.0, -4.0, pal.claw); // periscope head
            plot(p, 2.0, -3.0, pal.shroud);
            if beacon_on {
                plot_lamp(p, -1.0, -4.0, pal.beacon);
            }
            // Sculpted conning tower sail + hydrofoil dive planes
            for lx in -2..=2 {
                plot(p, lx as f64, -3.0, pal.hull_hi);
                plot(
                    p,
                    lx as f64,
                    -2.0,
                    if lx == 2 { pal.stripe } else { pal.hull_mid },
                );
            }
            // Rounded top hull crown with sunlit highlight glint
            for lx in -5..=6 {
                let c = if (-2..=3).contains(&lx) {
                    0xfff4a8
                } else {
                    pal.hull_hi
                };
                plot(p, lx as f64, -1.0, mix(pal.hull_hi, c, 0.45));
            }
            // Main flank band: bold red racing stripe + 3 brass-framed glowing portholes + clear bow dome
            for lx in -6..=6 {
                plot(p, lx as f64, 0.0, pal.hull_mid);
                plot(p, lx as f64, 1.0, pal.stripe);
            }
            for &px in &[-3, 0, 3] {
                plot(p, (px - 1) as f64, 0.0, pal.brass);
                plot(p, (px + 1) as f64, 0.0, pal.brass);
                plot_lamp(p, px as f64, 0.0, pal.viewport);
            }
            plot(p, 7.0, -1.0, pal.hull_mid);
            plot(p, 7.0, 0.0, pal.dome);
            plot(p, 8.0, 0.0, pal.dome);
            plot(p, 7.0, 1.0, pal.hull_lo);
            // Shaded riveted keel belly
            for lx in -5..=5 {
                let c = if lx % 3 == 0 { pal.brass } else { pal.hull_lo };
                plot(p, lx as f64, 2.0, c);
            }
            // Forward articulated yellow mechanical grabber arm & pincer claw
            plot(p, 6.0, 2.0, pal.hull_mid);
            plot(p, 7.0, 2.0, pal.hull_mid);
            plot(p, 8.0, 2.0, pal.claw);
            plot(p, 9.0, 2.0, pal.claw);
            if claw_open {
                plot(p, 9.0, 1.0, pal.claw);
            }
            // Ringed stern tail shroud + spinning 3-phase brass propeller blades
            plot(p, -7.0, -1.0, pal.shroud);
            plot(p, -7.0, 0.0, pal.hull_lo);
            plot(p, -7.0, 1.0, pal.shroud);
            plot(p, -8.0, 0.0, pal.shroud);
            let pa = if pt == 0 { pal.prop_a } else { pal.prop_b };
            let pb = if pt == 1 { pal.prop_a } else { pal.prop_b };
            plot(p, -9.0, 0.0, pal.prop_a);
            if prop_spin {
                plot(p, -9.0, -1.0, pa);
                plot(p, -9.0, 1.0, pb);
                plot(p, -9.0, 2.0, pa);
            } else {
                plot(p, -9.0, -1.0, pal.prop_b);
                plot(p, -9.0, 1.0, pal.prop_b);
            }
            return;
        }

        // Iconic sculptural 13x5 explorer submersible (perfect at 15x4, 24x8, 120x5, 22x50!)
        // Periscope & antenna mast + slow-pulsing warm amber beacon
        plot(p, 1.0, -3.0, pal.claw);
        plot(p, 2.0, -3.0, pal.claw);
        if beacon_on {
            plot_lamp(p, -1.0, -3.0, pal.beacon);
        } else {
            plot(p, -1.0, -3.0, pal.shroud);
        }
        // Sculpted conning tower sail
        plot(p, -1.0, -2.0, pal.hull_hi);
        plot(p, 0.0, -2.0, pal.hull_hi);
        plot(p, 1.0, -2.0, pal.hull_mid);
        // Sunlit top crown
        for lx in -3..=4 {
            plot(p, lx as f64, -1.0, pal.hull_hi);
        }
        // Main flank with red/accent racing stripe + 3 bold glowing glass portholes + bow glass dome
        plot(p, -3.0, 0.0, pal.stripe);
        plot(p, -1.0, 0.0, pal.stripe);
        plot(p, 1.0, 0.0, pal.stripe);
        plot(p, 3.0, 0.0, pal.stripe);
        plot_lamp(p, -2.0, 0.0, pal.viewport);
        plot_lamp(p, 0.0, 0.0, pal.viewport);
        plot_lamp(p, 2.0, 0.0, pal.viewport);
        plot(p, 4.0, 0.0, pal.hull_mid);
        plot(p, 5.0, 0.0, pal.dome);
        plot(p, 6.0, 0.0, pal.dome);
        // Shaded riveted keel belly + forward mechanical grabber arm
        for lx in -3..=4 {
            let c = if lx == -1 || lx == 2 {
                pal.brass
            } else {
                pal.hull_lo
            };
            plot(p, lx as f64, 1.0, c);
        }
        plot(p, 5.0, 1.0, pal.hull_mid);
        plot(p, 6.0, 1.0, if claw_open { pal.claw } else { pal.hull_lo });
        // Bold ringed stern tail shroud + spinning propeller
        plot(p, -4.0, 0.0, pal.shroud);
        plot(p, -5.0, 0.0, pal.shroud);
        plot(p, -4.0, -1.0, pal.shroud);
        plot(p, -4.0, 1.0, pal.shroud);
        let pa = if pt == 0 { pal.prop_a } else { pal.prop_b };
        let pb = if pt == 2 { pal.prop_a } else { pal.prop_b };
        plot(p, -6.0, 0.0, pal.prop_a);
        if prop_spin {
            plot(p, -6.0, -1.0, pa);
            plot(p, -6.0, 1.0, pb);
        } else {
            plot(p, -6.0, -1.0, pal.prop_b);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn rov_pos(
        &self,
        m: &Mate,
        sx: f64,
        sy: f64,
        surf_y: f64,
        t: f64,
        w: usize,
        h: usize,
    ) -> (f64, f64) {
        let slot = m.slot % 4;
        let (ox, oy) = match slot {
            0 => (12.0, -2.5),
            1 => (14.5, 2.8),
            2 => (-11.5, -2.6),
            _ => (-12.5, 2.8),
        };
        let bob = (t * 0.14 + m.seed * TAU).sin() * 0.65;
        let slide = (1.0 - m.here) * if ox > 0.0 { 12.0 } else { -12.0 };
        let fail_dip = if failed(Some(m)) {
            (1.0 - m.here) * 5.0
        } else {
            0.0
        };
        let rx = (sx + ox + slide).clamp(2.0, (w as f64 - 3.0).max(2.0));
        let ry =
            (sy + oy + bob + fail_dip).clamp((surf_y + 1.2).max(1.2), (h as f64 - 2.0).max(1.2));
        (rx, ry)
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_rovs(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        sx: f64,
        sy: f64,
        surf_y: f64,
        draw_dots: bool,
    ) {
        for m in &self.crew.mates {
            if m.here <= 0.12 {
                continue;
            }
            let (rx, ry) = self.rov_pos(m, sx, sy, surf_y, self.motion_t, p.w, p.h);
            if !draw_dots {
                // Mini forward headlight cone
                for si in 1..=6 {
                    let frac = si as f64 / 6.0;
                    add_px(
                        p,
                        rx + 2.0 + si as f64,
                        ry,
                        pal.beam,
                        (1.0 - frac * 0.7) * 0.28,
                    );
                    if si >= 3 {
                        add_px(
                            p,
                            rx + 2.0 + si as f64,
                            ry + 1.0,
                            pal.beam,
                            (1.0 - frac * 0.8) * 0.16,
                        );
                    }
                }
                let base = companion_color(m.slot, m.seed);
                let hi = mix(base, 0xffffff, 0.30);
                let ix = rx.round() as i32;
                let iy = ry.round() as i32;
                // Crisp chunky 3x2 ROV drone
                set_solid(p, ix - 1, iy - 1, hi, true);
                set_solid(p, ix, iy - 1, hi, true);
                set_solid(p, ix + 1, iy - 1, pal.hull_hi, true);
                set_solid(p, ix - 1, iy, base, true);
                set_solid(p, ix, iy, base, true);
                p.lamp((ix + 1) as f64, iy as f64, pal.viewport);
                if m.waiting && beckon(m, d.t) {
                    p.lamp(ix as f64, (iy - 2).max(0) as f64, 0xffd638);
                }
            } else {
                // Slender curved braille umbilical tether linking ROV back to main sub keel!
                let x0 = sx;
                let y0 = (sy + 1.2) * 2.0;
                let x1 = rx;
                let y1 = ry * 2.0;
                let sag = ((x1 - x0).abs() * 0.18).clamp(1.2, 4.5);
                let steps = ((x1 - x0).abs() + (y1 - y0).abs()).ceil().max(6.0) as usize;
                for i in 1..steps {
                    let f = i as f64 / steps as f64;
                    let tx = lerp(x0, x1, f);
                    let ty = lerp(y0, y1, f) + (f * (1.0 - f) * 4.0) * sag;
                    safe_dot(p, tx, ty, pal.tether);
                }
                // Expanding circular sonar ping ring when waiting & beckoning!
                if m.waiting && beckon(m, d.t) {
                    let ping_r = 2.0 + (d.t * 0.45 + m.slot as f64 * 2.0).rem_euclid(5.0);
                    safe_ring(p, rx, ry * 2.0, ping_r, 0xffd638, None);
                }
            }
        }
    }

    fn draw_sediment(&self, p: &mut Painter, pal: &Pal) {
        if self.k_smoke < 0.16 {
            return;
        }
        let h = p.h as i32;
        let plume_rows = ((p.h as f64) * 0.42 * self.k_smoke).ceil() as i32;
        for y in (h - plume_rows).max(0)..h {
            let fy = 1.0 - (h - 1 - y) as f64 / plume_rows.max(1) as f64;
            for x in 0..p.w as i32 {
                let n = noise1(
                    (x as f64 + self.scroll_x * 0.45 + self.motion_t * 0.28) * 0.08 + y as f64 * 0.4,
                    127.0,
                );
                if n > 0.30 {
                    let a = (n - 0.30) * fy * 0.85 * self.k_smoke;
                    let c = if n > 0.56 {
                        pal.sediment_hi
                    } else {
                        pal.sediment_lo
                    };
                    blend_px(p, x as f64, y as f64, c, a, false);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_foreground_dots(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        sx: f64,
        sy: f64,
        surf_y: f64,
        bio_w: f64,
    ) {
        let min_dy = (surf_y.max(0.0) + 0.6) * 2.0;
        let mt = self.motion_t;
        // Hollow ringed braille bubbles trailing smoothly from stern propeller!
        for b in &self.bubbles {
            if b.y < min_dy {
                continue;
            }
            let wx = b.x + (mt * 0.18 + b.phase).sin() * 0.7;
            let col = if b.murky { pal.sediment_hi } else { pal.bubble };
            let glint = if b.murky {
                None
            } else {
                Some(pal.bubble_glint)
            };
            safe_ring(p, wx, b.y, b.r, col, glint);
        }

        // Swirling golden mineral sparks rising along roaring hydrothermal vent columns
        for sp in &self.vent_sparks {
            if sp.y >= min_dy {
                let c = if sp.life > 0.55 {
                    pal.vent_core
                } else {
                    pal.vent_hot
                };
                safe_dot(p, sp.x, sp.y, c);
            }
        }

        // Drifting marine snow / bioluminescent plankton bursts (sparkling gold inside beams!)
        let p_count = ((p.dw * p.dh) / 150).clamp(6, 48);
        let beam_on = self.depth > 0.26 || d.night > 0.25;
        for i in 0..p_count {
            let fi = i as f64;
            let px = (hash1(fi * 43.7 + self.seed) * p.dw as f64
                - self.scroll_x * (0.28 + hash1(fi * 11.3) * 0.25))
                .rem_euclid(p.dw as f64);
            let py = (hash1(fi * 71.1 + self.seed) * p.dh as f64 + (mt * 0.04 + fi).sin() * 1.4)
                .rem_euclid(p.dh as f64);
            if py < min_dy {
                continue;
            }
            let in_beam = beam_on
                && px > sx + 4.0
                && px < sx + (p.w as f64 * 0.54)
                && (py * 0.5 - sy).abs() < 0.7 + (px - sx) * 0.14;
            let col = if in_beam {
                pal.vent_core
            } else if bio_w > 0.15 {
                let tw = (mt * 0.18 + fi * 1.7).sin();
                if tw < 0.1 {
                    continue;
                }
                match i % 3 {
                    0 => pal.bio_a,
                    1 => pal.bio_b,
                    _ => pal.bio_c,
                }
            } else if self.k_smoke > 0.3 {
                pal.sediment_hi
            } else if i % 2 == 0 {
                pal.bubble
            } else {
                continue;
            };
            safe_dot(p, px, py, col);
        }

        // Large crisp expanding circular braille sonar ping rings in Tint::Blue!
        if self.k_blue > 0.20 {
            let nose_x = sx + 4.0;
            let nose_y = sy * 2.0;
            safe_ring(p, nose_x, nose_y, self.sonar_r, pal.sonar, None);
            let r2 = self.sonar_r - 14.0;
            if r2 > 1.5 {
                safe_ring(
                    p,
                    nose_x,
                    nose_y,
                    r2,
                    mix(pal.sonar, pal.water_mid, 0.48),
                    None,
                );
            }
        }
    }

    /// Tall spine mode: vertical stacked 5-biome ocean trench dive!
    fn render_tall(&self, p: &mut Painter, d: &PixelDials, pal: &Pal) {
        let w = p.w as i32;
        let h = p.h as i32;
        let (sx, sy, surf_y) = self.sub_pos_tall(p.w, p.h, self.motion_t);

        self.draw_sky_and_surface(p, d, pal, surf_y);
        self.draw_water_fill(p, d, pal, surf_y, true);

        // God-rays down from sunlit surface
        self.draw_god_rays(p, d, pal, surf_y, 0.95, (h as f64 * 0.36) as i32);

        // Narrowing rocky canyon walls & giant swaying kelp hugging left & right margins!
        let y_water0 = surf_y.ceil().max(0.0) as i32;
        for y in y_water0..h {
            let frac = (y - y_water0) as f64 / (h - y_water0).max(1) as f64;
            let max_w = (w as f64 * lerp(0.10, 0.24, frac)).clamp(2.0, 10.0);
            let wl = (1.0 + noise1(y as f64 * 0.11, 23.0) * max_w).round() as i32;
            let wr = (1.0 + noise1(y as f64 * 0.11, 67.0) * max_w).round() as i32;
            let wall_hi = if frac < 0.35 {
                pal.sand_hi
            } else {
                pal.basalt_hi
            };
            let wall_lo = if frac < 0.35 {
                pal.sand_lo
            } else {
                pal.basalt_lo
            };
            for x in 0..wl.min(w) {
                set_solid(p, x, y, if x == wl - 1 { wall_hi } else { wall_lo }, false);
            }
            for x in (w - wr).max(0)..w {
                set_solid(p, x, y, if x == w - wr { wall_hi } else { wall_lo }, false);
            }
            // Giant swaying kelp fronds & coral ledges along upper margins
            if frac > 0.04 && frac < 0.38 {
                let sway = ((self.motion_t * 0.14 + y as f64 * 0.45).sin() * 1.1).round() as i32;
                let kc = if y % 2 == 0 { pal.kelp_hi } else { pal.kelp_lo };
                set_solid(p, (wl + 1 + sway).min(w - 1), y, kc, false);
                set_solid(p, (w - wr - 2 - sway).max(0), y, kc, false);
                if y.rem_euclid(5) == 0 {
                    let cc = pal.corals[y.rem_euclid(4) as usize];
                    set_solid(p, wl, y, cc, true);
                    set_solid(p, w - wr - 1, y, cc, true);
                }
            }
        }

        // Stacked twilight jellyfish shelf (36..64%)
        self.draw_jelly_bells(p, pal, 0.92, h as f64 * 0.34, h as f64 * 0.64, false);
        // Stacked midnight siphonophores & anglerfish (60..82%)
        self.draw_midnight_abyss(p, pal, 0.92, h as f64 * 0.60, h as f64 * 0.82);
        // Roaring Mariana hydrothermal vents filling the trench bottom!
        self.draw_hydrothermal_vents(p, pal, 0.95, sx, sy, (h as f64 * 0.62) as i32);

        self.draw_searchlights(p, d, pal, sx, sy, surf_y);
        self.draw_rovs(p, d, pal, sx, sy, surf_y, false);
        self.draw_submarine(p, pal, sx, sy);
        self.draw_sediment(p, pal);

        // Foreground safe braille layer
        self.draw_jelly_bells(p, pal, 0.92, h as f64 * 0.34, h as f64 * 0.64, true);
        self.draw_rovs(p, d, pal, sx, sy, surf_y, true);
        self.draw_foreground_dots(p, d, pal, sx, sy, surf_y, 0.85);
    }

    fn render(&self, p: &mut Painter, d: &PixelDials) {
        if p.w == 0 || p.h == 0 {
            return;
        }
        let pal = self.palette(d);
        if d.tall {
            self.render_tall(p, d, &pal);
            return;
        }

        let z = self.depth;
        let (sx, sy, surf_y) = self.sub_pos_band(p.w, p.h, self.motion_t);

        // Smooth overlapping weights for the 5 rich ocean biomes
        let w_lagoon = 1.0 - smoothstep(0.14, 0.30, z);
        let w_wreck = smoothstep(0.14, 0.28, z) * (1.0 - smoothstep(0.38, 0.52, z));
        let w_jelly = smoothstep(0.36, 0.50, z) * (1.0 - smoothstep(0.64, 0.78, z));
        let w_abyss = smoothstep(0.58, 0.72, z) * (1.0 - smoothstep(0.84, 0.96, z));
        let w_vents = smoothstep(0.76, 0.90, z);

        self.draw_sky_and_surface(p, d, &pal, surf_y);
        self.draw_water_fill(p, d, &pal, surf_y, false);

        // Biome 0: sunlight god-rays + colorful coral reef + swaying green kelp
        self.draw_god_rays(p, d, &pal, surf_y, w_lagoon.max(w_wreck * 0.4), p.h as i32);
        self.draw_lagoon_reef(p, &pal, w_lagoon);

        // Biome 1: tilted galleon shipwreck + flashing silver reef fish + flapping manta ray
        self.draw_shipwreck_biome(p, &pal, w_wreck, sx, sy);

        // Biome 2: glowing pulsing translucent jellyfish bells
        self.draw_jelly_bells(p, &pal, w_jelly, 1.0, p.h as f64 - 1.0, false);

        // Biome 3: neon siphonophore ribbons + stalking anglerfish with glowing lure
        self.draw_midnight_abyss(p, &pal, w_abyss, 1.0, p.h as f64 - 1.0);

        // Biome 4: Mariana basalt trench + black-smoker chimneys + roaring vertical columns!
        self.draw_hydrothermal_vents(p, &pal, w_vents, sx, sy, 0);

        // Twin sweeping golden volumetric searchlights illuminating 50%+ of forward screen
        self.draw_searchlights(p, d, &pal, sx, sy, surf_y);

        // Companion ROV mini-drones (solid hulls + mini-headlights)
        self.draw_rovs(p, d, &pal, sx, sy, surf_y, false);

        // Hero sculptural yellow explorer submersible!
        self.draw_submarine(p, &pal, sx, sy);

        // Stirred opaque amber-brown seabed sediment plumes under Tint::Smoke
        self.draw_sediment(p, &pal);

        // Foreground safe braille details ONLY over plain water cells!
        self.draw_jelly_bells(p, &pal, w_jelly, 1.0, p.h as f64 - 1.0, true);
        self.draw_rovs(p, d, &pal, sx, sy, surf_y, true);
        self.draw_foreground_dots(
            p,
            d,
            &pal,
            sx,
            sy,
            surf_y,
            (w_abyss + w_jelly * 0.55 + d.night * 0.35).min(1.0),
        );
    }
}

impl Scene for Submarine {
    fn dials(&mut self) -> &mut Dials {
        &mut self.ps.dials
    }

    fn ensure(&mut self, columns: usize, rows: usize) {
        if self.ps.ensure(columns, rows) {
            self.reset_size(columns * 2, rows * 2);
        }
    }

    fn step(&mut self) {
        let d = self.ps.step();
        if self.w == 0 || self.h == 0 {
            return;
        }
        let rest = self.ps.dials.at_rest();
        let waiting = self.ps.dials.waiting && self.ps.dials.still_at_rest;
        let work = work_factor(&self.ps.dials, d.level);
        let target_depth = if waiting {
            self.depth
        } else if rest {
            0.0
        } else {
            work
        };
        let target_speed = if rest { 0.0 } else { 0.25 + work * 1.18 };

        if !self.seeded_state {
            self.seeded_state = true;
            self.depth = if rest { 0.0 } else { work };
            self.speed = target_speed;
            self.k_smoke = if d.tint == Tint::Smoke { 1.0 } else { 0.0 };
            self.k_blue = if d.tint == Tint::Blue { 1.0 } else { 0.0 };
        } else {
            if !waiting {
                self.depth = approach(self.depth, target_depth, if rest { 0.06 } else { 0.028 });
                if rest && self.depth < 0.002 {
                    self.depth = 0.0;
                }
                self.speed = approach(self.speed, target_speed, if rest { 0.08 } else { 0.055 });
                if rest && self.speed < 0.002 {
                    self.speed = 0.0;
                }
            }
            self.k_smoke = ease_tint(self.k_smoke, d.tint == Tint::Smoke);
            self.k_blue = ease_tint(self.k_blue, d.tint == Tint::Blue);
        }

        // Smooth nose-down pitch while diving, nose-up while surfacing, level when settled at rest
        if !waiting {
            let target_pitch = if (target_depth - self.depth).abs() > 0.02 {
                ((self.depth - target_depth) * 3.6).clamp(-0.28, 0.28)
            } else if !rest && self.depth < 0.15 {
                (self.motion_t * 0.09 + self.seed).cos() * 0.07
            } else {
                0.0
            };
            self.pitch = approach(self.pitch, target_pitch, 0.10);
            if rest && self.depth == 0.0 && self.pitch.abs() < 0.002 {
                self.pitch = 0.0;
            }
        }

        self.crew.update(&self.ps.dials.agents, d.boost);

        // Idle and waiting hold ocean currents, clouds, wildlife, waves, and sonar still.
        if !rest {
            self.motion_t += 1.0;
            self.cloud_x += 0.06 + self.speed * 0.08;
            self.scroll_x += self.speed;
            self.prop_t += 0.35 + self.speed * 0.72;
        } else if !waiting && self.depth > 0.05 {
            self.prop_t += 0.35 + self.speed * 0.72;
        }

        // Expanding sonar ping wave when Tint::Blue is active (paused at rest)
        let max_sonar = ((self.w * self.w + self.h * self.h * 4) as f64)
            .sqrt()
            .max(24.0);
        if self.k_blue > 0.15 {
            if !rest {
                self.sonar_r = (self.sonar_r + 1.15) % (max_sonar + 12.0);
            }
        } else {
            self.sonar_r = 0.0;
        }

        let (sx, sy, surf_y) = if d.tall {
            self.sub_pos_tall(self.w, self.h, self.motion_t)
        } else {
            self.sub_pos_band(self.w, self.h, self.motion_t)
        };
        let min_dy = (surf_y.max(0.0) + 0.4) * 2.0;

        // Spawn crisp hollow ringed braille bubbles behind stern propeller while active;
        // let existing bubbles drain in idle and freeze in waiting.
        if !rest {
            let spawn_p = 0.24 + work * 0.56;
            if self.rng.f() < spawn_p && self.bubbles.len() < 42 {
                let stern_x = sx
                    - if self.w >= 64 && self.h >= 18 {
                        9.2
                    } else if self.w < 18 {
                        4.2
                    } else {
                        6.2
                    };
                let diving = (target_depth - self.depth).abs() > 0.04;
                let bx = if diving {
                    sx + (self.rng.f() - 0.5) * 4.0
                } else {
                    stern_x - self.rng.f() * 1.4
                };
                let big_b = self.rng.f() > 0.62 && self.h >= 10;
                self.bubbles.push(Bubble {
                    x: bx,
                    y: sy * 2.0 + (self.rng.f() - 0.5) * 1.8,
                    r: if big_b {
                        1.15 + self.rng.f() * 0.65
                    } else {
                        0.35 + self.rng.f() * 0.5
                    },
                    vy: -(0.16 + self.rng.f() * (0.24 + work * 0.34)),
                    phase: self.rng.f() * TAU,
                    life: 0.7 + self.rng.f() * 0.8,
                    murky: self.k_smoke > 0.35 && self.rng.f() > 0.5,
                });
            }
        }
        if !waiting {
            for b in &mut self.bubbles {
                b.y += b.vy;
                b.x -= if rest { 0.02 } else { 0.14 + self.speed * 0.45 };
                if b.r < 1.9 && self.h >= 12 {
                    b.r += 0.012;
                }
                b.life -= if rest { 0.038 } else { 0.022 };
            }
            self.bubbles
                .retain(|b| b.life > 0.0 && b.y >= min_dy && b.x >= -3.0);
        }

        // Spawn swirling golden mineral sparks inside Mariana hydrothermal vent columns while active
        let vent_on = !rest && (d.tall || self.depth > 0.74);
        if vent_on && self.vent_sparks.len() < 46 && self.rng.f() < 0.34 + work * 0.45 {
            self.vent_sparks.push(VentSpark {
                x: self.rng.f() * self.w as f64,
                y: (self.h as f64 - 2.0) * 2.0,
                vx: (self.rng.f() - 0.5) * 0.35 - self.speed * 0.25,
                vy: -(0.35 + self.rng.f() * 0.55),
                life: 0.7 + self.rng.f() * 0.5,
            });
        }
        if !waiting {
            for sp in &mut self.vent_sparks {
                sp.x += sp.vx + (self.motion_t * 0.25 + sp.y * 0.18).sin() * 0.16;
                sp.y += sp.vy;
                sp.life -= if rest { 0.045 } else { 0.028 };
            }
            let dh = (self.h * 2) as f64;
            self.vent_sparks.retain(|sp| {
                sp.life > 0.0
                    && sp.y >= min_dy
                    && sp.y <= dh
                    && sp.x >= -2.0
                    && sp.x <= self.w as f64 + 2.0
            });
        }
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
    fn idle_settles_to_a_still_frame_and_waiting_freezes_dive_in_place() {
        for (columns, rows) in [(15, 4), (24, 8), (40, 12), (120, 5), (22, 50)] {
            for night in [false, true] {
                let size = format!("{columns}x{rows}, night={night}");
                let mut s = Submarine::new(11.0);
                s.ensure(columns, rows);
                s.dials().night = night;
                s.dials().strength = 1.0;
                s.step();
                let fresh = s.grid().words.clone();
                for _ in 0..120 {
                    s.step();
                    assert_eq!(s.grid().words, fresh, "{size}: fresh idle moved");
                }

                // A busy dive cruises down, then surfaces and settles completely still at idle.
                s.dials().strength = 10.0;
                for _ in 0..200 {
                    s.step();
                }
                assert!(s.depth > 0.7, "{size}: busy sub should dive");
                assert_ne!(s.grid().words, fresh, "{size}: busy sub should animate");

                s.dials().strength = 1.0;
                for _ in 0..140 {
                    s.step();
                }
                assert_eq!(s.depth, 0.0, "{size}: idle sub should surface");
                assert!(s.bubbles.is_empty(), "{size}: idle bubbles should drain");
                assert!(
                    s.vent_sparks.is_empty(),
                    "{size}: idle vent sparks should drain"
                );
                let settled = s.grid().words.clone();
                for _ in 0..120 {
                    s.step();
                    assert_eq!(s.grid().words, settled, "{size}: settled idle moved");
                }

                // Smoke and Blue tints also settle completely still at idle.
                for tint in [Tint::Smoke, Tint::Blue] {
                    s.dials().tint = tint;
                    for _ in 0..90 {
                        s.step();
                    }
                    let tinted = s.grid().words.clone();
                    for _ in 0..80 {
                        s.step();
                        assert_eq!(s.grid().words, tinted, "{size}: {tint:?} idle moved");
                    }
                }
                s.dials().tint = Tint::Normal;

                // Waiting freezes dive depth, particles, and clocks right where the sub is.
                s.dials().strength = 10.0;
                for _ in 0..120 {
                    s.step();
                }
                s.dials().waiting = true;
                s.dials().strength = 2.0;
                let state = (
                    s.depth,
                    s.scroll_x,
                    s.cloud_x,
                    s.prop_t,
                    s.motion_t,
                    s.bubbles.len(),
                    s.vent_sparks.len(),
                );
                for _ in 0..60 {
                    s.step();
                }
                assert_eq!(
                    (
                        s.depth,
                        s.scroll_x,
                        s.cloud_x,
                        s.prop_t,
                        s.motion_t,
                        s.bubbles.len(),
                        s.vent_sparks.len(),
                    ),
                    state,
                    "{size}: waiting moved submarine state"
                );

                // Work resumes cleanly once waiting ends.
                s.dials().waiting = false;
                s.dials().strength = 8.0;
                s.step();
                assert!(s.motion_t > state.4, "{size}: work should resume motion_t");
                assert!(s.scroll_x > state.1, "{size}: work should resume scroll_x");
            }
        }
    }
}
