//! Cablecar: vintage Swiss alpine aerial tramway gliding along a sagging
//! braille catenary cable between a valley timber station and summit glacier
//! observatory across lattice pylons. Docked at rest; climbs with pendulum
//! damping and a passing counterweight twin when busy; glows like a suspended
//! golden lantern over pitch-black peaks at night.

use std::f64::consts::TAU;

use crate::flow::cells::Cells;
use crate::flow::crew::{beckon, failed, resting, Crew};
use crate::flow::night::{NIGHT_HORIZON, NIGHT_ZENITH};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, clamp01, hash1, mix, noise1, smoothstep};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, apply_tints, blend_px, companion_color, custom_def, dot_line, draw_night_sky,
    ease_tint, hero_tint, lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("cablecar", 225.0, |seed| Box::new(Cablecar::new(seed)));

#[derive(Debug)]
struct Cablecar {
    ps: PixelScene,
    seed: f64,
    crew: Crew,
    pos_u: f64,
    dir: f64,
    dwell: f64,
    swing: f64,
    swing_v: f64,
    last_span: usize,
    cloud_x: f64,
    snow_t: f64,
    k_smoke: f64,
    k_blue: f64,
}

struct Pal {
    sky_top: u32,
    sky_bot: u32,
    mtn_far: u32,
    mtn_near: u32,
    snow: u32,
    pine: u32,
    valley: u32,
    timber: u32,
    timber_hi: u32,
    steel: u32,
    cable: u32,
    cabin: u32,
    cabin_sh: u32,
    cabin_twin: u32,
    roof: u32,
    lamp_warm: u32,
    beacon_red: u32,
    cloud: u32,
    cloud_hi: u32,
}

#[derive(Clone, Copy)]
struct GondolaDraw {
    ax: f64,
    ay: f64,
    swing: f64,
    scale_lg: bool,
    shell: u32,
    shade: u32,
    roof: u32,
    lamp: u32,
    lit_glow: f64,
    is_night: bool,
    beacon: Option<u32>,
}

impl Cablecar {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            crew: Crew::new(4, 30.0, 38.0),
            pos_u: 0.04,
            dir: 1.0,
            dwell: 0.0,
            swing: 0.0,
            swing_v: 0.0,
            last_span: 0,
            cloud_x: seed * 7.5,
            snow_t: 0.0,
            k_smoke: 0.0,
            k_blue: 0.0,
        }
    }

    fn palette(&self, d: &PixelDials) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let sky_hue = hue.map(|h| shift_hue(h, -20.0));
        let mtn_hue = hue.map(|h| shift_hue(h, 24.0));
        let twin_hue = hue.map(|h| shift_hue(h, 46.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;

        let day_top = wash_tint(0x3678bf, sky_hue, 0.72, 0.12);
        let day_bot = wash_tint(0xbde0f6, sky_hue, 0.66, 0.10);
        let night_top = wash_tint(NIGHT_ZENITH, sky_hue, 0.34, 0.04);
        let night_bot = wash_tint(mix(NIGHT_HORIZON, 0x101c34, 0.65), sky_hue, 0.44, 0.06);

        let sky_top = apply_tints(mix(day_top, night_top, n), s, b, 0xbec5cc, 0.85, 0.68);
        let sky_bot = apply_tints(mix(day_bot, night_bot, n), s, b, 0xd8dee4, 0.86, 0.65);

        let far_day = wash_tint(0x5d7a9c, mtn_hue, 0.62, 0.09);
        let near_day = wash_tint(0x364d68, mtn_hue, 0.60, 0.09);
        let mtn_far = apply_tints(mix(far_day, 0x0f1728, n), s, b, 0x9aa2aa, 0.84, 0.68);
        let mtn_near = apply_tints(mix(near_day, 0x090e1a, n), s, b, 0x767f88, 0.80, 0.68);

        let snow = apply_tints(
            mix(0xf3f7fc, 0x5c6e8f, n * 0.72),
            s,
            b,
            0xd4dade,
            0.45,
            0.38,
        );
        let pine = apply_tints(mix(0x1f4739, 0x071014, n), s, b, 0x586166, 0.78, 0.66);
        let valley = apply_tints(mix(0x2d543c, 0x060b12, n), s, b, 0x626b70, 0.78, 0.68);

        let timber = apply_tints(mix(0x6e472e, 0x1c171c, n), s, b, 0x626060, 0.72, 0.56);
        let timber_hi = apply_tints(mix(0x986848, 0x2e2830, n), s, b, 0x7e7c7b, 0.72, 0.54);
        let steel = apply_tints(mix(0x64707c, 0x2e394d, n), s, b, 0x848b92, 0.66, 0.52);
        let cable = apply_tints(
            mix(0x28313b, 0x7082a3, n * 0.65),
            s,
            b,
            0x6b7278,
            0.62,
            0.46,
        );

        // Iconic Swiss red gondola shell by default, strongly accent-tinted.
        let cab_base = hero_tint(0xd9352e, hue, 0.20);
        let cabin = apply_tints(
            mix(cab_base, mix(cab_base, 0x141824, 0.42), n),
            s,
            b,
            0x75797f,
            0.78,
            0.58,
        );
        let cabin_sh = mix(cabin, 0x080a10, 0.38);
        let twin_base = hero_tint(0xd98a2b, twin_hue, 0.16);
        let cabin_twin = apply_tints(
            mix(twin_base, mix(twin_base, 0x121622, 0.50), n),
            s,
            b,
            0x6e7379,
            0.78,
            0.60,
        );
        let roof = apply_tints(mix(0xeaecef, 0x5e6b82, n * 0.7), s, b, 0xaab0b6, 0.55, 0.42);

        let lamp_warm = if b > 0.01 {
            mix(0xffd268, 0x9ce6ff, b * 0.55)
        } else {
            0xffd268
        };
        let cloud = apply_tints(mix(0xd6e4f0, 0x1e2a40, n), s, b, 0xcfd6dc, 0.55, 0.50);
        let cloud_hi = apply_tints(mix(0xf7fbff, 0x3b4d6d, n), s, b, 0xe4e9ed, 0.45, 0.42);

        Pal {
            sky_top,
            sky_bot,
            mtn_far,
            mtn_near,
            snow,
            pine,
            valley,
            timber,
            timber_hi,
            steel,
            cable,
            cabin,
            cabin_sh,
            cabin_twin,
            roof,
            lamp_warm,
            beacon_red: 0xff443b,
            cloud,
            cloud_hi,
        }
    }

    fn anchors(w: f64, h: f64, tall: bool) -> Vec<(f64, f64)> {
        if tall {
            vec![
                (w * 0.18, h * 0.85),
                (w * 0.40, h * 0.61),
                (w * 0.62, h * 0.36),
                (w * 0.82, h * 0.14),
            ]
        } else if w >= 76.0 {
            vec![
                (w * 0.08, h * 0.72),
                (w * 0.36, h * 0.52),
                (w * 0.65, h * 0.34),
                (w * 0.91, h * 0.21),
            ]
        } else if w >= 28.0 {
            vec![
                (w * 0.12, h * 0.70),
                (w * 0.52, h * 0.43),
                (w * 0.88, h * 0.22),
            ]
        } else {
            vec![(w * 0.14, h * 0.72), (w * 0.86, h * 0.24)]
        }
    }

    fn span_count(w: f64, tall: bool) -> usize {
        if tall || w >= 76.0 {
            3
        } else if w >= 28.0 {
            2
        } else {
            1
        }
    }

    /// Evaluate sagging catenary position `(x, y)` in quadrant pixel coords for `u in 0..=1`.
    fn catenary_at(anchors: &[(f64, f64)], u: f64, sag_scale: f64) -> (f64, f64) {
        let spans = anchors.len().saturating_sub(1);
        if spans == 0 {
            return anchors.first().copied().unwrap_or((0.0, 0.0));
        }
        let scaled = clamp01(u) * spans as f64;
        let idx = (scaled.floor() as usize).min(spans - 1);
        let s = scaled - idx as f64;
        let (x0, y0) = anchors[idx];
        let (x1, y1) = anchors[idx + 1];
        let span_w = (x1 - x0).abs();
        let sag = 4.0 * s * (1.0 - s) * (span_w * 0.095).clamp(0.45, 5.2) * sag_scale;
        (lerp(x0, x1, s), lerp(y0, y1, s) + sag)
    }

    fn draw_gondola(p: &mut Painter, g: GondolaDraw) {
        let arm_len = if g.scale_lg { 1.8 } else { 1.1 };
        let cx = g.ax + g.swing * 1.4;
        let cy = g.ay + arm_len;
        // Hanger arm & grip wheel on square braille dots
        dot_line(p, g.ax, g.ay * 2.0, cx, cy * 2.0, g.roof);
        p.dot(g.ax, g.ay * 2.0, g.roof);

        if g.lit_glow > 0.15 {
            soft_orb(
                p,
                cx,
                cy + 0.6,
                if g.scale_lg { 3.6 } else { 2.4 },
                g.lamp,
                g.lit_glow * 0.32,
                true,
            );
        }

        if g.scale_lg {
            // Crisp boxy vintage Swiss cabin (4x2.5 px)
            p.set(cx - 1.5, cy, g.roof, true);
            p.set(cx - 0.5, cy, g.roof, true);
            p.set(cx + 0.5, cy, g.roof, true);
            p.set(cx + 1.5, cy, g.roof, true);

            p.set(cx - 1.5, cy + 1.0, g.shell, true);
            p.lamp(cx - 0.5, cy + 1.0, g.lamp);
            p.lamp(cx + 0.5, cy + 1.0, g.lamp);
            p.set(cx + 1.5, cy + 1.0, g.shade, true);

            p.set(cx - 1.5, cy + 2.0, g.shell, true);
            p.set(cx - 0.5, cy + 2.0, g.shell, true);
            p.set(cx + 0.5, cy + 2.0, g.shade, true);
            p.set(cx + 1.5, cy + 2.0, g.shade, true);
        } else {
            // Compact crisp 2-3 px cabin legible even at 15x4!
            p.set(cx - 1.0, cy, g.shell, true);
            p.lamp(
                cx,
                cy,
                if g.is_night {
                    g.lamp
                } else {
                    mix(0xeaf5ff, g.lamp, 0.72)
                },
            );
            p.set(cx + 1.0, cy, g.shade, true);
            p.set(cx - 1.0, cy + 1.0, g.shell, true);
            p.set(cx, cy + 1.0, g.shell, true);
            p.set(cx + 1.0, cy + 1.0, g.shade, true);
        }

        if let Some(bc) = g.beacon {
            p.lamp(cx, (cy - 1.0).max(0.0), bc);
        }
    }

    fn mountain_height(&self, x: f64, w: f64, h: f64, tall: bool, near: bool) -> f64 {
        let u = x / w.max(1.0);
        let slope = if tall {
            lerp(h * 0.90, h * 0.17, u.powf(0.88))
        } else {
            lerp(h * 0.80, h * 0.25, u.powf(1.08))
        };
        let freq = if near { 0.095 } else { 0.065 };
        let amp = if near {
            (h * 0.14).clamp(1.2, 8.0)
        } else {
            (h * 0.24).clamp(1.8, 12.0)
        };
        let crag =
            (noise1(x * freq + self.seed + if near { 37.0 } else { 5.0 }, 11.0) - 0.5).abs() * 2.0;
        let offset = if near { h * 0.08 } else { -h * 0.12 };
        (slope + offset - (1.0 - crag) * amp).clamp(h * 0.08, (h - 1.0).max(h * 0.08))
    }

    fn render(&self, p: &mut Painter, d: &PixelDials) {
        if p.w == 0 || p.h == 0 {
            return;
        }
        let w = p.w as f64;
        let h = p.h as f64;
        let work = work_factor(&self.ps.dials, d.level);
        let pal = self.palette(d);
        let anchors = Self::anchors(w, h, d.tall);

        // 1. Alpine sky gradient
        for y in 0..p.h {
            let fy = y as f64 / h.max(1.0);
            let col = mix(pal.sky_top, pal.sky_bot, fy.powf(0.82));
            for x in 0..p.w {
                p.set(x as f64, y as f64, col, false);
            }
        }

        // 2. Night starfield & shared moon
        if d.night > 0.08 {
            draw_night_sky(
                p,
                d.columns,
                d.rows,
                d.tall,
                (p.h * 4 / 5).max(2),
                d.night,
                d.t,
                self.seed,
                true,
                self.k_smoke * 0.85,
            );
        }

        // 3. Far snowy alpine peaks
        for x in 0..p.w {
            let xf = x as f64;
            let py = self.mountain_height(xf, w, h, d.tall, false);
            let top = py.floor().max(0.0) as usize;
            let snow_line = py + (h * 0.15).clamp(1.2, 7.5);
            for y in top..p.h {
                let yf = y as f64;
                let jitter = (hash1(xf * 17.0 + yf * 29.0) - 0.5) * 1.2;
                let is_snow = yf + jitter < snow_line && yf < h * 0.66;
                let col = if is_snow {
                    if y == top {
                        pal.snow
                    } else {
                        mix(pal.mtn_far, pal.snow, 0.72)
                    }
                } else {
                    pal.mtn_far
                };
                p.set(xf, yf, col, false);
            }
        }

        // 4. Drifting cloud scarves & peak sparkling cloud sea (levels 8-10)
        let sea_k = smoothstep(0.55, 1.0, work);
        let n_scarf = if w >= 60.0 { 5 } else { 3 };
        for i in 0..n_scarf {
            let fi = i as f64;
            let cx = (self.cloud_x * (0.55 + (i % 2) as f64 * 0.25)
                + fi * (w * 0.32)
                + self.seed * 11.0)
                .rem_euclid(w + 10.0)
                - 5.0;
            let cy = h * (0.58 + (i % 3) as f64 * 0.11) - sea_k * h * 0.07;
            let rx = (w * (0.14 + sea_k * 0.10)).clamp(2.5, 18.0);
            let ry = (h * (0.07 + sea_k * 0.05)).clamp(0.7, 3.5);
            let x0 = (cx - rx).floor().max(0.0) as usize;
            let x1 = ((cx + rx).ceil() as usize).min(p.w);
            let y0 = (cy - ry).floor().max(0.0) as usize;
            let y1 = ((cy + ry).ceil() as usize).min(p.h);
            for y in y0..y1 {
                let ny = (y as f64 + 0.5 - cy) / ry.max(0.4);
                for x in x0..x1 {
                    let nx = (x as f64 + 0.5 - cx) / rx.max(0.4);
                    if nx * nx + ny * ny <= 1.0 {
                        let c = if ny < -0.1 { pal.cloud_hi } else { pal.cloud };
                        blend_px(p, x as f64, y as f64, c, 0.34 + sea_k * 0.38, false);
                    }
                }
            }
        }

        // 5. Near rugged slope, pine treeline & valley floor
        for x in 0..p.w {
            let xf = x as f64;
            let py = self.mountain_height(xf, w, h, d.tall, true);
            let top = py.floor().max(0.0) as usize;
            let snow_cap = py + (h * 0.09).clamp(0.8, 4.0) + self.k_blue * 2.2;
            for y in top..p.h {
                let yf = y as f64;
                let col = if yf < snow_cap && (yf < h * 0.56 || self.k_blue > 0.35) {
                    pal.snow
                } else if yf > h * 0.78 {
                    pal.valley
                } else if yf > h * 0.62 && hash1(xf * 13.0 + yf * 31.0) > 0.45 {
                    pal.pine
                } else {
                    pal.mtn_near
                };
                p.set(xf, yf, col, y == top);
            }
        }

        // Night valley village glowing windows far below
        if d.night > 0.18 && p.h >= 6 {
            let v_count = (d.columns / 5).clamp(2, 12);
            for i in 0..v_count {
                let fi = i as f64;
                let vx = (0.08 + hash1(fi * 41.3 + self.seed) * 0.42) * w;
                let vy = (h - 1.0 - hash1(fi * 19.7 + self.seed) * (h * 0.14).max(1.0))
                    .clamp(0.0, h - 1.0);
                let tw = 0.7 + 0.3 * (d.t * 0.05 + fi * 2.7).sin();
                if tw > 0.65 {
                    p.lamp(vx, vy, mix(pal.valley, pal.lamp_warm, d.night * tw * 0.9));
                }
            }
        }

        // Express peak cloud sea sparkles over lower slopes
        if sea_k > 0.15 {
            let sea_y = h * (0.76 - sea_k * 0.14);
            let sy0 = sea_y.floor().max(0.0) as usize;
            for y in sy0..p.h {
                let fy = clamp01((y as f64 - sea_y) / (h - sea_y).max(1.0));
                for x in 0..p.w {
                    let billow = noise1(x as f64 * 0.16 - self.cloud_x * 1.2, self.seed + 61.0);
                    if y as f64 >= sea_y + (billow - 0.5) * 2.4 {
                        let cc = if y == sy0 || billow > 0.66 {
                            pal.cloud_hi
                        } else {
                            pal.cloud
                        };
                        blend_px(p, x as f64, y as f64, cc, sea_k * (0.35 + fy * 0.45), false);
                    }
                }
            }
        }

        // 6. Intermediate steel lattice pylons + blinking red obstruction lamps
        let blink_on = (d.t * 0.085 + self.seed).sin() > 0.05;
        for (i, &(px, py)) in anchors.iter().enumerate() {
            if i == 0 || i + 1 == anchors.len() {
                continue;
            }
            let base_y = self.mountain_height(px, w, h, d.tall, true).min(h - 1.0);
            let top_i = py.floor().max(0.0) as usize;
            let bot_i = (base_y.ceil() as usize).min(p.h);
            // Crossarm beam
            p.set(px - 1.0, py, pal.steel, true);
            p.set(px, py, pal.steel, true);
            p.set(px + 1.0, py, pal.steel, true);
            // Tapered lattice legs
            for yy in top_i..bot_i {
                let f = clamp01((yy as f64 - py) / (base_y - py).max(1.0));
                let spread = if d.tall || h >= 14.0 { f * 1.4 } else { 0.0 };
                if spread > 0.65 {
                    p.set(px - spread, yy as f64, pal.steel, true);
                    p.set(px + spread, yy as f64, pal.steel, true);
                    if yy % 2 == 0 {
                        p.dot(px, yy as f64 * 2.0, pal.steel);
                    }
                } else {
                    p.set(px, yy as f64, pal.steel, true);
                }
            }
            // Blinking red aviation obstruction lamp at pylon crown
            let by = (py - 1.0).max(0.0);
            if blink_on {
                p.lamp(px, by, pal.beacon_red);
            } else {
                p.set(px, by, 0x5c1818, false);
            }
        }

        // 7. Valley timber station (left) & summit glacier observatory (right)
        if let Some(&(vx, vy)) = anchors.first() {
            let sw = if w >= 40.0 { 5.0 } else { 3.0 };
            let sh = if d.tall {
                4.0
            } else {
                (h * 0.24).clamp(2.0, 4.0)
            };
            let sx = (vx - sw * 0.5).max(0.0);
            let sy = (vy - 0.5).clamp(0.0, h - 1.0);
            p.rect(sx, sy, sw, sh, pal.timber, true);
            p.rect(
                sx,
                (sy - 1.0).max(0.0),
                sw,
                1.0,
                if self.k_blue > 0.3 {
                    pal.snow
                } else {
                    pal.timber_hi
                },
                true,
            );
            // Warm station doorway lamp
            p.lamp(vx, (sy + 1.0).min(h - 1.0), pal.lamp_warm);
        }
        if let Some(&(ox, oy)) = anchors.last() {
            let sw = if w >= 40.0 { 5.0 } else { 3.0 };
            let sh = if d.tall {
                3.5
            } else {
                (h * 0.22).clamp(2.0, 3.5)
            };
            let sx = (ox - sw * 0.5).min((w - sw).max(0.0));
            let sy = (oy - 0.5).clamp(0.0, h - 1.0);
            p.rect(sx, sy, sw, sh, pal.steel, true);
            // Tiny observatory dome crown
            p.set(ox, (sy - 1.0).max(0.0), pal.snow, true);
            p.lamp(ox, (sy + 0.6).min(h - 1.0), pal.lamp_warm);
        }

        // 8. Sagging braille catenary steel cable (upper track + lower return rope)
        let steps = (d.columns * 2).clamp(16, 120);
        let mut prev = Self::catenary_at(&anchors, 0.0, 1.0);
        let mut prev_low = Self::catenary_at(&anchors, 0.0, 1.18);
        for i in 1..=steps {
            let u = i as f64 / steps as f64;
            let cur = Self::catenary_at(&anchors, u, 1.0);
            let cur_low = Self::catenary_at(&anchors, u, 1.18);
            dot_line(p, prev.0, prev.1 * 2.0, cur.0, cur.1 * 2.0, pal.cable);
            if h >= 12.0 {
                dot_line(
                    p,
                    prev_low.0,
                    prev_low.1 * 2.0 + 1.0,
                    cur_low.0,
                    cur_low.1 * 2.0 + 1.0,
                    mix(pal.sky_bot, pal.cable, 0.55),
                );
            }
            prev = cur;
            prev_low = cur_low;
        }

        // 9. Counterweight twin cabin gliding opposite on the return cable
        let twin_u = 1.0 - self.pos_u;
        let (tx, ty) = Self::catenary_at(&anchors, twin_u, 1.16);
        let twin_glow = d.night * 0.55 + d.wait * 0.25;
        Self::draw_gondola(
            p,
            GondolaDraw {
                ax: tx,
                ay: ty,
                swing: -self.swing * 0.55,
                scale_lg: false,
                shell: pal.cabin_twin,
                shade: mix(pal.cabin_twin, 0x090c14, 0.38),
                roof: pal.roof,
                lamp: mix(0xd8b25a, pal.lamp_warm, 0.55 + d.night * 0.45),
                lit_glow: twin_glow,
                is_night: d.night > 0.35,
                beacon: None,
            },
        );

        // 10. Companion extra gondolas spaced along the haul rope (Crew)
        for m in &self.crew.mates {
            let slot_off = (m.slot as f64 + 1.0) / (self.crew.capacity as f64 + 1.0);
            let base_u = if resting(Some(m)) || self.ps.dials.at_rest() {
                slot_off * 0.84 + 0.08
            } else {
                (self.pos_u * 0.75 + slot_off).rem_euclid(0.88) + 0.06
            };
            let mu = lerp(0.03, base_u, m.here);
            let (mx, my) = Self::catenary_at(&anchors, mu, 1.06);
            let mc = companion_color(m.slot, m.seed);
            let mc = mix(mc, mix(mc, 0x101420, 0.35), d.night);
            let win = if resting(Some(m)) {
                mix(0x8a7038, pal.lamp_warm, d.night * 0.65)
            } else {
                pal.lamp_warm
            };
            let bcn = if m.waiting && beckon(m, d.t) {
                Some(0xffe060)
            } else {
                None
            };
            Self::draw_gondola(
                p,
                GondolaDraw {
                    ax: mx,
                    ay: my,
                    swing: (d.t * 0.08 + m.seed * TAU).sin() * 0.16 * (0.2 + m.busy),
                    scale_lg: false,
                    shell: mc,
                    shade: mix(mc, 0x0a0d14, 0.38),
                    roof: pal.roof,
                    lamp: win,
                    lit_glow: if resting(Some(m)) {
                        d.night * 0.2
                    } else {
                        d.night * 0.55
                    },
                    is_night: d.night > 0.35,
                    beacon: bcn,
                },
            );
            if failed(Some(m)) {
                let lift = (1.0 - m.here) * 4.0;
                p.dot(mx, my * 2.0 - 2.0 - lift, 0x767c84);
                p.dot(mx + 1.0, my * 2.0 - 3.0 - lift, 0x5c626a);
            }
        }

        // 11. Hero vintage Swiss gondola cabin
        let (hx, hy) = Self::catenary_at(&anchors, self.pos_u, 1.02);
        let hero_lg = w >= 36.0 && h >= 12.0;
        let hero_glow = clamp01(d.night * 0.92 + d.wait * 0.35 + work * 0.15);
        Self::draw_gondola(
            p,
            GondolaDraw {
                ax: hx,
                ay: hy,
                swing: self.swing,
                scale_lg: hero_lg,
                shell: pal.cabin,
                shade: pal.cabin_sh,
                roof: pal.roof,
                lamp: pal.lamp_warm,
                lit_glow: hero_glow,
                is_night: d.night > 0.35,
                beacon: None,
            },
        );

        // 12. Blowing alpine spindrift under Blue tint (or high-altitude snow glints at peak)
        if self.k_blue > 0.15 || work > 0.78 {
            let eff = self.k_blue.max((work - 0.78) * 1.4);
            let n_sp =
                ((d.columns * d.rows) as f64 * (0.18 + eff * 0.45)).clamp(4.0, 70.0) as usize;
            let dw_f = p.dw.max(1) as f64;
            let dh_f = p.dh.max(1) as f64;
            for i in 0..n_sp {
                let fi = i as f64;
                let spd = 0.6 + hash1(fi * 29.0 + self.seed) * 0.7;
                let sx = (hash1(fi * 53.0 + self.seed) * dw_f - self.snow_t * spd * 1.4)
                    .rem_euclid(dw_f);
                let sy = (hash1(fi * 91.0 + self.seed) * dh_f + self.snow_t * spd * 0.42)
                    .rem_euclid(dh_f);
                p.dot(
                    sx,
                    sy,
                    if self.k_blue > 0.25 {
                        0xdaf2ff
                    } else {
                        pal.snow
                    },
                );
            }
        }

        // 13. Mountain whiteout cloudbank on Smoke tint
        if self.k_smoke > 0.05 {
            for y in 0..p.h {
                for x in 0..p.w {
                    let n = noise1(
                        x as f64 * 0.10 + self.cloud_x * 0.9 + y as f64 * 0.35,
                        self.seed + 79.0,
                    );
                    blend_px(
                        p,
                        x as f64,
                        y as f64,
                        pal.cloud,
                        self.k_smoke * (0.30 + 0.38 * n),
                        false,
                    );
                }
            }
        }
    }
}

impl Scene for Cablecar {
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
        self.cloud_x += if rest { 0.005 } else { 0.015 + work * 0.065 };
        self.snow_t += if rest { 0.12 } else { 0.35 + work * 0.95 };

        let w = (d.columns * 2) as f64;
        let spans = Self::span_count(w, d.tall);

        if rest {
            // Smoothly dock back inside the valley timber station; tiny wind sway
            self.pos_u = approach(self.pos_u, 0.04, 0.05);
            self.dir = 1.0;
            self.dwell = 0.0;
            let wind_target = (d.t * 0.045 + self.seed).sin() * 0.09;
            self.swing = approach(self.swing, wind_target, 0.12);
            self.swing_v *= 0.85;
        } else if self.dwell > 0.0 {
            self.dwell -= 1.0;
            // Gentle damped pendulum settling in station
            self.swing_v += -0.07 * self.swing;
            self.swing_v *= 0.86;
            self.swing += self.swing_v;
        } else {
            // Smooth travel with gentle station approach easing
            let edge_ease = (self.pos_u.min(1.0 - self.pos_u) * 8.0).clamp(0.32, 1.0);
            let spd = (0.0028 + work * 0.0135) * edge_ease;
            self.pos_u += self.dir * spd;
            if self.pos_u >= 0.95 {
                self.pos_u = 0.95;
                self.dir = -1.0;
                self.dwell = (18.0 - work * 12.0).max(4.0);
                self.swing_v += 0.14;
            } else if self.pos_u <= 0.05 {
                self.pos_u = 0.05;
                self.dir = 1.0;
                self.dwell = (18.0 - work * 12.0).max(4.0);
                self.swing_v -= 0.14;
            }
            let cur_span =
                ((self.pos_u * spans as f64).floor() as usize).min(spans.saturating_sub(1));
            if cur_span != self.last_span {
                // Realistic pendulum impulse as gondola rolls over a pylon crest!
                self.swing_v += self.dir * (0.12 + work * 0.16);
                self.last_span = cur_span;
            }
            // Damped harmonic pendulum + slight wind push
            let breeze = (d.t * 0.09 + self.seed).sin() * (0.012 + work * 0.018);
            self.swing_v += -0.055 * self.swing + breeze;
            self.swing_v *= 0.91;
            self.swing = (self.swing + self.swing_v).clamp(-0.95, 0.95);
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
