//! Metro: an atmospheric tiled underground subway station & arched tunnel where
//! every session is its own color-coded transit line. Empty quiet platform at idle;
//! sweeping headlights, dual express lines, and third-rail sparks at peak;
//! moody golden-window "owl service" at night; multi-level Tokyo/London cutaway when tall.

use std::f64::consts::TAU;

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, finished, resting, Crew};
use crate::flow::night::{NIGHT_HORIZON, NIGHT_ZENITH};
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, clamp01, mix, noise1, smoothstep};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, blend_px, companion_color, custom_def, dot_line,
    draw_night_sky, ease_tint, hero_tint, lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("metro", 228.0, |seed| Box::new(Metro::new(seed)));

#[derive(Clone, Debug)]
struct Spark {
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    life: f64,
    blue_arc: bool,
}

#[derive(Debug)]
struct Metro {
    ps: PixelScene,
    seed: f64,
    rng: Rng,
    crew: Crew,
    /// Ambient glint & signal ticker phase.
    amb_t: f64,
    /// Primary train normalized loop position (-0.45..1.45).
    train_a: f64,
    /// Counter-running express train normalized loop position.
    train_b: f64,
    /// Active transit throttle (0..1) eased smoothly for pull-ins and idle parking.
    throttle: f64,
    /// Escalator step scroll (used in tall cutaway).
    esc_t: f64,
    k_smoke: f64,
    k_blue: f64,
    sparks: Vec<Spark>,
}

struct Pal {
    sky_top: u32,
    sky_bot: u32,
    ceiling: u32,
    tile_hi: u32,
    tile_lo: u32,
    mortar: u32,
    line: u32,
    line_hi: u32,
    tunnel: u32,
    tunnel_arch: u32,
    rail: u32,
    rail_gleam: u32,
    platform: u32,
    tactile: u32,
    car_hi: u32,
    car_mid: u32,
    car_dark: u32,
    window: u32,
    headlight: u32,
    taillight: u32,
    lamp_ceil: u32,
    signal: u32,
    spark: u32,
    arc_blue: u32,
    haze: u32,
}

impl Metro {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 67.0 + 11.0),
            crew: Crew::new(4, 26.0, 32.0),
            amb_t: seed * 1.9,
            train_a: -0.35,
            train_b: 1.25,
            throttle: 0.0,
            esc_t: 0.0,
            k_smoke: 0.0,
            k_blue: 0.0,
            sparks: Vec::new(),
        }
    }

    fn palette(&self, d: &PixelDials, work: f64) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let tile_hue = hue.map(|h| shift_hue(h, 24.0));
        let wall_hue = hue.map(|h| shift_hue(h, -30.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;

        let sky_top = mix(wash_tint(0x6b9ed4, tile_hue, 0.58, 0.09), NIGHT_ZENITH, n);
        let sky_bot = mix(wash_tint(0xc4d8ec, tile_hue, 0.52, 0.08), NIGHT_HORIZON, n);

        // Day bright tiled transit station -> Night moody slate "owl service"
        let tile_hi = mix(
            wash_tint(0xcfd8e2, tile_hue, 0.62, 0.09),
            wash_tint(0x283346, tile_hue, 0.62, 0.08),
            n,
        );
        let tile_lo = mix(
            wash_tint(0xadb9c8, tile_hue, 0.64, 0.09),
            wash_tint(0x1b2333, tile_hue, 0.62, 0.07),
            n,
        );
        let mortar = mix(
            wash_tint(0x8390a0, wall_hue, 0.56, 0.07),
            wash_tint(0x111722, wall_hue, 0.55, 0.05),
            n,
        );
        let ceiling = mix(
            wash_tint(0x3a4350, wall_hue, 0.58, 0.07),
            0x0b0f18,
            n * 0.85,
        );
        let tunnel = mix(wash_tint(0x161d29, wall_hue, 0.50, 0.06), 0x05080f, n * 0.8);
        let tunnel_arch = mix(
            wash_tint(0x4c5868, wall_hue, 0.56, 0.07),
            0x182130,
            n * 0.78,
        );
        let platform = mix(
            wash_tint(0x687280, wall_hue, 0.56, 0.07),
            0x1a202c,
            n * 0.78,
        );

        // Signature color-coded transit line mosaic & car livery stripe!
        let line_base = hero_tint(0x2668eb, hue, 0.21);
        let line = mix(line_base, mix(line_base, 0x0d1528, 0.25), n);
        let line_hi = mix(line_base, 0xffffff, 0.34 * (1.0 - n * 0.35));

        let car_hi = mix(0xdde4ec, 0x5c6a80, n * 0.68);
        let car_mid = mix(0x9ca8b8, 0x384354, n * 0.72);
        let car_dark = mix(0x4f5866, 0x1a212e, n * 0.75);

        let signal = if s > 0.35 {
            0xff3b30
        } else if work > 0.06 {
            0x3ef07a
        } else {
            0xffb838
        };

        let at = |c: u32, sa: f64, ba: f64| apply_tints(c, s, b, 0x5a5650, sa, ba);
        Pal {
            sky_top: at(sky_top, 0.75, 0.65),
            sky_bot: at(sky_bot, 0.75, 0.65),
            ceiling: at(ceiling, 0.72, 0.78),
            tile_hi: at(tile_hi, 0.74, 0.78),
            tile_lo: at(tile_lo, 0.74, 0.80),
            mortar: at(mortar, 0.74, 0.80),
            line: at(line, 0.52, 0.52),
            line_hi: at(line_hi, 0.50, 0.50),
            tunnel: at(tunnel, 0.68, 0.82),
            tunnel_arch: at(tunnel_arch, 0.72, 0.78),
            rail: at(mix(0x788494, 0x3b485c, n * 0.65), 0.70, 0.75),
            rail_gleam: at(mix(0xeef6ff, 0x9ec8f0, n * 0.4), 0.60, 0.55),
            platform: at(platform, 0.72, 0.78),
            tactile: at(mix(0xebc434, 0x8a7222, n * 0.62), 0.62, 0.68),
            car_hi: at(car_hi, 0.62, 0.72),
            car_mid: at(car_mid, 0.64, 0.74),
            car_dark: at(car_dark, 0.64, 0.74),
            window: mix(0xfff4d2, 0xffcf60, n),
            headlight: if b > 0.25 {
                mix(0xffffff, 0x8cecff, b)
            } else {
                0xfffbe6
            },
            taillight: 0xff3b3b,
            lamp_ceil: mix(0xfff6dc, 0xffd584, n * 0.75),
            signal,
            spark: 0xffe985,
            arc_blue: 0x62f2ff,
            haze: mix(0x6e6960, 0x2a2c32, n * 0.6),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_train(
        &self,
        p: &mut Painter,
        pal: &Pal,
        pos_norm: f64,
        dir: f64,
        rail_y: f64,
        car_h: f64,
        cars: usize,
        car_len: f64,
        min_x: f64,
        max_x: f64,
        work: f64,
        night: f64,
        foreground: bool,
    ) {
        let span = (max_x - min_x).max(4.0);
        let total_len = cars as f64 * (car_len + 0.9);
        let lead_x = if dir > 0.0 {
            min_x - 2.0 + pos_norm * (span + total_len + 4.0)
        } else {
            max_x + 2.0 - (1.0 - pos_norm) * (span + total_len + 4.0)
        };
        let top_y = (rail_y - car_h).max(0.0);

        // Twin bright headlight flare blooming ahead of the nose into the dark tunnel
        let beam_len = (span * lerp(0.18, 0.36, work)).clamp(3.0, 22.0);
        let bx_start = lead_x;
        let steps = beam_len.ceil() as usize;
        for i in 0..steps {
            let tf = i as f64 / steps.max(1) as f64;
            let bx = bx_start + dir * i as f64;
            if bx < min_x || bx > max_x {
                continue;
            }
            let spread = 0.5 + tf * (car_h * 0.55);
            let a =
                (1.0 - tf).powf(1.5) * lerp(0.32, 0.58, night) * if foreground { 1.0 } else { 0.6 };
            let y0 = (rail_y - car_h * 0.5 - spread).floor().max(0.0) as usize;
            let y1 = ((rail_y - car_h * 0.5 + spread).ceil() as usize).min(p.h);
            for y in y0..y1 {
                add_px(p, bx, y as f64, pal.headlight, a);
            }
        }

        // Draw coupled sleek stainless cars with line-color stripe & glowing windows
        let blur = smoothstep(0.68, 1.0, work);
        for c in 0..cars {
            let car_head = lead_x - dir * (c as f64 * (car_len + 0.9));
            let x_lo = car_head.min(car_head - dir * car_len);
            let x_hi = car_head.max(car_head - dir * car_len);
            if x_hi < min_x || x_lo > max_x {
                continue;
            }
            let ix0 = x_lo.floor().max(min_x) as usize;
            let ix1 = (x_hi.ceil().min(max_x) as usize).min(p.w);
            let iy0 = top_y.floor().max(0.0) as usize;
            let iy1 = (rail_y.ceil() as usize).min(p.h);
            let stripe_y = (rail_y - 1.0).floor().max(top_y) as usize;
            let win_y = (top_y + (car_h * 0.38).floor())
                .min(rail_y - 1.0)
                .max(top_y) as usize;

            for y in iy0..iy1 {
                for x in ix0..ix1 {
                    let fx = x as f64;
                    let local_x = (fx - x_lo).floor() as i32;
                    let is_win = y == win_y
                        && local_x > 0
                        && local_x < (car_len as i32 - 1)
                        && (local_x % 3 != 0 || blur > 0.55);
                    if is_win {
                        let wc = if foreground {
                            pal.window
                        } else {
                            mix(pal.tunnel, pal.window, 0.72)
                        };
                        if foreground && night > 0.25 && local_x % 2 == 1 {
                            p.lamp(fx, y as f64, wc);
                        } else {
                            p.set(fx, y as f64, wc, true);
                        }
                        // Warm owl-service window spill onto tracks below
                        if night > 0.25 && foreground {
                            add_px(p, fx, rail_y + 0.4, pal.window, night * 0.22);
                        }
                    } else if y == stripe_y {
                        p.set(
                            fx,
                            y as f64,
                            if foreground { pal.line_hi } else { pal.line },
                            true,
                        );
                    } else if y == iy0 {
                        p.set(fx, y as f64, pal.car_hi, true);
                    } else if y + 1 == iy1 {
                        p.set(fx, y as f64, pal.car_dark, true);
                    } else {
                        p.set(fx, y as f64, pal.car_mid, true);
                    }
                }
            }

            // Nose twin white headlights & tail red markers
            if c == 0 && lead_x >= min_x && lead_x <= max_x {
                p.lamp(lead_x, (rail_y - 0.8).max(top_y), pal.headlight);
            }
            if c + 1 == cars {
                let tail_x = car_head - dir * car_len;
                if tail_x >= min_x && tail_x <= max_x {
                    p.lamp(tail_x, (rail_y - 0.8).max(top_y), pal.taillight);
                }
            }
        }

        // Rush-hour speed streak braille lines at high intensity
        if blur > 0.12 {
            let streak_y = (top_y + car_h * 0.5) * 2.0;
            for i in 0..5 {
                let sx = lead_x - dir * (total_len + 1.0 + i as f64 * 2.4);
                if sx >= min_x && sx <= max_x {
                    p.dot(sx, streak_y + (i % 2) as f64, pal.rail_gleam);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_station_band(
        &self,
        p: &mut Painter,
        pal: &Pal,
        y_top: usize,
        y_bot: usize,
        work: f64,
        d: &PixelDials,
        dual_track: bool,
        show_companions: bool,
        dir_primary: f64,
    ) {
        let band_h = y_bot.saturating_sub(y_top);
        if band_h < 3 {
            return;
        }
        let w = p.w as f64;
        let compact = band_h <= 10 || d.columns <= 16;

        let ceil_y = y_top;
        let plat_h = if band_h >= 14 { 2 } else { 1 };
        let plat_y = y_bot.saturating_sub(plat_h);
        let rail_y = plat_y.saturating_sub(1).max(y_top + 2);
        let wall_bot = rail_y;
        let stripe_y = y_top + (wall_bot.saturating_sub(y_top) / 2).max(1);

        let portal_w = if p.w >= 36 {
            4usize
        } else if p.w >= 24 {
            2usize
        } else {
            0usize
        };

        // 1. Tiled station wall + bold transit-line mosaic stripe + recessed ceiling
        for y in y_top..y_bot {
            let fy = y as f64;
            for x in 0..p.w {
                let fx = x as f64;
                let in_portal = x < portal_w || x >= p.w.saturating_sub(portal_w);
                if y == ceil_y {
                    p.set(fx, fy, pal.ceiling, false);
                } else if y >= plat_y {
                    let c = if y == plat_y {
                        if x % 3 == 0 {
                            mix(pal.platform, pal.tactile, 0.72)
                        } else {
                            pal.tactile
                        }
                    } else {
                        pal.platform
                    };
                    p.set(fx, fy, c, false);
                } else if y == rail_y {
                    // Track bed + glinting bare steel rail
                    let gleam_x = ((self.amb_t * 1.4).rem_euclid(w + 10.0)) - 5.0;
                    let gleam = (1.0 - ((fx - gleam_x).abs() / 4.5)).max(0.0);
                    let rc = mix(pal.rail, pal.rail_gleam, gleam * lerp(0.55, 0.9, work));
                    p.set(fx, fy, rc, false);
                } else if in_portal && y > ceil_y {
                    let is_arch = (x == portal_w.saturating_sub(1)
                        || x == p.w.saturating_sub(portal_w))
                        && y == ceil_y + 1;
                    p.set(
                        fx,
                        fy,
                        if is_arch { pal.tunnel_arch } else { pal.tunnel },
                        false,
                    );
                } else if y == stripe_y || (band_h >= 16 && y == stripe_y + 1) {
                    // Iconic color-coded mosaic tile stripe!
                    let checker = ((x / 2 + y) % 2) == 0;
                    p.set(fx, fy, if checker { pal.line_hi } else { pal.line }, false);
                } else {
                    // Subway ceramic tiles with subtle mortar seams
                    let is_mortar = x % 4 == 0 || (band_h >= 12 && (y - y_top) % 3 == 0);
                    let tc = if is_mortar {
                        pal.mortar
                    } else if (x / 4 + y) % 2 == 0 {
                        pal.tile_hi
                    } else {
                        pal.tile_lo
                    };
                    p.set(fx, fy, tc, false);
                }
            }
        }

        // Station dark steel support pillars on wider stations
        if p.w >= 40 && band_h >= 10 {
            for px in ((portal_w + 12)..p.w.saturating_sub(portal_w + 8)).step_by(18) {
                for y in (ceil_y + 1)..rail_y {
                    p.set(px as f64, y as f64, pal.tunnel_arch, false);
                }
            }
        }

        // 2. Recessed warm ceiling strip lights (`p.lamp` — sparser at night for owl service!)
        let lamp_step = if compact { 6 } else { 8 };
        let mut idx = 0usize;
        for lx in (portal_w + 3..p.w.saturating_sub(portal_w + 2)).step_by(lamp_step) {
            let owl_dim = d.night > 0.4 && idx % 2 == 1;
            if !owl_dim {
                p.lamp(lx as f64, ceil_y as f64, pal.lamp_ceil);
                if !compact && lx + 1 < p.w {
                    p.set(lx as f64 + 1.0, ceil_y as f64, pal.lamp_ceil, true);
                }
                // Soft light pool downward onto the tiled wall
                let pool_a = lerp(0.14, 0.24, d.night);
                add_px(p, lx as f64, (ceil_y + 1) as f64, pal.lamp_ceil, pool_a);
            }
            idx += 1;
        }

        // 3. High-voltage third-rail cyan arc wash on Blue tint
        if self.k_blue > 0.12 {
            let pulse = 0.5 + 0.5 * (self.amb_t * 0.9).sin();
            soft_orb(
                p,
                w * (0.25 + 0.5 * (self.amb_t * 0.25).fract()),
                rail_y as f64,
                w * 0.24,
                pal.arc_blue,
                self.k_blue * (0.22 + 0.20 * pulse),
                true,
            );
        }

        // 4. Tunnel block signal lamp (amber at idle, green active, red on Smoke)
        let sig_x = if portal_w > 0 { portal_w as f64 } else { 1.0 };
        let sig_y = (ceil_y + 1).min(rail_y.saturating_sub(1)) as f64;
        p.lamp(sig_x, sig_y, pal.signal);

        // Departure ticker flash dots along wall when busy
        if work > 0.2 && band_h >= 8 {
            let tick_x = (w * 0.5).floor();
            let blink = ((d.t * (0.15 + work * 0.35)) as usize) % 2 == 0;
            if blink {
                p.dot(tick_x, (ceil_y + 1) as f64 * 2.0 + 1.0, pal.line_hi);
                p.dot(tick_x + 2.0, (ceil_y + 1) as f64 * 2.0 + 1.0, pal.lamp_ceil);
            }
        }

        // 5. Trains! Empty quiet tracks at rest; sweeping express lines 2 -> 10
        let car_h = if compact {
            2.0
        } else {
            (band_h as f64 * 0.38).clamp(2.5, 4.5)
        };
        let car_len = if compact {
            5.0
        } else if p.w >= 60 {
            11.0
        } else {
            7.5
        };
        let cars = if p.w >= 64 {
            5
        } else if compact {
            3
        } else {
            4
        };

        if self.throttle > 0.02 {
            // Far counter-running express line for levels 6..10
            if dual_track && work > 0.42 && band_h >= 9 {
                self.draw_train(
                    p,
                    pal,
                    self.train_b,
                    -dir_primary,
                    (rail_y as f64 - 0.8).max((ceil_y + 2) as f64),
                    (car_h - 0.6).max(2.0),
                    cars,
                    car_len * 0.9,
                    0.0,
                    w - 1.0,
                    work,
                    d.night,
                    false,
                );
            }
            // Primary hero express line
            self.draw_train(
                p,
                pal,
                if dir_primary > 0.0 {
                    self.train_a
                } else {
                    self.train_b
                },
                dir_primary,
                rail_y as f64,
                car_h,
                cars,
                car_len,
                0.0,
                w - 1.0,
                work,
                d.night,
                true,
            );
        }

        // Third-rail braille insulator dashes
        let rdy = (rail_y as f64 * 2.0 + 1.0).min(p.dh.saturating_sub(1) as f64);
        for x in (portal_w..p.w.saturating_sub(portal_w)).step_by(3) {
            p.dot(
                x as f64,
                rdy,
                if self.k_blue > 0.3 {
                    pal.arc_blue
                } else {
                    pal.rail
                },
            );
        }

        // 6. Companions (`Crew`): colored shuttle pods / waiting commuter platform markers
        if show_companions {
            let safe_l = (portal_w as f64 + 3.0).min(w * 0.3);
            let safe_r = (w - portal_w as f64 - 4.0).max(safe_l + 2.0);
            for m in &self.crew.mates {
                let cc = companion_color(m.slot, m.seed);
                let rest = resting(Some(m)) || self.ps.dials.at_rest();
                let slot_f = (m.slot as f64 + 0.5) / 4.0;
                let base_x = lerp(safe_l, safe_r, slot_f);
                let glide = if rest {
                    0.0
                } else {
                    (d.t * 0.09 + m.seed * TAU).sin() * ((safe_r - safe_l) * 0.14).min(6.0) * m.busy
                };
                let cx = lerp(w - 1.0, (base_x + glide).clamp(safe_l, safe_r), m.here);
                let cy = plat_y as f64;
                // Distinct shuttle pod / waiting commuter badge on platform edge
                p.set(cx, cy, cc, true);
                if cx + 1.0 < w {
                    p.set(cx + 1.0, cy, mix(cc, 0xffffff, 0.3), true);
                }
                if m.waiting && beckon(m, d.t) {
                    // Open glowing yellow doors blinking!
                    p.lamp(cx, (cy - 1.0).max(ceil_y as f64), 0xffdc4a);
                    p.dot(cx + 1.0, (cy - 1.0).max(0.0) * 2.0, 0xffdc4a);
                } else if !rest && cy >= 1.0 {
                    p.dot(cx, (cy - 0.6) * 2.0, pal.window);
                }
                if finished(Some(m)) {
                    p.dot(cx + 1.0, (cy - 0.8).max(0.0) * 2.0, 0x3ef07a);
                }
                if failed(Some(m)) {
                    p.dot(cx, (cy - 1.4).max(0.0) * 2.0, pal.haze);
                    p.lamp(cx, cy, pal.taillight);
                }
            }
        }
    }

    fn render_tall(&self, p: &mut Painter, pal: &Pal, work: f64, d: &PixelDials) {
        let w = p.w as f64;
        let h = p.h;
        // Multi-level Tokyo/London cutaway:
        // 1) Street curb & vintage entrance lamp
        // 2) Diagonal escalator shaft
        // 3) Ticket concourse mezzanine
        // 4) Upper eastbound deep-bore tube tunnel
        // 5) Lower westbound deep-bore tube tunnel
        let street_y = (h * 16 / 100).max(4);
        let esc_bot = (h * 38 / 100).max(street_y + 5);
        let conc_bot = (h * 52 / 100).max(esc_bot + 4);
        let tube1_bot = (h * 76 / 100).max(conc_bot + 5).min(h);

        // Street sky + stars/moon at night
        for y in 0..street_y {
            let c = mix(pal.sky_top, pal.sky_bot, y as f64 / street_y.max(1) as f64);
            for x in 0..p.w {
                p.set(x as f64, y as f64, c, false);
            }
        }
        draw_night_sky(
            p,
            d.columns,
            d.rows,
            true,
            street_y,
            d.night,
            d.t,
            self.seed + 31.0,
            true,
            self.k_smoke * 0.7,
        );
        // Street curb, transit entrance totem & warm glowing streetlamp
        p.rect(0.0, street_y as f64 - 1.0, w, 1.5, pal.platform, false);
        let lamp_x = (w * 0.22).round();
        p.rect(
            lamp_x,
            (street_y as f64 - 4.0).max(0.0),
            1.0,
            3.0,
            pal.tunnel_arch,
            false,
        );
        p.lamp(lamp_x, (street_y as f64 - 4.0).max(0.0), pal.lamp_ceil);
        let sign_x = (w * 0.72).round();
        p.rect(
            sign_x - 2.0,
            (street_y as f64 - 3.0).max(0.0),
            5.0,
            2.0,
            pal.line_hi,
            true,
        );
        p.lamp(sign_x, (street_y as f64 - 2.0).max(0.0), pal.line_hi);

        // Earth/concrete cutaway & slanted escalator shaft
        for y in street_y..esc_bot {
            for x in 0..p.w {
                let c = if (x + y) % 5 == 0 {
                    pal.tunnel_arch
                } else {
                    pal.ceiling
                };
                p.set(x as f64, y as f64, c, false);
            }
        }
        let ex0 = w * 0.16;
        let ey0 = (street_y as f64 + 1.0) * 2.0;
        let ex1 = w * 0.84;
        let ey1 = (esc_bot as f64 - 1.0) * 2.0;
        // Cut out bright warm shaft interior around the escalator slope
        for y in street_y..esc_bot {
            let f = (y - street_y) as f64 / (esc_bot - street_y).max(1) as f64;
            let cx = lerp(ex0, ex1, f);
            p.rect(cx - 4.5, y as f64, 9.0, 1.0, pal.tile_lo, false);
            p.set(cx + 4.0, y as f64, pal.line, false);
        }
        dot_line(p, ex0, ey0, ex1, ey1, pal.rail_gleam);
        dot_line(p, ex0, ey0 - 3.0, ex1, ey1 - 3.0, pal.line_hi);
        // Moving braille escalator step ticks
        let steps = 10;
        for i in 0..steps {
            let sf = ((i as f64 / steps as f64) + self.esc_t).fract();
            p.dot(lerp(ex0, ex1, sf), lerp(ey0, ey1, sf) - 1.0, pal.lamp_ceil);
        }

        // Ticket concourse mezzanine
        for y in esc_bot..conc_bot {
            for x in 0..p.w {
                let c = if y == esc_bot {
                    pal.ceiling
                } else if y + 1 == conc_bot {
                    pal.platform
                } else if y == esc_bot + 2 {
                    pal.line
                } else if x % 4 == 0 {
                    pal.mortar
                } else {
                    pal.tile_hi
                };
                p.set(x as f64, y as f64, c, false);
            }
        }
        for lx in (4..p.w.saturating_sub(3)).step_by(8) {
            p.lamp(lx as f64, esc_bot as f64, pal.lamp_ceil);
        }
        // Turnstile green/amber gate lamps
        let gate_y = conc_bot.saturating_sub(2) as f64;
        for gx in (5..p.w.saturating_sub(4)).step_by(6) {
            p.lamp(gx as f64, gate_y, pal.signal);
        }

        // Stacked deep-bore arched tube tunnels (opposite directions!)
        self.draw_station_band(p, pal, conc_bot, tube1_bot, work, d, false, true, 1.0);
        if h > tube1_bot + 3 {
            self.draw_station_band(p, pal, tube1_bot, h, work, d, false, false, -1.0);
        }
    }

    fn render(&self, p: &mut Painter, d: &PixelDials) {
        if p.w == 0 || p.h == 0 {
            return;
        }
        let work = work_factor(&self.ps.dials, d.level);
        let pal = self.palette(d, work);

        if d.tall && p.h >= 24 {
            self.render_tall(p, &pal, work, d);
        } else {
            self.draw_station_band(p, &pal, 0, p.h, work, d, true, true, 1.0);
        }

        // Electric third-rail & cyan overload sparks (braille)
        for sp in &self.sparks {
            let c = if sp.blue_arc {
                pal.arc_blue
            } else {
                mix(0xff8c24, pal.spark, clamp01(sp.life * 1.8))
            };
            p.dot(sp.x, sp.y, c);
        }

        // Brake-dust haze & rising grate steam under Smoke tint
        if self.k_smoke > 0.05 {
            for y in 0..p.h {
                let low = clamp01(y as f64 / p.h.max(1) as f64);
                for x in 0..p.w {
                    let plume = noise1(
                        x as f64 * 0.22 + self.amb_t * 0.12 - y as f64 * 0.35,
                        self.seed + 77.0,
                    );
                    let a = self.k_smoke * (0.16 + 0.34 * low) * (0.55 + 0.45 * plume);
                    blend_px(p, x as f64, y as f64, pal.haze, a, false);
                }
            }
        }
    }
}

impl Scene for Metro {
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
        let rest = self.ps.dials.at_rest();
        self.crew
            .update(&self.ps.dials.agents, self.ps.dials.coverage_boost);
        self.k_smoke = ease_tint(self.k_smoke, d.tint == Tint::Smoke);
        self.k_blue = ease_tint(self.k_blue, d.tint == Tint::Blue);

        self.amb_t += if rest { 0.04 } else { 0.11 + work * 0.14 };
        if self.ps.dials.waiting {
            // Hold any active train stationary in the station so its headlights glow in sepia
        } else if rest {
            self.throttle = approach(self.throttle, 0.0, 0.08);
            if self.throttle < 0.02 {
                self.train_a = -0.35;
                self.train_b = 1.25;
            }
        } else {
            let goal_throttle = 0.20 + work * 0.80;
            self.throttle = approach(self.throttle, goal_throttle, 0.06);
            let step_speed = lerp(0.011, 0.048, self.throttle) * (1.0 - self.k_smoke * 0.45);
            self.train_a += step_speed;
            if self.train_a > 1.25 {
                self.train_a = -0.18;
            }
            self.train_b -= step_speed * 1.18;
            if self.train_b < -0.22 {
                self.train_b = 1.18;
            }
            self.esc_t = (self.esc_t + 0.008 + work * 0.022).fract();
        }

        // Third-rail electric sparks during fast express passes & Blue high-voltage overload
        let w = (d.columns * 2) as f64;
        let h = (d.rows * 2) as f64;
        let spark_p = if self.k_blue > 0.25 {
            0.35 * self.k_blue
        } else if !rest && work > 0.45 && self.train_a > 0.05 && self.train_a < 0.95 {
            (work - 0.35) * 0.75
        } else {
            0.0
        };
        if self.rng.f() < spark_p && self.sparks.len() < 36 {
            let rail_py = if d.tall && d.rows >= 12 {
                if self.rng.f() < 0.5 {
                    h * 0.72
                } else {
                    h - 2.5
                }
            } else {
                (h - if d.rows >= 7 { 3.0 } else { 2.0 }).max(2.0)
            };
            let sx = if self.k_blue > 0.25 {
                self.rng.f() * w
            } else {
                (self.train_a * w + (self.rng.f() - 0.5) * 6.0).clamp(1.0, (w - 1.0).max(1.0))
            };
            self.sparks.push(Spark {
                x: sx,
                y: rail_py * 2.0,
                vx: (self.rng.f() - 0.5) * 0.9,
                vy: -(0.25 + self.rng.f() * 0.65),
                life: 0.35 + self.rng.f() * 0.4,
                blue_arc: self.k_blue > 0.25,
            });
        }
        for sp in &mut self.sparks {
            sp.x += sp.vx;
            sp.y += sp.vy;
            sp.vy += 0.08;
            sp.life -= 0.05;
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
