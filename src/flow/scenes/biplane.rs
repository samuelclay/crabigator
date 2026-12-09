//! Biplane: bold vintage open-cockpit barnstormer soaring across a living
//! multi-biome parallax countryside. Parks beside a striped hangar and gently
//! waving windsock at rest under a golden dawn sky; climbs over patchwork
//! farms, red barns, spinning windmills, villages, stone river bridges, and
//! autumn orchards; trails billowing skywriting smoke ribbons, snaps barrel
//! rolls, and carves giant full-screen loop-the-loops at peak level!

use std::f64::consts::{PI, TAU};

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, finished, resting, Crew, Mate};
use crate::flow::night::{NIGHT_HORIZON, NIGHT_ZENITH};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, clamp01, dist, hash1, mix, noise1, smoothstep};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, blend_px, companion_color, custom_def, draw_night_sky,
    ease_tint, hero_tint, lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("biplane", 235.0, |seed| Box::new(Biplane::new(seed)));

const ZONE_LEN: f64 = 36.0;
const F_CLOUD_FAR: f64 = 0.14;
const F_CLOUD_NEAR: f64 = 0.42;
const F_MTN: f64 = 0.12;
const F_HILL: f64 = 0.30;
const F_GROUND: f64 = 0.78;

#[inline]
fn quant(k: f64, steps: f64) -> f64 {
    (clamp01(k) * steps).floor() / steps
}

/// Clear any braille dots in the terminal cell containing quadrant pixel `(x, y)`
/// so solid clouds, mountains, buildings, and sprites never have stars poke through.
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

/// Set a solid quadrant pixel and scrub underlying braille dots in its cell.
#[inline]
fn set_solid(p: &mut Painter, x: i32, y: i32, color: u32, keep: bool) {
    if x < 0 || y < 0 || x as usize >= p.w || y as usize >= p.h {
        return;
    }
    clear_dot_px(p, x, y);
    p.set(x as f64, y as f64, color, keep);
}

/// Stamp a braille dot ONLY over plain low-contrast background cells (never on
/// `keep` hero/building pixels, lamp cells, or sharp `QUAD` edges).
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

#[derive(Clone, Debug)]
struct TrailPuff {
    /// Quadrant pixel coordinates.
    x: f64,
    y: f64,
    age: f64,
    max_age: f64,
    oil: bool,
    bold: bool,
    ring_id: u32,
}

#[derive(Clone, Debug)]
struct WingWisp {
    x: f64,
    y: f64,
    age: f64,
    oil: bool,
}

#[derive(Debug)]
struct Biplane {
    ps: PixelScene,
    seed: f64,
    rng: Rng,
    crew: Crew,
    seeded_state: bool,
    flight: f64,
    speed: f64,
    ground_x: f64,
    cloud_drift: f64,
    canyon_y: f64,
    prop_phase: f64,
    maneuver_t: f64,
    loop_active: bool,
    loop_prog: f64,
    loop_cooldown: f64,
    loop_cx: f64,
    loop_cy: f64,
    roll_active: bool,
    roll_prog: f64,
    roll_cooldown: f64,
    plane_x: f64,
    plane_y: f64,
    plane_ang: f64,
    plane_roll: f64,
    trail_seq: u32,
    trail: Vec<TrailPuff>,
    wing_trails: [Vec<WingWisp>; 4],
    k_smoke: f64,
    k_blue: f64,
    w: usize,
    h: usize,
}

struct Pal {
    sky_top: u32,
    sky_mid: u32,
    sky_bot: u32,
    sun_core: u32,
    sun_halo: u32,
    cloud_hi: u32,
    cloud_lo: u32,
    mtn: u32,
    mtn_snow: u32,
    hill_hi: u32,
    hill_lo: u32,
    grass: u32,
    grass_lo: u32,
    wheat_hi: u32,
    wheat_lo: u32,
    clover: u32,
    runway: u32,
    runway_line: u32,
    hangar_a: u32,
    hangar_b: u32,
    hangar_roof: u32,
    barn: u32,
    barn_roof: u32,
    barn_trim: u32,
    silo_hi: u32,
    silo_lo: u32,
    wood: u32,
    blade: u32,
    cottage: [u32; 3],
    roof_terra: u32,
    roof_slate: u32,
    church: u32,
    river: u32,
    river_glint: u32,
    stone: u32,
    arch_dark: u32,
    pine_hi: u32,
    pine_lo: u32,
    autumn_hi: u32,
    autumn_lo: u32,
    wing_hi: u32,
    wing_mid: u32,
    wing_lo: u32,
    fuselage: u32,
    stripe: u32,
    cowl: u32,
    cockpit: u32,
    helmet: u32,
    scarf: u32,
    strut: u32,
    prop_a: u32,
    prop_b: u32,
    smoke_hi: u32,
    smoke_lo: u32,
    oil: u32,
    beam: u32,
    searchlight: u32,
    lamp_warm: u32,
    frost: u32,
}

impl Biplane {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 89.0 + 7.0),
            crew: Crew::new(4, 24.0, 32.0),
            seeded_state: false,
            flight: 0.0,
            speed: 0.0,
            ground_x: 0.0,
            cloud_drift: seed * 13.0,
            canyon_y: 0.0,
            prop_phase: 0.0,
            maneuver_t: seed * 2.1,
            loop_active: false,
            loop_prog: 0.0,
            loop_cooldown: 16.0,
            loop_cx: 20.0,
            loop_cy: 6.0,
            roll_active: false,
            roll_prog: 0.0,
            roll_cooldown: 28.0,
            plane_x: 16.0,
            plane_y: 4.0,
            plane_ang: 0.0,
            plane_roll: 0.0,
            trail_seq: 0,
            trail: Vec::new(),
            wing_trails: [Vec::new(), Vec::new(), Vec::new(), Vec::new()],
            k_smoke: 0.0,
            k_blue: 0.0,
            w: 0,
            h: 0,
        }
    }

    fn ground_row(&self, h: usize, flight: f64) -> i32 {
        let hi = h as i32;
        if hi <= 6 {
            hi - 1
        } else if hi <= 10 {
            hi - 2
        } else if hi <= 14 {
            hi - 3
        } else if hi <= 18 {
            lerp((hi - 4) as f64, (hi - 3) as f64, flight).round() as i32
        } else {
            lerp((hi - 5) as f64, (hi - 4) as f64, flight).round() as i32
        }
    }

    fn idle_plane_x(w: usize) -> f64 {
        let wf = w as f64;
        if w < 18 {
            wf * 0.56
        } else if w <= 34 {
            wf * 0.62
        } else {
            wf * 0.48
        }
    }

    fn reset_size(&mut self, w: usize, h: usize) {
        self.w = w;
        self.h = h;
        let gy = self.ground_row(h, self.flight) as f64;
        self.plane_x = Self::idle_plane_x(w);
        self.plane_y = (gy - 2.0).max(1.0);
        self.loop_active = false;
        self.loop_prog = 0.0;
        self.roll_active = false;
        self.roll_prog = 0.0;
        self.trail.clear();
        for wt in &mut self.wing_trails {
            wt.clear();
        }
    }

    fn zone_of(&self, zi: i32) -> u8 {
        if zi == 0 {
            return 0; // Airfield at spawn so idle always opens beside hangar & windsock
        }
        let pattern: [u8; 7] = [1, 2, 3, 4, 1, 3, 2];
        let base = pattern[zi.rem_euclid(pattern.len() as i32) as usize];
        if zi.rem_euclid(9) == 0 {
            0
        } else if hash1(zi as f64 * 23.7 + self.seed * 5.3) > 0.72 {
            ((base + 1) % 4) + 1
        } else {
            base
        }
    }

    fn palette(&self, d: &PixelDials) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let sky_hue = hue.map(|h| shift_hue(h, -18.0));
        let land_hue = hue.map(|h| shift_hue(h, 24.0));
        let scarf_hue = hue.map(|h| shift_hue(h, 52.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;
        let work = work_factor(&self.ps.dials, d.level);
        let mood = clamp01(self.flight * 0.8 + work * 0.2);

        // Idle golden dawn -> vivid azure cruise -> crisp high-altitude bright daylight
        let (st_day, sm_day, sb_day) = if mood < 0.5 {
            let k = mood * 2.0;
            (
                mix(0x527dc4, 0x2b7ad8, k),
                mix(0xc49488, 0x62aaec, k),
                mix(0xf7c582, 0xb8e0fb, k),
            )
        } else {
            let k = (mood - 0.5) * 2.0;
            (
                mix(0x2b7ad8, 0x1656be, k),
                mix(0x62aaec, 0x4290e6, k),
                mix(0xb8e0fb, 0x9fd4ff, k),
            )
        };
        let st_w = wash_tint(st_day, sky_hue, 0.58, 0.11);
        let sm_w = wash_tint(sm_day, sky_hue, 0.54, 0.10);
        let sb_w = wash_tint(sb_day, sky_hue, 0.48, 0.09);

        let st_n = wash_tint(NIGHT_ZENITH, sky_hue, 0.36, 0.05);
        let sm_n = wash_tint(0x050b1c, sky_hue, 0.42, 0.06);
        let sb_n = wash_tint(NIGHT_HORIZON, sky_hue, 0.44, 0.07);

        let dawn = 1.0 - smoothstep(0.0, 0.45, mood);
        let cloud_hi_day = mix(0xffffff, 0xfff0da, dawn * 0.55);
        let cloud_lo_day = mix(
            wash_tint(0xb2c4dc, sky_hue, 0.32, 0.05),
            0xcfaea0,
            dawn * 0.5,
        );
        let cloud_hi = mix(cloud_hi_day, 0x1b263d, n);
        let cloud_lo = mix(cloud_lo_day, 0x0e1526, n);

        let mtn_day = wash_tint(mix(0x6482a8, 0x867a98, dawn * 0.55), sky_hue, 0.38, 0.07);
        let mtn_snow_day = mix(0xf0f6fc, 0xffe4cc, dawn * 0.5);
        let hill_hi_day = wash_tint(mix(0x469854, 0x5c8c4c, dawn * 0.35), land_hue, 0.32, 0.08);
        let hill_lo_day = wash_tint(mix(0x30743f, 0x3f6838, dawn * 0.35), land_hue, 0.30, 0.07);

        let grass_day = wash_tint(0x4aa846, land_hue, 0.28, 0.09);
        let grass_lo_day = wash_tint(0x328034, land_hue, 0.28, 0.08);
        let wheat_hi_day = mix(0xeac248, 0xf2b444, dawn * 0.3);
        let wheat_lo_day = 0xc99c2c;
        let clover_day = wash_tint(0x349c56, land_hue, 0.24, 0.09);

        let wing_hi_base = hero_tint(0xf6604e, hue, 0.20);
        let wing_mid_base = hero_tint(0xdc3434, hue, 0.21);
        let wing_lo_base = hero_tint(0x8e1c20, hue, 0.17);
        let fuse_base = hero_tint(0xc82c2e, hue, 0.20);
        let scarf_base = hero_tint(0xffe062, scarf_hue, 0.15);

        let t_sky = |c: u32| apply_tints(c, s, b, 0x767c84, 0.72, 0.68);
        let t_land = |c: u32| apply_tints(c, s, b, 0x565c62, 0.68, 0.56);
        let t_hero = |c: u32| {
            let dimmed = mix(c, 0x1a2232, n * 0.24);
            let smoked = if s > 0.001 {
                mix(dimmed, 0x5e6268, s * 0.38)
            } else {
                dimmed
            };
            if b > 0.001 {
                apply_tints(smoked, 0.0, b, 0, 0.0, 0.52)
            } else {
                smoked
            }
        };

        Pal {
            sky_top: t_sky(mix(st_w, st_n, n)),
            sky_mid: t_sky(mix(sm_w, sm_n, n)),
            sky_bot: t_sky(mix(sb_w, sb_n, n)),
            sun_core: apply_tints(
                mix(0xfff8d6, 0xffe4a8, dawn * 0.4),
                s,
                b,
                0xd8dce0,
                0.65,
                0.4,
            ),
            sun_halo: apply_tints(
                mix(0xffd880, 0xffa858, dawn * 0.6),
                s,
                b,
                0x9aa0a8,
                0.75,
                0.5,
            ),
            cloud_hi: apply_tints(cloud_hi, s, b, 0x8e949c, 0.65, 0.32),
            cloud_lo: apply_tints(cloud_lo, s, b, 0x565c64, 0.72, 0.48),
            mtn: t_land(mix(mtn_day, 0x0f1628, n)),
            mtn_snow: apply_tints(mix(mtn_snow_day, 0x2c3a56, n), s, b, 0x9aa0a8, 0.55, 0.22),
            hill_hi: t_land(mix(hill_hi_day, 0x10221c, n)),
            hill_lo: t_land(mix(hill_lo_day, 0x0a1614, n)),
            grass: t_land(mix(grass_day, 0x11241a, n)),
            grass_lo: t_land(mix(grass_lo_day, 0x0a1812, n)),
            wheat_hi: t_land(mix(wheat_hi_day, 0x2c2814, n)),
            wheat_lo: t_land(mix(wheat_lo_day, 0x201c0e, n)),
            clover: t_land(mix(clover_day, 0x0e2218, n)),
            runway: t_land(mix(0x8a887c, 0x1e222a, n)),
            runway_line: apply_tints(mix(0xf2f0e6, 0x4c5464, n), s, b, 0x989ca0, 0.5, 0.3),
            hangar_a: t_land(mix(0xd2cab8, 0x282b34, n)),
            hangar_b: t_land(mix(0x989080, 0x1c1f28, n)),
            hangar_roof: t_land(mix(0x4a5566, 0x131824, n)),
            barn: t_land(mix(0xc8342e, 0x361418, n)),
            barn_roof: t_land(mix(0x442a26, 0x141016, n)),
            barn_trim: apply_tints(mix(0xf4f0e6, 0x444854, n), s, b, 0x9ca0a4, 0.5, 0.25),
            silo_hi: t_land(mix(0xd6dee6, 0x2e3644, n)),
            silo_lo: t_land(mix(0x828c98, 0x1c222e, n)),
            wood: t_land(mix(0x7c5230, 0x221810, n)),
            blade: apply_tints(mix(0xf4eedc, 0x525866, n), s, b, 0xa8acb0, 0.4, 0.2),
            cottage: [
                t_land(mix(0xf0e4cc, 0x2a2822, n)),
                t_land(mix(0xe8d29c, 0x28241c, n)),
                t_land(mix(0xc4d8e4, 0x1e2630, n)),
            ],
            roof_terra: t_land(mix(0xba4e32, 0x2c1614, n)),
            roof_slate: t_land(mix(0x4a5464, 0x141a24, n)),
            church: apply_tints(mix(0xf4f2ec, 0x383e4c, n), s, b, 0xa4a8ac, 0.45, 0.2),
            river: t_sky(mix(wash_tint(0x2a88cc, sky_hue, 0.42, 0.10), 0x0a1c34, n)),
            river_glint: apply_tints(mix(0xbce6ff, 0x3a5a82, n), s, b, 0x9ca6b0, 0.55, 0.2),
            stone: t_land(mix(0x9e9a90, 0x262a32, n)),
            arch_dark: t_land(mix(0x1a3852, 0x060e1c, n)),
            pine_hi: t_land(mix(0x2c7e44, 0x0c2218, n)),
            pine_lo: t_land(mix(0x1a5830, 0x071610, n)),
            autumn_hi: t_land(mix(0xeaa832, 0x342412, n)),
            autumn_lo: t_land(mix(0xc87420, 0x24180c, n)),
            wing_hi: t_hero(wing_hi_base),
            wing_mid: t_hero(wing_mid_base),
            wing_lo: t_hero(wing_lo_base),
            fuselage: t_hero(fuse_base),
            stripe: apply_tints(mix(0xf8ecd0, 0xc8c0aa, n * 0.3), s, b, 0xb8bcb8, 0.35, 0.2),
            cowl: apply_tints(mix(0xebd498, 0x968660, n * 0.35), s, b, 0x9ea2a6, 0.4, 0.25),
            cockpit: 0x161a22,
            helmet: mix(0x9a5c2e, 0x5c381e, n * 0.3),
            scarf: apply_tints(
                mix(scarf_base, 0xffe688, n * 0.15),
                s,
                b,
                0xc8c6bc,
                0.3,
                0.2,
            ),
            strut: 0x1e2430,
            prop_a: mix(0xeef4fc, 0x8ea4c2, n * 0.35),
            prop_b: mix(0x909ca8, 0x46546a, n * 0.4),
            smoke_hi: apply_tints(mix(0xffffff, 0xc8d4e8, n * 0.55), s, b, 0x92969c, 0.55, 0.2),
            smoke_lo: apply_tints(mix(0xd8e2f0, 0x6a7894, n * 0.65), s, b, 0x60646a, 0.65, 0.3),
            oil: mix(0x28282e, 0x14161c, n * 0.4),
            beam: 0xffe6a0,
            searchlight: 0xd6e4ff,
            lamp_warm: 0xffd058,
            frost: 0xe2f4ff,
        }
    }

    fn wingman_pos(&self, m: &Mate, t: f64, tall: bool) -> (f64, f64) {
        let slot = m.slot % 4;
        let side = if slot % 2 == 0 { -1.0 } else { 1.0 };
        let rank = (slot / 2) as f64 + 1.0;
        let bob = (t * 0.11 + m.seed * TAU).sin() * 0.45;
        let rock = if m.waiting && beckon(m, t) {
            side * 0.5
        } else {
            0.0
        };
        let leave_k = if m.leaving { 1.0 - m.here } else { 0.0 };
        let arrive_k = if !m.leaving { 1.0 - m.here } else { 0.0 };

        if tall {
            let bx = self.plane_x + side * (7.5 + rank * 3.8);
            let by = self.plane_y + rank * 6.5 + bob + rock;
            let enter_y = arrive_k * 16.0;
            let exit_y = if finished(Some(m)) {
                -leave_k * 24.0
            } else if failed(Some(m)) {
                leave_k * 20.0
            } else {
                0.0
            };
            let exit_x = if finished(Some(m)) {
                side * leave_k * 10.0
            } else {
                0.0
            };
            (bx + exit_x, by + enter_y + exit_y)
        } else {
            let gy = self.ground_row(self.h, self.flight) as f64;
            let bx = self.plane_x - (9.0 + rank * 6.5) - arrive_k * 14.0;
            let raw_y = if self.flight < 0.15 {
                gy - 1.5
            } else {
                self.plane_y + side * (1.8 + rank * 1.4) + bob + rock
            };
            let exit_y = if finished(Some(m)) {
                -leave_k * 14.0
            } else if failed(Some(m)) {
                leave_k * 8.0
            } else {
                0.0
            };
            let exit_x = if finished(Some(m)) {
                leave_k * 16.0
            } else {
                -leave_k * 12.0
            };
            (
                bx + exit_x,
                (raw_y + exit_y).clamp(1.0, (gy - 1.0).max(1.0)),
            )
        }
    }

    fn draw_sky_band(&self, p: &mut Painter, d: &PixelDials, pal: &Pal, gy: i32) {
        let sky_h = gy.max(1) as f64;
        let steps = if gy <= 6 { 4.0 } else { 7.0 };
        for y in 0..p.h {
            let k = quant((y as f64) / sky_h, steps);
            let col = if k < 0.55 {
                mix(pal.sky_top, pal.sky_mid, k / 0.55)
            } else {
                mix(pal.sky_mid, pal.sky_bot, (k - 0.55) / 0.45)
            };
            let row0 = y * p.w;
            p.px[row0..row0 + p.w].fill(col);
        }

        // Warm daytime sun disk + soft golden glow halo (low at dawn, higher during climb)
        let day_vis = (1.0 - d.night) * (1.0 - self.k_smoke * 0.65);
        if day_vis > 0.08 && gy >= 4 {
            let work = work_factor(&self.ps.dials, d.level);
            let mood = clamp01(self.flight * 0.8 + work * 0.2);
            let sx = p.w as f64 * lerp(0.82, 0.78, mood);
            let sy = lerp(
                (gy as f64 - 1.5).max(1.2),
                (gy as f64 * 0.24).max(1.2),
                mood,
            );
            let r_halo = (gy as f64 * 0.52).clamp(3.0, 9.5);
            soft_orb(p, sx, sy, r_halo, pal.sun_halo, 0.34 * day_vis, true);
            let r_disk = if gy >= 14 { 2.0 } else { 1.2 };
            let x0 = (sx - r_disk - 1.0).floor().max(0.0) as i32;
            let x1 = (sx + r_disk + 1.0).ceil().min(p.w as f64 - 1.0) as i32;
            let y0 = (sy - r_disk * 0.6 - 1.0).floor().max(0.0) as i32;
            let y1 = (sy + r_disk * 0.6 + 1.0).ceil().min((gy - 1).max(0) as f64) as i32;
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let dx = (x as f64 - sx) / r_disk;
                    let dy = (y as f64 - sy) / (r_disk * 0.52).max(0.55);
                    if dx * dx + dy * dy <= 1.0 {
                        blend_px(p, x as f64, y as f64, pal.sun_core, day_vis, false);
                    }
                }
            }
        }

        // Night stars + shared Flow moon + rotating ground searchlights
        if d.night > 0.08 {
            draw_night_sky(
                p,
                d.columns,
                d.rows,
                d.tall,
                gy.max(0) as usize,
                d.night,
                d.t,
                self.seed,
                true,
                self.k_smoke * 0.55,
            );
            if gy >= 5 {
                let count = (p.w / 46).clamp(1, 5);
                for i in 0..count {
                    let fi = i as f64;
                    let spacing = p.w as f64 / count as f64;
                    let base_x = (fi + 0.5) * spacing
                        - ((self.ground_x * 0.18 + fi * 13.0).rem_euclid(spacing) - spacing * 0.5)
                            * 0.35;
                    let sweep = (d.t * (0.032 + fi * 0.007) + fi * 2.1 + self.seed).sin() * 0.68;
                    let base_y = (gy - 1) as f64;
                    let beam_h = (gy as f64 * 0.92).max(3.0);
                    for row in 0..gy {
                        let dy = base_y - row as f64;
                        if dy <= 0.0 {
                            continue;
                        }
                        let frac = dy / beam_h;
                        let cx = base_x + dy * sweep * 1.9;
                        let half_w = 0.6 + frac * 3.0;
                        let x0 = (cx - half_w).floor().max(0.0) as i32;
                        let x1 = (cx + half_w).ceil().min(p.w as f64 - 1.0) as i32;
                        for x in x0..=x1 {
                            let edge = 1.0 - ((x as f64 - cx).abs() / half_w);
                            let glow = edge * (1.0 - frac * 0.65) * 0.22 * d.night;
                            if glow > 0.02 {
                                add_px(p, x as f64, row as f64, pal.searchlight, glow);
                            }
                        }
                    }
                }
            }
        }
    }

    /// Paint crisp puffy shadowed cumulus clouds (rounded overlapping ellipses, flat shaded bottom).
    #[allow(clippy::too_many_arguments)]
    fn draw_clouds(
        &self,
        p: &mut Painter,
        pal: &Pal,
        gy: i32,
        scroll: f64,
        slot_w: f64,
        base_y: f64,
        scale: f64,
        salt: f64,
    ) {
        if gy <= 3 {
            return;
        }
        let first = ((scroll - 14.0) / slot_w).floor() as i32;
        let last = ((scroll + p.w as f64 + 14.0) / slot_w).ceil() as i32;
        for si in first..=last {
            let fs = si as f64;
            let density = 0.26 - self.k_smoke * 0.16;
            if hash1(fs * 41.3 + salt + self.seed * 3.7) < density {
                continue;
            }
            let cx = fs * slot_w + hash1(fs * 17.1 + salt) * (slot_w * 0.55) - scroll;
            let cy = base_y + (hash1(fs * 53.9 + salt) - 0.5) * (scale * 2.2);
            let bot_y = cy.round() as i32;
            if bot_y < 0 || bot_y >= gy {
                continue;
            }
            let puffs: [(f64, f64, f64, f64); 4] = [
                (-3.0 * scale, 0.0, 2.5 * scale, 1.15 * scale),
                (-0.8 * scale, -0.55 * scale, 3.1 * scale, 1.55 * scale),
                (1.8 * scale, -0.25 * scale, 2.7 * scale, 1.35 * scale),
                (3.6 * scale, 0.1, 2.0 * scale, 0.95 * scale),
            ];
            let x0 = (cx - 6.0 * scale).floor().max(0.0) as i32;
            let x1 = (cx + 6.0 * scale).ceil().min(p.w as f64 - 1.0) as i32;
            let top_lim = (cy - 2.6 * scale).floor().max(0.0) as i32;
            let bot_lim = bot_y.min(gy - 1);
            for y in top_lim..=bot_lim {
                for x in x0..=x1 {
                    let mut hit = false;
                    for &(ox, oy, rx, ry) in &puffs {
                        let dx = (x as f64 - (cx + ox)) / rx.max(0.8);
                        let dy = (y as f64 - (cy + oy)) / ry.max(0.55);
                        if dx * dx + dy * dy <= 1.0 {
                            hit = true;
                            break;
                        }
                    }
                    if hit {
                        let is_shade = y == bot_lim
                            || (y == bot_lim - 1 && x as f64 > cx + 2.5 * scale && scale >= 0.9);
                        let col = if is_shade { pal.cloud_lo } else { pal.cloud_hi };
                        set_solid(p, x, y, col, false);
                    }
                }
            }
        }
    }

    fn draw_mountains_and_hills(&self, p: &mut Painter, pal: &Pal, gy: i32) {
        if gy <= 4 {
            return;
        }
        let mtn_amp = if gy >= 16 {
            6.2
        } else if gy >= 10 {
            3.6
        } else {
            1.8
        };
        let hill_amp = if gy >= 16 {
            3.6
        } else if gy >= 10 {
            2.2
        } else {
            1.1
        };
        for x in 0..p.w as i32 {
            let xm = (x as f64 + self.ground_x * F_MTN) * 0.042;
            let ridge = (noise1(xm, 19.0) * 0.65 + noise1(xm * 2.1, 47.0) * 0.35 - 0.18).max(0.0);
            let m_top = (gy as f64 - ridge * mtn_amp).round() as i32;
            let snow_cut = m_top + if gy >= 16 && ridge > 0.56 { 2 } else { 1 };
            let has_snow = gy >= 10 && ridge > 0.52;
            for y in m_top.max(0)..gy {
                let col = if has_snow && y < snow_cut {
                    pal.mtn_snow
                } else {
                    pal.mtn
                };
                set_solid(p, x, y, col, false);
            }

            let xh = (x as f64 + self.ground_x * F_HILL) * 0.055;
            let h_val = noise1(xh, 71.0) * 0.7 + noise1(xh * 1.9, 89.0) * 0.3;
            let h_top = (gy as f64 - 0.4 - h_val * hill_amp).round() as i32;
            for y in h_top.max(0)..gy {
                let col = if y >= h_top + 2 || (y == gy - 1 && gy >= 12) {
                    pal.hill_lo
                } else {
                    pal.hill_hi
                };
                set_solid(p, x, y, col, false);
            }
        }
    }

    fn draw_ground_zones(&self, p: &mut Painter, d: &PixelDials, pal: &Pal, gy: i32) {
        let h = p.h as i32;
        if gy >= h {
            return;
        }
        // Align spawn (ground_x == 0) so the parked biplane sits centered on zone 0's runway (u ≈ 22)
        let origin_shift = 22.0 - Self::idle_plane_x(p.w);
        let scroll = self.ground_x * F_GROUND + origin_shift;
        let show_lamps = d.night > 0.32;

        // First paint base ground strip + patchwork + runway + river per column
        for x in 0..p.w as i32 {
            let u = x as f64 + scroll;
            let zi = (u / ZONE_LEN).floor() as i32;
            let lx = u - zi as f64 * ZONE_LEN;
            let zone = self.zone_of(zi);
            for y in gy..h {
                let dy = y - gy;
                let col = match zone {
                    0 => {
                        // Airfield: grassy apron + clean runway strip with dashed chalk centerline
                        if (12.0..34.0).contains(&lx) && (dy == 0 || (dy == 1 && h - gy >= 3)) {
                            let dash = ((lx as i32) % 4 == 0 || (lx as i32) % 4 == 1) && dy == 0;
                            if dash && (14.0..32.0).contains(&lx) {
                                pal.runway_line
                            } else {
                                pal.runway
                            }
                        } else if (dy + (lx as i32 / 3)) % 2 == 0 {
                            pal.grass
                        } else {
                            pal.grass_lo
                        }
                    }
                    1 => {
                        // Farmstead: vivid patchwork golden wheat & emerald clover fields
                        let patch = ((lx as i32 / 9) + dy) % 2 == 0;
                        if patch {
                            if (lx as i32 + dy) % 2 == 0 {
                                pal.wheat_hi
                            } else {
                                pal.wheat_lo
                            }
                        } else {
                            pal.clover
                        }
                    }
                    3 => {
                        // River Valley: sparkling blue river crossing lx in 11..23
                        let curve = ((dy as f64) * 1.1).round();
                        if lx >= 11.0 + curve && lx <= 22.0 + curve {
                            let glint =
                                ((lx + d.t * 0.25 + dy as f64 * 3.0) as i32).rem_euclid(5) == 0;
                            if glint {
                                pal.river_glint
                            } else {
                                pal.river
                            }
                        } else if dy % 2 == 0 {
                            pal.grass
                        } else {
                            pal.grass_lo
                        }
                    }
                    _ => {
                        // Village / Orchard meadow
                        if (dy + ((lx as i32) / 5)) % 2 == 0 {
                            pal.grass
                        } else {
                            pal.grass_lo
                        }
                    }
                };
                set_solid(p, x, y, col, false);
            }
        }

        // Now stamp iconic architectural landmarks & trees per visible zone
        let z0 = ((scroll - 10.0) / ZONE_LEN).floor() as i32;
        let z1 = ((scroll + p.w as f64 + 10.0) / ZONE_LEN).ceil() as i32;
        let tall_props = gy >= 10;
        for zi in z0..=z1 {
            let zx = (zi as f64 * ZONE_LEN - scroll).round() as i32;
            match self.zone_of(zi) {
                0 => {
                    // Airfield: striped timber hangar + warm lit window + waving red/white windsock
                    let hx = zx + 2;
                    let hw = if tall_props { 8 } else { 6 };
                    let hh = if tall_props { 3 } else { 2 };
                    for dy in 0..hh {
                        for dx in 0..hw {
                            let c = if dx % 2 == 0 {
                                pal.hangar_a
                            } else {
                                pal.hangar_b
                            };
                            set_solid(p, hx + dx, gy - 1 - dy, c, true);
                        }
                    }
                    // Arched hangar roof
                    for dx in 0..hw {
                        set_solid(p, hx + dx, gy - 1 - hh, pal.hangar_roof, true);
                    }
                    if tall_props {
                        for dx in 1..(hw - 1) {
                            set_solid(p, hx + dx, gy - 2 - hh, pal.hangar_roof, true);
                        }
                    }
                    // Warm lit hangar window / doorway
                    let wx = hx + hw / 2;
                    if show_lamps {
                        p.lamp(wx as f64, (gy - 1) as f64, pal.lamp_warm);
                        if tall_props {
                            p.lamp((wx - 1) as f64, (gy - 1) as f64, pal.lamp_warm);
                        }
                        soft_orb(
                            p,
                            wx as f64,
                            (gy - 1) as f64,
                            3.0,
                            pal.lamp_warm,
                            0.25 * d.night,
                            true,
                        );
                    } else {
                        set_solid(p, wx, gy - 1, pal.cockpit, true);
                    }
                    // Windsock pole + smoothly waving red/white sock
                    let px = hx + hw + 2;
                    let pole_h = if tall_props { 4 } else { 3 };
                    for dy in 1..=pole_h {
                        set_solid(p, px, gy - dy, pal.barn_trim, true);
                    }
                    let wave = (d.t * 0.22 + zi as f64).sin();
                    let sock_y = gy - pole_h;
                    let droopy = if self.flight < 0.1 { 1 } else { 0 };
                    set_solid(p, px + 1, sock_y, pal.barn, true);
                    set_solid(
                        p,
                        px + 2,
                        sock_y + if wave > 0.25 { 0 } else { droopy },
                        pal.barn_trim,
                        true,
                    );
                    set_solid(
                        p,
                        px + 3,
                        sock_y + if wave < -0.2 { 1 } else { 0 },
                        pal.barn,
                        true,
                    );
                    // Runway amber flare pots at night
                    if show_lamps {
                        for fx in [14, 20, 26, 32] {
                            let sx = zx + fx;
                            if sx >= 0 && sx < p.w as i32 {
                                p.lamp(sx as f64, gy as f64, pal.lamp_warm);
                            }
                        }
                    }
                }
                1 => {
                    // Farmstead: crisp red pitched-roof barn with white X-door + silver-domed silo + windmill
                    let bx = zx + 6;
                    let bw = if tall_props { 7 } else { 5 };
                    let bh = if tall_props { 3 } else { 2 };
                    for dy in 0..bh {
                        for dx in 0..bw {
                            set_solid(p, bx + dx, gy - 1 - dy, pal.barn, true);
                        }
                    }
                    // White X-door trim
                    let dcx = bx + bw / 2;
                    set_solid(p, dcx, gy - 1, pal.barn_trim, true);
                    if tall_props {
                        set_solid(p, dcx - 1, gy - 2, pal.barn_trim, true);
                        set_solid(p, dcx + 1, gy - 2, pal.barn_trim, true);
                        set_solid(p, dcx - 1, gy - 1, pal.barn_trim, true);
                        set_solid(p, dcx + 1, gy - 1, pal.barn_trim, true);
                    }
                    // Pitched roof
                    for dx in 0..bw {
                        set_solid(p, bx + dx, gy - 1 - bh, pal.barn_roof, true);
                    }
                    for dx in 1..(bw - 1) {
                        set_solid(p, bx + dx, gy - 2 - bh, pal.barn_roof, true);
                    }
                    if show_lamps {
                        p.lamp(dcx as f64, (gy - bh) as f64, pal.lamp_warm);
                    }
                    // Silver-domed silo right beside barn
                    let sx = bx + bw;
                    let sh = if tall_props { 4 } else { 3 };
                    for dy in 0..sh {
                        set_solid(p, sx, gy - 1 - dy, pal.silo_hi, true);
                        set_solid(p, sx + 1, gy - 1 - dy, pal.silo_lo, true);
                    }
                    set_solid(p, sx, gy - 1 - sh, pal.silo_hi, true);
                    // Spinning wooden windmill
                    let wx = zx + 24;
                    let wh = if tall_props { 4 } else { 3 };
                    for dy in 1..=wh {
                        set_solid(p, wx, gy - dy, pal.wood, true);
                    }
                    let hub_y = gy - wh;
                    let ang = d.t * (0.09 + self.speed * 0.06) + zi as f64;
                    for b_i in 0..4 {
                        let a = ang + b_i as f64 * (PI * 0.5);
                        let bx1 = wx + (a.cos() * 2.1).round() as i32;
                        let by1 = hub_y + (a.sin() * 1.15).round() as i32;
                        set_solid(p, bx1, by1, pal.blade, true);
                    }
                    set_solid(p, wx, hub_y, pal.barn_trim, true);
                }
                2 => {
                    // Village: 3 cozy cottages with terracotta/slate roofs + white church steeple
                    let specs = [(3, 0, true), (10, 1, false), (25, 2, true)];
                    for &(ox, ci, terra) in &specs {
                        let cx = zx + ox;
                        let wall = pal.cottage[ci];
                        let roof = if terra {
                            pal.roof_terra
                        } else {
                            pal.roof_slate
                        };
                        let ch = if tall_props { 2 } else { 1 };
                        for dy in 0..ch {
                            for dx in 0..4 {
                                set_solid(p, cx + dx, gy - 1 - dy, wall, true);
                            }
                        }
                        for dx in 0..4 {
                            set_solid(p, cx + dx, gy - 1 - ch, roof, true);
                        }
                        set_solid(p, cx + 1, gy - 2 - ch, roof, true);
                        set_solid(p, cx + 2, gy - 2 - ch, roof, true);
                        if show_lamps {
                            p.lamp((cx + 1) as f64, (gy - 1) as f64, pal.lamp_warm);
                        }
                    }
                    // White church steeple
                    let chx = zx + 17;
                    let body_h = if tall_props { 3 } else { 2 };
                    for dy in 0..body_h {
                        for dx in 0..4 {
                            set_solid(p, chx + dx, gy - 1 - dy, pal.church, true);
                        }
                    }
                    set_solid(p, chx + 1, gy - 1 - body_h, pal.roof_slate, true);
                    set_solid(p, chx + 2, gy - 1 - body_h, pal.roof_slate, true);
                    set_solid(p, chx + 1, gy - 2 - body_h, pal.church, true);
                    if tall_props {
                        set_solid(p, chx + 1, gy - 3 - body_h, pal.roof_slate, true);
                    }
                    if show_lamps {
                        p.lamp((chx + 2) as f64, (gy - 1) as f64, pal.lamp_warm);
                    }
                }
                3 => {
                    // River Valley: arched stone bridge + emerald pine clusters on both banks
                    let br0 = zx + 10;
                    let br1 = zx + 23;
                    for bx in br0..=br1 {
                        let mid = (bx - (br0 + br1) / 2).abs();
                        let deck_y = if mid <= 3 { gy - 1 } else { gy };
                        set_solid(p, bx, deck_y, pal.stone, true);
                        if mid <= 2 && gy >= 6 {
                            set_solid(p, bx, gy, pal.arch_dark, false);
                        }
                    }
                    for &tx in &[3, 6, 8, 26, 29, 32] {
                        self.draw_pine(p, pal, zx + tx, gy, tall_props && tx % 2 == 0);
                    }
                }
                _ => {
                    // Orchard & Pine Forest: staggered lush emerald pines & autumn-gold trees
                    for i in 0..7 {
                        let tx = zx + 3 + i * 5;
                        if i % 2 == 0 {
                            self.draw_pine(p, pal, tx, gy, tall_props && i % 4 == 0);
                        } else {
                            self.draw_autumn_tree(p, pal, tx, gy, tall_props);
                        }
                    }
                }
            }
        }
    }

    fn draw_pine(&self, p: &mut Painter, pal: &Pal, x: i32, gy: i32, big: bool) {
        set_solid(p, x, gy - 1, pal.pine_lo, true);
        set_solid(p, x - 1, gy - 1, pal.pine_lo, true);
        set_solid(p, x + 1, gy - 1, pal.pine_hi, true);
        set_solid(p, x, gy - 2, pal.pine_hi, true);
        if big {
            set_solid(p, x - 1, gy - 2, pal.pine_lo, true);
            set_solid(p, x + 1, gy - 2, pal.pine_hi, true);
            set_solid(p, x, gy - 3, pal.pine_hi, true);
        }
    }

    fn draw_autumn_tree(&self, p: &mut Painter, pal: &Pal, x: i32, gy: i32, big: bool) {
        set_solid(p, x, gy - 1, pal.wood, true);
        set_solid(p, x - 1, gy - 2, pal.autumn_lo, true);
        set_solid(p, x, gy - 2, pal.autumn_hi, true);
        set_solid(p, x + 1, gy - 2, pal.autumn_hi, true);
        if big {
            set_solid(p, x, gy - 3, pal.autumn_hi, true);
            set_solid(p, x - 1, gy - 3, pal.autumn_lo, true);
        }
    }

    fn draw_trail(&self, p: &mut Painter, pal: &Pal, gy: i32, tall: bool) {
        let max_y = if tall { p.h as i32 } else { gy };
        for pt in &self.trail {
            let k = clamp01(1.0 - pt.age / pt.max_age);
            if k <= 0.04 {
                continue;
            }
            let base = if pt.oil {
                pal.oil
            } else if k > 0.45 {
                pal.smoke_hi
            } else {
                pal.smoke_lo
            };
            if pt.bold && k > 0.24 {
                // Billowing QUAD puff behind the plane (drawn BEFORE hero so it never hurts sprite)
                let ix = pt.x.round() as i32;
                let iy = pt.y.round() as i32;
                if iy >= 0 && iy < max_y {
                    let a = clamp01(k * 0.86);
                    blend_px(p, ix as f64, iy as f64, base, a, false);
                    clear_dot_px(p, ix, iy);
                    if k > 0.42 && pt.ring_id % 2 == 0 {
                        blend_px(p, (ix + 1) as f64, iy as f64, pal.smoke_hi, a * 0.72, false);
                    }
                    if k > 0.58 && p.h >= 12 && iy > 0 {
                        blend_px(p, ix as f64, (iy - 1) as f64, pal.smoke_lo, a * 0.42, false);
                    }
                }
            }
        }
    }

    fn draw_trail_dots(&self, p: &mut Painter, pal: &Pal, gy: i32, tall: bool) {
        let max_dy = if tall { p.dh as f64 } else { (gy * 2) as f64 };
        for pt in &self.trail {
            let k = clamp01(1.0 - pt.age / pt.max_age);
            if k <= 0.05 || (pt.bold && k > 0.34) {
                continue;
            }
            let dy = pt.y * 2.0;
            if dy < 0.0 || dy >= max_dy {
                continue;
            }
            let col = if pt.oil {
                pal.oil
            } else if k > 0.35 {
                pal.smoke_hi
            } else {
                pal.smoke_lo
            };
            safe_dot(p, pt.x, dy, col);
            if k > 0.25 {
                let jitter = if pt.ring_id % 2 == 0 { 1.0 } else { -1.0 };
                safe_dot(p, pt.x + jitter * 0.8, dy + jitter * 0.6, col);
            }
        }
        // Companion wingmen faint wisps
        for (slot, wt) in self.wing_trails.iter().enumerate() {
            let tint_col = mix(companion_color(slot, self.seed), pal.smoke_hi, 0.55);
            for wisp in wt {
                let k = clamp01(1.0 - wisp.age / 22.0);
                if k <= 0.08 {
                    continue;
                }
                let col = if wisp.oil { pal.oil } else { tint_col };
                safe_dot(p, wisp.x, wisp.y * 2.0, col);
            }
        }
    }

    fn draw_headlamp(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        cx: f64,
        cy: f64,
        ang: f64,
    ) {
        if d.night < 0.14 {
            return;
        }
        let ca = ang.cos();
        let sa = ang.sin();
        let len = (p.w as f64 * 0.34).clamp(8.0, 26.0);
        let nx = cx + ca * 5.0;
        let ny = cy - sa * 2.5;
        let steps = len.ceil() as i32;
        for s_i in 1..=steps {
            let dist_f = s_i as f64;
            let frac = dist_f / len;
            let bx = nx + ca * dist_f;
            let by = ny - sa * dist_f * 0.5;
            let half = 0.45 + frac * 2.6;
            let r_lim = half.ceil() as i32;
            for off in -r_lim..=r_lim {
                let ox = bx + sa * off as f64 * 1.4;
                let oy = by + ca * off as f64 * 0.7;
                let edge = 1.0 - (off.abs() as f64 / (half + 0.35));
                let glow = edge * (1.0 - frac * 0.72) * 0.42 * d.night;
                if glow > 0.02 {
                    add_px(p, ox, oy, pal.beam, glow);
                }
            }
        }
    }

    /// Bold fixed-proportion barnstormer biplane sprite (unmistakable at 15x4 up to 40x12!).
    fn draw_biplane_band(&self, p: &mut Painter, d: &PixelDials, pal: &Pal) {
        let cx = self.plane_x;
        let cy = self.plane_y;
        let ang = self.plane_ang;
        let frost = self.k_blue > 0.25;
        let prop_spin = self.flight > 0.04 || !self.ps.dials.at_rest();
        let prop_tick = (self.prop_phase as usize) % 3;
        let rcos = self.plane_roll.cos();
        let inv = rcos < 0.0;
        let wing_top_col = if inv { pal.wing_lo } else { pal.wing_hi };
        let wing_bot_col = if inv { pal.wing_hi } else { pal.wing_lo };
        let wing_sep = rcos.abs().clamp(0.28, 1.0);

        self.draw_headlamp(p, d, pal, cx, cy, ang);

        let big = p.w >= 64 && p.h >= 20;
        let tiny = p.w < 18;
        let full_rot = ang.abs() > 0.36;

        let plot = |p: &mut Painter, lx: f64, ly: f64, col: u32| {
            let (sx, sy) = if full_rot {
                let ca = ang.cos();
                let sa = ang.sin();
                (cx + lx * ca + ly * 1.9 * sa, cy - lx * 0.5 * sa + ly * ca)
            } else {
                let pitch = -lx * ang.sin() * 0.48;
                (cx + lx, cy + ly + pitch)
            };
            set_solid(p, sx.round() as i32, sy.round() as i32, col, true);
        };

        let plot_lamp = |p: &mut Painter, lx: f64, ly: f64, col: u32| {
            let (sx, sy) = if full_rot {
                let ca = ang.cos();
                let sa = ang.sin();
                (cx + lx * ca + ly * 1.9 * sa, cy - lx * 0.5 * sa + ly * ca)
            } else {
                let pitch = -lx * ang.sin() * 0.48;
                (cx + lx, cy + ly + pitch)
            };
            clear_dot_px(p, sx.round() as i32, sy.round() as i32);
            p.lamp(sx.round(), sy.round(), col);
        };

        if tiny {
            // Crisp 8x4 mini biplane for 6x3 badges
            let uw_y = (-2.0 * wing_sep).round();
            let lw_y = (1.0 * wing_sep).round();
            for lx in -1..=3 {
                let c = if frost && (lx == -1 || lx == 3) {
                    pal.frost
                } else {
                    wing_top_col
                };
                plot(p, lx as f64, uw_y, c);
            }
            plot(p, -4.0, -1.0, pal.wing_mid);
            plot(p, -1.0, -1.0, pal.strut);
            plot(p, 2.0, -1.0, pal.strut);
            for lx in -4..=3 {
                let c = match lx {
                    -4 => pal.stripe,
                    -1 => pal.helmet,
                    2 | 3 => pal.cowl,
                    _ => pal.fuselage,
                };
                plot(p, lx as f64, 0.0, c);
            }
            for lx in 0..=2 {
                plot(p, lx as f64, lw_y, wing_bot_col);
            }
            let pc = if prop_spin && prop_tick == 0 {
                pal.prop_a
            } else {
                pal.prop_b
            };
            plot(p, 4.0, 0.0, pc);
            if prop_spin {
                plot(p, 4.0, if prop_tick == 1 { -1.0 } else { 1.0 }, pal.prop_a);
            }
            return;
        }

        if big {
            // Grand 16x6 barnstormer for 40x12 showcase bands
            let uw_y = -2.2 * wing_sep;
            let lw_y = 1.2 * wing_sep;
            // Undercarriage struts + rubber wheels
            if !inv {
                plot(p, 0.0, 2.0, pal.strut);
                plot(p, 3.0, 2.0, pal.strut);
                plot(p, 0.0, 3.0, pal.cockpit);
                plot(p, 3.0, 3.0, pal.cockpit);
                plot(p, -7.0, 1.0, pal.strut); // tail skid
            }
            // Lower swept stub wing
            for lx in -1..=5 {
                let c = if frost && (lx == -1 || lx == 5) {
                    pal.frost
                } else {
                    wing_bot_col
                };
                plot(p, lx as f64, lw_y, c);
            }
            // Tall tapered vertical rudder fin with racing stripe
            plot(p, -8.0, -2.0, pal.wing_hi);
            plot(p, -8.0, -1.0, pal.stripe);
            plot(p, -7.0, -1.0, pal.wing_mid);
            plot(p, -8.0, 0.0, pal.wing_mid);
            // Tapered fuselage body + cream racing stripe + rounded nose cowl
            for lx in -7..=6 {
                let c = match lx {
                    -5 | -4 | 2 | 3 => pal.stripe,
                    -1 => pal.cockpit,
                    4 | 5 => pal.cowl,
                    6 => pal.prop_b,
                    _ => pal.fuselage,
                };
                plot(p, lx as f64, 0.0, c);
                if (0..=4).contains(&lx) {
                    plot(p, lx as f64, 0.7, pal.wing_lo);
                }
            }
            // Dark open cockpit + tan leather aviator helmet
            plot(p, -1.0, -1.0, pal.helmet);
            plot(p, 0.0, -0.8, pal.cockpit);
            // Upper engine cowling
            plot(p, 4.0, -1.0, pal.cowl);
            plot(p, 5.0, -1.0, pal.cowl);
            // Twin vertical wing struts
            if wing_sep > 0.45 {
                plot(p, -1.0, -1.2, pal.strut);
                plot(p, 3.0, -1.2, pal.strut);
                plot(p, 1.0, -1.2, pal.strut);
            }
            // Wide swept upper wing with leading highlight
            for lx in -2..=6 {
                let c = if frost && (lx == -2 || lx == 6) {
                    pal.frost
                } else if lx == 1 || lx == 2 {
                    pal.stripe
                } else {
                    wing_top_col
                };
                plot(p, lx as f64, uw_y, c);
            }
            // Long 5-px fluttering cream/gold aviator scarf streaming behind helmet
            let scarf_len = if self.flight > 0.08 { 5 } else { 2 };
            for si in 1..=scarf_len {
                let wave = if self.flight > 0.08 {
                    (d.t * 0.42 - si as f64 * 1.1).sin() * 0.55
                } else {
                    0.35
                };
                plot(p, -1.0 - si as f64, -1.1 + wave, pal.scarf);
            }
            // Gleaming vertical spinning propeller blur
            let pa = if prop_tick == 0 {
                pal.prop_a
            } else {
                pal.prop_b
            };
            let pb = if prop_tick == 1 {
                pal.prop_a
            } else {
                pal.prop_b
            };
            plot(p, 7.0, 0.0, pal.prop_a);
            if prop_spin {
                plot(p, 7.0, -2.0, pa);
                plot(p, 7.0, -1.0, pb);
                plot(p, 7.0, 1.0, pa);
                plot(p, 7.0, 2.0, pb);
            } else {
                plot(p, 7.0, -1.0, pal.wood);
                plot(p, 7.0, 1.0, pal.wood);
            }
            // Crisp wingtip navigation lamps at night
            if d.night > 0.25 {
                plot_lamp(p, 6.0, uw_y, 0x3cff68); // starboard green
                plot_lamp(p, -1.0, lw_y, 0xff3b3b); // port red
                if (d.t as usize) % 16 < 3 {
                    plot_lamp(p, -8.0, -2.0, 0xffffff); // tail strobe
                }
            }
            return;
        }

        // Standard iconic 14x5 barnstormer (perfect for 15x4, 24x8, 120x5!)
        let uw_y = -2.0 * wing_sep;
        let lw_y = 1.0 * wing_sep;
        // Undercarriage wheels
        if !inv {
            plot(p, 0.0, 2.0, pal.cockpit);
            plot(p, 3.0, 2.0, pal.cockpit);
        }
        // Lower stub wing
        for lx in -1..=3 {
            let c = if frost && (lx == -1 || lx == 3) {
                pal.frost
            } else {
                wing_bot_col
            };
            plot(p, lx as f64, lw_y, c);
        }
        // Interplane vertical wing struts
        if wing_sep > 0.45 {
            plot(p, -1.0, -1.0, pal.strut);
            plot(p, 3.0, -1.0, pal.strut);
        }
        // Tall vertical rudder fin
        plot(p, -7.0, -1.0, pal.wing_hi);
        plot(p, -7.0, 0.0, pal.stripe);
        // Tapered fuselage + cockpit rim + cowling + spinner
        for lx in -6..=5 {
            let c = match lx {
                -4 | -3 | 2 => pal.stripe,
                -1 => pal.cockpit,
                4 => pal.cowl,
                5 => pal.prop_b,
                _ => pal.fuselage,
            };
            plot(p, lx as f64, 0.0, c);
        }
        // Upper cowling & aviator helmet
        plot(p, 4.0, -1.0, pal.cowl);
        plot(p, 0.0, -1.0, pal.helmet);
        // Wide swept upper wing
        for lx in -2..=4 {
            let c = if frost && (lx == -2 || lx == 4) {
                pal.frost
            } else if lx == 1 {
                pal.stripe
            } else {
                wing_top_col
            };
            plot(p, lx as f64, uw_y, c);
        }
        // Long 4-px fluttering cream/gold aviator scarf
        let scarf_len = if self.flight > 0.08 { 4 } else { 2 };
        for si in 1..=scarf_len {
            let wave = if self.flight > 0.08 {
                if (d.t * 0.38 - si as f64 * 1.2).sin() > 0.35 {
                    -0.75
                } else {
                    0.0
                }
            } else {
                0.0
            };
            plot(p, -1.0 - si as f64, -1.0 + wave, pal.scarf);
        }
        // Vertical spinning propeller blur
        let pa = if prop_tick == 0 {
            pal.prop_a
        } else {
            pal.prop_b
        };
        let pb = if prop_tick == 2 {
            pal.prop_a
        } else {
            pal.prop_b
        };
        plot(p, 6.0, 0.0, pal.prop_a);
        if prop_spin {
            plot(p, 6.0, -1.0, pa);
            plot(p, 6.0, 1.0, pb);
        } else {
            plot(p, 6.0, -1.0, pal.wood);
        }
        // Night navigation lights
        if d.night > 0.25 {
            plot_lamp(p, 4.0, uw_y, 0x3cff68);
            plot_lamp(p, -1.0, lw_y, 0xff3b3b);
        }
    }

    fn draw_wingmen(&self, p: &mut Painter, d: &PixelDials, pal: &Pal, tall: bool) {
        for m in &self.crew.mates {
            if m.here <= 0.12 {
                continue;
            }
            let (wx, wy) = self.wingman_pos(m, d.t, tall);
            let ix = wx.round() as i32;
            let iy = wy.round() as i32;
            let base = companion_color(m.slot, m.seed);
            let hi = mix(base, 0xffffff, 0.25);
            let lo = mix(base, 0x0c1018, 0.35);
            if tall {
                // Crisp 7x4 top-down climbing companion wingman
                for dx in -3..=3 {
                    set_solid(p, ix + dx, iy, if dx == 0 { hi } else { base }, true);
                }
                set_solid(p, ix, iy - 1, pal.cowl, true);
                set_solid(p, ix, iy + 1, lo, true);
                set_solid(p, ix - 1, iy + 2, base, true);
                set_solid(p, ix + 1, iy + 2, base, true);
            } else {
                // Crisp 7x3 side-view companion biplane
                let tilt = if m.waiting && beckon(m, d.t) { -1 } else { 0 };
                for dx in -1..=2 {
                    set_solid(p, ix + dx, iy - 1 + tilt, hi, true);
                }
                for dx in -3..=2 {
                    set_solid(p, ix + dx, iy, if dx == 2 { pal.cowl } else { base }, true);
                }
                set_solid(p, ix - 3, iy - 1, base, true);
                set_solid(p, ix, iy + 1, lo, true);
                set_solid(p, ix + 1, iy + 1, lo, true);
                set_solid(p, ix + 3, iy, pal.prop_a, true);
            }
            if m.waiting && beckon(m, d.t) {
                p.lamp(ix as f64, (iy - 2) as f64, 0xffc636);
            } else if d.night > 0.35 {
                p.lamp(
                    (ix + if tall { 0 } else { 2 }) as f64,
                    iy as f64,
                    pal.lamp_warm,
                );
            }
        }
    }

    fn draw_snowflakes(&self, p: &mut Painter, d: &PixelDials, pal: &Pal) {
        if self.k_blue < 0.20 {
            return;
        }
        let count = ((p.dw * p.dh) / 140).clamp(6, 42);
        for i in 0..count {
            let fi = i as f64;
            let sx = (hash1(fi * 37.3 + self.seed) * p.dw as f64 - d.t * (0.45 + self.speed * 0.5)
                + (d.t * 0.08 + fi).sin() * 2.0)
                .rem_euclid(p.dw as f64);
            let sy = (hash1(fi * 61.9 + self.seed) * p.dh as f64
                + d.t * (0.28 + hash1(fi * 19.1) * 0.25))
                .rem_euclid(p.dh as f64);
            safe_dot(p, sx, sy, pal.frost);
        }
    }

    /// Tall spine mode: vertical climbing Immelmann canyon run!
    fn render_tall(&self, p: &mut Painter, d: &PixelDials, pal: &Pal) {
        let w = p.w as i32;
        let h = p.h as i32;
        // Sky gradient from deep zenith top to warm bright valley mist bottom
        for y in 0..p.h {
            let k = quant(y as f64 / p.h.max(1) as f64, 10.0);
            let col = if k < 0.55 {
                mix(pal.sky_top, pal.sky_mid, k / 0.55)
            } else {
                mix(pal.sky_mid, pal.sky_bot, (k - 0.55) / 0.45)
            };
            p.px[y * p.w..(y + 1) * p.w].fill(col);
        }

        if d.night > 0.08 {
            draw_night_sky(
                p,
                d.columns,
                d.rows,
                true,
                p.h,
                d.night,
                d.t,
                self.seed,
                true,
                self.k_smoke * 0.5,
            );
        } else {
            let sx = p.w as f64 * 0.72;
            let sy = (p.h as f64 * 0.14).max(3.0);
            soft_orb(
                p,
                sx,
                sy,
                8.0,
                pal.sun_halo,
                0.32 * (1.0 - self.k_smoke * 0.6),
                true,
            );
            soft_orb(
                p,
                sx,
                sy,
                2.6,
                pal.sun_core,
                0.85 * (1.0 - self.k_smoke * 0.6),
                false,
            );
        }

        // Tall puffy cumulus cloud banks streaming smoothly DOWNWARD
        let bank_sp = 20.0;
        let first_b = ((self.canyon_y * 0.45 - 12.0) / bank_sp).floor() as i32;
        let last_b = ((self.canyon_y * 0.45 + p.h as f64 + 12.0) / bank_sp).ceil() as i32;
        for bi in first_b..=last_b {
            let fb = bi as f64;
            let cy = p.h as f64 - (fb * bank_sp - self.canyon_y * 0.45);
            let cx = lerp(
                p.w as f64 * 0.25,
                p.w as f64 * 0.75,
                hash1(fb * 29.7 + self.seed * 5.0),
            );
            let rx = 6.5 + hash1(fb * 43.1) * 4.5;
            let ry = 2.6 + hash1(fb * 13.7) * 1.4;
            let x0 = (cx - rx - 1.0).floor().max(0.0) as i32;
            let x1 = (cx + rx + 1.0).ceil().min((w - 1) as f64) as i32;
            let y0 = (cy - ry).floor().max(0.0) as i32;
            let y1 = (cy + ry * 0.6).ceil().min((h - 1) as f64) as i32;
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let dx = (x as f64 - cx) / rx;
                    let dy = (y as f64 - cy) / ry;
                    if dx * dx + dy * dy <= 1.0 {
                        let c = if y >= y1 - 1 {
                            pal.cloud_lo
                        } else {
                            pal.cloud_hi
                        };
                        set_solid(p, x, y, c, false);
                    }
                }
            }
        }

        // Terraced canyon walls hugging left & right margins scrolling smoothly downward
        let max_ledge = ((p.w as f64) * 0.22).clamp(2.0, 9.0);
        for y in 0..h {
            let wy = (h - y) as f64 + self.canyon_y;
            let n_l = noise1(wy * 0.065, 11.0);
            let n_r = noise1(wy * 0.065, 29.0);
            let wl = (1.5 + n_l * max_ledge).round() as i32;
            let wr = (1.5 + n_r * max_ledge).round() as i32;
            let band_l = ((wy as i32) / 5) % 2 == 0;
            let band_r = ((wy as i32 + 2) / 5) % 2 == 0;
            for x in 0..wl.min(w) {
                let c = if x == wl - 1 {
                    if band_l {
                        pal.pine_hi
                    } else {
                        pal.grass
                    }
                } else if x >= wl - 3 {
                    pal.hill_hi
                } else {
                    pal.mtn
                };
                set_solid(p, x, y, c, false);
            }
            for x in (w - wr).max(0)..w {
                let edge = w - 1 - x;
                let c = if edge == wr - 1 {
                    if band_r {
                        pal.autumn_hi
                    } else {
                        pal.pine_hi
                    }
                } else if edge >= wr - 3 {
                    pal.hill_lo
                } else {
                    pal.mtn
                };
                set_solid(p, x, y, c, false);
            }
            // Tiny canyon rim cottages glowing warm at night
            if d.night > 0.3 && (wy as i32).rem_euclid(19) == 0 {
                if wl >= 3 {
                    p.lamp((wl - 2) as f64, y as f64, pal.lamp_warm);
                }
                if wr >= 3 {
                    p.lamp((w - wr + 1) as f64, y as f64, pal.lamp_warm);
                }
            }
        }

        // High canyon airstrip at bottom when idle
        if self.flight < 0.35 {
            let strip_y = (h - 6).max(2);
            let sx0 = (w / 2 - 4).max(0);
            let sx1 = (w / 2 + 4).min(w - 1);
            for y in strip_y..h {
                for x in sx0..=sx1 {
                    let c = if x == w / 2 && y % 2 == 0 {
                        pal.runway_line
                    } else {
                        pal.runway
                    };
                    set_solid(p, x, y, c, false);
                }
            }
        }

        // Bold figure-8 skywriting smoke ribbon
        self.draw_trail(p, pal, h, true);
        self.draw_wingmen(p, d, pal, true);

        // Hero biplane in bold top-down / planform climbing silhouette!
        let cx = self.plane_x.round() as i32;
        let cy = self.plane_y.round() as i32;
        if d.night > 0.14 {
            // Upward conical headlamp
            for dy in 1..=14 {
                let frac = dy as f64 / 14.0;
                let hw = 0.6 + frac * 3.8;
                let r = hw.ceil() as i32;
                for dx in -r..=r {
                    let edge = 1.0 - dx.abs() as f64 / (hw + 0.4);
                    add_px(
                        p,
                        (cx + dx) as f64,
                        (cy - 4 - dy) as f64,
                        pal.beam,
                        edge * (1.0 - frac * 0.7) * 0.42 * d.night,
                    );
                }
            }
        }
        let span = if p.w >= 32 { 6 } else { 4 };
        let rcos = self.plane_roll.cos();
        let eff_span = ((span as f64) * rcos.abs().clamp(0.42, 1.0)).round() as i32;
        let frost = self.k_blue > 0.25;
        // Wide upper biplane wing
        for dx in -eff_span..=eff_span {
            let c = if frost && dx.abs() == eff_span {
                pal.frost
            } else if dx.abs() == 2 {
                pal.stripe
            } else {
                pal.wing_hi
            };
            set_solid(p, cx + dx, cy - 1, c, true);
            set_solid(p, cx + dx, cy, pal.wing_mid, true);
        }
        // Tapered fuselage + cowling + spinner + cockpit + helmet
        set_solid(p, cx, cy - 3, pal.cowl, true);
        set_solid(p, cx - 1, cy - 2, pal.cowl, true);
        set_solid(p, cx, cy - 2, pal.cowl, true);
        set_solid(p, cx + 1, cy - 2, pal.cowl, true);
        set_solid(p, cx, cy + 1, pal.helmet, true);
        set_solid(p, cx, cy + 2, pal.fuselage, true);
        set_solid(p, cx, cy + 3, pal.stripe, true);
        set_solid(p, cx, cy + 4, pal.fuselage, true);
        // Horizontal tail stabilizer
        for dx in -2_i32..=2 {
            set_solid(p, cx + dx, cy + 4, pal.wing_lo, true);
        }
        set_solid(p, cx, cy + 5, pal.wing_hi, true);
        // Fluttering scarf streaming downward
        if self.flight > 0.08 {
            for si in 1..=4 {
                let wx = ((d.t * 0.42 - si as f64 * 1.1).sin() * 1.2).round() as i32;
                set_solid(p, cx + wx, cy + 1 + si, pal.scarf, true);
            }
        }
        // Spinning nose propeller blur
        let spin = self.flight > 0.04 || !self.ps.dials.at_rest();
        let pt = (self.prop_phase as usize) % 2;
        for dx in -2_i32..=2 {
            let c = if spin {
                if (dx.abs() as usize + pt) % 2 == 0 {
                    pal.prop_a
                } else {
                    pal.prop_b
                }
            } else if dx.abs() <= 1 {
                pal.wood
            } else {
                continue;
            };
            set_solid(p, cx + dx, cy - 4, c, true);
        }
        if d.night > 0.25 {
            p.lamp((cx - eff_span) as f64, (cy - 1) as f64, 0xff3b3b);
            p.lamp((cx + eff_span) as f64, (cy - 1) as f64, 0x3cff68);
        }

        self.draw_trail_dots(p, pal, h, true);
        self.draw_snowflakes(p, d, pal);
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
        let gy = self.ground_row(p.h, self.flight);
        self.draw_sky_band(p, d, &pal, gy);

        // Layer 1: far drifting cumulus clouds
        let far_y = (gy as f64 * 0.30).max(1.5);
        let far_scale = if p.h >= 18 {
            0.85
        } else if p.h >= 12 {
            0.65
        } else {
            0.48
        };
        self.draw_clouds(
            p,
            &pal,
            gy,
            self.ground_x * F_CLOUD_FAR + self.cloud_drift * 0.45,
            26.0,
            far_y,
            far_scale,
            13.0,
        );

        // Layer 2: distant hazy mountains + rolling green mid-hills
        self.draw_mountains_and_hills(p, &pal, gy);

        // Layer 3: near bold crisp puffy shadowed cumulus clouds behind the plane
        let near_y = (gy as f64 * 0.50).max(2.2);
        let near_scale = if p.h >= 18 {
            1.15
        } else if p.h >= 12 {
            0.85
        } else {
            0.58
        };
        self.draw_clouds(
            p,
            &pal,
            gy,
            self.ground_x * F_CLOUD_NEAR + self.cloud_drift,
            34.0,
            near_y,
            near_scale,
            79.0,
        );

        // Layer 4: procedural scrolling multi-biome countryside
        self.draw_ground_zones(p, d, &pal, gy);

        // Bold billowing skywriting QUAD smoke ribbon (drawn under the hero!)
        self.draw_trail(p, &pal, gy, false);

        // Companion V-formation wingmen
        self.draw_wingmen(p, d, &pal, false);

        // High-altitude wispy under-clouds passing slightly below the plane
        if self.flight > 0.55 && gy >= 13 {
            self.draw_clouds(
                p,
                &pal,
                gy,
                self.ground_x * 0.62 + self.cloud_drift * 1.4,
                46.0,
                gy as f64 - 2.6,
                0.72,
                149.0,
            );
        }

        // Layer 5: Hero biplane!
        self.draw_biplane_band(p, d, &pal);

        // Foreground safe braille exhaust dots & snowflakes over plain sky only
        self.draw_trail_dots(p, &pal, gy, false);
        self.draw_snowflakes(p, d, &pal);
    }
}

impl Scene for Biplane {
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
        let work = work_factor(&self.ps.dials, d.level);
        let target_flight = if rest {
            0.0
        } else {
            clamp01(0.18 + work * 0.82)
        };
        let target_speed = if rest { 0.0 } else { 0.42 + work * 1.65 };

        let just_seeded = !self.seeded_state;
        if just_seeded {
            self.seeded_state = true;
            self.flight = target_flight;
            self.speed = target_speed;
            self.k_smoke = if d.tint == Tint::Smoke { 1.0 } else { 0.0 };
            self.k_blue = if d.tint == Tint::Blue { 1.0 } else { 0.0 };
        } else {
            self.flight = approach(self.flight, target_flight, 0.045);
            self.speed = approach(self.speed, target_speed, 0.055);
            self.k_smoke = ease_tint(self.k_smoke, d.tint == Tint::Smoke);
            self.k_blue = ease_tint(self.k_blue, d.tint == Tint::Blue);
        }

        self.crew.update(&self.ps.dials.agents, d.boost);

        // Gentle calm cloud drift even when parked at idle
        self.cloud_drift += if rest {
            0.045
        } else {
            0.08 + self.speed * 0.12
        };
        self.ground_x += self.speed * self.flight;
        self.canyon_y += self.speed * self.flight * 0.72;
        if self.flight > 0.02 || !rest {
            self.prop_phase += 0.55 + self.speed * 0.9;
        }
        self.maneuver_t += 0.035 + work * 0.045;

        let wf = self.w as f64;
        let hf = self.h as f64;
        let scroll_dx = if d.tall {
            0.0
        } else {
            -self.speed * self.flight * 0.75
        };
        let scroll_dy = if d.tall {
            self.speed * self.flight * 0.65
        } else {
            0.0
        };

        if d.tall {
            let idle_y = (hf - 4.0).max(4.0);
            let cruise_y = hf * lerp(0.72, 0.42, self.flight);
            let fig8_amp_x = (wf * 0.22).min(9.0);
            let fig8_amp_y = if work > 0.65 {
                (hf * 0.11).min(8.0)
            } else {
                2.5
            };
            let tx = wf * 0.5 + (self.maneuver_t * 1.1).sin() * fig8_amp_x * self.flight;
            let ty = lerp(
                idle_y,
                cruise_y + (self.maneuver_t * 2.2).sin() * fig8_amp_y,
                self.flight,
            );
            if just_seeded {
                self.plane_x = tx;
                self.plane_y = ty;
            } else {
                self.plane_x = approach(self.plane_x, tx, 0.14);
                self.plane_y = approach(self.plane_y, ty, 0.12);
            }
            self.plane_ang = 0.0;
            if work > 0.72 && !rest && !self.roll_active {
                self.roll_cooldown -= 1.0;
                if self.roll_cooldown <= 0.0 {
                    self.roll_active = true;
                    self.roll_prog = 0.0;
                    self.roll_cooldown = 44.0 + self.rng.f() * 28.0;
                }
            }
            if self.roll_active {
                self.roll_prog += 0.085;
                self.plane_roll = self.roll_prog * TAU;
                if self.roll_prog >= 1.0 {
                    self.roll_active = false;
                    self.plane_roll = 0.0;
                }
            } else {
                self.plane_roll = approach(self.plane_roll, 0.0, 0.15);
            }
        } else {
            let gy = self.ground_row(self.h, self.flight) as f64;
            let wheel_clear = if self.w >= 64 && self.h >= 20 {
                3.0
            } else if self.w < 18 {
                1.0
            } else {
                2.0
            };
            let park_x = Self::idle_plane_x(self.w);
            let park_y = (gy - wheel_clear).max(1.0);
            let sky_h = (gy - 1.0).max(2.0);
            let cruise_x = wf * lerp(0.56, 0.48, clamp01((wf - 30.0) / 50.0));
            let cruise_y = (sky_h * lerp(0.62, 0.44, work)).clamp(1.6, (gy - 2.2).max(1.2));

            // Trigger dramatic full-screen inside loop-the-loops at level 8-10
            if work >= 0.75
                && self.flight > 0.78
                && !rest
                && !self.loop_active
                && !self.roll_active
                && self.w >= 20
            {
                self.loop_cooldown -= 1.0;
                if self.loop_cooldown <= 0.0 {
                    self.loop_active = true;
                    self.loop_prog = 0.0;
                    self.loop_cx = wf * 0.50;
                    self.loop_cy = (sky_h * 0.50).max(2.0);
                    self.loop_cooldown = 52.0 + self.rng.f() * 26.0;
                }
            }
            // Trigger agile barrel rolls at level 7.5-10
            if work >= 0.70 && self.flight > 0.72 && !rest && !self.loop_active && !self.roll_active
            {
                self.roll_cooldown -= 1.0;
                if self.roll_cooldown <= 0.0 {
                    self.roll_active = true;
                    self.roll_prog = 0.0;
                    self.roll_cooldown = 38.0 + self.rng.f() * 26.0;
                }
            }

            if rest {
                self.loop_active = false;
                self.roll_active = false;
            }
            if self.loop_active {
                self.loop_prog += 0.032 + work * 0.012;
                let theta = -PI * 0.5 + self.loop_prog * TAU;
                let ry = (sky_h * 0.36).clamp(1.5, hf * 0.34);
                let rx = (ry * 2.0).min(wf * 0.28);
                self.plane_x = self.loop_cx + theta.cos() * rx;
                self.plane_y = (self.loop_cy - theta.sin() * ry).clamp(1.0, (gy - 1.5).max(1.0));
                self.plane_ang = (theta + PI * 0.5).rem_euclid(TAU);
                if self.plane_ang > PI {
                    self.plane_ang -= TAU;
                }
                self.plane_roll = 0.0;
                if self.loop_prog >= 1.0 {
                    self.loop_active = false;
                    self.loop_prog = 0.0;
                    self.plane_ang = 0.0;
                }
            } else {
                let weave_amp = if self.flight > 0.25 {
                    (sky_h * (0.14 + work * 0.14)).min(3.8)
                } else {
                    0.0
                };
                let weave = (self.maneuver_t * 0.95).sin() * weave_amp;
                let tx = lerp(
                    park_x,
                    cruise_x + (self.maneuver_t * 0.52).cos() * (wf * 0.06).min(6.0),
                    self.flight,
                );
                let ty = lerp(
                    park_y,
                    (cruise_y + weave).clamp(1.4, (gy - 2.0).max(1.2)),
                    smoothstep(0.0, 0.85, self.flight),
                );
                let prev_y = self.plane_y;
                if just_seeded {
                    self.plane_x = tx;
                    self.plane_y = ty;
                } else {
                    self.plane_x = approach(self.plane_x, tx, 0.12);
                    self.plane_y = approach(self.plane_y, ty, 0.12);
                }
                let dy = self.plane_y - prev_y;
                // Smooth nose-up pitch when climbing, nose-down when diving
                let climb_pitch = if self.flight > 0.02 && self.flight < 0.35 && !rest {
                    0.18
                } else {
                    (-dy * 0.65).clamp(-0.32, 0.32)
                };
                self.plane_ang = approach(self.plane_ang, climb_pitch, 0.16);
                if self.roll_active {
                    self.roll_prog += 0.075;
                    self.plane_roll = self.roll_prog * TAU;
                    if self.roll_prog >= 1.0 {
                        self.roll_active = false;
                        self.plane_roll = 0.0;
                    }
                } else {
                    self.plane_roll = approach(self.plane_roll, 0.0, 0.15);
                }
            }
        }

        // Scroll & age billowing skywriting smoke trail
        for pt in &mut self.trail {
            pt.x += scroll_dx * if self.loop_active { 0.42 } else { 1.0 };
            pt.y += scroll_dy;
            pt.age += 1.0;
        }
        self.trail.retain(|pt| {
            pt.age < pt.max_age
                && pt.x >= -3.0
                && pt.x <= wf + 3.0
                && pt.y >= -3.0
                && pt.y <= hf + 3.0
        });

        if self.flight > 0.18 && !rest {
            let emit = self.loop_active || work >= 0.42 || (d.t as usize) % 2 == 0;
            if emit && self.trail.len() < 150 {
                let (tx, ty) = if d.tall {
                    (self.plane_x, self.plane_y + 5.2)
                } else {
                    let ca = self.plane_ang.cos();
                    let sa = self.plane_ang.sin();
                    let back = if self.w >= 64 && self.h >= 20 {
                        8.0
                    } else if self.w < 18 {
                        4.2
                    } else {
                        7.0
                    };
                    (self.plane_x - ca * back, self.plane_y + sa * back * 0.5)
                };
                self.trail_seq = self.trail_seq.wrapping_add(1);
                let oil = self.k_smoke > 0.25 && self.trail_seq % 3 == 0;
                let bold = self.loop_active || work >= 0.44 || (oil && self.k_smoke > 0.5);
                self.trail.push(TrailPuff {
                    x: tx,
                    y: ty,
                    age: 0.0,
                    max_age: if self.loop_active {
                        78.0
                    } else if bold {
                        44.0 + work * 22.0
                    } else {
                        26.0 + work * 14.0
                    },
                    oil,
                    bold,
                    ring_id: self.trail_seq,
                });
            }
        }

        // Update companion wingmen wisps
        for wt in &mut self.wing_trails {
            for wisp in wt.iter_mut() {
                wisp.x += scroll_dx;
                wisp.y += scroll_dy;
                wisp.age += 1.0;
            }
            wt.retain(|wisp| wisp.age < 22.0 && wisp.x >= -2.0 && wisp.y <= hf + 2.0);
        }
        if self.flight > 0.22 && !rest && (d.t as usize) % 2 == 0 {
            let spawns: Vec<(usize, f64, f64, bool)> = self
                .crew
                .mates
                .iter()
                .filter(|m| m.here > 0.2 && !resting(Some(m)))
                .map(|m| {
                    let (wx, wy) = self.wingman_pos(m, d.t, d.tall);
                    let ox = if d.tall { 0.0 } else { -3.5 };
                    let oy = if d.tall { 2.5 } else { 0.0 };
                    (m.slot % 4, wx + ox, wy + oy, failed(Some(m)))
                })
                .collect();
            for (slot, x, y, oil) in spawns {
                if self.wing_trails[slot].len() < 20 {
                    self.wing_trails[slot].push(WingWisp {
                        x,
                        y,
                        age: 0.0,
                        oil,
                    });
                }
            }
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
