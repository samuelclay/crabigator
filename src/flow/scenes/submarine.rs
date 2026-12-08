//! Submarine: an inverted SkyWorld diving from calm bobbing sunlit surface
//! waves (level 1) through turquoise coral, twilight jellyfish with twin
//! conical headlights, midnight bioluminescence, and Mariana hydrothermal
//! vents roaring on the ocean floor (level 10).

use std::f64::consts::TAU;

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, resting, Crew};
use crate::flow::night::{NIGHT_HORIZON, NIGHT_ZENITH};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, clamp01, hash1, mix, noise1, smoothstep};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, blend_px, companion_color, custom_def, dot_line, dot_ring,
    draw_night_sky, ease_tint, hero_tint, lerp, shift_hue, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("submarine", 220.0, |seed| Box::new(Submarine::new(seed)));

#[derive(Clone, Debug)]
struct Bubble {
    x: f64,
    y: f64,
    vy: f64,
    life: f64,
}

#[derive(Debug)]
struct Submarine {
    ps: PixelScene,
    seed: f64,
    rng: Rng,
    crew: Crew,
    /// Normalized dive depth: 0.0 = surface, 1.0 = Mariana trench floor.
    depth: f64,
    scroll_x: f64,
    bob_t: f64,
    sonar_r: f64,
    k_smoke: f64,
    k_blue: f64,
    bubbles: Vec<Bubble>,
}

struct Pal {
    sky_top: u32,
    sky_bot: u32,
    water_top: u32,
    water_bot: u32,
    foam: u32,
    hull: u32,
    hull_hi: u32,
    hull_dark: u32,
    viewport: u32,
    beacon: u32,
    beam: u32,
    coral: u32,
    jelly: u32,
    bio: u32,
    rock: u32,
    vent_hot: u32,
    vent_smoke: u32,
    snow: u32,
}

impl Submarine {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 31.0 + 17.0),
            crew: Crew::new(4, 32.0, 36.0),
            depth: 0.0,
            scroll_x: seed * 19.0,
            bob_t: seed * 1.1,
            sonar_r: 0.0,
            k_smoke: 0.0,
            k_blue: 0.0,
            bubbles: Vec::new(),
        }
    }

    fn palette(&self, d: &PixelDials) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let water_hue = hue.map(|h| shift_hue(h, 20.0));
        let bio_hue = hue.map(|h| shift_hue(h, -44.0));
        let n = d.night;
        let z = self.depth;

        let sky_top = mix(wash_tint(0x5fa9e6, water_hue, 0.65, 0.10), NIGHT_ZENITH, n);
        let sky_bot = mix(wash_tint(0xbce3f8, water_hue, 0.58, 0.09), NIGHT_HORIZON, n);

        // Four depth biomes: sunlight -> twilight -> midnight -> hadal trench
        let (wt_day, wb_day) = if z < 0.35 {
            let k = z / 0.35;
            (mix(0x28b5c9, 0x126696, k), mix(0x127a9c, 0x09345c, k))
        } else if z < 0.70 {
            let k = (z - 0.35) / 0.35;
            (mix(0x126696, 0x061b36, k), mix(0x09345c, 0x030c1c, k))
        } else {
            let k = (z - 0.70) / 0.30;
            (mix(0x061b36, 0x030914, k), mix(0x030c1c, 0x02040a, k))
        };
        let night_fade = (1.0 - z * 0.7) * n;
        let wt = mix(wt_day, mix(wt_day, 0x040b18, 0.76), night_fade);
        let wb = mix(wb_day, mix(wb_day, 0x02050c, 0.80), night_fade);

        let water_top = wash_tint(wt, water_hue, 0.66, 0.09);
        let water_bot = wash_tint(wb, water_hue, 0.60, 0.07);

        let hull_base = hero_tint(0xf0bc2e, hue, 0.19);
        let hull_dim = 0.25 * z + 0.22 * n * (1.0 - z);
        let hull = mix(hull_base, 0x101824, hull_dim);
        let hull_hi = mix(hull_base, 0xfff8dc, 0.38 * (1.0 - z * 0.45));
        let hull_dark = mix(hull, 0x070b12, 0.46);

        let s = self.k_smoke;
        let b = self.k_blue;
        Pal {
            sky_top: apply_tints(sky_top, s, b, 0x5c646c, 0.78, 0.6),
            sky_bot: apply_tints(sky_bot, s, b, 0x7b838b, 0.8, 0.6),
            water_top: apply_tints(water_top, s, b, 0x3a4038, 0.75, 0.8),
            water_bot: apply_tints(water_bot, s, b, 0x202420, 0.75, 0.82),
            foam: apply_tints(mix(0xe8f8ff, 0x8fb0cc, n * 0.55), s, b, 0x9aa29c, 0.6, 0.4),
            hull: apply_tints(hull, s, b, 0x6c6e68, 0.5, 0.45),
            hull_hi: apply_tints(hull_hi, s, b, 0x949690, 0.5, 0.45),
            hull_dark: apply_tints(hull_dark, s, b, 0x3b3e3a, 0.5, 0.45),
            viewport: if b > 0.1 {
                mix(0xffe994, 0x7be4ff, b * 0.75)
            } else {
                0xffe994
            },
            beacon: 0xff9f2e,
            beam: if b > 0.1 {
                mix(0xfff4bd, 0x7adfff, b * 0.8)
            } else {
                0xfff4bd
            },
            coral: apply_tints(
                wash_tint(0xd6626a, bio_hue, 0.55, 0.12),
                s,
                b,
                0x4b4e4c,
                0.7,
                0.65,
            ),
            jelly: apply_tints(
                hero_tint(0xeb78ff, bio_hue, 0.18),
                s,
                b,
                0x747b82,
                0.65,
                0.7,
            ),
            bio: apply_tints(
                hero_tint(0x36f5e6, bio_hue, 0.20),
                s,
                b,
                0x627072,
                0.6,
                0.55,
            ),
            rock: apply_tints(0x1b2029, s, b, 0x2a2c2b, 0.4, 0.4),
            vent_hot: if b > 0.2 {
                mix(0xff7824, 0x45c8ff, b * 0.85)
            } else {
                0xff7824
            },
            vent_smoke: apply_tints(0x3a3d45, s, b, 0x4a4c49, 0.4, 0.5),
            snow: apply_tints(mix(0xb6e8f2, 0x739cb5, z), s, b, 0x7e837a, 0.6, 0.5),
        }
    }

    fn render(&self, p: &mut Painter, d: &PixelDials) {
        let w = p.w as f64;
        let h = p.h as f64;
        let work = work_factor(&self.ps.dials, d.level);
        let z = self.depth;
        let pal = self.palette(d);

        // Surface line scrolls cleanly up off-screen as the sub dives
        let surface_y = if d.tall {
            lerp(h * 0.24, -h * 0.55, smoothstep(0.0, 0.34, z))
        } else {
            lerp(h * 0.42, -h * 0.50, smoothstep(0.0, 0.32, z))
        };

        // 1. Sky (when near surface) + deep water gradient
        for y in 0..p.h {
            let yf = y as f64;
            for x in 0..p.w {
                let xf = x as f64;
                let wave = if surface_y > -2.0 {
                    surface_y + (xf * 0.20 - self.bob_t * 1.1).sin() * (0.28 + work * 0.45)
                } else {
                    -10.0
                };
                if yf < wave {
                    let sf = clamp01(yf / surface_y.max(1.0));
                    p.set(xf, yf, mix(pal.sky_top, pal.sky_bot, sf), false);
                } else {
                    let wf = clamp01((yf - wave.max(0.0)) / (h - wave.max(0.0)).max(1.0));
                    let mut c = mix(pal.water_top, pal.water_bot, wf.powf(0.85));
                    // Sunlit caustic shafts near the surface during day
                    let sun_vis = (1.0 - d.night)
                        * (1.0 - smoothstep(0.05, 0.42, z))
                        * (1.0 - self.k_smoke * 0.7);
                    if sun_vis > 0.04 {
                        let ray = ((xf * 0.18 - yf * 0.24 + self.bob_t * 0.35 + self.seed).sin())
                            .max(0.0)
                            .powi(3);
                        c = mix(c, 0xcff8ff, ray * sun_vis * (1.0 - wf * 0.75) * 0.28);
                    }
                    // Crisp waterline crest glint
                    if wave >= 0.0 && (yf - wave).abs() < 0.85 {
                        let glint = 0.5 + 0.5 * (xf * 0.38 + self.bob_t * 0.9).sin();
                        c = mix(c, pal.foam, 0.28 + glint * 0.35);
                    }
                    p.set(xf, yf, c, false);
                }
            }
        }

        if surface_y > 1.5 {
            draw_night_sky(
                p,
                d.columns,
                d.rows,
                d.tall,
                (surface_y.floor() as usize).min(p.h),
                d.night,
                d.t,
                self.seed + 3.0,
                surface_y >= 3.5,
                self.k_smoke * 0.8,
            );
        }

        // 2. Sunlight biome: scrolling coral silhouettes & tiny fish school (z < 0.42)
        let coral_vis = smoothstep(0.02, 0.14, z) * (1.0 - smoothstep(0.28, 0.46, z));
        if coral_vis > 0.04 {
            for x in 0..p.w {
                let wx = x as f64 + self.scroll_x * 0.45;
                let n = noise1(wx * 0.18, self.seed + 21.0);
                if n > 0.55 {
                    let ch = (n - 0.55) * (h * 0.55).min(6.0) * coral_vis;
                    for dy in 0..(ch.ceil() as usize) {
                        blend_px(
                            p,
                            x as f64,
                            h - 1.0 - dy as f64,
                            pal.coral,
                            0.62 * coral_vis,
                            false,
                        );
                    }
                }
            }
        }
        if z < 0.44 && work > 0.05 {
            let f_vis = (1.0 - smoothstep(0.26, 0.44, z)) * smoothstep(0.02, 0.18, work);
            let f_col = mix(pal.water_top, 0xe2f7ff, 0.72 * f_vis);
            for i in 0..5 {
                let fi = i as f64;
                let fx = (p.dw as f64 - ((self.scroll_x * 1.6 + fi * 13.0) % (p.dw as f64 + 12.0)))
                    + 4.0;
                let fy = (surface_y.max(0.0) * 2.0
                    + 3.0
                    + hash1(fi * 17.0 + self.seed) * (p.dh as f64 * 0.55))
                    .min(p.dh as f64 - 2.0);
                p.dot(fx, fy, f_col);
                p.dot(fx + 1.0, fy, f_col);
            }
        }

        // 3. Twilight biome: translucent pulsing jellyfish (0.25..0.78)
        let jelly_vis = smoothstep(0.22, 0.36, z) * (1.0 - smoothstep(0.65, 0.82, z));
        if jelly_vis > 0.04 {
            let n_j = if w >= 55.0 { 4 } else { 2 };
            for i in 0..n_j {
                let fi = i as f64;
                let jx = (w
                    - ((self.scroll_x * 0.55 + fi * (w * 0.42) + self.seed * 7.0) % (w + 10.0)))
                    + 5.0;
                let pulse = (d.t * 0.14 + fi * 2.3).sin();
                let jy = h * (0.24 + hash1(fi * 31.0 + self.seed) * 0.48) - pulse * 0.8;
                let bell_a = jelly_vis * (0.62 + 0.25 * d.night);
                blend_px(p, jx, jy, pal.jelly, bell_a, false);
                blend_px(
                    p,
                    jx - 1.0,
                    jy + (if pulse > 0.0 { 0.0 } else { 1.0 }),
                    pal.jelly,
                    bell_a * 0.75,
                    false,
                );
                blend_px(
                    p,
                    jx + 1.0,
                    jy + (if pulse > 0.0 { 0.0 } else { 1.0 }),
                    pal.jelly,
                    bell_a * 0.75,
                    false,
                );
                // Trailing braille tentacles
                for t_i in 1..=3 {
                    let sway = (d.t * 0.18 + fi + t_i as f64).sin() * 0.7;
                    p.dot(
                        jx + sway,
                        jy * 2.0 + 1.0 + t_i as f64,
                        mix(pal.water_bot, pal.jelly, bell_a * 0.8),
                    );
                }
            }
        }

        // 4. Midnight & hadal biome: bioluminescent plankton + angler lure dots (z > 0.48)
        let bio_vis = smoothstep(0.45, 0.68, z) * (0.75 + 0.35 * d.night);
        if bio_vis > 0.04 {
            let sparks = ((w * h) * 0.025 * bio_vis).clamp(4.0, 38.0) as usize;
            for i in 0..sparks {
                let fi = i as f64;
                let bx = (hash1(fi * 41.3 + self.seed) * p.dw as f64
                    - self.scroll_x * (0.25 + (i % 3) as f64 * 0.12))
                    .rem_euclid(p.dw as f64);
                let by = (hash1(fi * 83.7 + self.seed) * p.dh as f64
                    + (d.t * 0.06 + fi).sin() * 1.4)
                    .rem_euclid(p.dh as f64);
                let tw = 0.35 + 0.65 * (d.t * 0.12 + fi * 2.7).sin();
                if tw > 0.45 {
                    let c = if i % 5 == 0 { pal.jelly } else { pal.bio };
                    p.dot(bx, by, mix(pal.water_bot, c, clamp01(bio_vis * tw)));
                }
            }
        }

        // 5. Hadal trench seafloor + Mariana hydrothermal black-smoker vents (z > 0.74)
        let floor_vis = smoothstep(0.72, 0.96, z);
        if floor_vis > 0.02 {
            let floor_base = lerp(h + 2.0, h * (if d.tall { 0.84 } else { 0.78 }), floor_vis);
            for x in 0..p.w {
                let wx = x as f64 + self.scroll_x * 0.75;
                let crag = noise1(wx * 0.22, self.seed + 91.0) * (if d.tall { 5.0 } else { 2.4 });
                let fy = (floor_base - crag).floor().max(0.0) as usize;
                for y in fy..p.h {
                    p.set(x as f64, y as f64, pal.rock, false);
                }
            }
            // 2–3 glowing hydrothermal chimney vents with roaring mineral plumes
            let n_v = if w >= 55.0 { 3 } else { 2 };
            for i in 0..n_v {
                let fi = i as f64;
                let vx = (w - ((self.scroll_x * 0.75 + fi * (w * 0.44) + 12.0) % (w + 8.0))) + 4.0;
                if vx < 1.0 || vx > w - 2.0 {
                    continue;
                }
                let vh = (if d.tall { 6.0 } else { 2.5 }) * floor_vis;
                let vtop = (floor_base - vh).max(1.0);
                p.rect(vx - 1.0, vtop, 2.0, (h - vtop).max(1.0), pal.rock, true);
                let pulse = 0.65 + 0.35 * (d.t * 0.35 + fi * 3.1).sin();
                p.lamp(vx, vtop, mix(pal.vent_hot, 0xfff0a6, pulse * 0.55));
                // Rising superheated mineral plume
                let plume_h = (if d.tall { 18.0 } else { 7.0 }) * floor_vis;
                for k in 1..=(plume_h.ceil() as usize) {
                    let kf = k as f64;
                    let prog = kf / plume_h.max(1.0);
                    let sway = (d.t * 0.22 - kf * 0.55 + fi * 2.0).sin() * (0.4 + prog * 1.8);
                    let pc = if prog < 0.32 {
                        mix(pal.vent_hot, pal.vent_smoke, prog / 0.32)
                    } else {
                        pal.vent_smoke
                    };
                    add_px(p, vx + sway, vtop - kf, pc, (1.0 - prog) * 0.55 * floor_vis);
                    if prog < 0.75 {
                        p.dot(
                            vx + sway + (hash1(kf * 13.0 + d.t.floor()) - 0.5) * 2.2,
                            (vtop - kf) * 2.0,
                            mix(pal.vent_hot, 0xffe49e, 1.0 - prog),
                        );
                    }
                }
            }
        }

        // 6. Submarine position
        let sub_x = if d.tall {
            (w * 0.44).clamp(5.0, w - 7.0)
        } else {
            (w * 0.32).clamp(5.0, w * 0.42)
        };
        let bob = (self.bob_t * 0.85).sin() * (0.28 + (1.0 - z) * 0.16);
        let sub_y = if z < 0.15 {
            let s_surf = surface_y + (sub_x * 0.20 - self.bob_t * 1.1).sin() * 0.25 + 0.85;
            lerp(s_surf, h * 0.48, z / 0.15)
        } else {
            let cruise = if d.tall {
                lerp(h * 0.32, h * 0.62, z)
            } else {
                h * 0.48
            };
            cruise + bob
        };
        let compact = h < 12.0 || w < 38.0;
        let hull_rx = if compact {
            3.5
        } else {
            (w * 0.10).clamp(4.5, 8.5)
        };
        let hull_ry = if compact {
            1.1
        } else {
            (h * 0.10).clamp(1.5, 2.8)
        };

        // 7. Twin conical forward headlight beams (fade in with depth or at night!)
        let beam_k = clamp01(smoothstep(0.16, 0.46, z) + d.night * (0.35 + work * 0.45))
            * (1.0 - self.k_smoke * 0.62)
            * if self.ps.dials.at_rest() && d.night < 0.3 {
                0.0
            } else {
                1.0
            };
        if beam_k > 0.03 {
            let nose_x = sub_x + hull_rx;
            let reach = (w - nose_x - 1.0).clamp(4.0, w * 0.56) * (0.45 + 0.55 * beam_k);
            let x0 = nose_x.floor().max(0.0) as usize;
            let x1 = ((nose_x + reach).ceil() as usize).min(p.w);
            for xi in x0..x1 {
                let dist = (xi as f64 - nose_x).max(0.0);
                let tf = dist / reach.max(1.0);
                let half = 0.55 + tf * (2.0 + hull_ry * 1.7);
                let along = (1.0 - tf).powf(1.45);
                let y0 = (sub_y - half).floor().max(0.0) as usize;
                let y1 = ((sub_y + half).ceil() as usize).min(p.h);
                for yi in y0..y1 {
                    let dy = (yi as f64 - sub_y).abs() / half.max(0.4);
                    if dy < 1.0 {
                        let core = (1.0 - dy * dy).powf(1.3);
                        add_px(
                            p,
                            xi as f64,
                            yi as f64,
                            pal.beam,
                            beam_k * along * core * 0.42,
                        );
                    }
                }
            }
        }

        // 8. Pressure-alarm sonar rings on Blue context tint
        if self.k_blue > 0.12 {
            let scx = sub_x;
            let scy = sub_y * 2.0;
            for ring_i in 0..2 {
                let r = (self.sonar_r + ring_i as f64 * 12.0) % 24.0;
                let a = (1.0 - r / 24.0) * self.k_blue;
                if a > 0.1 {
                    dot_ring(p, scx, scy, r, mix(pal.water_top, 0x7ae8ff, a));
                }
            }
        }

        // 9. Drifting marine snow specks (braille)
        if z > 0.12 {
            let snow_n = ((w * h) * 0.02 * smoothstep(0.12, 0.5, z)).clamp(3.0, 28.0) as usize;
            for i in 0..snow_n {
                let fi = i as f64;
                let sx = (hash1(fi * 23.0 + self.seed) * p.dw as f64 - self.scroll_x * 0.8)
                    .rem_euclid(p.dw as f64);
                let sy = (hash1(fi * 59.0 + self.seed) * p.dh as f64 + d.t * 0.12)
                    .rem_euclid(p.dh as f64);
                p.dot(sx, sy, mix(pal.water_bot, pal.snow, 0.55));
            }
        }

        // 10. Ballast & propeller bubbles
        for b in &self.bubbles {
            if b.y >= surface_y.max(0.0) * 2.0 {
                p.dot(
                    b.x,
                    b.y,
                    mix(pal.water_top, pal.foam, clamp01(b.life * 1.4)),
                );
            }
        }

        // 11. Draw companion mini-ROV drones (`Crew`)
        for m in &self.crew.mates {
            let ox = (m.slot as f64 * 5.2) + hull_rx + 4.0;
            let oy = if m.slot % 2 == 0 {
                -hull_ry - 2.0
            } else {
                hull_ry + 2.0
            };
            let roam_x = if resting(Some(m)) || self.ps.dials.at_rest() {
                0.0
            } else {
                (d.t * 0.08 + m.seed * TAU).cos() * 2.4 * m.busy
            };
            let roam_y = (d.t * 0.09 + m.seed * 5.0).sin() * (0.4 + m.busy * 0.8);
            let rx = lerp(sub_x, (sub_x + ox + roam_x).min(w - 3.0), m.here);
            let ry = lerp(
                sub_y,
                (sub_y + oy + roam_y).clamp(surface_y.max(1.0) + 1.0, h - 2.0),
                m.here,
            );
            // Thin braille tether when close
            if m.here > 0.25 && (rx - sub_x).abs() < 18.0 {
                dot_line(
                    p,
                    sub_x + hull_rx * 0.4,
                    sub_y * 2.0,
                    rx,
                    ry * 2.0,
                    mix(pal.water_bot, 0x6f8fa8, 0.45),
                );
            }
            let rc = companion_color(m.slot, m.seed);
            p.set(rx, ry, rc, true);
            p.set(rx - 1.0, ry, mix(rc, 0x0b1018, 0.35), true);
            if m.waiting && beckon(m, d.t) {
                p.lamp(rx + 1.0, ry, 0xffd24d);
                dot_ring(p, rx, ry * 2.0, 2.5, 0xffd24d);
            } else if !resting(Some(m)) {
                p.lamp(rx + 1.0, ry, 0xfff2bf);
                add_px(p, rx + 2.0, ry, pal.beam, 0.28 * beam_k.max(0.3));
                add_px(p, rx + 3.0, ry, pal.beam, 0.14 * beam_k.max(0.3));
            }
            if failed(Some(m)) {
                p.dot(rx, ry * 2.0 - 2.0 - (1.0 - m.here) * 5.0, pal.foam);
            }
        }

        // 12. Draw Hero Submarine (conning tower + capsule hull + glowing viewport + propeller)
        let sail_w = (hull_rx * 0.52).clamp(1.8, 3.6);
        let sail_h = (hull_ry * 0.95).clamp(1.0, 2.0);
        let sail_x = (sub_x - sail_w * 0.35).round();
        let sail_y = (sub_y - hull_ry - sail_h + 0.4).round();
        p.rect(
            sail_x,
            sail_y,
            sail_w.round().max(2.0),
            sail_h.ceil(),
            pal.hull,
            true,
        );
        // Tiny periscope / mast + amber beacon
        let mast_y = (sail_y - 1.0).max(0.0);
        let beacon_on = 0.55 + 0.45 * (d.t * 0.1 + self.seed).sin();
        p.lamp(
            sail_x + (sail_w * 0.5).floor(),
            mast_y,
            mix(0x9a5a14, pal.beacon, 0.45 + 0.55 * beacon_on),
        );

        // Rounded submarine capsule hull
        let x0 = (sub_x - hull_rx - 0.5).floor().max(0.0) as usize;
        let x1 = ((sub_x + hull_rx + 0.5).ceil() as usize).min(p.w);
        let y0 = (sub_y - hull_ry - 0.5).floor().max(0.0) as usize;
        let y1 = ((sub_y + hull_ry + 0.5).ceil() as usize).min(p.h);
        for y in y0..y1 {
            let dy = (y as f64 - sub_y) / hull_ry.max(0.8);
            for x in x0..x1 {
                let dx = (x as f64 - sub_x) / hull_rx.max(1.0);
                // Slightly superelliptic capsule shape
                let d_cap = dx.abs().powf(2.6) + dy.abs().powf(2.2);
                if d_cap <= 1.0 {
                    let c = if dy < -0.35 {
                        pal.hull_hi
                    } else if dy > 0.35 {
                        pal.hull_dark
                    } else {
                        pal.hull
                    };
                    p.set(x as f64, y as f64, c, true);
                }
            }
        }
        // Bright glowing viewports (exempt from sepia waiting tone)
        let vp_x = (sub_x + hull_rx * 0.45).round();
        p.lamp(vp_x, sub_y.round(), pal.viewport);
        if !compact {
            p.lamp(
                (sub_x - hull_rx * 0.05).round(),
                sub_y.round(),
                pal.viewport,
            );
        }
        // Tail stabilizer & spinning braille propeller
        let tail_x = (sub_x - hull_rx - 1.0).max(0.0);
        p.set(tail_x, sub_y.round(), pal.hull_dark, true);
        if work > 0.03 {
            let spin = ((d.t * (0.4 + work * 1.4)) as i32) & 1;
            let py = sub_y * 2.0 + if spin == 0 { -1.0 } else { 1.0 };
            p.dot(tail_x, py, pal.foam);
        }

        // 13. Disturbed murky silt cloud on Smoke tint
        if self.k_smoke > 0.05 {
            for y in 0..p.h {
                for x in 0..p.w {
                    let n = noise1(
                        x as f64 * 0.16 + self.scroll_x * 0.15 + y as f64 * 0.5,
                        self.seed + 61.0,
                    );
                    blend_px(
                        p,
                        x as f64,
                        y as f64,
                        0x3b3d35,
                        self.k_smoke * (0.25 + 0.32 * n),
                        false,
                    );
                }
            }
        }
    }
}

impl Scene for Submarine {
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

        let target_depth = if self.ps.dials.at_rest() { 0.0 } else { work };
        let dive_rate = if self.ps.dials.waiting { 0.0 } else { 0.028 };
        self.depth = approach(self.depth, target_depth, dive_rate);

        // Gentle bobbing swell at idle; smooth cruising scroll while submerged
        self.bob_t += if self.ps.dials.at_rest() {
            0.04
        } else {
            0.08 + work * 0.10
        };
        if !self.ps.dials.at_rest() {
            self.scroll_x += 0.16 + work * 0.85;
        }
        if self.k_blue > 0.05 {
            self.sonar_r = (self.sonar_r + 0.55) % 24.0;
        }

        // Spawn cavitation & ballast bubbles behind the hull
        let w = (d.columns * 2) as f64;
        let h = (d.rows * 2) as f64;
        let sub_x = if d.tall {
            w * 0.44
        } else {
            (w * 0.32).clamp(5.0, w * 0.42)
        };
        let sub_y = if self.depth < 0.15 {
            (if d.tall { h * 0.24 } else { h * 0.42 }) + 1.0
        } else if d.tall {
            lerp(h * 0.32, h * 0.62, self.depth)
        } else {
            h * 0.48
        };
        let spawn_p = if self.ps.dials.at_rest() {
            0.04
        } else {
            0.18 + work * 0.62
        };
        if self.rng.f() < spawn_p && self.bubbles.len() < 44 {
            let diving = (target_depth - self.depth).abs() > 0.04;
            let bx = if diving {
                sub_x + (self.rng.f() - 0.5) * 3.0
            } else {
                sub_x - 4.0 - self.rng.f() * 2.0
            };
            self.bubbles.push(Bubble {
                x: bx,
                y: sub_y * 2.0 + (self.rng.f() - 0.5) * 1.5,
                vy: -(0.18 + self.rng.f() * (0.28 + work * 0.42)),
                life: 0.6 + self.rng.f() * 0.7,
            });
        }
        for b in &mut self.bubbles {
            b.y += b.vy;
            b.x -= if self.ps.dials.at_rest() {
                0.0
            } else {
                0.08 + work * 0.38
            };
            b.life -= 0.025;
        }
        self.bubbles.retain(|b| b.life > 0.0 && b.y >= 0.0);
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
