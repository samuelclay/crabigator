//! Printing: monumental vintage cast-iron rotary newspaper press (Hoe / Goss
//! inspired). A huge blank ivory jumbo paper reel unspools in a dramatic S-curve
//! through twin towering counter-rotating chrome impression & plate cylinders
//! driven by an exposed interlocking gear train off one master crank angle.
//! A glistening session-colored ink fountain trough feeds twin transfer rollers
//! that stamp miniature broadsheets — bold masthead stripes, scrolling braille
//! text columns, and dark halftone photo boxes — before a snapping rotary cutter
//! sends shingled sheets down an angled conveyor onto a rising newspaper stack.
//! Tall factory sash windows pour daylight shafts by day and show moon & stars
//! by night beneath glowing emerald-shaded industrial pendant lamps. `Smoke`
//! triggers a crumpled accordion paper jam, rising ink smudge clouds, and a red
//! halt beacon; `Blue` transforms it into a Prussian-blue cyanotype blueprint press.

use std::f64::consts::{PI, TAU};

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, finished, resting, Crew};
use crate::flow::night::{moon_cover, MOON, STAR, STAR_DIM};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, clamp01, hash, hash1, mix};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, blend_px, companion_color, custom_def, dot_line, dot_ring,
    ease_tint, hero_tint, lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("printing", 48.0, |seed| Box::new(Printing::new(seed)));

#[derive(Clone, Debug)]
struct Sheet {
    prog: f64,
    overhead: bool,
    headline: bool,
    flutter: f64,
}

#[derive(Clone, Debug)]
struct InkPuff {
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    life: f64,
    max_life: f64,
}

#[derive(Debug)]
struct Printing {
    ps: PixelScene,
    seed: f64,
    rng: Rng,
    crew: Crew,
    speed: f64,
    drum_angle: f64,
    web_off: f64,
    roll_used: f64,
    cutter_accum: f64,
    cutter_flash: f64,
    stack_count: f64,
    bundle_slide: f64,
    sheets: Vec<Sheet>,
    puffs: Vec<InkPuff>,
    canister_x: [f64; 4],
    canister_dir: [f64; 4],
    mate_failed_seen: [bool; 4],
    k_smoke: f64,
    k_blue: f64,
    w: usize,
    h: usize,
}

struct Pal {
    wall_top: u32,
    wall_bot: u32,
    brick_hi: u32,
    brick_mortar: u32,
    beam: u32,
    beam_hi: u32,
    win_top: u32,
    win_bot: u32,
    mullion: u32,
    sill: u32,
    sun_shaft: u32,
    floor: u32,
    bedplate: u32,
    iron_dark: u32,
    iron_mid: u32,
    iron_hi: u32,
    chrome_hi: u32,
    chrome_mid: u32,
    chrome_lo: u32,
    brass: u32,
    brass_hi: u32,
    brass_dk: u32,
    paper: u32,
    paper_hi: u32,
    paper_shade: u32,
    ink_text: u32,
    photo_box: u32,
    spot_ink: u32,
    spot_hi: u32,
    spot_dk: u32,
    lamp_shade: u32,
    lamp_shade_hi: u32,
    lamp_bulb: u32,
    lamp_cone: u32,
    belt: u32,
    smudge: u32,
    run_green: u32,
    run_green_dim: u32,
    halt_red: u32,
    halt_red_dim: u32,
}

impl Printing {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 61.0 + 31.0),
            crew: Crew::new(4, 24.0, 32.0),
            speed: 0.0,
            drum_angle: seed * 0.7,
            web_off: 0.0,
            roll_used: 0.0,
            cutter_accum: 0.0,
            cutter_flash: 0.0,
            stack_count: 2.5,
            bundle_slide: 0.0,
            sheets: Vec::new(),
            puffs: Vec::new(),
            canister_x: [0.16, 0.39, 0.63, 0.85],
            canister_dir: [1.0, -1.0, 1.0, -1.0],
            mate_failed_seen: [false; 4],
            k_smoke: 0.0,
            k_blue: 0.0,
            w: 0,
            h: 0,
        }
    }

    fn reset_size(&mut self, w: usize, h: usize) {
        self.w = w;
        self.h = h;
        self.sheets.clear();
        self.puffs.clear();
    }

    fn palette(&self, d: &PixelDials) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let wall_hue = hue.map(|h| shift_hue(h, -26.0));
        let hi_hue = hue.map(|h| shift_hue(h, 30.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;

        // Warm industrial brick & sandstone pressroom wall (day) vs midnight newsroom (night)
        let wall_top = mix(
            wash_tint(0x7c6654, wall_hue, 0.56, 0.09),
            wash_tint(0x131620, wall_hue, 0.48, 0.05),
            n,
        );
        let wall_bot = mix(
            wash_tint(0x524236, wall_hue, 0.54, 0.08),
            wash_tint(0x080a10, wall_hue, 0.44, 0.04),
            n,
        );
        let brick_hi = mix(
            wash_tint(0x9a7b62, wall_hue, 0.52, 0.09),
            wash_tint(0x1d2130, wall_hue, 0.42, 0.05),
            n,
        );
        let brick_mortar = mix(wash_tint(0x3a2e25, wall_hue, 0.42, 0.05), 0x05060a, n);

        // Tall factory sash windows: calm cool daylight by day so the white paper press pops,
        // deep indigo starry sky by night.
        let win_top = mix(wash_tint(0x7c97ab, wall_hue, 0.26, 0.05), 0x060b1a, n);
        let win_bot = mix(wash_tint(0xa6b9c6, hue, 0.20, 0.04), 0x101932, n);
        let sun_shaft = mix(wash_tint(0xe8dcbf, hue, 0.14, 0.03), 0x7ac8ff, b * 0.72);

        // Cast-iron press frames, ceiling I-beams, machined chrome drums, warm brass
        let beam = mix(
            wash_tint(0x363b42, wall_hue, 0.20, 0.03),
            0x12151c,
            n * 0.72,
        );
        let beam_hi = mix(0x5e6672, 0x282f3c, n * 0.65);
        let iron_dark = mix(
            wash_tint(0x21262e, wall_hue, 0.18, 0.03),
            0x0d1016,
            n * 0.68,
        );
        let iron_mid = mix(
            wash_tint(0x3d4652, wall_hue, 0.24, 0.04),
            0x1c222d,
            n * 0.62,
        );
        let iron_hi = mix(0x6b7684, 0x364050, n * 0.58);
        let chrome_hi = mix(0xe6ecf2, 0xa2b4c8, n * 0.40);
        let chrome_mid = mix(0xb6c0cc, 0x6f7f92, n * 0.46);
        let chrome_lo = mix(0x76818e, 0x3c4756, n * 0.54);
        let brass = mix(0xd2a148, 0x866326, n * 0.45);
        let brass_hi = mix(0xf2cf7e, 0xba9244, n * 0.42);
        let brass_dk = mix(0x886424, 0x4b3612, n * 0.50);

        // `Blue` tint transforms newsprint into a rich Prussian-blue architectural blueprint press!
        let ivory = mix(0xf8f0dc, 0xe8dec6, n * 0.18);
        let ivory_hi = mix(0xfffbf0, 0xf6eedb, n * 0.16);
        let ivory_shade = mix(0xcfc2a8, 0x9b907b, n * 0.34);
        let paper = mix(ivory, 0x144a94, b);
        let paper_hi = mix(ivory_hi, 0x2262b8, b);
        let paper_shade = mix(ivory_shade, 0x0c2e62, b);
        let ink_text = mix(0x1e2128, 0xf0f9ff, b);
        let photo_box = mix(mix(0x525760, 0x3b4048, n * 0.3), 0x5ab8ff, b);

        // Vibrant spot-color ink fountain bath & broadsheet masthead stripes
        let spot_base = hero_tint(mix(0xd83f28, 0xf25840, n * 0.26), hue, 0.22);
        let spot_hi_base = mix(hero_tint(0xff986e, hi_hue, 0.20), 0xfff0e4, 0.28);
        let spot_dk_base = mix(spot_base, 0x1a0806, 0.45);
        let spot_ink = mix(spot_base, 0x86e4ff, b);
        let spot_hi = mix(spot_hi_base, 0xf0fcff, b);
        let spot_dk = mix(spot_dk_base, 0x10588c, b);

        // Emerald-shaded industrial pendant lamps & warm tungsten spotlight pools
        let lamp_shade = wash_tint(mix(0x1f8c54, 0x187042, n * 0.25), wall_hue, 0.14, 0.06);
        let lamp_shade_hi = mix(lamp_shade, 0x8cf0b8, 0.38);
        let lamp_bulb = mix(0xffe9a6, 0xbce8ff, b * 0.72);
        let lamp_cone = mix(0xffe296, 0x86d0ff, b * 0.74);

        let floor = mix(
            wash_tint(0x312c28, wall_hue, 0.28, 0.04),
            0x090b10,
            n * 0.74,
        );
        let bedplate = mix(0x282e36, 0x11151d, n * 0.65);

        Pal {
            wall_top: apply_tints(wall_top, s, b, 0x4a4c4f, 0.70, 0.60),
            wall_bot: apply_tints(wall_bot, s, b, 0x323438, 0.70, 0.62),
            brick_hi: apply_tints(brick_hi, s, b, 0x5a5c60, 0.70, 0.60),
            brick_mortar: apply_tints(brick_mortar, s, b, 0x26282b, 0.68, 0.62),
            beam: apply_tints(beam, s, b, 0x2b2d30, 0.58, 0.52),
            beam_hi: apply_tints(beam_hi, s, b, 0x484b50, 0.54, 0.48),
            win_top: apply_tints(win_top, s, b, 0x6c7075, 0.66, 0.52),
            win_bot: apply_tints(win_bot, s, b, 0x585c62, 0.66, 0.52),
            mullion: apply_tints(
                mix(0x4b535e, 0x0b0e16, n * 0.72),
                s,
                b,
                0x33373d,
                0.55,
                0.50,
            ),
            sill: apply_tints(
                mix(0x9a9284, 0x282d38, n * 0.72),
                s,
                b,
                0x5c5e60,
                0.60,
                0.50,
            ),
            sun_shaft,
            floor: apply_tints(floor, s, b, 0x222426, 0.65, 0.58),
            bedplate: apply_tints(bedplate, s, b, 0x22252a, 0.58, 0.52),
            iron_dark: apply_tints(iron_dark, s, b, 0x222428, 0.55, 0.52),
            iron_mid: apply_tints(iron_mid, s, b, 0x3a3e44, 0.55, 0.52),
            iron_hi: apply_tints(iron_hi, s, b, 0x5a5e64, 0.52, 0.46),
            chrome_hi: apply_tints(chrome_hi, s, b, 0xa2a6ac, 0.48, 0.34),
            chrome_mid: apply_tints(chrome_mid, s, b, 0x82868c, 0.48, 0.38),
            chrome_lo: apply_tints(chrome_lo, s, b, 0x5c6066, 0.50, 0.44),
            brass: apply_tints(brass, s, b, 0x7c7870, 0.62, 0.44),
            brass_hi: apply_tints(brass_hi, s, b, 0x9c9890, 0.58, 0.38),
            brass_dk: apply_tints(brass_dk, s, b, 0x54504a, 0.62, 0.48),
            paper: apply_tints(paper, s, 0.0, 0xb6b2a6, 0.46, 0.0),
            paper_hi: apply_tints(paper_hi, s, 0.0, 0xcac6ba, 0.42, 0.0),
            paper_shade: apply_tints(paper_shade, s, 0.0, 0x868278, 0.48, 0.0),
            ink_text: apply_tints(ink_text, s, 0.0, 0x282a2e, 0.30, 0.0),
            photo_box: apply_tints(photo_box, s, 0.0, 0x525458, 0.40, 0.0),
            spot_ink: apply_tints(spot_ink, s, 0.0, 0x767478, 0.62, 0.0),
            spot_hi: apply_tints(spot_hi, s, 0.0, 0x9c9a9e, 0.58, 0.0),
            spot_dk: apply_tints(spot_dk, s, 0.0, 0x48464a, 0.62, 0.0),
            lamp_shade: apply_tints(lamp_shade, s, b, 0x4a524e, 0.62, 0.48),
            lamp_shade_hi: apply_tints(lamp_shade_hi, s, b, 0x6e7672, 0.58, 0.44),
            lamp_bulb,
            lamp_cone,
            belt: apply_tints(
                mix(0x2e3136, 0x12151c, n * 0.65),
                s,
                b,
                0x2a2c30,
                0.55,
                0.52,
            ),
            smudge: mix(0x3c3f45, 0x202329, n * 0.45),
            run_green: mix(0x42f57b, 0x6ae8ff, b * 0.72),
            run_green_dim: mix(0x165a2c, 0x164462, b * 0.72),
            halt_red: 0xf54234,
            halt_red_dim: 0x5e1812,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_factory_window(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        wx0: usize,
        wy0: usize,
        ww: usize,
        wh: usize,
        star_max_y: usize,
        show_moon: bool,
        floor_y: usize,
    ) {
        if ww < 3 || wh < 2 || wx0 >= p.w || wy0 >= p.h {
            return;
        }
        let wx1 = (wx0 + ww).min(p.w);
        let wy1 = (wy0 + wh).min(p.h);
        let aw = wx1.saturating_sub(wx0);
        let ah = wy1.saturating_sub(wy0);
        if aw < 2 || ah < 2 {
            return;
        }

        // Steel frame border / lintel above & stone sill below
        if wy0 > 0 {
            p.rect(
                wx0 as f64,
                (wy0 - 1) as f64,
                aw as f64,
                1.0,
                pal.beam,
                false,
            );
        }
        for y in wy0..wy1 {
            let fy = (y - wy0) as f64 / ah.max(1) as f64;
            let glass = mix(pal.win_top, pal.win_bot, fy);
            for x in wx0..wx1 {
                p.set(x as f64, y as f64, glass, false);
            }
        }
        if wy1 < p.h {
            p.rect(wx0 as f64, wy1 as f64, aw as f64, 1.0, pal.sill, false);
        }

        // Night: glowing Flow crescent moon & twinkling stars clipped strictly inside pane!
        let night_vis = clamp01(d.night) * (1.0 - self.k_smoke * 0.65);
        if night_vis > 0.14 {
            if show_moon && aw >= 6 && ah >= 4 {
                let mx = wx0 as f64 + aw as f64 * 0.66;
                let my = wy0 as f64 + (ah as f64 * 0.34).clamp(1.2, 4.0);
                let mr = (aw as f64 * 0.22).clamp(1.2, 2.4);
                let my0 = (my - mr - 1.0).floor().max(wy0 as f64) as usize;
                let my1 = ((my + mr + 1.0).ceil() as usize).min(wy1);
                let mx0 = (mx - mr - 1.0).floor().max(wx0 as f64) as usize;
                let mx1 = ((mx + mr + 1.0).ceil() as usize).min(wx1);
                for y in my0..my1 {
                    for x in mx0..mx1 {
                        let cov = moon_cover(x as f64, y as f64, mx, my, mr);
                        if cov > 0.0 {
                            blend_px(p, x as f64, y as f64, MOON, cov * night_vis, false);
                        }
                    }
                }
            }
            // Crisp twinkling stars only in unobstructed upper window glass
            let safe_y1 = wy1.min(star_max_y);
            if safe_y1 > wy0 {
                let n_stars = ((aw * (safe_y1 - wy0)) / 9).clamp(1, 8);
                for i in 0..n_stars {
                    let fi = i as f64 + wx0 as f64 * 0.37;
                    let sx = wx0 as f64
                        + 0.8
                        + hash1(fi * 31.7 + self.seed * 3.1) * (aw as f64 - 1.6).max(0.5);
                    let sy = (wy0 as f64
                        + 0.4
                        + hash1(fi * 59.3 + self.seed * 7.3)
                            * ((safe_y1 - wy0) as f64 - 0.8).max(0.4))
                        * 2.0;
                    // Skip central mullions so stars gleam cleanly inside panes
                    let rel_x = (sx - wx0 as f64) as usize;
                    if aw >= 7 && rel_x == aw / 2 {
                        continue;
                    }
                    let tw = 0.5 + 0.5 * (d.t * (0.045 + hash1(fi * 17.3) * 0.05) + fi * 2.4).sin();
                    if tw > 0.38 {
                        let base = if tw > 0.76 && i % 2 == 0 {
                            STAR
                        } else {
                            STAR_DIM
                        };
                        let bg = p.get(sx, sy * 0.5);
                        p.dot(sx, sy, mix(bg, base, night_vis * tw));
                    }
                }
            }
        }

        // Steel industrial factory sash mullions
        if aw >= 7 {
            let mid_x = wx0 + aw / 2;
            p.rect(mid_x as f64, wy0 as f64, 1.0, ah as f64, pal.mullion, false);
        }
        if aw >= 13 {
            let q1 = wx0 + aw / 3;
            let q2 = wx0 + (aw * 2) / 3;
            p.rect(q1 as f64, wy0 as f64, 1.0, ah as f64, pal.mullion, false);
            p.rect(q2 as f64, wy0 as f64, 1.0, ah as f64, pal.mullion, false);
        }
        if ah >= 5 {
            let mid_y = wy0 + ah / 2;
            p.rect(wx0 as f64, mid_y as f64, aw as f64, 1.0, pal.mullion, false);
        }

        // Day: crisp angled translucent daylight shafts pouring across the pressroom!
        let day_vis = (1.0 - d.night) * (1.0 - self.k_smoke * 0.65);
        if day_vis > 0.14 && floor_y > wy0 + 2 {
            let shaft_h = (floor_y - wy0).min(ah + 12);
            for dy in 0..shaft_h {
                let sy = wy0 + dy;
                if sy >= floor_y || sy >= p.h {
                    break;
                }
                let f = dy as f64 / shaft_h.max(1) as f64;
                let slant = dy as f64 * 0.55;
                let sx0 = (wx0 as f64 + slant).floor().max(0.0) as usize;
                let sx1 = ((wx1 as f64 + slant + f * 1.5).ceil() as usize).min(p.w);
                let strength = day_vis * 0.14 * (1.0 - f * 0.68);
                for x in sx0..sx1 {
                    if sy >= wy1 || x >= wx1 {
                        add_px(p, x as f64, sy as f64, pal.sun_shaft, strength);
                    }
                }
            }
        }
    }

    fn draw_wall(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        floor_y: usize,
        star_max_y: usize,
        tall: bool,
    ) {
        let fh = floor_y.max(1) as f64;
        let lim = floor_y.min(p.h);
        for y in 0..lim {
            let fy = y as f64 / fh;
            let row = mix(pal.wall_top, pal.wall_bot, fy);
            let is_mortar_row = lim >= 10 && y % 3 == 0;
            let stagger = ((y / 3) % 2) * 2;
            for x in 0..p.w {
                let c = if is_mortar_row {
                    mix(row, pal.brick_mortar, 0.28)
                } else if lim >= 10 && (x + stagger) % 5 == 0 {
                    mix(row, pal.brick_mortar, 0.20)
                } else {
                    let h = hash(((x + stagger) / 5) as f64, (y / 3) as f64, self.seed + 5.0);
                    if h > 0.72 {
                        mix(row, pal.brick_hi, 0.28)
                    } else if h < 0.22 {
                        mix(row, pal.brick_mortar, 0.16)
                    } else {
                        row
                    }
                };
                p.set(x as f64, y as f64, c, false);
            }
        }

        // Tall steel-mullioned factory sash windows between brick pilasters!
        if tall {
            if p.w >= 16 && lim >= 16 {
                let wy0 = 3.min(lim.saturating_sub(4));
                let wh = (lim / 5).clamp(4, 14);
                let win_w = ((p.w.saturating_sub(8)) / 2).clamp(4, 16);
                let left_x = 3;
                let right_x = p.w.saturating_sub(win_w + 3);
                self.draw_factory_window(
                    p, d, pal, left_x, wy0, win_w, wh, star_max_y, false, floor_y,
                );
                if right_x > left_x + win_w + 1 {
                    self.draw_factory_window(
                        p, d, pal, right_x, wy0, win_w, wh, star_max_y, true, floor_y,
                    );
                }
            }
        } else if lim >= 8 && p.w >= 26 {
            let wy0 = if lim >= 14 { 2 } else { 1 };
            let wh = ((lim.saturating_sub(wy0)) * 55 / 100).clamp(3, 12);
            let count = if p.w >= 140 {
                5
            } else if p.w >= 66 {
                3
            } else {
                2
            };
            let span = p.w as f64 / count as f64;
            let ww = ((span * 0.56) as usize).clamp(5, 22);
            for i in 0..count {
                let wx0 = (i as f64 * span + (span - ww as f64) * 0.5)
                    .round()
                    .max(1.0) as usize;
                let show_moon = i == count - 1;
                self.draw_factory_window(
                    p, d, pal, wx0, wy0, ww, wh, star_max_y, show_moon, floor_y,
                );
            }
        } else if lim >= 5 && p.w >= 20 {
            // Compact clerestory transom windows so Day vs Night shines vividly even at 15×4!
            let ww = (p.w / 4).clamp(4, 9);
            self.draw_factory_window(p, d, pal, 2, 1, ww, 2, 2, false, floor_y);
            let rx = p.w.saturating_sub(ww + 2);
            if rx > ww + 3 {
                self.draw_factory_window(p, d, pal, rx, 1, ww, 2, 2, false, floor_y);
            }
        }

        // Riveted steel ceiling I-beam
        if p.h >= 6 {
            p.rect(0.0, 0.0, p.w as f64, 1.0, pal.beam, false);
            for x in (2..p.w).step_by(6) {
                p.set(x as f64, 0.0, pal.beam_hi, false);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_pendant_lamp(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        lx: f64,
        ly: f64,
        cone_h: f64,
        breath: f64,
        draw_dust: bool,
    ) {
        // Volumetric warm tungsten spotlight pool (dramatic at night, softly breathing at idle!)
        let base_s =
            lerp(0.11, 0.36, d.night) * (0.86 + 0.14 * breath) * (1.0 - self.k_smoke * 0.52);
        let steps = cone_h.ceil().max(1.0) as usize;
        for i in 1..=steps {
            let f = i as f64 / cone_h.max(1.0);
            let sy = ly + i as f64;
            if sy >= p.h as f64 {
                break;
            }
            let half = 1.2 + f * (cone_h * 0.84).clamp(2.5, 13.0);
            let x0 = (lx - half).floor().max(0.0) as usize;
            let x1 = ((lx + half).ceil() as usize).min(p.w);
            for x in x0..x1 {
                let edge = 1.0 - ((x as f64 - lx).abs() / (half + 0.6)).powi(2);
                if edge > 0.0 {
                    add_px(
                        p,
                        x as f64,
                        sy,
                        pal.lamp_cone,
                        base_s * (1.0 - f * 0.58) * edge,
                    );
                }
            }
        }

        // Ultra-slow drifting dust motes glinting gently inside upper open beam
        if draw_dust && cone_h >= 4.0 {
            let span_y = (cone_h * 0.42).clamp(1.2, 6.0);
            for i in 0..2 {
                let fi = i as f64;
                let dx = lx + (d.t * 0.025 + fi * 2.3 + self.seed).sin() * (cone_h * 0.28).min(5.0);
                let dy = (ly + 1.2 + (fi * 1.4 + d.t * 0.012) % span_y) * 2.0;
                let tw = 0.5 + 0.5 * (d.t * 0.06 + fi * 3.1).sin();
                if tw > 0.46 {
                    let bg = p.get(dx, dy * 0.5);
                    p.dot(dx, dy, mix(bg, pal.lamp_cone, 0.40 + 0.42 * d.night));
                }
            }
        }

        // Brass suspension rod
        if ly >= 1.0 {
            let top = 1usize;
            let bot = (ly.floor() as usize).min(p.h);
            for y in top..bot {
                p.set(lx, y as f64, pal.brass_dk, false);
            }
        }
        // Classic arched emerald porcelain industrial shade + glowing warm exempt tungsten bulb
        let wide = p.w >= 44 && p.h >= 12;
        if wide {
            p.set(lx - 2.0, ly + 0.4, pal.lamp_shade, true);
            p.set(lx - 1.0, ly, pal.lamp_shade_hi, true);
            p.set(lx, ly, pal.lamp_shade, true);
            p.set(lx + 1.0, ly, pal.lamp_shade, true);
            p.set(lx + 2.0, ly + 0.4, pal.lamp_shade, true);
        } else {
            p.set(lx - 1.0, ly, pal.lamp_shade_hi, true);
            p.set(lx, ly, pal.lamp_shade, true);
            p.set(lx + 1.0, ly, pal.lamp_shade, true);
        }
        let bulb_col = mix(pal.brass, pal.lamp_bulb, 0.72 + 0.28 * breath);
        p.lamp(
            lx,
            (ly + 0.85).min((p.h.saturating_sub(1)) as f64),
            bulb_col,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_gear(
        &self,
        p: &mut Painter,
        cx: f64,
        cy: f64,
        r_dot: f64,
        teeth: usize,
        angle: f64,
        rim_col: u32,
        hub_col: u32,
        blur: f64,
    ) {
        if r_dot < 1.3 {
            return;
        }
        let cdy = cy * 2.0;
        let t_n = teeth.max(6);
        // Subtle solid center hub on quadrant grid
        p.set(cx, cy, hub_col, true);
        // Crisp braille outer pitch ring
        dot_ring(p, cx, cdy, (r_dot - 0.35).max(0.9), rim_col);
        // Protruding meshing braille gear teeth rotating strictly with `angle`
        for i in 0..t_n {
            let a = angle + (i as f64 / t_n as f64) * TAU;
            let tr = r_dot + 0.55;
            p.dot(cx + a.cos() * tr, cdy + a.sin() * tr, rim_col);
        }
        // Rotating spokes (doubled trailing blur at peak speeds!)
        let spokes = if r_dot >= 3.2 { 4 } else { 2 };
        let sr = (r_dot - 0.6).max(0.8);
        for s in 0..spokes {
            let a = angle + (s as f64 / spokes as f64) * TAU;
            dot_line(p, cx, cdy, cx + a.cos() * sr, cdy + a.sin() * sr, hub_col);
            if blur > 0.35 && r_dot >= 2.6 {
                let ab = a - 0.28 * blur;
                p.dot(
                    cx + ab.cos() * sr * 0.72,
                    cdy + ab.sin() * sr * 0.72,
                    rim_col,
                );
            }
        }
        p.dot(cx, cdy, hub_col);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_flywheel(
        &self,
        p: &mut Painter,
        pal: &Pal,
        cx: f64,
        cy: f64,
        rx: f64,
        angle: f64,
        blur: f64,
    ) {
        let ry = (rx * 0.5).max(1.2);
        let x0 = (cx - rx - 0.6).floor().max(0.0) as usize;
        let x1 = ((cx + rx + 0.6).ceil() as usize).min(p.w);
        let y0 = (cy - ry - 0.6).floor().max(0.0) as usize;
        let y1 = ((cy + ry + 0.6).ceil() as usize).min(p.h);
        for y in y0..y1 {
            let dy = (y as f64 + 0.5 - cy) / ry;
            for x in x0..x1 {
                let dx = (x as f64 + 0.5 - cx) / rx.max(1.0);
                let r = (dx * dx + dy * dy).sqrt();
                if (0.74..=1.0).contains(&r) {
                    let c = if dy < -0.2 {
                        pal.iron_hi
                    } else {
                        pal.iron_dark
                    };
                    p.set(x as f64, y as f64, c, true);
                } else if r < 0.24 {
                    p.set(x as f64, y as f64, pal.brass, true);
                }
            }
        }
        let cdy = cy * 2.0;
        let sr = (rx * 0.72).max(1.5);
        let n_spokes = if blur > 0.55 { 10 } else { 5 };
        for i in 0..n_spokes {
            let a = angle + (i as f64 / n_spokes as f64) * TAU;
            let col = if blur > 0.55 && i % 2 == 1 {
                mix(pal.iron_mid, pal.chrome_mid, 0.35)
            } else {
                pal.brass_hi
            };
            dot_line(p, cx, cdy, cx + a.cos() * sr, cdy + a.sin() * sr, col);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_paper_reel(
        &self,
        p: &mut Painter,
        pal: &Pal,
        cx: f64,
        cy: f64,
        rx: f64,
        ry: f64,
        floor_yf: f64,
        angle: f64,
    ) {
        let rx_s = rx.max(1.3);
        let ry_s = ry.max(0.9);
        // Heavy bolted cast-iron A-frame axle stanchion supporting the jumbo roll
        let leg_spread = (rx_s * 0.48).clamp(1.0, 4.2);
        let y_start = cy.floor().max(0.0) as usize;
        let y_end = (floor_yf.ceil() as usize).min(p.h);
        for y in y_start..y_end {
            let f = if floor_yf > cy {
                ((y as f64 - cy) / (floor_yf - cy)).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let off = f * leg_spread;
            p.set(cx - off, y as f64, pal.iron_dark, false);
            p.set(cx + off, y as f64, pal.iron_dark, false);
        }
        p.rect(
            cx - leg_spread - 0.5,
            (floor_yf - 1.0).max(0.0),
            leg_spread * 2.0 + 1.0,
            1.0,
            pal.bedplate,
            false,
        );

        // Thick visually round wound blank ivory paper jumbo roll!
        let x0 = (cx - rx_s - 0.6).floor().max(0.0) as usize;
        let x1 = ((cx + rx_s + 0.6).ceil() as usize).min(p.w);
        let y0 = (cy - ry_s - 0.6).floor().max(0.0) as usize;
        let y1 = ((cy + ry_s + 0.6).ceil() as usize).min(p.h);
        for y in y0..y1 {
            let dy = (y as f64 + 0.5 - cy) / ry_s;
            for x in x0..x1 {
                let dx = (x as f64 + 0.5 - cx) / rx_s;
                let r = (dx * dx + dy * dy).sqrt();
                if r > 1.0 {
                    continue;
                }
                let ang = dy.atan2(dx);
                let col = if r < 0.24 {
                    pal.brass
                } else if r < 0.34 {
                    pal.iron_dark
                } else if r > 0.90 {
                    if dy < 0.0 {
                        pal.paper_hi
                    } else {
                        pal.paper_shade
                    }
                } else {
                    // Subtle concentric wound paper layers + cylindrical lighting + rotating seam!
                    let spiral = ((r * 13.0 + (ang - angle) * 0.35).sin() * 0.5 + 0.5) * 0.24;
                    let lit = if dy < -0.25 {
                        mix(pal.paper, pal.paper_hi, 0.55)
                    } else if dy > 0.35 {
                        mix(pal.paper, pal.paper_shade, 0.42)
                    } else {
                        pal.paper
                    };
                    mix(lit, pal.paper_shade, spiral)
                };
                p.set(x as f64, y as f64, col, true);
            }
        }

        // Crisp rotating radial spoke ticks INSIDE the wound roll so unspooling is unmistakable!
        if rx_s >= 2.2 {
            let n_marks = if rx_s >= 5.0 { 4 } else { 2 };
            for i in 0..n_marks {
                let a = angle + (i as f64 / n_marks as f64) * TAU;
                let sx = cx + a.cos() * rx_s * 0.64;
                let sy = (cy + a.sin() * ry_s * 0.64) * 2.0;
                p.dot(sx, sy, pal.paper_shade);
                if rx_s >= 5.0 {
                    let sx2 = cx + a.cos() * rx_s * 0.46;
                    let sy2 = (cy + a.sin() * ry_s * 0.46) * 2.0;
                    p.dot(sx2, sy2, pal.iron_hi);
                }
            }
            p.dot(cx, cy * 2.0, pal.brass_hi);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_press_drum(
        &self,
        p: &mut Painter,
        cx: f64,
        cy: f64,
        rx: f64,
        ry: f64,
        hi: u32,
        mid: u32,
        lo: u32,
        hub: u32,
        band_col: Option<u32>,
        angle: f64,
        blur: f64,
    ) {
        let rx_s = rx.max(1.2);
        let ry_s = ry.max(0.75);
        let x0 = (cx - rx_s - 0.6).floor().max(0.0) as usize;
        let x1 = ((cx + rx_s + 0.6).ceil() as usize).min(p.w);
        let y0 = (cy - ry_s - 0.6).floor().max(0.0) as usize;
        let y1 = ((cy + ry_s + 0.6).ceil() as usize).min(p.h);
        for y in y0..y1 {
            let dy = (y as f64 + 0.5 - cy) / ry_s;
            for x in x0..x1 {
                let dx = (x as f64 + 0.5 - cx) / rx_s;
                let r = (dx * dx + dy * dy).sqrt();
                if r > 1.0 {
                    continue;
                }
                let ang = dy.atan2(dx);
                let rel = (ang - angle + PI).rem_euclid(TAU) - PI;
                let col = if r < 0.26 {
                    hub
                } else if r < 0.38 {
                    lo
                } else if r > 0.84 {
                    if let Some(bc) = band_col {
                        // Rotating engraved wet spot-ink plate wrap around main plate drum!
                        if rel.abs() < 1.15 || (rel.abs() - PI).abs() < 0.65 {
                            bc
                        } else if dy < 0.0 {
                            hi
                        } else {
                            lo
                        }
                    } else if dy < -0.15 {
                        hi
                    } else {
                        lo
                    }
                } else {
                    // Rotating brushed cylinder seam notches + specular rim
                    let seam =
                        (rel.abs() < 0.24 || (rel.abs() - PI * 0.5).abs() < 0.16) && r > 0.42;
                    let base = if dy < -0.25 {
                        hi
                    } else if dy > 0.30 {
                        lo
                    } else {
                        mid
                    };
                    if seam && blur < 0.72 {
                        mix(base, lo, 0.58)
                    } else {
                        base
                    }
                };
                p.set(x as f64, y as f64, col, true);
            }
        }

        // Crisp rotating quadrant/braille spokes inside drum face so counter-rotation pops!
        if rx_s >= 2.0 {
            let n = if rx_s >= 4.2 { 4 } else { 2 };
            for i in 0..n {
                let a = angle + (i as f64 / n as f64) * TAU;
                let sx = cx + a.cos() * rx_s * 0.62;
                let sy = (cy + a.sin() * ry_s * 0.62) * 2.0;
                p.dot(sx, sy, if i % 2 == 0 { hub } else { lo });
                if blur > 0.42 && rx_s >= 3.2 {
                    let ab = a - 0.34;
                    p.dot(
                        cx + ab.cos() * rx_s * 0.62,
                        (cy + ab.sin() * ry_s * 0.62) * 2.0,
                        hi,
                    );
                }
            }
            p.dot(cx, cy * 2.0, hi);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_ink_fountain(
        &self,
        p: &mut Painter,
        pal: &Pal,
        cx: f64,
        top_y: f64,
        tray_w: f64,
        roller_y: f64,
        angle: f64,
        work: f64,
    ) {
        let tw = tray_w.max(3.0);
        let x0 = cx - tw * 0.5;
        // Steel beveled ink fountain trough brimming with glistening rich session-colored ink!
        p.rect(x0 - 0.6, top_y, tw + 1.2, 1.5, pal.iron_dark, true);
        p.rect(x0, top_y - 0.2, tw, 1.2, pal.spot_ink, true);
        // Wet specular ink meniscus glint oscillating gently with press run
        let shimmer = (angle * 0.8).sin() * (tw * 0.16);
        p.rect(
            cx + shimmer - (tw * 0.22).max(0.8),
            top_y - 0.2,
            (tw * 0.44).max(1.2),
            0.7,
            pal.spot_hi,
            true,
        );

        // Twin inked transfer rollers carrying fresh wet ink down onto the main plate cylinder!
        if roller_y > top_y + 0.6 {
            let spread = (tw * 0.28).clamp(1.0, 2.8);
            let rr_x = (tw * 0.22).clamp(1.0, 2.0);
            let rr_y = (rr_x * 0.52).clamp(0.65, 1.0);
            for (idx, off) in [-spread, spread].iter().enumerate() {
                let rx_c = cx + *off;
                let dir = if idx == 0 { 1.0 } else { -1.0 };
                let a = angle * 1.65 * dir;
                self.draw_press_drum(
                    p,
                    rx_c,
                    roller_y,
                    rr_x,
                    rr_y,
                    pal.spot_hi,
                    pal.spot_ink,
                    pal.spot_dk,
                    pal.brass,
                    None,
                    a,
                    work,
                );
            }
        }

        // Peak level 8–10 subtle glistening wet ink-mist sheen around the fountain!
        if work > 0.72 && self.k_smoke < 0.4 {
            soft_orb(
                p,
                cx,
                top_y + 0.6,
                (tw * 0.65).clamp(2.5, 6.5),
                pal.spot_hi,
                (work - 0.72) * 0.65,
                true,
            );
        }
    }

    fn draw_s_curve_web(&self, p: &mut Painter, pal: &Pal, pts: [(f64, f64); 4], thick: f64) {
        let [p0, p1, p2, p3] = pts;
        let span = ((p3.0 - p0.0).abs() + (p3.1 - p0.1).abs() + (p2.1 - p1.1).abs()).max(6.0);
        let steps = (span * 2.2).ceil() as usize;
        for i in 0..=steps {
            let t = i as f64 / steps.max(1) as f64;
            let u = 1.0 - t;
            let bx = u * u * u * p0.0
                + 3.0 * u * u * t * p1.0
                + 3.0 * u * t * t * p2.0
                + t * t * t * p3.0;
            let by = u * u * u * p0.1
                + 3.0 * u * u * t * p1.1
                + 3.0 * u * t * t * p2.1
                + t * t * t * p3.1;
            p.set(bx, by, pal.paper_hi, true);
            if thick >= 1.5 {
                p.set(bx, by + 0.85, pal.paper, true);
            }
        }
        // Small gleaming chrome tension guide rollers cradling the bends of the S-curve!
        for (gx, gy, off_y) in [(p1.0, p1.1, 1.0), (p2.0, p2.1, -0.9)] {
            p.set(gx, gy + off_y, pal.chrome_hi, true);
            p.set(gx + 0.8, gy + off_y, pal.chrome_lo, true);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_printed_web_h(
        &self,
        p: &mut Painter,
        pal: &Pal,
        x0: f64,
        x1: f64,
        web_y: f64,
        thick: usize,
        floor_yf: f64,
        at_rest: bool,
    ) {
        let ux0 = x0.floor().max(0.0) as usize;
        let ux1 = (x1.ceil() as usize).min(p.w.saturating_sub(1));
        if ux1 < ux0 {
            return;
        }
        let span = (ux1 - ux0).max(1) as f64;
        let page_len = if span >= 10.0 { 8 } else { 6 };

        for x in ux0..=ux1 {
            let xf = x as f64;
            let frac = (x - ux0) as f64 / span;
            // Smoke tint: crumpled accordion zigzag paper jam piling thickly behind the cutter!
            let jam_y = if self.k_smoke > 0.16 {
                let pile = 0.4 + frac * 1.15;
                ((x % 2) as f64 - 0.5) * 3.4 * self.k_smoke * pile
            } else {
                0.0
            };
            let base_y = (web_y + jam_y).clamp(0.5, (floor_yf - 1.2).max(0.5));
            let u = if at_rest {
                ((x - ux0) as i32).rem_euclid(page_len)
            } else {
                ((xf - self.web_off).floor() as i32).rem_euclid(page_len)
            };

            for row in 0..thick {
                let py = (base_y + row as f64).min((floor_yf - 1.0).max(0.0));
                if u == page_len - 1 {
                    // Clean fold/cut perforation line between broadsheet pages
                    p.set(xf, py, pal.paper_shade, true);
                } else if row == 0 && (u == 0 || u == 1) {
                    // Bold session-colored newspaper MASTHEAD header stripe!
                    p.set(
                        xf,
                        py,
                        if u == 0 { pal.spot_ink } else { pal.spot_hi },
                        true,
                    );
                } else if thick >= 2 && row == 1 && (u == 4 || u == 5) && page_len >= 8 {
                    // Miniature dark greyscale halftone photo box (or blueprint inset box!)
                    p.set(xf, py, pal.photo_box, true);
                } else if thick >= 3 && row == 2 && u == 1 {
                    // Secondary accent kicker bar on tall 3px broadsheet web
                    p.set(xf, py, pal.spot_ink, true);
                } else {
                    p.set(xf, py, pal.paper, true);
                    // Crisp scrolling horizontal braille text column lines!
                    if u != 0 && u != page_len - 2 {
                        p.dot(xf, py * 2.0, pal.ink_text);
                        if (u + row as i32) % 2 == 0 {
                            p.dot(xf, py * 2.0 + 1.0, pal.ink_text);
                        }
                    }
                }
            }
            // Extra crumpled accordion fold crest behind the cutter during paper jam
            if self.k_smoke > 0.32 && frac > 0.60 && x % 2 == 0 {
                let cy = (base_y - 1.0 - self.k_smoke * 1.4).max(0.5);
                p.set(xf, cy, pal.paper_shade, true);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_printed_stack(
        &self,
        p: &mut Painter,
        pal: &Pal,
        stack_x: f64,
        table_y: f64,
        sw: f64,
        max_h: f64,
        count: f64,
        slide_off: f64,
    ) {
        if sw < 2.0 || table_y < 1.0 {
            return;
        }
        // Bolted iron delivery table supporting the broadsheet stack
        p.rect(stack_x - 0.5, table_y, sw + 1.0, 0.9, pal.iron_mid, false);
        let floor_h = (p.h as f64 - table_y).clamp(0.0, 4.0);
        if floor_h >= 1.2 {
            p.rect(stack_x + 0.3, table_y, 1.0, floor_h, pal.iron_dark, false);
            p.rect(
                stack_x + sw - 1.2,
                table_y,
                1.0,
                floor_h,
                pal.iron_dark,
                false,
            );
        }

        let sh_u = count.clamp(1.2, max_h.max(1.5)).ceil() as usize;
        let sx = stack_x + slide_off;
        for row in 0..sh_u {
            let sy = table_y - 1.0 - row as f64;
            if sy < 0.0 {
                break;
            }
            let is_top = row + 1 == sh_u;
            let c = if is_top {
                pal.paper_hi
            } else if row % 2 == 0 {
                pal.paper
            } else {
                pal.paper_shade
            };
            p.rect(sx, sy, sw, 1.0, c, true);
            // Crisp alternating ink-edge notch ticks on side of broadsheet stack
            if !is_top && sw >= 4.0 && row % 2 == 1 {
                p.dot(sx + sw * 0.25, sy * 2.0, pal.ink_text);
                p.dot(sx + sw * 0.72, sy * 2.0, pal.ink_text);
            }
            if is_top {
                // Bright colored front-page masthead headline sitting on top!
                let head_w = (sw * 0.58).max(1.2);
                p.rect(sx + 0.3, sy, head_w, 1.0, pal.spot_ink, true);
                if sw >= 6.0 {
                    p.set(sx + sw - 1.8, sy, pal.photo_box, true);
                }
                if sw >= 4.0 {
                    p.dot(sx + sw - 0.9, sy * 2.0, pal.ink_text);
                }
            }
        }
        // Subtle brass twine-tie glint across sliding finished bundle!
        if slide_off > 0.35 && sh_u >= 2 {
            let tx = sx + sw * 0.5;
            p.rect(
                tx,
                (table_y - sh_u as f64).max(0.0),
                0.7,
                sh_u as f64,
                pal.brass_hi,
                true,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_pneumatic_tubes(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        tube_y: f64,
        bed_y: f64,
        bed_x0: f64,
        bed_x1: f64,
    ) {
        let w = p.w as f64;
        // Gleaming arched brass overhead pneumatic copy-tube rail
        if p.h >= 10 && w >= 20.0 {
            let x0 = 2.0;
            let x1 = (w - 3.0).max(3.0);
            let segs = 12usize;
            let mut px = x0;
            let mut py = (tube_y + 0.5) * 2.0;
            for i in 1..=segs {
                let f = i as f64 / segs as f64;
                let nx = lerp(x0, x1, f);
                let arch = -(f * PI).sin() * 0.45;
                let ny = (tube_y + 0.5 + arch) * 2.0;
                dot_line(
                    p,
                    px,
                    py,
                    nx,
                    ny,
                    if i % 3 == 0 { pal.brass_hi } else { pal.brass },
                );
                px = nx;
                py = ny;
            }
            // Station end-flanges
            p.set(x0, tube_y + 0.4, pal.brass_dk, true);
            p.set(x1, tube_y + 0.4, pal.brass_dk, true);
        }

        let show_tube = p.h >= 10;
        let bed_span = (bed_x1 - bed_x0).max(4.0);
        for m in &self.crew.mates {
            if m.here <= 0.05 {
                continue;
            }
            let slot = m.slot % 4;
            let mc = companion_color(m.slot, m.seed);
            let active = !resting(Some(m)) && !failed(Some(m)) && !m.waiting;
            let wait_blink = m.waiting && beckon(m, d.t);
            let col = if failed(Some(m)) {
                pal.smudge
            } else if m.waiting {
                if wait_blink {
                    0xffe878
                } else {
                    mix(mc, pal.brass, 0.52)
                }
            } else if resting(Some(m)) {
                mix(mc, pal.iron_mid, 0.48)
            } else {
                mc
            };

            if show_tube {
                let f = self.canister_x[slot];
                let cx = lerp(2.5, (w - 3.5).max(3.0), f);
                let arch = -(f * PI).sin() * 0.45;
                let cy = (tube_y + 0.45 + arch).max(0.5);
                p.set(cx, cy, col, true);
                if p.w >= 30 && active {
                    let tail = (cx - self.canister_dir[slot]).clamp(1.5, (w - 2.5).max(2.0));
                    p.set(tail, cy, pal.brass_hi, true);
                }
                if wait_blink {
                    p.lamp(cx, cy, 0xffe878);
                } else if finished(Some(m)) {
                    p.dot(cx, (cy * 2.0 - 1.0).max(0.0), 0xffffff);
                } else if failed(Some(m)) {
                    p.dot(cx, (cy * 2.0 - 1.0).max(0.0), pal.smudge);
                }
            }

            // Matching small status indicator LED along the bolted press bedplate!
            let lx = bed_x0 + ((slot as f64 + 0.5) / 4.0) * bed_span;
            if wait_blink {
                p.lamp(lx, bed_y, 0xffe878);
            } else if active {
                p.lamp(lx, bed_y, mc);
            } else {
                p.set(lx, bed_y, col, true);
            }
        }
    }

    fn draw_puffs(&self, p: &mut Painter, pal: &Pal) {
        for pf in &self.puffs {
            let k = clamp01(pf.life / pf.max_life.max(1.0));
            let col = mix(pal.smudge, pal.iron_dark, (1.0 - k) * 0.45);
            blend_px(p, pf.x, pf.y, col, k * 0.72, false);
            if k > 0.30 {
                p.dot(pf.x, pf.y * 2.0, col);
            }
        }
    }

    fn draw_signal_beacon(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        bx: f64,
        by: f64,
        work: f64,
    ) {
        if self.k_smoke > 0.25 {
            // Classic press jam: blinking red halt beacon!
            let on = ((d.t as usize) / 6) % 2 == 0;
            let col = if on { pal.halt_red } else { pal.halt_red_dim };
            p.lamp(bx, by, col);
            if on {
                soft_orb(p, bx, by, 3.0, pal.halt_red, 0.34 * self.k_smoke, true);
            }
        } else if work > 0.72 {
            // Peak "EXTRA! EXTRA! STOP THE PRESSES!" bright green press-run signal lamp!
            let on = ((d.t as usize) / 5) % 2 == 0;
            let col = if on { pal.run_green } else { pal.run_green_dim };
            p.lamp(bx, by, col);
            if on {
                soft_orb(p, bx, by, 3.2, pal.run_green, 0.32, true);
            }
        }
    }

    fn render_band(&self, p: &mut Painter, d: &PixelDials, pal: &Pal, work: f64, at_rest: bool) {
        let w = p.w as f64;
        let h = p.h as f64;
        let floor_h = if p.h >= 18 { 2 } else { 1 };
        let floor_y = p.h.saturating_sub(floor_h).max(3);
        let floor_yf = floor_y as f64;
        let breath = 0.52 + 0.48 * (d.t * 0.075 + self.seed).sin();
        let blur = if at_rest {
            0.0
        } else {
            clamp01((work - 0.55) / 0.45)
        };
        // Subtle deterministic mechanical vibration strictly at peak press run (zero at idle!)
        let vib = if !at_rest && work > 0.74 && self.k_smoke < 0.35 && p.h >= 14 {
            if (d.t as usize) % 2 == 0 {
                0.16
            } else {
                -0.16
            }
        } else {
            0.0
        };

        // Guard extreme panoramic banners (e.g. 120×5 => w=240, h=10) so drums stay visually round!
        let max_unit_w = if w <= 26.0 {
            w
        } else {
            (h * 4.4).clamp(26.0, w)
        };
        let is_panoramic = w > max_unit_w + 30.0;
        let ox = if is_panoramic {
            (w - max_unit_w * 1.45).max(2.0) * 0.5
        } else {
            0.0
        };
        let uw = if is_panoramic {
            (max_unit_w * 1.45).min(w - 4.0)
        } else {
            w
        };

        // 1. Pressroom brick bay, steel ceiling I-beam, tall sash windows + daylight shafts / night sky
        let star_clear_y = (floor_y * 38 / 100).max(2);
        self.draw_wall(p, d, pal, floor_y, star_clear_y, false);

        // Pressroom floor & heavy bolted cast-iron bedplate
        p.rect(0.0, floor_yf, w, floor_h as f64, pal.floor, false);

        // 2. Monumental rotary press landmarks filling the entire active width & height!
        let roll_x = ox + (uw * 0.145).clamp(2.2, (uw * 0.24).max(2.2));
        let drum_x = ox + (uw * 0.465).clamp(roll_x - ox + 3.5, (uw - 5.0).max(roll_x - ox + 3.5));
        let cut_x = ox + (uw * 0.655).clamp(drum_x - ox + 2.4, (uw - 3.6).max(drum_x - ox + 2.4));
        let stack_x = ox + (uw * 0.815).clamp(cut_x - ox + 2.0, (uw - 2.2).max(cut_x - ox + 2.0));

        // Visually round BIG cylinder radii (`rx ≈ 2.0 * ry`) proportional to press height!
        let avail_h = (floor_yf - if p.h >= 16 { 3.2 } else { 1.4 }).max(2.6);
        let drum_ry = (avail_h * 0.225).clamp(0.85, 3.8);
        let drum_rx = (drum_ry * 2.02).clamp(1.6, ((cut_x - drum_x) * 0.58).max(1.8));
        let nip_y = (floor_yf - drum_ry * 1.48 - if p.h >= 16 { 1.1 } else { 0.4 }).max(2.1);
        let upper_y = nip_y - drum_ry * 0.96 + vib;
        let lower_y = nip_y + drum_ry * 0.96;

        // Heavy cast-iron bolted bedplate spanning beneath the entire press!
        let bed_x0 = (roll_x - drum_rx).max(0.0);
        let bed_x1 = (stack_x + uw * 0.16).min(w);
        p.rect(
            bed_x0,
            (floor_yf - 0.8).max(1.0),
            (bed_x1 - bed_x0).max(4.0),
            1.2,
            pal.bedplate,
            false,
        );

        // 3. Emerald-shaded industrial pendant lamps casting volumetric warm pools onto rollers!
        let lamp_y = if p.h >= 18 {
            2.0
        } else if p.h >= 12 {
            1.0
        } else {
            0.0
        };
        let draw_dust = p.h >= 12;
        self.draw_pendant_lamp(
            p,
            d,
            pal,
            drum_x,
            lamp_y,
            (floor_yf - lamp_y).max(2.0),
            breath,
            draw_dust,
        );
        if p.w >= 52 && p.h >= 10 {
            self.draw_pendant_lamp(
                p,
                d,
                pal,
                stack_x + 2.5,
                lamp_y,
                (floor_yf - lamp_y).max(2.0),
                breath,
                draw_dust,
            );
        }
        if is_panoramic {
            self.draw_pendant_lamp(
                p,
                d,
                pal,
                (ox * 0.55).max(4.0),
                lamp_y,
                (floor_yf - lamp_y).max(2.0),
                breath,
                false,
            );
            self.draw_pendant_lamp(
                p,
                d,
                pal,
                (w - ox * 0.55).min(w - 4.0),
                lamp_y,
                (floor_yf - lamp_y).max(2.0),
                breath,
                false,
            );
        }

        // Extra reserve jumbo paper reels (left) & finished newspaper pallets (right) on panoramic banners!
        if is_panoramic && ox >= 14.0 {
            let res_ry = (avail_h * 0.34).clamp(1.6, 3.6);
            let res_rx = res_ry * 2.0;
            self.draw_paper_reel(
                p,
                pal,
                (ox * 0.46).max(res_rx + 1.5),
                floor_yf - res_ry - 0.6,
                res_rx,
                res_ry,
                floor_yf,
                self.seed,
            );
            if ox >= res_rx * 4.5 + 14.0 {
                self.draw_paper_reel(
                    p,
                    pal,
                    ox - res_rx - 6.0,
                    floor_yf - res_ry - 0.6,
                    res_rx,
                    res_ry,
                    floor_yf,
                    self.seed + 1.4,
                );
            }
            let pal_x = (ox + uw + 5.0).min(w - 10.0);
            let pal_w = (ox - 8.0).clamp(5.0, 14.0);
            self.draw_printed_stack(
                p,
                pal,
                pal_x,
                floor_yf - 0.8,
                pal_w,
                (avail_h * 0.72).max(2.5),
                4.0,
                0.0,
            );
            if pal_x + pal_w * 2.0 + 10.0 < w {
                self.draw_printed_stack(
                    p,
                    pal,
                    pal_x + pal_w + 6.0,
                    floor_yf - 0.8,
                    pal_w,
                    (avail_h * 0.72).max(2.5),
                    3.0,
                    0.0,
                );
            }
        }

        // 4. Overhead brass pneumatic companion copy-tubes + matching bedplate indicator LEDs!
        let tube_y = if p.h >= 16 { 1.2 } else { 0.8 };
        self.draw_pneumatic_tubes(p, d, pal, tube_y, floor_yf, drum_x - drum_rx * 1.4, cut_x);

        // 5. Massive bolted cast-iron triangular arched A-frame side press trusses!
        let frame_half = (drum_rx * 1.42).clamp(2.4, 11.5);
        let fx0 = drum_x - frame_half;
        let fx1 = drum_x + frame_half;
        let frame_top = (upper_y - drum_ry - if p.h >= 16 { 2.8 } else { 1.2 }).max(1.0);
        let fh_span = (floor_yf - frame_top).max(2.0);

        // Optional rear spoked cast-iron flywheel protruding cleanly on spacious bands!
        if p.w >= 54 && p.h >= 14 {
            let fw_r = (drum_rx * 0.76).clamp(2.8, 5.8);
            self.draw_flywheel(
                p,
                pal,
                fx0 - 0.6,
                lower_y - 0.4,
                fw_r,
                self.drum_angle * 1.25,
                blur,
            );
        }

        // Sloped triangular cast-iron A-frame trusses + interior arched recess
        let fy0_u = frame_top.floor().max(0.0) as usize;
        let fy1_u = (floor_yf.ceil() as usize).min(p.h);
        for y in fy0_u..fy1_u {
            let f = ((y as f64 - frame_top) / fh_span).clamp(0.0, 1.0);
            let taper = (1.0 - f) * (frame_half * 0.24).min(2.4);
            let lx = fx0 + taper;
            let rx = fx1 - taper - 1.0;
            let leg_w = if p.w >= 56 { 2.0 } else { 1.2 };
            p.rect(lx, y as f64, leg_w, 1.0, pal.iron_dark, false);
            p.rect(
                rx - (leg_w - 1.0),
                y as f64,
                leg_w,
                1.0,
                pal.iron_dark,
                false,
            );
            if p.w >= 40 {
                p.set(lx + leg_w * 0.5, y as f64, pal.iron_mid, false);
                p.set(rx, y as f64, pal.iron_mid, false);
            }
        }
        // Horizontal bolted cross-tie beams & steel rivets
        p.rect(
            fx0 + frame_half * 0.22,
            frame_top,
            (frame_half * 1.56).max(3.0),
            1.0,
            pal.iron_mid,
            true,
        );
        p.rect(
            fx0,
            (nip_y - 0.2).max(1.0),
            frame_half * 2.0,
            0.8,
            pal.iron_mid,
            false,
        );
        p.rect(
            fx0 - 0.8,
            (floor_yf - 1.2).max(1.0),
            frame_half * 2.0 + 1.6,
            1.2,
            pal.iron_mid,
            false,
        );
        if p.w >= 40 && p.h >= 12 {
            // Gleaming chrome truss rivets
            p.set(fx0 + 1.2, frame_top + 1.5, pal.iron_hi, true);
            p.set(fx1 - 1.8, frame_top + 1.5, pal.iron_hi, true);
            p.set(fx0 + 0.5, floor_yf - 1.2, pal.chrome_lo, true);
            p.set(fx1 - 1.2, floor_yf - 1.2, pal.chrome_lo, true);
            // Brass hand-pressure adjustment wheel perched on left A-frame shoulder!
            let wh_x = fx0 + 0.4;
            let wh_y = (frame_top + 0.2).max(1.0);
            dot_ring(
                p,
                wh_x,
                wh_y * 2.0,
                if p.w >= 64 { 1.8 } else { 1.2 },
                pal.brass_hi,
            );
            p.set(wh_x, wh_y, pal.brass, true);
        }

        // Press-run green signal beacon (level 8–10) or red jam halt beacon (`Smoke`)
        self.draw_signal_beacon(p, d, pal, fx1 - 1.0, (frame_top - 0.9).max(0.2), work);

        // 6. Left: HUGE blank ivory jumbo paper reel (shrinks subtly while feeding; gleaming full at rest!)
        let spool_k = if at_rest {
            1.0
        } else {
            1.0 - self.roll_used * 0.11
        };
        let roll_ry = (avail_h * 0.36 * spool_k).clamp(1.1, 5.2);
        let roll_rx = (roll_ry * 1.98).clamp(1.8, ((drum_x - roll_x) * 0.46).max(2.0));
        let roll_y = (floor_yf - roll_ry - if p.h >= 14 { 1.0 } else { 0.4 }).max(1.5);
        self.draw_paper_reel(
            p,
            pal,
            roll_x,
            roll_y,
            roll_rx,
            roll_ry,
            floor_yf,
            self.drum_angle * 0.42,
        );

        // 7. Dramatic wide S-curve blank paper web sweeping from jumbo reel into roller nip!
        let web_thick_f = if p.h >= 16 { 1.8 } else { 1.0 };
        let s_start_x = roll_x + roll_rx * 0.55;
        let s_start_y = (roll_y - roll_ry * 0.72).max(1.0);
        let mid_span = (drum_x - drum_rx * 0.45 - s_start_x).max(2.0);
        if p.w >= 32 && p.h >= 10 {
            let g1x = s_start_x + mid_span * 0.34;
            let g1y = (roll_y - roll_ry * 1.05).max(frame_top + 0.5);
            let g2x = s_start_x + mid_span * 0.72;
            let g2y = (nip_y + drum_ry * 0.82).min(floor_yf - 1.5);
            self.draw_s_curve_web(
                p,
                pal,
                [
                    (s_start_x, s_start_y),
                    (g1x, g1y),
                    (g2x, g2y),
                    (drum_x, nip_y),
                ],
                web_thick_f,
            );
        } else {
            // Crisp compact feed slope into nip on tiny grids
            let ux0 = s_start_x.floor().max(0.0) as usize;
            let ux1 = (drum_x.ceil() as usize).min(p.w.saturating_sub(1));
            for x in ux0..=ux1 {
                let f = if ux1 > ux0 {
                    (x - ux0) as f64 / (ux1 - ux0) as f64
                } else {
                    0.0
                };
                let py = lerp(s_start_y, nip_y, f) - (f * PI * 2.0).sin() * 0.45;
                p.set(
                    x as f64,
                    py.clamp(0.5, (floor_yf - 1.0).max(0.5)),
                    pal.paper_hi,
                    true,
                );
            }
        }

        // Peak level 8–10 ("EXTRA! EXTRA!"): Secondary upper double-stream web deck!
        if !at_rest && work > 0.72 && p.h >= 12 {
            let hi_y = (upper_y - drum_ry * 0.35).max(1.8);
            let bx0 = (roll_x + roll_rx * 0.25).floor().max(0.0) as usize;
            let bx1 = (cut_x.ceil() as usize).min(p.w.saturating_sub(1));
            for x in bx0..=bx1 {
                let xf = x as f64;
                if xf < drum_x {
                    p.set(xf, hi_y, pal.paper, true);
                } else {
                    let ph = ((xf - self.web_off * 1.18).floor() as i32).rem_euclid(6);
                    if ph < 2 {
                        p.set(xf, hi_y, pal.spot_ink, true);
                    } else {
                        p.set(xf, hi_y, pal.paper, true);
                        if ph != 5 {
                            p.dot(xf, hi_y * 2.0, pal.ink_text);
                        }
                    }
                }
            }
            // Gleaming brass overhead wire guides carrying fluttering extra broadsheets!
            dot_line(
                p,
                cut_x,
                hi_y * 2.0,
                (stack_x + 3.0).min(w - 1.0),
                (hi_y - 1.6).max(0.8) * 2.0,
                pal.brass_hi,
            );
        }

        // 8. Printed output ribbon (visibly stamped miniature broadsheets: masthead, text cols, photo box!)
        let web_rows: usize = if p.h >= 21 {
            3
        } else if p.h >= 13 {
            2
        } else {
            1
        };
        let web_top_y = (nip_y - web_rows.saturating_sub(1) as f64 * 0.45).max(1.2);
        self.draw_printed_web_h(
            p,
            pal,
            drum_x + drum_rx * 0.2,
            cut_x,
            web_top_y,
            web_rows,
            floor_yf,
            at_rest,
        );

        // 9. Twin towering counter-rotating chrome impression & plate cylinders!
        // Lower heavy impression cylinder (-drum_angle)
        self.draw_press_drum(
            p,
            drum_x,
            lower_y,
            drum_rx * 0.96,
            drum_ry * 0.94,
            pal.chrome_mid,
            pal.chrome_lo,
            pal.iron_dark,
            pal.brass,
            None,
            -self.drum_angle,
            blur,
        );
        // Upper engraved plate cylinder (+drum_angle) with wet rotating spot-ink plate wrap!
        self.draw_press_drum(
            p,
            drum_x,
            upper_y,
            drum_rx,
            drum_ry,
            pal.chrome_hi,
            pal.chrome_mid,
            pal.chrome_lo,
            pal.brass_hi,
            Some(pal.spot_ink),
            self.drum_angle,
            blur,
        );
        // Extra diagonal offset/delivery roller on wide spacious bands (w >= 64)
        if uw >= 64.0 && p.h >= 16 {
            let off_x = drum_x + drum_rx * 1.18;
            let off_y = nip_y - drum_ry * 0.72;
            self.draw_press_drum(
                p,
                off_x,
                off_y,
                (drum_rx * 0.56).max(2.0),
                (drum_ry * 0.54).max(1.1),
                pal.chrome_hi,
                pal.chrome_mid,
                pal.iron_mid,
                pal.brass,
                None,
                -self.drum_angle * 1.4,
                blur,
            );
        }

        // 10. Vibrant spot-color ink fountain trough & twin rotating inked transfer rollers!
        let tray_y = (upper_y - drum_ry - if p.h >= 16 { 2.2 } else { 1.1 }).max(0.6);
        let transfer_y = if p.h >= 14 {
            upper_y - drum_ry * 0.95 - 0.5
        } else {
            tray_y
        };
        let tray_w = (drum_rx * 1.62).clamp(3.0, 11.0);
        self.draw_ink_fountain(
            p,
            pal,
            drum_x,
            tray_y,
            tray_w,
            transfer_y,
            self.drum_angle,
            work,
        );

        // 11. Exposed interlocking counter-rotating gear train on the cast-iron press cheek!
        // Spaced by exact pitch-radius sum in dot coords so adjacent teeth physically mesh!
        if p.w >= 40 && p.h >= 12 {
            let g_r1 = (drum_ry * 0.90).clamp(1.7, 3.0);
            let gx = fx0 + (frame_half * 0.22).clamp(0.8, 2.2);
            let g1_y = nip_y - g_r1 * 0.52;
            let g2_y = nip_y + g_r1 * 0.52;
            self.draw_gear(
                p,
                gx,
                g1_y,
                g_r1,
                10,
                self.drum_angle,
                pal.brass_hi,
                pal.brass_dk,
                blur,
            );
            self.draw_gear(
                p,
                gx,
                g2_y,
                g_r1,
                10,
                -self.drum_angle + PI / 10.0,
                pal.chrome_mid,
                pal.iron_dark,
                blur,
            );
            // Third meshing upper pinion driving the wet ink rollers in opposite rotation!
            if p.w >= 56 && p.h >= 16 {
                let g_r3 = (g_r1 * 0.70).max(1.5);
                let g3_y = (g1_y - (g_r1 + g_r3) * 0.52).max(frame_top + 1.0);
                self.draw_gear(
                    p,
                    gx,
                    g3_y,
                    g_r3,
                    7,
                    -self.drum_angle * (10.0 / 7.0) + PI / 7.0,
                    pal.brass,
                    pal.iron_hi,
                    blur,
                );
            }
        }

        // 12. Mechanical rotary / guillotine cutter blade with crisp steel snap flash!
        let guard_top = (web_top_y - 1.6).max(0.6);
        p.rect(
            cut_x - 0.4,
            guard_top,
            1.4,
            (floor_yf - guard_top).max(2.0),
            pal.iron_dark,
            false,
        );
        let blade_drop = if self.cutter_flash > 0.05 {
            1.35 * self.cutter_flash
        } else {
            0.0
        };
        let blade_col = if self.cutter_flash > 0.25 {
            0xffffff
        } else {
            pal.chrome_hi
        };
        p.rect(
            cut_x - 0.3,
            (guard_top + 0.4 + blade_drop).min(floor_yf - 1.2),
            1.0,
            (web_rows as f64 * 0.75).max(1.0),
            blade_col,
            true,
        );
        if self.cutter_flash > 0.45 {
            p.dot(cut_x, (web_top_y + 0.4) * 2.0, 0xffffff);
        }

        // 13. Angled shingled output conveyor & marching cut broadsheet pages!
        let min_tbl = web_top_y + 0.6;
        let table_raw = floor_yf - if p.h >= 16 { 1.6 } else { 0.9 };
        let table_y = if floor_yf <= min_tbl {
            floor_yf
        } else {
            table_raw.clamp(min_tbl, floor_yf)
        };
        let conv_x0 = cut_x + 0.8;
        let conv_x1 = (stack_x - 0.4).max(conv_x0 + 1.5);
        let conv_y0 = (web_top_y + web_rows as f64 * 0.65).min(table_y);
        let conv_y1 = table_y - 0.4;
        let c_steps = (conv_x1 - conv_x0).ceil().max(1.0) as usize;
        for i in 0..=c_steps {
            let f = i as f64 / c_steps.max(1) as f64;
            let cx = lerp(conv_x0, conv_x1, f);
            let cy = lerp(conv_y0, conv_y1, f);
            p.set(cx, cy, pal.belt, false);
            if !at_rest && (i + (self.web_off * 0.9) as usize) % 3 == 0 {
                p.dot(cx, cy * 2.0 + 1.0, pal.chrome_lo);
            }
        }
        // Brass conveyor return rollers
        p.set(conv_x0, conv_y0, pal.brass, true);
        p.set(conv_x1, conv_y1, pal.brass, true);

        // Freshly printed shingled broadsheet sheets gliding cleanly down onto the stack!
        let sheet_w = if uw >= 56.0 { 3.0 } else { 2.0 };
        for sh in &self.sheets {
            let sx = lerp(conv_x0, stack_x + 0.5, sh.prog);
            let sy = if sh.overhead {
                let hi_y = (upper_y - drum_ry * 0.35).max(1.6);
                lerp(hi_y, (hi_y - 1.6).max(0.8), sh.prog) + (sh.flutter * 0.65).sin() * 0.55
            } else {
                lerp(conv_y0 - 0.9, conv_y1 - 1.1, sh.prog) - (sh.prog * PI).sin() * 0.35
            };
            p.rect(sx, sy.max(0.2), sheet_w, 1.0, pal.paper_hi, true);
            if sh.headline {
                p.set(sx + sheet_w - 1.0, sy.max(0.2), pal.spot_ink, true);
            }
            p.dot(sx + 0.4, sy.max(0.2) * 2.0, pal.ink_text);
        }

        // 14. Thick rising finished broadsheet stack on delivery table!
        let sw = (ox + uw - stack_x - 1.0).clamp(2.4, 15.0);
        let max_stack_h = (table_y - if p.h >= 14 { 3.2 } else { 1.8 }).clamp(2.0, 13.0);
        let slide_off = self.bundle_slide * (sw * 0.55).clamp(3.0, 7.0);
        self.draw_printed_stack(
            p,
            pal,
            stack_x,
            table_y,
            sw,
            max_stack_h,
            self.stack_count,
            slide_off,
        );

        // 15. Smoke tint / failed companion drifting ink-smudge puffs
        self.draw_puffs(p, pal);
    }

    fn render_tall(&self, p: &mut Painter, d: &PixelDials, pal: &Pal, work: f64, at_rest: bool) {
        let w = p.w as f64;
        let h = p.h as f64;
        let floor_h = if p.h >= 40 { 4 } else { 2 };
        let floor_y = p.h.saturating_sub(floor_h).max(8);
        let floor_yf = floor_y as f64;
        let breath = 0.52 + 0.48 * (d.t * 0.075 + self.seed).sin();
        let blur = if at_rest {
            0.0
        } else {
            clamp01((work - 0.55) / 0.45)
        };

        // 1. Towering pressroom bay wall, steel ceiling beam & tall factory sash windows
        let top_beam_y = (h * 0.19).clamp(6.0, 22.0);
        self.draw_wall(
            p,
            d,
            pal,
            floor_y,
            (top_beam_y as usize).saturating_sub(1),
            true,
        );
        p.rect(0.0, floor_yf, w, floor_h as f64, pal.floor, false);
        p.rect(
            1.0,
            (floor_yf - 1.0).max(1.0),
            (w - 2.0).max(2.0),
            1.4,
            pal.bedplate,
            false,
        );

        // 2. Twin glowing emerald-shaded pendant lamps + arched overhead brass pneumatic copy-tubes!
        let lamp_y = (top_beam_y * 0.48).clamp(2.0, 9.0);
        self.draw_pendant_lamp(
            p,
            d,
            pal,
            w * 0.28,
            lamp_y,
            (h * 0.30).clamp(6.0, 26.0),
            breath,
            true,
        );
        self.draw_pendant_lamp(
            p,
            d,
            pal,
            w * 0.72,
            lamp_y,
            (h * 0.30).clamp(6.0, 26.0),
            breath,
            true,
        );
        self.draw_pneumatic_tubes(p, d, pal, 2.0, floor_yf + 0.6, w * 0.14, w * 0.86);

        // 3. Towering 3-story Hoe double-deck cast-iron A-frame trusses!
        let fx0 = (w * 0.08).round().max(1.0);
        let fx1 = (w * 0.92).round().min(w - 1.0);
        let fw = (fx1 - fx0).max(8.0);
        let deck3_y = (h * 0.30).round(); // Story 3: upper ink & plate deck
        let deck2_y = (h * 0.53).round(); // Story 2: lower perfecting / impression deck
        let folder_y = (h * 0.70).round(); // Story 1: former funnel + cutter -> stack + base jumbo reel

        // Heavy vertical bolted iron tower columns + arched diagonals + catwalk cross-beams
        let col_w = if w >= 34.0 { 2.0 } else { 1.4 };
        p.rect(
            fx0,
            top_beam_y,
            col_w,
            (floor_yf - top_beam_y).max(4.0),
            pal.iron_dark,
            false,
        );
        p.rect(
            fx1 - col_w,
            top_beam_y,
            col_w,
            (floor_yf - top_beam_y).max(4.0),
            pal.iron_dark,
            false,
        );
        p.rect(fx0, top_beam_y, fw, 1.4, pal.iron_mid, true);
        p.rect(fx0, deck3_y + 5.0, fw, 1.2, pal.iron_mid, false);
        p.rect(fx0, deck2_y + 5.0, fw, 1.2, pal.iron_mid, false);
        // Diagonal cast-iron truss braces
        dot_line(
            p,
            fx0 + 1.0,
            (top_beam_y + 1.0) * 2.0,
            fx0 + fw * 0.25,
            deck3_y * 2.0,
            pal.iron_hi,
        );
        dot_line(
            p,
            fx1 - 1.0,
            (top_beam_y + 1.0) * 2.0,
            fx1 - fw * 0.25,
            deck3_y * 2.0,
            pal.iron_hi,
        );
        // Rivet highlights along the side tower columns
        let mut ry = (top_beam_y + 3.0) as usize;
        while ry < floor_y.saturating_sub(2) {
            p.set(fx0 + 0.5, ry as f64, pal.iron_hi, false);
            p.set(fx1 - 1.2, ry as f64, pal.iron_hi, false);
            ry += 6;
        }
        // Brass hand-pressure wheel on upper-left tower shoulder
        dot_ring(p, fx0 + 1.2, (top_beam_y + 0.5) * 2.0, 2.0, pal.brass_hi);

        // Crowning green press-run beacon (level 8–10) or red jam halt beacon (`Smoke`)
        self.draw_signal_beacon(p, d, pal, w * 0.5, (top_beam_y - 1.4).max(1.0), work);

        // Spoked flywheel tucked cleanly behind Story 2 right truss
        if w >= 28.0 && h >= 44.0 {
            self.draw_flywheel(
                p,
                pal,
                fx1 - col_w - 3.5,
                deck2_y + 1.0,
                (w * 0.14).clamp(3.0, 6.0),
                self.drum_angle * 1.2,
                blur,
            );
        }

        // 4. Story 1 (left base): HUGE visually-round blank ivory jumbo paper reel!
        let spool_k = if at_rest {
            1.0
        } else {
            1.0 - self.roll_used * 0.10
        };
        let reel_rx = (w * 0.20 * spool_k).clamp(3.6, 10.5);
        let reel_ry = (reel_rx * 0.50).clamp(1.8, 5.4);
        let reel_x = fx0 + col_w + reel_rx + 0.8;
        let reel_y = (floor_yf - reel_ry - 2.0).max(folder_y + 2.0);
        self.draw_paper_reel(
            p,
            pal,
            reel_x,
            reel_y,
            reel_rx,
            reel_ry,
            floor_yf,
            self.drum_angle * 0.42,
        );

        // Clean BLANK warm-ivory ascending paper web shooting UP left guide from base reel to Story 3!
        let blank_x = (fx0 + col_w + 1.2).min(reel_x - reel_rx * 0.35);
        let b_y0 = (deck3_y - 2.0).max(top_beam_y + 2.0) as usize;
        let b_y1 = (reel_y as usize).min(p.h);
        for y in b_y0..b_y1 {
            let yf = y as f64;
            let wave = ((yf - deck3_y) * 0.14).sin() * 0.65;
            p.set(blank_x + wave, yf, pal.paper_hi, true);
            p.set(blank_x + wave + 1.0, yf, pal.paper, true);
        }
        // Upper curve crossing cleanly from left ascending blank guide into Story 3 ink nip!
        let nip_x = w * 0.50;
        let top_loop_y = (deck3_y - 2.5).max(top_beam_y + 2.0);
        self.draw_s_curve_web(
            p,
            pal,
            [
                (blank_x, top_loop_y + 1.0),
                (blank_x + fw * 0.18, top_loop_y - 1.4),
                (nip_x - fw * 0.10, top_loop_y + 1.0),
                (nip_x, deck3_y),
            ],
            1.6,
        );

        // 5. Wide vertical cascading PRINTED broadsheet S-web from Story 3 -> Story 2 -> Folder!
        let web_w = (fw * 0.34).clamp(5.0, 15.0);
        let wy_start = deck3_y.floor().max(0.0) as usize;
        let wy_end = (folder_y.ceil() as usize).min(p.h);
        let page_h = if wy_end.saturating_sub(wy_start) >= 24 {
            9
        } else {
            7
        };
        for y in wy_start..wy_end {
            let yf = y as f64;
            let f = if wy_end > wy_start {
                (y - wy_start) as f64 / (wy_end - wy_start) as f64
            } else {
                0.0
            };
            // Graceful S-curve meander threading through Story 2 cylinder deck!
            let s_off = (f * TAU).sin() * (fw * 0.08).min(3.0);
            let jam_x = if self.k_smoke > 0.18 && yf > deck2_y - 2.0 {
                ((y % 2) as f64 - 0.5) * 3.6 * self.k_smoke
            } else {
                0.0
            };
            let wx = (w * 0.54 - web_w * 0.5 + s_off + jam_x)
                .clamp(fx0 + 2.0, (fx1 - web_w - 2.0).max(fx0 + 2.0));
            let row_u = if at_rest {
                ((y - wy_start) as i32).rem_euclid(page_h)
            } else {
                ((yf - self.web_off).floor() as i32).rem_euclid(page_h)
            };

            if row_u == page_h - 1 {
                // Crisp horizontal page fold / cut perforation seam
                p.rect(wx, yf, web_w, 1.0, pal.paper_shade, true);
            } else if row_u == 0 || (page_h >= 9 && row_u == 1) {
                // Full-width bold session-colored MASTHEAD banner!
                p.rect(wx, yf, web_w, 1.0, pal.paper_hi, true);
                p.rect(
                    wx + 0.6,
                    yf,
                    (web_w - 1.2).max(2.0),
                    1.0,
                    if row_u == 0 {
                        pal.spot_ink
                    } else {
                        pal.spot_hi
                    },
                    true,
                );
            } else {
                p.rect(wx, yf, web_w, 1.0, pal.paper, true);
                // Right inset miniature halftone greyscale photo box!
                let has_photo =
                    web_w >= 8.0 && (row_u == 3 || row_u == 4 || (page_h >= 9 && row_u == 5));
                let photo_x = wx + web_w * 0.58;
                let photo_w = (web_w * 0.34).max(2.0);
                if has_photo {
                    p.rect(photo_x, yf, photo_w, 1.0, pal.photo_box, true);
                }
                // Crisp left (and full-width lower) braille text columns!
                let text_end = if has_photo {
                    (web_w * 0.48) as usize
                } else {
                    (web_w - 1.2).max(2.0) as usize
                };
                for dx in 1..text_end {
                    if (dx + row_u as usize) % 2 == 0 {
                        p.dot(wx + dx as f64, yf * 2.0, pal.ink_text);
                    }
                }
            }
        }

        // Peak double-stream side guide ribbon humming on levels 8–10!
        if !at_rest && work > 0.72 && w >= 28.0 {
            let rx_hi = (fx1 - col_w - 2.6).max(w * 0.72);
            for y in wy_start..wy_end {
                let yf = y as f64;
                let ph = ((yf - self.web_off * 1.22).floor() as i32).rem_euclid(6);
                let col = if ph == 0 { pal.spot_ink } else { pal.paper };
                p.set(rx_hi, yf, col, true);
                if ph > 1 && ph < 5 {
                    p.dot(rx_hi, yf * 2.0, pal.ink_text);
                }
            }
        }

        // 6. Stories 3 & 2: Giant stacked counter-rotating chrome drum decks + ink fountains + gear trains!
        let dr_rx = (fw * 0.21).clamp(3.0, 8.2);
        let dr_ry = (dr_rx * 0.50).clamp(1.5, 4.1);
        for (deck_idx, dy) in [deck3_y, deck2_y].iter().enumerate() {
            let dir = if deck_idx == 0 { 1.0 } else { -1.0 };
            let lx = w * 0.39;
            let rx = w * 0.65;
            // Left plate cylinder (spot-color wet engraved wrap!)
            self.draw_press_drum(
                p,
                lx,
                *dy,
                dr_rx,
                dr_ry,
                pal.chrome_hi,
                pal.chrome_mid,
                pal.chrome_lo,
                pal.brass_hi,
                Some(pal.spot_ink),
                self.drum_angle * dir,
                blur,
            );
            // Right counter-rotating impression cylinder!
            self.draw_press_drum(
                p,
                rx,
                *dy,
                dr_rx * 0.94,
                dr_ry * 0.94,
                pal.chrome_mid,
                pal.chrome_lo,
                pal.iron_dark,
                pal.brass,
                None,
                -self.drum_angle * dir,
                blur,
            );
            // Vibrant spot-color ink fountain trough crowning Story 3 (and secondary color bar on Story 2)
            let tray_w = (dr_rx * 1.9).clamp(4.0, 14.0);
            self.draw_ink_fountain(
                p,
                pal,
                w * 0.50,
                (*dy - dr_ry - 2.6).max(top_beam_y + 1.2),
                tray_w,
                *dy - dr_ry - 0.7,
                self.drum_angle * dir,
                work,
            );
            // Exposed interlocking brass/iron gear train on left cheek of each drum deck!
            let gr = (dr_ry * 0.82).clamp(1.8, 2.9);
            let gr2 = gr * 0.78;
            self.draw_gear(
                p,
                fx0 + col_w + 1.6,
                *dy - gr * 0.52,
                gr,
                9,
                self.drum_angle * dir,
                pal.brass_hi,
                pal.brass_dk,
                blur,
            );
            self.draw_gear(
                p,
                fx0 + col_w + 1.6,
                *dy + gr2 * 0.52,
                gr2,
                7,
                -self.drum_angle * dir * (9.0 / 7.0) + PI / 7.0,
                pal.chrome_mid,
                pal.iron_dark,
                blur,
            );
        }

        // 7. Story 1 (center-right): Steel folder funnel, snapping cutter, shingled chute & rising stack!
        let fun_cx = w * 0.56;
        let fun_bot = (folder_y + 5.0).min(floor_yf - 4.0);
        dot_line(
            p,
            fun_cx - web_w * 0.55,
            folder_y * 2.0,
            fun_cx - 2.2,
            fun_bot * 2.0,
            pal.chrome_hi,
        );
        dot_line(
            p,
            fun_cx + web_w * 0.55,
            folder_y * 2.0,
            fun_cx + 2.2,
            fun_bot * 2.0,
            pal.chrome_hi,
        );
        // Snapping cutter blade bar
        let cut_col = if self.cutter_flash > 0.2 {
            0xffffff
        } else {
            pal.chrome_hi
        };
        p.rect(fun_cx - 3.0, fun_bot - 0.6, 6.0, 0.9, cut_col, true);

        // Angled shingled delivery conveyor carrying cut sheets to lower-right broadsheet stack!
        let stack_lo = reel_x + reel_rx + 2.0;
        let stack_hi = (w - 8.0).max(2.0);
        let stack_x = if stack_hi <= stack_lo {
            stack_hi
        } else {
            (w * 0.54).clamp(stack_lo, stack_hi)
        };
        let stack_w = (fx1 - col_w - stack_x).clamp(5.0, 18.0);
        let table_y = (floor_yf - 2.0).max(fun_bot + 3.0);
        dot_line(
            p,
            fun_cx,
            fun_bot * 2.0,
            stack_x + stack_w * 0.45,
            (table_y - 2.0) * 2.0,
            pal.belt,
        );
        for sh in &self.sheets {
            let sx = lerp(fun_cx - 1.5, stack_x + 1.5, sh.prog)
                + if sh.overhead {
                    (sh.flutter * 0.6).sin() * 1.4
                } else {
                    0.0
                };
            let sy = lerp(
                fun_bot + 0.5,
                (table_y - self.stack_count).max(fun_bot + 1.0),
                sh.prog,
            );
            p.rect(sx, sy, 3.0, 1.0, pal.paper_hi, true);
            if sh.headline {
                p.set(sx + 2.0, sy, pal.spot_ink, true);
            }
            p.dot(sx + 0.5, sy * 2.0, pal.ink_text);
        }

        let max_sh = (table_y - fun_bot - 1.5).clamp(3.0, 16.0);
        self.draw_printed_stack(
            p,
            pal,
            stack_x,
            table_y,
            stack_w,
            max_sh,
            self.stack_count,
            self.bundle_slide * 5.0,
        );

        self.draw_puffs(p, pal);
    }

    fn render(&self, p: &mut Painter, d: &PixelDials) {
        if p.w == 0 || p.h == 0 {
            return;
        }
        let work = work_factor(&self.ps.dials, d.level);
        let at_rest = self.ps.dials.at_rest();
        let pal = self.palette(d);
        if d.tall {
            self.render_tall(p, d, &pal, work, at_rest);
        } else {
            self.render_band(p, d, &pal, work, at_rest);
        }
    }
}

impl Scene for Printing {
    fn dials(&mut self) -> &mut Dials {
        &mut self.ps.dials
    }

    fn ensure(&mut self, columns: usize, rows: usize) {
        let changed = self.ps.ensure(columns, rows);
        let (w, h) = (columns * 2, rows * 2);
        if changed || w != self.w || h != self.h {
            self.reset_size(w, h);
        }
    }

    fn step(&mut self) {
        let d = self.ps.step();
        let (w, h) = (d.columns * 2, d.rows * 2);
        if w != self.w || h != self.h {
            self.reset_size(w, h);
        }
        let wf = w as f64;
        let hf = h as f64;

        let work = work_factor(&self.ps.dials, d.level);
        self.crew
            .update(&self.ps.dials.agents, self.ps.dials.coverage_boost);
        self.k_smoke = ease_tint(self.k_smoke, d.tint == Tint::Smoke);
        self.k_blue = ease_tint(self.k_blue, d.tint == Tint::Blue);
        self.cutter_flash = (self.cutter_flash - 0.22).max(0.0);

        let rest = self.ps.dials.at_rest();
        let jam_slow = 1.0 - self.k_smoke * 0.70;

        if rest {
            // Monumental press coasts down and rests still with tidy low stack of finished papers!
            self.speed = approach(self.speed, 0.0, 0.12);
            self.stack_count = approach(self.stack_count, 2.5, 0.04);
            self.bundle_slide = approach(self.bundle_slide, 0.0, 0.12);
            self.roll_used = approach(self.roll_used, 0.0, 0.02);
            self.sheets.clear();
        } else {
            let target_spd = (0.16 + work * 0.94) * jam_slow;
            self.speed = approach(self.speed, target_spd, 0.08);
            // ONE shared master crank angle drives every drum, gear, flywheel, roller & web!
            self.drum_angle = (self.drum_angle + self.speed * 0.46) % TAU;
            self.web_off = (self.web_off + self.speed * 0.88) % 420.0;
            self.roll_used = (self.roll_used + self.speed * 0.0014) % 1.0;
            self.cutter_accum += self.speed * 0.29;

            if self.cutter_accum >= 1.0 {
                self.cutter_accum -= 1.0;
                self.cutter_flash = 1.0;
                if self.sheets.len() < 18 {
                    self.sheets.push(Sheet {
                        prog: 0.0,
                        overhead: work > 0.72 && self.rng.f() < 0.44,
                        headline: self.rng.f() < 0.78,
                        flutter: self.rng.f() * TAU,
                    });
                }
            }

            let max_stack = if d.tall {
                (hf * 0.15).clamp(4.0, 14.0)
            } else {
                (hf - if h >= 14 { 4.5 } else { 3.0 }).clamp(2.5, 11.0)
            };

            for sh in &mut self.sheets {
                sh.prog += (0.045 + work * 0.095) * jam_slow;
                sh.flutter += 0.36;
            }
            let before = self.sheets.len();
            self.sheets.retain(|sh| sh.prog < 1.0);
            let landed = before - self.sheets.len();
            if landed > 0 {
                self.stack_count += landed as f64 * 0.52;
                if self.stack_count > max_stack {
                    self.bundle_slide = 1.0;
                    self.stack_count = 2.0;
                }
            }
            self.bundle_slide = approach(self.bundle_slide, 0.0, 0.13);
        }

        // Advance overhead pneumatic copy-tube canisters per active companion
        let mut active_failed = [false; 4];
        for m in &self.crew.mates {
            let slot = m.slot % 4;
            if failed(Some(m)) {
                active_failed[slot] = true;
                if !self.mate_failed_seen[slot] && self.puffs.len() < 26 {
                    let cx = lerp(2.5, (wf - 3.5).max(3.0), self.canister_x[slot]);
                    self.puffs.push(InkPuff {
                        x: cx,
                        y: if d.tall { 2.5 } else { 1.8 },
                        vx: (self.rng.f() - 0.5) * 0.14,
                        vy: -0.09,
                        life: 16.0,
                        max_life: 16.0,
                    });
                }
                continue;
            }
            if resting(Some(m)) || m.waiting {
                continue;
            }
            let spd = if finished(Some(m)) {
                0.055
            } else {
                0.013 + m.busy * 0.024
            };
            self.canister_x[slot] += self.canister_dir[slot] * spd;
            if self.canister_x[slot] > 0.92 {
                self.canister_x[slot] = 0.92;
                self.canister_dir[slot] = -1.0;
            } else if self.canister_x[slot] < 0.08 {
                self.canister_x[slot] = 0.08;
                self.canister_dir[slot] = 1.0;
            }
        }
        self.mate_failed_seen = active_failed;

        // Spawn drifting grey-black ink smudge smoke clouds during press jam (`Smoke` tint)
        if self.k_smoke > 0.16 && self.puffs.len() < 26 && self.rng.f() < self.k_smoke * 0.42 {
            self.puffs.push(InkPuff {
                x: wf * 0.54 + (self.rng.f() - 0.5) * 6.0,
                y: hf * if d.tall { 0.44 } else { 0.52 },
                vx: (self.rng.f() - 0.5) * 0.22,
                vy: -(0.12 + self.rng.f() * 0.18),
                life: 20.0 + self.rng.f() * 20.0,
                max_life: 40.0,
            });
        }
        for pf in &mut self.puffs {
            pf.x += pf.vx;
            pf.y += pf.vy;
            pf.life -= 1.0;
        }
        self.puffs.retain(|pf| pf.life > 0.0 && pf.y >= -1.0);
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
