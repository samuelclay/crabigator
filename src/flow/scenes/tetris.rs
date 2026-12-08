//! Tetris: autonomous smart-stacking tetromino well. Day renders warm matte
//! Bauhaus ceramic tiles; night transforms into hollow neon Lumines crystals
//! on obsidian glass. Idle rests calmly with a low shimmering skyline and no
//! falling piece; high levels unleash brisk back-to-back multi-line clears
//! dissolving into sparkling braille dust.

use crate::flow::cells::{Cells, Rng};
use crate::flow::crew::{beckon, failed, resting, Crew};
use crate::flow::palette::tint_to;
use crate::flow::pixel_scene::{Painter, PixelDials, PixelScene};
use crate::flow::pixels::{clamp01, hash1, mix};
use crate::flow::scene::{Dials, Scene, SceneDef, Tint};
use crate::flow::scenes::common::{
    active_hue, add_px, apply_tints, blend_px, companion_color, custom_def, ease_tint, shift_hue,
    wash_tint, work_factor,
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

const NAT_COLORS: [u32; 7] = [
    0x33c8e6, // I cyan
    0xf2c938, // O gold
    0xa95ee8, // T violet
    0x48cf70, // S emerald
    0xe85046, // Z coral
    0x447ee8, // J azure
    0xf08c32, // L amber
];

/// Analogous offsets around the session hue so the entire board shifts boldly
/// while every tetromino remains distinguishable.
const HUE_OFFSETS: [f64; 7] = [-58.0, -34.0, -14.0, 0.0, 18.0, 42.0, 68.0];

#[derive(Clone, Debug)]
struct ActivePiece {
    kind: usize,
    rot: usize,
    x: i32,
    y: i32,
    target_rot: usize,
    target_x: i32,
}

#[derive(Clone, Debug)]
struct Dust {
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    life: f64,
    color_idx: usize,
}

#[derive(Debug)]
struct Tetris {
    ps: PixelScene,
    seed: f64,
    rng: Rng,
    crew: Crew,
    cols: usize,
    rows: usize,
    board: Vec<u8>, // 0 = empty, 1..=7 = piece color index + 1, 8 = smoke garbage
    active: Option<ActivePiece>,
    bag: Vec<usize>,
    clearing: Vec<usize>,
    clear_timer: f64,
    lock_flash: Vec<(usize, usize)>,
    lock_timer: f64,
    drop_acc: f64,
    sheen_t: f64,
    k_smoke: f64,
    k_blue: f64,
    dust: Vec<Dust>,
}

struct Layout {
    bw: usize,
    bh: usize,
    cols: usize,
    rows: usize,
    ox: usize,
    oy: usize,
}

impl Layout {
    fn for_painter(pw: usize, ph: usize, tall: bool) -> Self {
        let (bw, bh) = if ph <= 10 {
            (2, 1)
        } else if pw >= 54 && ph >= 18 && !tall {
            (3, 2)
        } else if tall && pw >= 34 && ph >= 48 {
            (3, 2)
        } else {
            (2, 1)
        };
        let max_cols = pw.saturating_sub(4) / bw;
        let cols = if tall {
            max_cols.clamp(6, 12)
        } else if pw >= 120 {
            max_cols.clamp(10, 26)
        } else if pw >= 56 {
            max_cols.clamp(8, 16)
        } else {
            max_cols.clamp(6, 12)
        };
        let rows = (ph.saturating_sub(1) / bh).clamp(5, 36);
        let used_w = cols * bw;
        let used_h = rows * bh;
        let ox = (pw.saturating_sub(used_w)) / 2;
        let oy = ph.saturating_sub(used_h);
        Self {
            bw,
            bh,
            cols,
            rows,
            ox,
            oy,
        }
    }
}

impl Tetris {
    fn new(seed: f64) -> Self {
        Self {
            ps: PixelScene::new(seed),
            seed,
            rng: Rng::new(seed * 29.0 + 7.0),
            crew: Crew::new(4, 24.0, 32.0),
            cols: 0,
            rows: 0,
            board: Vec::new(),
            active: None,
            bag: Vec::new(),
            clearing: Vec::new(),
            clear_timer: 0.0,
            lock_flash: Vec::new(),
            lock_timer: 0.0,
            drop_acc: 0.0,
            sheen_t: seed * 1.9,
            k_smoke: 0.0,
            k_blue: 0.0,
            dust: Vec::new(),
        }
    }

    fn reset_board(&mut self, cols: usize, rows: usize) {
        self.cols = cols;
        self.rows = rows;
        self.board = vec![0; cols * rows];
        self.active = None;
        self.clearing.clear();
        self.clear_timer = 0.0;
        self.lock_flash.clear();
        self.lock_timer = 0.0;
        self.dust.clear();
        // Seed a tranquil low 1–2 row skyline so idle always looks curated and inviting
        if rows >= 4 {
            let bot = rows - 1;
            for c in 0..cols {
                let h = hash1(c as f64 * 17.3 + self.seed * 5.0);
                if h > 0.14 {
                    self.board[bot * cols + c] = 1 + ((c + (h * 7.0) as usize) % 7) as u8;
                }
                if rows >= 6 && h > 0.58 {
                    self.board[(bot - 1) * cols + c] = 1 + ((c * 3 + 2) % 7) as u8;
                }
            }
            // Leave at least one notch open in the bottom row so it doesn't flash immediately
            let gap = ((self.seed.abs() as usize) + cols / 2) % cols;
            self.board[bot * cols + gap] = 0;
            if rows >= 6 {
                self.board[(bot - 1) * cols + gap] = 0;
            }
        }
    }

    fn next_kind(&mut self) -> usize {
        if self.bag.is_empty() {
            self.bag = vec![0, 1, 2, 3, 4, 5, 6];
            for i in (1..self.bag.len()).rev() {
                let j = (self.rng.int() as usize) % (i + 1);
                self.bag.swap(i, j);
            }
        }
        self.bag.pop().unwrap_or(0)
    }

    fn fits(&self, kind: usize, rot: usize, px: i32, py: i32) -> bool {
        for (dx, dy) in SHAPES[kind][rot] {
            let x = px + dx;
            let y = py + dy;
            if x < 0 || x >= self.cols as i32 || y >= self.rows as i32 {
                return false;
            }
            if y >= 0 && self.board[y as usize * self.cols + x as usize] != 0 {
                return false;
            }
        }
        true
    }

    fn landing_y(&self, kind: usize, rot: usize, px: i32, start_y: i32) -> i32 {
        let mut y = start_y;
        while self.fits(kind, rot, px, y + 1) {
            y += 1;
        }
        y
    }

    /// Pick the best `(rot, x)` minimizing holes, height, and bumpiness while maximizing clears.
    fn choose_target(&self, kind: usize) -> (usize, i32) {
        let mut best_score = f64::INFINITY;
        let mut best = (0usize, (self.cols as i32 - 3) / 2);
        let mut tmp = self.board.clone();
        let cols = self.cols;
        let rows = self.rows;

        for rot in 0..4 {
            for px in -2..(cols as i32 + 1) {
                if !self.fits(kind, rot, px, -2) {
                    continue;
                }
                let py = self.landing_y(kind, rot, px, -2);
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
                    for r in 0..rows {
                        if (0..cols).all(|c| tmp[r * cols + c] != 0) {
                            clears += 1.0;
                        }
                    }
                    let mut heights = [0usize; 32];
                    let mut holes = 0.0;
                    let mut agg_h = 0.0;
                    let mut max_h = 0usize;
                    for c in 0..cols.min(32) {
                        let mut seen = false;
                        for r in 0..rows {
                            let filled = tmp[r * cols + c] != 0;
                            if filled && !seen {
                                seen = true;
                                let h = rows - r;
                                heights[c] = h;
                                agg_h += h as f64;
                                max_h = max_h.max(h);
                            } else if !filled && seen {
                                holes += 1.0;
                            }
                        }
                    }
                    let mut bump = 0.0;
                    for c in 1..cols.min(32) {
                        bump += (heights[c] as f64 - heights[c - 1] as f64).abs();
                    }
                    let clear_bonus = if clears >= 4.0 {
                        70.0
                    } else {
                        clears * clears * 8.5 + clears * 6.0
                    };
                    let score = holes * 10.5 + agg_h * 0.52 + bump * 1.15 + max_h as f64 * 1.45
                        - clear_bonus;
                    if score < best_score {
                        best_score = score;
                        best = (rot, px);
                    }
                }
                // Restore touched cells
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
        best
    }

    fn spawn_piece(&mut self) {
        // Keep stack cleanly below the top so play stays smooth even in 5-row tiny boxes
        let occupied_top = (0..self.rows)
            .find(|&r| (0..self.cols).any(|c| self.board[r * self.cols + c] != 0))
            .unwrap_or(self.rows);
        if occupied_top <= 2.min(self.rows.saturating_sub(2)) {
            self.clearing = (self.rows.saturating_sub(2)..self.rows).collect();
            self.clear_timer = 5.0;
            return;
        }
        let kind = self.next_kind();
        let (target_rot, target_x) = self.choose_target(kind);
        let start_x = ((self.cols as i32) - 4) / 2;
        self.active = Some(ActivePiece {
            kind,
            rot: 0,
            x: start_x.clamp(0, (self.cols as i32 - 2).max(0)),
            y: -1,
            target_rot,
            target_x,
        });
    }

    fn lock_active(&mut self, piece: ActivePiece, lay: &Layout) {
        self.lock_flash.clear();
        for (dx, dy) in SHAPES[piece.kind][piece.rot] {
            let x = piece.x + dx;
            let y = piece.y + dy;
            if y >= 0 && y < self.rows as i32 && x >= 0 && x < self.cols as i32 {
                self.board[y as usize * self.cols + x as usize] = (piece.kind + 1) as u8;
                self.lock_flash.push((x as usize, y as usize));
            }
        }
        self.lock_timer = 4.0;
        let mut full = Vec::new();
        for r in 0..self.rows {
            if (0..self.cols).all(|c| self.board[r * self.cols + c] != 0) {
                full.push(r);
            }
        }
        if !full.is_empty() {
            for &r in &full {
                for c in (0..self.cols).step_by(1) {
                    if self.dust.len() < 48 && self.rng.f() < 0.7 {
                        let idx = self.board[r * self.cols + c].saturating_sub(1).min(6) as usize;
                        self.dust.push(Dust {
                            x: (lay.ox + c * lay.bw) as f64 + self.rng.f() * lay.bw as f64,
                            y: (lay.oy + r * lay.bh) as f64 * 2.0,
                            vx: (self.rng.f() - 0.5) * 0.75,
                            vy: -(0.3 + self.rng.f() * 0.8),
                            life: 0.7 + self.rng.f() * 0.45,
                            color_idx: idx,
                        });
                    }
                }
            }
            self.clearing = full;
            self.clear_timer = 6.0;
        }
    }

    fn piece_palette(&self, d: &PixelDials) -> [u32; 7] {
        let hue = active_hue(&self.ps.dials);
        let mut out = [0u32; 7];
        for i in 0..7 {
            let base = match hue {
                Some(h) => tint_to(NAT_COLORS[i], shift_hue(h, HUE_OFFSETS[i]), 0.17),
                None => NAT_COLORS[i],
            };
            // Warm matte Bauhaus tones by day, saturated luminous neon by night
            let themed = if d.night > 0.01 {
                mix(mix(base, 0xe8e0d2, 0.14), base, d.night)
            } else {
                mix(base, 0xe8e0d2, 0.14)
            };
            out[i] = apply_tints(themed, self.k_smoke, self.k_blue, 0x6c7076, 0.72, 0.82);
        }
        out
    }

    fn draw_block(
        p: &mut Painter,
        x0: usize,
        y0: usize,
        bw: usize,
        bh: usize,
        color: u32,
        night: f64,
        flash: bool,
        sheen: f64,
    ) {
        let base = if flash {
            mix(color, 0xffffff, 0.78)
        } else {
            mix(color, 0xffffff, sheen * 0.28)
        };
        let hi = mix(base, 0xffffff, 0.34);
        let dark = mix(base, 0x090c14, 0.44);
        let core = mix(base, 0x0a0f1c, 0.58 * night);
        for dy in 0..bh {
            for dx in 0..bw {
                let c = if night > 0.45 && bw >= 3 && bh >= 2 && dx == 1 && dy == 0 {
                    mix(core, hi, 0.35)
                } else if night > 0.45 && bw == 2 && dx == 1 {
                    mix(core, base, 0.55)
                } else if dx == 0 && dy == 0 {
                    hi
                } else if dx + 1 == bw && dy + 1 == bh && (bw > 1 || bh > 1) {
                    dark
                } else {
                    base
                };
                p.set((x0 + dx) as f64, (y0 + dy) as f64, c, true);
            }
        }
    }

    fn render(&self, p: &mut Painter, d: &PixelDials) {
        let lay = Layout::for_painter(p.w, p.h, d.tall);
        if lay.cols != self.cols || lay.rows != self.rows {
            return;
        }
        let hue = active_hue(&self.ps.dials);
        let n = d.night;
        let s = self.k_smoke;
        let b = self.k_blue;

        let out_bg = apply_tints(
            mix(
                wash_tint(0x282d38, hue, 0.62, 0.08),
                wash_tint(0x060810, hue, 0.45, 0.05),
                n,
            ),
            s,
            b,
            0x2a2d32,
            0.7,
            0.7,
        );
        let well_bg = apply_tints(
            mix(
                wash_tint(0x1b1f29, hue, 0.50, 0.06),
                wash_tint(0x03050a, hue, 0.38, 0.04),
                n,
            ),
            s,
            b,
            0x1f2126,
            0.7,
            0.75,
        );
        let rail = apply_tints(
            mix(
                wash_tint(0x6e788c, hue, 0.68, 0.13),
                wash_tint(0x4c628a, hue, 0.78, 0.16),
                n,
            ),
            s,
            b,
            0x5d6168,
            0.65,
            0.75,
        );
        let grid_dot = mix(well_bg, rail, 0.22);
        let piece_cols = self.piece_palette(d);
        let sweep_flash = if !self.clearing.is_empty() {
            clamp01(self.clear_timer / 6.0)
        } else {
            0.0
        };

        // 1. Backdrop & well interior
        p.rect(0.0, 0.0, p.w as f64, p.h as f64, out_bg, false);
        let ww = lay.cols * lay.bw;
        let wh = lay.rows * lay.bh;
        p.rect(
            lay.ox as f64,
            lay.oy as f64,
            ww as f64,
            wh as f64,
            well_bg,
            false,
        );

        // Subtle grid dots on larger frames
        if lay.bw >= 2 && p.h >= 12 {
            for r in (0..lay.rows).step_by(2) {
                for c in (0..lay.cols).step_by(2) {
                    p.set(
                        (lay.ox + c * lay.bw) as f64,
                        (lay.oy + r * lay.bh) as f64,
                        grid_dot,
                        false,
                    );
                }
            }
        }

        // Glowing side walls (flare on line clears!)
        let rail_col = mix(rail, 0xffffff, sweep_flash * 0.65);
        if lay.ox > 0 {
            p.rect(
                (lay.ox - 1) as f64,
                lay.oy as f64,
                1.0,
                wh as f64,
                rail_col,
                true,
            );
        }
        if lay.ox + ww < p.w {
            p.rect(
                (lay.ox + ww) as f64,
                lay.oy as f64,
                1.0,
                wh as f64,
                rail_col,
                true,
            );
        }
        // Subtle corner indicator lamps (survive sepia waiting!)
        let top_lamp = mix(rail, 0xffe28a, 0.35 + sweep_flash * 0.65);
        if lay.ox > 0 {
            p.lamp((lay.ox - 1) as f64, lay.oy as f64, top_lamp);
        }
        if lay.ox + ww < p.w {
            p.lamp((lay.ox + ww) as f64, lay.oy as f64, top_lamp);
        }

        // 2. Settled board blocks with gentle idle sheen wave
        for r in 0..self.rows {
            let is_clearing = self.clearing.contains(&r);
            for c in 0..self.cols {
                let cell = self.board[r * self.cols + c];
                if cell == 0 {
                    continue;
                }
                let col = if cell == 8 || (self.k_smoke > 0.55 && r == self.rows - 1) {
                    0x6b6f78
                } else {
                    piece_cols[(cell - 1).min(6) as usize]
                };
                let locked = self.lock_timer > 0.0 && self.lock_flash.contains(&(c, r));
                let sheen = if is_clearing {
                    1.0
                } else {
                    let wave = ((c as f64 * 0.55 + r as f64 * 0.4 - self.sheen_t).sin()).max(0.0);
                    wave.powi(6) * if self.ps.dials.at_rest() { 0.85 } else { 0.35 }
                };
                let bx = lay.ox + c * lay.bw;
                let by = lay.oy + r * lay.bh;
                Self::draw_block(
                    p,
                    bx,
                    by,
                    lay.bw,
                    lay.bh,
                    col,
                    n,
                    locked || (is_clearing && (self.clear_timer as i32) % 2 == 0),
                    sheen,
                );
                if n > 0.45 && is_clearing {
                    add_px(p, bx as f64, by as f64, 0xffffff, 0.45);
                }
            }
        }

        // 3. Ghost landing guide + active falling piece
        if let Some(ap) = &self.active {
            let gy = self.landing_y(ap.kind, ap.rot, ap.x, ap.y);
            let pcol = piece_cols[ap.kind];
            if gy > ap.y {
                let ghost = mix(well_bg, pcol, 0.28 + n * 0.16);
                for (dx, dy) in SHAPES[ap.kind][ap.rot] {
                    let x = ap.x + dx;
                    let y = gy + dy;
                    if y >= 0 && y < self.rows as i32 && x >= 0 && x < self.cols as i32 {
                        let bx = lay.ox + x as usize * lay.bw;
                        let by = lay.oy + y as usize * lay.bh;
                        p.dot(bx as f64, (by * 2) as f64, ghost);
                        p.dot(
                            (bx + lay.bw - 1) as f64,
                            (by * 2 + lay.bh * 2 - 1) as f64,
                            ghost,
                        );
                    }
                }
            }
            for (dx, dy) in SHAPES[ap.kind][ap.rot] {
                let x = ap.x + dx;
                let y = ap.y + dy;
                if y >= 0 && y < self.rows as i32 && x >= 0 && x < self.cols as i32 {
                    let bx = lay.ox + x as usize * lay.bw;
                    let by = lay.oy + y as usize * lay.bh;
                    Self::draw_block(p, bx, by, lay.bw, lay.bh, pcol, n, false, 0.35);
                    if n > 0.4 {
                        add_px(p, bx as f64, (by.saturating_sub(1)) as f64, pcol, 0.16);
                    }
                }
            }
        }

        // 4. Sparkling braille dust from cleared lines
        for du in &self.dust {
            let c = mix(piece_cols[du.color_idx], 0xffffff, clamp01(du.life));
            p.dot(du.x, du.y, mix(well_bg, c, clamp01(du.life * 1.4)));
        }

        // 5. Companion next-piece / co-op capsules on flanking margins
        let right_space = p.w.saturating_sub(lay.ox + ww + 2);
        let left_space = lay.ox.saturating_sub(2);
        for m in &self.crew.mates {
            let mc = companion_color(m.slot, m.seed);
            let col = if failed(Some(m)) {
                0x696d75
            } else if m.waiting && beckon(m, d.t) {
                0xffe066
            } else if resting(Some(m)) {
                mix(mc, out_bg, 0.62)
            } else {
                mc
            };
            let pulse = if !resting(Some(m)) && !self.ps.dials.at_rest() {
                0.7 + 0.3 * (d.t * 0.25 + m.slot as f64 * 1.5).sin()
            } else {
                0.7
            };
            let draw_c = mix(out_bg, col, m.here * pulse);
            if right_space >= 2 && m.slot < 2 {
                let rx = (lay.ox + ww + 2) as f64;
                let ry = (lay.oy + 1 + m.slot * 3).min(p.h.saturating_sub(2)) as f64;
                p.lamp(rx, ry, draw_c);
                p.set(rx + 1.0, ry, draw_c, true);
                if m.slot % 2 == 0 {
                    p.set(rx, ry + 1.0, mix(draw_c, out_bg, 0.25), true);
                } else {
                    p.set(rx + 1.0, ry + 1.0, mix(draw_c, out_bg, 0.25), true);
                }
            } else if left_space >= 2 && m.slot >= 2 {
                let lx = (lay.ox.saturating_sub(4)) as f64;
                let ry = (lay.oy + 1 + (m.slot - 2) * 3).min(p.h.saturating_sub(2)) as f64;
                p.lamp(lx, ry, draw_c);
                p.set(lx + 1.0, ry, draw_c, true);
            } else {
                // Ultra-tight fallback: glowing rail pip along side wall
                let side_x = if m.slot % 2 == 0 {
                    lay.ox.saturating_sub(1) as f64
                } else {
                    (lay.ox + ww).min(p.w.saturating_sub(1)) as f64
                };
                let sy = (lay.oy + 1 + (m.slot / 2) * 2).min(p.h.saturating_sub(1)) as f64;
                p.lamp(side_x, sy, draw_c);
            }
        }

        // Frosty shimmer border overlay on Blue tint
        if self.k_blue > 0.15 {
            for x in lay.ox..(lay.ox + ww) {
                if (x + (d.t * 0.15) as usize) % 5 == 0 {
                    blend_px(
                        p,
                        x as f64,
                        lay.oy as f64,
                        0xbceeff,
                        self.k_blue * 0.45,
                        false,
                    );
                }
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
        if changed || lay.cols != self.cols || lay.rows != self.rows {
            self.reset_board(lay.cols, lay.rows);
        }
    }

    fn step(&mut self) {
        let d = self.ps.step();
        let lay = Layout::for_painter(d.columns * 2, d.rows * 2, d.tall);
        if lay.cols != self.cols || lay.rows != self.rows {
            self.reset_board(lay.cols, lay.rows);
        }
        let work = work_factor(&self.ps.dials, d.level);
        self.crew
            .update(&self.ps.dials.agents, self.ps.dials.coverage_boost);
        self.k_smoke = ease_tint(self.k_smoke, d.tint == Tint::Smoke);
        self.k_blue = ease_tint(self.k_blue, d.tint == Tint::Blue);

        // Gentle calm specular sheen wave across resting skyline at idle
        self.sheen_t += if self.ps.dials.at_rest() {
            0.045
        } else {
            0.08 + work * 0.12
        };
        if self.lock_timer > 0.0 {
            self.lock_timer = (self.lock_timer - 1.0).max(0.0);
        }

        for du in &mut self.dust {
            du.x += du.vx;
            du.y += du.vy;
            du.vy += 0.10;
            du.life -= 0.045;
        }
        self.dust.retain(|du| du.life > 0.0);

        if !self.clearing.is_empty() {
            self.clear_timer -= 1.0 + work * 0.9;
            if self.clear_timer <= 0.0 {
                let mut kept = vec![0u8; self.cols * self.rows];
                let mut dst = self.rows;
                for r in (0..self.rows).rev() {
                    if !self.clearing.contains(&r) {
                        dst -= 1;
                        kept[dst * self.cols..(dst + 1) * self.cols]
                            .copy_from_slice(&self.board[r * self.cols..(r + 1) * self.cols]);
                    }
                }
                self.board = kept;
                self.clearing.clear();
            }
            return;
        }

        // At rest: pause with a clean low skyline (no new falling pieces)
        if self.ps.dials.at_rest() {
            if self.ps.dials.waiting {
                return;
            }
            // Gently park & clear any mid-air piece once fully cooled to idle
            if let Some(mut ap) = self.active.take() {
                ap.rot = ap.target_rot;
                ap.x = ap.target_x;
                ap.y = self.landing_y(ap.kind, ap.rot, ap.x, ap.y);
                self.lock_active(ap, &lay);
            }
            return;
        }

        if self.active.is_none() {
            self.spawn_piece();
            return;
        }

        // Smooth speed curve: meditative drops at level 2, exhilarating Grand Master combos at 10
        let step_rate = 0.14 + work * work * 1.45 + work * 0.35;
        self.drop_acc += step_rate;
        let ticks = (self.drop_acc.floor() as usize).min(3);
        self.drop_acc -= ticks as f64;

        for _ in 0..ticks {
            let Some(mut ap) = self.active.take() else {
                break;
            };
            // Position crisply across the full well width even in short 7–10 row boxes.
            for _ in 0..2 {
                if ap.rot != ap.target_rot {
                    let next_r = (ap.rot + 1) % 4;
                    if self.fits(ap.kind, next_r, ap.x, ap.y) {
                        ap.rot = next_r;
                    }
                }
            }
            let slides = if self.rows <= 10 { 3 } else { 2 };
            for _ in 0..slides {
                if ap.x < ap.target_x && self.fits(ap.kind, ap.rot, ap.x + 1, ap.y) {
                    ap.x += 1;
                } else if ap.x > ap.target_x && self.fits(ap.kind, ap.rot, ap.x - 1, ap.y) {
                    ap.x -= 1;
                }
            }
            if self.fits(ap.kind, ap.rot, ap.x, ap.y + 1) {
                ap.y += 1;
                self.active = Some(ap);
            } else {
                self.lock_active(ap, &lay);
                break;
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
