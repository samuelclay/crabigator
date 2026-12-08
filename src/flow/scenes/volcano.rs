//! Volcano: dramatic island caldera rising from calm tropical sea. Rests as a
//! misty basalt cone with a slender fumarole vapor thread and crater ember;
//! escalates into braided molten lava rivers, coastal steam, parabolic lava
//! bombs, and a Plinian ash plume crackling with volcanic lightning. `Blue`
//! transforms magma into Kawah Ijen electric-blue sulfur flames.

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, finished, resting, Crew};
use crate::flow::night::{NIGHT_HORIZON, NIGHT_ZENITH};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, clamp01, hash1, mix, noise1, smoothstep};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, companion_color, custom_def, dot_line, draw_night_sky,
    ease_tint, hero_tint, lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("volcano", 32.0, |seed| Box::new(Volcano::new(seed)));

#[derive(Clone, Debug)]
struct Bomb {
    /// Offset in normalized island units from crater center.
    dx: f64,
    dy: f64,
    vx: f64,
    vy: f64,
    life: f64,
}

#[derive(Clone, Debug)]
struct PlumePuff {
    /// Normalized offset from crater (or shore if `steam`).
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    life: f64,
    steam: bool,
}

#[derive(Clone, Debug)]
struct Bolt {
    side: f64,
    life: f64,
    max_life: f64,
    seed: f64,
}

#[derive(Debug)]
struct Volcano {
    ps: PixelScene,
    seed: f64,
    rng: Rng,
    crew: Crew,
    phase: f64,
    lava_flow: f64,
    plume_k: f64,
    k_smoke: f64,
    k_blue: f64,
    bombs: Vec<Bomb>,
    puffs: Vec<PlumePuff>,
    bolt: Option<Bolt>,
    bolt_cd: f64,
}

struct Pal {
    sky_top: u32,
    sky_bot: u32,
    sea_top: u32,
    sea_bot: u32,
    sea_glint: u32,
    rock: u32,
    rock_hi: u32,
    rock_dark: u32,
    lava_cool: u32,
    lava_mid: u32,
    lava_hot: u32,
    lava_core: u32,
    ash_dark: u32,
    ash_light: u32,
    steam: u32,
    ember_lamp: u32,
    bolt_col: u32,
    hull: u32,
}

impl Volcano {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 53.0 + 7.0),
            crew: Crew::new(4, 28.0, 36.0),
            phase: seed * 1.9,
            lava_flow: 0.0,
            plume_k: 0.0,
            k_smoke: 0.0,
            k_blue: 0.0,
            bombs: Vec::new(),
            puffs: Vec::new(),
            bolt: None,
            bolt_cd: 34.0,
        }
    }

    fn palette(&self, d: &PixelDials, work: f64) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let sky_hue = hue.map(|h| shift_hue(h, -24.0));
        let sea_hue = hue.map(|h| shift_hue(h, 28.0));
        let hot_hue = hue.map(|h| shift_hue(h, 16.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;
        let erup = smoothstep(0.42, 1.0, work);

        let day_top = mix(0x3f88c8, 0x2a2530, erup * 0.62);
        let day_bot = mix(0xebd2b0, 0x6b3a2e, erup * 0.58);
        let night_top = wash_tint(NIGHT_ZENITH, sky_hue, 0.42, 0.06);
        let night_bot = wash_tint(NIGHT_HORIZON, sky_hue, 0.48, 0.07);

        let sky_top = mix(wash_tint(day_top, sky_hue, 0.68, 0.11), night_top, n);
        let sky_bot = mix(wash_tint(day_bot, sky_hue, 0.66, 0.11), night_bot, n);

        let day_sea_top = mix(0x1f8fa3, 0x1a4152, erup * 0.52);
        let day_sea_bot = mix(0x0c445c, 0x0a1c28, erup * 0.55);
        let night_sea_top = wash_tint(0x071526, sea_hue, 0.45, 0.06);
        let night_sea_bot = wash_tint(0x02070f, sea_hue, 0.36, 0.05);

        let sea_top = mix(
            wash_tint(day_sea_top, sea_hue, 0.66, 0.10),
            night_sea_top,
            n,
        );
        let sea_bot = mix(
            wash_tint(day_sea_bot, sea_hue, 0.62, 0.09),
            night_sea_bot,
            n,
        );
        let sea_glint = mix(0x9be2f0, 0x45688a, n);

        let rock = mix(wash_tint(0x3c373d, sky_hue, 0.25, 0.03), 0x0a090e, n * 0.88);
        let rock_hi = mix(wash_tint(0x665c62, sky_hue, 0.22, 0.03), 0x191620, n * 0.84);
        let rock_dark = mix(0x221f26, 0x050408, n * 0.90);

        // Magma hero — shifts around OKLCH with accent, and shifts to Kawah Ijen
        // electric-blue sulfur flames under Tint::Blue!
        let lava_mid_nat = hero_tint(0xf04e18, hue, 0.21);
        let lava_hot_nat = hero_tint(0xffc63b, hot_hue, 0.18);
        let lava_mid = mix(lava_mid_nat, 0x1e88ff, b);
        let lava_hot = mix(lava_hot_nat, 0x82eaff, b);
        let lava_cool = mix(mix(lava_mid_nat, 0x260804, 0.58), 0x0c2866, b);
        let lava_core = mix(lava_hot, 0xffffff, 0.68);

        let ash_dark = mix(mix(0x4a4347, 0x16141a, n * 0.72), 0x1c2838, b * 0.55);
        let ash_light = mix(mix(0x887f82, 0x35313c, n * 0.68), 0x486280, b * 0.50);
        let steam = mix(mix(0xeaeff2, 0x727c8c, n * 0.58), 0xbfeaff, b * 0.52);

        let ember_lamp = mix(hero_tint(0xff7824, hue, 0.20), 0x52cfff, b);
        let bolt_col = mix(mix(lava_core, 0xe8d8ff, 0.45), 0xd4f7ff, b);

        let at = |c: u32, sa: f64, ba: f64| apply_tints(c, s, b, 0x464345, sa, ba);
        Pal {
            sky_top: at(sky_top, 0.68, 0.72),
            sky_bot: at(sky_bot, 0.68, 0.72),
            sea_top: at(sea_top, 0.58, 0.74),
            sea_bot: at(sea_bot, 0.55, 0.74),
            sea_glint: at(sea_glint, 0.55, 0.45),
            rock: at(rock, 0.42, 0.50),
            rock_hi: at(rock_hi, 0.42, 0.50),
            rock_dark: at(rock_dark, 0.35, 0.45),
            lava_cool: apply_tints(lava_cool, s, 0.0, 0x3a3535, 0.55, 0.0),
            lava_mid: apply_tints(lava_mid, s, 0.0, 0x625852, 0.48, 0.0),
            lava_hot: apply_tints(lava_hot, s, 0.0, 0x877b72, 0.42, 0.0),
            lava_core,
            ash_dark: at(ash_dark, 0.35, 0.38),
            ash_light: at(ash_light, 0.35, 0.38),
            steam: at(steam, 0.50, 0.25),
            ember_lamp,
            bolt_col,
            hull: at(mix(0xe8edf2, 0x5c6678, n * 0.65), 0.40, 0.45),
        }
    }

    fn cone_half_width(fy: f64, rim_hw: f64, base_hw: f64) -> f64 {
        // Classic concave stratovolcano curve (steep near rim, flared at shore)
        let k = clamp01(fy);
        lerp(rim_hw, base_hw, k.powf(1.32))
    }

    fn render(&self, p: &mut Painter, d: &PixelDials) {
        if p.w == 0 || p.h == 0 {
            return;
        }
        let work = work_factor(&self.ps.dials, d.level);
        let at_rest = self.ps.dials.at_rest();
        let pal = self.palette(d, work);
        let w = p.w as f64;
        let h = p.h as f64;

        let bolt_flash = self
            .bolt
            .as_ref()
            .map_or(0.0, |b| clamp01(b.life / b.max_life.max(0.1)));

        // Horizon & cone geometry
        let sea_y = if d.tall {
            (h * 0.74).clamp(4.0, (h - 3.0).max(4.0))
        } else {
            (h * 0.72).clamp(3.0, (h - 2.0).max(3.0))
        };
        let sea_py = (sea_y.floor() as usize).min(p.h);
        let cx = w * 0.5;
        let peak_y = if d.tall {
            (h * 0.44).max(4.0)
        } else {
            (sea_y * 0.40).max(1.5)
        };
        let cone_h = (sea_y - peak_y).max(2.0);
        let base_hw = if d.tall {
            (w * 0.44).clamp(4.0, (w * 0.48).max(4.0))
        } else {
            (cone_h * 1.95).min(w * 0.42).max(3.5)
        };
        let rim_hw = (base_hw * 0.19).clamp(1.2, 5.2);

        // Sky gradient
        let sky_den = sea_py.max(1) as f64;
        for y in 0..sea_py {
            let fy = y as f64 / sky_den;
            let mut c = mix(pal.sky_top, pal.sky_bot, fy * fy * 0.4 + fy * 0.6);
            if bolt_flash > 0.05 {
                c = mix(c, pal.bolt_col, bolt_flash * 0.22 * (1.0 - fy * 0.5));
            }
            p.rect(0.0, y as f64, w, 1.0, c, false);
        }

        // Stars and shared moon at night (partially occluded by ash haze)
        draw_night_sky(
            p,
            d.columns,
            d.rows,
            d.tall,
            sea_py,
            d.night,
            d.t,
            self.seed,
            !d.tall || p.h >= 24,
            clamp01(self.k_smoke * 0.65 + self.plume_k * 0.35),
        );

        // Crater glow halo illuminating sky & plume underside
        let glow_k = if at_rest {
            0.08 + d.night * 0.14
        } else {
            0.22 + work * 0.52 + d.night * 0.25
        };
        soft_orb(
            p,
            cx,
            peak_y,
            (base_hw * (0.45 + work * 0.55)).max(3.0),
            pal.lava_mid,
            clamp01(glow_k * 0.68),
            true,
        );

        // Plinian ash plume mushroom (scales smoothly from small puff to towering anvil at 10!)
        if self.plume_k > 0.06 {
            let col_top = if d.tall {
                lerp(peak_y - 3.0, (h * 0.06).max(1.0), self.plume_k)
            } else {
                lerp(peak_y - 1.5, 0.4, self.plume_k)
            };
            let drift = if d.tall { 0.0 } else { w * 0.20 * self.plume_k };
            let steps = ((peak_y - col_top) * 1.6).clamp(3.0, 28.0) as usize;
            for i in 0..=steps {
                let f = i as f64 / steps.max(1) as f64;
                let py = lerp(peak_y - 0.3, col_top, f);
                let sway = (f * 5.0 - self.phase * 0.7).sin() * (0.6 + f * 1.4);
                let px = cx + drift * f * f + sway;
                let mushroom = smoothstep(0.55, 1.0, f);
                let rx = lerp(rim_hw * 0.9, rim_hw * (1.8 + self.plume_k * 2.8), f)
                    + mushroom * (if d.tall { w * 0.26 } else { base_hw * 0.65 }) * self.plume_k;
                let base_c = mix(pal.ash_dark, pal.ash_light, f * 0.55 + bolt_flash * 0.4);
                let lit_c = mix(
                    base_c,
                    pal.lava_mid,
                    (1.0 - f).powf(2.0) * (0.42 + d.night * 0.32),
                );
                let a = (0.36 + self.plume_k * 0.48) * (1.0 - f * 0.22);
                soft_orb(p, px, py, rx.max(1.6), lit_c, clamp01(a), false);
            }
            // Extra drifting ash banner across wide band sky
            if !d.tall && self.plume_k > 0.45 && w >= 40.0 {
                let tail_x = cx + drift;
                let tail_y = col_top + 1.0;
                for k in 1..=5 {
                    let fk = k as f64 / 5.0;
                    let tx = tail_x + fk * (w * 0.30);
                    let ty = tail_y + (fk * 3.0 - self.phase * 0.4).sin() * 0.6;
                    soft_orb(
                        p,
                        tx,
                        ty,
                        lerp(base_hw * 0.42, base_hw * 0.18, fk).max(1.5),
                        pal.ash_light,
                        (1.0 - fk) * self.plume_k * 0.38,
                        false,
                    );
                }
            }
        }

        // Idle: slender pale slow-drifting fumarole vapor thread above crater notch
        if at_rest {
            let v_top =
                (peak_y - (cone_h * 0.72).clamp(2.0, if d.tall { 18.0 } else { 5.0 })).max(0.2);
            let steps = ((peak_y - v_top) * 2.4).clamp(4.0, 28.0) as usize;
            for i in 0..=steps {
                let f = i as f64 / steps.max(1) as f64;
                let dx = cx
                    + (f * 3.6 - self.phase * 0.55 + self.seed).sin() * (0.6 + f * 1.4)
                    + f * 1.2;
                let dy = lerp(peak_y * 2.0 - 0.5, v_top * 2.0, f);
                let col = mix(pal.sky_bot, pal.steam, (1.0 - f) * (0.58 - d.night * 0.14));
                p.dot(dx, dy, col);
            }
        }

        // Volcanic lightning crackling inside the Plinian plume (level 9-10)
        if let Some(bolt) = &self.bolt {
            let k = clamp01(bolt.life / bolt.max_life.max(0.1));
            let bx0 = cx + bolt.side * rim_hw * 1.1;
            let by0 = (peak_y - 0.5) * 2.0;
            let top_dy = if d.tall { h * 0.24 } else { 1.2 };
            let segs = 5;
            let mut px = bx0;
            let mut py = by0;
            let bc = mix(pal.lava_hot, pal.bolt_col, clamp01(k * 1.2));
            for si in 1..=segs {
                let f = si as f64 / segs as f64;
                let nx = bx0
                    + bolt.side * f * (base_hw * 0.75)
                    + (hash1(bolt.seed + si as f64 * 17.0) - 0.5) * 3.8;
                let ny = lerp(by0, top_dy, f);
                dot_line(p, px, py, nx, ny, bc);
                if si == 2 || si == 3 {
                    let fx = nx + bolt.side * (1.8 + hash1(bolt.seed + si as f64 * 31.0) * 2.8);
                    let fy = ny - 1.4;
                    dot_line(p, nx, ny, fx, fy, pal.lava_hot);
                }
                add_px(p, nx, ny * 0.5, pal.bolt_col, k * 0.35);
                px = nx;
                py = ny;
            }
        }

        // Basalt volcanic cone with sunlit ridge shading & braided molten lava veins!
        let y_start = (peak_y.floor() as usize).min(sea_py);
        let vein_reach = self.lava_flow;
        let vein_offsets: [f64; 3] = [-0.52, 0.06, 0.54];
        let mut shore_lava_x: [Option<f64>; 3] = [None; 3];

        for y in y_start..sea_py {
            let fy = clamp01((y as f64 + 0.5 - peak_y) / cone_h);
            let hw = Self::cone_half_width(fy, rim_hw, base_hw);
            let ridge = (noise1(fy * 4.5, self.seed + 9.0) - 0.5) * 0.8;
            let x0 = (cx - hw + ridge).floor().max(0.0) as usize;
            let x1 = ((cx + hw + ridge).ceil() as usize).min(p.w);
            let notch = fy < 0.14;
            for x in x0..x1 {
                let xf = (x as f64 + 0.5 - cx) / hw.max(0.5);
                // Slight crater notch dip at top center
                if notch && xf.abs() < 0.42 && y == y_start {
                    continue;
                }
                let lit = if xf < -0.15 {
                    pal.rock_hi
                } else if xf > 0.35 {
                    pal.rock_dark
                } else {
                    pal.rock
                };
                let grain = noise1(x as f64 * 0.45 + y as f64 * 1.7, self.seed);
                let mut col = mix(lit, pal.rock_dark, grain * 0.25);

                // Warm rim rim-lighting from crater glow
                if fy < 0.24 {
                    let rim_k = (1.0 - fy / 0.24)
                        * (1.0 - xf.abs() * 0.7)
                        * (0.25 + work * 0.55 + d.night * 0.22);
                    col = mix(col, pal.lava_mid, clamp01(rim_k * 0.55));
                }

                // Braided molten lava gullies creeping down flank
                if vein_reach > 0.04 && fy <= vein_reach {
                    for (vi, &vo) in vein_offsets.iter().enumerate() {
                        // Show 2 veins at low work, 3 at higher load
                        if vi == 1 && work < 0.42 && d.night < 0.5 {
                            continue;
                        }
                        let meander = (fy * 8.5 + self.seed + vi as f64 * 2.3).sin() * 0.14;
                        let vx = vo * (0.45 + fy * 0.55) + meander;
                        let dist_px = (xf - vx).abs() * hw;
                        let vein_w = lerp(0.85, 0.52, fy) + work * 0.35;
                        if dist_px < vein_w {
                            let pulse =
                                0.5 + 0.5 * (fy * 12.0 - self.phase * 1.4 + vi as f64 * 1.9).sin();
                            let tip_cool = smoothstep(vein_reach, (vein_reach - 0.18).max(0.0), fy);
                            let heat = clamp01(
                                (1.0 - dist_px / vein_w) * (0.45 + 0.55 * pulse) * tip_cool,
                            );
                            col = if heat > 0.72 {
                                pal.lava_core
                            } else if heat > 0.38 {
                                mix(pal.lava_mid, pal.lava_hot, (heat - 0.38) / 0.34)
                            } else {
                                mix(pal.lava_cool, pal.lava_mid, heat / 0.38)
                            };
                        } else if dist_px < vein_w + 1.3 && d.night > 0.15 {
                            // Night molten glow spilling onto adjacent black basalt
                            col = mix(
                                col,
                                pal.lava_cool,
                                d.night * 0.45 * (1.0 - (dist_px - vein_w) / 1.3),
                            );
                        }
                        if y + 1 == sea_py && vein_reach > 0.90 {
                            shore_lava_x[vi] = Some(cx + vx * hw);
                        }
                    }
                }
                p.set(x as f64, y as f64, col, true);
            }
        }

        // Deep crater notch ember lamp (always exempt from waiting sepia!)
        let ember_breath = 0.55 + 0.45 * (d.t * 0.08 + self.seed).sin();
        let crater_col = if at_rest {
            mix(pal.lava_cool, pal.ember_lamp, 0.42 + 0.42 * ember_breath)
        } else {
            mix(pal.lava_hot, pal.lava_core, work * 0.7)
        };
        p.lamp(cx, peak_y.min(sea_y - 0.5), crater_col);
        if !at_rest && rim_hw >= 2.0 {
            p.set(cx - 1.0, peak_y, pal.lava_mid, true);
            p.set(cx + 1.0, peak_y, pal.lava_mid, true);
        }

        // Tropical ocean + mirrored volcano silhouette + incandescent fire streaks!
        let sea_rows = p.h.saturating_sub(sea_py).max(1);
        for y in sea_py..p.h {
            let fy = (y - sea_py) as f64 / sea_rows as f64;
            let row_c = mix(pal.sea_top, pal.sea_bot, fy);
            let ripple = (y as f64 * 1.9 + self.phase * (0.45 + work * 1.1)).sin();
            for x in 0..p.w {
                let fx = x as f64 + 0.5;
                let mut col = row_c;
                // Inverted calm cone reflection
                let ref_fy = clamp01(1.0 - fy * 1.15);
                let ref_hw = Self::cone_half_width(ref_fy, rim_hw, base_hw);
                let wob = ripple * (0.35 + fy * (0.9 + work * 1.4));
                if (fx - (cx + wob)).abs() < ref_hw {
                    col = mix(col, pal.rock_dark, (0.42 - fy * 0.26).max(0.08));
                }
                // Molten fire reflection streaks across ocean (gorgeous at night!)
                let streak_w = rim_hw + fy * base_hw * 0.65;
                if (fx - cx).abs() < streak_w && (vein_reach > 0.10 || d.night > 0.35) {
                    let sh = noise1(fx * 0.45 + ripple * 0.7, self.seed + y as f64 * 5.0);
                    let intensity = (if at_rest { 0.14 } else { 0.30 + work * 0.65 })
                        * (0.55 + d.night * 0.55)
                        * (1.0 - fy * 0.65);
                    if sh > 0.54 {
                        let rc = if sh > 0.78 && !at_rest {
                            pal.lava_hot
                        } else {
                            pal.lava_mid
                        };
                        col = mix(col, rc, clamp01(intensity * (sh - 0.50) * 1.9));
                    }
                }
                // Subtle calm lapping horizon glint
                if y == sea_py && (x as f64 * 0.35 + self.phase * 0.25).sin() > 0.72 {
                    col = mix(col, pal.sea_glint, 0.30);
                }
                // Shoreline tremor ripples & lava-meets-sea hiss foam
                if y == sea_py
                    && (fx - cx).abs() > base_hw - 1.5
                    && (fx - cx).abs() < base_hw + 2.5 + work * 2.5
                {
                    let shore_wave =
                        ((fx - cx).abs() * 1.3 - self.phase * (0.6 + work * 1.5)).sin();
                    if shore_wave > 0.55 {
                        col = mix(col, pal.steam, 0.38 + work * 0.35);
                    }
                }
                p.set(x as f64, y as f64, col, false);
            }
        }

        // Coastal white steam plumes where molten rivers reach the sea
        for sx_opt in shore_lava_x {
            if let Some(sx) = sx_opt {
                soft_orb(p, sx, sea_y - 0.5, 2.2 + work * 1.4, pal.steam, 0.45, false);
                p.dot(
                    sx + (self.phase * 1.7).sin() * 0.8,
                    (sea_y - 1.2).max(0.0) * 2.0,
                    pal.steam,
                );
            }
        }

        // Parabolic glowing Strombolian lava bombs & braille trails (levels 7-10)
        for bm in &self.bombs {
            let bx = cx + bm.dx * base_hw;
            let by = (peak_y + bm.dy * cone_h) * 2.0;
            let col = if bm.life > 0.55 {
                pal.lava_core
            } else {
                pal.lava_hot
            };
            p.dot(bx, by, col);
            p.dot(
                bx - bm.vx * base_hw * 1.8,
                by - bm.vy * cone_h * 3.6,
                pal.lava_mid,
            );
            if d.night > 0.25 || bm.life > 0.5 {
                add_px(p, bx, by * 0.5, pal.lava_mid, 0.32 * bm.life);
            }
        }

        // Rising ash puffs & coastal steam motes
        for pf in &self.puffs {
            let px = cx + pf.x * base_hw;
            let py = (if pf.steam { sea_y - 0.6 } else { peak_y - 0.4 } - pf.y * cone_h) * 2.0;
            let c = if pf.steam { pal.steam } else { pal.ash_light };
            p.dot(px, py, mix(pal.sky_bot, c, clamp01(pf.life * 1.4)));
        }

        // Pyroclastic charcoal ash fall under Smoke tint
        if self.k_smoke > 0.12 {
            let count = ((w * h * 0.025) as usize).clamp(4, 38);
            for i in 0..count {
                let fi = i as f64;
                let ax = (hash1(fi * 43.1 + self.seed) * w
                    + self.phase * 0.35
                    + (fi + self.phase * 0.2).sin())
                .rem_euclid(w);
                let ay = (hash1(fi * 71.9 + self.seed) * p.dh as f64
                    + self.phase * (0.7 + hash1(fi) * 0.5))
                    .rem_euclid(p.dh as f64);
                p.dot(ax, ay, mix(pal.ash_dark, pal.ash_light, hash1(fi * 11.0)));
            }
        }

        // Companions: tiny research boats offshore with deck lamps monitoring the peak
        let left_space = cx - base_hw;
        let right_start = cx + base_hw;
        if w >= 24.0 && sea_py < p.h {
            for m in &self.crew.mates {
                let on_left = m.slot % 2 == 0;
                let idx = (m.slot / 2) as f64;
                let bx = if on_left {
                    lerp(-2.0, (left_space * (0.68 - idx * 0.34)).max(1.5), m.here)
                } else {
                    lerp(
                        w + 2.0,
                        (right_start + (w - right_start) * (0.32 + idx * 0.34)).min(w - 2.5),
                        m.here,
                    )
                };
                if bx < 0.0 || bx >= w {
                    continue;
                }
                let bob = (self.phase * 0.5 + m.slot as f64 * 1.7).sin() * 0.25;
                let by = (sea_y + 0.4 + idx * 0.6 + bob).min(h - 0.6);
                let flag = companion_color(m.slot, m.seed);
                p.rect(bx - 1.2, by, 2.6, 1.0, pal.hull, true);
                p.set(bx, (by - 0.8).max(0.0), flag, true);
                if m.waiting && beckon(m, d.t) {
                    p.lamp(bx, (by - 1.2).max(0.0), 0xffd25a);
                } else if !resting(Some(m)) && !m.leaving {
                    p.lamp(bx + (if on_left { 0.8 } else { -0.8 }), by, 0xffc660);
                }
                if finished(Some(m)) {
                    let wake_dx = if on_left { 1.8 } else { -1.8 };
                    p.dot(bx + wake_dx, by * 2.0 + 0.6, pal.sea_glint);
                }
                if failed(Some(m)) {
                    p.dot(bx, (by - 1.6).max(0.0) * 2.0, pal.ash_light);
                }
            }
        }
    }
}

impl Scene for Volcano {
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

        self.phase += if at_rest { 0.04 } else { 0.11 + work * 0.22 };
        let goal_lava = if at_rest {
            0.0
        } else {
            smoothstep(0.02, 0.78, work)
        };
        self.lava_flow = approach(self.lava_flow, goal_lava, 0.045);
        let goal_plume = if at_rest {
            0.0
        } else {
            clamp01(0.18 + work * 0.82)
        };
        self.plume_k = approach(self.plume_k, goal_plume, 0.04);

        // Parabolic glowing Strombolian lava bombs at levels 7-10
        if !at_rest && work > 0.58 && self.rng.f() < (work - 0.50) * 0.45 && self.bombs.len() < 18 {
            let side = if self.rng.f() < 0.5 { -1.0 } else { 1.0 };
            self.bombs.push(Bomb {
                dx: (self.rng.f() - 0.5) * 0.14,
                dy: -0.02,
                vx: side * (0.018 + self.rng.f() * 0.036),
                vy: -(0.048 + work * 0.045 + self.rng.f() * 0.032),
                life: 1.0,
            });
        }
        for bm in &mut self.bombs {
            bm.dx += bm.vx;
            bm.dy += bm.vy;
            bm.vy += 0.0042;
            bm.life -= 0.024;
        }
        self.bombs.retain(|bm| bm.life > 0.0 && bm.dy < 1.1);

        // Rising ash & coastal steam puffs
        if !at_rest && self.rng.f() < (0.14 + work * 0.42) && self.puffs.len() < 28 {
            let steam = self.lava_flow > 0.88 && self.rng.f() < 0.42;
            let side = if self.rng.f() < 0.5 { -0.52 } else { 0.54 };
            self.puffs.push(PlumePuff {
                x: if steam {
                    side + (self.rng.f() - 0.5) * 0.14
                } else {
                    (self.rng.f() - 0.5) * 0.18
                },
                y: 0.0,
                vx: if steam {
                    (self.rng.f() - 0.5) * 0.012
                } else {
                    0.006 + self.rng.f() * 0.014
                },
                vy: 0.016 + work * 0.024 + self.rng.f() * 0.012,
                life: 0.72 + self.rng.f() * 0.35,
                steam,
            });
        }
        for pf in &mut self.puffs {
            pf.x += pf.vx;
            pf.y += pf.vy;
            pf.life -= 0.026;
        }
        self.puffs.retain(|pf| pf.life > 0.0 && pf.y < 1.6);

        // Volcanic lightning inside Plinian plume at level 9-10
        if let Some(b) = &mut self.bolt {
            b.life -= 1.0;
            if b.life <= 0.0 {
                self.bolt = None;
            }
        } else if !at_rest && work > 0.82 {
            self.bolt_cd -= 1.0 + (work - 0.82) * 8.0;
            if self.bolt_cd <= 0.0 {
                self.bolt = Some(Bolt {
                    side: if self.rng.f() < 0.5 { -1.0 } else { 1.0 },
                    life: 5.0,
                    max_life: 5.0,
                    seed: self.rng.f() * 999.0,
                });
                self.bolt_cd = 16.0 + self.rng.f() * 26.0;
            }
        } else {
            self.bolt_cd = 20.0;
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
