//! Dungeon: cozy storybook pixel roguelike campfire and side-scrolling torchlit
//! corridor delve (pure 2x2 quadrant pixels + 2x4 braille sparkles). Seated by
//! a warm crackling campfire at rest; lifts torch to delve past wall sconces,
//! popping treasure chests, slimes, bats, bookshelves, and enchanted sword arcs!
//! Day = sunlit ruined stone keep; Night = deep bioluminescent mushroom cavern!

use std::f64::consts::TAU;

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, finished, resting, Crew};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, clamp01, hash, hash1, mix};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, blend_px, companion_color, custom_def, dot_line, ease_tint,
    hero_tint, lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("dungeon", 58.0, |seed| Box::new(Dungeon::new(seed)));

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SparkKind {
    Ember,
    Coin,
    Magic,
    Spore,
    Bolt,
}

#[derive(Clone, Debug)]
struct DSpark {
    x: f64, // braille dot coords
    y: f64,
    vx: f64,
    vy: f64,
    life: f64,
    max_life: f64,
    kind: SparkKind,
}

#[derive(Debug)]
struct Dungeon {
    ps: PixelScene,
    seed: f64,
    rng: Rng,
    crew: Crew,
    delve: f64,
    scroll: f64,
    stride: f64,
    slash_t: f64,
    slash_cooldown: f64,
    last_chest_chunk: i32,
    sparks: Vec<DSpark>,
    k_smoke: f64,
    k_blue: f64,
    w: usize,
    h: usize,
}

struct Pal {
    wall_top: u32,
    wall_bot: u32,
    brick_hi: u32,
    pillar: u32,
    floor_top: u32,
    floor_bot: u32,
    moss: u32,
    wood: u32,
    slit_sky: u32,
    sun_shaft: u32,
    mush_a: u32,
    mush_b: u32,
    cloak: u32,
    cloak_lo: u32,
    blade_aura: u32,
    rune: u32,
    slime: u32,
    bat: u32,
    gold: u32,
    fire_core: u32,
    fire_mid: u32,
    mist: u32,
    frost: u32,
}

impl Dungeon {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 79.0 + 43.0),
            crew: Crew::new(4, 24.0, 32.0),
            delve: 0.0,
            scroll: 0.0,
            stride: 0.0,
            slash_t: 0.0,
            slash_cooldown: 22.0,
            last_chest_chunk: -999,
            sparks: Vec::new(),
            k_smoke: 0.0,
            k_blue: 0.0,
            w: 0,
            h: 0,
        }
    }

    fn reset_size(&mut self, w: usize, h: usize) {
        self.w = w;
        self.h = h;
        self.sparks.clear();
    }

    fn palette(&self, d: &PixelDials) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let stone_hue = hue.map(|h| shift_hue(h, -26.0));
        let magic_hue = hue.map(|h| shift_hue(h, 46.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;

        // Day = warm sunlit ruined stone keep; Night = deep bioluminescent mushroom cavern!
        let wall_top = mix(
            wash_tint(0x635b50, stone_hue, 0.58, 0.08),
            wash_tint(0x101325, stone_hue, 0.60, 0.08),
            n,
        );
        let wall_bot = mix(
            wash_tint(0x423d35, stone_hue, 0.58, 0.07),
            wash_tint(0x070914, stone_hue, 0.56, 0.06),
            n,
        );
        let brick_hi = mix(
            wash_tint(0x786e60, stone_hue, 0.52, 0.07),
            wash_tint(0x1b203a, stone_hue, 0.54, 0.07),
            n,
        );
        let pillar = mix(
            wash_tint(0x3a3630, stone_hue, 0.45, 0.05),
            0x0c0e1c,
            n * 0.85,
        );
        let floor_top = mix(
            wash_tint(0x4d4942, stone_hue, 0.48, 0.05),
            0x131626,
            n * 0.82,
        );
        let floor_bot = mix(0x2c2924, 0x070811, n * 0.85);
        let moss = mix(0x4f8242, 0x163830, n * 0.72);
        let wood = mix(0x885834, 0x352218, n * 0.72);
        let slit_sky = mix(wash_tint(0x9bc8e4, magic_hue, 0.35, 0.07), 0x0e1836, n);
        let sun_shaft = wash_tint(0xffebb8, hue, 0.25, 0.06);

        // Glowing cyan/violet cavern mushrooms in Night mode!
        let mush_a = hero_tint(0x32f0fa, magic_hue, 0.21);
        let mush_b = hero_tint(0xb26eff, stone_hue, 0.20);

        let cloak = hero_tint(mix(0xcf3d36, 0xe04842, n * 0.15), hue, 0.21);
        let cloak_lo = hero_tint(0x7d1e1c, hue, 0.18);
        let blade_aura = hero_tint(0x64e6ff, hue, 0.21);
        let rune = mix(hero_tint(0x5ef0b4, magic_hue, 0.20), 0x72dbff, b);

        Pal {
            wall_top: apply_tints(wall_top, s, b, 0x4b4e52, 0.74, 0.68),
            wall_bot: apply_tints(wall_bot, s, b, 0x323539, 0.74, 0.70),
            brick_hi: apply_tints(brick_hi, s, b, 0x5c5f64, 0.72, 0.65),
            pillar: apply_tints(pillar, s, b, 0x2d3034, 0.65, 0.65),
            floor_top: apply_tints(floor_top, s, b, 0x3d4044, 0.68, 0.68),
            floor_bot: apply_tints(floor_bot, s, b, 0x212327, 0.68, 0.70),
            moss: apply_tints(moss, s, b, 0x4c544b, 0.75, 0.72),
            wood: apply_tints(wood, s, b, 0x504a44, 0.72, 0.65),
            slit_sky: apply_tints(slit_sky, s, b, 0x757b82, 0.74, 0.55),
            sun_shaft,
            mush_a: apply_tints(mush_a, s, b, 0x8ea6a8, 0.68, 0.55),
            mush_b: apply_tints(mush_b, s, b, 0x908ca0, 0.68, 0.62),
            cloak: apply_tints(cloak, s, b, 0x73767c, 0.65, 0.74),
            cloak_lo: apply_tints(cloak_lo, s, b, 0x4c4f54, 0.65, 0.74),
            blade_aura: apply_tints(blade_aura, s, b, 0x9fa6ac, 0.65, 0.52),
            rune: apply_tints(rune, s, b, 0x8ca09a, 0.65, 0.0),
            slime: apply_tints(mix(0x5ad86a, 0x3eb87a, n * 0.3), s, b, 0x627064, 0.70, 0.68),
            bat: apply_tints(mix(0x4b3f5e, 0x2a243c, n * 0.4), s, b, 0x45464c, 0.65, 0.60),
            gold: apply_tints(0xffdc52, s, b, 0xa8a082, 0.62, 0.45),
            fire_core: 0xfff3b2,
            fire_mid: mix(0xff8e2a, 0x52c2ff, b * 0.45),
            mist: mix(0x7c8288, 0x3b424d, n * 0.55),
            frost: 0x9be4ff,
        }
    }

    fn draw_mushroom(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        mx: f64,
        base_y: f64,
        alt: bool,
    ) {
        if d.night <= 0.16 {
            return;
        }
        let vis = clamp01((d.night - 0.16) / 0.55);
        let cap = if alt { pal.mush_b } else { pal.mush_a };
        let stem = mix(pal.wall_bot, 0xc8d8e8, vis * 0.75);
        let pulse = 0.78 + 0.22 * (d.t * 0.09 + mx * 0.7).sin();
        soft_orb(
            p,
            mx,
            base_y - 1.0,
            2.8,
            cap,
            vis * 0.28 * pulse * (1.0 - self.k_smoke * 0.6),
            true,
        );
        p.set(mx, base_y, stem, false);
        p.set(
            mx,
            (base_y - 1.0).max(0.0),
            mix(pal.wall_bot, cap, vis),
            true,
        );
        if p.w >= 26 {
            p.set(
                mx - 1.0,
                (base_y - 1.0).max(0.0),
                mix(pal.wall_bot, cap, vis * 0.8),
                true,
            );
            p.set(
                mx + 1.0,
                (base_y - 1.0).max(0.0),
                mix(pal.wall_bot, cap, vis * 0.8),
                true,
            );
        }
    }

    fn draw_campfire(&self, p: &mut Painter, d: &PixelDials, pal: &Pal, cx: f64, floor_y: f64) {
        let flick = 0.5 + 0.5 * (d.t * 0.14 + self.seed).sin();
        let glow_r = (5.0 + flick * 2.0 + d.night * 3.0).min(12.0);
        let glow_a = (0.28 + d.night * 0.28 + flick * 0.08) * (1.0 - self.k_smoke * 0.5);
        soft_orb(p, cx, floor_y - 1.2, glow_r, pal.fire_mid, glow_a, true);
        // Crossed firewood logs
        p.set(cx - 1.0, floor_y - 1.0, pal.wood, true);
        p.set(cx + 1.0, floor_y - 1.0, pal.wood, true);
        // Exempt warm glowing campfire flame core!
        p.lamp(
            cx,
            floor_y - 1.0,
            mix(pal.fire_mid, pal.fire_core, 0.55 + flick * 0.35),
        );
        p.dot(
            cx + (d.t * 0.18).sin() * 0.4,
            (floor_y - 1.8).max(0.0) * 2.0,
            pal.fire_mid,
        );
    }

    fn draw_hero(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        hx: f64,
        floor_y: f64,
        delving: bool,
        facing_right: bool,
    ) {
        let dir = if facing_right { 1.0 } else { -1.0 };
        let bob = if delving {
            (self.stride.sin().abs() * 0.7).round()
        } else {
            0.0
        };
        let foot_y = floor_y - 1.0 - bob;
        let tall_sprite = p.h >= 12;

        if delving {
            // Hooded adventurer striding with flowing cloak & fluttering scarf!
            p.set(hx, foot_y, pal.cloak_lo, true);
            p.set(hx, (foot_y - 1.0).max(0.0), pal.cloak, true);
            if tall_sprite {
                p.set(hx, (foot_y - 2.0).max(0.0), pal.cloak, true);
                p.set(hx + dir, (foot_y - 2.0).max(0.0), 0xf0d2b4, true); // face peeking under hood
            }
            // Flowing cloak / scarf trailing behind
            let trail_y = (foot_y - 1.0 + (self.stride * 1.5).sin() * 0.4).max(0.0);
            p.set(hx - dir, trail_y, pal.cloak, true);
            p.set(hx - dir * 2.0, trail_y, pal.cloak_lo, true);

            // Held flickering torch with pooling warm bounce light!
            let tx = hx + dir * (if tall_sprite { 2.0 } else { 1.0 });
            let ty = (foot_y - if tall_sprite { 2.0 } else { 1.0 }).max(0.0);
            let flick = 0.8 + 0.2 * (d.t * 0.38).sin();
            soft_orb(
                p,
                tx,
                ty,
                (5.0 + d.night * 4.5) * flick,
                pal.fire_mid,
                (0.24 + d.night * 0.34) * (1.0 - self.k_smoke * 0.55),
                true,
            );
            p.lamp(tx, ty, pal.fire_core);

            // Crisp curved enchanted sword-slash arc!
            if self.slash_t > 0.02 {
                let prog = 1.0 - self.slash_t;
                let arc_cx = hx + dir * 2.5;
                let arc_cy = (foot_y - 1.0) * 2.0;
                let r = if tall_sprite { 4.2 } else { 2.6 };
                for i in 0..8 {
                    let f = i as f64 / 7.0;
                    let ang = lerp(-1.25, 1.15, f * (0.4 + 0.6 * prog));
                    let sx = arc_cx + dir * ang.cos() * r;
                    let sy = arc_cy + ang.sin() * r;
                    let col = if i >= 5 { 0xffffff } else { pal.blade_aura };
                    p.dot(sx, sy, col);
                }
                soft_orb(
                    p,
                    arc_cx + dir * 1.6,
                    foot_y - 1.0,
                    2.6,
                    pal.blade_aura,
                    self.slash_t * 0.45,
                    true,
                );
            }
        } else {
            // Seated peacefully beside the campfire, zero walking!
            p.set(hx - 1.0, floor_y - 1.0, pal.cloak_lo, true);
            p.set(hx, floor_y - 1.0, pal.cloak, true);
            p.set(hx, (floor_y - 2.0).max(0.0), pal.cloak, true);
            if tall_sprite {
                p.set(hx + 1.0, (floor_y - 2.0).max(0.0), 0xf0d2b4, true);
            }
            // Tiny sword planted upright in the dirt behind hero
            let sw_x = (hx - 3.0).max(1.0);
            dot_line(
                p,
                sw_x,
                (floor_y - 2.2).max(0.0) * 2.0,
                sw_x,
                (floor_y - 0.4) * 2.0,
                0xd4dee6,
            );
            p.dot(sw_x, (floor_y - 1.8).max(0.0) * 2.0, pal.blade_aura);
        }
    }

    fn draw_party(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        hero_x: f64,
        floor_y: f64,
        delving: bool,
        spacing: f64,
    ) {
        for m in &self.crew.mates {
            if m.here <= 0.05 {
                continue;
            }
            let mc = companion_color(m.slot, m.seed);
            let is_rest = !delving || resting(Some(m));
            let offset = (m.slot as f64 + 1.0) * spacing;
            let px = if delving {
                hero_x - offset - (1.0 - m.here) * 5.0
            } else {
                // Sit cozy around both sides of the campfire!
                match m.slot {
                    0 => hero_x - spacing,
                    1 => hero_x + spacing * 2.2,
                    2 => hero_x - spacing * 1.8,
                    _ => hero_x + spacing * 3.0,
                }
            };
            if px < 0.5 || px >= p.w as f64 - 0.5 {
                continue;
            }
            let bob = if !is_rest && !m.waiting && !m.leaving {
                ((self.stride + m.slot as f64 * 1.3).sin().abs() * 0.6).round()
            } else {
                0.0
            };
            let fy = (floor_y - 1.0 - bob).max(0.0);
            let col = if failed(Some(m)) {
                0x565a62
            } else if is_rest {
                mix(mc, pal.wall_bot, 0.28)
            } else {
                mc
            };

            match m.slot % 4 {
                0 => {
                    // Tiny mage with pointed hat & glowing staff tip
                    p.set(px, fy, col, true);
                    p.set(px, (fy - 1.0).max(0.0), mix(col, 0xffffff, 0.18), true);
                    if !failed(Some(m)) {
                        p.dot(px + 1.0, (fy - 1.2).max(0.0) * 2.0, pal.blade_aura);
                    }
                }
                1 => {
                    // Lantern squire carrying a tiny warm lantern pixel
                    p.set(px, fy, col, true);
                    if !failed(Some(m)) {
                        p.lamp((px + 1.0).min((p.w.saturating_sub(1)) as f64), fy, 0xffd268);
                    }
                }
                2 => {
                    // Hovering owl familiar bobbing gently overhead!
                    let owl_y = (floor_y - if p.h >= 12 { 4.0 } else { 2.5 }
                        + (d.t * 0.16 + m.seed * 8.0).sin() * 0.6)
                        .max(0.5);
                    p.set(px, owl_y, col, true);
                    let wing = if ((d.t as usize) / 4) % 2 == 0 {
                        -0.8
                    } else {
                        0.4
                    };
                    p.dot(
                        px - 1.0,
                        (owl_y * 2.0 + wing).max(0.0),
                        mix(col, 0xffffff, 0.35),
                    );
                    p.dot(
                        px + 1.0,
                        (owl_y * 2.0 + wing).max(0.0),
                        mix(col, 0xffffff, 0.35),
                    );
                }
                _ => {
                    // Hooded ranger with bow dot
                    p.set(px, fy, col, true);
                    p.set(px, (fy - 1.0).max(0.0), mix(col, pal.moss, 0.25), true);
                }
            }

            if m.waiting && beckon(m, d.t) {
                // Bright amber `?` quest-beacon pip overhead!
                let qy = (fy - if p.h >= 12 { 3.0 } else { 2.0 }).max(0.0);
                p.lamp(px, qy, 0xffe466);
                p.dot(px, qy * 2.0, 0xfff8c4);
            } else if finished(Some(m)) {
                p.dot(px, (fy - 2.0).max(0.0) * 2.0, pal.gold);
            } else if failed(Some(m)) {
                p.dot(px, (fy - 1.5).max(0.0) * 2.0, pal.mist);
            }
        }
    }

    fn draw_sparks(&self, p: &mut Painter, pal: &Pal) {
        for sp in &self.sparks {
            let k = clamp01(sp.life / sp.max_life.max(1.0));
            let col = match sp.kind {
                SparkKind::Ember => {
                    if k > 0.5 {
                        pal.fire_core
                    } else {
                        pal.fire_mid
                    }
                }
                SparkKind::Coin => pal.gold,
                SparkKind::Magic => {
                    if k > 0.5 {
                        0xffffff
                    } else {
                        pal.blade_aura
                    }
                }
                SparkKind::Spore => mix(pal.wall_bot, pal.mush_a, k),
                SparkKind::Bolt => {
                    if k > 0.6 {
                        0xffffff
                    } else {
                        pal.rune
                    }
                }
            };
            p.dot(sp.x, sp.y, col);
            if sp.kind == SparkKind::Bolt {
                p.dot(sp.x - 1.0, sp.y, pal.blade_aura);
            }
        }
    }

    fn render_band(&self, p: &mut Painter, d: &PixelDials, pal: &Pal, work: f64) {
        let w = p.w as f64;
        let h = p.h as f64;
        let floor_h = if p.h >= 16 { 2 } else { 1 };
        let floor_y = p.h.saturating_sub(floor_h).max(3);
        let floor_yf = floor_y as f64;
        let delving = self.delve > 0.12;
        let hero_x = (w * if delving { 0.40 } else { 0.42 })
            .round()
            .clamp(3.0, (w - 4.0).max(3.0));

        // 1. Staggered stone masonry wall scrolling with `self.scroll`
        for y in 0..floor_y.min(p.h) {
            let fy = y as f64 / floor_yf.max(1.0);
            let base = mix(pal.wall_top, pal.wall_bot, fy);
            let row_shift = if (y / 2) % 2 == 0 { 0.0 } else { 2.0 };
            for x in 0..p.w {
                let wx = ((x as f64 + self.scroll + row_shift) / 4.0).floor();
                let wy = (y / 2) as f64;
                let v = hash(wx, wy, self.seed + 11.0);
                let mut col = if v > 0.78 {
                    mix(base, pal.brick_hi, 0.45)
                } else if v < 0.15 {
                    mix(base, 0x05060b, 0.25)
                } else {
                    base
                };
                if y == floor_y - 1 && v > 0.62 && v < 0.74 {
                    col = mix(col, pal.moss, 0.55);
                }
                p.set(x as f64, y as f64, col, false);
            }
        }

        // Ceiling vault rib / frost icicles under `Blue`
        p.rect(0.0, 0.0, w, 1.0, pal.pillar, false);
        if self.k_blue > 0.2 && p.h >= 8 {
            for x in (1..p.w).step_by(4) {
                let len = if (x / 4) % 2 == 0 { 2 } else { 1 };
                for dy in 1..=len.min(floor_y.saturating_sub(2)) {
                    blend_px(p, x as f64, dy as f64, pal.frost, self.k_blue * 0.78, false);
                }
            }
        }

        // 2. Procedural arched corridor bays: pillars, sconces, arrow-slits (day), glowing mushrooms (night),
        //    bookshelves, popping chests, bouncing slimes & bats, level-10 rune pillars!
        let bay_w = if p.w >= 48 { 18.0 } else { 14.0 };
        let first_bay = (self.scroll / bay_w).floor() as i32 - 1;
        let last_bay = first_bay + (w / bay_w).ceil() as i32 + 2;
        let grand_hall = work > 0.78 && delving;

        for bay in first_bay..=last_bay {
            let bx = bay as f64 * bay_w - self.scroll;
            let rh = hash1(bay as f64 * 29.3 + self.seed);

            // Stone arch pillar
            if bx >= -1.0 && bx < w + 1.0 {
                p.rect(
                    bx,
                    0.0,
                    if p.w >= 34 { 2.0 } else { 1.0 },
                    floor_yf,
                    pal.pillar,
                    false,
                );
                // Arch spandrel corners
                if p.h >= 10 {
                    p.set(bx + 2.0, 1.0, pal.pillar, false);
                    p.set(bx - 1.0, 1.0, pal.pillar, false);
                }
                // Glowing etched runes on pillars in Grand Hall (level 10) or Blue frost chamber!
                if (grand_hall || self.k_blue > 0.25) && p.h >= 8 {
                    let r_col = if self.k_blue > 0.25 {
                        pal.frost
                    } else {
                        pal.rune
                    };
                    let lit = if bx <= hero_x + 8.0 || self.k_blue > 0.25 {
                        0.85
                    } else {
                        0.25
                    };
                    let ry = (floor_yf * 0.5).floor();
                    blend_px(p, bx, ry, r_col, lit, true);
                    if p.h >= 14 {
                        blend_px(p, bx, ry - 2.0, r_col, lit * 0.8, true);
                    }
                }
                // Wall torch sconce ignites brightly as the hero passes!
                if p.h >= 8 && delving && bx < hero_x + 4.0 && bay % 2 == 0 {
                    let sy = (floor_yf * 0.45).clamp(2.0, (floor_yf - 2.0).max(2.0));
                    let flick = 0.8 + 0.2 * (d.t * 0.3 + bay as f64).sin();
                    soft_orb(
                        p,
                        bx + 1.0,
                        sy,
                        3.6 * flick,
                        pal.fire_mid,
                        (0.20 + d.night * 0.28) * (1.0 - self.k_smoke * 0.6),
                        true,
                    );
                    p.lamp(bx + 1.0, sy, pal.fire_core);
                }
            }

            let mid_x = bx + bay_w * 0.5;
            if mid_x < -4.0 || mid_x > w + 4.0 {
                continue;
            }

            // Day = high arrow-slit windows with slanted golden sunlit dust shafts!
            if d.night < 0.75 && p.h >= 8 && rh > 0.25 {
                let day_v = 1.0 - d.night;
                let wy = if p.h >= 14 { 2.0 } else { 1.0 };
                let wh = if p.h >= 16 { 4.0 } else { 2.0 };
                p.rect(
                    mid_x,
                    wy,
                    if p.w >= 40 { 2.0 } else { 1.0 },
                    wh,
                    pal.slit_sky,
                    false,
                );
                if self.k_smoke < 0.7 {
                    let shaft_len = (floor_yf - wy - wh).max(1.0) as usize;
                    for i in 0..shaft_len {
                        let f = i as f64 / shaft_len.max(1) as f64;
                        add_px(
                            p,
                            mid_x - i as f64 * 0.45,
                            wy + wh + i as f64,
                            pal.sun_shaft,
                            day_v * 0.14 * (1.0 - f * 0.6),
                        );
                        add_px(
                            p,
                            mid_x - i as f64 * 0.45 + 1.0,
                            wy + wh + i as f64,
                            pal.sun_shaft,
                            day_v * 0.11 * (1.0 - f * 0.6),
                        );
                    }
                }
            }

            // Night = glowing bioluminescent mushroom clusters & stalactites!
            if d.night > 0.18 {
                if p.h >= 10 && rh > 0.35 {
                    p.set(mid_x - 2.0, 1.0, pal.pillar, false);
                    if p.h >= 16 {
                        p.set(mid_x - 2.0, 2.0, pal.pillar, false);
                    }
                }
                self.draw_mushroom(p, d, pal, mid_x + 2.0, floor_yf - 1.0, bay % 2 == 0);
            }

            // Corridor storytelling props when delving!
            if delving && bay >= 1 {
                if rh < 0.30 && p.h >= 10 {
                    // Bookshelf with colorful tiny spines
                    let bh = if p.h >= 16 { 4.0 } else { 2.0 };
                    p.rect(mid_x - 1.0, floor_yf - bh, 3.0, bh, pal.wood, false);
                    p.set(mid_x - 1.0, floor_yf - bh, pal.cloak, false);
                    p.set(mid_x + 1.0, floor_yf - bh, pal.blade_aura, false);
                } else if rh < 0.56 {
                    // Wooden treasure chest — pops open when hero passes!
                    let opened = mid_x <= hero_x + 3.0;
                    p.rect(mid_x - 1.0, floor_yf - 1.0, 2.0, 1.0, pal.wood, true);
                    p.set(
                        mid_x - 1.0,
                        floor_yf - 1.0,
                        if opened { pal.gold } else { pal.wood },
                        true,
                    );
                    if opened {
                        p.set(mid_x, (floor_yf - 2.0).max(0.0), pal.gold, true);
                    }
                } else if rh < 0.80 && mid_x > hero_x + 2.5 {
                    // Tiny bouncing green slime awaiting an enchanted sword slash!
                    let hop = ((d.t * 0.24 + bay as f64).sin().abs() * 1.1).round();
                    p.set(mid_x, (floor_yf - 1.0 - hop).max(0.0), pal.slime, true);
                    p.set(
                        mid_x + 1.0,
                        (floor_yf - 1.0 - hop).max(0.0),
                        mix(pal.slime, 0xffffff, 0.22),
                        true,
                    );
                } else if rh >= 0.80 && mid_x > hero_x + 2.0 && p.h >= 10 {
                    // Tiny flapping cavern bat
                    let by = (floor_yf * 0.38 + (d.t * 0.28 + bay as f64).sin() * 1.1)
                        .clamp(1.5, (floor_yf - 2.0).max(1.5));
                    p.set(mid_x, by, pal.bat, true);
                    let wy = if ((d.t as usize + bay as usize) / 3) % 2 == 0 {
                        -1.0
                    } else {
                        1.0
                    };
                    p.dot(mid_x - 1.0, (by * 2.0 + wy).max(0.0), pal.bat);
                    p.dot(mid_x + 1.0, (by * 2.0 + wy).max(0.0), pal.bat);
                }

                // Grand Hall glittering crystal clusters at level 10!
                if grand_hall && bay % 2 != 0 {
                    p.set(mid_x - 3.0, floor_yf - 1.0, pal.rune, true);
                    if p.h >= 12 {
                        p.set(mid_x - 3.0, floor_yf - 2.0, 0xe8ffff, true);
                    }
                }
            }
        }

        // 3. Mossy cobblestone floor
        for y in floor_y..p.h {
            let base = if y == floor_y {
                pal.floor_top
            } else {
                pal.floor_bot
            };
            for x in 0..p.w {
                let g = hash(
                    ((x as f64 + self.scroll) / 3.0).floor(),
                    y as f64,
                    self.seed + 19.0,
                );
                let c = if y == floor_y && g > 0.80 {
                    pal.moss
                } else if g < 0.2 {
                    mix(base, 0x050608, 0.28)
                } else {
                    base
                };
                p.set(x as f64, y as f64, c, false);
            }
        }

        // 4. Campfire (center-right at rest; scrolls gently off-left as hero begins delving)
        let fire_x = hero_x + (if p.w >= 26 { 5.0 } else { 3.0 }) - self.scroll;
        if fire_x >= -2.0 && fire_x < w + 2.0 {
            self.draw_campfire(p, d, pal, fire_x, floor_yf);
        }

        // 5. Companion RPG party (mage, lantern squire, hovering owl, ranger)
        let spacing = if p.w >= 44 { 4.2 } else { 2.8 };
        self.draw_party(p, d, pal, hero_x, floor_yf, delving, spacing);

        // 6. Cloaked hero with torch & enchanted blade
        self.draw_hero(p, d, pal, hero_x, floor_yf, delving, true);

        // 7. Grey dungeon trap-mist curling along the floor under `Smoke`
        if self.k_smoke > 0.08 {
            let mh = (h * 0.42 * self.k_smoke).ceil().max(1.0) as usize;
            let y0 = floor_y.saturating_sub(mh);
            for y in y0..floor_y {
                let fy = (y - y0) as f64 / mh.max(1) as f64;
                for x in 0..p.w {
                    let wisp = 0.6 + 0.4 * (x as f64 * 0.22 + d.t * 0.07 + y as f64).sin();
                    blend_px(
                        p,
                        x as f64,
                        y as f64,
                        pal.mist,
                        self.k_smoke * fy * wisp * 0.58,
                        false,
                    );
                }
            }
        }

        self.draw_sparks(p, pal);
    }

    fn render_tall(&self, p: &mut Painter, d: &PixelDials, pal: &Pal, work: f64) {
        let w = p.w as f64;
        let h = p.h as f64;
        let delving = self.delve > 0.12;
        let wall_w = (w * 0.14).round().clamp(2.0, 6.0);
        let shaft_w = (w - wall_w * 2.0).max(4.0);

        // 1. Descending vertical dungeon tower shaft masonry
        for y in 0..p.h {
            let wy = ((y as f64 + self.scroll * 0.8) / 3.0).floor();
            let base = mix(pal.wall_top, pal.wall_bot, y as f64 / h.max(1.0));
            for x in 0..p.w {
                let xf = x as f64;
                if xf < wall_w || xf >= w - wall_w {
                    let g = hash(xf, wy, self.seed + 7.0);
                    let col = if g > 0.8 {
                        mix(pal.pillar, pal.moss, 0.45)
                    } else {
                        pal.pillar
                    };
                    p.set(xf, y as f64, col, false);
                } else {
                    let wx = (xf / 4.0).floor();
                    let g = hash(wx, wy, self.seed + 15.0);
                    let col = if g > 0.76 {
                        mix(base, pal.brick_hi, 0.4)
                    } else {
                        base
                    };
                    p.set(xf, y as f64, col, false);
                }
            }
        }

        // 2. Zigzagging descending stone landings & staircases!
        let step_h = 14.0;
        let scroll_y = self.scroll * 0.7;
        let first_lvl = (scroll_y / step_h).floor() as i32 - 1;
        let last_lvl = first_lvl + (h / step_h).ceil() as i32 + 2;

        for lvl in first_lvl..=last_lvl {
            let ly = lvl as f64 * step_h - scroll_y;
            if ly < -step_h || ly > h + step_h {
                continue;
            }
            let go_right = lvl.rem_euclid(2) == 0;
            // Diagonal staircase steps linking landing `lvl` to `lvl + 1`
            let steps = shaft_w.round().max(4.0) as usize;
            for s_i in 0..steps {
                let u = s_i as f64 / (steps.saturating_sub(1).max(1) as f64);
                let sx = if go_right {
                    wall_w + u * (shaft_w - 1.0)
                } else {
                    w - wall_w - 1.0 - u * (shaft_w - 1.0)
                };
                let sy = ly + u * (step_h - 3.0);
                p.set(sx, sy, pal.floor_top, false);
                p.set(sx, sy + 1.0, pal.floor_bot, false);
            }

            // Wall sconce / arrow-slit / glowing cavern mushroom per landing
            let side_x = if go_right {
                wall_w + 1.0
            } else {
                w - wall_w - 2.0
            };
            if ly >= 2.0 && ly < h - 2.0 {
                if d.night > 0.2 {
                    self.draw_mushroom(p, d, pal, side_x, ly - 1.0, lvl % 2 == 0);
                } else {
                    p.rect(w * 0.5 - 1.0, ly - 5.0, 2.0, 4.0, pal.slit_sky, false);
                }
                if delving && ly < h * 0.58 {
                    soft_orb(
                        p,
                        side_x,
                        ly - 3.0,
                        3.8,
                        pal.fire_mid,
                        0.22 + d.night * 0.28,
                        true,
                    );
                    p.lamp(side_x, ly - 3.0, pal.fire_core);
                }
                if (work > 0.75 || self.k_blue > 0.25) && lvl % 2 == 0 {
                    p.set(
                        wall_w - 1.0,
                        ly - 2.0,
                        if self.k_blue > 0.25 {
                            pal.frost
                        } else {
                            pal.rune
                        },
                        true,
                    );
                    p.set(
                        w - wall_w,
                        ly - 2.0,
                        if self.k_blue > 0.25 {
                            pal.frost
                        } else {
                            pal.rune
                        },
                        true,
                    );
                }
            }
        }

        // 3. Cozy flat campfire floor at mid-lower shaft when resting, or descending hero mid-shaft!
        if !delving {
            let camp_y = (h * 0.62).round();
            p.rect(wall_w, camp_y, shaft_w, 2.0, pal.floor_top, false);
            self.draw_campfire(p, d, pal, w * 0.56, camp_y);
            self.draw_party(p, d, pal, w * 0.42, camp_y, false, 3.5);
            self.draw_hero(p, d, pal, w * 0.42, camp_y, false, true);
        } else {
            let cy = h * 0.50;
            let phase = (scroll_y + cy) / step_h;
            let seg = phase.floor() as i32;
            let frac = phase - phase.floor();
            let go_right = seg.rem_euclid(2) == 0;
            let hx = if go_right {
                wall_w + 2.0 + frac * (shaft_w - 4.0).max(1.0)
            } else {
                w - wall_w - 2.0 - frac * (shaft_w - 4.0).max(1.0)
            };
            // Party winding down the staircase behind hero
            for m in &self.crew.mates {
                if m.here <= 0.05 {
                    continue;
                }
                let mp = phase - (m.slot as f64 + 1.0) * 0.26;
                let mseg = mp.floor() as i32;
                let mf = mp - mp.floor();
                let mr = mseg.rem_euclid(2) == 0;
                let mx = if mr {
                    wall_w + 2.0 + mf * (shaft_w - 4.0).max(1.0)
                } else {
                    w - wall_w - 2.0 - mf * (shaft_w - 4.0).max(1.0)
                };
                let my =
                    (cy - (m.slot as f64 + 1.0) * (step_h * 0.26)).clamp(2.0, (h - 2.0).max(2.0));
                let mc = companion_color(m.slot, m.seed);
                p.set(
                    mx,
                    my - 1.0,
                    if failed(Some(m)) { 0x565a62 } else { mc },
                    true,
                );
                if m.waiting && beckon(m, d.t) {
                    p.lamp(mx, (my - 3.0).max(0.0), 0xffe466);
                }
            }
            self.draw_hero(p, d, pal, hx, cy, true, go_right);
        }

        self.draw_sparks(p, pal);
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

impl Scene for Dungeon {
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
        let dh = (d.rows * 4) as f64;

        let work = work_factor(&self.ps.dials, d.level);
        self.crew
            .update(&self.ps.dials.agents, self.ps.dials.coverage_boost);
        self.k_smoke = ease_tint(self.k_smoke, d.tint == Tint::Smoke);
        self.k_blue = ease_tint(self.k_blue, d.tint == Tint::Blue);

        let rest = self.ps.dials.at_rest();
        self.delve = approach(
            self.delve,
            if rest { 0.0 } else { 1.0 },
            if rest { 0.08 } else { 0.07 },
        );
        self.slash_t = (self.slash_t - 0.14).max(0.0);

        let floor_h = if h >= 16 { 2 } else { 1 };
        let floor_yf = h.saturating_sub(floor_h).max(3) as f64;

        if rest {
            if self.delve < 0.08 {
                self.scroll = approach(self.scroll, 0.0, 0.09);
            }
            // Gentle campfire ember pulse at rest!
            if self.sparks.len() < 8 && self.rng.f() < 0.07 {
                let fx = if d.tall {
                    wf * 0.56
                } else {
                    wf * 0.42 + if w >= 26 { 5.0 } else { 3.0 }
                };
                let fy = if d.tall {
                    hf * 0.62 - 1.5
                } else {
                    floor_yf - 1.5
                };
                self.sparks.push(DSpark {
                    x: fx + (self.rng.f() - 0.5) * 1.4,
                    y: fy * 2.0,
                    vx: (self.rng.f() - 0.5) * 0.08,
                    vy: -(0.12 + self.rng.f() * 0.16),
                    life: 16.0 + self.rng.f() * 18.0,
                    max_life: 34.0,
                    kind: SparkKind::Ember,
                });
            }
        } else {
            let speed = 0.24 + work * 0.85;
            self.scroll += speed * self.delve;
            self.stride = (self.stride + 0.18 + work * 0.34) % TAU;

            let hero_x = (wf * 0.40).round();
            let bay_w = if w >= 48 { 18.0 } else { 14.0 };
            let cur_bay = ((self.scroll + hero_x + 3.0 - bay_w * 0.5) / bay_w).floor() as i32;

            // Pop golden coin sparks when passing a treasure chest!
            if !d.tall && cur_bay >= 1 && cur_bay != self.last_chest_chunk {
                let rh = hash1(cur_bay as f64 * 29.3 + self.seed);
                if (0.30..0.56).contains(&rh) {
                    self.last_chest_chunk = cur_bay;
                    for _ in 0..5 {
                        if self.sparks.len() < 48 {
                            self.sparks.push(DSpark {
                                x: hero_x + 2.5,
                                y: (floor_yf - 1.5) * 2.0,
                                vx: (self.rng.f() - 0.5) * 0.7,
                                vy: -(0.4 + self.rng.f() * 0.6),
                                life: 14.0 + self.rng.f() * 12.0,
                                max_life: 26.0,
                                kind: SparkKind::Coin,
                            });
                        }
                    }
                }
            }

            // Periodic enchanted sword-slash arcs meeting slimes & bats!
            self.slash_cooldown -= 0.7 + work * 1.5;
            if self.slash_cooldown <= 0.0 && self.delve > 0.5 {
                self.slash_t = 1.0;
                self.slash_cooldown = 20.0 + self.rng.f() * 28.0 * (1.2 - work * 0.65);
                let sy = if d.tall {
                    hf * 0.50 - 1.0
                } else {
                    floor_yf - 1.4
                };
                for _ in 0..4 {
                    if self.sparks.len() < 48 {
                        self.sparks.push(DSpark {
                            x: hero_x + 3.5,
                            y: sy * 2.0,
                            vx: 0.25 + self.rng.f() * 0.65,
                            vy: (self.rng.f() - 0.5) * 0.6,
                            life: 12.0 + self.rng.f() * 10.0,
                            max_life: 22.0,
                            kind: SparkKind::Magic,
                        });
                    }
                }
            }

            // Grand Hall sprint (level 10): launch glittering arcane bolt volleys!
            if !d.tall && work > 0.78 && self.sparks.len() < 48 && self.rng.f() < 0.14 {
                self.sparks.push(DSpark {
                    x: hero_x + 3.0,
                    y: (floor_yf - 2.0) * 2.0,
                    vx: 1.4 + work * 0.8,
                    vy: (self.rng.f() - 0.5) * 0.15,
                    life: 24.0,
                    max_life: 24.0,
                    kind: SparkKind::Bolt,
                });
            }
        }

        // Floating bioluminescent cavern spores in Night mode!
        if d.night > 0.22 && self.sparks.len() < 52 && self.rng.f() < 0.09 + work * 0.12 {
            self.sparks.push(DSpark {
                x: self.rng.f() * wf,
                y: self.rng.f() * dh * 0.85,
                vx: (self.rng.f() - 0.5) * 0.12 - if rest { 0.0 } else { 0.15 },
                vy: -(0.04 + self.rng.f() * 0.10),
                life: 26.0 + self.rng.f() * 24.0,
                max_life: 50.0,
                kind: SparkKind::Spore,
            });
        }

        for sp in &mut self.sparks {
            sp.x += sp.vx;
            sp.y += sp.vy;
            if sp.kind == SparkKind::Coin {
                sp.vy += 0.08;
            }
            sp.life -= 1.0;
        }
        self.sparks.retain(|sp| {
            sp.life > 0.0 && sp.x >= -2.0 && sp.x <= wf + 2.0 && sp.y >= -2.0 && sp.y <= dh + 2.0
        });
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
