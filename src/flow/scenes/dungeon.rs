//! Dungeon follows a torchlit descent in tall views. Wide views scroll through
//! a stone keep, a library, a vault bridge and a crystal cavern. The party
//! camps on level ground and pauses on the stairs while waiting.

use std::f64::consts::{PI, TAU};

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, finished, Crew, Mate};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, clamp01, dist, hash, hash1, mix, noise1};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, blend_px, companion_color, custom_def, ease_tint, hero_tint,
    lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("dungeon", 58.0, |seed| Box::new(Dungeon::new(seed)));

const BIOME_LEN: f64 = 44.0;
const CHEST_STEP: f64 = 54.0;
const MOB_STEP: f64 = 34.0;

const TIER_HEIGHT: i32 = 15;
const LANDING: i32 = 5;
const FLIGHT: i32 = LANDING + TIER_HEIGHT;

/// One route for the stairs, the party's feet and the camera. Each floor starts
/// with a short walk across the landing, then a turn down the next flight.
struct Tower {
    left: i32,
    right: i32,
    travel: i32,
    camera: i32,
}

struct Climber {
    x: i32,
    y: i32,
    facing: i32,
    sitting: bool,
}

impl Climber {
    fn light_x(&self) -> i32 {
        self.x + self.facing * if self.sitting { 6 } else { 3 }
    }
}

impl Tower {
    fn new(w: usize, h: usize, scroll: f64) -> Self {
        let wall = (w as i32 / 7).clamp(2, 5);
        let travel = (scroll * 0.42).floor() as i32;
        // Follow the average descent. The hero moves a few pixels down the
        // screen on each flight and back up while crossing the landing.
        let camera = travel * TIER_HEIGHT / FLIGHT - (h as i32 / 2 + 4);
        Self {
            left: wall,
            right: w as i32 - wall,
            travel,
            camera,
        }
    }

    fn direction(tier: i32) -> i32 {
        if tier.rem_euclid(2) == 0 {
            1
        } else {
            -1
        }
    }

    // Negative steps cross the landing. The last tread meets the next
    // landing exactly, even when the view is too narrow for a full flight.
    fn stair_x(&self, tier: i32, step: i32) -> i32 {
        let span = (self.right - self.left - 9).clamp(0, FLIGHT);
        let landing = LANDING.min(span / 2);
        let offset = if step < 0 {
            (-step).min(landing)
        } else {
            (step * (span - landing) + TIER_HEIGHT / 2) / TIER_HEIGHT
        };
        let left = (self.left + self.right - span) / 2;
        if Self::direction(tier) > 0 {
            left + offset
        } else {
            left + span - offset
        }
    }

    fn climber(&self, behind: i32, resting: bool) -> Climber {
        let travel = self.travel - behind;
        let tier = travel.div_euclid(FLIGHT);
        let step = travel.rem_euclid(FLIGHT) - LANDING;
        // Only light a campfire on solid ground. On stairs, pause in place.
        let sitting = resting && step <= 0;
        let direction = Self::direction(tier);
        Climber {
            x: self.stair_x(tier, step),
            y: tier * TIER_HEIGHT + step.max(0) - self.camera,
            facing: if step < 0 && !sitting {
                -direction
            } else {
                direction
            },
            sitting,
        }
    }
}

#[inline]
fn quant(k: f64, steps: f64) -> f64 {
    (clamp01(k) * steps).floor() / steps
}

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

#[inline]
fn set_solid(p: &mut Painter, x: i32, y: i32, color: u32, keep: bool) {
    if x < 0 || y < 0 || x as usize >= p.w || y as usize >= p.h {
        return;
    }
    clear_dot_px(p, x, y);
    p.set(x as f64, y as f64, color, keep);
}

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
    if dist(q0, p.px[k0 + 1]) > 1900
        || dist(q0, p.px[k0 + p.w]) > 1900
        || dist(q0, p.px[k0 + p.w + 1]) > 1900
    {
        return;
    }
    p.dot(ix as f64, iy as f64, color);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SparkKind {
    Ember,
    Coin,
    Magic,
    Spore,
    Bolt,
    Dust,
    TrapSmoke,
}

#[derive(Clone, Debug)]
struct DSpark {
    /// Braille dot coordinates (`x` in `0..dw`, `y` in `0..dh`).
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    life: f64,
    max_life: f64,
    kind: SparkKind,
    variant: u8,
}

#[derive(Debug)]
struct Dungeon {
    ps: PixelScene,
    seed: f64,
    rng: Rng,
    crew: Crew,
    seeded_state: bool,
    delve: f64,
    speed: f64,
    scroll: f64,
    stride: f64,
    slash_t: f64,
    slash_cooldown: f64,
    last_chest_idx: i32,
    last_mob_idx: i32,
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
    brick_lo: u32,
    arch: u32,
    pillar_hi: u32,
    pillar_lo: u32,
    vault_dark: u32,
    chasm_top: u32,
    chasm_bot: u32,
    river_hi: u32,
    river_lo: u32,
    magma: u32,
    floor_hi: u32,
    floor_lo: u32,
    moss: u32,
    wood_hi: u32,
    wood_lo: u32,
    chain: u32,
    slit_sky: u32,
    shaft: u32,
    banner: u32,
    banner_lo: u32,
    books: [u32; 4],
    crystal_hi: u32,
    crystal_lo: u32,
    mush_caps: [u32; 3],
    mush_spot: u32,
    mush_stalk: u32,
    cloak_hi: u32,
    cloak_lo: u32,
    steel_hi: u32,
    steel_lo: u32,
    leather: u32,
    skin: u32,
    eye: u32,
    blade_aura: u32,
    slime_hi: u32,
    slime_mid: u32,
    slime_lo: u32,
    bat: u32,
    bone: u32,
    gold: u32,
    fire_core: u32,
    fire_mid: u32,
    fire_out: u32,
    torch_pool: u32,
    mist: u32,
    frost_hi: u32,
    frost_rune: u32,
}

impl Dungeon {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 79.0 + 43.0),
            crew: Crew::new(4, 24.0, 32.0),
            seeded_state: false,
            delve: 0.0,
            speed: 0.0,
            scroll: 0.0,
            stride: 0.0,
            slash_t: 0.0,
            slash_cooldown: 14.0,
            last_chest_idx: -999,
            last_mob_idx: -999,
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

    fn floor_row(h: usize) -> i32 {
        let hi = h as i32;
        if hi <= 6 {
            hi - 1
        } else if hi <= 10 {
            hi - 2
        } else if hi <= 18 {
            hi - 3
        } else {
            hi - 4
        }
    }

    fn hero_x(w: usize, delve: f64) -> f64 {
        let wf = w as f64;
        if w < 18 {
            lerp(wf * 0.28, wf * 0.34, delve)
        } else if w <= 34 {
            lerp(wf * 0.32, wf * 0.34, delve)
        } else if w >= 120 {
            lerp(wf * 0.42, wf * 0.26, delve)
        } else {
            lerp(wf * 0.38, wf * 0.34, delve)
        }
    }

    fn campfire_x(w: usize, hx: f64) -> f64 {
        let offset = match w {
            0..18 => 4.0,
            18..=34 => 6.0,
            _ => 8.0,
        };
        (hx + offset).min(w as f64 - 2.0)
    }

    fn biome_of(&self, bi: i32) -> u8 {
        if bi <= 0 {
            return 0; // Sunlit Stone Keep at spawn so idle campfire sits in cozy vaulted keep
        }
        bi.rem_euclid(4) as u8
    }

    fn palette(&self, d: &PixelDials) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let stone_hue = hue.map(|h| shift_hue(h, -24.0));
        let magic_hue = hue.map(|h| shift_hue(h, 48.0));
        let mush_hue = hue.map(|h| shift_hue(h, 118.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;
        let work = work_factor(&self.ps.dials, d.level);
        let bright_day = clamp01(self.delve * 0.75 + work * 0.25);

        // Warm cozy hearth umber at idle -> sunlit storybook slate-sandstone while delving -> deep indigo cavern at night
        let wt_day = wash_tint(mix(0x282124, 0x3b3544, bright_day), stone_hue, 0.50, 0.09);
        let wb_day = wash_tint(mix(0x1b1619, 0x282432, bright_day), stone_hue, 0.50, 0.08);
        let wt_night = wash_tint(0x0b1024, stone_hue, 0.46, 0.07);
        let wb_night = wash_tint(0x060a18, stone_hue, 0.46, 0.06);

        let bh_day = wash_tint(mix(0x463a3a, 0x5c5264, bright_day), stone_hue, 0.48, 0.09);
        let bl_day = wash_tint(mix(0x211b1e, 0x2e2838, bright_day), stone_hue, 0.48, 0.08);

        let pil_hi_day = wash_tint(mix(0x524646, 0x6c6274, bright_day), stone_hue, 0.46, 0.09);
        let pil_lo_day = wash_tint(mix(0x2d262a, 0x3a3444, bright_day), stone_hue, 0.46, 0.08);

        let fl_hi_day = wash_tint(mix(0x5c4e48, 0x726874, bright_day), stone_hue, 0.44, 0.08);
        let fl_lo_day = wash_tint(mix(0x362d2c, 0x423b48, bright_day), stone_hue, 0.44, 0.07);

        let t_env = |c: u32| apply_tints(c, s, b, 0x585f68, 0.68, 0.66);
        let t_fx = |c: u32| apply_tints(c, s, b, 0x7c848e, 0.42, 0.44);

        let cloak_hi_b = hero_tint(0xe04034, hue, 0.21);
        let cloak_lo_b = hero_tint(0x881e1c, hue, 0.18);
        let banner_b = hero_tint(0xc4302c, hue, 0.20);
        let aura_b = hero_tint(0x6ae8ff, magic_hue, 0.20);
        let crys_b = hero_tint(0x42e0f4, magic_hue, 0.20);
        let mush_0 = hero_tint(0x28e4da, magic_hue, 0.19);
        let mush_1 = hero_tint(0xb26eff, mush_hue, 0.19);
        let mush_2 = 0x3ce692;

        Pal {
            wall_top: t_env(mix(wt_day, wt_night, n)),
            wall_bot: t_env(mix(wb_day, wb_night, n)),
            brick_hi: t_env(mix(bh_day, wash_tint(0x192342, stone_hue, 0.45, 0.07), n)),
            brick_lo: t_env(mix(bl_day, wash_tint(0x0a0f22, stone_hue, 0.45, 0.06), n)),
            arch: t_env(mix(wash_tint(0x1f1920, stone_hue, 0.45, 0.07), 0x070a16, n)),
            pillar_hi: t_env(mix(
                pil_hi_day,
                wash_tint(0x202b4d, stone_hue, 0.45, 0.08),
                n,
            )),
            pillar_lo: t_env(mix(
                pil_lo_day,
                wash_tint(0x10172e, stone_hue, 0.45, 0.07),
                n,
            )),
            vault_dark: t_env(mix(0x120e14, 0x040712, n)),
            chasm_top: t_env(mix(wash_tint(0x162230, stone_hue, 0.45, 0.07), 0x050918, n)),
            chasm_bot: t_env(mix(0x0c1c28, 0x040d1c, n)),
            river_hi: t_fx(mix(0x48dce8, 0x20a4c8, n * 0.45)),
            river_lo: t_env(mix(0x146c86, 0x0a3854, n * 0.5)),
            magma: apply_tints(0xff641c, s, b, 0x70584a, 0.55, 0.72),
            floor_hi: t_env(mix(
                fl_hi_day,
                wash_tint(0x1c2846, stone_hue, 0.44, 0.08),
                n,
            )),
            floor_lo: t_env(mix(
                fl_lo_day,
                wash_tint(0x0f172c, stone_hue, 0.44, 0.07),
                n,
            )),
            moss: t_env(mix(0x3a944a, 0x166858, n)),
            wood_hi: t_env(mix(0x7c4c26, 0x34241a, n)),
            wood_lo: t_env(mix(0x442814, 0x1b120e, n)),
            chain: t_env(mix(0x6e7482, 0x2e3a52, n)),
            slit_sky: t_fx(mix(
                wash_tint(mix(0xf4be78, 0x8cccf8, bright_day), stone_hue, 0.35, 0.08),
                0x2c487c,
                n,
            )),
            shaft: apply_tints(
                mix(mix(0xffd284, 0xfff0b8, bright_day), 0x7cb0ff, n),
                s,
                b,
                0x8e96a0,
                0.7,
                0.45,
            ),
            banner: t_fx(mix(banner_b, mix(banner_b, 0x12182c, 0.42), n)),
            banner_lo: t_env(mix(mix(banner_b, 0x140a0e, 0.45), 0x0e1222, n)),
            books: [
                t_env(mix(0x71372b, 0x361e27, n)),
                t_env(mix(0x473438, 0x231932, n)),
                t_env(mix(0x93683d, 0x433335, n)),
                t_env(mix(0x395152, 0x142536, n)),
            ],
            crystal_hi: t_fx(mix(crys_b, 0xffffff, 0.25)),
            crystal_lo: t_fx(mix(crys_b, 0x102848, 0.55)),
            mush_caps: [t_fx(mush_0), t_fx(mush_1), t_fx(mush_2)],
            mush_spot: 0xf4fcff,
            mush_stalk: t_env(mix(0xc8c0ae, 0x7a96a8, n)),
            cloak_hi: apply_tints(
                mix(cloak_hi_b, 0x182034, n * 0.14),
                s,
                b,
                0x727880,
                0.36,
                0.52,
            ),
            cloak_lo: apply_tints(
                mix(cloak_lo_b, 0x0e1424, n * 0.18),
                s,
                b,
                0x484e56,
                0.38,
                0.54,
            ),
            steel_hi: apply_tints(mix(0xdce6f2, 0xaec4dc, n * 0.25), s, b, 0x9aa0a8, 0.4, 0.22),
            steel_lo: apply_tints(mix(0x647084, 0x46546e, n * 0.3), s, b, 0x52565c, 0.45, 0.3),
            leather: t_env(mix(0x7c4a26, 0x52321c, n * 0.45)),
            skin: mix(0xf4c89e, 0xd8b290, n * 0.2),
            eye: 0xfff8dc,
            blade_aura: apply_tints(aura_b, s, b, 0xa8b4be, 0.45, 0.35),
            slime_hi: t_fx(0x9affaa),
            slime_mid: t_fx(0x30d864),
            slime_lo: t_fx(0x147a38),
            bat: t_fx(mix(0x8848c8, 0xa064e4, n * 0.4)),
            bone: apply_tints(
                mix(0xf0ead8, 0xd4dcf0, n * 0.25),
                s,
                b,
                0xa8acb0,
                0.35,
                0.22,
            ),
            gold: 0xffd23f,
            fire_core: 0xfff8ce,
            fire_mid: 0xffc034,
            fire_out: 0xf25c16,
            torch_pool: apply_tints(mix(0xffa838, 0xff9a30, n), s, b, 0x9aa4b0, 0.52, 0.48),
            mist: mix(0x78808c, 0x323e54, n),
            frost_hi: 0xc8f0ff,
            frost_rune: 0x6cd8ff,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_mushroom(
        &self,
        p: &mut Painter,
        pal: &Pal,
        cx: i32,
        fy: i32,
        height: i32,
        cap_r: i32,
        ci: usize,
        vis: f64,
    ) {
        if vis <= 0.08 || height < 2 {
            return;
        }
        let cap_col = pal.mush_caps[ci % 3];
        let cap_lo = mix(cap_col, 0x0a1428, 0.42);
        let top_y = fy - height;
        // Soft bioluminescent aura around cap
        soft_orb(
            p,
            cx as f64,
            top_y as f64,
            (cap_r as f64 * 2.2).max(2.8),
            cap_col,
            0.28 * vis,
            true,
        );
        // Pale glowing stalk
        for y in (top_y + 1)..fy {
            set_solid(p, cx, y, pal.mush_stalk, false);
            if cap_r >= 3 && y >= fy - 2 {
                set_solid(p, cx + 1, y, mix(pal.mush_stalk, 0x203048, 0.35), false);
            }
        }
        // Domed glowing spotted cap
        for dx in -cap_r..=cap_r {
            let rim = dx.abs() == cap_r;
            let spot = (dx + ci as i32).rem_euclid(2) == 0 && !rim && cap_r >= 2;
            let c = if rim { cap_lo } else { cap_col };
            set_solid(p, cx + dx, top_y, c, true);
            if cap_r >= 2 && dx.abs() <= cap_r - 1 {
                let top_c = if spot { pal.mush_spot } else { cap_col };
                set_solid(p, cx + dx, top_y - 1, top_c, true);
            }
        }
        if vis > 0.45 {
            p.lamp(
                cx as f64,
                (top_y - if cap_r >= 2 { 1 } else { 0 }) as f64,
                cap_col,
            );
        }
    }

    fn draw_crystal(&self, p: &mut Painter, pal: &Pal, cx: i32, fy: i32, h_sp: i32, dir: i32) {
        if h_sp < 2 {
            return;
        }
        soft_orb(
            p,
            cx as f64,
            (fy - h_sp / 2) as f64,
            (h_sp as f64 * 1.4).max(2.5),
            pal.crystal_hi,
            0.24,
            true,
        );
        for dy in 1..=h_sp {
            let y = fy - dy;
            let ox = (dy * dir) / 3;
            let half = if dy == h_sp {
                0
            } else if dy <= h_sp / 2 {
                1
            } else {
                0
            };
            for dx in -half..=half {
                let c = if dy == h_sp || dx == -half {
                    0xeefcff
                } else if dx == 0 {
                    pal.crystal_hi
                } else {
                    pal.crystal_lo
                };
                set_solid(p, cx + ox + dx, y, c, true);
            }
        }
    }

    fn draw_corridor_bg(&self, p: &mut Painter, d: &PixelDials, pal: &Pal, fy: i32, hx: f64) {
        let w = p.w as i32;
        let h = p.h as i32;
        let scroll = self.scroll;
        let ceil_h = if h >= 20 {
            3
        } else if h >= 12 {
            2
        } else {
            1
        };
        let work = work_factor(&self.ps.dials, d.level);

        // Pass 1: Back wall + 4 cycling biomes per column
        for x in 0..w {
            let wx = x as f64 + scroll;
            let bi = (wx / BIOME_LEN).floor() as i32;
            let biome = self.biome_of(bi);
            let lx = (wx - bi as f64 * BIOME_LEN).floor() as i32;

            for y in 0..fy {
                let fy_k = quant(y as f64 / fy.max(1) as f64, 5.0);
                let col = match biome {
                    2 => {
                        // Subterranean Vault Bridge: open dark cavern chasm + far stalactites + river/magma
                        let far_x = (x as f64 + scroll * 0.28) * 0.14;
                        let stal = (noise1(far_x, 19.0) * (fy as f64 * 0.34)).floor() as i32;
                        if y <= ceil_h + stal {
                            pal.vault_dark
                        } else if y >= fy - 2 && fy >= 7 {
                            // Carved low stone bridge balustrade
                            if y == fy - 2 || lx.rem_euclid(4) == 0 {
                                pal.pillar_hi
                            } else {
                                pal.chasm_bot
                            }
                        } else {
                            let base = mix(pal.chasm_top, pal.chasm_bot, fy_k);
                            // Shimmering underground reflection near chasm bottom
                            if work > 0.68 && y >= fy - 4 {
                                mix(base, pal.magma, 0.22 * (1.0 - (fy - y) as f64 / 5.0))
                            } else {
                                base
                            }
                        }
                    }
                    3 => {
                        // Crystal Cavern: rugged deep stone wall with distant stalactite ridges
                        let far_x = (x as f64 + scroll * 0.32) * 0.11;
                        let ridge = noise1(far_x, 61.0);
                        let base = mix(pal.wall_top, pal.wall_bot, fy_k);
                        if y as f64 > fy as f64 * (0.45 + ridge * 0.25) {
                            mix(base, pal.brick_lo, 0.45)
                        } else {
                            base
                        }
                    }
                    1 => {
                        // A single leather spine spans both pixels above its shelf.
                        let in_col = lx.rem_euclid(14) <= 1;
                        if in_col {
                            if lx.rem_euclid(14) == 0 {
                                pal.pillar_hi
                            } else {
                                pal.pillar_lo
                            }
                        } else if y <= ceil_h {
                            pal.wood_lo
                        } else if (y - ceil_h).rem_euclid(3) == 0 {
                            pal.wood_hi
                        } else {
                            let shelf = (y - ceil_h) / 3;
                            let slot = hash(wx.floor(), shelf as f64, 31.0);
                            if slot < 0.14 {
                                pal.wood_lo
                            } else {
                                pal.books[((slot * 17.0) as usize) % pal.books.len()]
                            }
                        }
                    }
                    _ => {
                        // Sunlit Stone Keep: weathered staggered ashlar stone courses
                        let base = mix(pal.wall_top, pal.wall_bot, fy_k);
                        let course = y / 2;
                        let bx = ((wx.floor() as i32) + course * 3).rem_euclid(6);
                        if y % 2 == 0 && bx == 0 {
                            pal.brick_lo
                        } else if hash(
                            ((wx.floor() as i32 + course * 3) / 6) as f64,
                            course as f64,
                            7.0,
                        ) > 0.72
                        {
                            mix(base, pal.brick_hi, 0.35)
                        } else {
                            base
                        }
                    }
                };
                p.px[y as usize * p.w + x as usize] = col;
            }
        }

        // Pass 2: Repeating Gothic windows, sunbeams, banners, pillars, sconces, crystals, chandeliers
        let step_arch = 18;
        let a0 = ((scroll - 10.0) / step_arch as f64).floor() as i32;
        let a1 = ((scroll + w as f64 + 10.0) / step_arch as f64).ceil() as i32;
        for ai in a0..=a1 {
            let world_ax = ai * step_arch;
            let sx = (world_ax as f64 - scroll).round() as i32;
            let biome = self.biome_of((world_ax as f64 / BIOME_LEN).floor() as i32);

            if biome == 0 {
                // Gothic stone pillar + arched lancet window + angled volumetric sunbeam/moonbeam
                for y in ceil_h..fy {
                    set_solid(p, sx, y, pal.pillar_hi, false);
                    set_solid(p, sx + 1, y, pal.pillar_lo, false);
                }
                // Frozen ice-keep glowing frost runes on pillars when Tint::Blue
                if self.k_blue > 0.25 && fy >= 8 {
                    let ry = (ceil_h + fy) / 2;
                    set_solid(p, sx, ry, pal.frost_rune, true);
                    if fy >= 12 {
                        set_solid(p, sx, ry - 2, pal.frost_hi, true);
                    }
                }
                // Tall Gothic arched lancet window at sx + 5..=7
                let win_x = sx + 6;
                let win_top = (ceil_h + 1).min(fy - 1);
                let win_bot = (fy - if fy >= 12 { 3 } else { 2 }).max(win_top);
                if fy >= 6 {
                    for wy in win_top..=win_bot {
                        let hw = if wy == win_top && win_bot > win_top {
                            0
                        } else {
                            1
                        };
                        for dx in -hw..=hw {
                            let c = if dx == 0 && wy > win_top && fy >= 14 {
                                mix(pal.slit_sky, pal.pillar_lo, 0.35) // mullion bar
                            } else {
                                pal.slit_sky
                            };
                            set_solid(p, win_x + dx, wy, c, false);
                        }
                    }
                    // Angled volumetric sunbeam (or cool moonbeam at night!)
                    let beam_vis = (1.0 - self.k_smoke * 0.55) * lerp(0.32, 0.22, d.night);
                    for wy in win_top..fy {
                        let dy = (wy - win_top) as f64;
                        let bx = win_x as f64 + dy * 0.72;
                        let hw = 1.2 + dy * 0.16;
                        let r = hw.ceil() as i32;
                        for dx in -r..=r {
                            let px = bx + dx as f64;
                            let edge = 1.0 - (dx.abs() as f64 / (hw + 0.4));
                            let fade = 1.0 - (dy / (fy as f64 + 2.0)) * 0.55;
                            add_px(p, px, wy as f64, pal.shaft, edge * fade * beam_vis);
                        }
                    }
                }

                // Torn colored wall tapestry / heraldic banner beside alternating pillars
                if ai.rem_euclid(2) == 0 && fy >= 8 {
                    let bx = sx + 14;
                    let bh = (fy - ceil_h - 3).clamp(2, 6);
                    let sway = if (d.t * 0.08 + ai as f64).sin() > 0.35 {
                        1
                    } else {
                        0
                    };
                    for dy in 0..bh {
                        let ox = if dy >= bh - 1 { sway } else { 0 };
                        let col = if dy == bh - 1 {
                            pal.gold
                        } else if dy % 2 == 0 {
                            pal.banner
                        } else {
                            pal.banner_lo
                        };
                        set_solid(p, bx + ox, ceil_h + dy, col, true);
                        set_solid(
                            p,
                            bx + 1 + ox,
                            ceil_h + dy,
                            if dy == bh - 1 { pal.gold } else { pal.banner },
                            true,
                        );
                    }
                }

                // Iron wall sconce at sx + 11: IGNITES THE MOMENT HERO PASSES!
                let sc_x = sx + 11;
                let sc_y = (fy
                    - if fy >= 14 {
                        5
                    } else if fy >= 9 {
                        4
                    } else {
                        3
                    })
                .max(ceil_h);
                set_solid(p, sc_x, sc_y + 1, pal.chain, true);
                let lit = (sc_x as f64) <= hx + 5.0
                    || (self.delve < 0.2 && (sc_x as f64 - hx).abs() < 16.0);
                if lit {
                    let flick = 0.8 + 0.2 * (d.t * 0.45 + ai as f64 * 2.3).sin();
                    let fc = if (d.t as i32 + ai).rem_euclid(3) == 0 {
                        pal.fire_core
                    } else {
                        pal.fire_mid
                    };
                    p.lamp(sc_x as f64, sc_y as f64, fc);
                    soft_orb(
                        p,
                        sc_x as f64,
                        sc_y as f64,
                        if fy >= 12 { 5.5 } else { 3.5 },
                        pal.torch_pool,
                        0.34 * flick,
                        true,
                    );
                } else {
                    set_solid(p, sc_x, sc_y, pal.vault_dark, true);
                }
            } else if biome == 1 {
                // Warm library alcove desk candle
                let cx = sx + 7;
                let cy = (fy - 2).max(ceil_h);
                set_solid(p, cx, fy - 1, pal.wood_hi, true);
                set_solid(p, cx + 1, fy - 1, pal.wood_hi, true);
                p.lamp(cx as f64, cy as f64, pal.fire_mid);
                soft_orb(p, cx as f64, cy as f64, 4.0, pal.torch_pool, 0.28, true);
            } else if biome == 3 {
                // Giant faceted glowing crystal spires rising from floor & hanging from ceiling
                let ch = (fy - ceil_h - 1).clamp(2, 7);
                let h1 = (ch * 3 / 4).max(2);
                let h2 = (ch / 2).max(2);
                self.draw_crystal(p, pal, sx + 5, fy, h1, 1);
                self.draw_crystal(p, pal, sx + 8, fy, h2, -1);
                self.draw_crystal(p, pal, sx + 14, fy, (h1 - 1).max(2), 1);
            }

            // Ceiling vaulted arch rib + swaying iron chain / candle chandelier
            if fy >= 7 {
                for dy in 0..ceil_h {
                    let span = (ceil_h - dy) * 2;
                    for dx in -span..=span {
                        set_solid(p, sx + dx, dy, pal.arch, false);
                    }
                }
                let ch_x = sx + 9;
                let sway = ((d.t * 0.065 + ai as f64 * 1.7).sin() * 0.9).round() as i32;
                if fy >= 12 && ai.rem_euclid(2) == 1 {
                    // Glowing candle chandelier!
                    let drop = if fy >= 18 { 4 } else { 2 };
                    for dy in 0..drop {
                        set_solid(
                            p,
                            ch_x + if dy == drop - 1 { sway } else { 0 },
                            dy,
                            pal.chain,
                            false,
                        );
                    }
                    let cy = drop;
                    let cx = ch_x + sway;
                    for dx in -2..=2 {
                        set_solid(p, cx + dx, cy, pal.chain, true);
                    }
                    p.lamp((cx - 2) as f64, (cy - 1) as f64, pal.fire_mid);
                    p.lamp(cx as f64, (cy - 1) as f64, pal.fire_core);
                    p.lamp((cx + 2) as f64, (cy - 1) as f64, pal.fire_mid);
                    soft_orb(p, cx as f64, cy as f64, 5.5, pal.torch_pool, 0.26, true);
                } else if fy >= 9 {
                    // Swaying iron chain
                    let drop = (2 + ai.rem_euclid(3)).min(fy - 4);
                    for dy in 0..drop {
                        set_solid(
                            p,
                            ch_x + if dy >= drop - 1 { sway } else { 0 },
                            dy,
                            pal.chain,
                            false,
                        );
                    }
                }
            }
        }

        // Solid top ceiling band
        for y in 0..ceil_h.min(fy) {
            for x in 0..w {
                if y == 0
                    || (self.k_blue > 0.25
                        && y == ceil_h - 1
                        && (x + scroll as i32).rem_euclid(5) == 0)
                {
                    let c = if self.k_blue > 0.25 && y == ceil_h - 1 {
                        pal.frost_hi
                    } else {
                        pal.vault_dark
                    };
                    set_solid(p, x, y, c, false);
                }
            }
        }

        // Night transformation: giant glowing spotted bioluminescent mushrooms across the whole cavern!
        if d.night > 0.14 && fy >= 5 {
            let m_step = 15;
            let m0 = ((scroll - 8.0) / m_step as f64).floor() as i32;
            let m1 = ((scroll + w as f64 + 8.0) / m_step as f64).ceil() as i32;
            for mi in m0..=m1 {
                let h_val = hash1(mi as f64 * 29.3 + self.seed * 11.0);
                if h_val < 0.20 {
                    continue;
                }
                let mx = (mi * m_step) as f64 + h_val * 6.0 - scroll;
                let max_mh = (fy - ceil_h - 1).clamp(2, 7);
                let mh = 2 + ((hash1(mi as f64 * 43.1) * (max_mh - 1) as f64) as i32);
                let cap_r = if fy >= 12 && h_val > 0.55 {
                    3
                } else if fy >= 6 && h_val > 0.42 {
                    2
                } else {
                    1
                };
                self.draw_mushroom(
                    p,
                    pal,
                    mx.round() as i32,
                    fy,
                    mh,
                    cap_r,
                    mi.rem_euclid(3) as usize,
                    d.night,
                );
            }
        }

        // Pass 3: Chunky flagstone floor tiles + moss tufts + river/magma under bridge + glistening puddles!
        for x in 0..w {
            let wx = x as f64 + scroll;
            let bi = (wx / BIOME_LEN).floor() as i32;
            let biome = self.biome_of(bi);
            let iw = wx.floor() as i32;
            for y in fy..h {
                let dy = y - fy;
                if biome == 2 && dy >= 1 {
                    // Flowing turquoise underground river (or warm magma glow at peak!) under bridge deck
                    if work > 0.68 && (iw + (d.t * 0.2) as i32).rem_euclid(9) < 2 {
                        set_solid(p, x, y, pal.magma, false);
                    } else {
                        let rip =
                            ((iw as f64 - d.t * 0.45 + dy as f64 * 3.0) as i32).rem_euclid(5) == 0;
                        set_solid(
                            p,
                            x,
                            y,
                            if rip { pal.river_hi } else { pal.river_lo },
                            false,
                        );
                    }
                    continue;
                }
                let slab = (iw + dy * 2).rem_euclid(5) == 0;
                let is_moss = dy == 0 && hash(iw as f64, 3.0, 17.0) > 0.85 && self.k_blue < 0.35;
                let is_frost = dy == 0 && self.k_blue > 0.25 && iw.rem_euclid(3) == 0;
                let is_puddle = dy == 0 && hash((iw / 4) as f64, 9.0, 51.0) > 0.80;
                let col = if is_frost {
                    pal.frost_hi
                } else if is_moss {
                    pal.moss
                } else if is_puddle {
                    // Mirror warm torchlight shimmer when near the hero!
                    let near_torch = ((x as f64) - hx - 2.0).abs();
                    if near_torch < 9.0 {
                        mix(
                            pal.river_lo,
                            pal.fire_mid,
                            clamp01(1.0 - near_torch / 9.0) * 0.72,
                        )
                    } else {
                        pal.river_lo
                    }
                } else if dy == 0 && !slab {
                    pal.floor_hi
                } else if slab {
                    pal.vault_dark
                } else {
                    pal.floor_lo
                };
                set_solid(p, x, y, col, false);
            }
        }
    }

    fn draw_chests(&self, p: &mut Painter, pal: &Pal, fy: i32, hx: f64) {
        let w = p.w as f64;
        let c0 = ((self.scroll - 6.0) / CHEST_STEP).floor() as i32;
        let c1 = ((self.scroll + w + 6.0) / CHEST_STEP).ceil() as i32;
        for ci in c0..=c1 {
            if ci <= 0 {
                continue; // keep spawn hearth open for campfire
            }
            let world_x = ci as f64 * CHEST_STEP + 26.0;
            let sx = (world_x - self.scroll).round() as i32;
            if sx < -4 || sx > p.w as i32 + 4 {
                continue;
            }
            let open = (sx as f64) <= hx + 5.5;
            // Chunky 4x3 ornate banded wooden treasure chest
            for dx in 0..4 {
                let band = dx == 0 || dx == 3;
                set_solid(
                    p,
                    sx + dx,
                    fy - 1,
                    if band { pal.gold } else { pal.wood_lo },
                    true,
                );
                set_solid(
                    p,
                    sx + dx,
                    fy - 2,
                    if band { pal.wood_lo } else { pal.wood_hi },
                    true,
                );
            }
            if open {
                // Snapped-open arched lid + glowing gold hoard inside!
                p.lamp((sx + 1) as f64, (fy - 2) as f64, pal.gold);
                p.lamp((sx + 2) as f64, (fy - 2) as f64, pal.fire_core);
                set_solid(p, sx, fy - 3, pal.wood_hi, true);
                set_solid(p, sx + 1, fy - 3, pal.wood_lo, true);
                soft_orb(
                    p,
                    sx as f64 + 1.5,
                    (fy - 2) as f64,
                    3.2,
                    pal.gold,
                    0.28,
                    true,
                );
            } else {
                for dx in 0..4 {
                    set_solid(
                        p,
                        sx + dx,
                        fy - 3,
                        if dx == 1 || dx == 2 {
                            pal.wood_hi
                        } else {
                            pal.wood_lo
                        },
                        true,
                    );
                }
                set_solid(p, sx + 1, fy - 2, pal.gold, true); // brass clasp
                set_solid(p, sx + 2, fy - 2, pal.gold, true);
            }
        }
    }

    fn draw_monsters(&self, p: &mut Painter, d: &PixelDials, pal: &Pal, fy: i32, hx: f64) {
        if self.delve < 0.20 || d.level < 2.2 {
            return;
        }
        let work = work_factor(&self.ps.dials, d.level);
        let m0 = ((self.scroll - 8.0) / MOB_STEP).floor() as i32;
        let m1 = ((self.scroll + p.w as f64 + 8.0) / MOB_STEP).ceil() as i32;
        for mi in m0..=m1 {
            if mi <= 0 {
                continue;
            }
            let h_spawn = hash1(mi as f64 * 37.9 + self.seed * 7.0);
            if h_spawn > 0.42 + work * 0.56 {
                continue;
            }
            let world_x = mi as f64 * MOB_STEP + 14.0;
            let raw_sx = world_x - self.scroll;
            // Disappear after cleaved behind hero; knockback flash right when struck!
            if raw_sx < hx + 2.5 {
                continue;
            }
            let struck = raw_sx < hx + 8.5 && self.slash_t > 0.1;
            let knock = if struck {
                (1.0 - self.slash_t) * 4.0
            } else {
                0.0
            };
            let sx = (raw_sx + knock).round() as i32;
            if sx < -5 || sx > p.w as i32 + 4 {
                continue;
            }
            let kind = if work > 0.68 && mi.rem_euclid(4) == 3 {
                3 // Wisp skull
            } else {
                mi.rem_euclid(3)
            };
            let flash = struck && self.slash_t > 0.55;
            match kind {
                0 => {
                    // Squishy bouncing translucent emerald slime (4x3 with tiny eyes!)
                    let hop = ((d.t * 0.24 + mi as f64 * 1.9).sin().abs()
                        * if fy >= 10 { 2.0 } else { 1.0 })
                    .round() as i32;
                    let by = fy - 1 - hop;
                    let body = if flash { 0xffffff } else { pal.slime_mid };
                    let hi = if flash { 0xffffff } else { pal.slime_hi };
                    let lo = if flash { 0xffffff } else { pal.slime_lo };
                    for dx in 0..4 {
                        set_solid(p, sx + dx, by, lo, true);
                        set_solid(p, sx + dx, by - 1, body, true);
                    }
                    set_solid(p, sx + 1, by - 2, hi, true);
                    set_solid(p, sx + 2, by - 2, body, true);
                    if !flash {
                        set_solid(p, sx + 1, by - 1, 0x0e1810, true); // eyes facing hero
                        set_solid(p, sx + 2, by - 1, 0x0e1810, true);
                    }
                }
                1 => {
                    // Flapping purple cave bat swooping under arches (5x2!)
                    let swoop = ((d.t * 0.16 + mi as f64).sin() * if fy >= 12 { 2.0 } else { 1.0 })
                        .round() as i32;
                    let by = (fy - if fy >= 12 { 6 } else { 4 } + swoop).clamp(1, fy - 2);
                    let up = (d.t * 0.42 + mi as f64).sin() > 0.0;
                    let wy = if up { by - 1 } else { by + 1 };
                    let col = if flash { 0xffffff } else { pal.bat };
                    set_solid(p, sx - 2, wy, col, true);
                    set_solid(p, sx - 1, by, col, true);
                    set_solid(p, sx, by, col, true);
                    set_solid(p, sx + 1, by, col, true);
                    set_solid(p, sx + 2, wy, col, true);
                    if !flash {
                        p.lamp(sx as f64, by as f64, 0xff4858); // tiny glowing crimson eye
                    }
                }
                2 => {
                    // Clattering ivory skeleton warrior (4x5!)
                    let step = ((d.t * 0.25 + mi as f64).sin() > 0.0) as i32;
                    let col = if flash { 0xffffff } else { pal.bone };
                    set_solid(p, sx + step, fy - 1, col, true);
                    set_solid(p, sx + 2 - step, fy - 1, col, true);
                    set_solid(p, sx + 1, fy - 2, col, true);
                    set_solid(p, sx + 1, fy - 3, col, true);
                    set_solid(p, sx + 2, fy - 3, mix(col, 0x20242c, 0.35), true); // rib tick
                    set_solid(p, sx, fy - 3, pal.steel_hi, true); // raised rusty blade
                    set_solid(p, sx, fy - 4, pal.steel_hi, true);
                    if fy >= 6 {
                        set_solid(p, sx + 1, fy - 4, col, true); // skull
                        set_solid(p, sx + 2, fy - 4, col, true);
                        if !flash && fy >= 8 {
                            set_solid(p, sx + 1, fy - 5, col, true);
                            set_solid(p, sx + 2, fy - 5, col, true);
                        }
                    }
                }
                _ => {
                    // Floating glowing wisp skull at peak!
                    let bob = ((d.t * 0.2 + mi as f64).sin() * 1.4).round() as i32;
                    let by = (fy - if fy >= 12 { 5 } else { 3 } + bob).clamp(1, fy - 2);
                    soft_orb(
                        p,
                        sx as f64 + 1.0,
                        by as f64,
                        4.0,
                        pal.blade_aura,
                        0.36,
                        true,
                    );
                    let col = if flash { 0xffffff } else { pal.bone };
                    for dx in 0..3 {
                        set_solid(p, sx + dx, by - 1, col, true);
                        set_solid(p, sx + dx, by, pal.blade_aura, true);
                    }
                    set_solid(p, sx + 1, by + 1, col, true);
                    p.lamp(sx as f64, (by - 1) as f64, pal.blade_aura);
                }
            }
        }
    }

    fn draw_campfire(&self, p: &mut Painter, d: &PixelDials, pal: &Pal, fx: i32, fy: i32) {
        let flick = 0.85 + 0.15 * (d.t * 0.36).sin();
        let sway = ((d.t * 0.28).sin() * 0.7).round() as i32;
        // Giant cozy pulsing hearth light pool across walls, arches & floor!
        let rad = (p.w as f64 * 0.42).clamp(8.0, 24.0) * flick;
        soft_orb(
            p,
            fx as f64,
            (fy - 2) as f64,
            rad,
            pal.torch_pool,
            0.48,
            true,
        );
        soft_orb(
            p,
            fx as f64,
            (fy - 1) as f64,
            rad * 0.45,
            pal.fire_out,
            0.30,
            true,
        );

        // Ring of dark river stones + crossed logs
        set_solid(p, fx - 2, fy - 1, pal.pillar_lo, true);
        set_solid(p, fx + 2, fy - 1, pal.pillar_lo, true);
        set_solid(p, fx - 1, fy - 1, pal.wood_hi, true);
        set_solid(p, fx, fy - 1, pal.wood_lo, true);
        set_solid(p, fx + 1, fy - 1, pal.wood_hi, true);
        // Crackling roaring hearth flame (p.lamp white-hot core + gold + orange licks!)
        p.lamp(fx as f64, (fy - 2) as f64, pal.fire_core);
        set_solid(p, fx - 1, fy - 2, pal.fire_out, true);
        set_solid(p, fx + 1, fy - 2, pal.fire_mid, true);
        if fy >= 5 {
            p.lamp((fx + sway) as f64, (fy - 3) as f64, pal.fire_mid);
            set_solid(p, fx - sway, fy - 3, pal.fire_out, true);
        }
        if fy >= 9 && (d.t as usize) % 4 != 0 {
            set_solid(p, fx + sway, fy - 4, pal.fire_out, true);
        }
    }

    fn draw_hero(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        hx: i32,
        fy: i32,
        sitting: bool,
    ) {
        let tiny = p.w < 18 || fy < 5;
        let big = p.w >= 64 && fy >= 15;
        let flick = 0.86 + 0.14 * (d.t * 0.42).sin();

        if sitting {
            // Backpack & broadsword planted diagonally behind the seated hero
            set_solid(p, hx - 2, fy - 1, pal.leather, true);
            set_solid(p, hx - 2, fy - 2, pal.wood_hi, true);
            if !tiny {
                set_solid(p, hx - 3, fy - 1, pal.steel_lo, true);
                set_solid(p, hx - 4, fy - 2, pal.steel_hi, true);
                set_solid(p, hx - 4, fy - 3, pal.gold, true); // crossguard
                set_solid(p, hx - 5, fy - 4, pal.steel_hi, true);
            }
            // Crouched hooded hero warming hands toward campfire on the right!
            set_solid(p, hx - 1, fy - 1, pal.cloak_lo, true);
            set_solid(p, hx, fy - 1, pal.leather, true); // tucked boots
            set_solid(p, hx + 1, fy - 1, pal.leather, true);
            set_solid(p, hx - 1, fy - 2, pal.cloak_hi, true);
            set_solid(p, hx, fy - 2, pal.steel_hi, true);
            set_solid(p, hx + 1, fy - 2, pal.cloak_hi, true);
            set_solid(p, hx + 2, fy - 2, pal.skin, true); // outstretched warm hand!
            set_solid(p, hx - 1, fy - 3, pal.cloak_hi, true);
            set_solid(p, hx, fy - 3, pal.cloak_hi, true);
            set_solid(p, hx + 1, fy - 3, pal.eye, true); // bright eye glowing in firelight!
            if fy >= 6 {
                set_solid(p, hx - 1, fy - 4, pal.cloak_hi, true); // pointed hood peak
                set_solid(p, hx, fy - 4, pal.cloak_hi, true);
            }
            if big {
                set_solid(p, hx - 2, fy - 3, pal.cloak_lo, true);
                set_solid(p, hx, fy - 5, pal.cloak_hi, true);
            }
            return;
        }

        // Active torchlight pool dancing dramatically over walls, arches, floor & ceiling!
        let torch_x = hx
            + if tiny {
                2
            } else if big {
                4
            } else {
                3
            };
        let torch_y = fy
            - if tiny {
                3
            } else if big {
                7
            } else {
                5
            };
        let pool_r = (p.w as f64 * 0.36).clamp(8.0, 22.0) * flick;
        soft_orb(
            p,
            torch_x as f64,
            torch_y as f64,
            pool_r,
            pal.torch_pool,
            0.44,
            true,
        );

        let stride_a = self.stride.sin() > 0.0;
        let bob = if self.stride.cos() > 0.55 && !tiny {
            1
        } else {
            0
        };
        let cape_wave = (d.t * 0.34).sin();

        if tiny {
            // Crisp 4x4 compact hero for 6x3
            set_solid(
                p,
                hx + if stride_a { 0 } else { 1 },
                fy - 1,
                pal.leather,
                true,
            );
            set_solid(p, hx - 1, fy - 2, pal.cloak_lo, true);
            set_solid(p, hx, fy - 2, pal.steel_hi, true);
            set_solid(p, hx + 1, fy - 2, pal.cloak_hi, true);
            set_solid(p, hx, fy - 3, pal.cloak_hi, true);
            set_solid(p, hx + 1, fy - 3, pal.eye, true);
            set_solid(p, hx + 2, fy - 2, pal.wood_hi, true);
            p.lamp((hx + 2) as f64, (fy - 3) as f64, pal.fire_core);
            return;
        }

        if big {
            // Grand 8x8 storybook adventurer for 40x12!
            let by = fy - bob;
            // Animated 2-phase stride boots & legs
            let (l1, l2) = if stride_a { (-1, 2) } else { (0, 1) };
            set_solid(p, hx + l1, fy - 1, pal.leather, true);
            set_solid(p, hx + l2, fy - 1, pal.leather, true);
            set_solid(p, hx + l1, fy - 2, pal.steel_lo, true);
            set_solid(p, hx + l2, fy - 2, pal.steel_lo, true);
            // Animated 5-px billowing trailing cape/scarf
            for ci in 1..=5 {
                let wy = ((d.t * 0.36 - ci as f64 * 0.95).sin() * 0.9).round() as i32;
                let col = if ci <= 2 { pal.cloak_hi } else { pal.cloak_lo };
                set_solid(p, hx - 1 - ci, by - 5 + wy + (ci / 3), col, true);
                if ci <= 3 {
                    set_solid(p, hx - 1 - ci, by - 4 + wy, pal.cloak_lo, true);
                }
            }
            // Broad draped cloak shoulders + steel chestplate + gold belt buckle
            for dx in -1..=2 {
                set_solid(
                    p,
                    hx + dx,
                    by - 3,
                    if dx == 1 { pal.gold } else { pal.leather },
                    true,
                );
                set_solid(
                    p,
                    hx + dx,
                    by - 4,
                    if dx >= 0 { pal.steel_hi } else { pal.cloak_hi },
                    true,
                );
                set_solid(p, hx + dx, by - 5, pal.cloak_hi, true);
            }
            // Pointed hooded head + warm face + crisp bright eye pixel
            set_solid(p, hx - 1, by - 6, pal.cloak_hi, true);
            set_solid(p, hx, by - 6, pal.cloak_lo, true);
            set_solid(p, hx + 1, by - 6, pal.skin, true);
            set_solid(p, hx + 2, by - 6, pal.eye, true);
            set_solid(p, hx - 1, by - 7, pal.cloak_hi, true);
            set_solid(p, hx, by - 7, pal.cloak_hi, true);
            set_solid(p, hx + 1, by - 7, pal.cloak_hi, true);
            set_solid(p, hx - 2, by - 7, pal.cloak_lo, true);
            // Forward raised hand gripping flickering torch
            set_solid(p, hx + 3, by - 5, pal.skin, true);
            set_solid(p, hx + 4, by - 5, pal.wood_hi, true);
            set_solid(p, hx + 4, by - 6, pal.wood_hi, true);
            p.lamp((hx + 4) as f64, (by - 7) as f64, pal.fire_core);
            set_solid(
                p,
                hx + 4,
                by - 8,
                if (d.t as usize) % 2 == 0 {
                    pal.fire_mid
                } else {
                    pal.fire_out
                },
                true,
            );
            // Gleaming diagonal enchanted broadsword (or resting at swing angle)
            if self.slash_t <= 0.05 {
                set_solid(p, hx + 3, by - 3, pal.gold, true);
                set_solid(p, hx + 4, by - 3, pal.steel_hi, true);
                set_solid(p, hx + 5, by - 4, pal.steel_hi, true);
                set_solid(p, hx + 6, by - 4, pal.blade_aura, true);
            }
        } else {
            // Bold chunky 6x6 iconic hero for 15x4, 24x8, 120x5!
            let by = fy - if fy >= 10 { bob } else { 0 };
            let (l1, l2) = if stride_a { (-1, 1) } else { (0, 0) };
            set_solid(p, hx + l1, fy - 1, pal.leather, true);
            set_solid(p, hx + l2, fy - 1, pal.steel_lo, true);
            // Billowing 4-px trailing cape/scarf
            for ci in 1..=4 {
                let wy = if (cape_wave - ci as f64 * 0.45).sin() > 0.3 {
                    -1
                } else {
                    0
                };
                let col = if ci <= 2 { pal.cloak_hi } else { pal.cloak_lo };
                set_solid(p, hx - 1 - ci, (by - 3 + wy).max(0), col, true);
            }
            // Steel tunic + gold belt + draped cloak shoulders
            set_solid(p, hx - 1, by - 2, pal.cloak_lo, true);
            set_solid(p, hx, by - 2, pal.steel_hi, true);
            set_solid(p, hx + 1, by - 2, pal.gold, true);
            set_solid(p, hx - 1, by - 3, pal.cloak_hi, true);
            set_solid(p, hx, by - 3, pal.steel_hi, true);
            set_solid(p, hx + 1, by - 3, pal.cloak_hi, true);
            // Hooded head + tiny bright eye pixel
            set_solid(p, hx - 1, by - 4, pal.cloak_hi, true);
            set_solid(p, hx, by - 4, pal.cloak_hi, true);
            set_solid(p, hx + 1, by - 4, pal.eye, true);
            if fy >= 6 {
                set_solid(p, hx - 1, by - 5, pal.cloak_hi, true);
                set_solid(p, hx, by - 5, pal.cloak_hi, true);
            }
            // Raised torch + flame lamp
            set_solid(p, hx + 2, by - 3, pal.skin, true);
            set_solid(p, hx + 3, by - 3, pal.wood_hi, true);
            set_solid(p, hx + 3, by - 4, pal.wood_hi, true);
            p.lamp((hx + 3) as f64, (by - 5).max(0) as f64, pal.fire_core);
            // Gleaming broadsword
            if self.slash_t <= 0.05 {
                set_solid(p, hx + 2, by - 2, pal.gold, true);
                set_solid(p, hx + 3, by - 2, pal.steel_hi, true);
                set_solid(p, hx + 4, by - 2, pal.blade_aura, true);
            }
        }

        // HUGE sweeping crescent enchanted blade slash arc!
        if self.slash_t > 0.05 {
            let k = 1.0 - self.slash_t; // 0 -> 1 sweep
            let rx = if big { 7.8 } else { 5.4 };
            let ry = if big { 4.2 } else { 2.7 };
            let scx = hx as f64 + 1.8;
            let scy = fy as f64 - if big { 4.2 } else { 2.8 };
            let head_ang = lerp(-PI * 0.42, PI * 0.36, k);
            let tail_ang = head_ang - 1.35 * self.slash_t;
            let steps = 16;
            for i in 0..=steps {
                let f = i as f64 / steps as f64;
                let a = lerp(tail_ang, head_ang, f);
                let ax = scx + a.cos() * rx;
                let ay = scy + a.sin() * ry;
                let ix = ax.round() as i32;
                let iy = ay.round() as i32;
                let outer_x = (scx + a.cos() * (rx + 1.0)).round() as i32;
                if iy >= 0 && iy < fy {
                    set_solid(p, outer_x, iy, pal.blade_aura, true);
                    set_solid(
                        p,
                        ix,
                        iy,
                        if f > 0.45 { 0xffffff } else { pal.blade_aura },
                        true,
                    );
                }
            }
            soft_orb(
                p,
                scx + rx * 0.7,
                scy,
                rx * 0.85,
                pal.blade_aura,
                0.34 * self.slash_t,
                true,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_companion(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        m: &Mate,
        cx: i32,
        fy: i32,
        sitting: bool,
    ) {
        let base = companion_color(m.slot, m.seed);
        let hi = mix(base, 0xffffff, 0.28);
        let lo = mix(base, 0x0e1018, 0.38);
        let bob = if !sitting && (self.stride + m.slot as f64 * 1.4).sin() > 0.3 {
            1
        } else {
            0
        };
        let by = fy - bob;

        match m.slot % 4 {
            0 => {
                // Wizard: tall pointed hat + flowing robe + glowing crystal staff
                set_solid(p, cx, fy - 1, lo, true);
                set_solid(p, cx + 1, fy - 1, base, true);
                set_solid(p, cx, by - 2, base, true);
                set_solid(p, cx + 1, by - 2, base, true);
                set_solid(p, cx, by - 3, pal.skin, true);
                set_solid(p, cx - 1, by - 4, hi, true);
                set_solid(p, cx, by - 4, base, true);
                set_solid(p, cx + 1, by - 4, hi, true);
                set_solid(p, cx, by - 5, hi, true);
                set_solid(p, cx + 2, by - 2, pal.wood_hi, true);
                set_solid(p, cx + 2, by - 3, pal.wood_hi, true);
                p.lamp((cx + 2) as f64, (by - 4).max(0) as f64, pal.blade_aura);
            }
            1 => {
                // Squire: round shield + helm + bobbing warm lantern
                set_solid(p, cx, fy - 1, pal.leather, true);
                set_solid(p, cx + 1, fy - 1, pal.steel_lo, true);
                set_solid(p, cx, by - 2, base, true);
                set_solid(p, cx + 1, by - 2, pal.steel_hi, true);
                set_solid(p, cx, by - 3, pal.steel_hi, true);
                set_solid(p, cx + 1, by - 3, hi, true);
                p.lamp((cx + 2) as f64, (by - 2).max(0) as f64, pal.fire_mid);
            }
            2 => {
                // Owl / Fairy familiar: hovering glowing companion wings above the party!
                let hover = ((d.t * 0.22 + m.seed * TAU).sin() * 1.3).round() as i32;
                let flap = if (d.t * 0.45 + m.seed * 6.0).sin() > 0.0 {
                    -1
                } else {
                    0
                };
                let uy = (fy - if fy >= 10 { 6 } else { 4 } + hover).clamp(1, fy - 2);
                set_solid(p, cx - 1, uy + flap, base, true);
                set_solid(p, cx + 1, uy + flap, base, true);
                p.lamp(cx as f64, uy as f64, hi);
                soft_orb(p, cx as f64, uy as f64, 2.6, base, 0.28, true);
            }
            _ => {
                // Ranger: feathered hood + cloak + curved wooden bow
                set_solid(p, cx, fy - 1, pal.leather, true);
                set_solid(p, cx - 1, by - 2, lo, true);
                set_solid(p, cx, by - 2, base, true);
                set_solid(p, cx + 1, by - 2, pal.wood_hi, true);
                set_solid(p, cx + 1, by - 3, pal.wood_hi, true);
                set_solid(p, cx, by - 3, base, true);
                set_solid(p, cx - 1, by - 4, hi, true); // feather!
                set_solid(p, cx, by - 4, base, true);
            }
        }
        if m.waiting && beckon(m, d.t) {
            p.lamp(cx as f64, (by - 6).max(0) as f64, pal.gold);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_party(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        hx: f64,
        fx: f64,
        fy: i32,
        sitting: bool,
    ) {
        for m in &self.crew.mates {
            if m.here <= 0.12 {
                continue;
            }
            let slide = (1.0 - m.here) * 10.0;
            let cx = if sitting {
                // Sit cozily gathered around both sides of the campfire!
                match m.slot % 4 {
                    0 => fx + 5.0 + slide,
                    1 => hx - 6.0 - slide,
                    2 => fx + 2.0,
                    _ => fx + 10.0 + slide,
                }
            } else {
                let offset = 6.0 + (m.slot as f64) * 5.2;
                let exit = if finished(Some(m)) {
                    (1.0 - m.here) * 12.0
                } else if failed(Some(m)) {
                    -(1.0 - m.here) * 8.0
                } else {
                    0.0
                };
                hx - offset - slide + exit
            };
            self.draw_companion(p, d, pal, m, cx.round() as i32, fy, sitting);
        }
    }

    fn draw_smoke_mist(&self, p: &mut Painter, d: &PixelDials, pal: &Pal, fy: i32) {
        if self.k_smoke < 0.18 {
            return;
        }
        for x in 0..p.w as i32 {
            let n = noise1((x as f64 + d.t * 0.25 + self.scroll * 0.35) * 0.09, 97.0);
            if n > 0.35 {
                let a = (n - 0.35) * 0.65 * self.k_smoke;
                blend_px(p, x as f64, (fy - 1) as f64, pal.mist, a, false);
                if fy >= 8 && n > 0.58 {
                    blend_px(p, x as f64, (fy - 2) as f64, pal.mist, a * 0.65, false);
                }
            }
        }
    }

    fn draw_sparks(&self, p: &mut Painter, pal: &Pal) {
        for sp in &self.sparks {
            let k = clamp01(sp.life / sp.max_life);
            if k <= 0.05 {
                continue;
            }
            match sp.kind {
                SparkKind::Bolt => {
                    // Flying glowing arcane bolt streak (lights up upcoming arches!)
                    let px = sp.x;
                    let py = sp.y * 0.5;
                    soft_orb(p, px, py, 3.0, pal.blade_aura, 0.35 * k, true);
                    p.lamp(px.round(), py.round(), 0xffffff);
                    set_solid(
                        p,
                        px.round() as i32 - 1,
                        py.round() as i32,
                        pal.blade_aura,
                        true,
                    );
                }
                SparkKind::Coin => {
                    let c = if sp.variant % 2 == 0 {
                        pal.gold
                    } else {
                        pal.fire_core
                    };
                    safe_dot(p, sp.x, sp.y, c);
                }
                SparkKind::Ember => {
                    let c = if k > 0.55 {
                        pal.fire_core
                    } else if k > 0.25 {
                        pal.fire_mid
                    } else {
                        pal.fire_out
                    };
                    safe_dot(p, sp.x, sp.y, c);
                }
                SparkKind::Magic => {
                    let c = if k > 0.5 { 0xffffff } else { pal.blade_aura };
                    safe_dot(p, sp.x, sp.y, c);
                }
                SparkKind::Spore => {
                    let c = pal.mush_caps[(sp.variant as usize) % 3];
                    safe_dot(p, sp.x, sp.y, c);
                }
                SparkKind::Dust => {
                    safe_dot(p, sp.x, sp.y, pal.shaft);
                }
                SparkKind::TrapSmoke => {
                    safe_dot(p, sp.x, sp.y, pal.mist);
                }
            }
        }
    }

    fn draw_climber(&self, p: &mut Painter, d: &PixelDials, pal: &Pal, hero: &Climber) {
        let x = |dx| hero.x + dx * hero.facing;
        let y = hero.y;
        let light = hero.light_x();
        if hero.sitting {
            self.draw_campfire(p, d, pal, light, y);
            set_solid(p, x(1), y - 1, pal.leather, true);
            set_solid(p, x(2), y - 2, pal.skin, true);
        } else {
            let flicker = 0.32 + 0.05 * (d.t * 0.42).sin();
            soft_orb(
                p,
                light as f64,
                (y - 5) as f64,
                9.0,
                pal.torch_pool,
                flicker,
                true,
            );
            set_solid(p, x(2), y - 3, pal.skin, true);
            set_solid(p, light, y - 3, pal.wood_hi, true);
            set_solid(p, light, y - 4, pal.fire_out, true);
            p.lamp(light as f64, (y - 5) as f64, pal.fire_core);
            // Plant one boot on the tread and lift the trailing foot.
            let lift = i32::from(self.stride.sin() > 0.0);
            set_solid(p, x(-1), y - 1 - lift, pal.steel_lo, true);
            set_solid(p, x(1), y - 2, pal.gold, true);
        }
        set_solid(p, x(0), y - 1, pal.leather, true);
        let by = y + i32::from(hero.sitting);
        // The hood, face and trailing cloak turn with the torch.
        for dy in 3..=5 {
            set_solid(p, x(-1), by - dy, pal.cloak_hi, true);
            set_solid(p, x(0), by - dy, pal.cloak_hi, true);
        }
        set_solid(p, x(1), by - 5, pal.cloak_hi, true);
        set_solid(p, x(0), by - 4, pal.cloak_lo, true);
        set_solid(p, x(1), by - 4, pal.eye, true);
        set_solid(p, x(1), by - 3, pal.cloak_hi, true);
        set_solid(p, x(0), by - 3, pal.steel_hi, true);
        set_solid(p, x(-1), by - 2, pal.cloak_lo, true);
        set_solid(p, x(-2), by - 2, pal.cloak_hi, true);
        set_solid(p, x(-2), by - 3, pal.cloak_lo, true);
        if !hero.sitting {
            set_solid(p, x(0), by - 2, pal.steel_hi, true);
            set_solid(p, x(-3), by - 2, pal.cloak_lo, true);
        }
    }

    fn render_tall(&self, p: &mut Painter, d: &PixelDials, pal: &Pal) {
        let w = p.w as i32;
        let h = p.h as i32;
        let tower = Tower::new(p.w, p.h, self.scroll);
        let (in_l, in_r) = (tower.left, tower.right);
        let hero = tower.climber(0, self.delve < 0.22);

        // Fill base stone tower interior
        for y in 0..h {
            let k = quant(y as f64 / h.max(1) as f64, 8.0);
            let bg = mix(pal.wall_top, pal.wall_bot, k);
            p.px[y as usize * p.w..(y + 1) as usize * p.w].fill(bg);
        }

        let first = tower.camera.div_euclid(TIER_HEIGHT);
        let last = (tower.camera + h).div_euclid(TIER_HEIGHT) + 1;
        for ti in first..=last {
            let fy = ti * TIER_HEIGHT - tower.camera;
            let top_y = fy - TIER_HEIGHT + 2;
            let biome = ti.rem_euclid(4);
            let stair_left = Tower::direction(ti) > 0;

            // Glowing arched doorway in center of tier
            let dx_c = (in_l + in_r) / 2;
            for y in (fy - 5).max(0)..fy.min(h) {
                let hw = if y == fy - 5 { 1 } else { 2 };
                for dx in -hw..=hw {
                    set_solid(p, dx_c + dx, y, pal.vault_dark, false);
                }
            }
            if biome == 3 {
                self.draw_crystal(p, pal, in_l + 4, fy, 4, 1);
                self.draw_crystal(p, pal, in_r - 5, fy, 3, -1);
            }
            for x in [in_l + 2, in_r - 3] {
                p.lamp(x as f64, (fy - 4) as f64, pal.fire_mid);
                soft_orb(
                    p,
                    x as f64,
                    (fy - 4) as f64,
                    4.5,
                    pal.torch_pool,
                    0.25,
                    true,
                );
            }

            // Night glowing giant mushrooms per tier
            if d.night > 0.2 {
                let mx = if stair_left { in_r - 5 } else { in_l + 4 };
                self.draw_mushroom(p, pal, mx, fy, 4, 2, ti.rem_euclid(3) as usize, d.night);
            }

            // Hanging swaying chandelier under previous slab
            let ch_y = top_y + 2;
            if ch_y >= 0 && ch_y < h + 2 {
                let cx = (in_l + in_r) / 2 + ((d.t * 0.06 + ti as f64).sin() * 0.8).round() as i32;
                set_solid(p, cx, top_y, pal.chain, false);
                set_solid(p, cx, top_y + 1, pal.chain, false);
                for dx in -2..=2 {
                    set_solid(p, cx + dx, ch_y, pal.chain, true);
                }
                p.lamp((cx - 2) as f64, (ch_y - 1) as f64, pal.fire_mid);
                p.lamp((cx + 2) as f64, (ch_y - 1) as f64, pal.fire_mid);
            }

            // Leave an opening at the head of the flight.
            let opening = tower.stair_x(ti, 0);
            for dy in 0..2 {
                let sy = fy + dy;
                if sy < 0 || sy >= h {
                    continue;
                }
                for x in in_l..in_r {
                    if (x - opening).abs() <= 1 {
                        continue;
                    }
                    let c = if dy == 0 {
                        if self.k_blue > 0.25 && x.rem_euclid(3) == 0 {
                            pal.frost_hi
                        } else if x.rem_euclid(5) == 0 {
                            pal.vault_dark
                        } else {
                            pal.floor_hi
                        }
                    } else {
                        pal.floor_lo
                    };
                    set_solid(p, x, sy, c, false);
                }
            }

            // Treasure chest on alternating tiers
            if biome == 2 {
                let cx = if stair_left { in_r - 8 } else { in_l + 6 };
                for dx in 0..3 {
                    set_solid(p, cx + dx, fy - 1, pal.wood_hi, true);
                    set_solid(
                        p,
                        cx + dx,
                        fy - 2,
                        if dx == 1 { pal.gold } else { pal.wood_lo },
                        true,
                    );
                }
                if ti < tower.travel / FLIGHT {
                    p.lamp((cx + 1) as f64, (fy - 2) as f64, pal.gold);
                }
            }
        }

        // Draw the entire flight in front of the *next* room's decorations.
        let edge = mix(pal.wood_hi, pal.fire_mid, 0.35 - 0.15 * d.night);
        for ti in first..last {
            let dir = Tower::direction(ti);
            for step in 0..TIER_HEIGHT {
                let y = ti * TIER_HEIGHT + step - tower.camera;
                let x = tower.stair_x(ti, step);
                set_solid(p, x - dir, y, pal.wood_lo, false);
                set_solid(p, x, y, pal.wood_hi, false);
                if step % 2 == 0 {
                    set_solid(p, x + dir, y, edge, false);
                    set_solid(p, x + 2 * dir, y, edge, false);
                } else {
                    set_solid(p, x + dir, y, pal.wood_hi, false);
                }
            }
        }

        // Thick outer weathered stone tower walls + arrow-slit windows
        for y in 0..h {
            let wy = y + tower.camera;
            let slit = (4..=7).contains(&wy.rem_euclid(TIER_HEIGHT));
            for x in 0..in_l {
                let c = if slit && x == in_l / 2 {
                    pal.slit_sky
                } else if x == in_l - 1 {
                    pal.pillar_hi
                } else {
                    pal.pillar_lo
                };
                set_solid(p, x, y, c, false);
            }
            for x in in_r..w {
                let c = if slit && x == in_r + (w - in_r) / 2 {
                    pal.slit_sky
                } else if x == in_r {
                    pal.pillar_hi
                } else {
                    pal.pillar_lo
                };
                set_solid(p, x, y, c, false);
            }
        }

        for mate in &self.crew.mates {
            if mate.here > 0.15 {
                let pos = tower.climber(7 + mate.slot as i32 * 6, false);
                if pos.y >= 5 {
                    self.draw_companion(p, d, pal, mate, pos.x, pos.y, hero.sitting);
                }
            }
        }
        self.draw_climber(p, d, pal, &hero);
        self.draw_smoke_mist(p, d, pal, hero.y);
        self.draw_sparks(p, pal);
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
        let fy = Self::floor_row(p.h);
        let sitting = self.delve < 0.22;
        let hx = Self::hero_x(p.w, self.delve);
        let hxi = hx.round() as i32;
        let fxi = Self::campfire_x(p.w, hx).round() as i32;

        self.draw_corridor_bg(p, d, &pal, fy, hx);
        self.draw_chests(p, &pal, fy, hx);
        self.draw_monsters(p, d, &pal, fy, hx);

        if sitting {
            self.draw_campfire(p, d, &pal, fxi, fy);
        }
        self.draw_party(p, d, &pal, hx, fxi as f64, fy, sitting);
        self.draw_hero(p, d, &pal, hxi, fy, sitting);

        self.draw_smoke_mist(p, d, &pal, fy);
        self.draw_sparks(p, &pal);
    }
}

impl Scene for Dungeon {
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
        let target_delve = if rest {
            0.0
        } else {
            clamp01(0.28 + work * 0.72)
        };
        let target_speed = if rest { 0.0 } else { 0.28 + work * 1.15 };

        if !self.seeded_state {
            self.seeded_state = true;
            self.delve = target_delve;
            self.speed = target_speed;
            self.k_smoke = if d.tint == Tint::Smoke { 1.0 } else { 0.0 };
            self.k_blue = if d.tint == Tint::Blue { 1.0 } else { 0.0 };
        } else {
            self.delve = approach(self.delve, target_delve, 0.055);
            self.speed = approach(self.speed, target_speed, 0.06);
            self.k_smoke = ease_tint(self.k_smoke, d.tint == Tint::Smoke);
            self.k_blue = ease_tint(self.k_blue, d.tint == Tint::Blue);
        }

        self.crew.update(&self.ps.dials.agents, d.boost);

        let walk_threshold = if d.tall { 0.22 } else { 0.15 };
        if !rest && self.delve > walk_threshold {
            self.scroll += self.speed;
            self.stride += 0.24 + work * 0.34;
        }

        let wf = self.w as f64;
        let dh = (self.h * 2) as f64;
        let (hx, fy, sitting, light_x) = if d.tall {
            let hero = Tower::new(self.w, self.h, self.scroll).climber(0, self.delve < 0.22);
            (
                hero.x as f64,
                hero.y as f64,
                hero.sitting,
                hero.light_x() as f64,
            )
        } else {
            let hx = Self::hero_x(self.w, self.delve);
            let sitting = self.delve < 0.22;
            let light = if sitting {
                Self::campfire_x(self.w, hx)
            } else {
                hx + 3.0
            };
            (hx, Self::floor_row(self.h) as f64, sitting, light)
        };

        // Campfire rising warm embers at idle
        if sitting && self.sparks.len() < 48 && self.rng.f() < 0.24 {
            self.sparks.push(DSpark {
                x: light_x + (self.rng.f() - 0.5) * 2.6,
                y: (fy - 2.2) * 2.0,
                vx: (self.rng.f() - 0.5) * 0.12,
                vy: -(0.14 + self.rng.f() * 0.18),
                life: 16.0 + self.rng.f() * 14.0,
                max_life: 30.0,
                kind: SparkKind::Ember,
                variant: 0,
            });
        }

        // Torch trailing sparks while delving
        if !sitting && !rest && self.sparks.len() < 76 && self.rng.f() < 0.16 + work * 0.22 {
            self.sparks.push(DSpark {
                x: light_x + (self.rng.f() - 0.5) * 0.8,
                y: (fy - 4.8).max(0.5) * 2.0,
                vx: if d.tall { 0.0 } else { -self.speed * 0.38 } + (self.rng.f() - 0.5) * 0.1,
                vy: -(0.08 + self.rng.f() * 0.14),
                life: 12.0 + self.rng.f() * 10.0,
                max_life: 22.0,
                kind: SparkKind::Ember,
                variant: 0,
            });
        }

        // Sunlit dust motes / library rune sparkles
        if d.night < 0.45 && self.sparks.len() < 76 && self.rng.f() < 0.08 {
            let library = !d.tall
                && self.biome_of(((self.scroll + wf * 0.5) / BIOME_LEN).floor() as i32) == 1;
            self.sparks.push(DSpark {
                x: self.rng.f() * wf,
                y: (1.0 + self.rng.f() * (fy - 2.0).max(1.0)) * 2.0,
                vx: -self.speed * 0.25 + (self.rng.f() - 0.5) * 0.06,
                vy: if library { -0.06 } else { 0.03 },
                life: 20.0 + self.rng.f() * 18.0,
                max_life: 38.0,
                kind: if library {
                    SparkKind::Magic
                } else {
                    SparkKind::Dust
                },
                variant: 0,
            });
        }

        // Pop treasure chests -> launch arcing bouncing gold coins!
        if !d.tall && !sitting && !rest {
            let ci = ((self.scroll + hx + 5.5 - 26.0) / CHEST_STEP).floor() as i32;
            if ci > 0 && ci != self.last_chest_idx {
                self.last_chest_idx = ci;
                let cx = ci as f64 * CHEST_STEP + 26.0 - self.scroll + 1.5;
                if (0.0..=wf).contains(&cx) {
                    for k in 0..7 {
                        if self.sparks.len() >= 96 {
                            break;
                        }
                        self.sparks.push(DSpark {
                            x: cx + (self.rng.f() - 0.5) * 1.4,
                            y: (fy - 2.2) * 2.0,
                            vx: (self.rng.f() - 0.35) * 0.85,
                            vy: -(0.55 + self.rng.f() * 0.65),
                            life: 24.0 + self.rng.f() * 14.0,
                            max_life: 38.0,
                            kind: SparkKind::Coin,
                            variant: k,
                        });
                    }
                }
            }

            // Trigger dramatic crescent blade slash when a monster reaches sword range!
            let mi = ((self.scroll + hx + 8.5 - 14.0) / MOB_STEP).floor() as i32;
            if mi > 0 && mi != self.last_mob_idx && d.level >= 2.2 {
                let h_spawn = hash1(mi as f64 * 37.9 + self.seed * 7.0);
                if h_spawn <= 0.42 + work * 0.56 {
                    self.last_mob_idx = mi;
                    self.slash_t = 1.0;
                    self.slash_cooldown = 12.0;
                    for _ in 0..6 {
                        if self.sparks.len() < 96 {
                            self.sparks.push(DSpark {
                                x: hx + 6.5 + (self.rng.f() - 0.5) * 2.5,
                                y: (fy - 2.5 - self.rng.f() * 2.0) * 2.0,
                                vx: 0.25 + self.rng.f() * 0.75,
                                vy: (self.rng.f() - 0.6) * 0.7,
                                life: 12.0 + self.rng.f() * 10.0,
                                max_life: 22.0,
                                kind: SparkKind::Magic,
                                variant: 1,
                            });
                        }
                    }
                }
            }
        }

        // Periodic heroic slashes in busy corridors
        if self.slash_t > 0.0 {
            self.slash_t = (self.slash_t - 0.12).max(0.0);
        } else if !d.tall && !sitting && !rest && work > 0.45 {
            self.slash_cooldown -= 1.0;
            if self.slash_cooldown <= 0.0 {
                self.slash_t = 1.0;
                self.slash_cooldown = lerp(34.0, 14.0, work) + self.rng.f() * 10.0;
            }
        }

        // Arcane bolt volleys streaking down the corridor at peak level 9-10!
        if !d.tall
            && !sitting
            && !rest
            && d.level >= 8.4
            && (d.t as usize) % 14 == 0
            && self.sparks.len() < 96
        {
            self.sparks.push(DSpark {
                x: hx + 5.0,
                y: (fy - 3.2 - self.rng.f() * 1.4).max(1.0) * 2.0,
                vx: 1.55 + work * 0.65,
                vy: (self.rng.f() - 0.5) * 0.06,
                life: 36.0,
                max_life: 36.0,
                kind: SparkKind::Bolt,
                variant: 0,
            });
        }

        // Nighttime rising luminous bioluminescent cavern spores!
        if d.night > 0.18 && self.sparks.len() < 96 && self.rng.f() < 0.14 + work * 0.16 {
            self.sparks.push(DSpark {
                x: self.rng.f() * wf,
                y: self.rng.f() * (fy * 2.0).min(dh),
                vx: (self.rng.f() - 0.5) * 0.14 - if rest { 0.0 } else { self.speed * 0.25 },
                vy: -(0.05 + self.rng.f() * 0.12),
                life: 24.0 + self.rng.f() * 24.0,
                max_life: 48.0,
                kind: SparkKind::Spore,
                variant: (self.rng.int() % 3) as u8,
            });
        }

        // Fizzled grey trap smoke curls when Tint::Smoke is active
        if self.k_smoke > 0.28 && self.sparks.len() < 96 && self.rng.f() < 0.16 {
            self.sparks.push(DSpark {
                x: self.rng.f() * wf,
                y: (fy - 0.5) * 2.0,
                vx: -self.speed * 0.35 + (self.rng.f() - 0.5) * 0.12,
                vy: -(0.08 + self.rng.f() * 0.12),
                life: 16.0 + self.rng.f() * 14.0,
                max_life: 30.0,
                kind: SparkKind::TrapSmoke,
                variant: 0,
            });
        }

        let floor_dy = (fy - 0.2) * 2.0;
        for sp in &mut self.sparks {
            sp.x += sp.vx;
            sp.y += sp.vy;
            if sp.kind == SparkKind::Coin {
                sp.vy += 0.11;
                if sp.y >= floor_dy && sp.vy > 0.0 {
                    sp.y = floor_dy;
                    sp.vy = -sp.vy * 0.48; // lively flagstone coin bounce!
                    sp.vx *= 0.78;
                }
            }
            sp.life -= 1.0;
        }
        self.sparks.retain(|sp| {
            sp.life > 0.0 && sp.x >= -3.0 && sp.x <= wf + 3.0 && sp.y >= -2.0 && sp.y <= dh + 2.0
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tower_walks_every_step_without_jumping_between_floors() {
        for (cols, rows) in [(15, 9), (17, 11), (23, 12), (22, 60)] {
            let mut scene = Dungeon::new(737.0);
            scene.ensure(cols, rows);
            scene.dials().strength = 10.0;
            let mut previous = None;
            let mut depth = 0;
            for _ in 0..180 {
                scene.step();
                scene.grid();
                let tower = Tower::new(scene.w, scene.h, scene.scroll);
                let hero = tower.climber(0, false);
                let world_y = hero.y + tower.camera;
                assert!((depth..=depth + 1).contains(&world_y));
                depth = world_y;
                if let Some((x, y)) = previous {
                    assert!(hero.x.abs_diff(x) <= 1 && hero.y.abs_diff(y) <= 1);
                }
                previous = Some((hero.x, hero.y));

                // Check the painted boot and its support, including the turn
                // through each opening and the flight past the old bookcase.
                let pal = scene.palette(&scene.ps.frame_dials());
                let p = &scene.ps.painter;
                let foot = hero.y as usize * p.w + hero.x as usize;
                assert_eq!(p.px[foot - p.w], pal.leather);
                assert_eq!(
                    p.get(hero.light_x() as f64, (hero.y - 5) as f64),
                    pal.fire_core
                );
                assert!(!p.px.iter().any(|color| pal.books.contains(color)));
                if world_y % TIER_HEIGHT != 0 {
                    assert_eq!(p.px[foot], pal.wood_hi);
                } else {
                    let edge = mix(pal.wood_hi, pal.fire_mid, 0.35);
                    assert!([pal.floor_hi, pal.vault_dark, pal.wood_hi, edge].contains(&p.px[foot]));
                }
            }
            assert!(depth >= 5 * TIER_HEIGHT);
        }
    }

    #[test]
    fn waiting_on_a_stair_keeps_the_party_in_place_until_work_resumes() {
        let mut scene = Dungeon::new(42.0);
        scene.ensure(17, 11);
        scene.dials().coverage_boost = 60.0;
        scene.dials().strength = 1.0;
        scene.step();
        let tower = |s: &Dungeon| Tower::new(s.w, s.h, s.scroll);
        assert!(tower(&scene).climber(0, true).sitting);
        scene.dials().strength = 10.0;
        for _ in 0..40 {
            scene.step();
            scene.grid();
        }
        let stopped = tower(&scene);
        assert!(!stopped.climber(0, true).sitting);
        scene.dials().waiting = true;
        for _ in 0..80 {
            scene.step();
            scene.grid();
            assert_eq!(tower(&scene).travel, stopped.travel);
        }
        scene.dials().waiting = false;
        for _ in 0..40 {
            scene.step();
            scene.grid();
        }
        assert!(tower(&scene).travel > stopped.travel);
    }
}
