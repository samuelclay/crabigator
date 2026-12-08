//! Hourglass: an ornate minimalist brass-and-glass hourglass with real angle-of-repose
//! piling/slumping sand avalanches and a smooth 180-degree flip animation when the
//! upper bulb drains. Settled quiet sand pyramid at idle with zero falling grains;
//! nebula stardust glow in night mode; trio of angled gallery hourglasses on wide bands.

use std::f64::consts::{PI, TAU};

use crate::flow::cells::Cells;
use crate::flow::crew::{beckon, failed, finished, resting, Crew};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{clamp01, hash1, mix, noise1, smooth, smoothstep};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, apply_tints, blend_px, companion_color, custom_def, dot_ring, ease_tint, hero_tint,
    lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("hourglass", 72.0, |seed| Box::new(Hourglass::new(seed)));

const BINS: usize = 33;
const CENTER: usize = BINS / 2;

#[derive(Debug)]
struct Hourglass {
    ps: PixelScene,
    seed: f64,
    crew: Crew,
    /// Upper bulb sand heightfield (`0.0..=1.0`, stacked upward from waist).
    top_pile: [f64; BINS],
    /// Lower bulb sand heightfield (`0.0..=1.0`, stacked upward from bottom cap).
    bot_pile: [f64; BINS],
    /// Whether the hourglass is currently executing a smooth 180-degree flip.
    flipping: bool,
    /// Flip progress `0.0..=1.0`.
    flip_p: f64,
    /// Whether a visible sand stream is currently falling through the waist.
    streaming: bool,
    /// Slow glass specular glint & stardust orbit clock.
    glint_t: f64,
    /// Grain fall scroll clock.
    pour_t: f64,
    /// Phase offset clock for flanking gallery hourglasses in wide band mode.
    trio_t: f64,
    k_smoke: f64,
    k_blue: f64,
}

struct Pal {
    bg_top: u32,
    bg_bot: u32,
    plinth: u32,
    brass: u32,
    brass_hi: u32,
    brass_dark: u32,
    glass_rim: u32,
    glass_hi: u32,
    glass_tint: u32,
    sand: u32,
    sand_hi: u32,
    sand_dark: u32,
    glow: u32,
    sparkle: u32,
    frost: u32,
    fog: u32,
}

/// Blown-glass double-bulb normalized half-width for `vn = |v| / bulb_h` in `0..=1`.
#[inline]
fn bulb_half_w(vn: f64) -> f64 {
    let s = smoothstep(0.0, 0.84, clamp01(vn));
    lerp(0.12, 1.0, s.powf(0.70))
}

fn settled_pyramid(mass: f64) -> [f64; BINS] {
    let mut out = [0.0; BINS];
    let peak = (mass * 0.92).clamp(0.0, 0.88);
    for (i, slot) in out.iter_mut().enumerate() {
        let d = (i as f64 - CENTER as f64).abs() / CENTER as f64;
        *slot = (peak * (1.0 - d * 0.68)).max(0.0);
    }
    out
}

fn upper_cone(mass: f64) -> [f64; BINS] {
    let mut out = [0.0; BINS];
    let base = (mass * 0.90).clamp(0.0, 0.86);
    for (i, slot) in out.iter_mut().enumerate() {
        let d = (i as f64 - CENTER as f64).abs() / CENTER as f64;
        // Slight inverted funnel dip near the waist drain
        let dip = (1.0 - d).powf(2.0) * 0.14 * (1.0 - mass * 0.5);
        *slot = (base - dip).max(0.0);
    }
    out
}

fn pile_mean(pile: &[f64; BINS]) -> f64 {
    pile.iter().sum::<f64>() / BINS as f64
}

fn relax_repose(pile: &mut [f64; BINS], max_slope: f64, passes: usize) {
    for _ in 0..passes {
        for i in 0..(BINS - 1) {
            let diff = pile[i] - pile[i + 1];
            if diff > max_slope {
                let move_amt = (diff - max_slope) * 0.42;
                pile[i] -= move_amt;
                pile[i + 1] += move_amt;
            } else if -diff > max_slope {
                let move_amt = (-diff - max_slope) * 0.42;
                pile[i] += move_amt;
                pile[i + 1] -= move_amt;
            }
        }
    }
}

fn sample_pile(pile: &[f64; BINS], un: f64) -> f64 {
    let f = clamp01(un * 0.5 + 0.5) * (BINS - 1) as f64;
    let i0 = (f.floor() as usize).min(BINS - 1);
    let i1 = (i0 + 1).min(BINS - 1);
    lerp(pile[i0], pile[i1], f - i0 as f64)
}

impl Hourglass {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            crew: Crew::new(4, 28.0, 32.0),
            top_pile: upper_cone(0.68),
            bot_pile: settled_pyramid(0.26),
            flipping: false,
            flip_p: 0.0,
            streaming: false,
            glint_t: seed * 1.3,
            pour_t: seed * 2.1,
            trio_t: seed * 0.7,
            k_smoke: 0.0,
            k_blue: 0.0,
        }
    }

    fn palette(&self, d: &PixelDials) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let bg_hue = hue.map(|h| shift_hue(h, 28.0));
        let glow_hue = hue.map(|h| shift_hue(h, -34.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;

        // Day = warm sunlit walnut-parchment gallery; Night = midnight nebula velvet cosmos!
        let bg_top = mix(
            wash_tint(0x3a3129, bg_hue, 0.68, 0.09),
            wash_tint(0x060817, bg_hue, 0.56, 0.07),
            n,
        );
        let bg_bot = mix(
            wash_tint(0x211b16, bg_hue, 0.66, 0.08),
            wash_tint(0x100d24, glow_hue, 0.58, 0.08),
            n,
        );
        let plinth = mix(wash_tint(0x4a3829, bg_hue, 0.52, 0.07), 0x121122, n * 0.80);

        let brass = mix(0xcfa048, 0x3b3545, n * 0.76);
        let brass_hi = mix(0xf5db8f, 0x6e6882, n * 0.70);
        let brass_dark = mix(0x75561e, 0x1a1826, n * 0.82);

        let glass_rim = mix(
            wash_tint(0xc4dae8, bg_hue, 0.42, 0.06),
            wash_tint(0x7c8eb8, glow_hue, 0.48, 0.09),
            n,
        );
        let glass_hi = mix(0xf6fbff, 0xe8f2ff, n * 0.4);
        let glass_tint = mix(
            wash_tint(0x524b44, bg_hue, 0.55, 0.07),
            wash_tint(0x13162e, bg_hue, 0.55, 0.08),
            n,
        );

        // Hero mineral sand: Sahara gold natural -> rose quartz, lapis, emerald, amethyst!
        let sand_base = hero_tint(0xeab946, hue, 0.21);
        let sand = mix(sand_base, mix(sand_base, 0xffffff, 0.16), n);
        let sand_hi = mix(sand_base, 0xfff6d8, lerp(0.42, 0.68, n));
        let sand_dark = mix(sand_base, 0x1c1208, lerp(0.42, 0.25, n));
        let glow = hero_tint(0xffdf80, glow_hue, 0.19);
        let sparkle = mix(sand_hi, 0xffffff, 0.55);

        let at = |c: u32, sa: f64, ba: f64| apply_tints(c, s, b, 0x524f4b, sa, ba);
        Pal {
            bg_top: at(bg_top, 0.74, 0.80),
            bg_bot: at(bg_bot, 0.74, 0.82),
            plinth: at(plinth, 0.74, 0.78),
            brass: at(brass, 0.72, 0.68),
            brass_hi: at(brass_hi, 0.70, 0.62),
            brass_dark: at(brass_dark, 0.74, 0.72),
            glass_rim: at(glass_rim, 0.68, 0.60),
            glass_hi: at(glass_hi, 0.65, 0.45),
            glass_tint: at(glass_tint, 0.76, 0.78),
            sand: if b > 0.35 {
                mix(at(sand, 0.86, 0.5), 0x82dcff, b * 0.75)
            } else {
                at(sand, 0.88, 0.58)
            },
            sand_hi: if b > 0.35 {
                mix(at(sand_hi, 0.82, 0.4), 0xe6f9ff, b * 0.8)
            } else {
                at(sand_hi, 0.84, 0.50)
            },
            sand_dark: if b > 0.35 {
                mix(at(sand_dark, 0.86, 0.6), 0x2f78b8, b * 0.75)
            } else {
                at(sand_dark, 0.88, 0.64)
            },
            glow: at(glow, 0.76, 0.55),
            sparkle: if b > 0.35 {
                0xeefbff
            } else {
                at(sparkle, 0.72, 0.45)
            },
            frost: 0x9ce8ff,
            fog: mix(0x706c66, 0x32343d, n * 0.6),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_hourglass(
        &self,
        p: &mut Painter,
        pal: &Pal,
        cx: f64,
        cy: f64,
        half_w: f64,
        half_h_px: f64,
        angle: f64,
        top_pile: &[f64; BINS],
        bot_pile: &[f64; BINS],
        streaming: bool,
        work: f64,
        d: &PixelDials,
        hero: bool,
    ) {
        // Work in visually-square local coords: u = dx, v = dy * 2.0
        let v_max = (half_h_px * 2.0).max(3.5);
        let cap_h = (v_max * 0.14).clamp(1.1, 2.8);
        let bulb_h = (v_max - cap_h).max(2.0);
        let show_rods = half_w >= 4.2;
        let rod_u = half_w * 0.96;
        let cap_w = half_w * 1.08;

        // Soft nebula stardust cosmic bloom inside both bulbs in Night mode (or peak!)
        let top_m = pile_mean(top_pile);
        let bot_m = pile_mean(bot_pile);
        if (d.night > 0.18 || (hero && work > 0.65)) && self.k_smoke < 0.65 {
            let ca = angle.cos();
            let sa = angle.sin();
            let glow_k = (d.night * 0.36).max(if hero { (work - 0.65) * 0.45 } else { 0.0 });
            if top_m > 0.04 {
                let gv = -bulb_h * 0.42;
                let gx = cx - gv * sa;
                let gy = cy + gv * ca * 0.5;
                soft_orb(
                    p,
                    gx,
                    gy,
                    half_w * 1.15,
                    pal.glow,
                    glow_k * clamp01(top_m * 2.2),
                    true,
                );
            }
            if bot_m > 0.04 {
                let gv = bulb_h * 0.58;
                let gx = cx - gv * sa;
                let gy = cy + gv * ca * 0.5;
                soft_orb(
                    p,
                    gx,
                    gy,
                    half_w * 1.25,
                    pal.glow,
                    glow_k * clamp01(bot_m * 2.2),
                    true,
                );
            }
        }

        // Inverse-rotated bounding box rasterizer (100% hole-free during the 180-deg flip!)
        let bound_r = (cap_w.hypot(v_max) + 1.5).ceil();
        let x0 = (cx - bound_r).floor().max(0.0) as usize;
        let x1 = ((cx + bound_r).ceil() as usize).min(p.w);
        let y0 = (cy - bound_r * 0.5 - 1.0).floor().max(0.0) as usize;
        let y1 = ((cy + bound_r * 0.5 + 1.0).ceil() as usize).min(p.h);
        let ca = angle.cos();
        let sa = angle.sin();
        let glint_vn = (self.glint_t * 0.36).sin() * 0.5 + 0.5;

        for y in y0..y1 {
            let dy_sq = (y as f64 - cy) * 2.0;
            for x in x0..x1 {
                let dx = x as f64 - cx;
                // Inverse rotation from screen space into hourglass frame (u, v)
                let u = dx * ca + dy_sq * sa;
                let v = -dx * sa + dy_sq * ca;
                let au = u.abs();
                let av = v.abs();
                if av > v_max + 0.4 || au > cap_w + 0.4 {
                    continue;
                }

                // 1) Turned brass top & bottom end-caps
                if av >= bulb_h && au <= cap_w {
                    let is_hi = u < cap_w * 0.25 && av > bulb_h + cap_h * 0.32;
                    let is_dark = u > cap_w * 0.45;
                    let col = if is_hi {
                        pal.brass_hi
                    } else if is_dark {
                        pal.brass_dark
                    } else {
                        pal.brass
                    };
                    p.set(x as f64, y as f64, col, true);
                    continue;
                }

                // 2) Slim flanking brass frame pillars
                if show_rods && av < bulb_h && (au - rod_u).abs() <= 0.55 {
                    let col = if u < 0.0 {
                        pal.brass_hi
                    } else {
                        pal.brass_dark
                    };
                    p.set(x as f64, y as f64, col, false);
                    continue;
                }

                // 3) Double-bulb glass silhouette & cellular-like sand piles
                let vn = av / bulb_h;
                let gw = bulb_half_w(vn) * half_w * 0.86;
                if au <= gw + 0.85 {
                    let is_wall = au >= (gw - 0.55).max(0.35);
                    if is_wall {
                        // Curved glass rim with slow gliding specular highlight
                        let spec = u < 0.0 && (vn - glint_vn).abs() < 0.26;
                        if hero && spec && (vn - glint_vn).abs() < 0.09 {
                            p.lamp(x as f64, y as f64, pal.glass_hi);
                        } else {
                            let gc = if spec {
                                pal.glass_hi
                            } else if self.k_blue > 0.35
                                && hash1(x as f64 * 17.0 + y as f64 * 31.0) > 0.72
                            {
                                pal.frost
                            } else {
                                pal.glass_rim
                            };
                            blend_px(
                                p,
                                x as f64,
                                y as f64,
                                gc,
                                if spec { 0.92 } else { 0.66 },
                                true,
                            );
                        }
                        continue;
                    }

                    // Interior bulb region: subtle translucent glass backdrop
                    let un = if gw > 0.01 { u / gw } else { 0.0 };
                    let grain =
                        hash1((u * 5.0).floor() * 31.0 + (v * 5.0).floor() * 67.0 + self.seed);

                    let in_sand = if v < 0.0 {
                        // Upper bulb: sand rests from waist (vn=0) up to sampled funnel height
                        let sh = sample_pile(top_pile, un);
                        sh > 0.015 && vn <= sh
                    } else {
                        // Lower bulb: sand piles upward from bottom cap (vn=1) to (1 - height)
                        let sh = sample_pile(bot_pile, un);
                        sh > 0.015 && (1.0 - vn) <= sh
                    };

                    if in_sand {
                        let crest = if v < 0.0 {
                            (sample_pile(top_pile, un) - vn).abs() < 0.14
                        } else {
                            (sample_pile(bot_pile, un) - (1.0 - vn)).abs() < 0.14
                        };
                        let col = if crest || (un < -0.18 && grain > 0.45) {
                            pal.sand_hi
                        } else if un > 0.30 || grain < 0.22 {
                            pal.sand_dark
                        } else {
                            pal.sand
                        };
                        // Luminous nebula stardust pinpoints at night!
                        let shimmer = (self.glint_t * 1.2 + grain * TAU * 4.0).sin();
                        if hero && d.night > 0.35 && grain > 0.90 && shimmer > 0.55 {
                            p.lamp(x as f64, y as f64, pal.sparkle);
                        } else {
                            p.set(x as f64, y as f64, col, true);
                        }
                    } else {
                        // Subtle glass interior tint + gentle curved vertical specular streak
                        let inner_spec = un > -0.68 && un < -0.44 && (vn - glint_vn).abs() < 0.32;
                        if inner_spec {
                            blend_px(p, x as f64, y as f64, pal.glass_hi, 0.36, false);
                        } else {
                            blend_px(p, x as f64, y as f64, pal.glass_tint, 0.35, false);
                        }
                    }

                    // Misty smoked-glass overlay on Smoke tint
                    if self.k_smoke > 0.08 {
                        let haze =
                            noise1(u * 0.45 + v * 0.25 + self.glint_t * 0.2, self.seed + 19.0);
                        blend_px(
                            p,
                            x as f64,
                            y as f64,
                            pal.fog,
                            self.k_smoke * (0.28 + 0.26 * haze),
                            false,
                        );
                    }
                }
            }
        }

        // 4) Delicate falling braille grain stream threading the narrow waist!
        if streaming {
            let apex_vn = 1.0 - sample_pile(bot_pile, 0.0);
            let stream_len = (apex_vn * bulb_h).max(1.0);
            let steps = stream_len.ceil().max(2.0) as usize;
            let frozen = self.k_blue > 0.45;
            let thick = hero && work > 0.62;
            let ca = angle.cos();
            let sa = angle.sin();
            for s in 0..=steps {
                let sv = s as f64;
                // Under Blue frost, grains hang dramatically suspended mid-fall!
                let phase = ((sv - self.pour_t * if frozen { 0.12 } else { 1.0 }) * 0.85).sin();
                if thick || phase > -0.25 || (frozen && s % 2 == 0) {
                    let sx = cx - sv * sa;
                    let sy = cy * 2.0 + sv * ca;
                    let c = if d.night > 0.35 || work > 0.78 {
                        if s % 2 == 0 {
                            pal.sparkle
                        } else {
                            pal.sand_hi
                        }
                    } else if frozen {
                        pal.frost
                    } else {
                        pal.sand_hi
                    };
                    p.dot(sx, sy, c);
                    if thick && s % 2 == 1 {
                        let jit = if (s + self.pour_t as usize) % 2 == 0 {
                            0.8
                        } else {
                            -0.8
                        };
                        p.dot(sx + jit * ca, sy + jit * sa, pal.sand);
                    }
                }
            }
            // Tiny bouncing apex sparkle specks where stream impacts the lower pyramid
            if work > 0.22 && !frozen {
                let impact_v = apex_vn * bulb_h;
                let ix = cx - impact_v * sa;
                let iy = cy * 2.0 + impact_v * ca;
                let sp = (self.pour_t * 0.9).sin();
                p.dot(ix + sp * 1.4, iy - 0.8, pal.sparkle);
                p.dot(ix - sp * 1.2, iy - 0.5, pal.sand_hi);
            }
        }

        // Subtle warm lamp on top brass cap glint when waiting so hourglass gleams in sepia
        if hero && self.ps.dials.waiting {
            p.lamp(
                (cx - half_w * 0.35).round(),
                (cy - half_h_px * 0.45).round(),
                pal.glass_hi,
            );
        }
    }

    fn render(&self, p: &mut Painter, d: &PixelDials) {
        let w = p.w as f64;
        let h = p.h as f64;
        if p.w == 0 || p.h == 0 {
            return;
        }
        let work = work_factor(&self.ps.dials, d.level);
        let pal = self.palette(d);
        let compact = p.h <= 10 || p.w <= 32;
        let wide_trio = !d.tall && p.w >= 48;

        // 1. Warm gallery gradient (day) -> deep cosmic midnight nebula (night)
        for y in 0..p.h {
            let k = y as f64 / p.h.max(1) as f64;
            let row_c = mix(pal.bg_top, pal.bg_bot, k);
            for x in 0..p.w {
                p.set(x as f64, y as f64, row_c, false);
            }
        }

        // Subtle wooden/marble gallery shelf plinth along bottom edge
        if p.h >= 8 {
            let py = (h - 1.0).max(0.0);
            p.rect(0.0, py, w, 1.0, pal.plinth, false);
        }

        // Faint twinkling nebula stars behind the hourglass at Night
        if d.night > 0.2 {
            let sn = ((d.columns * d.rows) / 10).clamp(4, 42);
            for i in 0..sn {
                let fi = i as f64;
                let sx = hash1(fi * 37.3 + self.seed) * p.dw as f64;
                let sy = hash1(fi * 71.1 + self.seed) * p.dh as f64;
                let tw = 0.5 + 0.5 * (self.glint_t * 0.55 + fi * 2.3).sin();
                p.dot(sx, sy, mix(pal.bg_top, pal.sparkle, d.night * tw * 0.72));
            }
        }

        // Subtle sunlit radial halo behind hero frame
        let cx = w * 0.5;
        let cy = if p.h >= 8 { (h - 1.0) * 0.5 } else { h * 0.5 };
        let hero_hh = if d.tall {
            (h * 0.43).clamp(3.0, 42.0)
        } else if compact {
            (h * 0.46).max(2.4)
        } else {
            (h * 0.44).clamp(3.2, 16.0)
        };
        let hero_hw = if d.tall {
            (w * 0.36).min(hero_hh * 0.72).clamp(3.0, 14.0)
        } else if wide_trio {
            (hero_hh * 1.15).clamp(4.0, w * 0.14)
        } else {
            (hero_hh * 1.18).min(w * 0.38).clamp(2.8, 13.0)
        };
        soft_orb(
            p,
            cx,
            cy,
            hero_hw * 1.9,
            pal.glow,
            lerp(0.10, 0.22, work) * lerp(0.8, 1.25, d.night),
            true,
        );

        // 2. Wide band (`w >= 48`): flanking angled gallery hourglasses forming a trio!
        if wide_trio {
            let offset_x = (w * 0.29).max(hero_hw * 2.5);
            let sub_hh = (hero_hh * 0.80).max(2.6);
            let sub_hw = (hero_hw * 0.78).max(3.0);
            let rest = self.ps.dials.at_rest();
            for &(side, tilt, phase_off) in &[(-1.0, -0.14, 0.33), (1.0, 0.14, 0.67)] {
                let scx = cx + side * offset_x;
                if scx - sub_hw >= 1.0 && scx + sub_hw < w - 1.0 {
                    let frac = if rest {
                        0.0
                    } else {
                        1.0 - (self.trio_t + phase_off).fract()
                    };
                    let tp = upper_cone(frac * 0.85);
                    let bp = settled_pyramid((1.0 - frac) * 0.85);
                    self.draw_hourglass(
                        p,
                        &pal,
                        scx,
                        cy + (hero_hh - sub_hh) * 0.4,
                        sub_hw,
                        sub_hh,
                        tilt,
                        &tp,
                        &bp,
                        !rest && frac > 0.04,
                        work * 0.8,
                        d,
                        false,
                    );
                }
            }
        }

        // 3. Hero Hourglass (live angle-of-repose piles + smooth 180-degree flip!)
        let flip_ang = if self.flipping {
            smooth(self.flip_p) * PI
        } else {
            0.0
        };
        self.draw_hourglass(
            p,
            &pal,
            cx,
            cy,
            hero_hw,
            hero_hh,
            flip_ang,
            &self.top_pile,
            &self.bot_pile,
            self.streaming && !self.flipping,
            work,
            d,
            true,
        );

        // 4. Orbiting stardust motes glinting around the crystal frame at peak load (7..10)
        if work > 0.58 || (d.night > 0.45 && work > 0.2) {
            let mk = smoothstep(0.58, 0.98, work).max(d.night * work * 0.6);
            let motes = if compact {
                4
            } else if d.tall {
                10
            } else {
                8
            };
            for i in 0..motes {
                let fi = i as f64;
                let a = self.glint_t * (0.45 + (i % 3) as f64 * 0.12) + fi * (TAU / motes as f64);
                let ox = cx + a.cos() * (hero_hw + 2.4 + (fi * 1.7).sin().abs() * 2.2);
                let oy = cy * 2.0 + a.sin() * (hero_hh * 1.55);
                if ox >= 0.0 && ox < p.dw as f64 && oy >= 0.0 && oy < p.dh as f64 {
                    p.dot(
                        ox,
                        oy,
                        mix(
                            pal.bg_top,
                            pal.sparkle,
                            mk * (0.55 + 0.45 * (a * 2.0).sin()),
                        ),
                    );
                }
            }
        }

        // 5. Companions (`Crew`): flanking mini-hourglass sand pips / orbiting dust crystals
        let mini_icons = p.w >= 26 && p.h >= 8 && !wide_trio;
        for m in &self.crew.mates {
            let cc = companion_color(m.slot, m.seed);
            let rest = resting(Some(m)) || self.ps.dials.at_rest();
            let side = if m.slot % 2 == 0 { -1.0 } else { 1.0 };
            let tier = (m.slot / 2) as f64;
            if mini_icons {
                let mx = (cx + side * (hero_hw + 3.8 + tier * 3.8)).clamp(1.5, (w - 2.5).max(1.5));
                let my = if d.tall {
                    lerp(h * 0.24, h * 0.76, (m.slot as f64 + 0.5) / 4.0)
                } else {
                    cy + (tier - 0.5) * (if p.h >= 14 { 3.5 } else { 0.0 })
                };
                let lift = if finished(Some(m)) {
                    -(1.0 - m.here) * 4.0
                } else {
                    0.0
                };
                let fy = lerp(h - 1.0, (my + lift).clamp(2.0, (h - 2.0).max(2.0)), m.here);
                let prog = if rest {
                    0.0
                } else {
                    (d.t * 0.018 + m.seed).fract()
                };
                // Crisp miniature hourglass badge: brass caps + shifting colored sand pips
                p.set(
                    mx,
                    fy - 1.0,
                    if prog < 0.7 && !rest {
                        cc
                    } else {
                        pal.brass_dark
                    },
                    true,
                );
                p.set(
                    mx,
                    fy + 1.0,
                    if prog > 0.2 || rest {
                        cc
                    } else {
                        pal.brass_dark
                    },
                    true,
                );
                p.dot(
                    mx,
                    fy * 2.0,
                    if !rest {
                        mix(cc, 0xffffff, 0.45)
                    } else {
                        pal.glass_rim
                    },
                );
                if m.waiting && beckon(m, d.t) {
                    p.lamp(mx, fy, 0xffdc52);
                    dot_ring(p, mx, fy * 2.0, 1.8, 0xffdc52);
                } else if d.night > 0.35 && !rest {
                    p.lamp(mx, fy + 1.0, cc);
                }
                if failed(Some(m)) {
                    p.dot(mx, (fy + 1.6) * 2.0, pal.fog);
                }
            } else {
                // Orbiting luminous dust crystals for compact & wide-trio layouts
                let ang = if rest {
                    (m.slot as f64 / 4.0) * TAU + 0.5
                } else {
                    d.t * 0.065 * m.busy + m.seed * TAU + m.slot as f64 * 1.5
                };
                let ox = (cx + ang.cos() * (hero_hw + 2.5) * m.here).clamp(1.0, (w - 2.0).max(1.0));
                let oy =
                    (cy + ang.sin() * (hero_hh * 0.72) * m.here).clamp(1.0, (h - 2.0).max(1.0));
                if m.waiting && beckon(m, d.t) {
                    p.lamp(ox, oy, 0xffdc52);
                } else {
                    p.set(ox, oy, cc, true);
                }
                if finished(Some(m)) {
                    p.dot(ox, (oy * 2.0 - 2.0).max(0.0), pal.sparkle);
                }
                if failed(Some(m)) {
                    p.dot(
                        ox,
                        (oy * 2.0 + 1.5).min(p.dh.saturating_sub(1) as f64),
                        pal.fog,
                    );
                }
            }
        }
    }
}

impl Scene for Hourglass {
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
        let waiting = self.ps.dials.waiting;
        let idle_settled = self.ps.dials.still_at_rest && self.ps.dials.strength <= 1.0 && !waiting;
        self.crew
            .update(&self.ps.dials.agents, self.ps.dials.coverage_boost);
        self.k_smoke = ease_tint(self.k_smoke, d.tint == Tint::Smoke);
        self.k_blue = ease_tint(self.k_blue, d.tint == Tint::Blue);

        // Slow glass highlight sweep stays gently alive at idle
        self.glint_t += if self.ps.dials.at_rest() {
            0.032
        } else {
            0.065 + work * 0.095
        };

        if waiting {
            // Freeze mid-stream in antique sepia hush
            self.streaming = false;
            return;
        }

        if idle_settled {
            // Quietly settle all sand into a crisp bottom pyramid with ZERO falling grains
            self.flipping = false;
            self.flip_p = 0.0;
            self.streaming = false;
            let top_m = pile_mean(&self.top_pile);
            if top_m > 0.002 {
                for top in &mut self.top_pile {
                    let drop = *top * 0.22;
                    *top -= drop;
                    self.bot_pile[CENTER] += drop;
                }
                relax_repose(&mut self.bot_pile, 0.038, 6);
                let total = pile_mean(&self.bot_pile);
                if total > 0.85 {
                    let scale = 0.85 / total;
                    for v in &mut self.bot_pile {
                        *v *= scale;
                    }
                }
            } else {
                self.top_pile = [0.0; BINS];
                let target = settled_pyramid(0.84);
                for (dst, &src) in self.bot_pile.iter_mut().zip(&target) {
                    *dst = lerp(*dst, src, 0.14);
                }
            }
            return;
        }

        // Active sand avalanche + smooth 180-degree flip when upper bulb drains!
        let frost_slow = 1.0 - self.k_blue * 0.72;
        self.trio_t = (self.trio_t + (0.003 + work * 0.009) * frost_slow).fract();

        if self.flipping {
            self.streaming = false;
            self.flip_p += 0.032 + work * 0.028;
            if self.flip_p >= 1.0 {
                self.flipping = false;
                self.flip_p = 0.0;
                // Swap full bottom pyramid (reversed horizontally) into freshly filled top bulb!
                let mut new_top = [0.0; BINS];
                for (i, dst) in new_top.iter_mut().enumerate() {
                    *dst = self.bot_pile[BINS - 1 - i];
                }
                let mean = pile_mean(&new_top);
                if mean < 0.25 {
                    new_top = upper_cone(0.84);
                } else {
                    relax_repose(&mut new_top, 0.025, 4);
                }
                self.top_pile = new_top;
                self.bot_pile = [0.0; BINS];
            }
            return;
        }

        let top_m = pile_mean(&self.top_pile);
        if top_m <= 0.025 {
            // Upper bulb drained (or just woke from settled idle) -> trigger smooth 180-deg flip!
            self.flipping = true;
            self.flip_p = 0.0;
            self.streaming = false;
            return;
        }

        // Pour grains from upper waist center into lower apex center with real slope slumping
        self.streaming = true;
        self.pour_t += (0.38 + work * 1.15) * frost_slow;
        let drain_rate = (0.08 + work * 0.30) * frost_slow;
        let mut drained = 0.0;
        for offset in 0..=2usize {
            let weight = match offset {
                0 => 0.56,
                1 => 0.17,
                _ => 0.05,
            };
            let take_l = self.top_pile[CENTER - offset].min(drain_rate * weight);
            self.top_pile[CENTER - offset] -= take_l;
            drained += take_l;
            if offset > 0 {
                let take_r = self.top_pile[CENTER + offset].min(drain_rate * weight);
                self.top_pile[CENTER + offset] -= take_r;
                drained += take_r;
            }
        }
        // Upper cone slumps inward toward center waist creating an authentic V-funnel
        relax_repose(&mut self.top_pile, 0.028, 5);
        // Deposit onto lower cone apex & slump down natural angle-of-repose avalanches
        self.bot_pile[CENTER] += drained;
        relax_repose(&mut self.bot_pile, 0.036, 8);
        for v in &mut self.bot_pile {
            *v = v.min(0.92);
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
