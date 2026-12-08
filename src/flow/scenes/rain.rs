//! Rain: cozy timber-framed apartment window looking out over soft unfocused
//! city bokeh orbs, distant lit companion apartment windows, and real
//! coalescing braille raindrops running crooked glistening trails down the
//! glass. Sill holds a warm glazed mug with slow steam and a tiny succulent.

use std::f64::consts::TAU;

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, resting, Crew};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{clamp01, hash1, mix, noise1, smoothstep};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, apply_tints, blend_px, companion_color, custom_def, ease_tint, hero_tint, lerp,
    shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("rain", 285.0, |seed| Box::new(Rain::new(seed)));

#[derive(Clone, Debug)]
struct Drop {
    x: f64, // braille dot coords (0..dw)
    y: f64, // braille dot coords (0..dh)
    mass: f64,
    vy: f64,
    wobble: f64,
    trail: Vec<(f64, f64)>,
}

#[derive(Debug)]
struct Rain {
    ps: PixelScene,
    seed: f64,
    rng: Rng,
    crew: Crew,
    drops: Vec<Drop>,
    ext_rain_t: f64,
    car_x: f64,
    car_active: bool,
    car_cooldown: f64,
    k_smoke: f64,
    k_blue: f64,
    dw: usize,
    dh: usize,
}

struct Pal {
    sky_top: u32,
    sky_bot: u32,
    building: u32,
    bokeh_primary: u32,
    bokeh_warm: u32,
    bokeh_alt: u32,
    frame: u32,
    sill: u32,
    mug: u32,
    plant: u32,
    pot: u32,
    drop_hi: u32,
    trail: u32,
    fog: u32,
    frost: u32,
}

impl Rain {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 53.0 + 11.0),
            crew: Crew::new(4, 28.0, 36.0),
            drops: Vec::new(),
            ext_rain_t: 0.0,
            car_x: -10.0,
            car_active: false,
            car_cooldown: 50.0,
            k_smoke: 0.0,
            k_blue: 0.0,
            dw: 0,
            dh: 0,
        }
    }

    fn seed_clinging_beads(&mut self, dw: usize, dh: usize) {
        self.dw = dw;
        self.dh = dh;
        self.drops.clear();
        let target = ((dw * dh) / 64).clamp(5, 22);
        for _ in 0..target {
            self.drops.push(Drop {
                x: 2.0 + self.rng.f() * (dw.saturating_sub(4).max(1) as f64),
                y: 2.0 + self.rng.f() * (dh.saturating_sub(6).max(1) as f64),
                mass: 0.25 + self.rng.f() * 0.45,
                vy: 0.0,
                wobble: self.rng.f() * TAU,
                trail: Vec::new(),
            });
        }
    }

    fn palette(&self, d: &PixelDials) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let sky_hue = hue.map(|h| shift_hue(h, -18.0));
        let alt_hue = hue.map(|h| shift_hue(h, 48.0));
        let n = d.night;

        // Day = soft misty autumn afternoon; Night = lush lo-fi midnight city glass
        let sky_top = mix(
            wash_tint(0x4c5d70, sky_hue, 0.62, 0.08),
            wash_tint(0x0b1020, sky_hue, 0.55, 0.07),
            n,
        );
        let sky_bot = mix(
            wash_tint(0x7c8e9e, sky_hue, 0.58, 0.08),
            wash_tint(0x1b233c, sky_hue, 0.58, 0.09),
            n,
        );
        let building = mix(
            wash_tint(0x3a4654, sky_hue, 0.45, 0.05),
            wash_tint(0x090d18, sky_hue, 0.42, 0.04),
            n,
        );

        let bokeh_primary = hero_tint(mix(0xe88ca5, 0xff5ca8, n), hue, 0.21);
        let bokeh_warm = mix(0xf5c878, 0xffbe52, n);
        let bokeh_alt = hero_tint(mix(0x7cd6d9, 0x3ef0e8, n), alt_hue, 0.18);

        let frame = mix(0x2a231e, 0x100e0d, n * 0.72);
        let sill = mix(0x473a30, 0x1d1815, n * 0.72);
        let mug = hero_tint(0xd85a4a, hue, 0.17);

        let s = self.k_smoke;
        let b = self.k_blue;
        Pal {
            sky_top: apply_tints(sky_top, s, b, 0x62686e, 0.78, 0.68),
            sky_bot: apply_tints(sky_bot, s, b, 0x82888e, 0.80, 0.68),
            building: apply_tints(building, s, b, 0x454a50, 0.72, 0.65),
            bokeh_primary: apply_tints(bokeh_primary, s, b, 0x9c9ea4, 0.72, 0.82),
            bokeh_warm: apply_tints(bokeh_warm, s, b, 0xa8a49c, 0.68, 0.68),
            bokeh_alt: apply_tints(bokeh_alt, s, b, 0x90989e, 0.72, 0.80),
            frame: apply_tints(frame, s, b, 0x26282b, 0.4, 0.4),
            sill: apply_tints(sill, s, b, 0x3b3e42, 0.45, 0.45),
            mug: apply_tints(mix(mug, 0x141214, n * 0.42), s, b, 0x6d7076, 0.55, 0.5),
            plant: apply_tints(mix(0x4f9a5a, 0x214528, n * 0.65), s, b, 0x525a54, 0.6, 0.55),
            pot: mix(0x9e5e3b, 0x45291a, n * 0.65),
            drop_hi: apply_tints(mix(0xeef6fc, 0xcbe2fa, n * 0.4), s, b, 0xb8bec4, 0.45, 0.35),
            trail: apply_tints(
                mix(0xa2b8cc, 0x587296, n * 0.55),
                s,
                b,
                0x8d939a,
                0.55,
                0.45,
            ),
            fog: mix(0xbcc4cc, 0x4d586b, n * 0.72),
            frost: 0xd4f4ff,
        }
    }

    fn render(&self, p: &mut Painter, d: &PixelDials) {
        let w = p.w as f64;
        let work = work_factor(&self.ps.dials, d.level);
        let pal = self.palette(d);
        let sill_y = (p.h.saturating_sub(if p.h >= 16 { 2 } else { 1 })).max(3);
        let glass_h = sill_y as f64;

        // 1. Soft misty vertical exterior sky gradient
        for y in 0..sill_y {
            let fy = y as f64 / glass_h.max(1.0);
            let row = mix(pal.sky_top, pal.sky_bot, fy.powf(0.9));
            for x in 0..p.w {
                p.set(x as f64, y as f64, row, false);
            }
        }

        // 2. Soft blurred distant city skyline silhouettes
        let n_bld = (p.w / 6).clamp(4, 18);
        let bw = w / n_bld as f64;
        for i in 0..n_bld {
            let fi = i as f64;
            let bh = glass_h * (0.28 + hash1(fi * 31.0 + self.seed) * 0.46);
            let bx0 = (fi * bw).floor();
            let by0 = (glass_h - bh).floor().max(1.0);
            p.rect(bx0, by0, bw.ceil(), bh.ceil(), pal.building, false);
        }

        // 3. Soft circular unfocused city bokeh orbs (multiply & brighten with work & night!)
        let base_orbs = ((w * glass_h) / 55.0).clamp(6.0, 14.0) as usize;
        let extra_orbs = ((base_orbs as f64) * 0.75 * work).round() as usize;
        let total_orbs = base_orbs + extra_orbs;
        let smoke_dim = 1.0 - self.k_smoke * 0.65;
        for i in 0..total_orbs {
            let fi = i as f64;
            let ox = hash1(fi * 47.3 + self.seed * 2.1) * (w - 4.0) + 2.0;
            let oy = hash1(fi * 83.9 + self.seed * 3.7) * (glass_h - 1.8) + 1.0;
            let r = (1.6 + hash1(fi * 19.1 + self.seed) * if p.h >= 14 { 3.8 } else { 2.2 })
                * (0.88 + 0.12 * (d.t * 0.04 + fi * 1.7).sin());
            let breathe = 0.68 + 0.32 * (d.t * (0.045 + hash1(fi * 13.0) * 0.05) + fi * 2.4).sin();
            let fade_in = if i < base_orbs {
                1.0
            } else {
                smoothstep(
                    (i - base_orbs) as f64 / (extra_orbs.max(1) as f64),
                    1.0,
                    work + 0.18,
                )
            };
            let col = match i % 4 {
                0 | 1 => pal.bokeh_primary,
                2 => pal.bokeh_warm,
                _ => pal.bokeh_alt,
            };
            let alpha = (0.28 + 0.30 * d.night + 0.16 * work) * breathe * fade_in * smoke_dim;
            soft_orb(p, ox, oy, r, col, alpha, d.night > 0.25);
            // Warmest couple of distant streetlamps act as subtle exempt waiting anchor glow
            if i < 2 && oy < glass_h - 1.0 {
                let core = mix(
                    pal.sky_bot,
                    pal.bokeh_warm,
                    (0.45 + 0.45 * d.night) * smoke_dim,
                );
                p.lamp(ox.round(), oy.round(), core);
            }
        }

        // 4. Passing distant car headlight sweep across lower pane
        if self.car_active {
            let cy = (glass_h - 2.2).max(1.0);
            soft_orb(
                p,
                self.car_x,
                cy,
                4.5,
                0xffe8b0,
                (0.28 + 0.25 * d.night) * smoke_dim,
                true,
            );
            soft_orb(
                p,
                self.car_x - 3.5,
                cy + 0.4,
                3.0,
                0xff5a4a,
                (0.18 + 0.18 * d.night) * smoke_dim,
                true,
            );
        }

        // 5. Companion distant glowing apartment windows across the street (`Crew`)
        for m in &self.crew.mates {
            let frac = 0.18 + (m.slot as f64 + 0.5) / self.crew.capacity.max(1) as f64 * 0.64;
            let wx = (w * frac).round().clamp(2.0, w - 3.0);
            let wy = (glass_h * (0.58 + hash1(m.seed * 71.0) * 0.24))
                .round()
                .clamp(1.0, (sill_y.saturating_sub(2)) as f64);
            let mc = companion_color(m.slot, m.seed);
            let lit = if failed(Some(m)) {
                0x5a5e66
            } else if m.waiting {
                if beckon(m, d.t) {
                    0xffe478
                } else {
                    mix(pal.building, mc, 0.25)
                }
            } else if resting(Some(m)) {
                mix(pal.building, 0xd8a048, 0.45)
            } else {
                mix(0xffe08a, mc, 0.38)
            };
            let wc = mix(pal.building, lit, m.here * (0.75 + 0.25 * d.night));
            p.lamp(wx, wy, wc);
            if p.w >= 40 {
                blend_px(p, wx + 1.0, wy, wc, 0.85, true);
            }
        }

        // 6. Distant slanted exterior rain streaks at mid-high activity (level 4+)
        let ext_k = smoothstep(0.28, 0.95, work);
        if ext_k > 0.02 {
            let count = ((p.dw * sill_y * 2) as f64 * 0.020 * ext_k).round() as usize;
            let max_dy = (sill_y * 2).max(1) as f64;
            for i in 0..count {
                let fi = i as f64;
                let spd = 1.1 + hash1(fi * 23.0) * 0.9;
                let ry = (hash1(fi * 61.0 + self.seed) * max_dy + self.ext_rain_t * spd) % max_dy;
                let rx = (hash1(fi * 37.0 + self.seed) * p.dw as f64
                    - self.ext_rain_t * spd * 0.24)
                    .rem_euclid(p.dw as f64);
                let bg = p.get(rx, ry * 0.5);
                p.dot(rx, ry, mix(bg, pal.trail, 0.42 + ext_k * 0.28));
            }
        }

        // 7. Foggy lower condensation on Smoke tint
        if self.k_smoke > 0.04 {
            let fog_top = (glass_h * (0.55 - self.k_smoke * 0.35)).max(0.0) as usize;
            for y in fog_top..sill_y {
                let fy = clamp01((y as f64 - fog_top as f64) / (glass_h - fog_top as f64).max(1.0));
                for x in 0..p.w {
                    let n = noise1(x as f64 * 0.14 + y as f64 * 0.35, self.seed + 88.0);
                    blend_px(
                        p,
                        x as f64,
                        y as f64,
                        pal.fog,
                        self.k_smoke * fy * (0.45 + 0.35 * n),
                        false,
                    );
                }
            }
        }

        // 8. Crystalline frost ferns creeping inward from window corners on Blue tint
        if self.k_blue > 0.08 {
            let reach = self.k_blue * (w.min(glass_h * 2.0) * 0.42);
            for y in 0..sill_y {
                let dy = (y as f64).min((sill_y - 1 - y) as f64) * 1.8;
                for x in 0..p.w {
                    let dx = (x as f64).min((p.w - 1 - x) as f64);
                    let cd = (dx * dx + dy * dy).sqrt();
                    if cd < reach {
                        let fern = noise1(dx * 0.55 - dy * 0.45, self.seed + 19.0);
                        if fern + (1.0 - cd / reach) > 0.92 {
                            blend_px(
                                p,
                                x as f64,
                                y as f64,
                                pal.frost,
                                (1.0 - cd / reach) * self.k_blue * 0.72,
                                false,
                            );
                        }
                    }
                }
            }
        }

        // 9. Coalescing sliding braille raindrops & glistening wet trails on the glass pane
        let max_drop_dy = (sill_y * 2).saturating_sub(1) as f64;
        for dr in &self.drops {
            if dr.y > max_drop_dy || dr.x < 1.0 || dr.x >= (p.dw.saturating_sub(1)) as f64 {
                continue;
            }
            let n_tr = dr.trail.len();
            for (ti, &(tx, ty)) in dr.trail.iter().enumerate() {
                if ty <= max_drop_dy {
                    let tf = (ti + 1) as f64 / (n_tr + 1) as f64;
                    let bg = p.get(tx, ty * 0.5);
                    let tc = mix(bg, pal.trail, tf * (0.48 + 0.25 * d.night));
                    p.dot(tx, ty, tc);
                }
            }
            // Refracted highlight picking up a hint of whatever bokeh orb sits behind the bead!
            let behind = p.get(dr.x, dr.y * 0.5);
            let bead_c = mix(behind, pal.drop_hi, 0.62 + clamp01(dr.mass) * 0.30);
            p.dot(dr.x, dr.y, bead_c);
            if dr.mass > 0.85 && dr.y + 1.0 <= max_drop_dy {
                p.dot(dr.x, dr.y + 1.0, pal.drop_hi);
            }
        }

        // 10. Timber window frame, mullions (wide / tall), and cozy indoor sill
        p.rect(0.0, 0.0, 1.0, p.h as f64, pal.frame, true);
        p.rect((p.w - 1) as f64, 0.0, 1.0, p.h as f64, pal.frame, true);
        p.rect(0.0, 0.0, p.w as f64, 1.0, pal.frame, true);
        if d.tall && sill_y >= 16 {
            let mid_y = (sill_y as f64 * 0.45).round();
            p.rect(0.0, mid_y, p.w as f64, 1.0, pal.frame, false);
        } else if !d.tall && p.w >= 64 {
            let m1 = (w * 0.33).round();
            let m2 = (w * 0.67).round();
            p.rect(m1, 0.0, 1.0, sill_y as f64, pal.frame, false);
            p.rect(m2, 0.0, 1.0, sill_y as f64, pal.frame, false);
        }
        p.rect(
            0.0,
            sill_y as f64,
            p.w as f64,
            (p.h - sill_y) as f64,
            pal.sill,
            true,
        );

        // Warm glazed mug on sill (accent colored!) + whisper-slow rising steam
        let mug_x = (w * 0.78).round().clamp(3.0, w - 4.0);
        let mug_y = (sill_y.saturating_sub(1)) as f64;
        p.set(mug_x, mug_y, pal.mug, true);
        p.set(mug_x + 1.0, mug_y, mix(pal.mug, 0x0d0a0c, 0.28), true);
        let steam_phase = (d.t * 0.055 + self.seed) % 4.0;
        let steam_col = mix(pal.sky_bot, 0xf2f0eb, (1.0 - steam_phase / 4.0) * 0.55);
        p.dot(
            mug_x + (steam_phase * 1.4).sin() * 0.6,
            (mug_y * 2.0 - 1.0 - steam_phase).max(1.0),
            steam_col,
        );

        // Tiny potted succulent on the opposite side of the sill when space permits
        if p.w >= 28 {
            let px = (w * 0.16).round().clamp(2.0, w - 5.0);
            p.set(px, mug_y, pal.pot, true);
            p.set(px + 1.0, mug_y, pal.pot, true);
            if sill_y >= 4 {
                p.set(px, mug_y - 1.0, pal.plant, true);
                p.set(px + 1.0, mug_y - 1.0, mix(pal.plant, 0x8fe096, 0.3), true);
            }
        }
    }
}

impl Scene for Rain {
    fn dials(&mut self) -> &mut Dials {
        &mut self.ps.dials
    }

    fn ensure(&mut self, columns: usize, rows: usize) {
        let changed = self.ps.ensure(columns, rows);
        let (dw, dh) = (columns * 2, rows * 4);
        if changed || dw != self.dw || dh != self.dh {
            self.seed_clinging_beads(dw, dh);
        }
    }

    fn step(&mut self) {
        let d = self.ps.step();
        let (dw, dh) = (d.columns * 2, d.rows * 4);
        if dw != self.dw || dh != self.dh {
            self.seed_clinging_beads(dw, dh);
        }
        let work = work_factor(&self.ps.dials, d.level);
        self.crew
            .update(&self.ps.dials.agents, self.ps.dials.coverage_boost);
        self.k_smoke = ease_tint(self.k_smoke, d.tint == Tint::Smoke);
        self.k_blue = ease_tint(self.k_blue, d.tint == Tint::Blue);

        if self.ps.dials.at_rest() {
            // Keep clinging beads peaceful & still while bokeh gently breathes
            for dr in &mut self.drops {
                dr.vy = 0.0;
                if !dr.trail.is_empty() && (d.t as usize) % 6 == 0 {
                    dr.trail.remove(0);
                }
            }
            return;
        }

        self.ext_rain_t += 0.55 + work * 1.45;

        // Occasional passing car headlight glow sweeping past outside
        let w = (d.columns * 2) as f64;
        if self.car_active {
            self.car_x += 0.45 + work * 0.75;
            if self.car_x > w + 8.0 {
                self.car_active = false;
                self.car_cooldown = 45.0 + self.rng.f() * 90.0 * (1.2 - work);
            }
        } else if work > 0.18 {
            self.car_cooldown -= 0.7 + work * 1.4;
            if self.car_cooldown <= 0.0 {
                self.car_active = true;
                self.car_x = -4.0;
            }
        }

        // Tap fresh raindrops onto the glass pane
        let max_drops = ((dw * dh) / 42).clamp(9, 48);
        let spawn_rate = 0.11 + work * 0.62;
        if self.drops.len() < max_drops && self.rng.f() < spawn_rate {
            let burst = if work > 0.7 { 2 } else { 1 };
            for _ in 0..burst {
                if self.drops.len() >= max_drops {
                    break;
                }
                self.drops.push(Drop {
                    x: 2.0 + self.rng.f() * (dw.saturating_sub(4).max(1) as f64),
                    y: 2.0 + self.rng.f() * ((dh as f64 * 0.72).max(2.0)),
                    mass: 0.25 + self.rng.f() * (0.45 + work * 0.55),
                    vy: 0.0,
                    wobble: self.rng.f() * TAU,
                    trail: Vec::new(),
                });
            }
        }

        // Advance beads; heavier drops run crooked winding trails down the glass
        let sill_dy = (dh.saturating_sub(if d.rows >= 8 { 4 } else { 2 })).max(4) as f64;
        let max_trail = (3.0 + work * 7.0) as usize;
        for dr in &mut self.drops {
            dr.mass += (0.002 + work * 0.011) * (0.5 + self.rng.f());
            if dr.mass > 0.76 {
                let target_vy = (0.14 + (dr.mass - 0.76) * 0.55 + work * 0.48).min(1.55);
                dr.vy = lerp(dr.vy, target_vy, 0.25);
                if self.rng.f() < 0.18 {
                    dr.wobble += (self.rng.f() - 0.5) * 1.8;
                }
                let nx = (dr.x + dr.wobble.sin() * 0.28)
                    .clamp(2.0, (dw.saturating_sub(3)).max(2) as f64);
                let ny = dr.y + dr.vy;
                if (ny - dr.y).abs() >= 0.12 {
                    dr.trail.push((dr.x, dr.y));
                    if dr.trail.len() > max_trail {
                        dr.trail.remove(0);
                    }
                }
                dr.x = nx;
                dr.y = ny;
                dr.mass = (dr.mass - 0.004).max(0.2);
            } else {
                dr.vy *= 0.8;
                if !dr.trail.is_empty() && self.rng.f() < 0.08 {
                    dr.trail.remove(0);
                }
            }
        }

        // Coalesce close droplets so sliding drops swallow static beads and accelerate!
        let mut i = 0;
        while i < self.drops.len() {
            let mut j = i + 1;
            while j < self.drops.len() {
                let dx = self.drops[i].x - self.drops[j].x;
                let dy = self.drops[i].y - self.drops[j].y;
                if dx * dx + dy * dy < 1.65 {
                    let absorbed = self.drops.remove(j);
                    self.drops[i].mass = (self.drops[i].mass + absorbed.mass * 0.75).min(1.9);
                } else {
                    j += 1;
                }
            }
            i += 1;
        }

        self.drops.retain(|dr| dr.y <= sill_dy);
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
