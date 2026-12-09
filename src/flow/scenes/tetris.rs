//! Tetris: full-frame autonomous smart-stacking Lumines / TGM arcade cabinet.
//! Day renders glossy deep-beveled enamel jewel blocks inside a rich indigo-slate
//! studio cabinet; night transforms into luminous hollow-core neon crystal blocks
//! radiating subtle edge bloom on an obsidian matrix. Side HUD bays (or a top
//! marquee when tall) display live HOLD and NEXT previews, climbing LED combo and
//! speed meters, pulsing level pips, and companion badges. Ultra-wide bands run
//! two simultaneous smart-playing pieces side by side.

use std::f64::consts::TAU;

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, resting, Crew};
use crate::flow::palette::tint_to;
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{approach, clamp01, hash1, mix};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, blend_px, companion_color, custom_def, ease_tint, hero_tint,
    lerp, shift_hue, soft_orb, wash_tint, work_factor,
};

pub const DEF: SceneDef = custom_def("tetris", 265.0, |seed| Box::new(Tetris::new(seed)));

/// The 7 tetrominoes (`I, O, T, S, Z, J, L`), each with 4 rotations as `(dx, dy)` offsets.
const SHAPES: [[[(i32, i32); 4]; 4]; 7] = [
    // I
    [
        [(0, 1), (1, 1), (2, 1), (3, 1)],
        [(2, 0), (2, 1), (2, 2), (2, 3)],
        [(0, 2), (1, 2), (2, 2), (3, 2)],
        [(1, 0), (1, 1), (1, 2), (1, 3)],
    ],
    // O
    [
        [(1, 0), (2, 0), (1, 1), (2, 1)],
        [(1, 0), (2, 0), (1, 1), (2, 1)],
        [(1, 0), (2, 0), (1, 1), (2, 1)],
        [(1, 0), (2, 0), (1, 1), (2, 1)],
    ],
    // T
    [
        [(1, 0), (0, 1), (1, 1), (2, 1)],
        [(1, 0), (1, 1), (2, 1), (1, 2)],
        [(0, 1), (1, 1), (2, 1), (1, 2)],
        [(1, 0), (0, 1), (1, 1), (1, 2)],
    ],
    // S
    [
        [(1, 0), (2, 0), (0, 1), (1, 1)],
        [(1, 0), (1, 1), (2, 1), (2, 2)],
        [(1, 1), (2, 1), (0, 2), (1, 2)],
        [(0, 0), (0, 1), (1, 1), (1, 2)],
    ],
    // Z
    [
        [(0, 0), (1, 0), (1, 1), (2, 1)],
        [(2, 0), (1, 1), (2, 1), (1, 2)],
        [(0, 1), (1, 1), (1, 2), (2, 2)],
        [(1, 0), (0, 1), (1, 1), (0, 2)],
    ],
    // J
    [
        [(0, 0), (0, 1), (1, 1), (2, 1)],
        [(1, 0), (2, 0), (1, 1), (1, 2)],
        [(0, 1), (1, 1), (2, 1), (2, 2)],
        [(1, 0), (1, 1), (0, 2), (1, 2)],
    ],
    // L
    [
        [(2, 0), (0, 1), (1, 1), (2, 1)],
        [(1, 0), (1, 1), (1, 2), (2, 2)],
        [(0, 1), (1, 1), (2, 1), (0, 2)],
        [(0, 0), (1, 0), (1, 1), (1, 2)],
    ],
];

/// Compact preview bounds `(dx, dy)` in `0..4, 0..2` so mini HUD pieces center cleanly.
const PREVIEW: [[(i32, i32); 4]; 7] = [
    [(0, 0), (1, 0), (2, 0), (3, 0)], // I
    [(1, 0), (2, 0), (1, 1), (2, 1)], // O
    [(1, 0), (0, 1), (1, 1), (2, 1)], // T
    [(1, 0), (2, 0), (0, 1), (1, 1)], // S
    [(0, 0), (1, 0), (1, 1), (2, 1)], // Z
    [(0, 0), (0, 1), (1, 1), (2, 1)], // J
    [(2, 0), (0, 1), (1, 1), (2, 1)], // L
];

const NAT_DAY: [u32; 7] = [
    0x22d3ee, // I vivid cyan
    0xfacc15, // O sunburst gold
    0xb366ff, // T royal violet
    0x34d974, // S glossy emerald
    0xf44e5a, // Z ruby coral
    0x3b82f6, // J cobalt azure
    0xf9842c, // L tangerine amber
];

const NAT_NIGHT: [u32; 7] = [
    0x2cf4ff, // I laser cyan
    0xffe033, // O neon gold
    0xc864ff, // T electric violet
    0x36ff8c, // S acid emerald
    0xff3d6e, // Z hot crimson
    0x4a94ff, // J plasma blue
    0xff9124, // L solar orange
];

/// Wide harmonious hue spread so the entire cabinet shifts boldly while all 7
/// tetrominoes stay unmistakably distinguishable.
const HUE_OFFSETS: [f64; 7] = [-72.0, -44.0, -18.0, 0.0, 22.0, 48.0, 78.0];

const MAX_COLS: usize = 64;

#[inline]
fn put_i(p: &mut Painter, x: i32, y: i32, color: u32, keep: bool) {
    if x >= 0 && y >= 0 && (x as usize) < p.w && (y as usize) < p.h {
        p.set(x as f64, y as f64, color, keep);
    }
}

/// Place a braille dot ONLY when its 2x2 terminal cell contains no solid `keep` geometry,
/// preventing `PixelScene::finish_grid` from flattening beveled blocks or HUD frames.
#[inline]
fn safe_dot(p: &mut Painter, dx: f64, dy: f64, color: u32) {
    if !dx.is_finite() || !dy.is_finite() || dx < 0.0 || dy < 0.0 {
        return;
    }
    let ix = dx as usize;
    let iy = dy as usize;
    if ix >= p.dw || iy >= p.dh {
        return;
    }
    let cx = ix >> 1;
    let cy = iy >> 2;
    let k0 = 2 * cy * p.w + 2 * cx;
    if p.keep[k0] != 0 || p.keep[k0 + 1] != 0 || p.keep[k0 + p.w] != 0 || p.keep[k0 + p.w + 1] != 0
    {
        return;
    }
    p.dot(ix as f64, iy as f64, color);
}

#[derive(Clone, Debug)]
struct ActivePiece {
    kind: usize,
    rot: usize,
    x: i32,
    y: i32,
    target_rot: usize,
    target_x: i32,
    col_lo: usize,
    col_hi: usize,
    drop_acc: f64,
}

#[derive(Clone, Debug)]
struct ClearWave {
    row: usize,
    col_lo: usize,
    col_hi: usize,
    /// `0.0..=1.0` horizontal laser sweep progress left-to-right.
    progress: f64,
    last_spark_col: usize,
    multi: bool,
}

#[derive(Clone, Debug)]
struct LockGlow {
    col: usize,
    row: usize,
    kind: usize,
    life: f64,
}

#[derive(Clone, Debug)]
struct Dust {
    x: f64,
    /// Braille dot Y (`0..dh`).
    y: f64,
    vx: f64,
    vy: f64,
    life: f64,
    color_idx: usize,
    gold: bool,
}

#[derive(Clone, Copy)]
struct BlockTone {
    base: u32,
    hi: u32,
    dark: u32,
    core: u32,
    glow: u32,
}

struct Pal {
    cab_top: u32,
    cab_bot: u32,
    cab_trim: u32,
    hud_bg: u32,
    hud_rim: u32,
    hud_label: u32,
    well_top: u32,
    well_bot: u32,
    well_wave: u32,
    rail: u32,
    rail_hi: u32,
    seam: u32,
    laser_gold: u32,
    stone: u32,
    stone_hi: u32,
    stone_dark: u32,
    frost: u32,
    star: u32,
    meter_low: u32,
    meter_mid: u32,
    meter_hi: u32,
    meter_off: u32,
    pieces: [BlockTone; 7],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Layout {
    bw: usize,
    bh: usize,
    cols: usize,
    rows: usize,
    ox: usize,
    oy: usize,
    dual: bool,
    hud_sides: bool,
    top_marquee: bool,
    slim_bars: bool,
}

impl Layout {
    fn for_painter(pw: usize, ph: usize, tall: bool) -> Self {
        if pw == 0 || ph == 0 {
            return Self {
                bw: 2,
                bh: 1,
                cols: 6,
                rows: 4,
                ox: 0,
                oy: 0,
                dual: false,
                hud_sides: false,
                top_marquee: false,
                slim_bars: false,
            };
        }
        if tall {
            let (bw, bh) = if pw >= 44 && ph >= 64 {
                (4, 4)
            } else if pw >= 40 && ph >= 48 {
                (4, 3)
            } else if pw >= 32 && ph >= 32 {
                (2, 2)
            } else if pw >= 16 {
                (2, 1)
            } else {
                (1, 1)
            };
            let reserve_x = if pw >= bw * 6 + 4 { 4 } else { 0 };
            let cols = ((pw.saturating_sub(reserve_x)) / bw)
                .clamp(4, 14)
                .min(MAX_COLS);
            let top_marquee = ph >= 36 && pw >= 24;
            let marquee_h = if top_marquee {
                if ph >= 72 {
                    12
                } else {
                    10
                }
            } else {
                0
            };
            let rows = ((ph.saturating_sub(marquee_h)) / bh).max(4);
            let used_w = cols * bw;
            let used_h = rows * bh;
            let mut ox = pw.saturating_sub(used_w) / 2;
            if pw >= used_w + 2 {
                ox &= !1;
            }
            let oy = ph.saturating_sub(used_h);
            let right_sp = pw.saturating_sub(ox + used_w);
            let hud_sides = ox >= 14 && right_sp >= 14;
            let slim_bars = !hud_sides && ox >= 2 && right_sp >= 2;
            return Self {
                bw,
                bh,
                cols,
                rows,
                ox,
                oy,
                dual: false,
                hud_sides,
                top_marquee: top_marquee && oy >= 8,
                slim_bars,
            };
        }

        // Ultra-wide collaborative landscape matrix (e.g. 120x5 -> 240x10 px)
        if pw >= 160 && ph <= 14 {
            let bw = 4;
            let bh = 1;
            let hud_reserve = 32;
            let mut cols = ((pw.saturating_sub(hud_reserve)) / bw).clamp(20, MAX_COLS);
            cols &= !1; // even split into two balanced halves
            let rows = ph.max(4);
            let used_w = cols * bw;
            let ox = (pw.saturating_sub(used_w) / 2) & !1;
            let oy = ph.saturating_sub(rows * bh);
            let right_sp = pw.saturating_sub(ox + used_w);
            return Self {
                bw,
                bh,
                cols,
                rows,
                ox,
                oy,
                dual: true,
                hud_sides: ox >= 14 && right_sp >= 14,
                top_marquee: false,
                slim_bars: false,
            };
        }

        // Full illuminated arcade cabinet with flanking HUD bays (e.g. 40x12 -> 80x24 px)
        if pw >= 72 && ph >= 20 {
            let bw = 4;
            let bh = 2;
            let hud_reserve = 32;
            let cols = ((pw.saturating_sub(hud_reserve)) / bw).clamp(10, 18);
            let rows = (ph / bh).max(5);
            let used_w = cols * bw;
            let used_h = rows * bh;
            let ox = (pw.saturating_sub(used_w) / 2) & !1;
            let oy = ph.saturating_sub(used_h);
            let right_sp = pw.saturating_sub(ox + used_w);
            let hud_sides = ox >= 14 && right_sp >= 14;
            return Self {
                bw,
                bh,
                cols,
                rows,
                ox,
                oy,
                dual: false,
                hud_sides,
                top_marquee: false,
                slim_bars: !hud_sides && ox >= 2 && right_sp >= 2,
            };
        }

        // Medium chunky jewel cabinet (e.g. 24x8 -> 48x16 px: 11 cols x 8 rows, bw=4, bh=2)
        if pw >= 44 && ph >= 14 {
            let bw = 4;
            let bh = 2;
            let cols = ((pw.saturating_sub(4)) / bw).clamp(8, 16);
            let rows = (ph / bh).max(5);
            let used_w = cols * bw;
            let used_h = rows * bh;
            let ox = (pw.saturating_sub(used_w) / 2) & !1;
            let oy = ph.saturating_sub(used_h);
            let right_sp = pw.saturating_sub(ox + used_w);
            let hud_sides = ox >= 14 && right_sp >= 14;
            return Self {
                bw,
                bh,
                cols,
                rows,
                ox,
                oy,
                dual: false,
                hud_sides,
                top_marquee: false,
                slim_bars: !hud_sides && ox >= 2 && right_sp >= 2,
            };
        }

        // Compact edge-to-edge band (e.g. 15x4 -> 30x8 px: 13 cols x 8 rows, bw=2, bh=1)
        if pw >= 20 && ph >= 6 {
            let bw = 2;
            let bh = 1;
            let reserve = if pw >= 24 { 4 } else { 0 };
            let cols = ((pw.saturating_sub(reserve)) / bw)
                .clamp(6, 28)
                .min(MAX_COLS);
            let rows = ph.max(4);
            let used_w = cols * bw;
            let mut ox = pw.saturating_sub(used_w) / 2;
            if pw >= used_w + 2 {
                ox &= !1;
            }
            let oy = ph.saturating_sub(rows);
            let right_sp = pw.saturating_sub(ox + used_w);
            return Self {
                bw,
                bh,
                cols,
                rows,
                ox,
                oy,
                dual: false,
                hud_sides: false,
                top_marquee: false,
                slim_bars: ox >= 2 && right_sp >= 2,
            };
        }

        // Ultra-tiny fallback (e.g. 6x3 -> 12x6 px: 6 cols x 6 rows, bw=2, bh=1)
        let bw = if pw >= 12 { 2 } else { 1 };
        let cols = (pw / bw).clamp(4, MAX_COLS);
        let rows = ph.max(4);
        let ox = pw.saturating_sub(cols * bw) / 2;
        Self {
            bw,
            bh: 1,
            cols,
            rows,
            ox,
            oy: 0,
            dual: false,
            hud_sides: false,
            top_marquee: false,
            slim_bars: false,
        }
    }
}

#[derive(Debug)]
struct Tetris {
    ps: PixelScene,
    seed: f64,
    rng: Rng,
    crew: Crew,
    lay: Layout,
    board: Vec<u8>, // 0 = empty, 1..=7 = tetromino color + 1, 8 = smoke stone garbage
    active: [Option<ActivePiece>; 2],
    queue: Vec<usize>,
    hold_kind: Option<usize>,
    clearing: Vec<ClearWave>,
    lock_glows: Vec<LockGlow>,
    dust: Vec<Dust>,
    combo_meter: f64,
    rail_flash: f64,
    lines_cleared: u32,
    sheen_t: f64,
    bg_t: f64,
    garbage_phase: f64,
    was_resting: bool,
    k_smoke: f64,
    k_blue: f64,
}

impl Tetris {
    fn new(seed: f64) -> Self {
        let mut s = Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 29.0 + 7.0),
            crew: Crew::new(4, 24.0, 32.0),
            lay: Layout::for_painter(0, 0, false),
            board: Vec::new(),
            active: [None, None],
            queue: Vec::new(),
            hold_kind: None,
            clearing: Vec::new(),
            lock_glows: Vec::new(),
            dust: Vec::new(),
            combo_meter: 0.0,
            rail_flash: 0.0,
            lines_cleared: 0,
            sheen_t: seed * 1.9,
            bg_t: seed * 0.7,
            garbage_phase: 0.0,
            was_resting: true,
            k_smoke: 0.0,
            k_blue: 0.0,
        };
        s.refill_queue();
        s.hold_kind = Some(s.pop_queue());
        s
    }

    fn refill_queue(&mut self) {
        while self.queue.len() < 8 {
            let mut bag = [0usize, 1, 2, 3, 4, 5, 6];
            for i in (1..7).rev() {
                let j = (self.rng.int() as usize) % (i + 1);
                bag.swap(i, j);
            }
            self.queue.extend_from_slice(&bag);
        }
    }

    fn pop_queue(&mut self) -> usize {
        self.refill_queue();
        if self.queue.is_empty() {
            0
        } else {
            self.queue.remove(0)
        }
    }

    fn reset_board(&mut self, lay: Layout) {
        self.lay = lay;
        let cols = lay.cols;
        let rows = lay.rows;
        self.board = vec![0; cols * rows];
        self.active = [None, None];
        self.clearing.clear();
        self.lock_glows.clear();
        self.dust.clear();
        self.combo_meter = 0.12;
        self.rail_flash = 0.0;
        self.seed_idle_skyline();
    }

    /// Seed a tidy, colorful 2-row mosaic skyline along the bottom so idle
    /// looks inviting and curated, with a clean notch so active play clears swiftly.
    fn seed_idle_skyline(&mut self) {
        let cols = self.lay.cols;
        let rows = self.lay.rows;
        self.board.fill(0);
        if rows < 4 || cols < 4 {
            return;
        }
        let bot = rows - 1;
        for c in 0..cols {
            let h = hash1(c as f64 * 17.3 + self.seed * 5.0);
            let col_a = 1 + ((c + (h * 7.0) as usize) % 7) as u8;
            self.board[bot * cols + c] = col_a;
            if rows >= 6 && h > 0.30 {
                let col_b = 1 + ((c * 3 + 2 + (h * 5.0) as usize) % 7) as u8;
                self.board[(bot - 1) * cols + c] = col_b;
            }
            if rows >= 14 && h > 0.78 {
                let col_c = 1 + ((c * 5 + 4) % 7) as u8;
                self.board[(bot - 2) * cols + c] = col_c;
            }
        }
        // Leave crisp open notches so seeded rows don't flash immediately at rest
        let open_notch = |board: &mut [u8], lo: usize, hi: usize, offset: usize| {
            let span = hi.saturating_sub(lo).max(1);
            let g0 = lo + offset % span;
            board[bot * cols + g0] = 0;
            if rows >= 6 {
                board[(bot - 1) * cols + g0] = 0;
            }
            if rows >= 14 {
                board[(bot - 2) * cols + g0] = 0;
            }
        };
        let off = (self.seed.abs() as usize) + cols / 3;
        if self.lay.dual {
            let mid = cols / 2;
            open_notch(&mut self.board, 0, mid, off);
            open_notch(&mut self.board, mid, cols, off + 5);
        } else {
            open_notch(&mut self.board, 0, cols, off);
        }
    }

    fn fits_in(
        &self,
        kind: usize,
        rot: usize,
        px: i32,
        py: i32,
        col_lo: usize,
        col_hi: usize,
    ) -> bool {
        let lo = col_lo as i32;
        let hi = col_hi as i32;
        let rows = self.lay.rows as i32;
        let cols = self.lay.cols;
        for (dx, dy) in SHAPES[kind][rot] {
            let x = px + dx;
            let y = py + dy;
            if x < lo || x >= hi || y >= rows {
                return false;
            }
            if y >= 0 && self.board[y as usize * cols + x as usize] != 0 {
                return false;
            }
        }
        true
    }

    fn landing_y(
        &self,
        kind: usize,
        rot: usize,
        px: i32,
        start_y: i32,
        col_lo: usize,
        col_hi: usize,
    ) -> i32 {
        let mut y = start_y;
        while self.fits_in(kind, rot, px, y + 1, col_lo, col_hi) {
            y += 1;
        }
        y
    }

    /// Greedy Grand Master heuristic minimizing holes, height, and bumpiness
    /// while strongly rewarding multi-line and 4-line sweeps inside `[col_lo, col_hi)`.
    fn eval_best(&self, kind: usize, col_lo: usize, col_hi: usize) -> (usize, i32, f64) {
        let cols = self.lay.cols;
        let rows = self.lay.rows;
        let span = col_hi.saturating_sub(col_lo).min(MAX_COLS);
        let mut best_score = f64::INFINITY;
        let mut best = (0usize, col_lo as i32 + (span as i32 - 3) / 2);
        let mut tmp = self.board.clone();
        let mut heights = [0usize; MAX_COLS];

        for rot in 0..4 {
            let start_px = col_lo as i32 - 2;
            let end_px = col_hi as i32 + 1;
            for px in start_px..end_px {
                if !self.fits_in(kind, rot, px, -2, col_lo, col_hi) {
                    continue;
                }
                let py = self.landing_y(kind, rot, px, -2, col_lo, col_hi);
                let mut valid = true;
                for (dx, dy) in SHAPES[kind][rot] {
                    let y = py + dy;
                    if y < 0 {
                        valid = false;
                        break;
                    }
                    tmp[y as usize * cols + (px + dx) as usize] = 1;
                }
                if valid {
                    let mut clears = 0.0;
                    let mut cleared_mask = [false; 64];
                    for r in 0..rows {
                        if (col_lo..col_hi).all(|c| tmp[r * cols + c] != 0) {
                            clears += 1.0;
                            if r < 64 {
                                cleared_mask[r] = true;
                            }
                        }
                    }
                    let mut holes = 0.0;
                    let mut agg_h = 0.0;
                    let mut max_h = 0usize;
                    let mut col_trans = 0.0;
                    for (ci, c) in (col_lo..col_hi).take(MAX_COLS).enumerate() {
                        let mut seen = false;
                        let mut eff_h = 0usize;
                        let mut prev_filled = false;
                        for r in 0..rows {
                            if r < 64 && cleared_mask[r] {
                                continue;
                            }
                            let filled = tmp[r * cols + c] != 0;
                            if filled != prev_filled && seen {
                                col_trans += 1.0;
                            }
                            prev_filled = filled;
                            if filled && !seen {
                                seen = true;
                                eff_h = rows - r - (clears as usize).min(rows - r);
                                agg_h += eff_h as f64;
                                max_h = max_h.max(eff_h);
                            } else if !filled && seen {
                                holes += 1.0;
                            }
                        }
                        heights[ci] = eff_h;
                    }
                    let mut bump = 0.0;
                    for ci in 1..span {
                        bump += (heights[ci] as f64 - heights[ci - 1] as f64).abs();
                    }
                    // Encourage smooth flat interlocking carpets & big multi-line clears
                    let clear_bonus = if clears >= 4.0 {
                        92.0
                    } else if clears >= 3.0 {
                        54.0
                    } else if clears >= 2.0 {
                        29.0
                    } else {
                        clears * 11.5
                    };
                    let score = holes * 11.5
                        + col_trans * 1.1
                        + agg_h * 0.48
                        + bump * 1.28
                        + max_h as f64 * 1.35
                        - clear_bonus;
                    if score < best_score {
                        best_score = score;
                        best = (rot, px);
                    }
                }
                for (dx, dy) in SHAPES[kind][rot] {
                    let y = py + dy;
                    let x = px + dx;
                    if y >= 0 && y < rows as i32 && x >= 0 && x < cols as i32 {
                        tmp[y as usize * cols + x as usize] =
                            self.board[y as usize * cols + x as usize];
                    }
                }
            }
        }
        (best.0, best.1, best_score)
    }

    fn zone_bounds(&self, slot: usize) -> (usize, usize) {
        if self.lay.dual {
            let mid = self.lay.cols / 2;
            if slot == 0 {
                (0, mid)
            } else {
                (mid, self.lay.cols)
            }
        } else {
            (0, self.lay.cols)
        }
    }

    fn zone_clearing(&self, col_lo: usize, col_hi: usize) -> bool {
        self.clearing
            .iter()
            .any(|cw| cw.col_lo == col_lo && cw.col_hi == col_hi)
    }

    fn spawn_in_slot(&mut self, slot: usize) {
        let (col_lo, col_hi) = self.zone_bounds(slot);
        let cols = self.lay.cols;
        let rows = self.lay.rows;
        if cols == 0 || rows == 0 || col_hi <= col_lo {
            return;
        }
        // Keep stack cleanly below top so play stays smooth even in 6–8 row bands
        let occupied_top = (0..rows)
            .find(|&r| (col_lo..col_hi).any(|c| self.board[r * cols + c] != 0))
            .unwrap_or(rows);
        let ceiling = if rows <= 8 { 2 } else { 3 }.min(rows.saturating_sub(2));
        if occupied_top <= ceiling {
            let clear_from = rows.saturating_sub(2);
            for r in clear_from..rows {
                self.clearing.push(ClearWave {
                    row: r,
                    col_lo,
                    col_hi,
                    progress: 0.0,
                    last_spark_col: col_lo,
                    multi: true,
                });
            }
            self.rail_flash = 1.0;
            self.combo_meter = (self.combo_meter + 0.35).min(1.0);
            return;
        }

        let mut kind = self.pop_queue();
        let (mut target_rot, mut target_x, score_cur) = self.eval_best(kind, col_lo, col_hi);

        // Smart HOLD swap when held piece noticeably improves the stack
        if slot == 0 {
            if let Some(hk) = self.hold_kind {
                let (hrot, hx, score_h) = self.eval_best(hk, col_lo, col_hi);
                if score_h + 2.8 < score_cur {
                    self.hold_kind = Some(kind);
                    kind = hk;
                    target_rot = hrot;
                    target_x = hx;
                }
            } else {
                self.hold_kind = Some(self.pop_queue());
            }
        }

        let span = col_hi - col_lo;
        let start_x = col_lo as i32 + ((span as i32) - 4) / 2;
        let clamped_x = start_x.clamp(col_lo as i32, (col_hi as i32 - 2).max(col_lo as i32));
        self.active[slot] = Some(ActivePiece {
            kind,
            rot: 0,
            x: clamped_x,
            y: -1,
            target_rot,
            target_x,
            col_lo,
            col_hi,
            drop_acc: 0.0,
        });
    }

    fn lock_piece(&mut self, piece: ActivePiece) {
        let cols = self.lay.cols;
        let rows = self.lay.rows;
        for (dx, dy) in SHAPES[piece.kind][piece.rot] {
            let x = piece.x + dx;
            let y = piece.y + dy;
            if y >= 0 && y < rows as i32 && x >= 0 && x < cols as i32 {
                let ux = x as usize;
                let uy = y as usize;
                self.board[uy * cols + ux] = (piece.kind + 1) as u8;
                self.lock_glows.push(LockGlow {
                    col: ux,
                    row: uy,
                    kind: piece.kind,
                    life: 1.0,
                });
            }
        }
        // Check completed rows inside this piece's zone
        let mut full = Vec::new();
        for r in 0..rows {
            if (piece.col_lo..piece.col_hi).all(|c| self.board[r * cols + c] != 0) {
                full.push(r);
            }
        }
        if !full.is_empty() {
            let count = full.len();
            let multi = count >= 2;
            for r in full {
                self.clearing.push(ClearWave {
                    row: r,
                    col_lo: piece.col_lo,
                    col_hi: piece.col_hi,
                    progress: 0.0,
                    last_spark_col: piece.col_lo,
                    multi,
                });
            }
            self.lines_cleared = self.lines_cleared.saturating_add(count as u32);
            self.rail_flash = if multi { 1.0 } else { 0.78 };
            self.combo_meter = (self.combo_meter + 0.24 * count as f64).min(1.0);
        }
    }

    fn spawn_clear_sparks(&mut self, row: usize, col: usize, multi: bool) {
        if self.dust.len() >= 96 {
            return;
        }
        let cell = self.board[row * self.lay.cols + col];
        let color_idx = cell.saturating_sub(1).min(6) as usize;
        let bx = (self.lay.ox + col * self.lay.bw) as f64;
        let by_dot = (self.lay.oy + row * self.lay.bh) as f64 * 2.0 + self.lay.bh as f64;
        let n = if multi { 3 } else { 2 };
        for i in 0..n {
            if self.dust.len() >= 96 {
                break;
            }
            self.dust.push(Dust {
                x: bx + self.rng.f() * self.lay.bw as f64,
                y: by_dot + (self.rng.f() - 0.5) * 1.4,
                vx: (self.rng.f() - 0.32) * 0.95,
                vy: -(0.35 + self.rng.f() * 1.05),
                life: 0.65 + self.rng.f() * 0.45,
                color_idx,
                gold: multi && i == 0,
            });
        }
    }

    fn palette(&self, d: &PixelDials) -> Pal {
        let hue = active_hue(&self.ps.dials);
        let cab_hue = hue.map(|h| shift_hue(h, -18.0));
        let accent_hue = hue.map(|h| shift_hue(h, 28.0));
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;
        let at = |c: u32, sa: f64, ba: f64| apply_tints(c, s, b, 0x454850, sa, ba);

        // Day = rich deep-indigo-slate studio cabinet bezel (NEVER drab muddy grey)
        // Night = obsidian Lumines / Tetris Effect neon matrix
        let cab_top = at(
            mix(
                wash_tint(0x28304d, cab_hue, 0.72, 0.12),
                wash_tint(0x060816, cab_hue, 0.52, 0.06),
                n,
            ),
            0.68,
            0.74,
        );
        let cab_bot = at(
            mix(
                wash_tint(0x1a2038, cab_hue, 0.70, 0.11),
                wash_tint(0x0a0d22, cab_hue, 0.54, 0.07),
                n,
            ),
            0.68,
            0.76,
        );
        let cab_trim = at(
            mix(
                hero_tint(0x6c80be, hue, 0.19),
                hero_tint(0x3a64b8, hue, 0.20),
                n,
            ),
            0.62,
            0.72,
        );
        let hud_bg = at(
            mix(
                wash_tint(0x14192d, hue, 0.58, 0.08),
                wash_tint(0x03040c, hue, 0.42, 0.04),
                n,
            ),
            0.70,
            0.78,
        );
        let hud_rim = at(
            mix(
                hero_tint(0x7d92d4, accent_hue, 0.19),
                hero_tint(0x4c9eff, hue, 0.21),
                n,
            ),
            0.64,
            0.74,
        );
        let hud_label = mix(hud_rim, 0xffffff, 0.45);
        let well_top = at(
            mix(
                wash_tint(0x141a30, hue, 0.62, 0.09),
                wash_tint(0x02030b, hue, 0.44, 0.05),
                n,
            ),
            0.72,
            0.78,
        );
        let well_bot = at(
            mix(
                wash_tint(0x1d2542, cab_hue, 0.64, 0.10),
                wash_tint(0x070a1c, cab_hue, 0.48, 0.06),
                n,
            ),
            0.72,
            0.80,
        );
        let well_wave = at(
            mix(
                wash_tint(0x2c3963, accent_hue, 0.72, 0.13),
                wash_tint(0x17244d, accent_hue, 0.75, 0.14),
                n,
            ),
            0.68,
            0.76,
        );
        let rail = at(
            mix(
                hero_tint(0x7c96db, hue, 0.20),
                hero_tint(0x46b0ff, hue, 0.21),
                n,
            ),
            0.64,
            0.72,
        );
        let rail_hi = mix(rail, 0xffffff, 0.56);
        let seam = mix(well_bot, rail, 0.34);

        let mut pieces = [BlockTone {
            base: 0,
            hi: 0,
            dark: 0,
            core: 0,
            glow: 0,
        }; 7];
        for i in 0..7 {
            let nat = mix(NAT_DAY[i], NAT_NIGHT[i], n);
            let shifted = match hue {
                Some(h) => tint_to(nat, shift_hue(h, HUE_OFFSETS[i]), 0.20),
                None => nat,
            };
            let base = at(shifted, 0.70, 0.80);
            let hi = mix(
                base,
                if b > 0.4 { 0xdcf7ff } else { 0xffffff },
                0.48 + n * 0.16,
            );
            let dark = mix(base, if n > 0.5 { 0x050712 } else { 0x101428 }, 0.52);
            let core = mix(base, 0x040714, 0.66);
            let glow = mix(base, 0xffffff, 0.24);
            pieces[i] = BlockTone {
                base,
                hi,
                dark,
                core,
                glow,
            };
        }

        let meter_low = at(
            hero_tint(0x36e68a, hue.map(|h| shift_hue(h, -32.0)), 0.19),
            0.65,
            0.75,
        );
        let meter_mid = at(hero_tint(0xffcf38, hue, 0.20), 0.65, 0.75);
        let meter_hi = at(hero_tint(0xff4c7e, accent_hue, 0.21), 0.65, 0.75);

        Pal {
            cab_top,
            cab_bot,
            cab_trim,
            hud_bg,
            hud_rim,
            hud_label,
            well_top,
            well_bot,
            well_wave,
            rail,
            rail_hi,
            seam,
            laser_gold: if b > 0.45 { 0xdaf8ff } else { 0xfff1a8 },
            stone: mix(0x646972, 0x3a3e48, n * 0.5),
            stone_hi: mix(0x8c929e, 0x5d6270, n * 0.5),
            stone_dark: mix(0x31343b, 0x1a1c22, n * 0.5),
            frost: 0xc8f4ff,
            star: at(mix(0xc4d4f8, 0xeef4ff, n), 0.65, 0.45),
            meter_low,
            meter_mid,
            meter_hi,
            meter_off: mix(hud_bg, cab_trim, 0.18),
            pieces,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_block(
        p: &mut Painter,
        x0: i32,
        y0: i32,
        bw: usize,
        bh: usize,
        tone: BlockTone,
        night: f64,
        flash: f64,
        sheen: f64,
        blue: f64,
    ) {
        let lift = (flash * 0.86).max(sheen * 0.36);
        let base = mix(tone.base, 0xffffff, lift);
        let hi = mix(tone.hi, 0xffffff, (flash * 0.90).max(sheen * 0.50));
        let dark = mix(tone.dark, 0xffffff, flash * 0.55);
        let core = mix(
            mix(tone.base, tone.core, clamp01(night)),
            if blue > 0.4 { 0xbcf2ff } else { 0xffffff },
            flash * 0.72 + sheen * 0.32,
        );

        // For 2x1 compact blocks, keep a crisp single-tone jewel per block so two
        // vertically stacked blocks sharing one 2x2 terminal cell never bleed colors!
        if bh == 1 && bw <= 2 {
            let c = if sheen > 0.55 || flash > 0.45 {
                hi
            } else {
                base
            };
            for dx in 0..bw {
                put_i(p, x0 + dx as i32, y0, c, true);
            }
            return;
        }
        // For 4x1 wide landscape blocks (120x5): two 2x1 terminal half-cells side by side
        if bh == 1 && bw >= 3 {
            for dx in 0..bw {
                let c = if dx == 0 {
                    hi
                } else if dx + 1 == bw {
                    dark
                } else if night > 0.5 && dx == 1 {
                    mix(core, base, 0.42)
                } else {
                    base
                };
                put_i(p, x0 + dx as i32, y0, c, true);
            }
            return;
        }
        // 4x2 chunky beveled blocks (24x8, 40x12) — 2 full terminal cells per block!
        // Left 2x2 cell holds (hi, base/core); right 2x2 cell holds (base/core, dark).
        // That keeps <= 2 colors per terminal cell for razor-sharp, zero-bleed 3D bevels!
        if bw == 4 && bh == 2 {
            if night > 0.48 {
                let rim = mix(hi, base, 0.25);
                // Top row: bright neon crystal top rim
                put_i(p, x0, y0, hi, true);
                put_i(p, x0 + 1, y0, hi, true);
                put_i(p, x0 + 2, y0, rim, true);
                put_i(p, x0 + 3, y0, rim, true);
                // Bottom row: side neon walls framing hollow glowing crystal core
                put_i(p, x0, y0 + 1, hi, true);
                put_i(p, x0 + 1, y0 + 1, core, true);
                put_i(p, x0 + 2, y0 + 1, core, true);
                put_i(p, x0 + 3, y0 + 1, rim, true);
            } else {
                // Glossy sunlit enamel bevel: bright top-left highlight, rich center, dark bottom-right
                put_i(p, x0, y0, hi, true);
                put_i(p, x0 + 1, y0, hi, true);
                put_i(p, x0 + 2, y0, base, true);
                put_i(p, x0 + 3, y0, dark, true);
                put_i(p, x0, y0 + 1, hi, true);
                put_i(p, x0 + 1, y0 + 1, base, true);
                put_i(p, x0 + 2, y0 + 1, dark, true);
                put_i(p, x0 + 3, y0 + 1, dark, true);
            }
            return;
        }
        // 4x4 (and 4x3) huge faceted jewel blocks in tall TATE mode (22x50)!
        let hollow = night > 0.48;
        for dy in 0..bh {
            for dx in 0..bw {
                let is_top = dy == 0;
                let is_left = dx == 0;
                let is_bot = dy + 1 == bh;
                let is_right = dx + 1 == bw;
                let c = if hollow {
                    if is_top || is_left {
                        hi
                    } else if is_bot || is_right {
                        base
                    } else if dx == 1 && dy == 1 {
                        mix(core, hi, 0.28 + sheen * 0.28)
                    } else {
                        core
                    }
                } else if is_top && !is_right || is_left && !is_bot {
                    hi
                } else if is_bot || is_right {
                    dark
                } else if dx == 1 && dy == 1 && bw >= 4 && bh >= 4 {
                    mix(base, hi, 0.34)
                } else {
                    base
                };
                put_i(p, x0 + dx as i32, y0 + dy as i32, c, true);
            }
        }
    }

    fn draw_stone_block(
        p: &mut Painter,
        x0: i32,
        y0: i32,
        bw: usize,
        bh: usize,
        pal: &Pal,
        col: usize,
    ) {
        for dy in 0..bh {
            for dx in 0..bw {
                let crack = (dx + dy + col) % 3 == 0 && (bw >= 3 || bh >= 2);
                let c = if crack {
                    pal.stone_dark
                } else if dy == 0 && dx == 0 && bw >= 2 {
                    pal.stone_hi
                } else if dy + 1 == bh && bh >= 2 {
                    pal.stone_dark
                } else {
                    pal.stone
                };
                put_i(p, x0 + dx as i32, y0 + dy as i32, c, true);
            }
        }
    }

    /// Draw a framed illuminated mini preview box containing a crisp tetromino.
    #[allow(clippy::too_many_arguments)]
    fn draw_preview_box(
        p: &mut Painter,
        x0: i32,
        y0: i32,
        box_w: i32,
        box_h: i32,
        kind: usize,
        pal: &Pal,
        night: f64,
        accent_lamp: bool,
    ) {
        if box_w < 6 || box_h < 4 {
            return;
        }
        // Dark glass inset screen
        for y in y0..(y0 + box_h) {
            for x in x0..(x0 + box_w) {
                let rim = y == y0 || y == y0 + box_h - 1 || x == x0 || x == x0 + box_w - 1;
                let c = if y == y0 && (x0 + 2..=x0 + box_w - 3).contains(&x) {
                    pal.hud_label
                } else if rim {
                    pal.hud_rim
                } else {
                    pal.hud_bg
                };
                put_i(p, x, y, c, true);
            }
        }
        if accent_lamp {
            p.lamp((x0 + 1) as f64, y0 as f64, pal.hud_label);
        }
        let tone = pal.pieces[kind % 7];
        let inner_w = box_w - 2;
        let inner_h = box_h - 2;
        let mbw = if inner_w >= 8 { 2 } else { 1 };
        let mbh = if inner_h >= 4 { 2 } else { 1 };
        let pw_tot = if kind == 0 {
            4 * mbw
        } else if kind == 1 {
            2 * mbw
        } else {
            3 * mbw
        };
        let ph_tot = if kind == 0 { mbh } else { 2 * mbh };
        let px_off = x0 + 1 + (inner_w - pw_tot) / 2;
        let py_off = y0 + 1 + (inner_h - ph_tot) / 2;
        let min_dx = if kind == 1 { 1 } else { 0 };
        if night > 0.35 {
            soft_orb(
                p,
                (x0 + box_w / 2) as f64,
                (y0 + box_h / 2) as f64,
                (inner_w as f64) * 0.55,
                tone.glow,
                night * 0.24,
                true,
            );
        }
        for (dx, dy) in PREVIEW[kind % 7] {
            let bx = px_off + (dx - min_dx) * mbw;
            let by = py_off + dy * mbh;
            for sy in 0..mbh {
                for sx in 0..mbw {
                    let c = if sx == 0 && sy == 0 {
                        tone.hi
                    } else if night > 0.5 && mbw >= 2 && mbh >= 2 && sx == 1 && sy == 1 {
                        tone.core
                    } else {
                        tone.base
                    };
                    put_i(p, bx + sx, by + sy, c, true);
                }
            }
        }
    }

    /// Draw a climbing segmented LED vertical bar meter (`fill` in `0.0..=1.0`).
    #[allow(clippy::too_many_arguments)]
    fn draw_v_meter(
        p: &mut Painter,
        x0: i32,
        y0: i32,
        w: i32,
        h: i32,
        fill: f64,
        pal: &Pal,
        flash: f64,
    ) {
        if h <= 0 || w <= 0 {
            return;
        }
        let lit = (clamp01(fill) * h as f64).ceil() as i32;
        for i in 0..h {
            let y = y0 + h - 1 - i;
            let frac = i as f64 / (h.max(2) - 1) as f64;
            let on = i < lit;
            let col = if on {
                let base = if frac < 0.45 {
                    pal.meter_low
                } else if frac < 0.78 {
                    pal.meter_mid
                } else {
                    pal.meter_hi
                };
                mix(base, 0xffffff, flash * 0.48)
            } else {
                pal.meter_off
            };
            for dx in 0..w {
                put_i(p, x0 + dx, y, col, true);
            }
        }
    }

    fn mate_color(
        &self,
        slot: usize,
        t: f64,
        pal: &Pal,
        at_rest: bool,
    ) -> Option<(u32, bool, f64)> {
        let m = self.crew.in_slot(slot)?;
        let mc = companion_color(m.slot, m.seed);
        let is_beckon = m.waiting && beckon(m, t);
        let col = if failed(Some(m)) {
            pal.stone
        } else if is_beckon {
            0xffe066
        } else if resting(Some(m)) {
            mix(mc, pal.hud_bg, 0.58)
        } else {
            mc
        };
        let pulse = if !resting(Some(m)) && !at_rest && !failed(Some(m)) {
            0.76 + 0.24 * (t * 0.24 + slot as f64 * 1.6).sin()
        } else {
            0.78
        };
        Some((
            mix(pal.hud_bg, col, m.here * pulse),
            is_beckon,
            m.busy * m.here,
        ))
    }

    fn render(&self, p: &mut Painter, d: &PixelDials) {
        if p.w == 0 || p.h == 0 {
            return;
        }
        let lay = Layout::for_painter(p.w, p.h, d.tall);
        if lay != self.lay || self.board.len() != lay.cols * lay.rows {
            return;
        }
        let pal = self.palette(d);
        let at_rest = self.ps.dials.at_rest();
        let work = work_factor(&self.ps.dials, d.level);
        let n = d.night;
        let ww = lay.cols * lay.bw;
        let wh = lay.rows * lay.bh;
        let ph_den = p.h.max(1) as f64;

        // 1. Rich cabinet gradient backdrop (100% animated subtle bezel shimmer)
        for y in 0..p.h {
            let fy = y as f64 / ph_den;
            let row_cab = mix(pal.cab_top, pal.cab_bot, fy);
            for x in 0..p.w {
                let diag = ((x as f64 * 0.14 + y as f64 * 0.22 - self.bg_t * 0.55).sin() * 0.5
                    + 0.5)
                    .powi(4);
                let c = mix(row_cab, pal.cab_trim, diag * (0.06 + work * 0.05));
                p.set(x as f64, y as f64, c, false);
            }
        }

        // 2. Animated subtle matrix well backdrop (diagonal wave shimmer across geometric tiles)
        let wave_amp = if at_rest {
            0.16 + n * 0.10
        } else {
            0.22 + work * 0.24 + n * 0.12
        };
        for r in 0..lay.rows {
            let fy = r as f64 / lay.rows.max(1) as f64;
            let row_well = mix(pal.well_top, pal.well_bot, fy);
            let py0 = lay.oy + r * lay.bh;
            for c in 0..lay.cols {
                let checker = if (r + c) % 2 == 0 { 0.07 } else { 0.0 };
                let wave =
                    ((c as f64 * 0.42 - r as f64 * 0.34 - self.bg_t).sin() * 0.5 + 0.5).powi(3);
                let tile_c = mix(row_well, pal.well_wave, checker + wave * wave_amp);
                let px0 = lay.ox + c * lay.bw;
                for dy in 0..lay.bh {
                    for dx in 0..lay.bw {
                        put_i(p, (px0 + dx) as i32, (py0 + dy) as i32, tile_c, false);
                    }
                }
            }
        }

        // Subtle glowing center seam on dual ultra-wide collaborative matrix (120x5)
        if lay.dual {
            let mid_x = (lay.ox + (lay.cols / 2) * lay.bw) as i32;
            let pulse = 0.45 + 0.35 * (d.t * 0.14).sin();
            let seam_c = mix(pal.seam, pal.rail_hi, self.rail_flash * 0.5 + pulse * 0.22);
            for y in lay.oy..(lay.oy + wh) {
                if y % 2 == 0 {
                    blend_px(p, (mid_x - 1) as f64, y as f64, seam_c, 0.45, false);
                    blend_px(p, mid_x as f64, y as f64, seam_c, 0.45, false);
                }
            }
        }

        // 3. Soft vertical drop-trail ribbons behind fast-falling pieces (levels 6..10)
        if !at_rest && work > 0.48 {
            let trail_h = (2.0 + work * 4.5).round() as i32 * lay.bh as i32;
            let trail_alpha = (work - 0.48) * (0.42 + n * 0.28);
            for ap in self.active.iter().flatten() {
                let tone = pal.pieces[ap.kind];
                let sub_y = if self.fits_in(ap.kind, ap.rot, ap.x, ap.y + 1, ap.col_lo, ap.col_hi) {
                    (ap.drop_acc.clamp(0.0, 0.999) * lay.bh as f64).round() as i32
                } else {
                    0
                };
                for (dx, dy) in SHAPES[ap.kind][ap.rot] {
                    let gx = ap.x + dx;
                    let gy = ap.y + dy;
                    if gx < 0 || gx >= lay.cols as i32 {
                        continue;
                    }
                    let bx = (lay.ox + gx as usize * lay.bw) as i32;
                    let by = lay.oy as i32 + gy * lay.bh as i32 + sub_y;
                    for ty in 1..=trail_h {
                        let py = by - ty;
                        if py < lay.oy as i32 || py >= (lay.oy + wh) as i32 {
                            continue;
                        }
                        let gr = (py - lay.oy as i32) as usize / lay.bh;
                        if self.board[gr * lay.cols + gx as usize] != 0 {
                            continue;
                        }
                        let fade = (1.0 - ty as f64 / (trail_h + 1) as f64).powi(2);
                        for sx in 0..lay.bw {
                            if n > 0.35 {
                                add_px(
                                    p,
                                    (bx + sx as i32) as f64,
                                    py as f64,
                                    tone.glow,
                                    trail_alpha * fade,
                                );
                            } else {
                                blend_px(
                                    p,
                                    (bx + sx as i32) as f64,
                                    py as f64,
                                    tone.hi,
                                    trail_alpha * fade * 0.65,
                                    false,
                                );
                            }
                        }
                    }
                }
            }
        }

        // 4. Night crystal edge bloom behind settled skyline & active pieces
        if n > 0.28 && lay.bh >= 2 {
            for ap in self.active.iter().flatten() {
                let tone = pal.pieces[ap.kind];
                let cx = lay.ox as f64 + (ap.x as f64 + 1.5) * lay.bw as f64;
                let cy = lay.oy as f64 + (ap.y as f64 + 1.0 + ap.drop_acc) * lay.bh as f64;
                soft_orb(p, cx, cy, lay.bw as f64 * 1.9, tone.glow, n * 0.24, true);
            }
        }
        for lg in &self.lock_glows {
            let cx = lay.ox as f64 + (lg.col as f64 + 0.5) * lay.bw as f64;
            let cy = lay.oy as f64 + (lg.row as f64 + 0.5) * lay.bh as f64;
            soft_orb(
                p,
                cx,
                cy,
                (lay.bw as f64 * 1.25).clamp(2.0, 6.0),
                pal.pieces[lg.kind % 7].glow,
                lg.life * (0.24 + n * 0.28),
                true,
            );
        }

        // 5. Glowing neon well side frame rails (flare white-gold on line clears!)
        let rail_pulse = 0.5 + 0.5 * (self.bg_t * 0.8).sin();
        let rail_base = mix(
            pal.rail,
            pal.rail_hi,
            rail_pulse * 0.24 + self.rail_flash * 0.65,
        );
        let rail_glow = mix(rail_base, pal.laser_gold, self.rail_flash * 0.72);
        if lay.ox > 0 {
            for y in lay.oy..(lay.oy + wh) {
                let edge_hi = ((y as f64 * 0.28 - self.bg_t).sin() * 0.5 + 0.5).powi(4);
                let c = mix(rail_glow, pal.rail_hi, edge_hi * 0.35);
                put_i(p, (lay.ox - 1) as i32, y as i32, c, true);
            }
        }
        if lay.ox + ww < p.w {
            for y in lay.oy..(lay.oy + wh) {
                let edge_hi = ((y as f64 * 0.28 + self.bg_t).sin() * 0.5 + 0.5).powi(4);
                let c = mix(rail_glow, pal.rail_hi, edge_hi * 0.35);
                put_i(p, (lay.ox + ww) as i32, y as i32, c, true);
            }
        }

        // Steady glowing top corner cabinet LEDs (exempt from sepia waiting tone!)
        let corner_lamp = mix(pal.rail_hi, 0xffe48c, 0.42 + self.rail_flash * 0.58);
        if lay.ox > 0 {
            p.lamp((lay.ox - 1) as f64, lay.oy as f64, corner_lamp);
        }
        if lay.ox + ww < p.w {
            p.lamp((lay.ox + ww) as f64, lay.oy as f64, corner_lamp);
        }

        // 6. Settled board blocks + sweeping white-gold horizontal laser clear dissolve!
        let smoke_garbage = self.k_smoke > 0.42;
        let garbage_shift = (self.garbage_phase.floor() as usize) % lay.cols.max(1);
        for r in 0..lay.rows {
            let by = (lay.oy + r * lay.bh) as i32;
            for c in 0..lay.cols {
                let cw = self
                    .clearing
                    .iter()
                    .find(|w| w.row == r && c >= w.col_lo && c < w.col_hi);
                let bx = (lay.ox + c * lay.bw) as i32;
                if let Some(wave) = cw {
                    let span = (wave.col_hi - wave.col_lo).max(1) as f64;
                    let head = wave.col_lo as f64 + wave.progress * (span + 1.5);
                    let cf = c as f64;
                    if cf + 1.0 < head - 1.2 {
                        // Already dissolved behind laser head: faint fading ember glow
                        let ember = clamp01(1.0 - (head - 1.2 - cf) * 0.35) * (1.0 - wave.progress);
                        if ember > 0.06 {
                            let col = mix(pal.well_bot, pal.laser_gold, ember * 0.7);
                            for dx in 0..lay.bw {
                                blend_px(
                                    p,
                                    (bx + dx as i32) as f64,
                                    by as f64,
                                    col,
                                    ember * 0.75,
                                    false,
                                );
                            }
                        }
                        continue;
                    }
                    let dist_head = (cf - head).abs();
                    if dist_head <= 1.35 {
                        // Incandescent laser beam head!
                        for dy in 0..lay.bh {
                            for dx in 0..lay.bw {
                                put_i(p, bx + dx as i32, by + dy as i32, 0xffffff, true);
                            }
                        }
                        soft_orb(
                            p,
                            bx as f64 + lay.bw as f64 * 0.5,
                            by as f64 + lay.bh as f64 * 0.5,
                            (lay.bw as f64 * 1.5).clamp(2.2, 6.0),
                            pal.laser_gold,
                            0.55 + n * 0.35,
                            true,
                        );
                        continue;
                    }
                    // Ahead of laser head: bright pulsing gold-white charged block
                    let cell = self.board[r * lay.cols + c];
                    let tone = if (1..=7).contains(&cell) {
                        pal.pieces[(cell - 1) as usize]
                    } else {
                        pal.pieces[c % 7]
                    };
                    let pulse = 0.58 + 0.32 * (wave.progress * TAU * 3.0).sin().abs();
                    Self::draw_block(p, bx, by, lay.bw, lay.bh, tone, n, pulse, 1.0, self.k_blue);
                    continue;
                }

                // Sliding cracked stone garbage row along bottom under Smoke tint
                if smoke_garbage && r == lay.rows - 1 {
                    let gc = (c + garbage_shift) % lay.cols.max(1);
                    if gc != lay.cols / 2 {
                        Self::draw_stone_block(p, bx, by, lay.bw, lay.bh, &pal, gc);
                        continue;
                    }
                }

                let cell = self.board[r * lay.cols + c];
                if cell == 0 {
                    continue;
                }
                if cell == 8 {
                    Self::draw_stone_block(p, bx, by, lay.bw, lay.bh, &pal, c);
                    continue;
                }
                let tone = pal.pieces[(cell - 1).min(6) as usize];
                let flash = self
                    .lock_glows
                    .iter()
                    .find(|lg| lg.col == c && lg.row == r)
                    .map_or(0.0, |lg| lg.life);
                let diag = (c as f64 * 0.48 + r as f64 * 0.38 - self.sheen_t)
                    .sin()
                    .max(0.0);
                let sheen = diag.powi(5) * if at_rest { 0.92 } else { 0.42 };
                Self::draw_block(
                    p,
                    bx,
                    by,
                    lay.bw,
                    lay.bh,
                    tone,
                    n,
                    flash,
                    sheen,
                    self.k_blue,
                );
            }
        }

        // 7. Active smoothly-interpolated falling tetromino(es)
        for ap in self.active.iter().flatten() {
            let tone = pal.pieces[ap.kind];
            let can_fall = self.fits_in(ap.kind, ap.rot, ap.x, ap.y + 1, ap.col_lo, ap.col_hi);
            let sub_y = if can_fall {
                (ap.drop_acc.clamp(0.0, 0.999) * lay.bh as f64).round() as i32
            } else {
                0
            };
            let min_py = lay.oy as i32;
            let max_py = (lay.oy + wh) as i32;
            for (dx, dy) in SHAPES[ap.kind][ap.rot] {
                let gx = ap.x + dx;
                let gy = ap.y + dy;
                if gx < ap.col_lo as i32 || gx >= ap.col_hi as i32 {
                    continue;
                }
                let bx = (lay.ox + gx as usize * lay.bw) as i32;
                let by = lay.oy as i32 + gy * lay.bh as i32 + sub_y;
                if by + lay.bh as i32 <= min_py || by >= max_py {
                    continue;
                }
                let clip_top = (min_py - by).max(0) as usize;
                let draw_h = (lay.bh.saturating_sub(clip_top))
                    .min((max_py - (by + clip_top as i32)).max(0) as usize);
                if draw_h == lay.bh {
                    Self::draw_block(p, bx, by, lay.bw, lay.bh, tone, n, 0.08, 0.42, self.k_blue);
                } else if draw_h > 0 {
                    for sy in 0..draw_h {
                        for sx in 0..lay.bw {
                            put_i(
                                p,
                                bx + sx as i32,
                                by + clip_top as i32 + sy as i32,
                                tone.base,
                                true,
                            );
                        }
                    }
                }
            }
        }

        // 8. Illuminated cabinet HUD panels (HOLD, NEXT 1/2, LED combo/speed meters, level pips, companions)
        let hold_k = self.hold_kind.unwrap_or(0);
        let next1 = self.queue.first().copied().unwrap_or(1);
        let next2 = self.queue.get(1).copied().unwrap_or(2);
        let speed_fill = if at_rest {
            0.12
        } else {
            clamp01(d.level / 10.0)
        };
        let combo_fill =
            clamp01(
                self.combo_meter
                    .max(if at_rest { 0.08 } else { 0.14 + work * 0.22 }),
            );

        if lay.hud_sides {
            let lw = lay.ox.saturating_sub(1) as i32;
            let rx0 = (lay.ox + ww + 1) as i32;
            let rw = p.w.saturating_sub(lay.ox + ww + 1) as i32;
            let ph_i = p.h as i32;

            // Outer gleaming cabinet bevel trim
            for y in 0..ph_i {
                put_i(p, 0, y, pal.cab_trim, true);
                put_i(p, (p.w - 1) as i32, y, pal.cab_trim, true);
            }

            if ph_i >= 20 {
                // Full 40x12 (80x24 px) side HUD cabinets!
                let box_w = (lw - 3).clamp(8, 12);
                let lbx = 2 + ((lw - 3 - box_w) / 2).max(0);
                // Left: HOLD preview window
                Self::draw_preview_box(p, lbx, 2, box_w, 7, hold_k, &pal, n, true);

                // Left: dual climbing LED meters (SPEED & COMBO)
                let meter_y = 11;
                let meter_h = (ph_i - meter_y - 2).clamp(4, 12);
                Self::draw_v_meter(p, lbx + 1, meter_y, 2, meter_h, speed_fill, &pal, 0.0);
                Self::draw_v_meter(
                    p,
                    lbx + 4,
                    meter_y,
                    2,
                    meter_h,
                    combo_fill,
                    &pal,
                    self.rail_flash,
                );

                // Left: companion slots 2 & 3 activity bars + glowing badge
                for (idx, slot) in [2usize, 3usize].iter().enumerate() {
                    let cx = lbx + 7 + idx as i32 * 2;
                    if cx + 1 < lw {
                        if let Some((col, is_beckon, busy)) =
                            self.mate_color(*slot, d.t, &pal, at_rest)
                        {
                            let bh_lit =
                                ((0.25 + busy * 0.75) * (meter_h - 2) as f64).ceil() as i32;
                            for i in 0..(meter_h - 2) {
                                let y = meter_y + meter_h - 1 - i;
                                put_i(p, cx, y, if i < bh_lit { col } else { pal.meter_off }, true);
                            }
                            p.lamp(
                                cx as f64,
                                meter_y as f64,
                                if is_beckon { 0xffe066 } else { col },
                            );
                        } else {
                            // Subtle score/lines activity pip column when slot empty
                            let lines_f = ((self.lines_cleared as f64 * 0.14 + idx as f64 * 0.3)
                                .fract())
                            .max(0.15);
                            Self::draw_v_meter(
                                p,
                                cx,
                                meter_y + 2,
                                1,
                                meter_h - 2,
                                lines_f * speed_fill,
                                &pal,
                                self.rail_flash * 0.5,
                            );
                        }
                    }
                }

                // Right: NEXT 1 & NEXT 2 preview windows
                let rbox_w = (rw - 3).clamp(8, 12);
                let rbx = rx0 + 1 + ((rw - 3 - rbox_w) / 2).max(0);
                Self::draw_preview_box(p, rbx, 2, rbox_w, 6, next1, &pal, n, true);
                Self::draw_preview_box(p, rbx, 9, rbox_w, 6, next2, &pal, n, false);

                // Right: pulsing 10-LED level bank (2 rows of 5!)
                let pip_y = 17;
                let lit_lvl = d.level.round() as i32;
                let pulse = 0.5 + 0.5 * (d.t * 0.20).sin();
                for i in 0..10 {
                    let pr = i / 5;
                    let pc = i % 5;
                    let px = rbx + 1 + pc * 2;
                    let py = pip_y + pr * 2;
                    let on = i < lit_lvl;
                    let c = if on {
                        let base = if i < 4 {
                            pal.meter_low
                        } else if i < 7 {
                            pal.meter_mid
                        } else {
                            pal.meter_hi
                        };
                        if i + 1 == lit_lvl && !at_rest {
                            mix(base, 0xffffff, pulse * 0.55)
                        } else {
                            base
                        }
                    } else {
                        pal.meter_off
                    };
                    if py < ph_i - 1 {
                        put_i(p, px, py, c, true);
                    }
                }

                // Right: companion slots 0 & 1 mini-tetromino badges
                let badge_y = (pip_y + 5).min(ph_i - 2);
                for slot in 0..2 {
                    if let Some((col, is_beckon, _)) = self.mate_color(slot, d.t, &pal, at_rest) {
                        let bx = rbx + slot as i32 * 5;
                        p.lamp(
                            bx as f64,
                            badge_y as f64,
                            if is_beckon { 0xffe066 } else { col },
                        );
                        put_i(p, bx + 1, badge_y, col, true);
                        put_i(p, bx + 2, badge_y, mix(col, 0xffffff, 0.35), true);
                        put_i(p, bx + 1, badge_y - 1, col, true);
                    }
                }
            } else {
                // Compact wide-band HUD cabinets (120x5 -> 240x10 px)
                let box_w = (lw - 3).clamp(8, 12);
                let lbx = 2 + ((lw - 3 - box_w) / 2).max(0);
                Self::draw_preview_box(
                    p,
                    lbx,
                    1,
                    box_w,
                    (ph_i - 4).clamp(4, 6),
                    hold_k,
                    &pal,
                    n,
                    true,
                );
                // Horizontal combo/speed LED bar below HOLD
                let bar_y = (ph_i - 2).max(0);
                let lit_s = (speed_fill * box_w as f64).ceil() as i32;
                let lit_c = (combo_fill * box_w as f64).ceil() as i32;
                for i in 0..box_w {
                    let frac = i as f64 / (box_w.max(2) - 1) as f64;
                    let mc = if frac < 0.45 {
                        pal.meter_low
                    } else if frac < 0.78 {
                        pal.meter_mid
                    } else {
                        pal.meter_hi
                    };
                    put_i(
                        p,
                        lbx + i,
                        bar_y - 1,
                        if i < lit_s { mc } else { pal.meter_off },
                        true,
                    );
                    put_i(
                        p,
                        lbx + i,
                        bar_y,
                        if i < lit_c {
                            mix(mc, 0xffffff, self.rail_flash * 0.5)
                        } else {
                            pal.meter_off
                        },
                        true,
                    );
                }

                let rbox_w = (rw - 3).clamp(8, 12);
                let rbx = rx0 + 1 + ((rw - 3 - rbox_w) / 2).max(0);
                Self::draw_preview_box(
                    p,
                    rbx,
                    1,
                    rbox_w,
                    (ph_i - 4).clamp(4, 6),
                    next1,
                    &pal,
                    n,
                    true,
                );
                // Companion pips + level pips along bottom right HUD
                for slot in 0..4 {
                    let px = rbx + slot as i32 * 3;
                    if let Some((col, is_beckon, _)) = self.mate_color(slot, d.t, &pal, at_rest) {
                        p.lamp(
                            px as f64,
                            bar_y as f64,
                            if is_beckon { 0xffe066 } else { col },
                        );
                        put_i(p, px + 1, bar_y, col, true);
                    } else {
                        let on = (slot as f64 + 1.0) * 2.4 <= d.level;
                        put_i(
                            p,
                            px,
                            bar_y,
                            if on { pal.meter_mid } else { pal.meter_off },
                            true,
                        );
                    }
                }
            }
        } else if lay.top_marquee {
            // Tall TATE cabinet top marquee (22x50 -> 44x100 px)
            let mh = lay.oy as i32;
            let pw_i = p.w as i32;
            for x in 0..pw_i {
                put_i(p, x, 0, pal.cab_trim, true);
                put_i(p, x, mh - 1, rail_glow, true);
            }
            p.lamp(1.0, 0.0, corner_lamp);
            p.lamp((pw_i - 2) as f64, 0.0, corner_lamp);

            let box_h = (mh - 4).clamp(5, 7);
            if pw_i >= 38 {
                let bw_m = ((pw_i - 8) / 3).clamp(8, 12);
                let gap = ((pw_i - 4 - bw_m * 3) / 2).max(1);
                let x0 = 2;
                Self::draw_preview_box(p, x0, 1, bw_m, box_h, hold_k, &pal, n, true);
                Self::draw_preview_box(p, x0 + bw_m + gap, 1, bw_m, box_h, next1, &pal, n, true);
                Self::draw_preview_box(
                    p,
                    x0 + (bw_m + gap) * 2,
                    1,
                    bw_m,
                    box_h,
                    next2,
                    &pal,
                    n,
                    false,
                );
            } else {
                let bw_m = ((pw_i - 6) / 2).clamp(8, 12);
                Self::draw_preview_box(p, 2, 1, bw_m, box_h, hold_k, &pal, n, true);
                Self::draw_preview_box(p, pw_i - 2 - bw_m, 1, bw_m, box_h, next1, &pal, n, true);
            }
            // Horizontal glowing level + combo bar right above the well rim
            let bar_y = (mh - 2).max(1);
            let span = (pw_i - 4).max(1);
            let lit = (combo_fill.max(speed_fill * 0.75) * span as f64).ceil() as i32;
            for i in 0..span {
                let frac = i as f64 / (span.max(2) - 1) as f64;
                let col = if i < lit {
                    let b_col = if frac < 0.45 {
                        pal.meter_low
                    } else if frac < 0.78 {
                        pal.meter_mid
                    } else {
                        pal.meter_hi
                    };
                    mix(b_col, 0xffffff, self.rail_flash * 0.5)
                } else {
                    pal.meter_off
                };
                put_i(p, 2 + i, bar_y, col, true);
            }
            // Companion LEDs across marquee bar
            for slot in 0..4 {
                if let Some((col, is_beckon, _)) = self.mate_color(slot, d.t, &pal, at_rest) {
                    let mx = 4 + slot as i32 * ((span - 4).max(4) / 4);
                    p.lamp(
                        mx as f64,
                        (mh - 3).max(1) as f64,
                        if is_beckon { 0xffe066 } else { col },
                    );
                }
            }
        }

        // Slim edge climbing LED power bars on 15x4, 24x8, and flanking tall 22x50!
        if lay.slim_bars {
            let bh_m = wh as i32;
            let oy_i = lay.oy as i32;
            Self::draw_v_meter(p, 0, oy_i, 1, bh_m, combo_fill, &pal, self.rail_flash);
            Self::draw_v_meter(p, (p.w - 1) as i32, oy_i, 1, bh_m, speed_fill, &pal, 0.0);
            for slot in 0..4 {
                if let Some((col, is_beckon, _)) = self.mate_color(slot, d.t, &pal, at_rest) {
                    let sx = if slot % 2 == 0 { 0.0 } else { (p.w - 1) as f64 };
                    let sy = (lay.oy + 1 + (slot / 2) * (wh / 3).max(2)).min(p.h - 1) as f64;
                    p.lamp(sx, sy, if is_beckon { 0xffe066 } else { col });
                }
            }
        } else if !lay.hud_sides && !lay.top_marquee {
            // Ultra-tiny 6x3 companion corner lamps
            for slot in 0..4 {
                if let Some((col, is_beckon, _)) = self.mate_color(slot, d.t, &pal, at_rest) {
                    let sx = if slot % 2 == 0 { 0.0 } else { (p.w - 1) as f64 };
                    let sy = (slot / 2).min(p.h - 1) as f64;
                    p.lamp(sx, sy, if is_beckon { 0xffe066 } else { col });
                }
            }
        }

        // 9. Zone Freeze icy glint wave across the glass on Blue tint
        if self.k_blue > 0.14 {
            let glint_pos = (d.t * 0.22).rem_euclid((lay.cols + lay.rows) as f64 + 6.0) - 3.0;
            for r in 0..lay.rows {
                let by = lay.oy + r * lay.bh;
                for c in 0..lay.cols {
                    let diag = c as f64 + r as f64 * 0.7;
                    let dist = (diag - glint_pos).abs();
                    if dist < 1.1 {
                        let a = (1.0 - dist / 1.1) * self.k_blue * 0.36;
                        let bx = lay.ox + c * lay.bw;
                        blend_px(p, bx as f64, by as f64, pal.frost, a, false);
                    }
                }
            }
        }

        // === BRAILLE OVERLAY PASS (strictly over empty non-`keep` cells via `safe_dot`!) ===

        // 10. Soft ambient starry sparkles inside dark night well/cabinet background
        if n > 0.25 {
            let star_n = ((p.w * p.h) / 55).clamp(4, 42);
            for i in 0..star_n {
                let fi = i as f64;
                let sx = hash1(fi * 37.3 + self.seed * 4.1) * p.dw as f64;
                let sy = (hash1(fi * 71.9 + self.seed * 2.7) * p.dh as f64 - self.bg_t * 1.4)
                    .rem_euclid(p.dh as f64);
                let tw = (0.5 + 0.5 * (self.sheen_t * 0.8 + fi * 1.9).sin()).powi(2);
                if tw > 0.32 {
                    let sc = mix(pal.well_top, pal.star, n * tw * 0.72);
                    safe_dot(p, sx, sy, sc);
                }
            }
        }

        // 11. Crisp dotted ghost landing outline right beneath each active piece
        for ap in self.active.iter().flatten() {
            let gy = self.landing_y(ap.kind, ap.rot, ap.x, ap.y, ap.col_lo, ap.col_hi);
            if gy <= ap.y {
                continue;
            }
            let ghost = mix(pal.well_bot, pal.pieces[ap.kind].hi, 0.42 + n * 0.22);
            for (dx, dy) in SHAPES[ap.kind][ap.rot] {
                let gx = ap.x + dx;
                let gyy = gy + dy;
                if gyy < 0 || gyy >= lay.rows as i32 || gx < 0 || gx >= lay.cols as i32 {
                    continue;
                }
                let bx = (lay.ox + gx as usize * lay.bw) as f64;
                let by_d = (lay.oy + gyy as usize * lay.bh) as f64 * 2.0;
                let bw_f = lay.bw as f64;
                let bh_d = lay.bh as f64 * 2.0;
                safe_dot(p, bx, by_d, ghost);
                safe_dot(p, bx + bw_f - 1.0, by_d, ghost);
                safe_dot(p, bx, by_d + bh_d - 1.0, ghost);
                safe_dot(p, bx + bw_f - 1.0, by_d + bh_d - 1.0, ghost);
            }
        }

        // 12. Colorful tumbling braille debris sparks from laser line clears
        for du in &self.dust {
            let base = if du.gold {
                pal.laser_gold
            } else if self.k_blue > 0.45 {
                pal.frost
            } else {
                pal.pieces[du.color_idx % 7].hi
            };
            let c = mix(base, 0xffffff, clamp01(du.life - 0.35));
            safe_dot(p, du.x, du.y, mix(pal.well_bot, c, clamp01(du.life * 1.45)));
        }

        // 13. Dusty wisps drifting gently under Smoke tint
        if self.k_smoke > 0.16 {
            let wisp_n = ((p.w * p.h) / 48).clamp(4, 30);
            for i in 0..wisp_n {
                let fi = i as f64;
                let wx = (hash1(fi * 53.1 + self.seed) * p.dw as f64 + d.t * 0.22)
                    .rem_euclid(p.dw as f64);
                let wy = (hash1(fi * 89.7 + self.seed) * p.dh as f64 - d.t * 0.14)
                    .rem_euclid(p.dh as f64);
                safe_dot(
                    p,
                    wx,
                    wy,
                    mix(pal.well_top, pal.stone_hi, self.k_smoke * 0.55),
                );
            }
        }
    }
}

impl Scene for Tetris {
    fn dials(&mut self) -> &mut Dials {
        &mut self.ps.dials
    }

    fn ensure(&mut self, columns: usize, rows: usize) {
        let changed = self.ps.ensure(columns, rows);
        let d = self.ps.frame_dials();
        let lay = Layout::for_painter(columns * 2, rows * 2, d.tall);
        if changed || lay != self.lay {
            self.reset_board(lay);
        }
    }

    fn step(&mut self) {
        let d = self.ps.step();
        if d.columns == 0 || d.rows == 0 {
            return;
        }
        let lay = Layout::for_painter(d.columns * 2, d.rows * 2, d.tall);
        if lay != self.lay {
            self.reset_board(lay);
        }
        let at_rest = self.ps.dials.at_rest();
        let work = work_factor(&self.ps.dials, d.level);
        self.crew
            .update(&self.ps.dials.agents, self.ps.dials.coverage_boost);
        self.k_smoke = ease_tint(self.k_smoke, d.tint == Tint::Smoke);
        self.k_blue = ease_tint(self.k_blue, d.tint == Tint::Blue);

        self.sheen_t += if at_rest { 0.042 } else { 0.08 + work * 0.13 };
        self.bg_t += if at_rest { 0.025 } else { 0.06 + work * 0.14 };
        if self.k_smoke > 0.25 && !self.ps.dials.waiting {
            self.garbage_phase += 0.06;
        }

        self.rail_flash = (self.rail_flash - 0.085).max(0.0);
        let combo_floor = if at_rest { 0.08 } else { 0.10 + work * 0.16 };
        self.combo_meter = approach(self.combo_meter, combo_floor, 0.018);

        for lg in &mut self.lock_glows {
            lg.life -= 0.16;
        }
        self.lock_glows.retain(|lg| lg.life > 0.0);

        for du in &mut self.dust {
            du.x += du.vx;
            du.y += du.vy;
            du.vy += 0.10;
            du.life -= 0.042;
        }
        self.dust.retain(|du| du.life > 0.0);

        if self.ps.dials.waiting {
            return;
        }

        // Advance sweeping horizontal laser clear waves & collapse completed rows per zone
        if !self.clearing.is_empty() {
            let sweep_speed = 0.11 + work * 0.13;
            let mut spark_jobs = Vec::new();
            let mut finished_zones: Vec<(usize, usize)> = Vec::new();
            for cw in &mut self.clearing {
                cw.progress += sweep_speed;
                let span = (cw.col_hi - cw.col_lo).max(1) as f64;
                let head_col = (cw.col_lo as f64 + cw.progress * span)
                    .floor()
                    .clamp(cw.col_lo as f64, cw.col_hi as f64)
                    as usize;
                while cw.last_spark_col < head_col && cw.last_spark_col < cw.col_hi {
                    spark_jobs.push((cw.row, cw.last_spark_col, cw.multi));
                    cw.last_spark_col += 1;
                }
                if cw.progress >= 1.0 && !finished_zones.contains(&(cw.col_lo, cw.col_hi)) {
                    finished_zones.push((cw.col_lo, cw.col_hi));
                }
            }
            for (r, c, multi) in spark_jobs {
                self.spawn_clear_sparks(r, c, multi);
            }
            for (lo, hi) in finished_zones {
                let rows_done: Vec<usize> = self
                    .clearing
                    .iter()
                    .filter(|w| w.col_lo == lo && w.col_hi == hi && w.progress >= 1.0)
                    .map(|w| w.row)
                    .collect();
                if !rows_done.is_empty() {
                    let cols = self.lay.cols;
                    let rows = self.lay.rows;
                    let mut dst = rows;
                    let mut col_buf = vec![0u8; (hi - lo) * rows];
                    for r in (0..rows).rev() {
                        if !rows_done.contains(&r) {
                            dst -= 1;
                            let src_s = r * cols + lo;
                            let dst_s = dst * (hi - lo);
                            col_buf[dst_s..dst_s + (hi - lo)]
                                .copy_from_slice(&self.board[src_s..src_s + (hi - lo)]);
                        }
                    }
                    for r in 0..rows {
                        let dst_s = r * cols + lo;
                        let src_s = r * (hi - lo);
                        self.board[dst_s..dst_s + (hi - lo)]
                            .copy_from_slice(&col_buf[src_s..src_s + (hi - lo)]);
                    }
                }
            }
            self.clearing.retain(|cw| cw.progress < 1.0);
        }

        // At rest: settle any mid-air piece into a tidy calm low mosaic skyline, then idle peacefully
        if at_rest {
            for slot in 0..2 {
                if let Some(mut ap) = self.active[slot].take() {
                    ap.rot = ap.target_rot;
                    ap.x = ap.target_x;
                    ap.y = self.landing_y(ap.kind, ap.rot, ap.x, ap.y, ap.col_lo, ap.col_hi);
                    self.lock_piece(ap);
                }
            }
            if !self.was_resting && self.clearing.is_empty() {
                self.seed_idle_skyline();
            }
            self.was_resting = true;
            return;
        }
        self.was_resting = false;

        let slot_count = if self.lay.dual { 2 } else { 1 };
        let base_rate = lerp(0.11, 0.56, work) + work * work * 0.92;
        for slot in 0..slot_count {
            let (lo, hi) = self.zone_bounds(slot);
            if self.zone_clearing(lo, hi) {
                continue;
            }
            if self.active[slot].is_none() {
                self.spawn_in_slot(slot);
                continue;
            }
            // Subtle phase offset between left and right collaborative pieces
            let rate = if slot == 1 {
                base_rate * 0.94
            } else {
                base_rate
            };
            if let Some(ap) = &mut self.active[slot] {
                ap.drop_acc += rate;
            }
            let ticks = self.active[slot]
                .as_ref()
                .map_or(0, |ap| (ap.drop_acc.floor() as usize).min(3));
            if let Some(ap) = &mut self.active[slot] {
                ap.drop_acc -= ticks as f64;
            }
            let span = hi.saturating_sub(lo);
            let slides = (span / 4).clamp(3, 6);

            for _ in 0..ticks {
                let Some(mut ap) = self.active[slot].take() else {
                    break;
                };
                // Fast top positioning: up to 2 rotations & 3..6 lateral slides per drop
                for _ in 0..2 {
                    if ap.rot != ap.target_rot {
                        let next_r = (ap.rot + 1) % 4;
                        if self.fits_in(ap.kind, next_r, ap.x, ap.y, ap.col_lo, ap.col_hi) {
                            ap.rot = next_r;
                        }
                    }
                }
                for _ in 0..slides {
                    if ap.x < ap.target_x
                        && self.fits_in(ap.kind, ap.rot, ap.x + 1, ap.y, ap.col_lo, ap.col_hi)
                    {
                        ap.x += 1;
                    } else if ap.x > ap.target_x
                        && self.fits_in(ap.kind, ap.rot, ap.x - 1, ap.y, ap.col_lo, ap.col_hi)
                    {
                        ap.x -= 1;
                    }
                }
                if self.fits_in(ap.kind, ap.rot, ap.x, ap.y + 1, ap.col_lo, ap.col_hi) {
                    ap.y += 1;
                    self.active[slot] = Some(ap);
                } else {
                    self.lock_piece(ap);
                    break;
                }
            }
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
