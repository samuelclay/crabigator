//! Printing: vintage rotary newspaper letterpress — a tactile metaphor for
//! generating tokens. Blank ivory paper unspools through spinning inked drums
//! stamping crisp braille text columns and spot-color headlines, ticks past a
//! guillotine cutter, glides down a conveyor, and flips onto a rising stack.
//! Night becomes a spotlighted late-night newsroom; `Blue` turns into a
//! Prussian-blue architectural blueprint / cyanotype press!

use std::f64::consts::TAU;

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, finished, resting, Crew};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, clamp01, hash, mix};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, blend_px, companion_color, custom_def, dot_line, dot_ring,
    ease_tint, hero_tint, lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("printing", 52.0, |seed| Box::new(Printing::new(seed)));

#[derive(Clone, Debug)]
struct Sheet {
    prog: f64, // 0..1 along conveyor (or overhead wire guide)
    overhead: bool,
    headline: bool,
    flutter: f64,
}

#[derive(Clone, Debug)]
struct InkPuff {
    x: f64, // quadrant pixels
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
    drum_angle: f64,
    web_off: f64,
    cutter_accum: f64,
    cutter_flash: f64,
    stack_count: f64,
    bundle_slide: f64,
    sheets: Vec<Sheet>,
    puffs: Vec<InkPuff>,
    canister_x: [f64; 4],
    canister_dir: [f64; 4],
    k_smoke: f64,
    k_blue: f64,
    w: usize,
    h: usize,
}

struct Pal {
    wall_top: u32,
    wall_bot: u32,
    floor: u32,
    iron_dark: u32,
    iron_mid: u32,
    chrome_hi: u32,
    chrome_lo: u32,
    brass: u32,
    paper: u32,
    paper_shade: u32,
    ink_text: u32,
    spot_ink: u32,
    spot_hi: u32,
    lamp_shade: u32,
    lamp_cone: u32,
    belt: u32,
    smudge: u32,
}

impl Printing {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 61.0 + 31.0),
            crew: Crew::new(4, 24.0, 32.0),
            drum_angle: 0.0,
            web_off: 0.0,
            cutter_accum: 0.0,
            cutter_flash: 0.0,
            stack_count: 2.0,
            bundle_slide: 0.0,
            sheets: Vec::new(),
            puffs: Vec::new(),
            canister_x: [0.18, 0.42, 0.66, 0.84],
            canister_dir: [1.0, -1.0, 1.0, -1.0],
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
        let wall_hue = hue.map(|h| shift_hue(h, -28.0));
        let hi_hue = hue.map(|h| shift_hue(h, 28.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;

        let wall_top = mix(
            wash_tint(0x635d53, wall_hue, 0.58, 0.07),
            wash_tint(0x0c0f17, wall_hue, 0.56, 0.06),
            n,
        );
        let wall_bot = mix(
            wash_tint(0x3f3b34, wall_hue, 0.58, 0.07),
            wash_tint(0x06070c, wall_hue, 0.54, 0.05),
            n,
        );
        let floor = mix(0x282624, 0x090a0e, n * 0.78);
        let iron_dark = mix(0x252a31, 0x101319, n * 0.68);
        let iron_mid = mix(0x3e4650, 0x1e242e, n * 0.62);
        let chrome_hi = mix(0xd2dae2, 0x8ea0b4, n * 0.45);
        let chrome_lo = mix(0x7c8691, 0x424d5c, n * 0.55);
        let brass = mix(0xcfa04c, 0x765824, n * 0.48);

        // `Blue` tint transforms newsprint into a rich Prussian-blue architectural blueprint press!
        let ivory = mix(0xf6eedb, 0xded4bc, n * 0.25);
        let ivory_shade = mix(0xd2c6ae, 0x998f7c, n * 0.38);
        let paper = mix(ivory, 0x154d94, b);
        let paper_shade = mix(ivory_shade, 0x0d3266, b);
        let ink_text = mix(0x22252b, 0xecf7ff, b);

        let spot_base = hero_tint(mix(0xd9422e, 0xf05842, n * 0.25), hue, 0.21);
        let spot_hi_base = hero_tint(0xf78c68, hi_hue, 0.19);
        let spot_ink = mix(spot_base, 0x96e8ff, b);
        let spot_hi = mix(spot_hi_base, 0xe8fbff, b);

        let lamp_shade = wash_tint(mix(0x278a54, 0x1c6e42, n * 0.25), wall_hue, 0.22, 0.08);
        let lamp_cone = mix(0xffe7a8, 0xa8e0ff, b * 0.6);
        let belt = mix(0x313438, 0x15181e, n * 0.65);

        Pal {
            wall_top: apply_tints(wall_top, s, b, 0x4a4c4f, 0.72, 0.58),
            wall_bot: apply_tints(wall_bot, s, b, 0x333538, 0.72, 0.60),
            floor: apply_tints(floor, s, b, 0x222426, 0.65, 0.58),
            iron_dark: apply_tints(iron_dark, s, b, 0x242629, 0.55, 0.52),
            iron_mid: apply_tints(iron_mid, s, b, 0x3a3d42, 0.55, 0.52),
            chrome_hi: apply_tints(chrome_hi, s, b, 0x9ba0a6, 0.52, 0.35),
            chrome_lo: apply_tints(chrome_lo, s, b, 0x62666b, 0.52, 0.45),
            brass: apply_tints(brass, s, b, 0x7c7870, 0.65, 0.45),
            paper: apply_tints(paper, s, 0.0, 0xb6b2a8, 0.55, 0.0),
            paper_shade: apply_tints(paper_shade, s, 0.0, 0x8a867e, 0.55, 0.0),
            ink_text: apply_tints(ink_text, s, 0.0, 0x282a2e, 0.35, 0.0),
            spot_ink: apply_tints(spot_ink, s, 0.0, 0x74767a, 0.68, 0.0),
            spot_hi: apply_tints(spot_hi, s, 0.0, 0x96989c, 0.65, 0.0),
            lamp_shade: apply_tints(lamp_shade, s, b, 0x4e5552, 0.65, 0.48),
            lamp_cone,
            belt: apply_tints(belt, s, b, 0x2b2d30, 0.55, 0.52),
            smudge: mix(0x3a3d42, 0x1f2228, n * 0.45),
        }
    }

    fn draw_wall(&self, p: &mut Painter, pal: &Pal, floor_y: usize) {
        let fh = floor_y.max(1) as f64;
        for y in 0..floor_y.min(p.h) {
            let fy = y as f64 / fh;
            let row = mix(pal.wall_top, pal.wall_bot, fy);
            for x in 0..p.w {
                let panel = if y % 4 == 0 && p.h >= 12 {
                    mix(row, 0x050609, 0.14)
                } else if hash((x / 6) as f64, (y / 4) as f64, self.seed + 2.0) > 0.78 {
                    mix(row, 0xffffff, 0.04)
                } else {
                    row
                };
                p.set(x as f64, y as f64, panel, false);
            }
        }
    }

    fn draw_bankers_lamp(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        lx: f64,
        ly: f64,
        cone_h: f64,
    ) {
        // Triangular warm tungsten light cone (extra dramatic in late-night newsroom mode!)
        let strength = lerp(0.14, 0.36, d.night) * (1.0 - self.k_smoke * 0.55);
        let steps = cone_h.ceil().max(1.0) as usize;
        for i in 1..=steps {
            let f = i as f64 / cone_h.max(1.0);
            let sy = ly + i as f64;
            if sy >= p.h as f64 {
                break;
            }
            let half = 1.0 + f * (cone_h * 0.72).clamp(2.0, 9.0);
            let x0 = (lx - half).floor().max(0.0) as usize;
            let x1 = ((lx + half).ceil() as usize).min(p.w);
            for x in x0..x1 {
                let edge = 1.0 - ((x as f64 - lx).abs() / (half + 0.5)).powi(2);
                add_px(
                    p,
                    x as f64,
                    sy,
                    pal.lamp_cone,
                    strength * (1.0 - f * 0.62) * edge.max(0.0),
                );
            }
        }

        // Gentle floating dust motes glinting softly inside the lamp beam at rest!
        if cone_h >= 4.0 {
            let n_dust = if self.ps.dials.at_rest() { 3 } else { 2 };
            for i in 0..n_dust {
                let fi = i as f64;
                let dx = lx + (d.t * 0.03 + fi * 2.1 + self.seed).sin() * (cone_h * 0.35);
                let dy = (ly + 1.5 + ((fi * 1.9 + d.t * 0.015) % (cone_h - 1.5).max(1.0))) * 2.0;
                let flick = 0.5 + 0.5 * (d.t * 0.08 + fi * 3.1).sin();
                if flick > 0.55 {
                    p.dot(
                        dx,
                        dy,
                        mix(pal.wall_bot, pal.lamp_cone, 0.45 + 0.45 * d.night),
                    );
                }
            }
        }

        // Cord, emerald glass banker's shade & glowing warm exempt bulb
        if ly >= 1.0 {
            p.set(lx, ly - 1.0, pal.brass, false);
        }
        p.set(lx - 1.0, ly, pal.lamp_shade, true);
        p.set(lx, ly, pal.lamp_shade, true);
        p.set(lx + 1.0, ly, pal.lamp_shade, true);
        p.lamp(lx, (ly + 0.8).min((p.h.saturating_sub(1)) as f64), 0xffe49c);
    }

    fn draw_cylinder(
        &self,
        p: &mut Painter,
        cx: f64,
        cy: f64,
        rx: f64,
        ry: f64,
        outer: u32,
        inner: u32,
        spoke_col: u32,
        angle: f64,
    ) {
        let x0 = (cx - rx - 0.5).floor().max(0.0) as usize;
        let x1 = ((cx + rx + 0.5).ceil() as usize).min(p.w);
        let y0 = (cy - ry - 0.5).floor().max(0.0) as usize;
        let y1 = ((cy + ry + 0.5).ceil() as usize).min(p.h);
        for y in y0..y1 {
            let dy = (y as f64 - cy) / ry.max(0.5);
            for x in x0..x1 {
                let dx = (x as f64 - cx) / rx.max(0.5);
                let r = (dx * dx + dy * dy).sqrt();
                if r <= 1.0 {
                    let shade = if dy < -0.25 {
                        mix(outer, 0xffffff, 0.16)
                    } else if r < 0.38 {
                        inner
                    } else {
                        outer
                    };
                    p.set(x as f64, y as f64, shade, true);
                }
            }
        }
        // Subtle rotating spoke / registration dot so spinning reads crisply
        if rx >= 1.5 {
            let sx = cx + angle.cos() * (rx * 0.72);
            let sy = (cy + angle.sin() * (ry * 0.72)) * 2.0;
            p.dot(sx, sy, spoke_col);
            let sx2 = cx - angle.cos() * (rx * 0.72);
            let sy2 = (cy - angle.sin() * (ry * 0.72)) * 2.0;
            p.dot(sx2, sy2, spoke_col);
        }
    }

    fn draw_pneumatic_tubes(&self, p: &mut Painter, d: &PixelDials, pal: &Pal, tube_y: f64) {
        let w = p.w as f64;
        // Overhead brass pneumatic copy-tube rail
        if p.h >= 10 {
            dot_line(
                p,
                1.0,
                tube_y * 2.0,
                (w - 2.0).max(1.0),
                tube_y * 2.0,
                pal.brass,
            );
        }
        for m in &self.crew.mates {
            if m.here <= 0.05 {
                continue;
            }
            let slot = m.slot % 4;
            let mc = companion_color(m.slot, m.seed);
            let cx = lerp(2.0, (w - 3.0).max(2.0), self.canister_x[slot]);
            let col = if failed(Some(m)) {
                pal.smudge
            } else if m.waiting {
                if beckon(m, d.t) {
                    0xffe878
                } else {
                    mix(mc, pal.brass, 0.5)
                }
            } else if resting(Some(m)) {
                mix(mc, pal.iron_mid, 0.48)
            } else {
                mc
            };
            p.set(cx, tube_y, col, true);
            if p.w >= 26 && !resting(Some(m)) && !failed(Some(m)) {
                p.set(
                    (cx - self.canister_dir[slot]).clamp(1.0, (w - 2.0).max(1.0)),
                    tube_y,
                    pal.brass,
                    true,
                );
            }
            if m.waiting && beckon(m, d.t) {
                p.lamp(cx, tube_y, 0xffe878);
            } else if finished(Some(m)) {
                p.dot(cx, (tube_y * 2.0 - 1.0).max(0.0), 0xffffff);
            }
        }
    }

    fn draw_puffs(&self, p: &mut Painter, pal: &Pal) {
        for pf in &self.puffs {
            let k = clamp01(pf.life / pf.max_life.max(1.0));
            blend_px(p, pf.x, pf.y, pal.smudge, k * 0.62, false);
            if k > 0.35 {
                p.dot(pf.x, pf.y * 2.0, pal.smudge);
            }
        }
    }

    fn render_band(&self, p: &mut Painter, d: &PixelDials, pal: &Pal, work: f64) {
        let w = p.w as f64;
        let floor_h = if p.h >= 16 { 2 } else { 1 };
        let floor_y = p.h.saturating_sub(floor_h).max(3);
        let floor_yf = floor_y as f64;

        // 1. Newsroom wall & floor deck
        self.draw_wall(p, pal, floor_y);
        p.rect(0.0, floor_yf, w, floor_h as f64, pal.floor, false);

        // 2. Press anchors across horizontal width
        let roll_x = (w * 0.14).round().clamp(2.0, (w * 0.25).max(2.0));
        let drum_x = (w * 0.43)
            .round()
            .clamp(roll_x + 3.0, (w - 5.0).max(roll_x + 3.0));
        let cut_x = (w * 0.59)
            .round()
            .clamp(drum_x + 2.0, (w - 4.0).max(drum_x + 2.0));
        let stack_x = (w * 0.81)
            .round()
            .clamp(cut_x + 2.0, (w - 2.0).max(cut_x + 2.0));
        let web_y = (floor_yf
            - if p.h >= 14 {
                4.0
            } else if p.h >= 10 {
                3.0
            } else {
                2.0
            })
        .max(2.0);

        // 3. Green-shaded banker's lamp casting warm spotlight cone onto the platen
        let lamp_y = if p.h >= 14 { 2.0 } else { 0.0 };
        self.draw_bankers_lamp(
            p,
            d,
            pal,
            drum_x + 1.0,
            lamp_y,
            (floor_yf - lamp_y).max(2.0),
        );
        if p.w >= 72 && p.h >= 10 {
            self.draw_bankers_lamp(
                p,
                d,
                pal,
                stack_x + 2.0,
                lamp_y,
                (floor_yf - lamp_y).max(2.0),
            );
        }

        // 4. Overhead brass pneumatic companion copy-tubes (or console lamps on tight rows)
        let tube_y = if p.h >= 12 { 1.0 } else { floor_yf };
        self.draw_pneumatic_tubes(p, d, pal, tube_y);

        // 5. Heavy cast-iron rotary press frame holding the stacked drums
        let frame_w = if p.w >= 36 { 9.0 } else { 5.0 };
        let frame_x = drum_x - frame_w * 0.5;
        let frame_top = (web_y - if p.h >= 14 { 4.0 } else { 2.0 }).max(1.0);
        p.rect(
            frame_x,
            frame_top,
            1.0,
            floor_yf - frame_top,
            pal.iron_dark,
            false,
        );
        p.rect(
            frame_x + frame_w - 1.0,
            frame_top,
            1.0,
            floor_yf - frame_top,
            pal.iron_dark,
            false,
        );
        p.rect(frame_x, floor_yf - 1.0, frame_w, 1.0, pal.iron_mid, false);

        // Peak level 10: flashing green "STOP THE PRESSES!" press-run beacon!
        if work > 0.72 {
            let on = ((d.t as usize) / 5) % 2 == 0;
            let bcol = if on { 0x44f57c } else { 0x1c6e38 };
            p.lamp(frame_x + frame_w - 1.0, (frame_top - 1.0).max(0.0), bcol);
            if on {
                soft_orb(
                    p,
                    frame_x + frame_w - 1.0,
                    (frame_top - 1.0).max(0.0),
                    2.5,
                    0x44f57c,
                    0.25,
                    true,
                );
            }
        }

        // 6. Left blank ivory paper feed roll (smooth & still at rest; spiral ring rotates when running)
        let roll_rx = if p.w >= 40 {
            3.2
        } else if p.w >= 24 {
            2.2
        } else {
            1.5
        };
        let roll_ry = if p.h >= 14 { 2.4 } else { 1.4 };
        let roll_y = (floor_yf - roll_ry - 0.5).max(1.5);
        p.rect(
            roll_x - 0.5,
            roll_y,
            1.0,
            floor_yf - roll_y,
            pal.iron_dark,
            false,
        );
        self.draw_cylinder(
            p,
            roll_x,
            roll_y,
            roll_rx,
            roll_ry,
            pal.paper,
            pal.iron_mid,
            pal.paper_shade,
            self.drum_angle * 0.5,
        );
        if roll_rx >= 2.2 {
            dot_ring(p, roll_x, roll_y * 2.0, roll_rx * 0.55, pal.paper_shade);
        }

        // 7. Continuous paper web: blank left of impression drum -> stamped braille copy + spot headlines right!
        let blank_start = (roll_x + roll_rx * 0.5).floor() as usize;
        let drum_u = drum_x.round() as usize;
        for x in blank_start..drum_u.min(p.w) {
            p.set(x as f64, web_y, pal.paper, true);
        }

        // Peak twin upper paper web humming!
        if work > 0.72 && p.h >= 12 {
            let hi_y = (web_y - 2.0).max(1.0);
            for x in blank_start..(cut_x as usize).min(p.w) {
                let xf = x as f64;
                p.set(xf, hi_y, pal.paper, true);
                if xf > drum_x {
                    let phase = ((xf - self.web_off * 1.15).floor() as i32).rem_euclid(6);
                    if phase < 2 {
                        p.set(xf, hi_y, pal.spot_ink, true);
                    } else if phase != 5 {
                        p.dot(xf, hi_y * 2.0, pal.ink_text);
                    }
                }
            }
        }

        // Printed output stream (between drum and cutter) — accordion jam fold during Smoke!
        let cut_u = cut_x.round() as usize;
        for x in drum_u..=cut_u.min(p.w.saturating_sub(1)) {
            let xf = x as f64;
            let jam_y = if self.k_smoke > 0.2 {
                ((x % 2) as f64 - 0.5) * 2.8 * self.k_smoke
            } else {
                0.0
            };
            let py = (web_y + jam_y).clamp(0.0, (floor_yf - 1.0).max(0.0));
            let cell_idx = ((xf - self.web_off).floor() as i32).rem_euclid(7);
            if work <= 0.01 && self.ps.dials.at_rest() {
                // Idle: smooth calm resting web with one single crisp spot-color sample bar
                let c = if x == drum_u + 2 {
                    pal.spot_ink
                } else {
                    pal.paper
                };
                p.set(xf, py, c, true);
            } else if cell_idx == 0 || cell_idx == 1 {
                // Bold spot-color headline bar!
                p.set(xf, py, pal.spot_ink, true);
            } else {
                p.set(xf, py, pal.paper, true);
                if cell_idx != 6 {
                    // Crisp horizontal braille "text column" dots
                    p.dot(xf, py * 2.0, pal.ink_text);
                    p.dot(xf, py * 2.0 + 1.0, pal.ink_text);
                }
            }
        }

        // 8. Spinning chrome impression drums & bold spot-color ink fountain roller!
        let dr_rx = if p.w >= 36 { 2.4 } else { 1.6 };
        let dr_ry = if p.h >= 14 { 1.8 } else { 1.1 };
        self.draw_cylinder(
            p,
            drum_x,
            web_y - dr_ry * 0.75,
            dr_rx,
            dr_ry * 0.75,
            pal.chrome_hi,
            pal.iron_dark,
            pal.iron_dark,
            self.drum_angle,
        );
        self.draw_cylinder(
            p,
            drum_x,
            web_y + dr_ry * 0.85,
            dr_rx * 0.9,
            dr_ry * 0.65,
            pal.chrome_lo,
            pal.iron_dark,
            pal.chrome_hi,
            -self.drum_angle,
        );
        // Spot-color ink fountain drum crowning the press (always shows session hue boldly!)
        let ink_y = (web_y - dr_ry * 1.75).max(0.5);
        p.rect(
            drum_x - dr_rx * 0.75,
            ink_y,
            (dr_rx * 1.5).max(2.0),
            1.0,
            pal.spot_ink,
            true,
        );
        p.set(drum_x, ink_y, pal.spot_hi, true);

        // 9. Guillotine cutter blade tick glint
        let blade_drop = if self.cutter_flash > 0.05 { 1.2 } else { 0.0 };
        p.set(
            cut_x,
            (web_y - 1.5 + blade_drop).max(0.0),
            if self.cutter_flash > 0.2 {
                0xffffff
            } else {
                pal.chrome_hi
            },
            true,
        );

        // 10. Conveyor belt with moving tread ticks & freshly printed sheets!
        let conv_y = (floor_yf - 1.0).max(web_y);
        let conv_len = (stack_x - cut_x).max(2.0);
        p.rect(cut_x, conv_y, conv_len, 1.0, pal.belt, false);
        if work > 0.02 {
            let tread_off = (self.web_off * 0.8).floor() as usize;
            for x in (cut_u..stack_x as usize).filter(|x| (x + tread_off) % 3 == 0) {
                p.dot(x as f64, conv_y * 2.0 + 1.0, pal.chrome_lo);
            }
        }

        // Overhead wire guide at peak "STOP THE PRESSES!"
        if work > 0.75 && p.h >= 10 {
            dot_line(
                p,
                cut_x,
                (web_y - 2.0).max(1.0) * 2.0,
                stack_x + 2.0,
                (web_y - 3.0).max(0.5) * 2.0,
                pal.brass,
            );
        }

        // Gliding freshly cut newspaper pages!
        for sh in &self.sheets {
            let sx = lerp(cut_x, stack_x, sh.prog);
            let sy = if sh.overhead {
                lerp((web_y - 2.0).max(1.0), (web_y - 3.0).max(0.5), sh.prog)
                    + (sh.flutter * 0.5).sin() * 0.45
            } else {
                lerp(web_y, conv_y - 1.0, sh.prog.powf(0.75))
            };
            p.set(sx, sy, pal.paper, true);
            p.set(
                sx + 1.0,
                sy,
                if sh.headline { pal.spot_ink } else { pal.paper },
                true,
            );
            p.dot(sx, sy * 2.0, pal.ink_text);
        }

        // 11. Rising output stack of finished newspapers (tidy low stack at idle; smoothly bundles when tall!)
        let sw = (w - stack_x - 1.0).clamp(2.0, 12.0);
        let max_stack_h = (floor_yf - if p.h >= 12 { 3.0 } else { 2.0 }).clamp(2.0, 10.0);
        let sh = self.stack_count.clamp(1.0, max_stack_h);
        let sh_u = sh.ceil() as usize;
        let slide_off = self.bundle_slide * 5.0;
        for row in 0..sh_u {
            let sy = floor_yf - 1.0 - row as f64;
            if sy < 0.0 {
                break;
            }
            let c = if row == sh_u - 1 || row % 2 == 0 {
                pal.paper
            } else {
                pal.paper_shade
            };
            p.rect(stack_x + slide_off, sy, sw, 1.0, c, true);
            if row == sh_u - 1 {
                // Crisp spot-color headline bar on top finished newspaper!
                p.rect(
                    stack_x + slide_off,
                    sy,
                    (sw * 0.55).max(1.0),
                    1.0,
                    pal.spot_ink,
                    true,
                );
                if sw >= 3.0 {
                    p.dot(stack_x + slide_off + sw - 1.0, sy * 2.0, pal.ink_text);
                }
            }
        }

        self.draw_puffs(p, pal);
    }

    fn render_tall(&self, p: &mut Painter, d: &PixelDials, pal: &Pal, work: f64) {
        let w = p.w as f64;
        let h = p.h as f64;
        let floor_y = p.h.saturating_sub(3).max(6);
        let floor_yf = floor_y as f64;

        // 1. Newsroom tower wall & floor
        self.draw_wall(p, pal, floor_y);
        p.rect(0.0, floor_yf, w, 3.0, pal.floor, false);

        // 2. Overhead pneumatic companion tubes + twin banker's lamps
        self.draw_pneumatic_tubes(p, d, pal, 2.0);
        self.draw_bankers_lamp(p, d, pal, w * 0.30, 5.0, (h * 0.28).min(24.0));
        self.draw_bankers_lamp(p, d, pal, w * 0.70, 5.0, (h * 0.28).min(24.0));

        // 3. Towering double-deck cast-iron frame
        let fx0 = (w * 0.16).round();
        let fx1 = (w * 0.84).round();
        let top_y = (h * 0.16).round();
        let deck1_y = (h * 0.30).round();
        let deck2_y = (h * 0.58).round();
        let folder_y = (h * 0.78).round();
        p.rect(fx0, top_y, 2.0, floor_yf - top_y, pal.iron_dark, false);
        p.rect(
            fx1 - 2.0,
            top_y,
            2.0,
            floor_yf - top_y,
            pal.iron_dark,
            false,
        );
        p.rect(fx0, deck1_y + 4.0, fx1 - fx0, 1.0, pal.iron_mid, false);
        p.rect(fx0, deck2_y + 4.0, fx1 - fx0, 1.0, pal.iron_mid, false);

        if work > 0.72 {
            let on = ((d.t as usize) / 5) % 2 == 0;
            p.lamp(
                w * 0.5,
                (top_y - 1.0).max(1.0),
                if on { 0x44f57c } else { 0x1c6e38 },
            );
        }

        // 4. Upper feed paper rolls
        let rx = (w * 0.14).clamp(3.0, 6.0);
        self.draw_cylinder(
            p,
            w * 0.34,
            top_y + 2.0,
            rx,
            rx * 0.65,
            pal.paper,
            pal.iron_mid,
            pal.paper_shade,
            self.drum_angle * 0.45,
        );
        self.draw_cylinder(
            p,
            w * 0.66,
            top_y + 2.0,
            rx,
            rx * 0.65,
            pal.paper,
            pal.iron_mid,
            pal.paper_shade,
            -self.drum_angle * 0.45,
        );

        // 5. Twin vertical cascading paper webs threaded down through upper & lower decks!
        let web_w = (w * 0.18).clamp(3.0, 8.0);
        for side in [0usize, 1usize] {
            let wx = if side == 0 { w * 0.28 } else { w * 0.54 };
            for y in (top_y as usize + 3)..(folder_y as usize).min(p.h) {
                let yf = y as f64;
                let jam_x = if self.k_smoke > 0.2 && yf > deck1_y {
                    ((y % 2) as f64 - 0.5) * 2.4 * self.k_smoke
                } else {
                    0.0
                };
                let printed = yf > deck1_y;
                p.rect(wx + jam_x, yf, web_w, 1.0, pal.paper, true);
                if printed && (work > 0.01 || !self.ps.dials.at_rest()) {
                    let row_idx = ((yf - self.web_off).floor() as i32).rem_euclid(7);
                    if row_idx == 0 {
                        p.rect(
                            wx + jam_x + 0.5,
                            yf,
                            (web_w - 1.0).max(1.0),
                            1.0,
                            pal.spot_ink,
                            true,
                        );
                    } else if row_idx != 6 {
                        for dx in 1..(web_w.floor() as usize).max(2) {
                            if (dx + row_idx as usize) % 2 == 0 {
                                p.dot(wx + jam_x + dx as f64, yf * 2.0, pal.ink_text);
                            }
                        }
                    }
                }
            }
        }

        // 6. Upper & lower impression cylinders + spot-color ink fountains
        for dy in [deck1_y, deck2_y] {
            p.rect(
                fx0 + 2.0,
                dy - 1.0,
                (fx1 - fx0 - 4.0).max(2.0),
                2.0,
                pal.chrome_hi,
                true,
            );
            p.rect(
                fx0 + 3.0,
                dy - 2.0,
                (fx1 - fx0 - 6.0).max(2.0),
                1.0,
                pal.spot_ink,
                true,
            );
            let spin_x =
                fx0 + 3.0 + (0.5 + 0.5 * self.drum_angle.cos()) * (fx1 - fx0 - 6.0).max(1.0);
            p.dot(spin_x, dy * 2.0, pal.iron_dark);
        }

        // 7. Folder funnel + rising newspaper stack at bottom
        dot_line(
            p,
            w * 0.28,
            folder_y * 2.0,
            w * 0.45,
            (folder_y + 4.0) * 2.0,
            pal.chrome_lo,
        );
        dot_line(
            p,
            w * 0.72,
            folder_y * 2.0,
            w * 0.55,
            (folder_y + 4.0) * 2.0,
            pal.chrome_lo,
        );
        if self.cutter_flash > 0.15 {
            p.rect(w * 0.42, folder_y + 3.0, w * 0.16, 1.0, 0xffffff, true);
        }

        let stack_w = (w * 0.44).clamp(6.0, 20.0);
        let stack_x = (w - stack_w) * 0.5 + self.bundle_slide * 6.0;
        let max_sh = (floor_yf - folder_y - 5.0).clamp(3.0, 14.0);
        let sh_u = self.stack_count.clamp(2.0, max_sh).ceil() as usize;
        for r in 0..sh_u {
            let sy = floor_yf - 1.0 - r as f64;
            let col = if r % 2 == 0 {
                pal.paper
            } else {
                pal.paper_shade
            };
            p.rect(stack_x, sy, stack_w, 1.0, col, true);
            if r == sh_u - 1 {
                p.rect(
                    stack_x + 1.0,
                    sy,
                    (stack_w * 0.55).max(2.0),
                    1.0,
                    pal.spot_ink,
                    true,
                );
            }
        }

        self.draw_puffs(p, pal);
    }

    fn render(&self, p: &mut Painter, d: &PixelDials) {
        let work = work_factor(&self.ps.dials, d.level);
        let pal = self.palette(d);
        if d.tall {
            self.render_tall(p, d, &pal, work);
        } else {
            self.render_band(p, d, &pal, work);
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
        let jam_slow = 1.0 - self.k_smoke * 0.65;

        if rest {
            // Parked tidy low stack; cylinders motionless at idle
            self.stack_count = approach(self.stack_count, 2.0, 0.04);
            self.bundle_slide = approach(self.bundle_slide, 0.0, 0.12);
            self.sheets.clear();
        } else {
            let speed = (0.16 + work * 0.88) * jam_slow;
            self.drum_angle = (self.drum_angle + speed * 0.55) % TAU;
            self.web_off = (self.web_off + speed * 0.85) % 420.0;
            self.cutter_accum += speed * 0.28;

            if self.cutter_accum >= 1.0 {
                self.cutter_accum -= 1.0;
                self.cutter_flash = 1.0;
                if self.sheets.len() < 16 {
                    self.sheets.push(Sheet {
                        prog: 0.0,
                        overhead: work > 0.75 && self.rng.f() < 0.42,
                        headline: self.rng.f() < 0.72,
                        flutter: self.rng.f() * TAU,
                    });
                }
            }

            let max_stack = if d.tall {
                (hf * 0.14).clamp(4.0, 12.0)
            } else {
                (hf - if h >= 12 { 4.0 } else { 3.0 }).clamp(2.5, 9.0)
            };

            for sh in &mut self.sheets {
                sh.prog += (0.045 + work * 0.095) * jam_slow;
                sh.flutter += 0.35;
            }
            let before = self.sheets.len();
            self.sheets.retain(|sh| sh.prog < 1.0);
            let landed = before - self.sheets.len();
            if landed > 0 {
                self.stack_count += landed as f64 * 0.45;
                if self.stack_count > max_stack {
                    self.bundle_slide = 1.0;
                    self.stack_count = 1.8;
                }
            }
            self.bundle_slide = approach(self.bundle_slide, 0.0, 0.14);
        }

        // Advance overhead pneumatic copy-tube canisters per active companion
        for m in &self.crew.mates {
            let slot = m.slot % 4;
            if resting(Some(m)) || m.waiting || failed(Some(m)) {
                continue;
            }
            let spd = if finished(Some(m)) {
                0.055
            } else {
                0.012 + m.busy * 0.022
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

        // Spawn grey-black ink smudge puffs during paper jam (`Smoke` tint)
        if self.k_smoke > 0.18 && self.puffs.len() < 24 && self.rng.f() < self.k_smoke * 0.35 {
            self.puffs.push(InkPuff {
                x: wf * 0.50 + (self.rng.f() - 0.5) * 4.0,
                y: hf * if d.tall { 0.36 } else { 0.52 },
                vx: (self.rng.f() - 0.5) * 0.18,
                vy: -(0.12 + self.rng.f() * 0.18),
                life: 20.0 + self.rng.f() * 18.0,
                max_life: 38.0,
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
