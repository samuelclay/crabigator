//! Synth: retro-modern analog vector oscilloscope and rotating 3D Lissajous
//! harmonic field with multi-frame decaying phosphor afterglow. Calm zero-line
//! and corner trigger LED at rest; unfolds from fundamental sine into braided
//! Lissajous curves, tumbling 3D torus knots, and twin white-hot orbits at 10.
//! Day = sleek Braun / Teenage Engineering matte ink screen; Night = luminous
//! vintage Tektronix CRT phosphor bloom!

use std::f64::consts::TAU;

use crate::flow::cells::Cells;
use crate::flow::crew::{beckon, failed, finished, resting, Crew};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, clamp01, hash1, mix, smoothstep};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, blend_px, companion_color, custom_def, dot_line, dot_ring,
    ease_tint, hero_tint, lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("synth", 148.0, |seed| Box::new(Synth::new(seed)));

const SPEC_BINS: usize = 20;
const SPEC_ROWS: usize = 14;

#[derive(Debug)]
struct Synth {
    ps: PixelScene,
    seed: f64,
    crew: Crew,
    phase: f64,
    knot_yaw: f64,
    knot_pitch: f64,
    amp: f64,
    afterglow: Vec<f32>, // scalar phosphor persistence in quadrant pixels (w * h)
    spec: [[f32; SPEC_BINS]; SPEC_ROWS],
    spec_head: usize,
    k_smoke: f64,
    k_blue: f64,
    w: usize,
    h: usize,
}

struct Pal {
    bg_center: u32,
    bg_edge: u32,
    bezel: u32,
    grid: u32,
    trace: u32,
    trace_alt: u32,
    trace_hot: u32,
    glow: u32,
    bar: u32,
    led: u32,
}

impl Synth {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            crew: Crew::new(4, 24.0, 32.0),
            phase: seed * 2.1,
            knot_yaw: seed * 0.9,
            knot_pitch: 0.45,
            amp: 0.0,
            afterglow: Vec::new(),
            spec: [[0.0; SPEC_BINS]; SPEC_ROWS],
            spec_head: 0,
            k_smoke: 0.0,
            k_blue: 0.0,
            w: 0,
            h: 0,
        }
    }

    fn reset_size(&mut self, w: usize, h: usize) {
        self.w = w;
        self.h = h;
        self.afterglow = vec![0.0; w * h];
    }

    fn stamp_glow(&mut self, x: f64, y: f64, val: f32) {
        let xi = x.floor() as isize;
        let yi = y.floor() as isize;
        if xi < 0 || yi < 0 || xi as usize >= self.w || yi as usize >= self.h {
            return;
        }
        let idx = yi as usize * self.w + xi as usize;
        if let Some(slot) = self.afterglow.get_mut(idx) {
            if val > *slot {
                *slot = val;
            }
        }
    }

    fn palette(&self, d: &PixelDials) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let alt_hue = hue.map(|h| shift_hue(h, 48.0));
        let bg_hue = hue.map(|h| shift_hue(h, -18.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;

        // Day = sleek Braun / Teenage Engineering warm ivory-slate drafting screen with crisp ink!
        let day_center = wash_tint(0xe7e4db, bg_hue, 0.36, 0.06);
        let day_edge = wash_tint(0xc7c4b8, bg_hue, 0.42, 0.07);
        let day_bezel = wash_tint(0x4a4d52, bg_hue, 0.25, 0.03);
        let day_grid = wash_tint(0xa8a59b, bg_hue, 0.36, 0.05);
        let day_trace = hero_tint(0x116b46, hue, 0.20);
        let day_alt = hero_tint(0x28568f, alt_hue, 0.19);
        let day_hot = hero_tint(0x093020, hue, 0.17);
        let day_glow = hero_tint(0x46b884, hue, 0.18);

        // Night = obsidian vintage Tektronix analog CRT glowing with luminous phosphor bloom!
        let crt_center = wash_tint(0x081712, bg_hue, 0.68, 0.06);
        let crt_edge = wash_tint(0x030907, bg_hue, 0.60, 0.04);
        let crt_bezel = 0x15191d;
        let crt_grid = wash_tint(0x183c30, bg_hue, 0.62, 0.06);
        let crt_trace = hero_tint(0x36fa9c, hue, 0.21);
        let crt_alt = hero_tint(0x44dcff, alt_hue, 0.20);
        let crt_hot = 0xf2fff8;
        let crt_glow = hero_tint(0x1ec878, hue, 0.20);

        let bg_center = mix(day_center, crt_center, n);
        let bg_edge = mix(day_edge, crt_edge, n);
        let bezel = mix(day_bezel, crt_bezel, n);
        let grid = mix(day_grid, crt_grid, n);
        let trace = mix(day_trace, crt_trace, n);
        let trace_alt = mix(day_alt, crt_alt, n);
        let trace_hot = mix(day_hot, crt_hot, n);
        let glow = mix(day_glow, crt_glow, n);
        let bar = mix(day_alt, crt_glow, n);
        let led = mix(0xf05d28, 0xffbe4a, n);

        Pal {
            bg_center: apply_tints(bg_center, s, b, mix(0x9a9c9e, 0x16181c, n), 0.72, 0.66),
            bg_edge: apply_tints(bg_edge, s, b, mix(0x7c7e82, 0x0a0c0f, n), 0.72, 0.68),
            bezel: apply_tints(bezel, s, b, 0x34363a, 0.55, 0.55),
            grid: apply_tints(grid, s, b, mix(0x7e8084, 0x2a2d32, n), 0.68, 0.62),
            trace: apply_tints(trace, s, b, mix(0x4b4e52, 0xa2a8ad, n), 0.68, 0.85),
            trace_alt: apply_tints(trace_alt, s, b, mix(0x5c6066, 0x868c92, n), 0.68, 0.85),
            trace_hot: apply_tints(trace_hot, s, b, mix(0x323438, 0xd4d8dc, n), 0.55, 0.55),
            glow: apply_tints(glow, s, b, mix(0x888c90, 0x62666c, n), 0.70, 0.85),
            bar: apply_tints(bar, s, b, mix(0x6e7278, 0x5c6268, n), 0.70, 0.82),
            led,
        }
    }

    /// Evaluate stereo waveform sample in `-1.0..=1.0` for normalized `u` (0..1).
    fn wave_sample(&self, u: f64, work: f64, channel_b: bool, t: f64) -> f64 {
        let breath = (u * TAU + t * 0.045 + self.seed).sin() * 0.06;
        if self.amp < 0.02 {
            return breath;
        }
        // Blue tint = cold rigid high-frequency carrier lock!
        let freq = lerp(1.0, 2.5, work)
            * if self.k_blue > 0.2 {
                1.0 + self.k_blue * 2.4
            } else {
                1.0
            };
        let ch_shift = if channel_b { 1.35 + work * 0.9 } else { 0.0 };
        let base = (u * TAU * freq + self.phase + ch_shift).sin();
        let over2 = (u * TAU * (freq * 2.0 + 1.0) - self.phase * 1.4 + ch_shift).sin()
            * smoothstep(0.18, 0.72, work)
            * 0.42;
        let over3 =
            (u * TAU * (freq * 3.0) + self.phase * 2.1).sin() * smoothstep(0.50, 1.0, work) * 0.28;
        let carrier = if self.k_blue > 0.35 {
            // Crisp locked square-ish harmonic bevel
            let sq = if base >= 0.0 { 0.85 } else { -0.85 };
            lerp(
                base + over2 + over3,
                sq * 0.72 + base * 0.28,
                self.k_blue * 0.65,
            )
        } else {
            (base + over2 + over3) * 0.78
        };
        // Analog tape hiss static jitter collapsing amplitude under Smoke!
        let collapse = 1.0 - self.k_smoke * 0.55;
        let hiss = if self.k_smoke > 0.08 {
            (hash1((u * 90.0).floor() + t * 19.3 + if channel_b { 7.0 } else { 0.0 }) - 0.5)
                * 1.45
                * self.k_smoke
        } else {
            0.0
        };
        (carrier * self.amp * collapse + hiss + breath * (1.0 - self.amp)).clamp(-1.0, 1.0)
    }

    /// Evaluate 3D Lissajous / tumbling torus-knot point projected to `(-1..1, -1..1, depth)`.
    fn knot_point(&self, theta: f64, work: f64, twin: bool) -> (f64, f64, f64) {
        let ph = self.phase + if twin { 1.57 } else { 0.0 };
        if work < 0.55 {
            // Smooth 2D -> braided Lissajous ellipse (1:2 -> 2:3 -> 3:4)
            let ky = if work < 0.28 { 2.0 } else { 3.0 };
            let kx = if work < 0.28 { 1.0 } else { 2.0 };
            let x = (theta * kx + ph * 0.5).sin();
            let y = (theta * ky + ph * 0.85).sin();
            (x, y, 0.0)
        } else {
            // Slowly tumbling 3D torus knot (p=3, q=5)!
            let p_k = if twin { 2.0 } else { 3.0 };
            let q_k = if twin {
                5.0
            } else {
                4.0 + if work > 0.85 { 1.0 } else { 0.0 }
            };
            let r_tube = 0.36 + 0.08 * (ph * 0.4).sin();
            let r = 0.64 + r_tube * (q_k * theta + ph * 0.45).cos();
            let x0 = r * (p_k * theta).cos();
            let y0 = r * (p_k * theta).sin();
            let z0 = r_tube * (q_k * theta + ph * 0.45).sin();

            // Rotate yaw & pitch
            let cy = self.knot_yaw.cos();
            let sy = self.knot_yaw.sin();
            let x1 = x0 * cy - z0 * sy;
            let z1 = x0 * sy + z0 * cy;

            let cp = self.knot_pitch.cos();
            let sp = self.knot_pitch.sin();
            let y2 = y0 * cp - z1 * sp;
            let z2 = y0 * sp + z1 * cp;

            let persp = 1.0 / (1.85 - z2 * 0.48);
            (
                (x1 * persp * 1.45).clamp(-1.0, 1.0),
                (y2 * persp * 1.45).clamp(-1.0, 1.0),
                z2,
            )
        }
    }

    fn draw_glass_and_afterglow(&self, p: &mut Painter, d: &PixelDials, pal: &Pal) {
        let wf = p.w.max(1) as f64;
        let hf = p.h.max(1) as f64;
        let crt = d.night > 0.45;
        let glow_strength = lerp(0.42, 0.72, d.night);

        for y in 0..p.h {
            let ny = (y as f64 + 0.5) / hf * 2.0 - 1.0;
            for x in 0..p.w {
                let nx = (x as f64 + 0.5) / wf * 2.0 - 1.0;
                let dist2 = (nx * nx * 0.55 + ny * ny * 0.75).min(1.4);
                let is_bezel =
                    (p.w >= 24 && p.h >= 12) && (x == 0 || x == p.w - 1 || y == 0 || y == p.h - 1);
                let bg = if is_bezel {
                    pal.bezel
                } else {
                    mix(pal.bg_center, pal.bg_edge, clamp01(dist2 * 0.72))
                };
                p.set(x as f64, y as f64, bg, false);

                if !is_bezel {
                    let ag = self.afterglow.get(y * p.w + x).copied().unwrap_or(0.0) as f64;
                    if ag > 0.03 {
                        if crt {
                            add_px(p, x as f64, y as f64, pal.glow, ag * glow_strength);
                        } else {
                            blend_px(p, x as f64, y as f64, pal.glow, ag * 0.36, false);
                        }
                    }
                }
            }
        }
    }

    fn draw_trigger_led(&self, p: &mut Painter, d: &PixelDials, pal: &Pal, work: f64) {
        let lx = if p.w >= 24 && p.h >= 12 { 2.0 } else { 1.0 };
        let ly = p.h.saturating_sub(if p.h >= 12 { 2 } else { 1 }) as f64;
        let breath = if self.ps.dials.at_rest() {
            0.55 + 0.35 * (d.t * 0.07 + self.seed).sin()
        } else {
            0.85 + 0.15 * (d.t * 0.35).sin()
        };
        let col = mix(pal.bg_edge, pal.led, breath);
        p.lamp(lx, ly, col);
        if work > 0.75 && p.w >= 20 {
            let sync = if ((d.t as usize) / 4) % 2 == 0 {
                pal.trace
            } else {
                pal.grid
            };
            p.set(lx + 2.0, ly, sync, true);
        }
    }

    fn draw_lissajous(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        pal: &Pal,
        cx_dot: f64,
        cy_dot: f64,
        r_dot: f64,
        work: f64,
    ) {
        // Subtle outer circular graticule ring
        if r_dot >= 3.5 {
            dot_ring(p, cx_dot, cy_dot, r_dot, pal.grid);
        }

        if self.amp < 0.03 {
            // Calm breathing center resting dot inside X-Y scope!
            let b = 0.7 + 0.3 * (d.t * 0.06).sin();
            soft_orb(
                p,
                cx_dot,
                cy_dot * 0.5,
                1.4 * b,
                pal.glow,
                lerp(0.22, 0.45, d.night),
                d.night > 0.4,
            );
            p.dot(cx_dot, cy_dot, pal.trace);
            return;
        }

        let rad = r_dot * (0.28 + 0.68 * self.amp) * (1.0 - self.k_smoke * 0.42);
        let samples = (rad * 12.0).clamp(36.0, 120.0) as usize;
        let jitter = self.k_smoke * 1.1;

        // Twin interweaving Lissajous orbit at peak (level ~9-10)!
        if work > 0.78 {
            let mut prev: Option<(f64, f64)> = None;
            for i in 0..=samples {
                let th = (i as f64 / samples as f64) * TAU;
                let (kx, ky, _) = self.knot_point(th, work, true);
                let sx = cx_dot + kx * rad * 0.88;
                let sy = cy_dot + ky * rad * 0.88;
                if let Some((px, py)) = prev {
                    dot_line(p, px, py, sx, sy, pal.trace_alt);
                }
                prev = Some((sx, sy));
            }
        }

        // Primary 3D tumbling torus knot / braided Lissajous curve
        let mut prev: Option<(f64, f64)> = None;
        for i in 0..=samples {
            let th = (i as f64 / samples as f64) * TAU;
            let (kx, ky, kz) = self.knot_point(th, work, false);
            let jx = if jitter > 0.05 {
                (hash1(i as f64 * 13.0 + d.t * 7.0) - 0.5) * jitter
            } else {
                0.0
            };
            let jy = if jitter > 0.05 {
                (hash1(i as f64 * 29.0 + d.t * 9.0) - 0.5) * jitter
            } else {
                0.0
            };
            let sx = cx_dot + kx * rad + jx;
            let sy = cy_dot + ky * rad + jy;
            let col = if kz > 0.22 {
                mix(pal.trace, pal.trace_hot, 0.55)
            } else if kz < -0.22 {
                mix(pal.trace, pal.bg_center, 0.35)
            } else {
                pal.trace
            };
            if let Some((px, py)) = prev {
                dot_line(p, px, py, sx, sy, col);
            }
            prev = Some((sx, sy));
        }

        // White-hot crossover node glints at high work (level 8-10)!
        if work > 0.65 && self.k_smoke < 0.5 {
            let nodes = if work > 0.88 { 4 } else { 2 };
            for n_i in 0..nodes {
                let th = (n_i as f64 / nodes as f64) * TAU + self.phase * 0.25;
                let (kx, ky, _) = self.knot_point(th, work, false);
                let nx = cx_dot + kx * rad * 0.55;
                let ny = cy_dot + ky * rad * 0.55;
                soft_orb(
                    p,
                    nx,
                    ny * 0.5,
                    1.8 + work * 0.8,
                    pal.trace_hot,
                    lerp(0.28, 0.58, d.night),
                    d.night > 0.4,
                );
                p.dot(nx, ny, pal.trace_hot);
            }
        }
    }

    fn draw_companion_harmonics(
        &self,
        p: &mut Painter,
        d: &PixelDials,
        x0: f64,
        x1: f64,
        mid_dy: f64,
        amp_dy: f64,
    ) {
        let span = (x1 - x0).max(2.0);
        let steps = span.floor() as usize;
        for m in &self.crew.mates {
            if m.here <= 0.05 {
                continue;
            }
            let mc = companion_color(m.slot, m.seed);
            let damp = if finished(Some(m)) {
                m.here * m.here
            } else {
                m.here
            };
            let m_amp = if resting(Some(m)) {
                amp_dy * 0.14 * damp
            } else {
                amp_dy * (0.28 + m.busy * 0.34) * damp
            };
            let freq = 1.5 + m.slot as f64 * 0.85;
            let spd = if resting(Some(m)) {
                0.03
            } else {
                0.14 + m.busy * 0.18
            };
            // Thin dotted independent sub-oscillator harmonic trace!
            for i in (0..=steps).step_by(2) {
                let u = i as f64 / steps.max(1) as f64;
                let mut v = (u * TAU * freq + d.t * spd + m.seed * 12.0).sin() * m_amp;
                if failed(Some(m)) {
                    v += (hash1(i as f64 * 7.0 + d.t * 17.0) - 0.5) * amp_dy * 0.7;
                }
                let col = if failed(Some(m)) { 0x6e7278 } else { mc };
                p.dot(x0 + i as f64, mid_dy + v, col);
            }
            // Crisp blinking sync pip at the left axis when waiting!
            if m.waiting && beckon(m, d.t) {
                let py = (mid_dy * 0.5 + (m.slot as f64 - 1.5) * 0.8)
                    .clamp(1.0, p.h.saturating_sub(2).max(1) as f64);
                p.lamp(x0 + 1.0, py, 0xffe878);
            }
        }
    }

    fn render_band(&self, p: &mut Painter, d: &PixelDials, pal: &Pal, work: f64) {
        let dw = p.dw as f64;
        let dh = p.dh as f64;
        let pad = if p.w >= 24 && p.h >= 12 { 2.0 } else { 1.0 };
        let split = p.w >= 26;
        let wave_x0 = pad;
        let wave_x1 = if split { (dw * 0.62).floor() } else { dw - pad };
        let mid_dy = dh * 0.5;
        let max_amp = (dh * 0.36).max(2.0);

        // 1. Hairline reticle graticule ticks (drawn first so traces win dot_color!)
        let tick_step = if p.w >= 48 { 8 } else { 5 };
        let mut gx = wave_x0;
        while gx <= wave_x1 {
            p.dot(gx, mid_dy, pal.grid);
            if p.h >= 10 {
                p.dot(gx, dh * 0.25, pal.grid);
                p.dot(gx, dh * 0.75, pal.grid);
            }
            gx += tick_step as f64;
        }
        if split {
            let div_x = wave_x1 + 1.0;
            for gy in (pad as usize * 2)..(p.dh.saturating_sub(pad as usize * 2)) {
                if gy % 2 == 0 {
                    p.dot(div_x, gy as f64, pal.grid);
                }
            }
        }

        // 2. Subtle rising harmonic spectrum floor bar along bottom at higher work!
        if work > 0.32 && p.h >= 8 {
            let bar_base = p.h.saturating_sub(if p.h >= 12 { 2 } else { 1 }) as f64;
            let n_bars = ((wave_x1 - wave_x0) / 2.0).floor().clamp(3.0, 28.0) as usize;
            let vis = smoothstep(0.32, 0.9, work) * (1.0 - self.k_smoke * 0.55);
            for b_i in 0..n_bars {
                let u = (b_i as f64 + 0.5) / n_bars as f64;
                let e = (0.5 + 0.5 * (u * 10.0 + self.phase * 1.1).sin())
                    * (1.0 - (u - 0.5).abs() * 0.9)
                    * vis;
                let bh = (e * if p.h >= 16 { 4.0 } else { 2.0 }).max(0.0);
                let bx = wave_x0 + b_i as f64 * 2.0;
                for dy in 0..(bh.ceil() as usize) {
                    blend_px(
                        p,
                        bx,
                        bar_base - dy as f64,
                        pal.bar,
                        0.28 + 0.25 * d.night,
                        false,
                    );
                }
            }
        }

        // 3. Companion sub-oscillator dotted harmonic traces
        self.draw_companion_harmonics(p, d, wave_x0, wave_x1, mid_dy, max_amp);

        // 4. Sweeping stereo waveform trace (primary + braided secondary overtone!)
        let steps = (wave_x1 - wave_x0).floor().max(2.0) as usize;
        if work > 0.28 && self.amp > 0.15 {
            let mut prev_b: Option<(f64, f64)> = None;
            for i in 0..=steps {
                let u = i as f64 / steps as f64;
                let x = wave_x0 + i as f64;
                let y = mid_dy - self.wave_sample(u, work, true, d.t) * max_amp * 0.85;
                if let Some((px, py)) = prev_b {
                    dot_line(p, px, py, x, y, pal.trace_alt);
                }
                prev_b = Some((x, y));
            }
        }
        let mut prev_a: Option<(f64, f64)> = None;
        for i in 0..=steps {
            let u = i as f64 / steps as f64;
            let x = wave_x0 + i as f64;
            let s_val = self.wave_sample(u, work, false, d.t);
            let y = mid_dy - s_val * max_amp;
            let col = if work > 0.82 && s_val.abs() > 0.72 {
                pal.trace_hot
            } else {
                pal.trace
            };
            if let Some((px, py)) = prev_a {
                dot_line(p, px, py, x, y, col);
            }
            prev_a = Some((x, y));
        }

        // Faint analog static dust specks under Smoke tape hiss
        if self.k_smoke > 0.18 {
            let n_static = (self.k_smoke * 18.0) as usize;
            for i in 0..n_static {
                let sx = hash1(i as f64 * 43.0 + d.t * 13.0) * dw;
                let sy = hash1(i as f64 * 71.0 + d.t * 17.0) * dh;
                p.dot(sx, sy, pal.grid);
            }
        }

        // 5. Right-side square X-Y Lissajous phase scope (or centered mini ring on tiny 6x3!)
        if split {
            let scope_x0 = wave_x1 + 2.0;
            let scope_w = (dw - pad - scope_x0).max(4.0);
            let scope_h = (dh - pad * 4.0).max(4.0);
            let cx = scope_x0 + scope_w * 0.5;
            let cy = dh * 0.5;
            let r = (scope_w.min(scope_h) * 0.44).max(2.0);
            self.draw_lissajous(p, d, pal, cx, cy, r, work);
        } else if work > 0.35 {
            self.draw_lissajous(p, d, pal, dw * 0.5, dh * 0.5, (dh * 0.34).max(2.0), work);
        }

        // 6. Corner trigger LED (exempt from sepia waiting!)
        self.draw_trigger_led(p, d, pal, work);
    }

    fn render_tall(&self, p: &mut Painter, d: &PixelDials, pal: &Pal, work: f64) {
        let dw = p.dw as f64;
        let dh = p.dh as f64;
        let pad = 2.0;

        // 1. Upper half: dramatic rotating 3D torus attractor / twin Lissajous orb!
        let dial_cy = dh * 0.28;
        let dial_r = ((dw - pad * 2.0).min(dh * 0.44) * 0.44).max(4.0);
        // Crosshair ticks behind dial
        for i in -3..=3 {
            let f = i as f64 / 3.0;
            p.dot(dw * 0.5 + f * dial_r, dial_cy, pal.grid);
            p.dot(dw * 0.5, dial_cy + f * dial_r, pal.grid);
        }
        self.draw_lissajous(p, d, pal, dw * 0.5, dial_cy, dial_r, work);

        // Horizontal divider line between torus scope and waterfall spectrogram
        let div_y = (dh * 0.53).round();
        for x in (pad as usize)..(p.dw.saturating_sub(pad as usize)) {
            if x % 2 == 0 {
                p.dot(x as f64, div_y, pal.grid);
            }
        }

        // 2. Lower half: stacked 3D waterfall spectrogram scrolling downward!
        let wf_top = div_y + 4.0;
        let wf_bot = dh - 5.0;
        let wf_h = (wf_bot - wf_top).max(8.0);
        let row_step = wf_h / SPEC_ROWS as f64;
        let x0 = pad + 1.0;
        let x1 = (dw - pad - 1.0).max(x0 + 2.0);
        let ridge_h = (row_step * 2.2).min(12.0);

        for r in 0..SPEC_ROWS {
            let idx = (self.spec_head + SPEC_ROWS - r) % SPEC_ROWS;
            let row = &self.spec[idx];
            let base_y = wf_top + (r as f64 + 0.5) * row_step;
            let depth_k = r as f64 / (SPEC_ROWS.saturating_sub(1).max(1) as f64);
            let r_col = if r == 0 && work > 0.7 {
                pal.trace_hot
            } else if r % 3 == 0 {
                mix(pal.trace_alt, pal.grid, depth_k * 0.65)
            } else {
                mix(pal.trace, pal.grid, depth_k * 0.72)
            };
            let mut prev: Option<(f64, f64)> = None;
            for (b_i, &sample) in row.iter().enumerate() {
                let u = b_i as f64 / (SPEC_BINS - 1) as f64;
                let sx = lerp(x0, x1, u);
                let sy = (base_y - sample as f64 * ridge_h).max(div_y + 1.0);
                if let Some((px, py)) = prev {
                    dot_line(p, px, py, sx, sy, r_col);
                }
                prev = Some((sx, sy));
            }
        }

        // Companion harmonic traces overlaid near the divider
        self.draw_companion_harmonics(p, d, x0, x1, div_y, 4.0);
        self.draw_trigger_led(p, d, pal, work);
    }

    fn render(&self, p: &mut Painter, d: &PixelDials) {
        let work = work_factor(&self.ps.dials, d.level);
        let pal = self.palette(d);
        self.draw_glass_and_afterglow(p, d, &pal);
        if d.tall {
            self.render_tall(p, d, &pal, work);
        } else {
            self.render_band(p, d, &pal, work);
        }
    }
}

impl Scene for Synth {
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
        let work = work_factor(&self.ps.dials, d.level);
        self.crew
            .update(&self.ps.dials.agents, self.ps.dials.coverage_boost);
        self.k_smoke = ease_tint(self.k_smoke, d.tint == Tint::Smoke);
        self.k_blue = ease_tint(self.k_blue, d.tint == Tint::Blue);

        let rest = self.ps.dials.at_rest();
        let target_amp = if rest { 0.0 } else { 0.25 + work * 0.75 };
        self.amp = approach(self.amp, target_amp, if rest { 0.08 } else { 0.07 });

        if rest {
            self.phase = (self.phase + 0.015) % TAU;
            self.knot_yaw = (self.knot_yaw + 0.005) % TAU;
        } else {
            self.phase = (self.phase + 0.09 + work * 0.24) % TAU;
            self.knot_yaw = (self.knot_yaw + 0.024 + work * 0.055) % TAU;
            self.knot_pitch = 0.45 + (d.t * 0.022).sin() * (0.35 + work * 0.35);
        }

        // Decay multi-frame phosphor afterglow buffer smoothly
        let decay = (if rest { 0.74 } else { 0.80 + work * 0.09 }) as f32;
        for px in &mut self.afterglow {
            *px *= decay;
            if *px < 0.01 {
                *px = 0.0;
            }
        }

        // Stamp fresh trace coordinates into scalar afterglow buffer (accent-agnostic!)
        let wf = w as f64;
        let hf = h as f64;
        if w > 0 && h > 0 {
            if d.tall {
                let cx = wf * 0.5;
                let cy = hf * 0.28;
                let rx = ((wf - 4.0).min(hf * 0.88) * 0.42).max(2.0) * (0.28 + 0.68 * self.amp);
                let ry = rx * 0.5;
                for i in 0..40 {
                    let th = (i as f64 / 40.0) * TAU;
                    let (kx, ky, _) = self.knot_point(th, work, false);
                    self.stamp_glow(cx + kx * rx, cy + ky * ry, if rest { 0.22 } else { 0.75 });
                }
            } else {
                let pad = if w >= 24 && h >= 12 { 2.0 } else { 1.0 };
                let split = w >= 26;
                let wx1 = if split { (wf * 0.62).floor() } else { wf - pad };
                let mid_y = hf * 0.5;
                let max_ay = (hf * 0.36).max(1.0);
                let steps = (wx1 - pad).floor().max(2.0) as usize;
                for i in 0..=steps {
                    let u = i as f64 / steps as f64;
                    let s_val = self.wave_sample(u, work, false, d.t);
                    self.stamp_glow(
                        pad + i as f64,
                        mid_y - s_val * max_ay,
                        if rest { 0.28 } else { 0.70 },
                    );
                }
                if split && self.amp > 0.05 {
                    let sx0 = wx1 + 2.0;
                    let sw = (wf - pad - sx0).max(4.0);
                    let sh = (hf * 2.0 - pad * 4.0).max(4.0);
                    let r_dot = (sw.min(sh) * 0.44).max(2.0) * (0.28 + 0.68 * self.amp);
                    let cx = sx0 + sw * 0.5;
                    for i in 0..32 {
                        let th = (i as f64 / 32.0) * TAU;
                        let (kx, ky, _) = self.knot_point(th, work, false);
                        self.stamp_glow(cx + kx * r_dot, mid_y + ky * r_dot * 0.5, 0.78);
                    }
                }
            }
        }

        // Advance tall-mode 3D waterfall spectrogram every 3 ticks
        if (d.t as usize) % 3 == 0 {
            self.spec_head = (self.spec_head + 1) % SPEC_ROWS;
            let mut slice = [0.0f32; SPEC_BINS];
            for (b_i, val) in slice.iter_mut().enumerate() {
                let u = b_i as f64 / (SPEC_BINS - 1) as f64;
                if rest {
                    *val = (0.04 + 0.03 * (u * TAU + d.t * 0.05).sin()) as f32;
                } else {
                    let env = (1.0 - (u * 2.0 - 1.0).powi(2)).max(0.0);
                    let p1 = (-(u - (0.35 + 0.15 * (self.phase * 0.4).sin())).powi(2) * 38.0).exp();
                    let p2 = (-(u - (0.68 + 0.14 * (self.phase * 0.6).cos())).powi(2) * 44.0).exp();
                    let ripple = 0.25 + 0.25 * (u * 14.0 + self.phase * 1.4).sin();
                    let hiss = if self.k_smoke > 0.1 {
                        hash1(b_i as f64 * 19.0 + d.t * 11.0) * 0.35 * self.k_smoke
                    } else {
                        0.0
                    };
                    *val = clamp01((p1 * 0.75 + p2 * 0.65 + ripple * env * 0.45) * self.amp + hiss)
                        as f32;
                }
            }
            self.spec[self.spec_head] = slice;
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
