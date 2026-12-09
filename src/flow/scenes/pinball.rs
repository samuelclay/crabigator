//! Pinball: Microsoft *3D Pinball: Space Cadet* inspired slanted trapezoidal
//! arcade cabinet. Foreshortened cosmic cobalt-indigo playfield with beveled
//! gunmetal side walls, right-side plunger shooter lane curving into a top arch,
//! asymmetric left curved hyperspace ramp, staggered 4-bumper attack cluster,
//! segmented center mission rank compass ring, twin triangular rubber
//! slingshots, chunky tapered ivory-and-red flippers, gleaming steel multiballs
//! with real 2D perspective-mapped physics, and the iconic right-side brushed
//! metallic HUD with live amber dot-matrix score display and rank badge.

use std::f64::consts::TAU;

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, resting, Crew};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, clamp, clamp01, hash1, mix, noise1};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, blend_px, companion_color, custom_def, dot_line, dot_ring,
    ease_tint, hero_tint, lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("pinball", 268.0, |seed| Box::new(Pinball::new(seed)));

const PLAY_RIGHT: f64 = 0.835;
const PLAY_MID: f64 = 0.42;
const SHOOTER_U: f64 = 0.918;
const MISSION_U: f64 = 0.41;
const MISSION_V: f64 = 0.585;

/// Crisp 3x5 bitmap glyphs for the amber dot-matrix score display (`0`..`9` + `-`).
const DIGITS_3X5: [[u8; 5]; 11] = [
    [0b111, 0b101, 0b101, 0b101, 0b111], // 0
    [0b010, 0b110, 0b010, 0b010, 0b111], // 1
    [0b111, 0b001, 0b111, 0b100, 0b111], // 2
    [0b111, 0b001, 0b111, 0b001, 0b111], // 3
    [0b101, 0b101, 0b111, 0b001, 0b001], // 4
    [0b111, 0b100, 0b111, 0b001, 0b111], // 5
    [0b111, 0b100, 0b111, 0b101, 0b111], // 6
    [0b111, 0b001, 0b001, 0b010, 0b010], // 7
    [0b111, 0b101, 0b111, 0b101, 0b111], // 8
    [0b111, 0b101, 0b111, 0b001, 0b111], // 9
    [0b000, 0b000, 0b111, 0b000, 0b000], // - (TILT)
];

/// Asymmetric curved left hyperspace ramp control points in `(u, v)`.
const RAMP_PTS: [(f64, f64); 6] = [
    (0.11, 0.56),
    (0.075, 0.42),
    (0.085, 0.28),
    (0.16, 0.17),
    (0.27, 0.125),
    (0.37, 0.15),
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum BallMode {
    Parked,
    Launching(f64),
    Play,
}

#[derive(Clone, Debug)]
struct Ball {
    u: f64,
    v: f64,
    vu: f64,
    vv: f64,
    trail: [(f64, f64); 4],
    mode: BallMode,
    active: bool,
    color: Option<u32>,
}

impl Ball {
    fn parked() -> Self {
        let pos = (SHOOTER_U, 0.805);
        Self {
            u: pos.0,
            v: pos.1,
            vu: 0.0,
            vv: 0.0,
            trail: [pos; 4],
            mode: BallMode::Parked,
            active: false,
            color: None,
        }
    }

    fn push_trail(&mut self) {
        self.trail[3] = self.trail[2];
        self.trail[2] = self.trail[1];
        self.trail[1] = self.trail[0];
        self.trail[0] = (self.u, self.v);
    }

    fn reset_trail(&mut self) {
        self.trail = [(self.u, self.v); 4];
    }
}

#[derive(Clone, Copy, Debug)]
struct Bumper {
    u: f64,
    v: f64,
    r: f64,
    flash: f64,
    kind: u8,
}

#[derive(Clone, Debug)]
struct Spark {
    u: f64,
    v: f64,
    vu: f64,
    vv: f64,
    life: f64,
    col: u32,
}

#[derive(Clone, Copy)]
struct TableGeo {
    cab_l: f64,
    cab_r: f64,
    cx: f64,
    top_y: f64,
    bot_y: f64,
    top_hw: f64,
    bot_hw: f64,
    wall_w: f64,
    hud_rect: Option<(usize, usize, usize, usize)>,
    top_marquee_h: usize,
}

impl TableGeo {
    fn compute(w: usize, h: usize, tall: bool) -> Self {
        let wf = w as f64;
        let hf = h as f64;
        if tall {
            let marquee_h = if h >= 28 {
                12
            } else if h >= 16 {
                6
            } else {
                0
            };
            let top_y = marquee_h as f64 + 1.0;
            let bot_y = (hf - 1.0).max(top_y + 2.0);
            let wall_w = if w >= 32 { 2.4 } else { 1.4 };
            let bot_hw = (wf * 0.48 - wall_w * 0.5).max(3.0);
            let top_hw = (bot_hw * 0.72).max(2.2);
            return Self {
                cab_l: 0.0,
                cab_r: wf,
                cx: wf * 0.5,
                top_y,
                bot_y,
                top_hw,
                bot_hw,
                wall_w,
                hud_rect: None,
                top_marquee_h: marquee_h,
            };
        }

        // Wide band frames get the iconic right-side Space Cadet brushed HUD!
        let has_hud = w >= 64 && h >= 8;
        if has_hud {
            // Keep ultra-wide strips (e.g. 120x5) crisply proportioned instead of flat-stretched.
            let max_total = (hf * 15.6).max(80.0);
            let total_w = wf.min(max_total);
            let cab_l = ((wf - total_w) * 0.5 / 2.0).floor() * 2.0;
            let hud_w_raw = (total_w * 0.295).clamp(22.0, 44.0);
            let hud_w = ((hud_w_raw / 2.0).floor() * 2.0).max(20.0) as usize;
            let play_w = (total_w - hud_w as f64).max(24.0);
            let hud_x0 = (((cab_l + play_w) / 2.0).floor() * 2.0) as usize;
            let hud_x1 = (hud_x0 + hud_w).min(w);
            let cab_r = hud_x1 as f64;
            let cx = cab_l + (hud_x0 as f64 - cab_l) * 0.5;
            let pw = (hud_x0 as f64 - cab_l).max(8.0);
            let wall_w = if pw >= 44.0 { 2.4 } else { 1.6 };
            let bot_hw = (pw * 0.475 - wall_w * 0.35).max(4.0);
            let top_hw = (bot_hw * 0.68).max(3.0);
            Self {
                cab_l,
                cab_r,
                cx,
                top_y: if h >= 14 { 1.0 } else { 0.2 },
                bot_y: (hf - if h >= 18 { 0.6 } else { 0.1 }).max(2.0),
                top_hw,
                bot_hw,
                wall_w,
                hud_rect: Some((hud_x0, 0, hud_x1, h)),
                top_marquee_h: 0,
            }
        } else {
            let wall_w = if w >= 40 {
                2.2
            } else if w >= 24 {
                1.5
            } else {
                1.0
            };
            let bot_hw = (wf * 0.48 - wall_w * 0.25).max(2.5);
            let top_hw = (bot_hw * 0.68).max(1.8);
            Self {
                cab_l: 0.0,
                cab_r: wf,
                cx: wf * 0.5,
                top_y: if h >= 14 { 0.8 } else { 0.0 },
                bot_y: (hf - if h >= 18 { 0.4 } else { 0.0 }).max(2.0),
                top_hw,
                bot_hw,
                wall_w,
                hud_rect: None,
                top_marquee_h: 0,
            }
        }
    }

    #[inline]
    fn persp(v: f64) -> f64 {
        let vc = clamp01(v);
        0.78 * vc + 0.22 * vc * vc
    }

    #[inline]
    fn inv_persp(fy: f64) -> f64 {
        let f = clamp01(fy);
        (-0.78 + (0.78 * 0.78 + 0.88 * f).sqrt()) / 0.44
    }

    #[inline]
    fn half_w(&self, v: f64) -> f64 {
        lerp(self.top_hw, self.bot_hw, clamp01(v))
    }

    /// Project normalized table coordinate `(u, v) in [0, 1]^2` to quadrant pixel `(x, y)`.
    #[inline]
    fn project(&self, u: f64, v: f64) -> (f64, f64) {
        let hw = self.half_w(v);
        let sx = self.cx + (u - 0.5) * 2.0 * hw;
        let th = (self.bot_y - self.top_y).max(1.0);
        let sy = self.top_y + Self::persp(v) * th;
        (sx, sy)
    }

    /// Top arch curve inset in normalized `u` so upper corners round smoothly.
    #[inline]
    fn arch_inset(v: f64) -> f64 {
        if v >= 0.145 {
            0.0
        } else {
            let k = (0.145 - v.max(0.0)) / 0.145;
            0.16 * (1.0 - (1.0 - k * k).max(0.0).sqrt())
        }
    }

    /// Map quadrant pixel `(x, y)` back to `(u, v)` and horizontal wall distance in px.
    #[inline]
    fn unproject(&self, x: f64, y: f64) -> Option<(f64, f64, f64)> {
        let th = (self.bot_y - self.top_y).max(1.0);
        let fy = (y - self.top_y) / th;
        if !(-0.08..=1.06).contains(&fy) {
            return None;
        }
        let v = Self::inv_persp(fy);
        let hw = self.half_w(v).max(1.0);
        let inset = Self::arch_inset(v);
        let u = 0.5 + (x - self.cx) / (2.0 * hw);
        let edge_px = if u < inset {
            (inset - u) * 2.0 * hw
        } else if u > 1.0 - inset {
            (u - (1.0 - inset)) * 2.0 * hw
        } else {
            0.0
        };
        Some((u, v, edge_px))
    }
}

struct Pal {
    outer_top: u32,
    outer_bot: u32,
    wing_stripe: u32,
    wall_dark: u32,
    wall_mid: u32,
    chrome_hi: u32,
    chrome_mid: u32,
    deck_top: u32,
    deck_mid: u32,
    deck_bot: u32,
    nebula_a: u32,
    nebula_b: u32,
    lane_paint: u32,
    shooter_bg: u32,
    apron: u32,
    ramp_wire: u32,
    ramp_glow: u32,
    bumper_gold: u32,
    bumper_orange: u32,
    bumper_cyan: u32,
    bumper_hero: u32,
    flash_hot: u32,
    compass_off: u32,
    compass_a: u32,
    compass_b: u32,
    compass_core: u32,
    sling_body: u32,
    sling_band: u32,
    flip_ivory: u32,
    flip_rubber: u32,
    flip_hub: u32,
    plunger_tip: u32,
    ball_spec: u32,
    ball_body: u32,
    trail: u32,
    hud_bezel: u32,
    hud_hi: u32,
    hud_shadow: u32,
    hud_screen: u32,
    dmd_amber: u32,
    dmd_dim: u32,
    led_green: u32,
    led_red: u32,
    jewel_warm: u32,
    star: u32,
    smoke: u32,
}

#[derive(Debug)]
struct Pinball {
    ps: PixelScene,
    seed: f64,
    rng: Rng,
    crew: Crew,
    balls: [Ball; 3],
    mate_balls: [Ball; 4],
    bumpers: [Bumper; 4],
    rollover_flash: [f64; 3],
    target_flash: [f64; 3],
    sling_l_flash: f64,
    sling_r_flash: f64,
    ramp_flash: f64,
    compass_flash: f64,
    mission_hits: u32,
    score: u32,
    plunger_pull: f64,
    sparks: Vec<Spark>,
    flip_l: f64,
    flip_r: f64,
    flip_l_t: f64,
    flip_r_t: f64,
    chase_t: f64,
    smoke_t: f64,
    k_smoke: f64,
    k_blue: f64,
    was_rest: bool,
}

struct StepCtx<'a> {
    bumpers: &'a mut [Bumper; 4],
    rollover_flash: &'a mut [f64; 3],
    target_flash: &'a mut [f64; 3],
    sling_l_flash: &'a mut f64,
    sling_r_flash: &'a mut f64,
    ramp_flash: &'a mut f64,
    compass_flash: &'a mut f64,
    mission_hits: &'a mut u32,
    score: &'a mut u32,
    sparks: &'a mut Vec<Spark>,
    rng: &'a mut Rng,
    flip_l_t: &'a mut f64,
    flip_r_t: &'a mut f64,
    tilt: bool,
    aspect_x: f64,
}

impl Pinball {
    fn new(seed: f64) -> Self {
        let mate_balls = [
            Ball::parked(),
            Ball::parked(),
            Ball::parked(),
            Ball::parked(),
        ];
        Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 73.0 + 19.0),
            crew: Crew::new(4, 24.0, 32.0),
            balls: [Ball::parked(), Ball::parked(), Ball::parked()],
            mate_balls,
            // Classic Space Cadet asymmetric staggered 4-bumper attack cluster (upper-center-right!)
            bumpers: [
                Bumper {
                    u: 0.58,
                    v: 0.225,
                    r: 0.068,
                    flash: 0.0,
                    kind: 0,
                },
                Bumper {
                    u: 0.43,
                    v: 0.31,
                    r: 0.068,
                    flash: 0.0,
                    kind: 1,
                },
                Bumper {
                    u: 0.70,
                    v: 0.32,
                    r: 0.065,
                    flash: 0.0,
                    kind: 2,
                },
                Bumper {
                    u: 0.56,
                    v: 0.405,
                    r: 0.068,
                    flash: 0.0,
                    kind: 3,
                },
            ],
            rollover_flash: [0.0; 3],
            target_flash: [0.0; 3],
            sling_l_flash: 0.0,
            sling_r_flash: 0.0,
            ramp_flash: 0.0,
            compass_flash: 0.0,
            mission_hits: 0,
            score: 0,
            plunger_pull: 0.0,
            sparks: Vec::new(),
            flip_l: 0.0,
            flip_r: 0.0,
            flip_l_t: 0.0,
            flip_r_t: 0.0,
            chase_t: seed * 2.1,
            smoke_t: seed * 3.7,
            k_smoke: 0.0,
            k_blue: 0.0,
            was_rest: true,
        }
    }

    fn palette(&self, d: &PixelDials) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let deck_hue = hue.map(|h| shift_hue(h, -22.0));
        let alt_hue = hue.map(|h| shift_hue(h, 48.0));
        let warm_hue = hue.map(|h| shift_hue(h, -48.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;

        // Natural Day = crisp iconic Windows 95 CRT Space Cadet royal cobalt-navy + steel-lavender!
        // Natural Night = deep obsidian arcade blackroom with intense glowing neon rings & DMD!
        let outer_top = apply_tints(
            mix(
                wash_tint(0x454f68, deck_hue, 0.56, 0.08),
                wash_tint(0x07080f, deck_hue, 0.45, 0.04),
                n,
            ),
            s,
            b,
            0x2d3035,
            0.78,
            0.72,
        );
        let outer_bot = apply_tints(
            mix(
                wash_tint(0x2a3247, deck_hue, 0.56, 0.08),
                wash_tint(0x030408, deck_hue, 0.40, 0.03),
                n,
            ),
            s,
            b,
            0x1e2024,
            0.78,
            0.74,
        );
        let wing_stripe = apply_tints(
            mix(
                wash_tint(0x6d7ca0, hue, 0.54, 0.09),
                wash_tint(0x161b2c, hue, 0.50, 0.06),
                n,
            ),
            s,
            b,
            0x44474d,
            0.78,
            0.70,
        );

        let wall_dark = apply_tints(
            mix(
                wash_tint(0x273352, deck_hue, 0.64, 0.09),
                wash_tint(0x0d111e, deck_hue, 0.52, 0.05),
                n,
            ),
            s,
            b,
            0x26282c,
            0.80,
            0.72,
        );
        let wall_mid = apply_tints(
            mix(
                wash_tint(0x506594, deck_hue, 0.64, 0.10),
                wash_tint(0x1c243d, deck_hue, 0.56, 0.07),
                n,
            ),
            s,
            b,
            0x44474c,
            0.80,
            0.70,
        );
        let chrome_hi = apply_tints(
            mix(
                wash_tint(0xcfdaf2, alt_hue, 0.25, 0.05),
                wash_tint(0x7d97cc, alt_hue, 0.35, 0.08),
                n,
            ),
            s,
            b,
            0x8a8e94,
            0.75,
            0.65,
        );
        let chrome_mid = apply_tints(
            mix(
                wash_tint(0x889bc4, deck_hue, 0.35, 0.06),
                wash_tint(0x3f527d, deck_hue, 0.45, 0.08),
                n,
            ),
            s,
            b,
            0x5c6066,
            0.78,
            0.68,
        );

        let deck_top = apply_tints(
            mix(
                wash_tint(0x1a3a82, deck_hue, 0.80, 0.14),
                wash_tint(0x070c22, deck_hue, 0.68, 0.08),
                n,
            ),
            s,
            b,
            0x24262b,
            0.84,
            0.78,
        );
        let deck_mid = apply_tints(
            mix(
                wash_tint(0x273b94, hue, 0.82, 0.15),
                wash_tint(0x0b0e2a, hue, 0.72, 0.09),
                n,
            ),
            s,
            b,
            0x2a2c31,
            0.84,
            0.78,
        );
        let deck_bot = apply_tints(
            mix(
                wash_tint(0x132459, deck_hue, 0.78, 0.13),
                wash_tint(0x040612, deck_hue, 0.64, 0.07),
                n,
            ),
            s,
            b,
            0x1b1d21,
            0.84,
            0.78,
        );
        let nebula_a = apply_tints(
            mix(
                hero_tint(0x4b5bd4, hue, 0.17),
                wash_tint(0x1d235e, hue, 0.80, 0.11),
                n,
            ),
            s,
            b,
            0x3c3f45,
            0.85,
            0.78,
        );
        let nebula_b = apply_tints(
            mix(
                hero_tint(0x2d86d8, alt_hue, 0.16),
                wash_tint(0x13335a, alt_hue, 0.75, 0.10),
                n,
            ),
            s,
            b,
            0x36393f,
            0.85,
            0.78,
        );
        let lane_paint = apply_tints(
            mix(
                wash_tint(0x4c78c8, alt_hue, 0.68, 0.12),
                wash_tint(0x1d3163, alt_hue, 0.68, 0.10),
                n,
            ),
            s,
            b,
            0x44474d,
            0.84,
            0.74,
        );
        let shooter_bg = apply_tints(
            mix(
                wash_tint(0x0d1836, deck_hue, 0.62, 0.08),
                wash_tint(0x03050d, deck_hue, 0.55, 0.05),
                n,
            ),
            s,
            b,
            0x16181c,
            0.82,
            0.76,
        );
        let apron = apply_tints(
            mix(
                wash_tint(0x3a486b, deck_hue, 0.58, 0.08),
                wash_tint(0x101424, deck_hue, 0.50, 0.05),
                n,
            ),
            s,
            b,
            0x2d3036,
            0.80,
            0.72,
        );

        let ramp_wire = apply_tints(
            mix(
                hero_tint(0x52dcff, alt_hue, 0.17),
                hero_tint(0x36eeff, alt_hue, 0.21),
                n,
            ),
            s,
            b,
            0x7b7f86,
            0.84,
            0.76,
        );
        let ramp_glow = apply_tints(
            hero_tint(0x28b8f0, alt_hue, 0.19),
            s,
            b,
            0x62666c,
            0.85,
            0.80,
        );

        let bumper_gold = apply_tints(mix(0xffc832, 0xffd84d, n), s, b, 0x868684, 0.84, 0.80);
        let bumper_orange = apply_tints(
            hero_tint(0xff6b2e, warm_hue, 0.20),
            s,
            b,
            0x787675,
            0.85,
            0.80,
        );
        let bumper_cyan = apply_tints(
            hero_tint(0x28dcf4, alt_hue, 0.20),
            s,
            b,
            0x74787d,
            0.85,
            0.78,
        );
        let bumper_hero = apply_tints(hero_tint(0xee3b58, hue, 0.22), s, b, 0x787476, 0.85, 0.80);

        let flash_hot = if b > 0.01 {
            mix(0xf4ffff, 0x9ceeff, b * 0.72)
        } else {
            0xf2ffff
        };
        let compass_off = apply_tints(
            mix(
                wash_tint(0x27407c, deck_hue, 0.66, 0.09),
                wash_tint(0x111a3b, deck_hue, 0.62, 0.08),
                n,
            ),
            s,
            b,
            0x36383d,
            0.84,
            0.76,
        );
        let compass_a = bumper_cyan;
        let compass_b = bumper_gold;
        let compass_core = bumper_hero;

        let sling_body = apply_tints(
            mix(
                wash_tint(0x3a5696, hue, 0.62, 0.11),
                wash_tint(0x18254d, hue, 0.62, 0.09),
                n,
            ),
            s,
            b,
            0x3c3f45,
            0.84,
            0.74,
        );
        let sling_band = apply_tints(mix(0xffcd38, 0xffe054, n), s, b, 0x828486, 0.84, 0.80);

        let flip_ivory = apply_tints(
            mix(0xf5f7fb, 0xe8f0ff, n * 0.65),
            s,
            b,
            0x8c8f94,
            0.76,
            0.48,
        );
        let flip_rubber = apply_tints(hero_tint(0xe83042, hue, 0.22), s, b, 0x6c686a, 0.84, 0.76);
        let flip_hub = apply_tints(mix(0x36425e, 0x1e2842, n), s, b, 0x45474c, 0.78, 0.70);
        let plunger_tip = flip_rubber;

        let ball_spec = if b > 0.01 {
            mix(0xffffff, 0xd4f4ff, b * 0.55)
        } else {
            0xffffff
        };
        let ball_body = apply_tints(mix(0xc4cee0, 0xb2c2de, n), s, b, 0x868a90, 0.72, 0.58);
        let trail = apply_tints(mix(bumper_cyan, 0xffffff, 0.35), s, b, 0x7b7f86, 0.84, 0.68);

        // Brushed grey-purple Win95 Space Cadet HUD bezel in Day; dark anodized gunmetal in Night
        let hud_bezel = apply_tints(
            mix(
                wash_tint(0x646a84, hue, 0.56, 0.08),
                wash_tint(0x181b28, hue, 0.48, 0.05),
                n,
            ),
            s,
            b,
            0x3d4046,
            0.80,
            0.72,
        );
        let hud_hi = apply_tints(
            mix(
                wash_tint(0xa6aec8, hue, 0.44, 0.07),
                wash_tint(0x343c56, hue, 0.48, 0.06),
                n,
            ),
            s,
            b,
            0x62656b,
            0.78,
            0.68,
        );
        let hud_shadow = apply_tints(
            mix(
                wash_tint(0x282d40, deck_hue, 0.55, 0.07),
                wash_tint(0x090b12, deck_hue, 0.45, 0.04),
                n,
            ),
            s,
            b,
            0x1c1e22,
            0.80,
            0.74,
        );
        let hud_screen = mix(0x0c0a09, 0x050404, n);
        let dmd_amber = if b > 0.01 {
            mix(0xffb830, 0x6ce4ff, b * 0.88)
        } else {
            apply_tints(mix(0xffb226, 0xffc844, n), s, 0.0, 0x7a7670, 0.84, 0.0)
        };
        let dmd_dim = if b > 0.01 {
            mix(0x8c5c16, 0x2a6e8c, b * 0.85)
        } else {
            apply_tints(0x885814, s, 0.0, 0x454340, 0.84, 0.0)
        };
        let led_green = if b > 0.01 {
            mix(0x38e878, 0x64e8ff, b * 0.85)
        } else {
            apply_tints(0x34e072, s, 0.0, 0x5c605e, 0.85, 0.0)
        };
        let led_red = if b > 0.01 {
            mix(0xff4438, 0x3a9cff, b * 0.85)
        } else {
            apply_tints(0xff4238, s, 0.0, 0x625a5a, 0.85, 0.0)
        };
        let jewel_warm = if b > 0.01 {
            mix(0xffcc4a, 0x7ae8ff, b * 0.85)
        } else {
            0xffcc4a
        };

        Pal {
            outer_top,
            outer_bot,
            wing_stripe,
            wall_dark,
            wall_mid,
            chrome_hi,
            chrome_mid,
            deck_top,
            deck_mid,
            deck_bot,
            nebula_a,
            nebula_b,
            lane_paint,
            shooter_bg,
            apron,
            ramp_wire,
            ramp_glow,
            bumper_gold,
            bumper_orange,
            bumper_cyan,
            bumper_hero,
            flash_hot,
            compass_off,
            compass_a,
            compass_b,
            compass_core,
            sling_body,
            sling_band,
            flip_ivory,
            flip_rubber,
            flip_hub,
            plunger_tip,
            ball_spec,
            ball_body,
            trail,
            hud_bezel,
            hud_hi,
            hud_shadow,
            hud_screen,
            dmd_amber,
            dmd_dim,
            led_green,
            led_red,
            jewel_warm,
            star: mix(0xdbe8ff, 0xf2f7ff, n),
            smoke: 0x686c72,
        }
    }

    fn wormhole_led(slot: usize) -> (f64, f64) {
        match slot % 4 {
            0 => (0.11, 0.23),
            1 => (0.15, 0.29),
            2 => (0.10, 0.35),
            _ => (0.14, 0.41),
        }
    }

    fn start_launch(&mut self, idx: usize, work: f64, from_shooter: bool) {
        let b = &mut self.balls[idx];
        b.active = true;
        if from_shooter {
            b.u = SHOOTER_U;
            b.v = 0.805;
            b.vu = 0.0;
            b.vv = 0.0;
            b.mode = BallMode::Launching(0.0);
        } else {
            // Multiball ejects straight from the upper-left Space Cadet wormhole!
            let spd = 0.030 + work * 0.020;
            b.u = 0.24 + self.rng.f() * 0.16;
            b.v = 0.18 + self.rng.f() * 0.08;
            b.vu = 0.014 + self.rng.f() * 0.018;
            b.vv = spd * (0.28 + self.rng.f() * 0.45);
            b.mode = BallMode::Play;
        }
        b.reset_trail();
    }

    fn step_launching_ball(ball: &mut Ball, work: f64, rng: &mut Rng) -> f64 {
        let BallMode::Launching(phase) = ball.mode else {
            return 0.0;
        };
        ball.push_trail();
        let next = phase + 0.105 + work * 0.045;
        if next < 0.26 {
            // Compress the red-tipped coiled spring plunger downward
            let pull = next / 0.26;
            ball.u = SHOOTER_U;
            ball.v = lerp(0.805, 0.885, pull);
            ball.mode = BallMode::Launching(next);
            pull
        } else if next < 0.72 {
            // Snap plunger & rocket steel ball straight up the right shooter lane!
            let k = (next - 0.26) / 0.46;
            ball.u = SHOOTER_U;
            ball.v = lerp(0.86, 0.11, k);
            ball.mode = BallMode::Launching(next);
            (1.0 - k * 4.0).max(0.0)
        } else if next < 1.0 {
            // Sweep counterclockwise around the curved top chrome turnaround arch
            let k = (next - 0.72) / 0.28;
            let ang = lerp(0.08, 1.52, k);
            ball.u = lerp(SHOOTER_U, 0.56, k);
            ball.v = 0.11 - ang.sin() * 0.055;
            ball.mode = BallMode::Launching(next);
            0.0
        } else {
            // Drop cleanly across top rollover lanes into the 4-bumper attack cluster
            ball.u = 0.54 + (rng.f() - 0.5) * 0.08;
            ball.v = 0.09;
            ball.vu = -(0.010 + rng.f() * 0.014);
            ball.vv = 0.016 + work * 0.014;
            ball.mode = BallMode::Play;
            0.0
        }
    }

    fn spawn_sparks(
        sparks: &mut Vec<Spark>,
        rng: &mut Rng,
        u: f64,
        v: f64,
        col: u32,
        count: usize,
        aspect_x: f64,
    ) {
        for _ in 0..count {
            if sparks.len() >= 36 {
                break;
            }
            let a = rng.f() * TAU;
            let sp = 0.012 + rng.f() * 0.022;
            sparks.push(Spark {
                u,
                v,
                vu: a.cos() * sp / aspect_x.max(0.55),
                vv: a.sin() * sp,
                life: 0.65 + rng.f() * 0.35,
                col,
            });
        }
    }

    fn score_hit(ctx: &mut StepCtx<'_>, points: u32, bump_mission: bool) {
        if ctx.tilt {
            return;
        }
        *ctx.score = (*ctx.score + points) % 999_990;
        if bump_mission {
            *ctx.mission_hits = ctx.mission_hits.wrapping_add(1);
            if *ctx.mission_hits % 8 == 0 {
                *ctx.compass_flash = 1.0;
                *ctx.score = (*ctx.score + 1500) % 999_990;
            } else {
                *ctx.compass_flash = ctx.compass_flash.max(0.38);
            }
        }
    }

    fn step_ball_physics(
        ball: &mut Ball,
        ctx: &mut StepCtx<'_>,
        work: f64,
        spark_col: u32,
        allow_shooter_relaunch: bool,
    ) {
        let tilt = ctx.tilt;
        let aspect_x = ctx.aspect_x;
        ball.push_trail();

        let speed_scale = 0.78 + work * 0.66;
        let grav = 0.00175 * speed_scale;
        ball.vv += grav;
        ball.vu *= 0.996;
        ball.vv *= 0.996;

        let max_s = 0.056 * speed_scale;
        let cur_s = (ball.vu * ball.vu + ball.vv * ball.vv).sqrt();
        if cur_s > max_s && cur_s > 1e-6 {
            ball.vu = ball.vu / cur_s * max_s;
            ball.vv = ball.vv / cur_s * max_s;
        }

        ball.u += ball.vu;
        ball.v += ball.vv;

        // Curved top arch + outer left wall + right shooter-lane chrome divider
        let inset = TableGeo::arch_inset(ball.v);
        let left_lim = (0.045 + inset).max(0.045);
        let right_lim = (PLAY_RIGHT - 0.028 - inset * 0.45).min(PLAY_RIGHT - 0.025);
        if ball.u < left_lim {
            ball.u = left_lim;
            ball.vu = ball.vu.abs() * 0.88 + 0.004;
        } else if ball.u > right_lim {
            ball.u = right_lim;
            ball.vu = -(ball.vu.abs() * 0.88 + 0.004);
        }
        if ball.v < 0.068 {
            ball.v = 0.068;
            ball.vv = ball.vv.abs() * 0.84 + 0.005;
            ball.vu += (PLAY_MID - ball.u) * 0.035;
        }

        // Top 3 rollover lanes (`u = 0.34, 0.45, 0.56`)
        if !tilt && (0.09..=0.145).contains(&ball.v) {
            for (i, &lu) in [0.34, 0.45, 0.56].iter().enumerate() {
                if (ball.u - lu).abs() < 0.036 && ctx.rollover_flash[i] < 0.4 {
                    ctx.rollover_flash[i] = 1.0;
                    Self::score_hit(ctx, 150, false);
                }
            }
        }

        // Left curved hyperspace launch ramp boost when rushing upward on the left flank
        if !tilt && ball.vv < -0.012 && ball.u < 0.21 && (0.19..=0.52).contains(&ball.v) {
            *ctx.ramp_flash = 1.0;
            ball.vu += 0.0045 * speed_scale;
            ball.vv -= 0.0022 * speed_scale;
            if ball.v < 0.24 {
                ball.vu = (0.028 + work * 0.015).max(ball.vu.abs());
                ball.vv = 0.006;
                Self::score_hit(ctx, 500, true);
                Self::spawn_sparks(ctx.sparks, ctx.rng, ball.u, ball.v, 0x7ef2ff, 3, aspect_x);
            }
        }

        // Left hazard drop-target bank (`v = 0.47, 0.525, 0.58`)
        if !tilt && ball.u < 0.14 {
            for (i, &tv) in [0.47, 0.525, 0.58].iter().enumerate() {
                if (ball.v - tv).abs() < 0.028 && ctx.target_flash[i] < 0.4 {
                    ctx.target_flash[i] = 1.0;
                    ball.vu = ball.vu.abs().max(0.018);
                    Self::score_hit(ctx, 250, true);
                }
            }
        }

        // Twin angled triangular rubber slingshots kicking diagonally upward-inward
        if ball.v > 0.64 && ball.v < 0.815 {
            let k = (ball.v - 0.64) / 0.175;
            let sl_edge = lerp(0.11, 0.245, k);
            let sr_edge = lerp(PLAY_RIGHT - 0.105, PLAY_RIGHT - 0.24, k);
            if ball.u < sl_edge && ball.u > 0.06 {
                ball.u = sl_edge + 0.005;
                ball.vu = (0.022 + work * 0.014).max(ball.vu.abs() * 1.08);
                ball.vv = if tilt {
                    ball.vv * 0.6
                } else {
                    -(0.018 + work * 0.012)
                };
                if !tilt {
                    *ctx.sling_l_flash = 1.0;
                    Self::score_hit(ctx, 100, false);
                    Self::spawn_sparks(ctx.sparks, ctx.rng, ball.u, ball.v, 0xffe066, 2, aspect_x);
                }
            } else if ball.u > sr_edge && ball.u < PLAY_RIGHT - 0.05 {
                ball.u = sr_edge - 0.005;
                ball.vu = -((0.022 + work * 0.014).max(ball.vu.abs() * 1.08));
                ball.vv = if tilt {
                    ball.vv * 0.6
                } else {
                    -(0.018 + work * 0.012)
                };
                if !tilt {
                    *ctx.sling_r_flash = 1.0;
                    Self::score_hit(ctx, 100, false);
                    Self::spawn_sparks(ctx.sparks, ctx.rng, ball.u, ball.v, 0xffe066, 2, aspect_x);
                }
            }
        }

        // Inlane funnels guiding outer balls smoothly onto the twin bottom flippers
        if ball.v >= 0.79 && ball.v <= 0.90 {
            let k = (ball.v - 0.79) / 0.11;
            let l_in = lerp(0.055, 0.20, k);
            let r_in = lerp(PLAY_RIGHT - 0.04, PLAY_RIGHT - 0.19, k);
            if ball.u < l_in {
                ball.u = l_in;
                ball.vu = ball.vu.abs() * 0.65 + 0.008;
            } else if ball.u > r_in {
                ball.u = r_in;
                ball.vu = -(ball.vu.abs() * 0.65 + 0.008);
            }
        }

        // Staggered 4-bumper attack cluster (circle-circle kick + flash ring + mission advance!)
        let ball_r = 0.028;
        let mut bumper_pts = 0u32;
        let mut bumper_hits = 0u32;
        for bm in ctx.bumpers.iter_mut() {
            let du = (ball.u - bm.u) * aspect_x;
            let dv = ball.v - bm.v;
            let dist = (du * du + dv * dv).sqrt();
            let min_d = bm.r + ball_r;
            if dist < min_d {
                let (nx, ny) = if dist > 1e-4 {
                    (du / dist, dv / dist)
                } else {
                    (0.0, -1.0)
                };
                ball.u = bm.u + nx * (min_d + 0.004) / aspect_x.max(0.5);
                ball.v = bm.v + ny * (min_d + 0.004);
                let kick = if tilt {
                    0.011
                } else {
                    (0.029 + work * 0.021)
                        .max((ball.vu * ball.vu + ball.vv * ball.vv).sqrt() * 1.14)
                };
                let jitter = (ctx.rng.f() - 0.5) * 0.34;
                let (cj, sj) = (jitter.cos(), jitter.sin());
                ball.vu = (nx * cj - ny * sj) * kick / aspect_x.max(0.58);
                ball.vv = (nx * sj + ny * cj) * kick;
                if !tilt {
                    bm.flash = 1.0;
                    bumper_pts += 300 + u32::from(bm.kind) * 50;
                    bumper_hits += 1;
                    Self::spawn_sparks(
                        ctx.sparks,
                        ctx.rng,
                        bm.u + nx * bm.r * 0.85 / aspect_x.max(0.5),
                        bm.v + ny * bm.r * 0.85,
                        spark_col,
                        3,
                        aspect_x,
                    );
                }
            }
        }
        if bumper_hits > 0 {
            Self::score_hit(ctx, bumper_pts, true);
        }

        // Chunky twin bottom Space Cadet flippers (limp under Smoke TILT)
        if !tilt && ball.vv > 0.0 && ball.v >= 0.80 && ball.v <= 0.935 {
            if ball.u >= 0.14 && ball.u <= PLAY_MID + 0.005 {
                *ctx.flip_l_t = 7.0;
                ball.v = 0.79;
                ball.vv = -(0.039 + work * 0.021 + ctx.rng.f() * 0.010);
                // Aim left shots variably toward the 4-bumper cluster OR left hyperspace ramp!
                ball.vu = (PLAY_MID - ball.u) * 0.075 + (ctx.rng.f() - 0.44) * 0.036;
                Self::score_hit(ctx, 25, false);
            } else if ball.u > PLAY_MID + 0.005 && ball.u <= PLAY_RIGHT - 0.13 {
                *ctx.flip_r_t = 7.0;
                ball.v = 0.79;
                ball.vv = -(0.039 + work * 0.021 + ctx.rng.f() * 0.010);
                ball.vu = -(ball.u - PLAY_MID) * 0.075 + (ctx.rng.f() - 0.56) * 0.036;
                Self::score_hit(ctx, 25, false);
            }
        }

        // Drain auto-save & anti-stall
        if ball.v > 0.945 {
            if tilt {
                ball.v = 0.92;
                ball.vv = -ball.vv.abs() * 0.30;
                ball.vu *= 0.72;
            } else if allow_shooter_relaunch && work < 0.72 {
                ball.u = SHOOTER_U;
                ball.v = 0.805;
                ball.vu = 0.0;
                ball.vv = 0.0;
                ball.mode = BallMode::Launching(0.0);
                ball.reset_trail();
            } else {
                ball.u = 0.24 + ctx.rng.f() * 0.34;
                ball.v = 0.15;
                ball.vu = (ctx.rng.f() - 0.5) * 0.038;
                ball.vv = 0.018 + work * 0.015;
                ball.reset_trail();
            }
        } else if !tilt && cur_s < 0.008 {
            ball.vv -= 0.025;
            ball.vu += (PLAY_MID - ball.u) * 0.04 + (ctx.rng.f() - 0.5) * 0.018;
        }
    }

    fn draw_digit(p: &mut Painter, dx: f64, dy: f64, glyph_idx: usize, col: u32) {
        let rows = DIGITS_3X5[glyph_idx.min(DIGITS_3X5.len() - 1)];
        for (ry, &bits) in rows.iter().enumerate() {
            for rx in 0..3 {
                if (bits >> (2 - rx)) & 1 != 0 {
                    p.dot(dx + rx as f64, dy + ry as f64, col);
                }
            }
        }
    }

    fn draw_score_dmd(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        x0: usize,
        y0: usize,
        x1: usize,
        y1: usize,
        rest: bool,
    ) {
        if x1 <= x0 + 2 || y1 <= y0 + 1 {
            return;
        }
        // Dark recessed beveled LCD/DMD score trough
        for y in y0..y1 {
            for x in x0..x1 {
                p.set(x as f64, y as f64, pal.hud_screen, false);
            }
        }
        let bw = x1 - x0;
        let bh_dots = (y1 - y0) * 2;
        if bw < 11 || bh_dots < 6 {
            // Miniature glowing amber score pip bar when too tight for 3x5 digits
            let lit = if rest { 2 } else { (bw * 3 / 4).max(2) };
            let my = (y0 + y1) / 2;
            for i in 0..lit {
                if i % 2 == 0 {
                    p.set(
                        (x0 + 1 + i).min(x1 - 1) as f64,
                        my as f64,
                        if rest { pal.dmd_dim } else { pal.dmd_amber },
                        true,
                    );
                }
            }
            return;
        }
        let max_digits = ((bw + 1) / 4).clamp(3, 6);
        let used_w = max_digits * 4 - 1;
        let start_dx = x0 as f64 + (bw.saturating_sub(used_w) / 2) as f64;
        let start_dy = (y0 * 2) as f64 + (bh_dots.saturating_sub(5) / 2) as f64;
        let tilt = self.k_smoke > 0.55;
        let pulse = 0.65 + 0.35 * (d.t * 0.08 + self.seed).sin();
        let active_col = if tilt {
            if ((d.t as usize) / 6) % 2 == 0 {
                pal.dmd_dim
            } else {
                mix(pal.hud_screen, pal.dmd_dim, 0.35)
            }
        } else if rest {
            mix(pal.hud_screen, pal.dmd_dim, 0.55 + 0.35 * pulse)
        } else {
            pal.dmd_amber
        };
        let mut val = if rest { 0 } else { self.score };
        let mut digits = [0usize; 6];
        for slot in digits[..max_digits].iter_mut().rev() {
            *slot = if tilt { 10 } else { (val % 10) as usize };
            val /= 10;
        }
        let mut seen_nonzero = false;
        for (i, &dig) in digits.iter().take(max_digits).enumerate() {
            let is_last = i + 1 == max_digits;
            if dig != 0 && dig != 10 {
                seen_nonzero = true;
            }
            let col = if tilt || seen_nonzero || is_last {
                active_col
            } else {
                mix(pal.hud_screen, pal.dmd_dim, if rest { 0.36 } else { 0.45 })
            };
            Self::draw_digit(p, start_dx + i as f64 * 4.0, start_dy, dig, col);
        }
        if d.night > 0.3 && !rest && !tilt {
            soft_orb(
                p,
                (x0 + x1) as f64 * 0.5,
                (y0 + y1) as f64 * 0.5,
                (bw as f64 * 0.42).clamp(2.5, 9.0),
                pal.dmd_amber,
                d.night * 0.14,
                true,
            );
        }
    }

    fn draw_rank_ring(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        cx: f64,
        cy: f64,
        rx: f64,
        ry: f64,
        lit_count: usize,
        rest: bool,
        flash: f64,
        spin: f64,
    ) {
        let x0 = (cx - rx - 1.0).floor().max(0.0) as usize;
        let x1 = ((cx + rx + 1.5).ceil() as usize).min(p.w);
        let y0 = (cy - ry - 1.0).floor().max(0.0) as usize;
        let y1 = ((cy + ry + 1.5).ceil() as usize).min(p.h);
        let breath = 0.55 + 0.45 * (d.t * 0.06 + self.seed).sin();

        if rx < 1.9 || ry < 0.95 {
            // Compact center mission chevron dot
            let col = if rest {
                mix(pal.compass_off, pal.compass_a, 0.38 + 0.32 * breath)
            } else if flash > 0.2 {
                mix(pal.compass_b, pal.flash_hot, flash * 0.65)
            } else {
                pal.compass_a
            };
            p.set(cx, cy, col, true);
            return;
        }

        for y in y0..y1 {
            let dy = (y as f64 + 0.5 - cy) / ry.max(0.5);
            for x in x0..x1 {
                let dx = (x as f64 + 0.5 - cx) / rx.max(0.5);
                let dist = (dx * dx + dy * dy).sqrt();
                if (0.50..=1.06).contains(&dist) {
                    let ang = (dy.atan2(dx) + std::f64::consts::FRAC_PI_2 - spin).rem_euclid(TAU);
                    let seg_f = (ang / TAU) * 8.0;
                    let seg = (seg_f.floor() as usize) % 8;
                    let seam = (seg_f - seg_f.floor() - 0.5).abs();
                    if seam > 0.41 && rx >= 3.8 {
                        p.set(x as f64, y as f64, pal.deck_bot, false);
                        continue;
                    }
                    let is_lit = if rest {
                        seg == 0 || seg == 4
                    } else {
                        seg < lit_count
                    };
                    let base = if is_lit {
                        let c = if seg % 2 == 0 {
                            pal.compass_a
                        } else {
                            pal.compass_b
                        };
                        if rest {
                            mix(pal.compass_off, c, 0.38 + 0.30 * breath)
                        } else {
                            mix(c, pal.flash_hot, flash * 0.68)
                        }
                    } else {
                        pal.compass_off
                    };
                    p.set(x as f64, y as f64, base, is_lit && !rest);
                } else if dist < 0.36 {
                    let core = if rest {
                        mix(pal.compass_off, pal.compass_core, 0.35 + 0.25 * breath)
                    } else {
                        mix(pal.compass_core, pal.flash_hot, flash * 0.6)
                    };
                    p.set(x as f64, y as f64, core, true);
                }
            }
        }
    }

    fn draw_flipper(
        p: &mut Painter,
        x0: f64,
        y0: f64,
        x1: f64,
        y1: f64,
        r0: f64,
        r1: f64,
        rubber: u32,
        ivory: u32,
        hub: u32,
    ) {
        let pad = r0.max(r1) + 1.5;
        let min_x = (x0.min(x1) - pad).floor().max(0.0) as usize;
        let max_x = ((x0.max(x1) + pad).ceil() as usize).min(p.w);
        let min_y = (y0.min(y1) - pad * 0.65).floor().max(0.0) as usize;
        let max_y = ((y0.max(y1) + pad * 0.65).ceil() as usize).min(p.h);
        // Aspect scale y so quadrant pixels form visually smooth round tapered flipper bats
        let ay = 1.9;
        let vx = x1 - x0;
        let vy = (y1 - y0) * ay;
        let len2 = (vx * vx + vy * vy).max(1e-5);

        for y in min_y..max_y {
            let py = y as f64 + 0.5;
            for x in min_x..max_x {
                let px = x as f64 + 0.5;
                let wx = px - x0;
                let wy = (py - y0) * ay;
                let t = clamp01((wx * vx + wy * vy) / len2);
                let cx = x0 + vx * t;
                let cy = y0 + (y1 - y0) * t;
                let dx = px - cx;
                let dy = (py - cy) * ay;
                let dist = (dx * dx + dy * dy).sqrt();
                let rad = lerp(r0, r1, t);
                if dist <= rad {
                    let col = if rad >= 1.25 {
                        if t < 0.16 && dist < rad * 0.42 {
                            hub
                        } else if dist <= rad * 0.58 {
                            ivory
                        } else {
                            rubber
                        }
                    } else if dist <= rad * 0.62 {
                        ivory
                    } else {
                        rubber
                    };
                    p.set(x as f64, y as f64, col, true);
                }
            }
        }
        // Guarantee sharp ivory center pixel at pivot & bold red rubber on tiny grids
        if r0 < 1.15 {
            p.set(x0, y0, rubber, true);
            p.set(lerp(x0, x1, 0.5), lerp(y0, y1, 0.5), ivory, true);
            p.set(x1, y1, ivory, true);
        }
    }

    fn draw_slingshot(
        p: &mut Painter,
        geo: &TableGeo,
        pal: &Pal,
        left: bool,
        flash: f64,
        night: f64,
    ) {
        let (u_out, u_in) = if left {
            (0.105, 0.245)
        } else {
            (PLAY_RIGHT - 0.10, PLAY_RIGHT - 0.24)
        };
        let (ax, ay) = geo.project(u_out, 0.645);
        let (bx, by) = geo.project(u_out, 0.785);
        let (cx, cy) = geo.project(u_in, 0.79);
        let band = mix(pal.sling_band, pal.flash_hot, flash * 0.85);

        let min_x = ax.min(bx).min(cx).floor().max(0.0) as usize;
        let max_x = (ax.max(bx).max(cx).ceil() as usize + 1).min(p.w);
        let min_y = ay.min(by).min(cy).floor().max(0.0) as usize;
        let max_y = (ay.max(by).max(cy).ceil() as usize + 1).min(p.h);
        if max_x <= min_x + 1 || max_y <= min_y {
            p.set(lerp(ax, cx, 0.5), lerp(ay, cy, 0.5), band, true);
            return;
        }
        let area = (bx - ax) * (cy - ay) - (cx - ax) * (by - ay);
        if area.abs() > 0.25 {
            let body = mix(pal.sling_body, pal.sling_band, flash * 0.45);
            for y in min_y..max_y {
                let py = y as f64 + 0.5;
                for x in min_x..max_x {
                    let px = x as f64 + 0.5;
                    let w0 = ((bx - px) * (cy - py) - (cx - px) * (by - py)) / area;
                    let w1 = ((cx - px) * (ay - py) - (ax - px) * (cy - py)) / area;
                    let w2 = 1.0 - w0 - w1;
                    if w0 >= -0.05 && w1 >= -0.05 && w2 >= -0.05 {
                        p.set(x as f64, y as f64, body, false);
                    }
                }
            }
        }
        // Crisp yellow-amber kicking rubber along inner diagonal `(a -> c)`
        let steps = (cx - ax).abs().max((cy - ay).abs() * 1.5).ceil().max(2.0) as usize;
        for i in 0..=steps {
            let f = i as f64 / steps as f64;
            p.set(lerp(ax, cx, f), lerp(ay, cy, f), band, true);
        }
        if flash > 0.1 || night > 0.45 {
            soft_orb(
                p,
                lerp(ax, cx, 0.5),
                lerp(ay, cy, 0.5),
                1.8 + flash * 2.2,
                band,
                (flash * 0.55 + night * 0.12).min(0.75),
                true,
            );
        }
    }

    fn draw_steel_ball(
        p: &mut Painter,
        pal: &Pal,
        bx: f64,
        by: f64,
        halo_col: Option<u32>,
        big: bool,
        night: f64,
        wait_lamp: bool,
    ) {
        if let Some(hc) = halo_col {
            soft_orb(
                p,
                bx,
                by,
                if big { 2.8 } else { 1.9 },
                hc,
                lerp(0.28, 0.52, night),
                true,
            );
        } else if night > 0.25 {
            soft_orb(
                p,
                bx,
                by,
                if big { 2.4 } else { 1.6 },
                pal.trail,
                night * 0.24,
                true,
            );
        }
        let body = match halo_col {
            Some(hc) => mix(pal.ball_body, hc, 0.48),
            None => pal.ball_body,
        };
        let spec = match halo_col {
            Some(hc) => mix(pal.ball_spec, hc, 0.18),
            None => pal.ball_spec,
        };
        if big {
            // Gleaming 2x2 metallic steel sphere: bright specular top-left + silver body
            let x0 = (bx - 0.5).floor();
            let y0 = (by - 0.5).floor();
            p.set(x0, y0, spec, true);
            p.set(x0 + 1.0, y0, body, true);
            p.set(x0, y0 + 1.0, body, true);
            p.set(x0 + 1.0, y0 + 1.0, mix(body, pal.deck_bot, 0.34), true);
            if wait_lamp {
                p.lamp(x0, y0, spec);
            }
        } else {
            p.set(bx, by, spec, true);
            if wait_lamp {
                p.lamp(bx, by, spec);
            }
        }
    }

    fn draw_ball_trail(
        p: &mut Painter,
        geo: &TableGeo,
        pal: &Pal,
        ball: &Ball,
        t_col: u32,
        cur_bx: f64,
        cur_by: f64,
    ) {
        let cur_cell_x = (cur_bx.floor() as i32) >> 1;
        let cur_cell_y = (cur_by.floor() as i32) >> 1;
        for (ti, &(tu, tv)) in ball.trail.iter().enumerate() {
            let (tx, ty) = geo.project(tu, tv);
            // Skip dots landing in the ball's own cell so the quadrant steel sphere stays crisp!
            if ((tx.floor() as i32) >> 1) == cur_cell_x && ((ty.floor() as i32) >> 1) == cur_cell_y
            {
                continue;
            }
            let fade = clamp01(0.84 - ti as f64 * 0.21);
            p.dot(tx, ty * 2.0, mix(pal.deck_bot, t_col, fade));
        }
    }

    fn draw_hud(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        x0: usize,
        y0: usize,
        x1: usize,
        y1: usize,
        work: f64,
        rest: bool,
        lit_wedges: usize,
    ) {
        if x1 <= x0 + 4 || y1 <= y0 + 3 {
            return;
        }
        let hw = x1 - x0;
        let hh = y1 - y0;

        // Brushed grey-purple Win95 metallic bezel with crisp 3D bevel
        for y in y0..y1 {
            let fy = (y - y0) as f64 / hh.max(1) as f64;
            let row_base = mix(pal.hud_bezel, pal.hud_shadow, fy * 0.22);
            for x in x0..x1 {
                let is_top = y == y0;
                let is_left = x == x0;
                let is_bot = y + 1 == y1;
                let is_right = x + 1 == x1;
                let col = if is_top || is_left {
                    pal.hud_hi
                } else if is_bot || is_right {
                    pal.hud_shadow
                } else if (x + y * 3) % 7 == 0 {
                    mix(row_base, pal.hud_hi, 0.08)
                } else {
                    row_base
                };
                p.set(x as f64, y as f64, col, false);
            }
        }

        // Even-aligned inner column bounds so braille DMD cells stay pitch-black!
        let in_l = (x0 + 3) & !1;
        let in_r = x1.saturating_sub(2) & !1;
        if in_r <= in_l + 4 {
            return;
        }

        if hh >= 18 {
            // Full iconic Space Cadet side HUD panel (e.g. 40x12 -> 24x24 px!)
            // 1. Top "3D PINBALL" Space Cadet title crest plate
            let crest_t = y0 + 2;
            let crest_b = y0 + 5;
            for y in crest_t..crest_b.min(y1) {
                for x in in_l..in_r {
                    let fx = (x - in_l) as f64 / (in_r - in_l).max(1) as f64;
                    let c = if y == crest_t {
                        mix(
                            pal.deck_top,
                            pal.bumper_hero,
                            (1.0 - (fx - 0.5).abs() * 2.0).max(0.0) * 0.7,
                        )
                    } else if y == crest_t + 1 {
                        if fx > 0.14 && fx < 0.86 {
                            pal.compass_b
                        } else {
                            pal.deck_bot
                        }
                    } else {
                        mix(
                            pal.deck_bot,
                            pal.compass_a,
                            if fx > 0.24 && fx < 0.76 { 0.75 } else { 0.15 },
                        )
                    };
                    p.set(x as f64, y as f64, c, y == crest_t + 1);
                }
            }

            // 2. Recessed digital amber dot-matrix SCORE strip (aligned to 2-row terminal boundary!)
            let dmd_t = (y0 + 6) & !1;
            let dmd_b = (dmd_t + 4).min(y1.saturating_sub(2));
            self.draw_score_dmd(p, d, pal, in_l, dmd_t, in_r, dmd_b, rest);

            // 3. Recessed circular Mission Rank Chevron badge
            let badge_t = dmd_b + 1;
            let badge_b = y1.saturating_sub(4);
            if badge_b > badge_t + 3 {
                for y in badge_t..badge_b {
                    for x in in_l..in_r {
                        p.set(x as f64, y as f64, pal.hud_shadow, false);
                    }
                }
                let rcx = (in_l + in_r) as f64 * 0.5;
                let rcy = (badge_t + badge_b) as f64 * 0.5;
                let rrx = ((in_r - in_l) as f64 * 0.36).clamp(2.2, 7.0);
                let rry = ((badge_b - badge_t) as f64 * 0.42).clamp(1.2, 3.8);
                let rank_lit = if rest {
                    1
                } else {
                    (1.0 + work * 7.2).round().clamp(1.0, 8.0) as usize
                };
                self.draw_rank_ring(
                    p,
                    d,
                    pal,
                    rcx,
                    rcy,
                    rrx,
                    rry,
                    rank_lit.max(lit_wedges.min(8)),
                    rest,
                    self.compass_flash * 0.7,
                    if work > 0.82 && !rest {
                        self.chase_t * 0.08
                    } else {
                        0.0
                    },
                );
            }

            // 4. Bottom status & wormhole lock LED strip
            let led_y = y1.saturating_sub(3) as f64;
            let ready_on = self.k_smoke < 0.55;
            p.lamp(
                (in_l + 1) as f64,
                led_y,
                if ready_on {
                    pal.led_green
                } else {
                    pal.hud_shadow
                },
            );
            let multi_blink = !rest && work >= 0.72 && ((d.t as usize) / 4) % 2 == 0;
            let warn_col = if self.k_smoke > 0.55 || multi_blink {
                pal.led_red
            } else if rest {
                mix(pal.hud_shadow, pal.dmd_amber, 0.55)
            } else {
                pal.dmd_amber
            };
            p.set((in_l + 4).min(in_r - 1) as f64, led_y, warn_col, true);

            // Mirror companion subagent lock LEDs on right side of bottom strip
            for slot in 0..4 {
                let lx = in_r.saturating_sub(2 + (3 - slot) * 2).max(in_l + 6);
                if lx >= in_r {
                    continue;
                }
                let col = if let Some(m) = self.crew.in_slot(slot) {
                    if m.waiting && beckon(m, d.t) {
                        0xffe258
                    } else if failed(Some(m)) {
                        0x505359
                    } else {
                        companion_color(slot, m.seed)
                    }
                } else {
                    mix(pal.hud_shadow, pal.hud_bezel, 0.32)
                };
                p.set(lx as f64, led_y, col, true);
            }
        } else {
            // Compact HUD (e.g. ultra-wide 120x5 -> h = 10 px!)
            let dmd_t = (y0 + 2) & !1;
            let dmd_b = (dmd_t + 4).min(y1.saturating_sub(1));
            self.draw_score_dmd(p, d, pal, in_l, dmd_t, in_r, dmd_b, rest);

            let bar_y = y1.saturating_sub(2) as f64;
            p.lamp((in_l + 1) as f64, bar_y, pal.led_green);
            p.set((in_l + 3).min(in_r - 1) as f64, bar_y, pal.led_red, true);
            let n_pips = ((hw.saturating_sub(10)) / 3).clamp(3, 8);
            let rank_lit = if rest {
                1
            } else {
                (1.0 + work * (n_pips as f64 - 0.8))
                    .round()
                    .clamp(1.0, n_pips as f64) as usize
            };
            for i in 0..n_pips {
                let px = in_l + 6 + i * 3;
                if px < in_r {
                    let c = if i < rank_lit {
                        if i % 2 == 0 {
                            pal.compass_a
                        } else {
                            pal.compass_b
                        }
                    } else {
                        pal.hud_shadow
                    };
                    p.set(px as f64, bar_y, c, i < rank_lit);
                }
            }
        }
    }

    fn draw_top_marquee(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        mh: usize,
        work: f64,
        rest: bool,
    ) {
        if mh < 4 || p.w < 12 {
            return;
        }
        for y in 0..mh {
            for x in 0..p.w {
                let col = if y == 0 || x == 0 {
                    pal.hud_hi
                } else if y + 1 == mh || x + 1 == p.w {
                    pal.hud_shadow
                } else {
                    pal.hud_bezel
                };
                p.set(x as f64, y as f64, col, false);
            }
        }
        let in_l = 4usize.min(p.w.saturating_sub(2)) & !1;
        let in_r = p.w.saturating_sub(4) & !1;
        let dmd_b = (2 + 4).min(mh.saturating_sub(1));
        self.draw_score_dmd(p, d, pal, in_l, 2, in_r, dmd_b, rest);

        if mh >= 10 && in_r > in_l + 8 {
            let ry = (mh - 3) as f64;
            p.lamp((in_l + 1) as f64, ry, pal.led_green);
            let multi = !rest && work >= 0.72 && ((d.t as usize) / 4) % 2 == 0;
            p.set(
                (in_l + 3) as f64,
                ry,
                if multi || self.k_smoke > 0.55 {
                    pal.led_red
                } else {
                    pal.dmd_amber
                },
                true,
            );
            let lit = if rest {
                1
            } else {
                (1.0 + work * 7.2).round().clamp(1.0, 8.0) as usize
            };
            let span = (in_r - in_l).saturating_sub(8);
            for i in 0..8 {
                let px = in_l + 7 + (i * span) / 8;
                if px < in_r {
                    let c = if i < lit {
                        if i % 2 == 0 {
                            pal.compass_a
                        } else {
                            pal.compass_b
                        }
                    } else {
                        pal.compass_off
                    };
                    p.set(px as f64, ry, c, i < lit);
                }
            }
        }
    }

    fn render(&self, p: &mut Painter, d: &PixelDials) {
        if p.w == 0 || p.h == 0 {
            return;
        }
        let hf = p.h as f64;
        let work = work_factor(&self.ps.dials, d.level);
        let rest = self.ps.dials.at_rest();
        let pal = self.palette(d);
        let geo = TableGeo::compute(p.w, p.h, d.tall);
        let start_y = geo.top_marquee_h;
        let hud_x0 = geo.hud_rect.map_or(p.w, |r| r.0);

        // 1. Slanted 3D trapezoidal playfield, brushed cabinet side walls, and outer parlor frame
        for y in start_y..p.h {
            let fy = y as f64 / hf.max(1.0);
            let outer_row = mix(pal.outer_top, pal.outer_bot, fy);
            for x in 0..p.w {
                if x >= hud_x0 && geo.hud_rect.is_some() {
                    continue;
                }
                let xf = x as f64 + 0.5;
                let yf = y as f64 + 0.5;
                let mut col = outer_row;

                // Subtle brushed arcade wing pinstripes on ultra-wide frames (e.g. 120x5)
                if xf < geo.cab_l || xf >= geo.cab_r {
                    let dist_cab = if xf < geo.cab_l {
                        geo.cab_l - xf
                    } else {
                        xf - geo.cab_r
                    };
                    if ((dist_cab * 0.4 + y as f64 * 1.4) as usize) % 7 == 0 {
                        col = mix(col, pal.wing_stripe, 0.42);
                    }
                    if dist_cab < 2.2 {
                        col = mix(col, pal.chrome_mid, 0.55);
                    }
                    p.set(x as f64, y as f64, col, false);
                    continue;
                }

                if let Some((u, v, edge_px)) = geo.unproject(xf, yf) {
                    if v <= 0.018 && edge_px <= geo.wall_w && (0.05..=0.95).contains(&u) {
                        col = pal.chrome_hi;
                    } else if edge_px > 0.0 {
                        // Angled beveled gunmetal/cobalt cabinet side wall + gleaming chrome trim!
                        if edge_px <= 0.95 {
                            col = pal.chrome_hi;
                        } else if edge_px <= geo.wall_w * 0.62 {
                            col = pal.wall_mid;
                        } else if edge_px <= geo.wall_w + 0.65 {
                            col = pal.wall_dark;
                        } else if p.h >= 12 && (x + y * 2) % 9 == 0 {
                            col = mix(col, pal.wall_mid, 0.14);
                        }
                    } else if v > 0.945 && u < PLAY_RIGHT {
                        // Bottom drain apron housing flanking the center drain gap
                        let drain_d = (u - PLAY_MID).abs();
                        col = if drain_d < 0.085 {
                            pal.shooter_bg
                        } else if drain_d < 0.11 {
                            pal.chrome_mid
                        } else {
                            pal.apron
                        };
                    } else if u > PLAY_RIGHT && v >= 0.155 {
                        // Dedicated right-hand recessed shooter / plunger lane!
                        let rail_dist = (u - PLAY_RIGHT) * 2.0 * geo.half_w(v);
                        col = if rail_dist <= 0.95 {
                            pal.chrome_hi
                        } else {
                            pal.shooter_bg
                        };
                    } else {
                        // Iconic Space Cadet cosmic gradient deck + painted nebula swirl + chevrons
                        let base = if v < 0.48 {
                            mix(pal.deck_top, pal.deck_mid, v / 0.48)
                        } else {
                            mix(pal.deck_mid, pal.deck_bot, (v - 0.48) / 0.52)
                        };
                        col = base;

                        // Asymmetric swirling diagonal cosmic nebula band
                        let neb1 = (-(u - 0.34 - v * 0.24).powi(2) * 14.0
                            - (v - 0.38).powi(2) * 9.0)
                            .exp();
                        let neb2 = (-(u - 0.64 + v * 0.30).powi(2) * 16.0
                            - (v - 0.54).powi(2) * 11.0)
                            .exp();
                        if neb1 > 0.12 {
                            col = mix(col, pal.nebula_a, (neb1 * 0.58).min(0.62));
                        }
                        if neb2 > 0.14 {
                            col = mix(col, pal.nebula_b, (neb2 * 0.50).min(0.55));
                        }

                        // Subtle perspective painted chevron lane lines radiating toward drain
                        let du = (u - PLAY_MID).abs();
                        let ray_a = (du - (0.86 - v).max(0.0) * 0.28).abs();
                        let ray_b = (du - (0.86 - v).max(0.0) * 0.58).abs();
                        if v > 0.22 && v < 0.84 && (ray_a < 0.017 || ray_b < 0.015) {
                            col = mix(col, pal.lane_paint, if d.night > 0.5 { 0.32 } else { 0.46 });
                        }
                        // Center nose-stripe launch arrow pointing from drain toward mission ring
                        if v > 0.68 && v < 0.88 && du < 0.022 {
                            let chev = ((v * 24.0 - self.chase_t * 0.25).sin() * 0.5 + 0.5)
                                * if rest { 0.28 } else { 0.72 };
                            col = mix(col, pal.compass_a, chev * 0.45);
                        }
                        // Top shooter turnaround guide stripe
                        if v < 0.145 && u > 0.62 {
                            col = mix(col, pal.chrome_mid, 0.22);
                        }
                        // Crisp faint glass sheen in Day mode on wider tables
                        if !d.tall && p.w >= 40 && d.night < 0.6 {
                            let diag = ((xf * 0.38 + yf * 1.45) - geo.cx * 0.72).abs();
                            if diag < 1.9 {
                                col = mix(
                                    col,
                                    pal.chrome_hi,
                                    (1.0 - diag / 1.9) * (0.10 * (1.0 - d.night)),
                                );
                            }
                        }
                    }
                }
                p.set(x as f64, y as f64, col, false);
            }
        }

        // Miniature shoulder bezel LEDs in upper tapered corners when full HUD isn't shown
        if geo.hud_rect.is_none() && !d.tall && p.w >= 40 && p.h >= 12 {
            let breath = 0.55 + 0.45 * (d.t * 0.08 + self.seed).sin();
            p.lamp(2.0, 2.0, pal.led_green);
            p.set(
                4.0,
                2.0,
                if work > 0.7 {
                    pal.led_red
                } else {
                    pal.dmd_amber
                },
                true,
            );
            // Tiny amber score LED bar in upper-right slanted cabinet shoulder
            let rx0 = p.w.saturating_sub(6);
            for i in 0..4 {
                let on = !rest && (self.score as usize / 200 + i) % 3 != 0;
                let c = if on {
                    pal.dmd_amber
                } else {
                    mix(pal.outer_top, pal.dmd_dim, 0.45 + 0.35 * breath)
                };
                p.set((rx0 + i) as f64, 2.0, c, on);
            }
        }

        // 2. Crisp tiny playfield starfield dots (only in open upper-mid space deck on medium+ frames)
        if p.w >= 28 && p.h >= 12 {
            let n_stars = if d.tall { 26 } else { 12 };
            for i in 0..n_stars {
                let fi = i as f64;
                let su = 0.14 + hash1(fi * 37.3 + self.seed * 5.1) * 0.64;
                let sv = 0.16 + hash1(fi * 71.9 + self.seed * 11.7) * 0.56;
                // Keep stars off the 4-bumper cluster and mission compass ring
                if ((su - 0.56).abs() < 0.21 && (sv - 0.31).abs() < 0.15)
                    || ((su - MISSION_U).abs() < 0.14 && (sv - MISSION_V).abs() < 0.12)
                {
                    continue;
                }
                let (sx, sy) = geo.project(su, sv);
                let tw = 0.45 + 0.55 * (d.t * 0.05 + fi * 1.7).sin();
                let sc = mix(pal.deck_mid, pal.star, tw * lerp(0.55, 0.85, d.night));
                p.dot(sx, sy * 2.0, sc);
            }
        }

        // 3. Top 3 rollover lanes + divider fins (glow gold/green on ball pass!)
        let roll_show = p.w >= 26 && p.h >= 10;
        if roll_show {
            for (i, &lu) in [0.34, 0.45, 0.56].iter().enumerate() {
                let (rx, ry) = geo.project(lu, 0.105);
                let rf = self.rollover_flash[i];
                let chase = !rest && (self.chase_t as usize / 2 + i) % 3 == 0;
                let rc = if rf > 0.12 {
                    mix(pal.compass_b, pal.flash_hot, rf * 0.8)
                } else if chase {
                    pal.led_green
                } else {
                    mix(pal.deck_top, pal.compass_b, 0.45)
                };
                p.set(rx, ry, rc, true);
                if d.night > 0.3 && (rf > 0.15 || chase) {
                    add_px(p, rx, ry, rc, 0.4);
                }
                if i < 2 && p.h >= 16 {
                    let (fx, fy0) = geo.project(lu + 0.055, 0.085);
                    let (_, fy1) = geo.project(lu + 0.055, 0.135);
                    p.set(fx, fy0, pal.chrome_hi, true);
                    p.set(fx, fy1, pal.chrome_mid, true);
                }
            }
        }

        // 4. Center glowing Space Cadet mission / rank compass circle
        let lit_wedges = if rest {
            2
        } else {
            let base = (1.0 + work * 5.2).floor() as usize;
            let prog = (self.mission_hits as usize) % 8;
            base.max(prog + 1).clamp(1, 8)
        };
        let (mcx, mcy) = geo.project(MISSION_U, MISSION_V);
        let mrx = (geo.half_w(MISSION_V) * 0.24).clamp(0.8, 7.6);
        let mry = (mrx * 0.50).clamp(0.5, 4.0);
        let spin = if !rest && work >= 0.78 {
            self.chase_t * 0.09
        } else {
            0.0
        };
        if d.night > 0.12 || self.compass_flash > 0.08 || rest {
            let rest_breath = 0.5 + 0.5 * (d.t * 0.06 + self.seed).sin();
            soft_orb(
                p,
                mcx,
                mcy,
                (mrx * 1.45).max(1.8),
                if self.compass_flash > 0.35 {
                    pal.compass_b
                } else {
                    pal.compass_a
                },
                if rest {
                    lerp(0.08, 0.22, d.night) * (0.55 + 0.45 * rest_breath)
                } else {
                    (d.night * 0.26 + self.compass_flash * 0.42 + work * 0.14).min(0.75)
                },
                true,
            );
        }
        self.draw_rank_ring(
            p,
            d,
            &pal,
            mcx,
            mcy,
            mrx,
            mry,
            lit_wedges,
            rest,
            self.compass_flash,
            spin,
        );

        // 5. Asymmetric curved silver/cyan wireframe hyperspace launch ramp (left upper arc!)
        let ramp_col = mix(pal.ramp_wire, pal.flash_hot, self.ramp_flash * 0.85);
        for (seg, win) in RAMP_PTS.windows(2).enumerate() {
            let (u0, v0) = win[0];
            let (u1, v1) = win[1];
            let (x0, y0) = geo.project(u0, v0);
            let (x1, y1) = geo.project(u1, v1);
            let active_seg = !rest && (self.chase_t as usize + seg) % 5 == 0;
            let sc = if self.ramp_flash > 0.2 || active_seg {
                ramp_col
            } else {
                pal.ramp_wire
            };
            if p.h >= 12 {
                // Dual parallel wireframe rails for unmistakably metallic 3D ramp depth!
                let (ox0, oy0) = geo.project(u0 + 0.048, v0 + 0.012);
                let (ox1, oy1) = geo.project(u1 + 0.048, v1 + 0.012);
                dot_line(p, x0, y0 * 2.0, x1, y1 * 2.0, pal.chrome_hi);
                dot_line(p, ox0, oy0 * 2.0, ox1, oy1 * 2.0, sc);
                if d.tall {
                    // Cross-ties along the soaring vertical wireframe ramp
                    dot_line(p, x0, y0 * 2.0, ox0, oy0 * 2.0, pal.chrome_mid);
                }
            } else {
                // Compact crisp cyan/silver ramp pixel curve
                p.set(lerp(x0, x1, 0.5), lerp(y0, y1, 0.5), sc, true);
            }
        }
        if self.ramp_flash > 0.1 || (d.night > 0.35 && p.h >= 12) {
            let (rx, ry) = geo.project(0.11, 0.28);
            soft_orb(
                p,
                rx,
                ry,
                2.8 + self.ramp_flash * 2.5,
                pal.ramp_glow,
                (d.night * 0.14 + self.ramp_flash * 0.52).min(0.72),
                true,
            );
        }

        // Left mid hazard drop-targets (3 glowing tabs)
        if p.h >= 14 {
            for (i, &tv) in [0.47, 0.525, 0.58].iter().enumerate() {
                let (tx, ty) = geo.project(0.078, tv);
                let tf = self.target_flash[i];
                let tc = if tf > 0.1 {
                    mix(pal.bumper_gold, pal.flash_hot, tf * 0.85)
                } else if work > 0.78 && !rest && (i + self.chase_t as usize) % 2 == 0 {
                    pal.bumper_hero
                } else {
                    pal.bumper_orange
                };
                p.set(tx, ty, tc, true);
            }
        }

        // 6. Iconic staggered 4-bumper Space Cadet attack-bumper cluster!
        let rest_pulse = 0.62 + 0.38 * (d.t * 0.065 + self.seed).sin();
        for (i, bm) in self.bumpers.iter().enumerate() {
            let (bx, by) = geo.project(bm.u, bm.v);
            let ring_col = match bm.kind {
                0 => pal.bumper_gold,
                1 => pal.bumper_orange,
                2 => pal.bumper_cyan,
                _ => pal.bumper_hero,
            };
            let f = bm.flash;
            let hw = geo.half_w(bm.v);
            let br_x = (hw * bm.r * 1.48).clamp(0.55, 3.6);
            let br_y = (br_x * 0.52).clamp(0.45, 2.0);

            if d.night > 0.10 || f > 0.05 {
                soft_orb(
                    p,
                    bx,
                    by,
                    (br_x * 2.0).max(1.8) + f * 2.4,
                    if f > 0.35 { pal.flash_hot } else { ring_col },
                    (d.night * if rest { 0.18 * rest_pulse } else { 0.30 } + f * 0.62).min(0.86),
                    true,
                );
            }

            if br_x >= 1.2 {
                let x0 = (bx - br_x - 0.5).floor().max(0.0) as usize;
                let x1 = ((bx + br_x + 1.0).ceil() as usize).min(p.w);
                let y0 = (by - br_y - 0.5).floor().max(start_y as f64) as usize;
                let y1 = ((by + br_y + 1.0).ceil() as usize).min(p.h);
                let outer = mix(ring_col, pal.flash_hot, f * 0.78);
                let cap = mix(pal.chrome_hi, pal.flash_hot, 0.35 + f * 0.65);
                for y in y0..y1 {
                    let dy = (y as f64 + 0.5 - by) / br_y;
                    for x in x0..x1 {
                        let dx = (x as f64 + 0.5 - bx) / br_x;
                        let r2 = dx * dx + dy * dy;
                        if r2 <= 1.08 {
                            let c = if r2 <= 0.32 { cap } else { outer };
                            p.set(x as f64, y as f64, c, true);
                        }
                    }
                }
            } else {
                p.set(bx, by, mix(ring_col, pal.flash_hot, f * 0.82), true);
            }

            // Two calm soft amber jewel lamps at rest (`p.lamp` survives sepia waiting!)
            if i == 0 || i == 3 {
                let jc = if f > 0.2 {
                    pal.flash_hot
                } else if rest {
                    mix(ring_col, pal.jewel_warm, 0.55 * rest_pulse + 0.25)
                } else {
                    mix(pal.jewel_warm, pal.flash_hot, 0.3 + work * 0.4)
                };
                p.lamp(bx, by, jc);
            } else if f > 0.25 {
                p.set(bx, by, pal.flash_hot, true);
            }

            // Crisp expanding electric braille ripple ring on bumper hit
            if f > 0.10 && p.h >= 10 {
                let spread = if d.tall { 5.0 } else { 3.4 };
                let rr = br_x + (1.0 - f) * spread;
                dot_ring(p, bx, by * 2.0, rr, mix(ring_col, pal.flash_hot, f));
            }
        }

        // 7. Coiled metallic spring & red-tipped plunger in the right shooter lane!
        let pull_v = if rest { 0.0 } else { self.plunger_pull * 0.085 };
        let tip_v = 0.855 + pull_v;
        let (ptx, pty) = geo.project(SHOOTER_U, tip_v);
        let (pbx, pby) = geo.project(SHOOTER_U, 0.985);
        let spring_steps = (pby - pty).ceil().max(1.0) as usize;
        for s_i in 1..=spring_steps {
            let f = s_i as f64 / spring_steps as f64;
            let c = if s_i % 2 == 0 {
                pal.chrome_hi
            } else {
                pal.chrome_mid
            };
            p.set(lerp(ptx, pbx, f), lerp(pty, pby, f), c, true);
        }
        p.set(ptx, pty, pal.plunger_tip, true);
        if geo.half_w(tip_v) * 0.14 >= 2.2 {
            p.set(ptx + 1.0, pty, pal.plunger_tip, true);
        }

        // 8. Twin crisp triangular rubber slingshots + chrome inlane return rails
        Self::draw_slingshot(p, &geo, &pal, true, self.sling_l_flash, d.night);
        Self::draw_slingshot(p, &geo, &pal, false, self.sling_r_flash, d.night);
        if p.h >= 16 {
            let (il0x, il0y) = geo.project(0.055, 0.785);
            let (il1x, il1y) = geo.project(0.185, 0.848);
            let (ir0x, ir0y) = geo.project(PLAY_RIGHT - 0.048, 0.785);
            let (ir1x, ir1y) = geo.project(PLAY_RIGHT - 0.18, 0.848);
            let steps = (il1x - il0x).abs().ceil().max(2.0) as usize;
            for s_i in 0..=steps {
                let f = s_i as f64 / steps as f64;
                p.set(
                    lerp(il0x, il1x, f),
                    lerp(il0y, il1y, f),
                    pal.chrome_mid,
                    false,
                );
                p.set(
                    lerp(ir0x, ir1x, f),
                    lerp(ir0y, ir1y, f),
                    pal.chrome_mid,
                    false,
                );
            }
        }

        // 9. Iconic chunky tapered Space Cadet flippers (ivory-white bats + red/accent rubber!)
        let droop = self.k_smoke * 0.032;
        let active_k = 1.0 - self.k_smoke * 0.85;
        let (fl0x, fl0y) = geo.project(0.185, 0.848);
        let fl_v1 = lerp(0.922 + droop, 0.775, self.flip_l * active_k).clamp(0.72, 0.96);
        let (fl1x, fl1y) = geo.project(0.372, fl_v1);
        let (fr0x, fr0y) = geo.project(PLAY_RIGHT - 0.18, 0.848);
        let fr_v1 = lerp(0.922 + droop, 0.775, self.flip_r * active_k).clamp(0.72, 0.96);
        let (fr1x, fr1y) = geo.project(PLAY_RIGHT - 0.367, fr_v1);

        let r_hub = (geo.half_w(0.86) * 0.068).clamp(0.75, 2.05);
        let r_tip = (r_hub * 0.56).clamp(0.55, 1.25);
        let fl_ivory = if self.flip_l > 0.35 {
            mix(pal.flip_ivory, 0xffffff, 0.5)
        } else {
            pal.flip_ivory
        };
        let fr_ivory = if self.flip_r > 0.35 {
            mix(pal.flip_ivory, 0xffffff, 0.5)
        } else {
            pal.flip_ivory
        };
        Self::draw_flipper(
            p,
            fl0x,
            fl0y,
            fl1x,
            fl1y,
            r_hub,
            r_tip,
            pal.flip_rubber,
            fl_ivory,
            pal.flip_hub,
        );
        Self::draw_flipper(
            p,
            fr0x,
            fr0y,
            fr1x,
            fr1y,
            r_hub,
            r_tip,
            pal.flip_rubber,
            fr_ivory,
            pal.flip_hub,
        );

        let big_ball = p.h >= 20 && geo.bot_hw >= 18.0;

        // 10. Companions (Crew): wormhole fuel-bay LEDs + plasma-haloed steel multiballs
        for m in &self.crew.mates {
            let slot = m.slot.min(3);
            let mc = companion_color(slot, m.seed);
            let (wu, wv) = Self::wormhole_led(slot);
            let (wx, wy) = geo.project(wu, wv);

            if resting(Some(m)) || rest || m.leaving {
                if m.waiting && beckon(m, d.t) {
                    p.lamp(wx, wy, 0xffe258);
                    if p.h >= 12 {
                        dot_ring(p, wx, wy * 2.0, 2.0, 0xffe258);
                    }
                } else if failed(Some(m)) {
                    p.set(wx, wy, 0x5c6066, true);
                } else {
                    p.lamp(wx, wy, mix(mc, pal.ball_spec, 0.22));
                }
            } else {
                // Dim wormhole indicator while companion multiball is in play
                p.set(wx, wy, mix(pal.deck_mid, mc, 0.45), false);
                let mb = &self.mate_balls[slot];
                let (bx, by) = geo.project(mb.u, mb.v);
                Self::draw_ball_trail(p, &geo, &pal, mb, mc, bx, by);
                Self::draw_steel_ball(p, &pal, bx, by, Some(mc), big_ball, d.night, false);
            }
        }

        // 11. Gleaming metallic steel pinball(s) + short comet trail in active play
        for (bi, ball) in self.balls.iter().enumerate() {
            if bi > 0 && !ball.active {
                continue;
            }
            let (bx, by) = geo.project(ball.u, ball.v);
            let t_col = ball
                .color
                .unwrap_or(if bi == 0 { pal.trail } else { pal.compass_b });
            if ball.active && !rest && ball.mode != BallMode::Parked {
                Self::draw_ball_trail(p, &geo, &pal, ball, t_col, bx, by);
            }
            Self::draw_steel_ball(
                p,
                &pal,
                bx,
                by,
                if bi > 0 { Some(pal.compass_b) } else { None },
                big_ball,
                d.night,
                bi == 0 && d.wait > 0.1,
            );
        }

        // 12. Bumper hit star sparks (braille dots)
        for sp in &self.sparks {
            let (sx, sy) = geo.project(sp.u, sp.v);
            if sx < hud_x0 as f64 {
                p.dot(
                    sx,
                    sy * 2.0,
                    mix(pal.deck_mid, sp.col, clamp01(sp.life * 1.35)),
                );
            }
        }

        // 13. Right-side Space Cadet HUD panel (wide frames) or top marquee (tall spine)
        if let Some((hx0, hy0, hx1, hy1)) = geo.hud_rect {
            self.draw_hud(p, d, &pal, hx0, hy0, hx1, hy1, work, rest, lit_wedges);
        } else if geo.top_marquee_h > 0 {
            self.draw_top_marquee(p, d, &pal, geo.top_marquee_h, work, rest);
        }

        // 14. TILT dimmed grey rising smoke wisps under Smoke tint
        if self.k_smoke > 0.05 {
            for y in 0..p.h {
                for x in 0..p.w {
                    let wisp = noise1(
                        x as f64 * 0.14 + y as f64 * 0.36 - self.smoke_t * 1.4,
                        self.seed + 37.0,
                    );
                    let alpha = clamp(self.k_smoke * (0.20 + 0.28 * wisp), 0.0, 0.72);
                    blend_px(p, x as f64, y as f64, pal.smoke, alpha, false);
                }
            }
        }
    }
}

impl Scene for Pinball {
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
        let tilt = self.k_smoke > 0.58;
        self.smoke_t += 0.032;
        if !rest && !tilt {
            self.chase_t += 0.11 + work * 0.38;
        }

        // Decay table flashes smoothly
        for bm in &mut self.bumpers {
            bm.flash = (bm.flash - 0.115).max(0.0);
        }
        for rf in &mut self.rollover_flash {
            *rf = (*rf - 0.09).max(0.0);
        }
        for tf in &mut self.target_flash {
            *tf = (*tf - 0.09).max(0.0);
        }
        self.sling_l_flash = (self.sling_l_flash - 0.14).max(0.0);
        self.sling_r_flash = (self.sling_r_flash - 0.14).max(0.0);
        self.ramp_flash = (self.ramp_flash - 0.075).max(0.0);
        self.compass_flash = (self.compass_flash - 0.07).max(0.0);

        let aspect_x = if d.tall { 0.88 } else { 1.28 };
        let spark_col = if self.k_blue > 0.4 {
            0x9ceeff
        } else {
            0xfff2a6
        };

        if rest {
            // Park steel ball calmly on top of the coiled red-tipped plunger in the right shooter lane
            self.balls[0].u = approach(self.balls[0].u, SHOOTER_U, 0.14);
            self.balls[0].v = approach(self.balls[0].v, 0.805, 0.14);
            self.balls[0].vu = 0.0;
            self.balls[0].vv = 0.0;
            self.balls[0].mode = BallMode::Parked;
            self.balls[0].active = false;
            self.balls[0].reset_trail();
            self.balls[1].active = false;
            self.balls[2].active = false;
            for mb in &mut self.mate_balls {
                mb.active = false;
            }
            self.plunger_pull = approach(self.plunger_pull, 0.0, 0.2);
            self.flip_l_t = 0.0;
            self.flip_r_t = 0.0;
            self.was_rest = true;
        } else {
            if self.was_rest || !self.balls[0].active {
                self.start_launch(0, work, true);
                if self.score == 0 {
                    self.score = 1250;
                }
                self.was_rest = false;
            }
            // MULTIBALL at levels 8-10 (2-3 steel balls simultaneously!)
            let want_balls = if work >= 0.86 {
                3
            } else if work >= 0.70 {
                2
            } else {
                1
            };
            for i in 1..3 {
                if i < want_balls && !self.balls[i].active {
                    self.start_launch(i, work, false);
                } else if i >= want_balls {
                    self.balls[i].active = false;
                }
            }

            let mut pull_goal = 0.0f64;
            for ball in &mut self.balls {
                if ball.active && matches!(ball.mode, BallMode::Launching(_)) {
                    let p_val = Self::step_launching_ball(ball, work, &mut self.rng);
                    pull_goal = pull_goal.max(p_val);
                }
            }
            self.plunger_pull = approach(self.plunger_pull, pull_goal, 0.45);

            let mut ctx = StepCtx {
                bumpers: &mut self.bumpers,
                rollover_flash: &mut self.rollover_flash,
                target_flash: &mut self.target_flash,
                sling_l_flash: &mut self.sling_l_flash,
                sling_r_flash: &mut self.sling_r_flash,
                ramp_flash: &mut self.ramp_flash,
                compass_flash: &mut self.compass_flash,
                mission_hits: &mut self.mission_hits,
                score: &mut self.score,
                sparks: &mut self.sparks,
                rng: &mut self.rng,
                flip_l_t: &mut self.flip_l_t,
                flip_r_t: &mut self.flip_r_t,
                tilt,
                aspect_x,
            };

            for (bi, ball) in self.balls.iter_mut().enumerate() {
                if ball.active && ball.mode == BallMode::Play {
                    Self::step_ball_physics(ball, &mut ctx, work, spark_col, bi == 0);
                }
            }

            // Active companion multiball spheres
            for m in &self.crew.mates {
                let slot = m.slot.min(3);
                let busy = !resting(Some(m)) && !m.leaving;
                if busy {
                    let mc = companion_color(slot, m.seed);
                    if !self.mate_balls[slot].active {
                        let (wu, wv) = Self::wormhole_led(slot);
                        let mb = &mut self.mate_balls[slot];
                        mb.u = wu + 0.05;
                        mb.v = wv;
                        mb.vu = 0.022 + ctx.rng.f() * 0.012;
                        mb.vv = -0.014 - ctx.rng.f() * 0.014;
                        mb.mode = BallMode::Play;
                        mb.active = true;
                        mb.color = Some(mc);
                        mb.reset_trail();
                    }
                    Self::step_ball_physics(
                        &mut self.mate_balls[slot],
                        &mut ctx,
                        work * 0.92,
                        mc,
                        false,
                    );
                } else {
                    self.mate_balls[slot].active = false;
                }
            }

            // Subtle jackpot sparkle accents at peak multiball (levels 9-10)
            if work > 0.85 && !tilt && self.sparks.len() < 34 && self.rng.f() < 0.28 {
                let bu = 0.42 + (self.rng.f() - 0.5) * 0.48;
                let bv = 0.22 + self.rng.f() * 0.24;
                Self::spawn_sparks(
                    &mut self.sparks,
                    &mut self.rng,
                    bu,
                    bv,
                    spark_col,
                    1,
                    aspect_x,
                );
            }
        }

        // Snappy flipper kick-up & smooth spring return
        if self.flip_l_t > 0.0 && !tilt {
            self.flip_l_t -= 1.0;
            self.flip_l = approach(self.flip_l, 1.0, 0.62);
        } else {
            self.flip_l = approach(self.flip_l, 0.0, 0.26);
        }
        if self.flip_r_t > 0.0 && !tilt {
            self.flip_r_t -= 1.0;
            self.flip_r = approach(self.flip_r, 1.0, 0.62);
        } else {
            self.flip_r = approach(self.flip_r, 0.0, 0.26);
        }

        // Advance sparks
        for sp in &mut self.sparks {
            sp.u += sp.vu;
            sp.v += sp.vv;
            sp.vv += 0.00075;
            sp.life -= 0.095;
        }
        self.sparks.retain(|sp| sp.life > 0.0);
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
