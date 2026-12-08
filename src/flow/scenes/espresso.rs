//! Espresso: cutaway classic Italian La Marzocco cafe bar. Sits pre-warmed
//! with a standby LED and whisper-thin steam curl at idle; climbs to 9 bar
//! pulling glossy tiger-striped double shots with thick golden crema and
//! billowing microfoam steam clouds at peak load.

use std::f64::consts::{PI, TAU};

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, finished, resting, Crew};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, clamp01, hash1, mix};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, apply_tints, blend_px, companion_color, custom_def, dot_line, dot_ring, ease_tint,
    hero_tint, lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("espresso", 45.0, |seed| Box::new(Espresso::new(seed)));

#[derive(Clone, Debug)]
struct Wisp {
    /// Normalized offset around steam emitter (x in -0.5..1.5, y in 0..1 from bottom up).
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    life: f64,
    dark: bool,
}

#[derive(Debug)]
struct Espresso {
    ps: PixelScene,
    seed: f64,
    rng: Rng,
    crew: Crew,
    shot_fill: f64,
    shot_phase: f64,
    pressure: f64,
    steam_t: f64,
    foam_level: f64,
    reset_hold: f64,
    k_smoke: f64,
    k_blue: f64,
    wisps: Vec<Wisp>,
}

struct Pal {
    wall_top: u32,
    wall_bot: u32,
    tile_grout: u32,
    counter: u32,
    counter_hi: u32,
    enamel: u32,
    enamel_hi: u32,
    enamel_dark: u32,
    chrome: u32,
    chrome_hi: u32,
    chrome_dark: u32,
    brass: u32,
    wood: u32,
    cup: u32,
    cup_shade: u32,
    cup_rim: u32,
    espresso: u32,
    honey: u32,
    honey_hi: u32,
    crema: u32,
    foam: u32,
    steam: u32,
    steam_dark: u32,
    lamp_warm: u32,
    led: u32,
    bean: u32,
    bean_hi: u32,
    ice: u32,
    dial_face: u32,
    dial_needle: u32,
}

impl Espresso {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 37.0 + 13.0),
            crew: Crew::new(4, 24.0, 32.0),
            shot_fill: 0.0,
            shot_phase: seed * 2.1,
            pressure: 0.0,
            steam_t: seed * 1.4,
            foam_level: 0.12,
            reset_hold: 0.0,
            k_smoke: 0.0,
            k_blue: 0.0,
            wisps: Vec::new(),
        }
    }

    fn palette(&self, d: &PixelDials) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let wall_hue = hue.map(|h| shift_hue(h, -28.0));
        let cup_hue = hue.map(|h| shift_hue(h, 24.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;

        let wall_top = mix(
            wash_tint(0xdccbb4, wall_hue, 0.66, 0.10),
            wash_tint(0x101119, wall_hue, 0.50, 0.05),
            n,
        );
        let wall_bot = mix(
            wash_tint(0xc4ae92, wall_hue, 0.64, 0.10),
            wash_tint(0x1b1922, wall_hue, 0.48, 0.05),
            n,
        );
        let tile_grout = mix(wall_top, 0x09080c, 0.22 + n * 0.20);

        let counter = mix(
            wash_tint(0x63412b, wall_hue, 0.34, 0.05),
            wash_tint(0x1f140e, wall_hue, 0.25, 0.03),
            n,
        );
        let counter_hi = mix(
            wash_tint(0x946848, wall_hue, 0.30, 0.05),
            wash_tint(0x3a2618, wall_hue, 0.24, 0.03),
            n,
        );

        let enamel_base = hero_tint(0xc93b28, hue, 0.21);
        let enamel = mix(enamel_base, mix(enamel_base, 0x160a08, 0.48), n);
        let enamel_hi = mix(
            mix(enamel_base, 0xfff0e0, 0.40),
            mix(enamel_base, 0xffd8b0, 0.18),
            n,
        );
        let enamel_dark = mix(enamel, 0x120908, 0.48);

        let chrome = mix(0xbec6cf, 0x5c6470, n * 0.72);
        let chrome_hi = mix(0xf0f4f8, 0xa8b4c4, n * 0.58);
        let chrome_dark = mix(0x68707a, 0x262b33, n * 0.72);
        let brass = mix(0xcf9b42, 0x8a6424, n * 0.55);
        let wood = mix(0x52301a, 0x26150b, n * 0.65);

        let cup_base = match cup_hue {
            Some(h) => hero_tint(0xe0cdb4, Some(h), 0.17),
            None => 0xf2e8d6,
        };
        let cup = mix(cup_base, mix(cup_base, 0x42382c, 0.46), n);
        let cup_shade = mix(cup, 0x2a1f16, 0.36);
        let cup_rim = mix(0xfffaf0, 0xc9beae, n * 0.42);

        let espresso_nat = mix(0x2e1307, 0x180a04, s * 0.6);
        let espresso = mix(espresso_nat, 0x15354a, b * 0.72);
        let honey_nat = mix(0xc8741e, 0x452b18, s * 0.65);
        let honey = mix(honey_nat, 0x3eb8e8, b * 0.84);
        let honey_hi = mix(mix(0xf7be4a, 0x705642, s * 0.65), 0xa8ecff, b * 0.85);
        let crema = mix(mix(0xe09c3e, 0x6b5848, s * 0.68), 0x8ad8f5, b * 0.78);

        let foam = mix(0xf7f1e6, 0xd4eaf7, b * 0.48);
        let steam = mix(mix(0xf0ece6, 0x8a827d, s * 0.75), 0xc8edff, b * 0.55);
        let steam_dark = mix(0x58504b, 0x3b3634, n * 0.4);

        let lamp_warm = mix(0xffcf6e, 0x7fd8ff, b * 0.45);
        let led = mix(0xff9828, 0x4ce0ff, b * 0.78);

        let at = |c: u32, sa: f64, ba: f64| apply_tints(c, s, b, 0x4f4944, sa, ba);

        Pal {
            wall_top: at(wall_top, 0.62, 0.68),
            wall_bot: at(wall_bot, 0.62, 0.68),
            tile_grout: at(tile_grout, 0.55, 0.60),
            counter: at(counter, 0.52, 0.56),
            counter_hi: at(counter_hi, 0.48, 0.52),
            enamel: at(enamel, 0.58, 0.72),
            enamel_hi: at(enamel_hi, 0.54, 0.68),
            enamel_dark: at(enamel_dark, 0.58, 0.72),
            chrome: at(chrome, 0.42, 0.45),
            chrome_hi: at(chrome_hi, 0.35, 0.35),
            chrome_dark: at(chrome_dark, 0.45, 0.48),
            brass: at(brass, 0.50, 0.52),
            wood: at(wood, 0.48, 0.48),
            cup: at(cup, 0.48, 0.58),
            cup_shade: at(cup_shade, 0.48, 0.58),
            cup_rim: at(cup_rim, 0.35, 0.35),
            espresso,
            honey,
            honey_hi,
            crema,
            foam: at(foam, 0.40, 0.25),
            steam,
            steam_dark,
            lamp_warm,
            led,
            bean: at(mix(0x4a2914, 0x26140a, n * 0.55), 0.55, 0.55),
            bean_hi: at(mix(0x7d4926, 0x462814, n * 0.55), 0.55, 0.55),
            ice: 0xbef0ff,
            dial_face: at(mix(0xf7f1e3, 0x3b2c1a, n * 0.75), 0.45, 0.45),
            dial_needle: mix(0xd93824, 0xffaa3b, n * 0.7),
        }
    }

    fn render(&self, p: &mut Painter, d: &PixelDials) {
        if p.w == 0 || p.h == 0 {
            return;
        }
        let work = work_factor(&self.ps.dials, d.level);
        let at_rest = self.ps.dials.at_rest();
        let pal = self.palette(d);
        let w = p.w as f64;
        let h = p.h as f64;

        let counter_y = if d.tall {
            (h - 5.0).max(h * 0.86)
        } else {
            (h - (h * 0.16).clamp(1.0, 3.0)).max(2.0)
        };
        let counter_py = (counter_y.floor() as usize).min(p.h);

        // Subway-tile backsplash gradient
        let tile_h = if h >= 18.0 { 4 } else { 2 };
        let tile_w = if w >= 40.0 { 8 } else { 6 };
        let wall_den = counter_py.max(1) as f64;
        for y in 0..counter_py {
            let fy = y as f64 / wall_den;
            let base = mix(pal.wall_top, pal.wall_bot, fy);
            let h_line = h >= 10.0 && y % tile_h == 0;
            let row_off = ((y / tile_h) % 2) * (tile_w / 2);
            for x in 0..p.w {
                let v_line = h >= 12.0 && (x + row_off) % tile_w == 0;
                let c = if h_line || v_line {
                    mix(base, pal.tile_grout, 0.55)
                } else {
                    base
                };
                p.set(x as f64, y as f64, c, false);
            }
        }

        // Night mode: cozy warm tungsten strip-light glow across the backsplash
        if d.night > 0.06 {
            let strip_y = if d.tall {
                h * 0.44
            } else {
                (counter_y * 0.30).max(1.0)
            };
            let orb_r = (w * 0.34).clamp(4.0, 28.0);
            soft_orb(
                p,
                w * 0.46,
                strip_y,
                orb_r,
                pal.lamp_warm,
                d.night * 0.36,
                true,
            );
            if w >= 24.0 && !d.tall {
                let sx0 = (w * 0.18).floor();
                let sw = (w * 0.56).max(4.0);
                let sy = (counter_y * 0.12).max(0.0);
                for xx in (sx0 as usize)..((sx0 + sw).ceil() as usize).min(p.w) {
                    if xx % 4 == 0 {
                        blend_px(p, xx as f64, sy, pal.lamp_warm, d.night * 0.65, false);
                    }
                }
            }
        }

        // Cafe counter bar
        if counter_py < p.h {
            p.rect(0.0, counter_py as f64, w, 1.0, pal.counter_hi, false);
            if counter_py + 1 < p.h {
                p.rect(
                    0.0,
                    (counter_py + 1) as f64,
                    w,
                    (p.h - counter_py - 1) as f64,
                    pal.counter,
                    false,
                );
            }
        }

        if d.tall {
            self.render_tall(p, d, &pal, work, at_rest, counter_y);
        } else {
            self.render_band(p, d, &pal, work, at_rest, counter_y);
        }
    }

    fn render_band(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        work: f64,
        at_rest: bool,
        counter_y: f64,
    ) {
        let w = p.w as f64;
        let h = p.h as f64;
        let compact = w < 36.0 || h < 10.0;
        let has_grinder = w >= 56.0 && h >= 10.0;
        let has_bar_cups = w >= 28.0;

        // Machine frame bounds
        let mach_w = if has_grinder {
            (w * 0.42).clamp(18.0, 48.0)
        } else if has_bar_cups {
            (w * 0.54).clamp(13.0, 38.0)
        } else {
            (w * 0.76).clamp(8.0, 24.0)
        };
        let mach_x = if has_grinder {
            w * 0.24
        } else if has_bar_cups {
            (w * 0.08).max(1.0)
        } else {
            (w - mach_w) * 0.5
        };
        let mach_top = (counter_y * 0.14).clamp(0.0, 4.0);
        let mach_h = (counter_y - mach_top).max(4.0);
        let head_h = (mach_h * 0.30).clamp(1.5, 5.5);
        let tray_h = (mach_h * 0.14).clamp(1.0, 2.5);
        let side_w = (mach_w * 0.14).clamp(1.5, 5.0);
        let alcove_x = mach_x + side_w;
        let alcove_w = (mach_w - side_w * 2.0).max(4.0);
        let alcove_y = mach_top + head_h;
        let tray_y = counter_y - tray_h;

        // Optional coffee grinder with trembling glass bean hopper on wide bands
        if has_grinder {
            let gx = (mach_x - (w * 0.16).clamp(8.0, 18.0)).max(2.0);
            let gw = (w * 0.10).clamp(5.0, 12.0);
            let g_body_h = (mach_h * 0.55).max(3.0);
            let g_body_y = counter_y - g_body_h;
            p.rect(gx, g_body_y, gw, g_body_h, pal.enamel_dark, true);
            p.rect(
                gx + 1.0,
                g_body_y,
                (gw - 2.0).max(1.0),
                g_body_h,
                pal.enamel,
                true,
            );
            p.rect(gx + 1.0, g_body_y, 1.0, g_body_h, pal.enamel_hi, true);
            // Glass hopper tapered upward
            let hop_h = (mach_h * 0.34).clamp(2.0, 6.0);
            let hop_y = (g_body_y - hop_h).max(0.0);
            for yy in 0..(hop_h.ceil() as usize) {
                let f = yy as f64 / hop_h.max(1.0);
                let hw = lerp(gw * 0.62, gw * 0.30, f);
                let gcx = gx + gw * 0.5;
                let py = hop_y + yy as f64;
                let jitter = if !at_rest && work > 0.1 {
                    ((d.t * 1.9 + yy as f64 * 3.1).sin() * work * 0.45).round()
                } else {
                    0.0
                };
                p.rect(gcx - hw, py, hw * 2.0, 1.0, pal.chrome_dark, false);
                if f > 0.25 {
                    let bc = if ((yy as i32 + jitter as i32) & 1) == 0 {
                        pal.bean
                    } else {
                        pal.bean_hi
                    };
                    p.rect(gcx - hw + 0.6, py, (hw * 2.0 - 1.2).max(1.0), 1.0, bc, true);
                }
            }
            // Hopper lid
            p.rect(gx - 0.5, hop_y, gw + 1.0, 1.0, pal.chrome_hi, true);
            // Tiny grinder chute
            p.rect(
                gx + gw,
                g_body_y + g_body_h * 0.35,
                1.5,
                1.0,
                pal.chrome,
                true,
            );
        }

        // Back stainless steel splash inside cutaway machine alcove
        let alc_bg = mix(pal.chrome_dark, pal.wall_bot, 0.28);
        p.rect(
            alcove_x,
            alcove_y,
            alcove_w,
            (tray_y - alcove_y).max(1.0),
            alc_bg,
            false,
        );

        // Night backlit amber glow inside cutaway alcove
        if d.night > 0.08 {
            soft_orb(
                p,
                alcove_x + alcove_w * 0.5,
                lerp(alcove_y, tray_y, 0.58),
                (alcove_w * 0.62).max(3.0),
                pal.lamp_warm,
                d.night * (0.42 + work * 0.24),
                true,
            );
        }

        // La Marzocco enamel side columns & top crown (hero_tint!)
        p.rect(mach_x, mach_top, mach_w, head_h, pal.enamel, true);
        p.rect(mach_x, mach_top, mach_w, 1.0, pal.enamel_hi, true);
        p.rect(
            mach_x,
            alcove_y,
            side_w,
            (counter_y - alcove_y).max(1.0),
            pal.enamel,
            true,
        );
        p.rect(
            mach_x,
            alcove_y,
            1.0,
            (counter_y - alcove_y).max(1.0),
            pal.enamel_hi,
            true,
        );
        p.rect(
            mach_x + mach_w - side_w,
            alcove_y,
            side_w,
            (counter_y - alcove_y).max(1.0),
            pal.enamel_dark,
            true,
        );
        if side_w >= 2.5 {
            p.rect(
                mach_x + mach_w - side_w,
                alcove_y,
                side_w - 1.0,
                (counter_y - alcove_y).max(1.0),
                pal.enamel,
                true,
            );
        }

        // Chrome cup-warmer rail across machine roof
        if mach_top >= 1.0 {
            dot_line(
                p,
                mach_x + 1.0,
                (mach_top * 2.0 - 1.0).max(0.0),
                mach_x + mach_w - 1.0,
                (mach_top * 2.0 - 1.0).max(0.0),
                pal.chrome_hi,
            );
        }

        // Brushed chrome drip tray & slotted grate
        p.rect(alcove_x, tray_y, alcove_w, tray_h, pal.chrome, true);
        for gx in (alcove_x as usize)..((alcove_x + alcove_w) as usize).min(p.w) {
            if gx % 2 == 0 {
                p.set(gx as f64, tray_y, pal.chrome_dark, true);
            }
        }

        // Standby / power LED lamp (exempt from waiting sepia!)
        let breath = 0.58 + 0.42 * (d.t * 0.08 + self.seed).sin();
        let led_col = if at_rest {
            mix(0x5c2e08, pal.led, 0.45 + 0.45 * breath)
        } else {
            mix(pal.led, 0xfff5d6, 0.25 + work * 0.35)
        };
        p.lamp(
            mach_x + (side_w * 0.5).max(0.5),
            mach_top + (head_h * 0.5).min(head_h - 0.5),
            led_col,
        );

        // Pressure gauge on head (climbs smoothly to 9 bar when working!)
        let gauge_cx = mach_x + mach_w - side_w - (if compact { 1.5 } else { 3.0 });
        let gauge_cy = mach_top + head_h * 0.52;
        if !compact && head_h >= 2.5 && alcove_w >= 10.0 {
            let gr = (head_h * 0.72).clamp(1.6, 3.0);
            p.rect(
                gauge_cx - 1.2,
                gauge_cy - 0.7,
                2.4,
                1.4,
                pal.dial_face,
                true,
            );
            dot_ring(p, gauge_cx, gauge_cy * 2.0, gr, pal.chrome_hi);
            let ang = lerp(PI * 0.85, -PI * 0.18, self.pressure);
            dot_line(
                p,
                gauge_cx,
                gauge_cy * 2.0,
                gauge_cx + ang.cos() * (gr - 0.4),
                gauge_cy * 2.0 - ang.sin() * (gr - 0.4),
                pal.dial_needle,
            );
        } else if head_h >= 1.5 {
            // Tiny glowing pressure bar pill on compact boxes
            let bar_col = mix(pal.chrome_dark, pal.dial_needle, self.pressure);
            p.set(gauge_cx, gauge_cy, bar_col, true);
        }

        // Dual shots at peak load (level 8-10) when wide enough, else rich single group
        let twin = !at_rest && work > 0.70 && alcove_w >= 12.0;
        let group_cx = alcove_x + alcove_w * 0.48;
        let spout_y = alcove_y + (if compact { 1.0 } else { 1.8 });

        // Chrome group head & brass/walnut portafilter
        let pf_w = if twin {
            (alcove_w * 0.58).clamp(6.0, 16.0)
        } else {
            (alcove_w * 0.42).clamp(4.0, 11.0)
        };
        p.rect(
            group_cx - pf_w * 0.5,
            alcove_y,
            pf_w,
            (spout_y - alcove_y).max(1.0),
            pal.chrome_hi,
            true,
        );
        p.rect(
            group_cx - pf_w * 0.42,
            spout_y - 0.5,
            pf_w * 0.84,
            1.0,
            pal.brass,
            true,
        );
        // Portafilter wood handle sticking left/forward
        let h_len = (alcove_w * 0.22).clamp(1.5, 4.5);
        dot_line(
            p,
            group_cx - pf_w * 0.42,
            spout_y * 2.0,
            (group_cx - pf_w * 0.42 - h_len).max(alcove_x),
            spout_y * 2.0 + 0.8,
            pal.wood,
        );

        // Ceramic cup(s) sitting on drip grate + extraction pull
        let cup_h = ((tray_y - spout_y) * 0.56).clamp(1.6, 5.2);
        let cup_w = if twin {
            (alcove_w * 0.29).clamp(3.0, 8.0)
        } else {
            (alcove_w * 0.38).clamp(3.6, 10.0)
        };

        let cup_centers: [f64; 2] = if twin {
            [group_cx - cup_w * 0.62, group_cx + cup_w * 0.62]
        } else {
            [group_cx, group_cx]
        };
        let n_cups = if twin { 2 } else { 1 };

        for ci in 0..n_cups {
            let cx = cup_centers[ci];
            let cup_top = (tray_y - cup_h).max(spout_y + 0.8);
            let fill = if at_rest {
                0.0
            } else if ci == 0 {
                self.shot_fill
            } else {
                (self.shot_fill + 0.22) % 1.0
            };

            // Extraction stream (tiger-striped golden honey, or icy cyan drip on Blue)
            if !at_rest && self.reset_hold <= 0.0 {
                let sy0 = spout_y * 2.0;
                let liq_y = lerp(tray_y - 0.4, cup_top + 0.5, fill) * 2.0;
                if self.k_blue > 0.45 {
                    // Cold-brew rhythmic crystal drip beads
                    for k in 0..3 {
                        let prog =
                            (self.shot_phase * 0.35 + k as f64 * 0.33 + ci as f64 * 0.17) % 1.0;
                        let dy = lerp(sy0, liq_y, prog * prog);
                        p.dot(cx, dy, if k % 2 == 0 { pal.honey_hi } else { pal.honey });
                    }
                } else {
                    let steps = (liq_y - sy0).max(1.0).ceil() as usize;
                    for si in 0..=steps {
                        let f = si as f64 / steps.max(1) as f64;
                        let dy = lerp(sy0, liq_y, f);
                        let tiger = ((f * 9.0 - self.shot_phase * 1.4 + ci as f64) * PI).sin();
                        let col = if tiger > 0.35 {
                            pal.honey_hi
                        } else if tiger > -0.35 {
                            pal.honey
                        } else {
                            pal.espresso
                        };
                        let wobble = if self.k_smoke > 0.35 {
                            (hash1((dy + d.t * 3.0).floor()) - 0.5) * 1.2 * self.k_smoke
                        } else {
                            0.0
                        };
                        p.dot(cx + wobble, dy, col);
                        if work > 0.45 && si % 2 == 0 {
                            blend_px(p, cx, dy * 0.5, col, 0.55, true);
                        }
                    }
                }
            }

            // Draw pre-warmed ceramic cup / cutaway backlit glass
            self.draw_cup(
                p,
                pal,
                cx,
                cup_top,
                cup_w,
                cup_h,
                fill,
                pal.cup,
                d.night > 0.35,
            );

            // Idle: one slow rising whisper-thin braille steam curl above warm empty cup
            if at_rest && ci == 0 {
                let base_dy = cup_top * 2.0 - 0.8;
                let curl_h = ((cup_top - spout_y) * 1.5).clamp(2.5, 6.0);
                let steps = curl_h.ceil() as usize;
                for si in 0..=steps {
                    let f = si as f64 / steps.max(1) as f64;
                    let sx = cx + (f * 3.4 - self.steam_t * 0.9 + self.seed).sin() * 0.85;
                    let sy = base_dy - f * curl_h;
                    let sc = mix(alc_bg, pal.steam, (1.0 - f) * 0.58);
                    p.dot(sx, sy, sc);
                }
            }
        }

        // Angled stainless steam wand & frothing milk pitcher on right side of machine
        let wand_x0 = mach_x + mach_w;
        let wand_y0 = alcove_y + 0.8;
        let pitcher_w = (mach_w * 0.22).clamp(3.0, 6.5);
        let pitcher_h = (cup_h * 1.12).clamp(2.0, 6.0);
        let pitcher_cx = wand_x0 + pitcher_w * 0.65 + 0.5;
        let has_pitcher = pitcher_cx + pitcher_w * 0.6 < w - 1.0;

        if has_pitcher {
            let p_top = (counter_y - pitcher_h).max(wand_y0 + 0.5);
            dot_line(
                p,
                wand_x0 - 0.5,
                wand_y0 * 2.0,
                pitcher_cx - 0.4,
                (p_top + 0.8) * 2.0,
                pal.chrome_hi,
            );
            // Brushed steel pitcher body
            p.rect(
                pitcher_cx - pitcher_w * 0.5,
                p_top,
                pitcher_w,
                pitcher_h,
                pal.chrome,
                true,
            );
            p.rect(
                pitcher_cx - pitcher_w * 0.5,
                p_top,
                1.0,
                pitcher_h,
                pal.chrome_hi,
                true,
            );
            p.rect(
                pitcher_cx + pitcher_w * 0.5 - 1.0,
                p_top,
                1.0,
                pitcher_h,
                pal.chrome_dark,
                true,
            );
            // Swelling swirling microfoam crown when working
            if !at_rest && self.foam_level > 0.18 {
                let crown = ((self.foam_level - 0.15) * 1.8).clamp(0.4, 1.6);
                let swirl = (self.steam_t * 2.4).sin() * 0.4;
                p.rect(
                    pitcher_cx - pitcher_w * 0.44,
                    (p_top - crown * 0.5).max(0.0),
                    (pitcher_w * 0.88).max(1.0),
                    crown.max(0.8),
                    pal.foam,
                    true,
                );
                p.dot(
                    pitcher_cx + swirl,
                    (p_top - crown * 0.6).max(0.0) * 2.0,
                    pal.cup_rim,
                );
            }
        }

        // Rising steam / scorched smoke wisps billowing across the bar
        let emit_x = if has_pitcher { pitcher_cx } else { group_cx };
        for ws in &self.wisps {
            let wx = emit_x + ws.x * (w * 0.30).clamp(6.0, 26.0);
            let wy = (counter_y - pitcher_h * 0.8 - ws.y * (counter_y * 0.92)) * 2.0;
            if wy < 0.0 || wy >= p.dh as f64 || wx < 0.0 || wx >= p.dw as f64 {
                continue;
            }
            let base_c = if ws.dark { pal.steam_dark } else { pal.steam };
            let col = mix(pal.wall_top, base_c, clamp01(ws.life * 1.45));
            p.dot(wx, wy, col);
            if work > 0.72 && ws.life > 0.38 {
                blend_px(p, wx, wy * 0.5, base_c, ws.life * 0.24, false);
            }
        }

        // Companions: extra demitasse cups queued along the bar counter right of the pitcher
        if has_bar_cups {
            let row_start = if has_pitcher {
                pitcher_cx + pitcher_w * 0.75 + 1.5
            } else {
                mach_x + mach_w + 1.5
            };
            let avail = w - row_start - 1.0;
            if avail >= 4.0 {
                let slot_step = (avail / 4.0).clamp(2.5, 9.0);
                let cw = (slot_step * 0.72).clamp(2.0, 5.0);
                let ch = (cup_h * 0.76).clamp(1.5, 3.6);
                for m in &self.crew.mates {
                    let cx = row_start + (m.slot as f64 + 0.5) * slot_step;
                    if cx + cw * 0.5 > w {
                        continue;
                    }
                    let lift = (1.0 - m.here) * 2.5;
                    let ctop = (counter_y - ch + lift).min(counter_y - 0.5);
                    let glaze = companion_color(m.slot, m.seed);
                    let m_fill = if resting(Some(m)) {
                        0.15
                    } else if finished(Some(m)) {
                        0.95
                    } else {
                        ((m.age * 0.015 + m.seed) % 0.85) + 0.12
                    };
                    self.draw_cup(
                        p,
                        pal,
                        cx,
                        ctop,
                        cw,
                        (ch - lift).max(1.0),
                        m_fill,
                        glaze,
                        false,
                    );
                    // Active tiny steam dot
                    if m.busy > 0.5 && !m.leaving {
                        let sy = (ctop - 0.6 - ((d.t * 0.18 + m.seed * 7.0) % 2.0)) * 2.0;
                        p.dot(cx + (d.t * 0.2 + m.slot as f64).sin() * 0.5, sy, pal.steam);
                    }
                    // Waiting: pulsing coaster lamp!
                    if m.waiting && beckon(m, d.t) {
                        p.lamp(cx, (counter_y - 0.2).max(0.0), pal.lamp_warm);
                    }
                    // Finished: bright crema gleam rising
                    if finished(Some(m)) {
                        p.dot(
                            cx,
                            (ctop * 2.0 - (1.0 - m.here) * 4.0).max(0.0),
                            pal.honey_hi,
                        );
                    }
                    // Failed: scorched puff
                    if failed(Some(m)) {
                        p.dot(cx, (ctop * 2.0 - 2.0).max(0.0), pal.steam_dark);
                        p.dot(cx + 0.9, (ctop * 2.0 - 3.2).max(0.0), pal.steam_dark);
                    }
                }
            }
        }
    }

    fn render_tall(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        work: f64,
        at_rest: bool,
        counter_y: f64,
    ) {
        let w = p.w as f64;
        let h = p.h as f64;
        let cx = w * 0.5;

        // Vertical cutaway: hopper -> enamel group head -> portafilter -> long honey pull -> glass
        let hop_top = (h * 0.05).max(1.0);
        let hop_bot = (h * 0.20).max(hop_top + 4.0);
        let hop_hw = (w * 0.30).clamp(4.0, 14.0);
        p.rect(
            cx - hop_hw - 1.0,
            hop_top,
            hop_hw * 2.0 + 2.0,
            1.5,
            pal.chrome_hi,
            true,
        );
        let hop_rows = (hop_bot - hop_top - 1.5).max(2.0).ceil() as usize;
        for ry in 0..hop_rows {
            let f = ry as f64 / hop_rows.max(1) as f64;
            let hw = lerp(hop_hw, hop_hw * 0.36, f);
            let py = hop_top + 1.5 + ry as f64;
            p.rect(cx - hw, py, hw * 2.0, 1.0, pal.chrome_dark, false);
            if f > 0.16 {
                let bx0 = (cx - hw + 1.0).max(0.0) as usize;
                let bx1 = ((cx + hw - 1.0).max(0.0).ceil() as usize).min(p.w);
                for bx in bx0..bx1 {
                    let hval = hash1(
                        bx as f64 * 13.0
                            + ry as f64 * 29.0
                            + if at_rest {
                                0.0
                            } else {
                                (d.t * 0.4 * work).floor()
                            },
                    );
                    p.set(
                        bx as f64,
                        py,
                        if hval > 0.45 { pal.bean } else { pal.bean_hi },
                        true,
                    );
                }
            }
        }

        // Enamel machine head block with large round pressure dial
        let head_y = hop_bot;
        let head_h = (h * 0.16).clamp(5.0, 16.0);
        let head_w = (w * 0.78).clamp(4.0, (w - 4.0).max(4.0));
        let hx = cx - head_w * 0.5;
        p.rect(hx, head_y, head_w, head_h, pal.enamel, true);
        p.rect(hx, head_y, head_w, 1.5, pal.enamel_hi, true);
        p.rect(
            hx,
            head_y + head_h - 1.0,
            head_w,
            1.0,
            pal.enamel_dark,
            true,
        );

        // Standby LED
        let breath = 0.55 + 0.45 * (d.t * 0.08 + self.seed).sin();
        p.lamp(
            hx + 2.5,
            head_y + head_h * 0.45,
            if at_rest {
                mix(0x5c2e08, pal.led, 0.45 + 0.45 * breath)
            } else {
                pal.led
            },
        );

        // Large centered braille pressure gauge
        let gr = (head_h * 0.65).clamp(2.5, 6.0);
        let gcy = head_y + head_h * 0.52;
        let gx_rx = gr * 0.9;
        let gy_ry = gr * 0.45;
        let gy0 = (gcy - gy_ry).max(0.0) as usize;
        let gy1 = ((gcy + gy_ry).max(0.0) as usize).min(p.h.saturating_sub(1));
        let gx0 = (cx - gx_rx).max(0.0) as usize;
        let gx1 = ((cx + gx_rx).max(0.0) as usize).min(p.w.saturating_sub(1));
        for yy in gy0..=gy1 {
            for xx in gx0..=gx1 {
                let dx = (xx as f64 - cx) / gx_rx.max(0.5);
                let dy = (yy as f64 - gcy) / gy_ry.max(0.5);
                if dx * dx + dy * dy <= 1.0 {
                    p.set(xx as f64, yy as f64, pal.dial_face, true);
                }
            }
        }
        dot_ring(p, cx, gcy * 2.0, gr, pal.chrome_hi);
        let ang = lerp(PI * 0.85, -PI * 0.18, self.pressure);
        dot_line(
            p,
            cx,
            gcy * 2.0,
            cx + ang.cos() * (gr - 0.6),
            gcy * 2.0 - ang.sin() * (gr - 0.6),
            pal.dial_needle,
        );

        // Portafilter & heavy basket
        let pf_y = head_y + head_h;
        let pf_w = (head_w * 0.54).clamp(6.0, 20.0);
        p.rect(cx - pf_w * 0.5, pf_y, pf_w, 2.5, pal.chrome, true);
        p.rect(
            cx - pf_w * 0.42,
            pf_y + 2.0,
            pf_w * 0.84,
            1.5,
            pal.brass,
            true,
        );
        p.rect(
            cx + pf_w * 0.45,
            pf_y + 1.0,
            (w - (cx + pf_w * 0.45) - 2.0).max(2.0),
            1.5,
            pal.wood,
            true,
        );
        let spout_y = pf_y + 3.8;

        // Tall layered crema glass sitting above the counter drip tray
        let tray_y = counter_y - 2.0;
        p.rect(hx, tray_y, head_w, 2.0, pal.chrome, true);
        for gx in (hx as usize)..((hx + head_w) as usize).min(p.w) {
            if gx % 2 == 0 {
                p.set(gx as f64, tray_y, pal.chrome_dark, true);
            }
        }

        let glass_h = (h * 0.22).clamp(6.0, (tray_y - spout_y - 6.0).max(6.0));
        let glass_w = (w * 0.46).clamp(8.0, 22.0);
        let glass_top = (tray_y - glass_h).max(spout_y + 4.0);

        if d.night > 0.06 {
            soft_orb(
                p,
                cx,
                glass_top + glass_h * 0.45,
                glass_w * 0.95,
                pal.lamp_warm,
                d.night * (0.45 + work * 0.25),
                true,
            );
        }

        // Long dramatic tiger-striped honey extraction pull (twin spouts at peak)
        let twin = !at_rest && work > 0.72;
        let spouts: [f64; 2] = if twin { [cx - 2.6, cx + 2.6] } else { [cx, cx] };
        let fill = if at_rest { 0.0 } else { self.shot_fill };
        let liq_top_y = lerp(tray_y - 1.0, glass_top + 1.0, fill);

        if !at_rest && self.reset_hold <= 0.0 {
            let ns = if twin { 2 } else { 1 };
            for si in 0..ns {
                let sx = spouts[si];
                let y0 = spout_y * 2.0;
                let y1 = liq_top_y * 2.0;
                let steps = (y1 - y0).max(2.0).ceil() as usize;
                for k in 0..=steps {
                    let f = k as f64 / steps.max(1) as f64;
                    let dy = lerp(y0, y1, f);
                    if self.k_blue > 0.45 {
                        let bead = ((f * 4.0 - self.shot_phase * 0.45) % 1.0 + 1.0) % 1.0;
                        if bead < 0.22 {
                            p.dot(sx, dy, pal.honey_hi);
                            p.set(sx, dy * 0.5, pal.honey, true);
                        }
                    } else {
                        let stripe = ((f * 14.0 - self.shot_phase * 1.5 + si as f64) * PI).sin();
                        let col = if stripe > 0.3 {
                            pal.honey_hi
                        } else if stripe > -0.35 {
                            pal.honey
                        } else {
                            pal.espresso
                        };
                        let sw = if f < 0.15 { 1.4 } else { 0.9 + work * 0.4 };
                        p.dot(sx, dy, col);
                        if sw > 1.0 {
                            p.set(sx, dy * 0.5, col, true);
                        }
                    }
                }
            }
        } else if at_rest {
            // Whisper-thin rising steam curl in center shaft
            let base_dy = glass_top * 2.0 - 1.5;
            let ch = ((glass_top - spout_y) * 1.1).clamp(6.0, 22.0);
            let steps = ch.ceil() as usize;
            for k in 0..=steps {
                let f = k as f64 / steps.max(1) as f64;
                let sx = cx + (f * 5.2 - self.steam_t * 0.8 + self.seed).sin() * 1.8;
                let sy = base_dy - f * ch;
                p.dot(sx, sy, mix(pal.wall_bot, pal.steam, (1.0 - f) * 0.62));
            }
        }

        // Layered glass body (espresso base + caramel heart + thick golden crema cap)
        self.draw_cup(p, pal, cx, glass_top, glass_w, glass_h, fill, pal.cup, true);

        // Steam wisps curling around the extraction column
        for ws in &self.wisps {
            let wx = cx + ws.x * (w * 0.42);
            let wy = (glass_top - ws.y * (glass_top - spout_y + 8.0)) * 2.0;
            let col = mix(
                pal.wall_bot,
                if ws.dark { pal.steam_dark } else { pal.steam },
                clamp01(ws.life * 1.5),
            );
            p.dot(wx, wy, col);
        }

        // Companion demitasse cups on the bottom counter strip
        let shelf_y = (counter_y + 4.0).min(h - 0.5);
        let step_x = (w - 4.0).max(4.0) / 4.0;
        for m in &self.crew.mates {
            let mcx = 2.0 + (m.slot as f64 + 0.5) * step_x;
            let glaze = companion_color(m.slot, m.seed);
            let mf = if resting(Some(m)) { 0.15 } else { 0.78 };
            self.draw_cup(
                p,
                pal,
                mcx,
                (shelf_y - 2.6).max(counter_y),
                (step_x * 0.65).clamp(2.5, 6.0),
                2.6,
                mf * m.here,
                glaze,
                false,
            );
            if m.waiting && beckon(m, d.t) {
                p.lamp(mcx, (shelf_y - 0.3).max(0.0), pal.lamp_warm);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_cup(
        &self,
        p: &mut Painter,
        pal: &Pal,
        cx: f64,
        top_y: f64,
        cw: f64,
        ch: f64,
        fill: f64,
        glaze: u32,
        glass_cutaway: bool,
    ) {
        let rows = ch.ceil().max(1.0) as usize;
        let fill_k = clamp01(fill);
        let fill_rows = (ch * fill_k).max(0.0);
        let shade = mix(glaze, 0x1a120c, 0.36);
        for ry in 0..rows {
            let f = ry as f64 / rows.max(1) as f64;
            let taper = lerp(1.0, 0.76, f * f);
            let hw = (cw * 0.5 * taper).max(0.8);
            let py = top_y + ry as f64;
            let from_bot = ch - ry as f64;
            let x0 = cx - hw;
            let span = (hw * 2.0).max(1.5);
            if glass_cutaway && span >= 3.2 {
                // Translucent cutaway glass showing dark espresso + honey heart + golden crema!
                p.set(x0, py, pal.cup_rim, true);
                p.set(x0 + span - 1.0, py, pal.chrome, true);
                if from_bot <= fill_rows && fill_k > 0.04 {
                    let depth = (fill_rows - from_bot) / fill_rows.max(0.5);
                    let lc = if depth < 0.24 {
                        pal.crema
                    } else if depth < 0.55 {
                        mix(pal.honey, pal.espresso, (depth - 0.24) / 0.31)
                    } else {
                        pal.espresso
                    };
                    p.rect(x0 + 1.0, py, (span - 2.0).max(1.0), 1.0, lc, true);
                    if self.k_blue > 0.45 && depth < 0.48 && ry % 2 == 0 {
                        p.set(cx - hw * 0.28, py, pal.ice, true);
                    }
                }
            } else {
                p.rect(x0, py, span, 1.0, glaze, true);
                if span >= 3.0 {
                    p.set(x0 + span - 1.0, py, shade, true);
                }
                if ry == 0 {
                    if fill_k > 0.15 {
                        let inner_w = (span - 1.4).max(1.0);
                        p.rect(cx - inner_w * 0.5, py, inner_w, 1.0, pal.crema, true);
                    } else {
                        p.rect(x0, py, span, 1.0, pal.cup_rim, true);
                    }
                } else if fill_k > 0.55 && ry == 1 && span >= 4.0 {
                    p.set(x0 + 1.0, py, mix(glaze, pal.cup_rim, 0.42), true);
                }
            }
        }
        // Subtle saucer rim line & tiny ear handle on larger cups
        if cw >= 4.5 && ch >= 2.2 {
            let hx = cx + cw * 0.52;
            p.dot(hx, (top_y + ch * 0.35) * 2.0, pal.cup_rim);
            p.dot(hx, (top_y + ch * 0.62) * 2.0, shade);
        }
        if cw >= 3.6 {
            let sw = cw * 0.92;
            p.rect(
                cx - sw * 0.5,
                top_y + ch - 0.2,
                sw,
                0.6,
                pal.cup_shade,
                false,
            );
        }
    }
}

impl Scene for Espresso {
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

        self.pressure = approach(
            self.pressure,
            if at_rest { 0.0 } else { 0.28 + work * 0.72 },
            0.08,
        );
        self.foam_level = approach(
            self.foam_level,
            if at_rest { 0.0 } else { 0.25 + work * 0.75 },
            0.06,
        );

        if at_rest {
            self.steam_t += 0.04;
            self.shot_fill = approach(self.shot_fill, 0.0, 0.06);
            self.reset_hold = 0.0;
        } else {
            self.steam_t += 0.12 + work * 0.24;
            self.shot_phase += 0.14 + work * 0.34;
            if self.reset_hold > 0.0 {
                self.reset_hold = (self.reset_hold - 1.0).max(0.0);
                if self.reset_hold <= 0.0 {
                    self.shot_fill = 0.08;
                }
            } else {
                self.shot_fill += 0.006 + work * 0.022;
                if self.shot_fill >= 0.96 {
                    self.shot_fill = 0.96;
                    self.reset_hold = lerp(18.0, 7.0, work);
                }
            }
        }

        // Spawn billowing steam wisps (or scorched dark steam on Smoke)
        let smoke_on = self.k_smoke > 0.30;
        let spawn_p = if smoke_on {
            0.55
        } else if at_rest {
            0.0
        } else {
            0.08 + work * 0.56
        };
        if self.rng.f() < spawn_p && self.wisps.len() < 36 {
            let spread = 0.04 + work * 0.16;
            self.wisps.push(Wisp {
                x: (self.rng.f() - 0.5) * 0.12,
                y: 0.0,
                vx: (self.rng.f() - 0.46) * spread * 0.08,
                vy: 0.014 + work * 0.028 + self.rng.f() * 0.014,
                life: 0.65 + self.rng.f() * 0.40,
                dark: smoke_on && self.rng.f() < 0.72,
            });
        }
        for ws in &mut self.wisps {
            ws.x += ws.vx + (ws.y * TAU + self.steam_t * 0.5).sin() * 0.004;
            ws.y += ws.vy;
            ws.life -= 0.024;
        }
        self.wisps.retain(|ws| ws.life > 0.0 && ws.y <= 1.15);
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
