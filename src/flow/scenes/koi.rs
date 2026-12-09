//! Koi: clear, tranquil Japanese garden koi pond where large, sculptural,
//! multi-segment Nishikigoi glide smoothly along trailing IK spine curves with
//! bold dorsal saddle markings, sweeping translucent pectoral fins, and flowing
//! forked caudal tails. Framed strictly at the outer corners by tidy notched
//! lily pads, a blooming lotus, and moonlit floating paper toro lanterns.

use std::f64::consts::{PI, TAU};

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, resting, Crew};
use crate::flow::night::{moon_cover, MOON, STAR, STAR_DIM};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene, CLEAR};
use crate::flow::pixels::{approach, clamp01, hash1, mix, noise1};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, apply_tints, blend_px, companion_color, custom_def, ease_tint, hero_tint, lerp,
    shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("koi", 162.0, |seed| Box::new(Koi::new(seed)));

const SPINE_PTS: usize = 9;

#[derive(Clone, Copy)]
enum KoiPattern {
    KohakuSanke,
    YamabukiGold,
    Calico { accent: u32, sumi: bool },
}

#[derive(Clone, Debug)]
struct FishState {
    spine: [(f64, f64); SPINE_PTS], // visually square coords: x in 0..w, y in 0..h*2
    heading: f64,
    phase: f64,
    path_u: f64,
    initialized: bool,
}

impl FishState {
    fn new(seed_phase: f64, path_u: f64) -> Self {
        Self {
            spine: [(0.0, 0.0); SPINE_PTS],
            heading: 0.0,
            phase: seed_phase,
            path_u,
            initialized: false,
        }
    }

    /// Place the full 9-point spine along a serene curved S-arc behind `(hx, hy)`.
    fn pose_rest(&mut self, hx: f64, hy: f64, heading: f64, length: f64, bend: f64) {
        self.heading = heading;
        let fx = heading.cos();
        let fy = heading.sin();
        let nx = -fy;
        let ny = fx;
        let seg = length / (SPINE_PTS - 1) as f64;
        for (i, pt) in self.spine.iter_mut().enumerate() {
            let t = i as f64 / (SPINE_PTS - 1) as f64;
            let dist = i as f64 * seg;
            let s_curve = (t * PI * 1.45).sin() * bend * length * 0.14 * t.powf(0.75);
            *pt = (hx - fx * dist + nx * s_curve, hy - fy * dist + ny * s_curve);
        }
        self.initialized = true;
    }

    /// Gently ease an active fish's spine toward its tranquil resting S-pose.
    fn relax_toward_rest(
        &mut self,
        hx: f64,
        hy: f64,
        heading: f64,
        length: f64,
        bend: f64,
        k: f64,
    ) {
        if !self.initialized {
            self.pose_rest(hx, hy, heading, length, bend);
            return;
        }
        self.heading = step_angle(self.heading, heading, k);
        let fx = heading.cos();
        let fy = heading.sin();
        let nx = -fy;
        let ny = fx;
        let seg = length / (SPINE_PTS - 1) as f64;
        for (i, pt) in self.spine.iter_mut().enumerate() {
            let t = i as f64 / (SPINE_PTS - 1) as f64;
            let dist = i as f64 * seg;
            let s_curve = (t * PI * 1.45).sin() * bend * length * 0.14 * t.powf(0.75);
            let gx = hx - fx * dist + nx * s_curve;
            let gy = hy - fy * dist + ny * s_curve;
            pt.0 = lerp(pt.0, gx, k);
            pt.1 = lerp(pt.1, gy, k);
        }
    }

    /// Smoothly steer toward `(tx, ty)` and pull the trailing IK spine behind the head.
    fn steer_to(&mut self, tx: f64, ty: f64, speed: f64, turn_rate: f64, length: f64) {
        let (hx, hy) = self.spine[0];
        let dx = tx - hx;
        let dy = ty - hy;
        if dx * dx + dy * dy > 0.04 {
            let want = dy.atan2(dx);
            self.heading = step_angle(self.heading, want, turn_rate);
        }
        let nx = hx + self.heading.cos() * speed;
        let ny = hy + self.heading.sin() * speed;
        self.spine[0] = (nx, ny);

        let seg = (length / (SPINE_PTS - 1) as f64).max(0.25);
        for i in 1..SPINE_PTS {
            let prev = self.spine[i - 1];
            let cur = self.spine[i];
            let vx = cur.0 - prev.0;
            let vy = cur.1 - prev.1;
            let d = (vx * vx + vy * vy).sqrt();
            if d > 1e-6 {
                self.spine[i] = (prev.0 + (vx / d) * seg, prev.1 + (vy / d) * seg);
            } else {
                self.spine[i] = (
                    prev.0 - self.heading.cos() * seg,
                    prev.1 - self.heading.sin() * seg,
                );
            }
        }
    }

    /// Purely compute the undulating render spine without mutating state.
    fn render_spine(&self, length: f64, sway_amp: f64) -> [(f64, f64); SPINE_PTS] {
        let mut out = self.spine;
        for i in 1..SPINE_PTS {
            let t = i as f64 / (SPINE_PTS - 1) as f64;
            let prev = self.spine[i - 1];
            let next = if i + 1 < SPINE_PTS {
                self.spine[i + 1]
            } else {
                self.spine[i]
            };
            let tx = next.0 - prev.0;
            let ty = next.1 - prev.1;
            let len = (tx * tx + ty * ty).sqrt().max(1e-6);
            let nx = -ty / len;
            let ny = tx / len;
            let wave = (self.phase - t * 4.2).sin() * sway_amp * length * t.powf(1.55);
            out[i] = (self.spine[i].0 + nx * wave, self.spine[i].1 + ny * wave);
        }
        out
    }
}

#[inline]
fn step_angle(cur: f64, target: f64, max_step: f64) -> f64 {
    let mut diff = (target - cur).rem_euclid(TAU);
    if diff > PI {
        diff -= TAU;
    }
    cur + diff.clamp(-max_step, max_step)
}

#[derive(Clone, Debug)]
struct Ripple {
    x: f64, // normalized 0..1
    y: f64, // normalized 0..1
    r: f64, // braille dot radius (visually round)
    max_r: f64,
    speed: f64,
    strength: f64,
}

#[derive(Clone, Copy)]
struct PadSpec {
    nx: f64,
    ny: f64,
    rx_frac: f64,
    notch_ang: f64,
    has_lotus: bool,
}

#[derive(Debug)]
struct Koi {
    ps: PixelScene,
    seed: f64,
    rng: Rng,
    crew: Crew,
    hero: FishState,
    partner: FishState,
    mates: [FishState; 4],
    water_t: f64,
    bloom: f64,
    k_smoke: f64,
    k_blue: f64,
    ripples: Vec<Ripple>,
    wake_cd: f64,
    idle_ripple_cd: f64,
    w_px: usize,
    h_px: usize,
}

struct Pal {
    water_center: u32,
    water_mid: u32,
    water_edge: u32,
    caustic: u32,
    shadow: u32,
    stone: u32,
    stone_hi: u32,
    moss: u32,
    pad: u32,
    pad_hi: u32,
    pad_vein: u32,
    bamboo: u32,
    ivory: u32,
    ivory_hi: u32,
    ivory_shade: u32,
    hero_patch: u32,
    hero_patch_hi: u32,
    sumi: u32,
    eye: u32,
    gold_body: u32,
    gold_hi: u32,
    gold_shade: u32,
    gold_fin: u32,
    fin_pearl: u32,
    lotus_out: u32,
    lotus_in: u32,
    stamen: u32,
    ripple: u32,
    ripple_hi: u32,
    lantern: u32,
    frost: u32,
}

impl Koi {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 79.0 + 13.0),
            crew: Crew::new(4, 32.0, 42.0),
            hero: FishState::new(seed * 1.9, seed * 0.8),
            partner: FishState::new(seed * 3.1 + 1.7, seed * 0.8 + 2.4),
            mates: [
                FishState::new(seed + 0.5, 0.4),
                FishState::new(seed + 2.1, 2.0),
                FishState::new(seed + 3.7, 3.6),
                FishState::new(seed + 5.2, 5.1),
            ],
            water_t: seed * 0.9,
            bloom: 0.0,
            k_smoke: 0.0,
            k_blue: 0.0,
            ripples: Vec::new(),
            wake_cd: 16.0,
            idle_ripple_cd: 26.0,
            w_px: 0,
            h_px: 0,
        }
    }

    #[inline]
    fn hero_length(w: f64, tall: bool) -> f64 {
        if w < 18.0 {
            return (w * 0.56).clamp(4.8, 8.5);
        }
        if tall {
            (w * 0.40).clamp(10.0, 22.0)
        } else {
            (w * 0.28).clamp(8.5, 22.0)
        }
    }

    #[inline]
    fn half_width(length: f64) -> f64 {
        // Sculptural plump Nishikigoi beam (~0.256 * length full diameter)
        (length * 0.128).clamp(1.05, 2.85)
    }

    fn reset_fish(&mut self, w_px: usize, h_px: usize, tall: bool) {
        self.w_px = w_px;
        self.h_px = h_px;
        self.ripples.clear();
        if w_px == 0 || h_px == 0 {
            return;
        }
        let sw = w_px as f64;
        let sh = (h_px * 2) as f64;
        let hl = Self::hero_length(sw, tall);
        let (hx, hy, hang) = Self::hero_rest_pose(sw, sh, tall);
        self.hero.pose_rest(hx, hy, hang, hl, 0.95);
        let (px, py, pang) = Self::partner_rest_pose(sw, sh, tall);
        self.partner.pose_rest(px, py, pang, hl * 0.78, -0.90);
        for m in &mut self.mates {
            m.initialized = false;
        }
    }

    fn hero_rest_pose(sw: f64, sh: f64, tall: bool) -> (f64, f64, f64) {
        if tall {
            (sw * 0.46, sh * 0.35, -PI * 0.44)
        } else if sw < 20.0 {
            (sw * 0.74, sh * 0.52, -0.06)
        } else {
            (sw * 0.61, sh * 0.40, -0.10)
        }
    }

    fn partner_rest_pose(sw: f64, sh: f64, tall: bool) -> (f64, f64, f64) {
        if tall {
            (sw * 0.56, sh * 0.67, PI * 0.56)
        } else {
            (sw * 0.39, sh * 0.69, PI - 0.10)
        }
    }

    fn hero_target(u: f64, sw: f64, sh: f64, tall: bool) -> (f64, f64) {
        if tall {
            let ax = (sw * 0.25).max(1.5);
            let ay = (sh * 0.30).max(3.0);
            (
                sw * 0.50 + (u * 2.0 + 0.25).sin() * ax,
                sh * 0.49 + u.sin() * ay,
            )
        } else {
            let ax = (sw * 0.30).max(1.5);
            let ay = (sh * 0.24).max(1.0);
            (
                sw * 0.50 + u.sin() * ax,
                sh * 0.50 + (u * 2.0 + 0.35).sin() * ay,
            )
        }
    }

    fn partner_target(u: f64, sw: f64, sh: f64, tall: bool) -> (f64, f64) {
        if tall {
            let ax = (sw * 0.23).max(1.4);
            let ay = (sh * 0.28).max(3.0);
            (
                sw * 0.50 - (u * 1.7 + 1.1).sin() * ax,
                sh * 0.52 + (u * 0.85 + 2.3).cos() * ay,
            )
        } else {
            let ax = (sw * 0.27).max(1.2);
            let ay = (sh * 0.23).max(0.9);
            (
                sw * 0.50 - (u * 0.86 + 1.35).cos() * ax,
                sh * 0.52 + (u * 1.72 + 0.85).sin() * ay,
            )
        }
    }

    fn mate_target(slot: usize, seed: f64, u: f64, sw: f64, sh: f64, tall: bool) -> (f64, f64) {
        let dir = if slot % 2 == 0 { 1.0 } else { -1.0 };
        let a = u * dir + seed * TAU;
        if tall {
            let cx = sw * (0.44 + (slot % 2) as f64 * 0.12);
            let cy = sh * (0.28 + slot as f64 * 0.14);
            (
                cx + a.cos() * (sw * 0.22).max(1.2),
                cy + (a * 0.75).sin() * (sh * 0.18).max(2.0),
            )
        } else {
            let cx = sw * (0.36 + slot as f64 * 0.09);
            let cy = sh * (0.38 + ((slot * 2) % 3) as f64 * 0.12);
            (
                cx + a.cos() * (sw * (0.18 + (slot % 2) as f64 * 0.08)).max(1.2),
                cy + a.sin() * (sh * 0.22).max(0.9),
            )
        }
    }

    fn pads(w: f64, tall: bool) -> Vec<PadSpec> {
        // Strictly corner-tucked so 85%+ of the pond stays wide open for the koi
        if tall {
            vec![
                PadSpec {
                    nx: 0.16,
                    ny: 0.11,
                    rx_frac: 0.135,
                    notch_ang: 0.65,
                    has_lotus: true,
                },
                PadSpec {
                    nx: 0.85,
                    ny: 0.51,
                    rx_frac: 0.115,
                    notch_ang: 2.75,
                    has_lotus: false,
                },
                PadSpec {
                    nx: 0.15,
                    ny: 0.89,
                    rx_frac: 0.12,
                    notch_ang: -0.55,
                    has_lotus: false,
                },
            ]
        } else if w < 44.0 {
            vec![
                PadSpec {
                    nx: 0.10,
                    ny: 0.22,
                    rx_frac: 0.13,
                    notch_ang: 0.55,
                    has_lotus: true,
                },
                PadSpec {
                    nx: 0.90,
                    ny: 0.80,
                    rx_frac: 0.11,
                    notch_ang: -2.55,
                    has_lotus: false,
                },
            ]
        } else {
            vec![
                PadSpec {
                    nx: 0.10,
                    ny: 0.21,
                    rx_frac: 0.125,
                    notch_ang: 0.55,
                    has_lotus: true,
                },
                PadSpec {
                    nx: 0.90,
                    ny: 0.20,
                    rx_frac: 0.10,
                    notch_ang: 2.55,
                    has_lotus: false,
                },
                PadSpec {
                    nx: 0.89,
                    ny: 0.81,
                    rx_frac: 0.11,
                    notch_ang: -2.45,
                    has_lotus: false,
                },
            ]
        }
    }

    fn palette(&self, d: &PixelDials) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let water_hue = hue.map(|h| shift_hue(h, -20.0));
        let pad_hue = hue.map(|h| shift_hue(h, 24.0));
        let lotus_hue = hue.map(|h| shift_hue(h, -8.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;

        let day_center = wash_tint(0x16564c, water_hue, 0.58, 0.09);
        let day_mid = wash_tint(0x0d3b35, water_hue, 0.60, 0.085);
        let day_edge = wash_tint(0x06201e, water_hue, 0.56, 0.07);
        let day_caust = wash_tint(0x28786a, water_hue, 0.56, 0.09);

        let night_center = wash_tint(0x0c192d, water_hue, 0.44, 0.055);
        let night_mid = wash_tint(0x060e1d, water_hue, 0.44, 0.05);
        let night_edge = wash_tint(0x03060e, water_hue, 0.38, 0.04);
        let night_caust = wash_tint(0x172d4a, water_hue, 0.46, 0.06);

        let water_center =
            apply_tints(mix(day_center, night_center, n), s, b, 0x4b5258, 0.82, 0.76);
        let water_mid = apply_tints(mix(day_mid, night_mid, n), s, b, 0x383f45, 0.82, 0.76);
        let water_edge = apply_tints(mix(day_edge, night_edge, n), s, b, 0x262b30, 0.80, 0.76);
        let caustic = apply_tints(mix(day_caust, night_caust, n), s, b, 0x5c646a, 0.80, 0.70);
        let shadow = mix(water_edge, 0x010306, 0.72);

        let stone = apply_tints(mix(0x3f4745, 0x151c26, n), s, b, 0x484d52, 0.65, 0.60);
        let stone_hi = apply_tints(mix(0x646e69, 0x283444, n), s, b, 0x64696e, 0.65, 0.56);
        let moss = apply_tints(
            mix(wash_tint(0x244f34, pad_hue, 0.35, 0.06), 0x0d211b, n),
            s,
            b,
            0x404743,
            0.76,
            0.66,
        );

        let pad_day = wash_tint(0x296c3e, pad_hue, 0.38, 0.08);
        let pad_hi_day = wash_tint(0x4c9b5d, pad_hue, 0.36, 0.08);
        let pad = apply_tints(mix(pad_day, 0x0e251e, n), s, b, 0x454d47, 0.80, 0.68);
        let pad_hi = apply_tints(mix(pad_hi_day, 0x1b3c31, n), s, b, 0x59625c, 0.80, 0.64);
        let pad_vein = mix(pad, 0x040c09, 0.45);
        let bamboo = apply_tints(mix(0x35723e, 0x12271d, n), s, b, 0x4a524c, 0.76, 0.64);

        // Luminous porcelain pearl-white base gleaming gently even at night
        let ivory = apply_tints(
            mix(0xf7f4ec, 0xecf2fb, n * 0.52),
            s,
            b,
            0xc2c6ca,
            0.52,
            0.28,
        );
        let ivory_hi = apply_tints(
            mix(0xfffdf8, 0xf8fbff, n * 0.50),
            s,
            b,
            0xd4d8dc,
            0.45,
            0.24,
        );
        let ivory_shade = apply_tints(
            mix(0xd2cfc6, 0xa8bbd4, n * 0.58),
            s,
            b,
            0x90969c,
            0.58,
            0.38,
        );

        // Iconic Kohaku vermilion-orange natural -> shifts boldly with session accent hue!
        let patch_raw = hero_tint(0xeb4c24, hue, 0.21);
        let hero_patch = apply_tints(
            mix(patch_raw, mix(patch_raw, 0xffd8c8, 0.12), n * 0.35),
            s,
            b,
            0x7e8288,
            0.78,
            0.58,
        );
        let hero_patch_hi = mix(hero_patch, 0xfff0e4, 0.24);

        // Resident second koi: classic Yamabuki Ogon lustrous gold
        let gold_body = apply_tints(
            mix(0xf2be34, 0xe4b84a, n * 0.25),
            s,
            b,
            0x9c988c,
            0.76,
            0.58,
        );
        let gold_hi = apply_tints(
            mix(0xffe58c, 0xf8dc8a, n * 0.25),
            s,
            b,
            0xbcb8ae,
            0.68,
            0.50,
        );
        let gold_shade = apply_tints(
            mix(0xc48818, 0x966c22, n * 0.35),
            s,
            b,
            0x74726a,
            0.78,
            0.62,
        );
        let gold_fin = mix(gold_hi, ivory_hi, 0.48);

        let lotus_out = apply_tints(
            hero_tint(mix(0xf082a8, 0xd8a0c2, n * 0.22), lotus_hue, 0.20),
            s,
            b,
            0x8c8f94,
            0.80,
            0.56,
        );
        let lotus_in = apply_tints(
            hero_tint(0xffe2ee, lotus_hue, 0.11),
            s,
            b,
            0xb8bcc0,
            0.72,
            0.44,
        );
        let stamen = mix(0xf8d24c, 0xa6e8ff, b * 0.55);

        let ripple = apply_tints(
            mix(mix(caustic, 0xdcf4ee, 0.40), 0x4f729e, n),
            s,
            b,
            0x7c848b,
            0.66,
            0.46,
        );
        let ripple_hi = apply_tints(mix(0xe8fbf6, 0xc8def8, n), s, b, 0xa4acb2, 0.58, 0.36);
        let lantern = mix(0xffcc60, 0x9ce2ff, b * 0.52);

        Pal {
            water_center,
            water_mid,
            water_edge,
            caustic,
            shadow,
            stone,
            stone_hi,
            moss,
            pad,
            pad_hi,
            pad_vein,
            bamboo,
            ivory,
            ivory_hi,
            ivory_shade,
            hero_patch,
            hero_patch_hi,
            sumi: 0x1b2028,
            eye: 0x10141b,
            gold_body,
            gold_hi,
            gold_shade,
            gold_fin,
            fin_pearl: mix(ivory_hi, 0xe8f4fa, 0.22),
            lotus_out,
            lotus_in,
            stamen,
            ripple,
            ripple_hi,
            lantern,
            frost: 0xd8f0ff,
        }
    }

    /// Plot a braille dot ONLY inside open water cells (never corrupts solid koi,
    /// lily pads, lotus petals, or lamp quadrant cells).
    #[inline]
    fn safe_water_dot(p: &mut Painter, x: f64, y: f64, color: u32) {
        if x < 0.0 || y < 0.0 {
            return;
        }
        let xi = x as usize;
        let yi = y as usize;
        if xi >= p.dw || yi >= p.dh {
            return;
        }
        let c = xi >> 1;
        let r = yi >> 2;
        let cols = p.w >> 1;
        if cols == 0 {
            return;
        }
        if p.lamps[r * cols + c] >= 0 {
            return;
        }
        let k0 = 2 * r * p.w + 2 * c;
        if (p.keep[k0] | p.keep[k0 + 1] | p.keep[k0 + p.w] | p.keep[k0 + p.w + 1]) != 0 {
            return;
        }
        p.dot(xi as f64, yi as f64, color);
    }

    fn safe_dot_ring(
        p: &mut Painter,
        cx: f64,
        cy: f64,
        r: f64,
        color: u32,
        alpha: f64,
        fallback: u32,
    ) {
        if alpha <= 0.03 {
            return;
        }
        if r < 0.45 {
            let bg = p.get(cx, cy * 0.5);
            let bg_c = if bg == CLEAR { fallback } else { bg };
            Self::safe_water_dot(p, cx, cy, mix(bg_c, color, alpha));
            return;
        }
        let steps = (r * TAU * 1.3).ceil().clamp(10.0, 90.0) as usize;
        for i in 0..steps {
            let ang = (i as f64 / steps as f64) * TAU;
            let dx = cx + ang.cos() * r;
            let dy = cy + ang.sin() * r;
            let bg = p.get(dx, dy * 0.5);
            let bg_c = if bg == CLEAR { fallback } else { bg };
            Self::safe_water_dot(p, dx, dy, mix(bg_c, color, alpha));
        }
    }

    /// Rounded plump koi head -> full sculptural shoulders -> tapering muscular torso -> peduncle.
    #[inline]
    fn body_profile(t: f64, max_hw: f64) -> f64 {
        let t = clamp01(t);
        if t < 0.24 {
            let u = (0.24 - t) / 0.24;
            (1.0 - u * u).max(0.0).sqrt().powf(0.76) * max_hw
        } else if t < 0.34 {
            let u = (t - 0.26) / 0.08;
            max_hw * (1.0 - 0.04 * u * u)
        } else if t < 0.82 {
            let u = (t - 0.34) / 0.48;
            lerp(0.96, 0.21, u.powf(1.30)) * max_hw
        } else {
            let u = (t - 0.82) / 0.18;
            lerp(0.21, 0.13, u) * max_hw
        }
    }

    /// Interpolate point & nose->tail unit tangent along the 9-point spine.
    fn sample_spine(pts: &[(f64, f64); SPINE_PTS], t: f64) -> ((f64, f64), (f64, f64)) {
        let f = clamp01(t) * (SPINE_PTS - 1) as f64;
        let i = (f.floor() as usize).min(SPINE_PTS - 2);
        let u = f - i as f64;
        let a = pts[i];
        let b = pts[i + 1];
        let pos = (a.0 + (b.0 - a.0) * u, a.1 + (b.1 - a.1) * u);
        let dx = b.0 - a.0;
        let dy = b.1 - a.1;
        let len = (dx * dx + dy * dy).sqrt().max(1e-6);
        (pos, (dx / len, dy / len))
    }

    /// Nearest-point distance, normalized arc parameter `t`, and signed lateral offset
    /// from a square-space point `(px, py)` to the continuous 8-segment spine polyline.
    fn nearest_on_spine(pts: &[(f64, f64); SPINE_PTS], px: f64, py: f64) -> (f64, f64, f64) {
        let mut best_d2 = f64::INFINITY;
        let mut best_t = 0.0;
        let mut best_lat = 0.0;
        for i in 0..(SPINE_PTS - 1) {
            let (ax, ay) = pts[i];
            let (bx, by) = pts[i + 1];
            let vx = bx - ax;
            let vy = by - ay;
            let len2 = vx * vx + vy * vy;
            let u = if len2 > 1e-9 {
                (((px - ax) * vx + (py - ay) * vy) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let cx = ax + vx * u;
            let cy = ay + vy * u;
            let dx = px - cx;
            let dy = py - cy;
            let d2 = dx * dx + dy * dy;
            if d2 < best_d2 {
                best_d2 = d2;
                best_t = (i as f64 + u) / (SPINE_PTS - 1) as f64;
                let len = len2.sqrt().max(1e-6);
                best_lat = (vx * dy - vy * dx) / len;
            }
        }
        (best_d2.sqrt(), best_t, best_lat)
    }

    /// Rasterize an oriented translucent fin paddle in square pond coordinates.
    #[allow(clippy::too_many_arguments)]
    fn draw_fin_ellipse(
        p: &mut Painter,
        cx: f64,
        cy: f64,
        angle: f64,
        len_r: f64,
        chord_r: f64,
        color: u32,
        alpha: f64,
    ) {
        let reach = len_r.max(chord_r) + 1.0;
        let x0 = (cx - reach).floor().max(0.0) as usize;
        let x1 = ((cx + reach).ceil().max(0.0) as usize).min(p.w);
        let y0 = ((cy - reach) * 0.5).floor().max(0.0) as usize;
        let y1 = (((cy + reach) * 0.5).ceil().max(0.0) as usize).min(p.h);
        let ca = angle.cos();
        let sa = angle.sin();
        let lr = len_r.max(0.35);
        let cr = chord_r.max(0.30);
        for qy in y0..y1 {
            let py = (qy as f64 + 0.5) * 2.0 - cy;
            for qx in x0..x1 {
                let px = qx as f64 + 0.5 - cx;
                let u = (px * ca + py * sa) / lr;
                let v = (-px * sa + py * ca) / cr;
                let d2 = u * u + v * v;
                if d2 < 1.0 {
                    // Taper translucency gracefully toward outer fin tips (u > 0)
                    let tip_fade = 1.0 - clamp01((u + 0.2) * 0.36);
                    let edge = clamp01((1.0 - d2.sqrt()) * 2.2);
                    blend_px(
                        p,
                        qx as f64,
                        qy as f64,
                        color,
                        alpha * edge * tip_fade,
                        false,
                    );
                }
            }
        }
    }

    /// Rasterize a full sculptural Nishikigoi along its 9-point curve (quadrant layers).
    /// Returns tail tip ray endpoints so delicate braille wisps can be drawn last over open water.
    #[allow(clippy::too_many_arguments)]
    fn draw_koi_body(
        p: &mut Painter,
        pts: &[(f64, f64); SPINE_PTS],
        length: f64,
        phase: f64,
        feather: f64,
        pattern: KoiPattern,
        patch_seed: f64,
        opacity: f64,
        night_k: f64,
        pal: &Pal,
    ) -> [(f64, f64, u32); 4] {
        let hw = Self::half_width(length);
        let fin_col = match pattern {
            KoiPattern::YamabukiGold => pal.gold_fin,
            KoiPattern::KohakuSanke | KoiPattern::Calico { .. } => pal.fin_pearl,
        };
        let tail_root_col = match pattern {
            KoiPattern::YamabukiGold => mix(pal.gold_fin, pal.gold_body, 0.35),
            KoiPattern::KohakuSanke => mix(pal.fin_pearl, pal.hero_patch, 0.16),
            KoiPattern::Calico { accent, .. } => mix(pal.fin_pearl, accent, 0.22),
        };

        // Compute tight bounding box in square coords
        let (mut min_x, mut max_x) = (f64::INFINITY, f64::NEG_INFINITY);
        let (mut min_y, mut max_y) = (f64::INFINITY, f64::NEG_INFINITY);
        for &(sx, sy) in pts {
            min_x = min_x.min(sx);
            max_x = max_x.max(sx);
            min_y = min_y.min(sy);
            max_y = max_y.max(sy);
        }
        let pad_box = hw + 2.5;
        let x0 = (min_x - pad_box).floor().max(0.0) as usize;
        let x1 = ((max_x + pad_box + 1.5).ceil().max(0.0) as usize).min(p.w);
        let y0 = ((min_y - pad_box) * 0.5).floor().max(0.0) as usize;
        let y1 = (((max_y + pad_box + 1.8) * 0.5).ceil().max(0.0) as usize).min(p.h);

        // 1. Soft underwater drop shadow offset slightly down-right (+1.05, +0.60 quad px)
        let sh_dx = 1.05;
        let sh_dy = 1.25; // square units (= 0.625 quad px)
        for qy in y0..y1 {
            let py = (qy as f64 + 0.5) * 2.0 - sh_dy;
            for qx in x0..x1 {
                let px = qx as f64 + 0.5 - sh_dx;
                let (dist, t, _) = Self::nearest_on_spine(pts, px, py);
                let r = Self::body_profile(t, hw) * 1.05;
                if dist < r + 0.45 {
                    let cov = clamp01((r + 0.45 - dist) / 0.90);
                    blend_px(
                        p,
                        qx as f64,
                        qy as f64,
                        pal.shadow,
                        cov * 0.44 * opacity * (1.0 - night_k * 0.35),
                        false,
                    );
                }
            }
        }

        // 2. Broad sweeping translucent pectoral side fins fanning from shoulders (t ≈ 0.28)
        let ((shx, shy), (stx, sty)) = Self::sample_spine(pts, 0.28);
        let back_ang = sty.atan2(stx); // nose -> tail direction
        let flutter = (phase * 0.62).sin() * feather;
        let pec_len = (hw * 1.55).clamp(1.4, 4.4);
        let pec_chord = (hw * 0.68).clamp(0.75, 1.95);
        for &side in &[-1.0_f64, 1.0_f64] {
            let fin_ang = back_ang + side * (1.02 + flutter * 0.24);
            let root_off = hw * 0.56 + pec_len * 0.52;
            let fcx = shx + fin_ang.cos() * root_off;
            let fcy = shy + fin_ang.sin() * root_off;
            Self::draw_fin_ellipse(
                p,
                fcx,
                fcy,
                fin_ang,
                pec_len * 0.64,
                pec_chord,
                fin_col,
                0.68 * opacity,
            );
        }
        // Subtle smaller pelvic ventral fins on medium+ fish
        if hw >= 1.95 {
            let ((pvx, pvy), (ptx, pty)) = Self::sample_spine(pts, 0.56);
            let p_back = pty.atan2(ptx);
            let pel_len = hw * 0.88;
            let pel_chord = hw * 0.40;
            for &side in &[-1.0_f64, 1.0_f64] {
                let ang = p_back + side * 0.82;
                let off = hw * 0.38 + pel_len * 0.42;
                Self::draw_fin_ellipse(
                    p,
                    pvx + ang.cos() * off,
                    pvy + ang.sin() * off,
                    ang,
                    pel_len * 0.58,
                    pel_chord,
                    fin_col,
                    0.44 * opacity,
                );
            }
        }

        // 3. Flowing translucent forked caudal tail fin behind peduncle (t = 1.0)
        let ((tx0, ty0), (ttx, tty)) = Self::sample_spine(pts, 0.96);
        let tail_whip = (phase - 4.9).sin() * (0.14 + feather * 0.42);
        let tail_ang = tty.atan2(ttx) + tail_whip;
        let tail_len = (length * 0.28).clamp(2.2, 6.2);
        let tail_half_span = (hw * 0.96).clamp(1.15, 2.95);
        let tail_reach = tail_len + tail_half_span + 1.0;
        let tx_min = (tx0 - tail_reach).floor().max(0.0) as usize;
        let tx_max = ((tx0 + tail_reach).ceil().max(0.0) as usize).min(p.w);
        let ty_min = ((ty0 - tail_reach) * 0.5).floor().max(0.0) as usize;
        let ty_max = (((ty0 + tail_reach) * 0.5).ceil().max(0.0) as usize).min(p.h);
        let tca = tail_ang.cos();
        let tsa = tail_ang.sin();
        for qy in ty_min..ty_max {
            let py = (qy as f64 + 0.5) * 2.0 - ty0;
            for qx in tx_min..tx_max {
                let px = qx as f64 + 0.5 - tx0;
                let u = px * tca + py * tsa; // along tail back
                let v = (-px * tsa + py * tca).abs(); // distance from tail centerline
                if u < -0.2 || u > tail_len + 0.4 {
                    continue;
                }
                let uf = clamp01(u / tail_len);
                let fan_w = lerp(hw * 0.18, tail_half_span, uf.powf(0.76));
                // Graceful V-fork notch carved into the trailing center of the tail
                let notch_u = tail_len * (0.64 + 0.36 * (v / tail_half_span.max(0.4)).powf(0.85));
                if v <= fan_w + 0.35 && u <= notch_u + 0.35 {
                    let edge_v = clamp01((fan_w + 0.35 - v) / 0.72);
                    let edge_u = clamp01((notch_u + 0.35 - u) / 0.72);
                    let fade = lerp(0.80, 0.38, uf);
                    let fc = mix(tail_root_col, fin_col, uf.powf(0.75));
                    blend_px(
                        p,
                        qx as f64,
                        qy as f64,
                        fc,
                        edge_v * edge_u * fade * opacity,
                        false,
                    );
                }
            }
        }

        // Compute outer silky fork tip dots for post-pass open-water braille detail
        let lobe_l = (
            tx0 + (tail_ang + 0.44).cos() * (tail_len * 1.06),
            ty0 + (tail_ang + 0.44).sin() * (tail_len * 1.06),
            fin_col,
        );
        let lobe_r = (
            tx0 + (tail_ang - 0.44).cos() * (tail_len * 1.06),
            ty0 + (tail_ang - 0.44).sin() * (tail_len * 1.06),
            fin_col,
        );
        let lobe_l2 = (
            tx0 + (tail_ang + 0.28).cos() * (tail_len * 0.90),
            ty0 + (tail_ang + 0.28).sin() * (tail_len * 0.90),
            tail_root_col,
        );
        let lobe_r2 = (
            tx0 + (tail_ang - 0.28).cos() * (tail_len * 0.90),
            ty0 + (tail_ang - 0.28).sin() * (tail_len * 0.90),
            tail_root_col,
        );

        // 4. Solid sculpted body with 3D cylindrical shading & iconic Japanese koi markings
        let asym = if hash1(patch_seed * 19.0) > 0.5 {
            1.0
        } else {
            -1.0
        };
        let show_sumi = length >= 12.0;
        for qy in y0..y1 {
            let py = (qy as f64 + 0.5) * 2.0;
            for qx in x0..x1 {
                let px = qx as f64 + 0.5;
                let (dist, t, signed_lat) = Self::nearest_on_spine(pts, px, py);
                let r = Self::body_profile(t, hw);
                if dist > r + 0.42 {
                    continue;
                }
                let cov = clamp01((r + 0.42 - dist) / 0.80) * opacity;
                let lat = (signed_lat / r.max(0.25)).clamp(-1.0, 1.0);
                // Soft rounded cylindrical dorsal ridge highlight vs lower flank shade
                let dorsal_hi = clamp01(1.0 - (lat + 0.12).abs() * 1.45);
                let flank_sh = clamp01((lat.abs() - 0.42) / 0.58);

                let col = match pattern {
                    KoiPattern::KohakuSanke => {
                        // Bold curved Kohaku dorsal saddle patches (crown framed by ivory cheeks)
                        let p_head = ((t - 0.145) / 0.088).powi(2) + (lat / 0.58).powi(2) < 1.0;
                        let p_mid = ((t - 0.445) / 0.145).powi(2)
                            + ((lat - 0.14 * asym) / 0.88).powi(2)
                            < 1.0;
                        let p_rear = ((t - 0.725) / 0.082).powi(2)
                            + ((lat + 0.18 * asym) / 0.78).powi(2)
                            < 1.0;
                        // Subtle crisp Sanke sumi charcoal ink accents on medium+ frames
                        let s1 = show_sumi
                            && ((t - 0.295) / 0.042).powi(2) + ((lat + 0.42 * asym) / 0.36).powi(2)
                                < 1.0;
                        let s2 = show_sumi
                            && ((t - 0.605) / 0.040).powi(2) + ((lat - 0.36 * asym) / 0.34).powi(2)
                                < 1.0;
                        if s1 || s2 {
                            pal.sumi
                        } else if p_head || p_mid || p_rear {
                            let c = mix(pal.hero_patch, pal.hero_patch_hi, dorsal_hi * 0.42);
                            mix(c, pal.shadow, flank_sh * 0.22)
                        } else {
                            let c = mix(pal.ivory, pal.ivory_hi, dorsal_hi * 0.55);
                            mix(c, pal.ivory_shade, flank_sh * 0.52)
                        }
                    }
                    KoiPattern::YamabukiGold => {
                        // Metallic Yamabuki Ogon gold with luminous dorsal sheen
                        let ridge = dorsal_hi.powf(1.25);
                        let c = mix(pal.gold_body, pal.gold_hi, ridge * 0.65);
                        mix(c, pal.gold_shade, flank_sh * 0.58)
                    }
                    KoiPattern::Calico { accent, sumi } => {
                        let p1 = ((t - 0.20) / 0.10).powi(2) + ((lat - 0.12 * asym) / 0.82).powi(2)
                            < 1.0;
                        let p2 = ((t - 0.54) / 0.14).powi(2) + ((lat + 0.16 * asym) / 0.86).powi(2)
                            < 1.0;
                        let ink = sumi
                            && show_sumi
                            && ((t - 0.38) / 0.045).powi(2) + ((lat - 0.32 * asym) / 0.35).powi(2)
                                < 1.0;
                        if ink {
                            pal.sumi
                        } else if p1 || p2 {
                            let lit = mix(accent, 0xffffff, dorsal_hi * 0.22);
                            mix(lit, pal.shadow, flank_sh * 0.22)
                        } else {
                            let c = mix(pal.ivory, pal.ivory_hi, dorsal_hi * 0.48);
                            mix(c, pal.ivory_shade, flank_sh * 0.48)
                        }
                    }
                };

                // Slight luminous porcelain lift under moonlit night water
                let final_c = if night_k > 0.15 {
                    mix(col, pal.ivory_hi, night_k * 0.08 * dorsal_hi)
                } else {
                    col
                };
                blend_px(p, qx as f64, qy as f64, final_c, cov, cov > 0.62);
            }
        }

        // 5. Crisp dark eyes ONLY when half-width >= 2.2 so tiny frames stay clean & uncluttered
        if hw >= 2.2 && opacity > 0.55 {
            let ((ex, ey), (etx, ety)) = Self::sample_spine(pts, 0.125);
            let enx = -ety;
            let eny = etx;
            let eye_off = Self::body_profile(0.125, hw) * 0.68;
            for &side in &[-1.0_f64, 1.0_f64] {
                let ix = ex + enx * eye_off * side;
                let iy = (ey + eny * eye_off * side) * 0.5;
                p.set(ix, iy, pal.eye, true);
            }
        }

        // 6. Delicate trailing barbels (whiskers) beside the snout on big 40x12 / 22x50 frames
        if length >= 17.5 && opacity > 0.6 {
            let ((sx, sy), (stx, sty)) = Self::sample_spine(pts, 0.035);
            let snx = -sty;
            let sny = stx;
            for &side in &[-1.0_f64, 1.0_f64] {
                let bx = sx + snx * (hw * 0.62) * side + stx * 0.9;
                let by = (sy + sny * (hw * 0.62) * side + sty * 0.9) * 0.5;
                blend_px(p, bx, by, fin_col, 0.55 * opacity, false);
            }
        }

        [lobe_l, lobe_r, lobe_l2, lobe_r2]
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_pad(
        p: &mut Painter,
        center: (f64, f64),
        rx: f64,
        notch_ang: f64,
        has_lotus: bool,
        bloom: f64,
        frost_k: f64,
        pal: &Pal,
    ) {
        let (cx, cy) = center;
        let ry = (rx * 0.50).max(0.75); // rx ≈ 2.0 * ry for visually round pads!
        let x0 = (cx - rx - 1.2).floor().max(0.0) as usize;
        let x1 = ((cx + rx + 1.6).ceil() as usize).min(p.w);
        let y0 = (cy - ry - 1.0).floor().max(0.0) as usize;
        let y1 = ((cy + ry + 1.5).ceil() as usize).min(p.h);
        for y in y0..y1 {
            let dy = (y as f64 + 0.5 - cy) / ry;
            for x in x0..x1 {
                let dx = (x as f64 + 0.5 - cx) / rx.max(0.5);
                let dist = (dx * dx + dy * dy).sqrt();
                let ang = dy.atan2(dx);
                let mut diff = (ang - notch_ang).rem_euclid(TAU);
                if diff > PI {
                    diff -= TAU;
                }
                if diff.abs() < 0.36 && dist > 0.20 {
                    continue;
                }
                if dist <= 1.0 {
                    let vein = (ang * 6.0).cos().abs() > 0.93 && dist > 0.26 && dist < 0.84;
                    let mut col = if vein && rx >= 3.2 {
                        pal.pad_vein
                    } else if (dx < -0.15 && dy < 0.15) || dist > 0.82 {
                        pal.pad_hi
                    } else {
                        pal.pad
                    };
                    if frost_k > 0.15 && dist > 0.76 {
                        col = mix(
                            col,
                            pal.frost,
                            clamp01(frost_k * ((dist - 0.76) / 0.24) * 0.78),
                        );
                    }
                    p.set(x as f64, y as f64, col, true);
                } else if dist <= 1.22 && dx > -0.1 && dy > -0.05 {
                    blend_px(p, x as f64, y as f64, pal.shadow, 0.42, false);
                }
            }
        }

        // Blooming lotus flower: tight bud at idle -> lush open layered blossom at busy
        if has_lotus {
            let lx = cx - rx * 0.08;
            let ly = cy - ry * 0.05;
            if bloom > 0.20 && rx >= 2.2 {
                let pr = (rx * (0.28 + bloom * 0.36)).clamp(0.95, 3.0);
                let petals = if pr >= 1.85 { 6 } else { 4 };
                for k in 0..petals {
                    let a = k as f64 * (TAU / petals as f64) + 0.32;
                    p.set(
                        lx + a.cos() * pr,
                        ly + a.sin() * pr * 0.50,
                        pal.lotus_out,
                        true,
                    );
                    if bloom > 0.56 && pr >= 1.65 {
                        p.set(
                            lx + (a + 0.52).cos() * pr * 0.58,
                            ly + (a + 0.52).sin() * pr * 0.30,
                            pal.lotus_in,
                            true,
                        );
                    }
                }
                p.set(lx, ly, pal.stamen, true);
            } else {
                p.set(
                    lx,
                    ly,
                    mix(pal.lotus_out, pal.lotus_in, 0.32 + bloom * 0.45),
                    true,
                );
            }
        }
    }

    fn render(&self, p: &mut Painter, d: &PixelDials) {
        if p.w == 0 || p.h == 0 {
            return;
        }
        let w = p.w as f64;
        let h = p.h as f64;
        let sw = w;
        let sh = h * 2.0;
        let work = work_factor(&self.ps.dials, d.level);
        let rest = self.ps.dials.at_rest();
        let pal = self.palette(d);
        let pool_cx = w * 0.47;
        let pool_cy = h * 0.45;

        // 1. Clear, dark, tranquil pond water with gentle sunlit center depth gradient
        for y in 0..p.h {
            let yf = y as f64;
            let dy = (yf + 0.5 - pool_cy) / (h * 0.62).max(1.0);
            for x in 0..p.w {
                let xf = x as f64;
                let dx = (xf + 0.5 - pool_cx) / (w * 0.60).max(1.0);
                let rad = clamp01((dx * dx + dy * dy).sqrt());
                let mut col = if rad < 0.52 {
                    mix(pal.water_center, pal.water_mid, (rad / 0.52).powf(0.95))
                } else {
                    mix(
                        pal.water_mid,
                        pal.water_edge,
                        ((rad - 0.52) / 0.48).powf(0.90),
                    )
                };
                // Whisper-subtle drifting water caustics so pond reads crystal clear & calm
                let c1 = (xf * 0.14 + yf * 0.30 + self.water_t * 0.7).sin();
                let c2 = (xf * 0.10 - yf * 0.36 + self.water_t * 0.48 + self.seed).cos();
                let sheen = clamp01(c1 * c2);
                if sheen > 0.32 {
                    let k = (sheen - 0.32) * (0.16 + work * 0.10) * (1.0 - d.night * 0.65);
                    col = mix(col, pal.caustic, k);
                }
                // Delicate autumn-frost edge rim under Blue tint
                if self.k_blue > 0.18 && rad > 0.80 {
                    let edge_n = noise1(xf * 0.26 + yf * 0.48, self.seed + 23.0);
                    if rad + edge_n * 0.18 > 0.99 {
                        col = mix(col, pal.frost, clamp01(self.k_blue * (rad - 0.78) * 2.1));
                    }
                }
                p.set(xf, yf, col, false);
            }
        }

        // 2. Soft reflected pale moon disk in moonlit night pond
        if d.night > 0.12 && self.k_smoke < 0.78 && w >= 20.0 && h >= 6.0 {
            let vis = d.night * (1.0 - self.k_smoke * 0.78);
            let mx = w * if d.tall { 0.73 } else { 0.74 };
            let my = h * if d.tall { 0.18 } else { 0.27 };
            let mr = if d.tall {
                2.6
            } else {
                (w.min(h * 2.0) * 0.105).clamp(1.2, 2.7)
            };
            soft_orb(p, mx, my, mr * 2.1, MOON, vis * 0.18, true);
            let x0 = (mx - mr - 1.5).floor().max(0.0) as usize;
            let x1 = ((mx + mr + 1.5).ceil() as usize).min(p.w);
            let y0 = (my - mr - 1.0).floor().max(0.0) as usize;
            let y1 = ((my + mr + 1.0).ceil() as usize).min(p.h);
            for y in y0..y1 {
                let wob = (y as f64 * 1.8 + self.water_t * 1.6).sin() * (0.10 + work * 0.42);
                for x in x0..x1 {
                    let cov = moon_cover(x as f64 + wob, y as f64, mx, my, mr);
                    if cov > 0.0 {
                        blend_px(p, x as f64, y as f64, MOON, cov * vis * 0.44, false);
                    }
                }
            }
        }

        // 3. Minimal stone rim on tall temple basins; keep wide bands cleanly frameless
        //    so corner lily pads & lotus blossoms breathe without stray corner dots.
        if d.tall && w >= 12.0 {
            for y in 0..p.h {
                let c = if y % 5 == 0 {
                    pal.stone_hi
                } else if y % 7 == 0 {
                    pal.moss
                } else {
                    pal.stone
                };
                p.set(0.0, y as f64, c, true);
                p.set(w - 1.0, y as f64, c, true);
            }
            for x in 0..p.w {
                let c = if x % 5 == 0 { pal.stone_hi } else { pal.stone };
                p.set(x as f64, 0.0, c, true);
                p.set(x as f64, h - 1.0, c, true);
            }
        }

        // 4. Sculptural multi-segment koi (drawn beneath corner floating pads & water dots)
        let hero_len = Self::hero_length(sw, d.tall);
        let sway_active = lerp(0.018, 0.068, work);
        let feather_active = lerp(0.18, 0.95, work);
        let mut tail_wisps: Vec<(f64, f64, u32)> = Vec::with_capacity(24);
        let mut bubble_beacons: Vec<(f64, f64)> = Vec::new();
        let mut fail_splashes: Vec<(f64, f64, f64)> = Vec::new();

        // 4a. Crew companion calico koi
        for m in &self.crew.mates {
            if m.slot >= self.mates.len() || m.here <= 0.02 {
                continue;
            }
            let st = &self.mates[m.slot];
            if !st.initialized {
                continue;
            }
            let mate_len = (hero_len * 0.66).clamp(5.2, 14.5);
            let mate_idle = rest || resting(Some(m));
            let m_sway = if mate_idle {
                0.012
            } else {
                0.032 + m.busy * 0.032
            };
            let m_feather = if mate_idle {
                0.08
            } else {
                0.35 + m.busy * 0.50
            };
            let pts = st.render_spine(mate_len, m_sway);
            let mc = apply_tints(
                companion_color(m.slot, m.seed),
                self.k_smoke,
                self.k_blue,
                0x868a90,
                0.70,
                0.52,
            );
            let tips = Self::draw_koi_body(
                p,
                &pts,
                mate_len,
                st.phase,
                m_feather,
                KoiPattern::Calico {
                    accent: mc,
                    sumi: m.slot % 2 == 1,
                },
                m.seed,
                m.here,
                d.night,
                &pal,
            );
            tail_wisps.extend_from_slice(&tips);

            if m.waiting && beckon(m, d.t) {
                let (nx, ny) = pts[0];
                let bx = nx + st.heading.cos() * 1.4;
                let by = ny + st.heading.sin() * 1.4;
                p.lamp(bx, by * 0.5, 0xffe88c);
                bubble_beacons.push((bx, by));
            }
            if failed(Some(m)) {
                let (nx, ny) = pts[0];
                fail_splashes.push((nx, ny, 1.4 + (1.0 - m.here) * 3.6));
            }
        }

        // 4b. Second resident companion koi: classic Yamabuki Ogon gold
        if w >= 20.0 {
            let partner_len = (hero_len * 0.78).clamp(6.8, 17.5);
            let p_sway = if rest { 0.014 } else { sway_active * 0.92 };
            let p_feather = if rest { 0.09 } else { feather_active * 0.88 };
            let p_pts = if self.partner.initialized {
                self.partner.render_spine(partner_len, p_sway)
            } else {
                let mut tmp = self.partner.clone();
                let (px, py, pang) = Self::partner_rest_pose(sw, sh, d.tall);
                tmp.pose_rest(px, py, pang, partner_len, -0.90);
                tmp.render_spine(partner_len, p_sway)
            };
            let tips = Self::draw_koi_body(
                p,
                &p_pts,
                partner_len,
                self.partner.phase,
                p_feather,
                KoiPattern::YamabukiGold,
                self.seed + 3.7,
                1.0,
                d.night,
                &pal,
            );
            tail_wisps.extend_from_slice(&tips);
        }

        // 4c. Hero Koi: bold Kohaku / Sanke pearl-white + vivid curved saddle markings!
        let h_sway = if rest { 0.015 } else { sway_active };
        let h_feather = if rest { 0.10 } else { feather_active };
        let h_pts = if self.hero.initialized {
            self.hero.render_spine(hero_len, h_sway)
        } else {
            let mut tmp = self.hero.clone();
            let (hx, hy, hang) = Self::hero_rest_pose(sw, sh, d.tall);
            tmp.pose_rest(hx, hy, hang, hero_len, 0.95);
            tmp.render_spine(hero_len, h_sway)
        };
        let hero_tips = Self::draw_koi_body(
            p,
            &h_pts,
            hero_len,
            self.hero.phase,
            h_feather,
            KoiPattern::KohakuSanke,
            self.seed,
            1.0,
            d.night,
            &pal,
        );
        tail_wisps.extend_from_slice(&hero_tips);

        // 5. Restrained, tidy corner lily pads + crisp blooming lotus flower
        let pads = Self::pads(w, d.tall);
        for pad in &pads {
            let rx = if d.tall {
                (w * pad.rx_frac).clamp(2.0, 5.8)
            } else {
                (w.min(h * 2.4) * pad.rx_frac).clamp(1.6, 5.4)
            };
            let px = pad.nx * w + (self.water_t * 0.45 + pad.notch_ang).sin() * 0.22;
            let py = pad.ny * h + (self.water_t * 0.38 + pad.notch_ang).cos() * 0.10;
            Self::draw_pad(
                p,
                (px, py),
                rx,
                pad.notch_ang,
                pad.has_lotus,
                self.bloom,
                self.k_blue,
                &pal,
            );
        }

        // 6. Floating warm paper toro lanterns in corners (night & waiting beacon)
        if d.night > 0.14 || d.wait > 0.15 {
            let glow_k = clamp01(d.night.max(d.wait * 0.85));
            let pulse = 0.88 + 0.12 * (d.t * 0.065 + self.seed).sin();
            let spots: [(f64, f64); 2] = if d.tall {
                [(0.81, 0.72), (0.19, 0.34)]
            } else {
                [(0.11, 0.81), (0.89, 0.50)]
            };
            let count = if w >= 32.0 || d.tall { 2 } else { 1 };
            for (li, &(lnx, lny)) in spots.iter().take(count).enumerate() {
                let lx = (lnx * w + (self.water_t * 0.36 + li as f64 * 2.1).sin() * 0.45)
                    .clamp(1.5, (w - 2.0).max(1.5));
                let ly = (lny * h + (self.water_t * 0.30 + li as f64 * 1.4).cos() * 0.22)
                    .clamp(1.0, (h - 1.5).max(1.0));
                soft_orb(
                    p,
                    lx,
                    ly,
                    2.6 + d.night * 2.4,
                    pal.lantern,
                    glow_k * 0.36 * pulse,
                    true,
                );
                if w >= 24.0 {
                    let frame_c = mix(pal.stone, 0x3b2a1a, glow_k);
                    blend_px(p, lx - 1.0, ly, frame_c, 0.80, true);
                    blend_px(p, lx + 1.0, ly, frame_c, 0.80, true);
                }
                p.lamp(lx, ly, mix(0xdca042, pal.lantern, pulse));
            }
        }

        // 7. Delicate braille surface pass (strictly over open water cells via safe_water_dot!)
        // 7a. Sparse twinkling reflected stars on night water
        if d.night > 0.12 && self.k_smoke < 0.75 {
            let vis = d.night * (1.0 - self.k_smoke * 0.75);
            let n_stars = ((d.columns * d.rows) / 18).clamp(3, 24);
            for i in 0..n_stars {
                let fi = i as f64;
                let sx = hash1(fi * 33.7 + self.seed * 3.1) * p.dw as f64;
                let sy = hash1(fi * 67.1 + self.seed * 6.3) * p.dh as f64;
                let tw = 0.42 + 0.58 * (d.t * 0.045 + fi * 2.8).sin();
                let sc = if i % 4 == 0 && tw > 0.72 {
                    STAR
                } else {
                    STAR_DIM
                };
                Self::safe_water_dot(p, sx, sy, mix(pal.water_edge, sc, vis * tw * 0.68));
            }
        }

        // 7b. Smooth circular braille wake rings (capped cleanly to 4..6 rings!)
        for rp in &self.ripples {
            let rx = rp.x * p.dw as f64;
            let ry = rp.y * p.dh as f64;
            let prog = clamp01(rp.r / rp.max_r.max(0.5));
            let fade = (1.0 - prog).powf(1.45);
            let col = mix(pal.ripple, pal.ripple_hi, (1.0 - prog) * 0.65);
            Self::safe_dot_ring(
                p,
                rx,
                ry,
                rp.r,
                col,
                rp.strength * fade * (0.68 + d.night * 0.16),
                pal.water_mid,
            );
        }

        // 7c. Silky feathered caudal tail fork tips
        for &(tx, ty, tc) in &tail_wisps {
            let bg = p.get(tx, ty * 0.5);
            let bg_c = if bg == CLEAR { pal.water_mid } else { bg };
            Self::safe_water_dot(p, tx, ty, mix(bg_c, tc, 0.58));
        }

        // 7d. Quiet drifting cherry / lotus petals across the surface when active
        if work > 0.16 && w >= 24.0 {
            let np = (1.5 + work * 3.5).round() as usize;
            let dw_f = p.dw.max(1) as f64;
            let dh_f = p.dh.max(1) as f64;
            for i in 0..np {
                let fi = i as f64;
                let px = (hash1(fi * 51.3 + self.seed) * dw_f
                    + self.water_t * (0.55 + (i % 3) as f64 * 0.18))
                    .rem_euclid(dw_f);
                let py = (hash1(fi * 87.9 + self.seed) * dh_f
                    + (self.water_t * 0.6 + fi * 1.9).sin() * 1.5)
                    .clamp(1.0, (dh_f - 1.0).max(1.0));
                let pc = if i % 2 == 0 {
                    pal.lotus_out
                } else {
                    pal.lotus_in
                };
                Self::safe_water_dot(p, px, py, pc);
            }
        }

        // 7e. Companion waiting surface bubble rings & brief failed retreat splashes
        for &(bx, by) in &bubble_beacons {
            Self::safe_dot_ring(p, bx, by, 1.9, pal.ripple_hi, 0.85, pal.water_mid);
        }
        for &(fx, fy, fr) in &fail_splashes {
            Self::safe_dot_ring(p, fx, fy, fr, 0x8a929a, 0.65, pal.water_mid);
        }

        // 7f. Thin overhanging bamboo leaf tips entering top corners in tall temple basin
        if d.tall && h >= 24.0 {
            let draw_leaf = |p: &mut Painter, x0: f64, y0: f64, x1: f64, y1: f64, col: u32| {
                let dx = x1 - x0;
                let dy = y1 - y0;
                let steps = dx.abs().max(dy.abs()).ceil().max(1.0) as usize;
                for s in 0..=steps {
                    let f = s as f64 / steps as f64;
                    Self::safe_water_dot(p, x0 + dx * f, y0 + dy * f, col);
                }
            };
            let sway = (self.water_t * 0.55).sin() * (0.4 + work * 0.9);
            draw_leaf(p, 2.0, 3.0, w * 0.25 + sway, 10.0, pal.bamboo);
            draw_leaf(p, 3.0, 6.0, w * 0.17 + sway * 0.8, 14.0, pal.pad_hi);
            draw_leaf(p, w - 3.0, 4.0, w * 0.76 + sway, 12.0, pal.bamboo);
            draw_leaf(p, w - 4.0, 8.0, w * 0.83 + sway * 0.7, 17.0, pal.pad_hi);
        }
    }
}

impl Scene for Koi {
    fn dials(&mut self) -> &mut Dials {
        &mut self.ps.dials
    }

    fn ensure(&mut self, columns: usize, rows: usize) {
        let changed = self.ps.ensure(columns, rows);
        let (w_px, h_px) = (columns * 2, rows * 2);
        let tall = crate::flow::cells::is_tall(columns, rows);
        if changed || w_px != self.w_px || h_px != self.h_px {
            self.reset_fish(w_px, h_px, tall);
        }
    }

    fn step(&mut self) {
        let d = self.ps.step();
        let (w_px, h_px) = (d.columns * 2, d.rows * 2);
        if w_px != self.w_px || h_px != self.h_px {
            self.reset_fish(w_px, h_px, d.tall);
        }
        if w_px == 0 || h_px == 0 {
            return;
        }
        let sw = w_px as f64;
        let sh = (h_px * 2) as f64;
        let work = work_factor(&self.ps.dials, d.level);
        self.crew
            .update(&self.ps.dials.agents, self.ps.dials.coverage_boost);
        self.k_smoke = ease_tint(self.k_smoke, d.tint == Tint::Smoke);
        self.k_blue = ease_tint(self.k_blue, d.tint == Tint::Blue);

        let rest = self.ps.dials.at_rest();
        self.water_t += if rest { 0.018 } else { 0.032 + work * 0.056 };
        self.bloom = approach(
            self.bloom,
            if rest { 0.0 } else { 0.24 + work * 0.76 },
            0.038,
        );

        let hero_len = Self::hero_length(sw, d.tall);
        let partner_len = (hero_len * 0.78).clamp(6.8, 17.5);
        let scale_spd = (sw.min(sh) / 36.0).clamp(0.55, 1.35);

        if rest {
            // Ultra-slow serene tail feathering (~0.03 rad/frame), hovering in graceful S-poses
            self.hero.phase = (self.hero.phase + 0.032) % (TAU * 100.0);
            self.partner.phase = (self.partner.phase + 0.028) % (TAU * 100.0);
            let (hx, hy, hang) = Self::hero_rest_pose(sw, sh, d.tall);
            self.hero
                .relax_toward_rest(hx, hy, hang, hero_len, 0.95, 0.045);
            let (px, py, pang) = Self::partner_rest_pose(sw, sh, d.tall);
            self.partner
                .relax_toward_rest(px, py, pang, partner_len, -0.90, 0.045);
        } else {
            // Smooth unhurried gliding along wide intertwined figure-eights
            let du = lerp(0.011, 0.034, work);
            self.hero.path_u = (self.hero.path_u + du) % (TAU * 20.0);
            self.partner.path_u = (self.partner.path_u + du * 0.92) % (TAU * 20.0);
            self.hero.phase = (self.hero.phase + lerp(0.085, 0.22, work)) % (TAU * 100.0);
            self.partner.phase = (self.partner.phase + lerp(0.075, 0.19, work)) % (TAU * 100.0);

            let (htx, hty) = Self::hero_target(self.hero.path_u + 0.42, sw, sh, d.tall);
            let h_spd = lerp(0.14, 0.46, work) * scale_spd;
            self.hero
                .steer_to(htx, hty, h_spd, 0.068 + work * 0.032, hero_len);

            let (ptx, pty) = Self::partner_target(self.partner.path_u + 0.42, sw, sh, d.tall);
            let p_spd = lerp(0.12, 0.39, work) * scale_spd;
            self.partner
                .steer_to(ptx, pty, p_spd, 0.062 + work * 0.028, partner_len);
        }

        // Update crew companion koi trailing IK spines
        for (slot, st) in self.mates.iter_mut().enumerate() {
            if self.crew.in_slot(slot).is_none() {
                st.initialized = false;
            }
        }
        let pads = Self::pads(sw, d.tall);
        let mate_len = (hero_len * 0.66).clamp(5.2, 14.5);
        for m in &self.crew.mates {
            if m.slot >= self.mates.len() {
                continue;
            }
            let st = &mut self.mates[m.slot];
            let pad = pads[m.slot % pads.len()];
            let pad_x = pad.nx * sw;
            let pad_y = pad.ny * sh;
            if !st.initialized {
                let entry_x = if m.slot % 2 == 0 { 1.5 } else { sw - 1.5 };
                let entry_y = (sh * (0.28 + m.slot as f64 * 0.15)).clamp(2.0, (sh - 2.0).max(2.0));
                let ang = if m.slot % 2 == 0 { 0.0 } else { PI };
                st.pose_rest(entry_x, entry_y, ang, mate_len, 0.55);
            }
            let mate_idle = rest || resting(Some(m));
            if failed(Some(m)) {
                let cx = if m.slot % 2 == 0 { 1.0 } else { sw - 1.0 };
                let cy = if m.slot < 2 { 1.0 } else { sh - 1.0 };
                st.phase = (st.phase + 0.18) % (TAU * 100.0);
                st.steer_to(cx, cy, 0.34 * scale_spd, 0.11, mate_len);
            } else if mate_idle {
                st.phase = (st.phase + 0.028) % (TAU * 100.0);
                let a = pad.notch_ang + 0.9 + m.slot as f64 * 0.35;
                let gx =
                    (pad_x + a.cos() * (mate_len * 0.65 + 2.5)).clamp(2.0, (sw - 2.0).max(2.0));
                let gy =
                    (pad_y + a.sin() * (mate_len * 0.55 + 2.5)).clamp(2.0, (sh - 2.0).max(2.0));
                st.relax_toward_rest(gx, gy, a + PI, mate_len, 0.65, 0.04);
            } else {
                st.path_u = (st.path_u + 0.012 + m.busy * 0.022) % (TAU * 20.0);
                st.phase = (st.phase + 0.09 + m.busy * 0.13) % (TAU * 100.0);
                let (tx, ty) = Self::mate_target(m.slot, m.seed, st.path_u + 0.38, sw, sh, d.tall);
                let m_spd = (0.14 + m.busy * 0.24) * scale_spd;
                st.steer_to(tx, ty, m_spd, 0.075, mate_len);
            }
        }

        // Subtle wake rings behind sweeping tails (strictly capped to at most 4..6 rings!)
        let max_rings = if rest && self.k_smoke < 0.25 {
            1usize
        } else if work > 0.65 || self.k_smoke > 0.30 {
            6
        } else {
            4
        };
        if rest {
            self.idle_ripple_cd -= 1.0;
            if self.idle_ripple_cd <= 0.0 && self.ripples.is_empty() {
                let tail = self.hero.spine[SPINE_PTS - 1];
                self.ripples.push(Ripple {
                    x: clamp01(tail.0 / sw),
                    y: clamp01(tail.1 / sh),
                    r: 0.6,
                    max_r: (3.8 + self.rng.f() * 1.8).min((sw * 0.18).max(2.2)),
                    speed: 0.075,
                    strength: 0.52,
                });
                self.idle_ripple_cd = 64.0 + self.rng.f() * 44.0;
            }
        } else if self.ripples.len() < max_rings {
            self.wake_cd -= 0.45 + work * 1.15;
            if self.wake_cd <= 0.0 {
                let use_partner = sw >= 20.0 && self.rng.f() < 0.40;
                let tail = if use_partner {
                    self.partner.spine[SPINE_PTS - 1]
                } else {
                    self.hero.spine[SPINE_PTS - 1]
                };
                self.ripples.push(Ripple {
                    x: clamp01(tail.0 / sw),
                    y: clamp01(tail.1 / sh),
                    r: 0.6,
                    max_r: (3.4 + work * 3.8).min((sw * 0.20).max(2.2)),
                    speed: 0.11 + work * 0.08,
                    strength: 0.54 + work * 0.24,
                });
                self.wake_cd = 15.0 + self.rng.f() * 14.0 * (1.1 - work * 0.6);
            }
        }

        // Gentle overcast drizzle rings under Smoke tint (still capped to 6!)
        if self.k_smoke > 0.25 && self.ripples.len() < 6 && self.rng.f() < self.k_smoke * 0.12 {
            self.ripples.push(Ripple {
                x: 0.12 + self.rng.f() * 0.76,
                y: 0.12 + self.rng.f() * 0.76,
                r: 0.4,
                max_r: 2.8 + self.rng.f() * 2.2,
                speed: 0.11,
                strength: 0.50,
            });
        }

        for rp in &mut self.ripples {
            rp.r += rp.speed;
        }
        self.ripples.retain(|rp| rp.r < rp.max_r);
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
