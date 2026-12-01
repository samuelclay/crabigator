//! Scroll region and viewport containment filter
//!
//! Virtualizes sequences from the child PTY that ignore or reset DECSTBM, so
//! child output stays inside `1..=pty_rows` and cannot wipe Crabigator's
//! status widgets below the scroll region.
//!
//! Sequences handled:
//! - DECSTBM (`\x1b[r`, `\x1b[0r`, `\x1b[;r`, `\x1b[0;0r`, `\x1b[3r`, `\x1b[3;r`,
//!   `\x1b[2;99r`): constrains omitted/oversized bottoms to `pty_rows`.
//! - ED / DECSED (`\x1b[J`, `\x1b[0J`, `\x1b[2J`, `\x1b[?J`, `\x1b[?0J`,
//!   `\x1b[?2J`): translated for the host terminal into line erases inside
//!   `1..=pty_rows`, preserving cursor position and SGR attributes.
//! - Out-of-bounds CUP / HVP / VPA (`H`, `f`, `d` with row > `pty_rows`):
//!   clamped to `pty_rows` so in-flight frames after a dynamic shrink cannot
//!   paint over the widgets.
//! - RIS (`\x1bc`) and DECSTR (`\x1b[!p`): re-establishes DECSTBM and triggers
//!   a full status-bar repaint.
//! - Alternate-screen switches (`?47`/`?1047`/`?1049`): stripped when enabled.

use super::escape;

/// Parse state for viewport containment sequence detection
#[derive(Clone, Copy, Debug)]
enum ParseState {
    Idle,
    Esc,                 // Saw ESC
    EscBracket,          // Saw ESC [
    Bang,                // Saw ESC [ ! (possible DECSTR)
    PrivateStart,        // Saw ESC [ ?
    PrivateParam(u16),   // Parsing ESC [ ? N
    Param1(u16),         // Parsing first numeric param
    AfterSemicolon(u16), // Saw semicolon after first param
    Param2(u16, u16),    // Parsing second numeric param
}

/// Private modes that switch to or from the alternate screen buffer.
/// Stripped when alt-screen filtering is on, so a full-screen child TUI
/// paints inside the scroll region on the primary buffer instead.
const ALT_SCREEN_MODES: [u16; 3] = [47, 1047, 1049];

/// Display erase sequence that would clear past `pty_rows` on the host terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EraseDisplay {
    /// `CSI J` / `CSI 0 J` (or selective `CSI ? J` / `CSI ? 0 J`): cursor to end of viewport.
    ToEnd { selective: bool },
    /// `CSI 2 J` (or selective `CSI ? 2 J`): entire viewport.
    All { selective: bool },
}

/// Terminal reset sequence that clears or resets the host terminal's scroll region.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerminalReset {
    /// `ESC c` (RIS): full reset and whole-screen clear.
    Full,
    /// `CSI ! p` (DECSTR): soft reset (resets margins without moving cursor).
    Soft,
}

/// One step produced by scanning a chunk of PTY output.
#[derive(Debug, PartialEq, Eq)]
pub enum FilterAction {
    /// Filtered bytes to feed to both child parsers and the host terminal.
    Output(Vec<u8>),
    /// Display erase confined to `1..=pty_rows` on the host terminal.
    /// Feed `raw` to child-sized parsers, and send
    /// `ScrollRegionFilter::erase_display_for_host` to the host terminal.
    EraseDisplay {
        kind: EraseDisplay,
        raw: Vec<u8>,
        origin_mode: bool,
        region: (u16, u16),
    },
    /// Terminal reset that cleared or reset host scroll margins.
    /// Feed `raw` to child-sized parsers, and send
    /// `ScrollRegionFilter::terminal_reset_for_host` to the host terminal.
    TerminalReset { kind: TerminalReset, raw: Vec<u8> },
}

/// Result from filtering PTY output into ordered actions.
pub struct ScrollRegionActions {
    pub actions: Vec<FilterAction>,
    /// Whether the status widgets below `pty_rows` need a full repaint.
    pub needs_redraw: bool,
}

/// Filters PTY output to keep child scrolling, erases, and cursor moves inside `1..=pty_rows`.
pub struct ScrollRegionFilter {
    state: ParseState,
    pty_rows: u16,
    pending: Vec<u8>,
    strip_alt_screen: bool,
    region: (u16, u16),
    origin_mode: bool,
}

impl ScrollRegionFilter {
    pub fn new(pty_rows: u16) -> Self {
        Self {
            state: ParseState::Idle,
            pty_rows,
            pending: Vec::with_capacity(16),
            strip_alt_screen: false,
            region: (1, pty_rows),
            origin_mode: false,
        }
    }

    /// Enable stripping of alternate-screen buffer switches (?47/?1047/?1049).
    pub fn with_alt_screen_strip(mut self, strip: bool) -> Self {
        self.strip_alt_screen = strip;
        self
    }

    /// Update the PTY rows (call on terminal resize)
    pub fn set_pty_rows(&mut self, pty_rows: u16) {
        self.pty_rows = pty_rows;
        self.region = (1, pty_rows);
    }

    /// Repaint the child's visible screen without replaying its scrollback.
    /// Temporarily use the whole PTY area so wrapped rows cannot scroll a
    /// smaller child region. Restore that region and cursor before it resumes.
    pub fn repaint(&self, screen: &vt100::Screen) -> Vec<u8> {
        let mut output = self.scroll_region_sequence(1, self.pty_rows);
        // A whole-screen erase can push the old screen (widgets included)
        // into tmux scrollback. Erase lines instead, then draw from blank.
        output.extend_from_slice(escape::HYPERLINK_END.as_bytes());
        output.extend_from_slice(escape::RESET.as_bytes());
        for row in 1..=self.pty_rows {
            output.extend_from_slice(escape::cursor_to(row, 1).as_bytes());
            output.extend_from_slice(escape::CLEAR_LINE.as_bytes());
        }
        output.extend_from_slice(escape::CURSOR_HOME.as_bytes());
        let (rows, cols) = screen.size();
        let blank = vt100::Parser::new(rows, cols, 0);
        output.extend(screen.contents_diff(blank.screen()));
        output.extend(self.scroll_region_sequence(self.region.0, self.region.1));
        output.extend(screen.cursor_state_formatted());
        output.extend(screen.attributes_formatted());
        output
    }

    /// Translate an `EraseDisplay` into host-terminal line erases confined to
    /// `1..=pty_rows`, leaving Crabigator's status widgets untouched and
    /// preserving the child's cursor position, visibility, origin mode, and
    /// active SGR attributes (including background color erase).
    ///
    /// Pass `screen` right after feeding the raw `ED` sequence to the child's
    /// `vt100` parser.
    pub fn erase_display_for_host(
        &self,
        kind: EraseDisplay,
        origin_mode: bool,
        region: (u16, u16),
        screen: &vt100::Screen,
    ) -> Vec<u8> {
        let pty_rows = self.pty_rows.max(1);
        let (_rows, cols) = screen.size();
        let (cur_row, cur_col) = screen.cursor_position();
        let row1 = cur_row.saturating_add(1).min(pty_rows);
        let col1 = cur_col.saturating_add(1).min(cols.max(1));
        let pending_wrap = cols > 0 && cur_col >= cols;
        let hidden = screen.hide_cursor();

        let (first_full_row, selective) = match kind {
            EraseDisplay::ToEnd { selective } => {
                let el0 = if selective {
                    escape::CLEAR_LINE_TO_END_SELECTIVE
                } else {
                    escape::CLEAR_LINE_TO_END
                };
                if row1 >= pty_rows {
                    return el0.as_bytes().to_vec();
                }
                (row1 + 1, selective)
            }
            EraseDisplay::All { selective } => (1, selective),
        };

        let el2 = if selective {
            escape::CLEAR_LINE_SELECTIVE
        } else {
            escape::CLEAR_LINE
        };

        let mut out = Vec::with_capacity(usize::from(pty_rows) * 16 + 32);
        if matches!(kind, EraseDisplay::ToEnd { .. }) {
            let el0 = if selective {
                escape::CLEAR_LINE_TO_END_SELECTIVE
            } else {
                escape::CLEAR_LINE_TO_END
            };
            out.extend_from_slice(el0.as_bytes());
        }
        if !hidden {
            out.extend_from_slice(escape::CURSOR_HIDE.as_bytes());
        }
        if origin_mode {
            out.extend_from_slice(escape::ORIGIN_MODE_OFF.as_bytes());
        }
        for r in first_full_row..=pty_rows {
            out.extend_from_slice(escape::cursor_to(r, 1).as_bytes());
            out.extend_from_slice(el2.as_bytes());
        }
        if origin_mode {
            out.extend_from_slice(escape::ORIGIN_MODE_ON.as_bytes());
            let rel_row1 = row1.saturating_sub(region.0).saturating_add(1);
            out.extend_from_slice(escape::cursor_to(rel_row1, col1).as_bytes());
            if !hidden {
                out.extend_from_slice(escape::CURSOR_SHOW.as_bytes());
            }
        } else if pending_wrap {
            // `cursor_state_formatted` diffs from default SGR attributes and
            // restores cursor visibility + pending wrap; reset first so its
            // diff starts from a known state, then restore active attributes.
            out.extend_from_slice(escape::RESET.as_bytes());
            out.extend(screen.cursor_state_formatted());
            out.extend(screen.attributes_formatted());
        } else {
            out.extend_from_slice(escape::cursor_to(row1, col1).as_bytes());
            if !hidden {
                out.extend_from_slice(escape::CURSOR_SHOW.as_bytes());
            }
        }
        out
    }

    /// Emit a terminal reset (`ESC c` or `CSI ! p`) to the host terminal and
    /// immediately re-establish the scroll region `1..=pty_rows`.
    pub fn terminal_reset_for_host(
        &self,
        kind: TerminalReset,
        raw: &[u8],
        screen: &vt100::Screen,
    ) -> Vec<u8> {
        let mut out = Vec::with_capacity(raw.len() + 32);
        out.extend_from_slice(raw);
        out.extend_from_slice(&self.scroll_region_sequence(1, self.pty_rows));
        if kind == TerminalReset::Soft {
            // DECSTBM moves the cursor to (1, 1), whereas DECSTR preserves it.
            let (row, col) = screen.cursor_position();
            let (_rows, cols) = screen.size();
            let row1 = row.saturating_add(1).min(self.pty_rows.max(1));
            let col1 = col.saturating_add(1).min(cols.max(1));
            out.extend_from_slice(escape::cursor_to(row1, col1).as_bytes());
        }
        out
    }

    /// Generate the child's full-height scroll region in host-terminal coordinates.
    fn scroll_region_sequence(&self, top: u16, bottom: u16) -> Vec<u8> {
        let top = top.max(1).min(self.pty_rows.max(1));
        let bottom = bottom.max(top).min(self.pty_rows.max(1));
        format!("\x1b[{};{}r", top, bottom).into_bytes()
    }

    fn flush_pending(&mut self, output: &mut Vec<u8>) {
        output.extend_from_slice(&self.pending);
        self.pending.clear();
        self.state = ParseState::Idle;
    }

    fn flush_or_restart_on_current(&mut self, output: &mut Vec<u8>, byte: u8) {
        if byte == 0x1b {
            let restart_at = self.pending.len().saturating_sub(1);
            output.extend_from_slice(&self.pending[..restart_at]);
            self.pending.clear();
            self.pending.push(0x1b);
            self.state = ParseState::Esc;
        } else {
            self.flush_pending(output);
        }
    }

    fn translate_region(&mut self, output: &mut Vec<u8>, top: u16, bottom: u16) {
        let max_rows = self.pty_rows.max(1);
        let region = (top.max(1).min(max_rows), bottom.max(top).min(max_rows));
        if region.0 < region.1 {
            self.region = region;
        }
        output.extend_from_slice(&self.scroll_region_sequence(top, bottom));
        self.pending.clear();
        self.state = ParseState::Idle;
    }

    fn push_output(actions: &mut Vec<FilterAction>, current: &mut Vec<u8>) {
        if !current.is_empty() {
            actions.push(FilterAction::Output(std::mem::take(current)));
        }
    }

    /// Filter data into ordered actions, confining scroll-region resets,
    /// display erases, and out-of-bounds cursor moves to `1..=pty_rows`.
    /// Partial CSI sequences are held only until they can be classified.
    pub fn scan_actions(&mut self, data: &[u8]) -> ScrollRegionActions {
        let mut actions = Vec::new();
        let mut current = Vec::with_capacity(data.len());
        let mut needs_redraw = false;

        for &byte in data {
            match self.state {
                ParseState::Idle => {
                    if byte == 0x1b {
                        self.pending.clear();
                        self.pending.push(byte);
                        self.state = ParseState::Esc;
                    } else {
                        current.push(byte);
                    }
                }
                ParseState::Esc => {
                    self.pending.push(byte);
                    if byte == b'[' {
                        self.state = ParseState::EscBracket;
                    } else if byte == b'c' {
                        // ESC c (RIS): full terminal reset clears the screen
                        // and resets DECSTBM to the full host height.
                        self.region = (1, self.pty_rows);
                        self.origin_mode = false;
                        needs_redraw = true;
                        let raw = std::mem::take(&mut self.pending);
                        self.state = ParseState::Idle;
                        Self::push_output(&mut actions, &mut current);
                        actions.push(FilterAction::TerminalReset {
                            kind: TerminalReset::Full,
                            raw,
                        });
                    } else {
                        self.flush_or_restart_on_current(&mut current, byte);
                    }
                }
                ParseState::EscBracket => {
                    self.pending.push(byte);
                    if byte == b'r' {
                        // ESC [ r - Full reset with no params
                        needs_redraw = true;
                        self.translate_region(&mut current, 1, self.pty_rows);
                    } else if byte == b'J' {
                        // ESC [ J - Erase from cursor to end of display
                        let raw = std::mem::take(&mut self.pending);
                        self.state = ParseState::Idle;
                        Self::push_output(&mut actions, &mut current);
                        actions.push(FilterAction::EraseDisplay {
                            kind: EraseDisplay::ToEnd { selective: false },
                            raw,
                            origin_mode: self.origin_mode,
                            region: self.region,
                        });
                    } else if byte == b';' {
                        self.state = ParseState::AfterSemicolon(0);
                    } else if byte.is_ascii_digit() {
                        self.state = ParseState::Param1((byte - b'0') as u16);
                    } else if byte == b'?' {
                        self.state = ParseState::PrivateStart;
                    } else if byte == b'!' {
                        self.state = ParseState::Bang;
                    } else {
                        self.flush_or_restart_on_current(&mut current, byte);
                    }
                }
                ParseState::Bang => {
                    self.pending.push(byte);
                    if byte == b'p' {
                        // ESC [ ! p (DECSTR): soft reset clears DECSTBM.
                        self.region = (1, self.pty_rows);
                        self.origin_mode = false;
                        needs_redraw = true;
                        let raw = std::mem::take(&mut self.pending);
                        self.state = ParseState::Idle;
                        Self::push_output(&mut actions, &mut current);
                        actions.push(FilterAction::TerminalReset {
                            kind: TerminalReset::Soft,
                            raw,
                        });
                    } else {
                        self.flush_or_restart_on_current(&mut current, byte);
                    }
                }
                ParseState::PrivateStart => {
                    self.pending.push(byte);
                    if byte == b'J' {
                        let raw = std::mem::take(&mut self.pending);
                        self.state = ParseState::Idle;
                        Self::push_output(&mut actions, &mut current);
                        actions.push(FilterAction::EraseDisplay {
                            kind: EraseDisplay::ToEnd { selective: true },
                            raw,
                            origin_mode: self.origin_mode,
                            region: self.region,
                        });
                    } else if byte.is_ascii_digit() {
                        self.state = ParseState::PrivateParam((byte - b'0') as u16);
                    } else {
                        self.flush_or_restart_on_current(&mut current, byte);
                    }
                }
                ParseState::PrivateParam(mode) => {
                    self.pending.push(byte);
                    if byte.is_ascii_digit() {
                        let new_mode = mode.saturating_mul(10).saturating_add((byte - b'0') as u16);
                        self.state = ParseState::PrivateParam(new_mode);
                    } else if byte == b'J' && matches!(mode, 0 | 2) {
                        let kind = if mode == 0 {
                            EraseDisplay::ToEnd { selective: true }
                        } else {
                            EraseDisplay::All { selective: true }
                        };
                        let raw = std::mem::take(&mut self.pending);
                        self.state = ParseState::Idle;
                        Self::push_output(&mut actions, &mut current);
                        actions.push(FilterAction::EraseDisplay {
                            kind,
                            raw,
                            origin_mode: self.origin_mode,
                            region: self.region,
                        });
                    } else if matches!(byte, b'h' | b'l') && mode == 6 {
                        self.origin_mode = byte == b'h';
                        self.flush_pending(&mut current);
                    } else if matches!(byte, b'h' | b'l') && ALT_SCREEN_MODES.contains(&mode) {
                        if self.strip_alt_screen {
                            // Swallow the buffer switch; the child repaints right
                            // after it, so refresh the widgets below as well.
                            needs_redraw = true;
                            self.pending.clear();
                            self.state = ParseState::Idle;
                        } else {
                            // Leaving an unstripped alt screen (e.g. $EDITOR)
                            // restores the primary screen; repaint widgets cleanly.
                            if byte == b'l' {
                                needs_redraw = true;
                            }
                            self.flush_pending(&mut current);
                        }
                    } else {
                        // Any other private mode (mouse, paste, cursor, multi-
                        // param lists) passes through untouched.
                        self.flush_or_restart_on_current(&mut current, byte);
                    }
                }
                ParseState::Param1(p1) => {
                    self.pending.push(byte);
                    if byte == b'r' {
                        // ESC [ N r - bottom omitted, so the child means its
                        // own terminal bottom, not the host terminal bottom.
                        needs_redraw = true;
                        self.translate_region(&mut current, p1, self.pty_rows);
                    } else if byte == b'J' && matches!(p1, 0 | 2) {
                        let kind = if p1 == 0 {
                            EraseDisplay::ToEnd { selective: false }
                        } else {
                            EraseDisplay::All { selective: false }
                        };
                        let raw = std::mem::take(&mut self.pending);
                        self.state = ParseState::Idle;
                        Self::push_output(&mut actions, &mut current);
                        actions.push(FilterAction::EraseDisplay {
                            kind,
                            raw,
                            origin_mode: self.origin_mode,
                            region: self.region,
                        });
                    } else if matches!(byte, b'H' | b'f' | b'd') && p1 > self.pty_rows {
                        let clamped = self.pty_rows.max(1);
                        current.extend_from_slice(
                            format!("\x1b[{clamped}{}", byte as char).as_bytes(),
                        );
                        self.pending.clear();
                        self.state = ParseState::Idle;
                    } else if byte == b';' {
                        self.state = ParseState::AfterSemicolon(p1);
                    } else if byte.is_ascii_digit() {
                        let new_p1 = p1.saturating_mul(10).saturating_add((byte - b'0') as u16);
                        self.state = ParseState::Param1(new_p1);
                    } else {
                        self.flush_or_restart_on_current(&mut current, byte);
                    }
                }
                ParseState::AfterSemicolon(p1) => {
                    self.pending.push(byte);
                    if byte == b'r' {
                        // ESC [ N ; r - bottom omitted, same as above.
                        needs_redraw = true;
                        self.translate_region(&mut current, p1, self.pty_rows);
                    } else if matches!(byte, b'H' | b'f') && p1 > self.pty_rows {
                        let clamped = self.pty_rows.max(1);
                        current.extend_from_slice(
                            format!("\x1b[{clamped};{}", byte as char).as_bytes(),
                        );
                        self.pending.clear();
                        self.state = ParseState::Idle;
                    } else if byte.is_ascii_digit() {
                        self.state = ParseState::Param2(p1, (byte - b'0') as u16);
                    } else {
                        self.flush_or_restart_on_current(&mut current, byte);
                    }
                }
                ParseState::Param2(p1, p2) => {
                    self.pending.push(byte);
                    if byte == b'r' {
                        if p2 == 0 {
                            // ESC [ N ; 0 r - bottom default/full height.
                            needs_redraw = true;
                            self.translate_region(&mut current, p1, self.pty_rows);
                        } else if p2 > self.pty_rows {
                            needs_redraw = true;
                            self.translate_region(&mut current, p1, p2);
                        } else {
                            if p1.max(1) < p2 {
                                self.region = (p1.max(1), p2);
                            }
                            self.flush_pending(&mut current);
                        }
                    } else if matches!(byte, b'H' | b'f') && p1 > self.pty_rows {
                        let clamped = self.pty_rows.max(1);
                        current.extend_from_slice(
                            format!("\x1b[{clamped};{p2}{}", byte as char).as_bytes(),
                        );
                        self.pending.clear();
                        self.state = ParseState::Idle;
                    } else if byte.is_ascii_digit() {
                        let new_p2 = p2.saturating_mul(10).saturating_add((byte - b'0') as u16);
                        self.state = ParseState::Param2(p1, new_p2);
                    } else {
                        self.flush_or_restart_on_current(&mut current, byte);
                    }
                }
            }
        }

        Self::push_output(&mut actions, &mut current);

        ScrollRegionActions {
            actions,
            needs_redraw,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terminal::OutputBoundary;

    fn scan_bytes(filter: &mut ScrollRegionFilter, data: &[u8]) -> (Vec<u8>, bool) {
        let result = filter.scan_actions(data);
        let mut output = Vec::new();
        for action in result.actions {
            match action {
                FilterAction::Output(bytes)
                | FilterAction::EraseDisplay { raw: bytes, .. }
                | FilterAction::TerminalReset { raw: bytes, .. } => output.extend(bytes),
            }
        }
        (output, result.needs_redraw)
    }

    /// Feed `data` through `filter` into both a child-sized vt100 parser and a
    /// taller host vt100 parser (matching `App::write_pty_output`), returning
    /// `(needs_redraw, host_bytes)`.
    fn replay_through_filter(
        filter: &mut ScrollRegionFilter,
        child: &mut vt100::Parser,
        host: &mut vt100::Parser,
        boundary: &mut OutputBoundary,
        data: &[u8],
    ) -> (bool, Vec<u8>) {
        let result = filter.scan_actions(data);
        let mut all_host = Vec::new();
        for action in result.actions {
            match action {
                FilterAction::Output(bytes) => {
                    child.process(&bytes);
                    host.process(&bytes);
                    boundary.scan(&bytes);
                    all_host.extend(bytes);
                }
                FilterAction::EraseDisplay {
                    kind,
                    raw,
                    origin_mode,
                    region,
                } => {
                    child.process(&raw);
                    let host_bytes =
                        filter.erase_display_for_host(kind, origin_mode, region, child.screen());
                    host.process(&host_bytes);
                    boundary.scan(&host_bytes);
                    all_host.extend(host_bytes);
                }
                FilterAction::TerminalReset { kind, raw } => {
                    child.process(&raw);
                    let host_bytes = filter.terminal_reset_for_host(kind, &raw, child.screen());
                    host.process(&host_bytes);
                    boundary.scan(&host_bytes);
                    all_host.extend(host_bytes);
                }
            }
        }
        (result.needs_redraw, all_host)
    }

    fn widget_row_text(row: u16, cols: u16) -> String {
        format!("WIDGET-ROW-{row:02}│STAT")
            .chars()
            .take(usize::from(cols))
            .collect()
    }

    fn paint_widgets(host: &mut vt100::Parser, pty_rows: u16, total_rows: u16) {
        let cols = host.screen().size().1;
        let mut seq = Vec::new();
        for row in (pty_rows + 1)..=total_rows {
            seq.extend_from_slice(escape::cursor_to(row, 1).as_bytes());
            seq.extend_from_slice(widget_row_text(row, cols).as_bytes());
        }
        seq.extend_from_slice(escape::scroll_region(1, pty_rows).as_bytes());
        seq.extend_from_slice(escape::CURSOR_HOME.as_bytes());
        host.process(&seq);
    }

    fn assert_widgets_intact(host: &vt100::Parser, pty_rows: u16, total_rows: u16) {
        let cols = host.screen().size().1;
        for row in (pty_rows + 1)..=total_rows {
            let expected = widget_row_text(row, cols);
            let actual: String = (0..expected.chars().count() as u16)
                .map(|c| {
                    host.screen()
                        .cell(row - 1, c)
                        .map(|cell| cell.contents())
                        .unwrap_or("")
                })
                .collect();
            assert_eq!(actual, expected, "widget row {row} was corrupted");
        }
    }

    fn assert_child_viewport_matches(
        child: &vt100::Parser,
        host: &vt100::Parser,
        pty_rows: u16,
        cols: u16,
    ) {
        for row in 0..pty_rows {
            for col in 0..cols {
                assert_eq!(
                    host.screen().cell(row, col),
                    child.screen().cell(row, col),
                    "cell mismatch at ({row}, {col})"
                );
            }
            assert_eq!(
                host.screen().row_wrapped(row),
                child.screen().row_wrapped(row),
                "wrapped flag mismatch at row {row}"
            );
        }
        assert_eq!(
            host.screen().cursor_position(),
            child.screen().cursor_position(),
            "cursor position mismatch"
        );
        assert_eq!(
            host.screen().hide_cursor(),
            child.screen().hide_cursor(),
            "cursor visibility mismatch"
        );
    }

    #[test]
    fn repaint_repairs_host_rows_and_preserves_child_scrolling() {
        let mut filter = ScrollRegionFilter::new(8);
        let mut child = vt100::Parser::new(8, 20, 100);
        let mut host = vt100::Parser::new(12, 20, 100);
        let (output, _) = scan_bytes(
            &mut filter,
            b"\x1b[1;8r\x1b[1;1Hhistory\r\n\x1b[32mgreen\x1b[0m\x1b[7;1Hcomposer\x1b[2;6r\x1b[6;1Hlast",
        );
        child.process(&output);
        host.process(&output);
        host.process(b"\x1b[9;1Hwidget\x1b[r\x1b[12;1H\r\n\r\n\r\n\r\n");
        assert!(host.screen().contents().contains("widget"));
        host.screen_mut().drain_scrollback_formatted();

        host.process(&filter.repaint(child.screen()));
        assert!(!host.screen().contents().contains("widget"));
        assert!(host.screen_mut().drain_scrollback_formatted().is_empty());
        // A later child scroll must still use its smaller region, and must
        // leave the freshly drawn widget and the composer in place.
        host.process(b"\x1b[9;1Hwidget");
        host.process(&child.screen().cursor_state_formatted());
        let next = b"\r\nnext";
        child.process(next);
        host.process(next);
        assert_child_viewport_matches(&child, &host, 8, 20);
        assert!(host.screen().contents().contains("widget"));
    }

    #[test]
    fn repaint_preserves_pending_wrap_and_style() {
        let mut filter = ScrollRegionFilter::new(4);
        let mut child = vt100::Parser::new(4, 10, 0);
        let mut host = vt100::Parser::new(6, 10, 0);
        let (output, _) = scan_bytes(&mut filter, b"\x1b[1;4r\x1b[1;1H\x1b[32mabcdefghij1234567890");
        child.process(&output);
        host.process(&filter.repaint(child.screen()));
        child.process(b"x");
        host.process(b"x");
        assert_eq!(host.screen().contents(), child.screen().contents());
        assert_eq!(host.screen().cell(2, 0), child.screen().cell(2, 0));
        assert_eq!(host.screen().row_wrapped(0), child.screen().row_wrapped(0));
        assert_eq!(host.screen().row_wrapped(1), child.screen().row_wrapped(1));
        assert_eq!(
            host.screen().cursor_position(),
            child.screen().cursor_position()
        );
    }

    #[test]
    fn erase_to_end_preserves_widgets_and_relative_cursor_moves() {
        let pty_rows = 8;
        let total_rows = 12;
        let cols = 24;
        let mut filter = ScrollRegionFilter::new(pty_rows).with_alt_screen_strip(true);
        let mut child = vt100::Parser::new(pty_rows, cols, 100);
        let mut host = vt100::Parser::new(total_rows, cols, 100);
        let mut boundary = OutputBoundary::default();
        paint_widgets(&mut host, pty_rows, total_rows);

        // Exact agy pattern: paint several lines, move to mid-screen, emit
        // CSI J (erase to end of display), then move up relatively and draw.
        let stream = b"\x1b[?25l\x1b[1;1Hline1\r\nline2\r\nline3\r\nline4\r\nline5\r\nline6\r\n\x1b[3;3H\x1b[J\x1b[2A\x1b[2Cupdated\x1b[?25h";
        let (needs_redraw, _) =
            replay_through_filter(&mut filter, &mut child, &mut host, &mut boundary, stream);
        assert!(!needs_redraw);
        assert_child_viewport_matches(&child, &host, pty_rows, cols);
        assert_widgets_intact(&host, pty_rows, total_rows);
    }

    #[test]
    fn erase_all_and_selective_erase_preserve_widgets_and_bce_attrs() {
        let pty_rows = 6;
        let total_rows = 10;
        let cols = 24;
        let mut filter = ScrollRegionFilter::new(pty_rows);
        let mut child = vt100::Parser::new(pty_rows, cols, 100);
        let mut host = vt100::Parser::new(total_rows, cols, 100);
        let mut boundary = OutputBoundary::default();
        paint_widgets(&mut host, pty_rows, total_rows);

        // Non-default fg/bg active across CSI 2 J, followed by CSI 0 J and CSI ? 2 J.
        let stream = b"\x1b[1;1Hhello\r\nworld\x1b[33;44m\x1b[3;5H\x1b[2Jafter\r\nnext\x1b[2;2H\x1b[0J!\x1b[?2Jdone";
        let (needs_redraw, host_bytes) =
            replay_through_filter(&mut filter, &mut child, &mut host, &mut boundary, stream);
        assert!(!needs_redraw);
        assert!(
            !host_bytes.windows(4).any(|w| w == b"\x1b[2J")
                && !host_bytes.windows(3).any(|w| w == b"\x1b[J"),
            "raw ED 0/2 must not reach host terminal"
        );
        assert_child_viewport_matches(&child, &host, pty_rows, cols);
        assert_widgets_intact(&host, pty_rows, total_rows);
        assert!(host.screen_mut().drain_scrollback_formatted().is_empty());
    }

    #[test]
    fn erase_to_end_on_bottom_row_only_erases_current_line() {
        let pty_rows = 4;
        let total_rows = 8;
        let cols = 20;
        let mut filter = ScrollRegionFilter::new(pty_rows);
        let mut child = vt100::Parser::new(pty_rows, cols, 0);
        let mut host = vt100::Parser::new(total_rows, cols, 0);
        let mut boundary = OutputBoundary::default();
        paint_widgets(&mut host, pty_rows, total_rows);

        replay_through_filter(
            &mut filter,
            &mut child,
            &mut host,
            &mut boundary,
            b"\x1b[4;1Habcdef\x1b[4;3H",
        );
        let (_, host_bytes) =
            replay_through_filter(&mut filter, &mut child, &mut host, &mut boundary, b"\x1b[J");
        assert_eq!(host_bytes, b"\x1b[K");
        assert_child_viewport_matches(&child, &host, pty_rows, cols);
        assert_widgets_intact(&host, pty_rows, total_rows);
    }

    #[test]
    fn erase_display_preserves_pending_wrap_and_synchronized_update() {
        let pty_rows = 4;
        let total_rows = 8;
        let cols = 10;
        let mut filter = ScrollRegionFilter::new(pty_rows);
        let mut child = vt100::Parser::new(pty_rows, cols, 0);
        let mut host = vt100::Parser::new(total_rows, cols, 0);
        let mut boundary = OutputBoundary::default();
        paint_widgets(&mut host, pty_rows, total_rows);

        // Codex-style synchronized frame with CSI J mid-update and pending wrap.
        replay_through_filter(
            &mut filter,
            &mut child,
            &mut host,
            &mut boundary,
            b"\x1b[?2026h\x1b[1;1H0123456789\x1b[J",
        );
        assert!(boundary.in_synchronized_update());
        replay_through_filter(
            &mut filter,
            &mut child,
            &mut host,
            &mut boundary,
            b"Z\x1b[?2026l",
        );
        assert!(!boundary.in_synchronized_update());
        assert_child_viewport_matches(&child, &host, pty_rows, cols);
        assert_widgets_intact(&host, pty_rows, total_rows);
    }

    #[test]
    fn erase_display_respects_origin_mode_and_split_chunks() {
        let pty_rows = 6;
        let total_rows = 10;
        let cols = 20;
        let mut filter = ScrollRegionFilter::new(pty_rows);
        let mut child = vt100::Parser::new(pty_rows, cols, 0);
        let mut host = vt100::Parser::new(total_rows, cols, 0);
        let mut boundary = OutputBoundary::default();
        paint_widgets(&mut host, pty_rows, total_rows);

        // Stream byte-by-byte with DECOM enabled around CSI 2 J.
        let stream = b"\x1b[1;1Htop\x1b[2;5r\x1b[?6h\x1b[2;3Hmid\x1b[2Jafter\x1b[?6l\x1b[6;1Hbot";
        for chunk in stream.chunks(1) {
            replay_through_filter(&mut filter, &mut child, &mut host, &mut boundary, chunk);
        }
        assert_child_viewport_matches(&child, &host, pty_rows, cols);
        assert_widgets_intact(&host, pty_rows, total_rows);
    }

    #[test]
    fn out_of_bounds_cursor_positioning_is_clamped_to_pty_rows() {
        let pty_rows = 6;
        let total_rows = 10;
        let cols = 24;
        let mut filter = ScrollRegionFilter::new(pty_rows);
        let mut child = vt100::Parser::new(pty_rows, cols, 0);
        let mut host = vt100::Parser::new(total_rows, cols, 0);
        let mut boundary = OutputBoundary::default();
        paint_widgets(&mut host, pty_rows, total_rows);

        // In-flight writes targeting rows 7..10 after a dynamic layout shrink.
        let stream = b"\x1b[8;1Hleak1\x1b[9fleak2\x1b[10;3Hleak3\x1b[9dleak4";
        replay_through_filter(&mut filter, &mut child, &mut host, &mut boundary, stream);
        assert_child_viewport_matches(&child, &host, pty_rows, cols);
        assert_widgets_intact(&host, pty_rows, total_rows);
    }

    #[test]
    fn terminal_resets_restore_scroll_region_and_request_redraw() {
        let pty_rows = 6;
        let total_rows = 10;
        let cols = 24;
        let mut filter = ScrollRegionFilter::new(pty_rows);
        let mut child = vt100::Parser::new(pty_rows, cols, 0);
        let mut host = vt100::Parser::new(total_rows, cols, 0);
        let mut boundary = OutputBoundary::default();
        paint_widgets(&mut host, pty_rows, total_rows);

        let (needs_redraw, host_bytes) =
            replay_through_filter(&mut filter, &mut child, &mut host, &mut boundary, b"\x1bc");
        assert!(needs_redraw);
        assert_eq!(host_bytes, b"\x1bc\x1b[1;6r");

        // Re-paint widgets and test soft reset (DECSTR) preserving cursor position.
        paint_widgets(&mut host, pty_rows, total_rows);
        let (needs_redraw, host_bytes) = replay_through_filter(
            &mut filter,
            &mut child,
            &mut host,
            &mut boundary,
            b"\x1b[3;4H\x1b[!p",
        );
        assert!(needs_redraw);
        assert!(host_bytes.ends_with(b"\x1b[!p\x1b[1;6r\x1b[3;4H"));
        assert_child_viewport_matches(&child, &host, pty_rows, cols);
        assert_widgets_intact(&host, pty_rows, total_rows);
    }

    #[test]
    fn test_no_params_reset() {
        let mut filter = ScrollRegionFilter::new(20);
        let (output, needs_redraw) = scan_bytes(&mut filter, b"\x1b[r");
        assert!(needs_redraw);
        assert_eq!(output, b"\x1b[1;20r");
    }

    #[test]
    fn test_zero_param_reset() {
        let mut filter = ScrollRegionFilter::new(20);
        let (output, needs_redraw) = scan_bytes(&mut filter, b"\x1b[0r");
        assert!(needs_redraw);
        assert_eq!(output, b"\x1b[1;20r");
    }

    #[test]
    fn test_semicolon_only_reset() {
        let mut filter = ScrollRegionFilter::new(20);
        let (output, needs_redraw) = scan_bytes(&mut filter, b"\x1b[;r");
        assert!(needs_redraw);
        assert_eq!(output, b"\x1b[1;20r");
    }

    #[test]
    fn test_zero_zero_reset() {
        let mut filter = ScrollRegionFilter::new(20);
        let (output, needs_redraw) = scan_bytes(&mut filter, b"\x1b[0;0r");
        assert!(needs_redraw);
        assert_eq!(output, b"\x1b[1;20r");
    }

    #[test]
    fn test_sub_region_passthrough() {
        let mut filter = ScrollRegionFilter::new(20);
        let (output, needs_redraw) = scan_bytes(&mut filter, b"\x1b[3;15r");
        assert!(!needs_redraw);
        // Sub-region passes through unchanged, no injection
        assert_eq!(output, b"\x1b[3;15r");
    }

    #[test]
    fn test_alt_screen_stripped_when_enabled() {
        let mut filter = ScrollRegionFilter::new(20).with_alt_screen_strip(true);
        let (output, needs_redraw) = scan_bytes(&mut filter, b"before\x1b[?1049hafter");
        assert!(needs_redraw);
        assert_eq!(output, b"beforeafter");

        let (output, needs_redraw) = scan_bytes(&mut filter, b"\x1b[?1049l\x1b[?47h\x1b[?1047l");
        assert!(needs_redraw);
        assert_eq!(output, b"");
    }

    #[test]
    fn test_alt_screen_split_across_chunks() {
        let mut filter = ScrollRegionFilter::new(20).with_alt_screen_strip(true);
        let mut output = Vec::new();
        output.extend(scan_bytes(&mut filter, b"x\x1b[?10").0);
        output.extend(scan_bytes(&mut filter, b"49hy").0);
        assert_eq!(output, b"xy");
    }

    #[test]
    fn test_other_private_modes_pass_through() {
        let mut filter = ScrollRegionFilter::new(20).with_alt_screen_strip(true);
        let (output, needs_redraw) = scan_bytes(&mut filter, b"\x1b[?1000h\x1b[?2004h\x1b[?25l");
        assert!(!needs_redraw);
        assert_eq!(output, b"\x1b[?1000h\x1b[?2004h\x1b[?25l");
    }

    #[test]
    fn test_alt_screen_passes_through_when_disabled() {
        let mut filter = ScrollRegionFilter::new(20);
        let (output, needs_redraw) = scan_bytes(&mut filter, b"\x1b[?1049h");
        assert!(!needs_redraw);
        assert_eq!(output, b"\x1b[?1049h");

        // Returning from an unstripped alt screen triggers a status repaint.
        let (output, needs_redraw) = scan_bytes(&mut filter, b"\x1b[?1049l");
        assert!(needs_redraw);
        assert_eq!(output, b"\x1b[?1049l");
    }

    #[test]
    fn test_omitted_or_oversized_bottom_is_constrained() {
        let mut filter = ScrollRegionFilter::new(20);

        let (output, needs_redraw) = scan_bytes(&mut filter, b"\x1b[3r\x1b[4;r\x1b[2;99r");
        assert!(needs_redraw);
        assert_eq!(output, b"\x1b[3;20r\x1b[4;20r\x1b[2;20r");
    }

    #[test]
    fn test_normal_output_passthrough() {
        let mut filter = ScrollRegionFilter::new(20);
        let (output, needs_redraw) = scan_bytes(&mut filter, b"hello world");
        assert!(!needs_redraw);
        assert_eq!(output, b"hello world");
    }

    #[test]
    fn test_other_csi_passthrough() {
        let mut filter = ScrollRegionFilter::new(20);

        let result = filter.scan_actions(b"\x1b[2J");
        assert!(!result.needs_redraw);
        assert_eq!(
            result.actions,
            vec![FilterAction::EraseDisplay {
                kind: EraseDisplay::All { selective: false },
                raw: b"\x1b[2J".to_vec(),
                origin_mode: false,
                region: (1, 20),
            }]
        );

        let (output, needs_redraw) = scan_bytes(&mut filter, b"\x1b[1J\x1b[3J\x1b[H");
        assert!(!needs_redraw);
        assert_eq!(output, b"\x1b[1J\x1b[3J\x1b[H");
    }

    #[test]
    fn test_embedded_reset() {
        let mut filter = ScrollRegionFilter::new(20);
        let (output, needs_redraw) = scan_bytes(&mut filter, b"before\x1b[rafter");
        assert!(needs_redraw);
        assert_eq!(output, b"before\x1b[1;20rafter");
    }

    #[test]
    fn test_split_sequence() {
        let mut filter = ScrollRegionFilter::new(20);

        // First chunk - state carries over
        let (output1, needs_redraw1) = scan_bytes(&mut filter, b"text\x1b[");
        assert!(!needs_redraw1);
        assert_eq!(output1, b"text");

        // Second chunk completes the sequence
        let (output2, needs_redraw2) = scan_bytes(&mut filter, b"r");
        assert!(needs_redraw2);
        assert_eq!(output2, b"\x1b[1;20r");
    }

    #[test]
    fn test_resize_updates_sequence() {
        let mut filter = ScrollRegionFilter::new(20);

        let (output, _) = scan_bytes(&mut filter, b"\x1b[r");
        assert_eq!(output, b"\x1b[1;20r");

        filter.set_pty_rows(30);

        let (output, _) = scan_bytes(&mut filter, b"\x1b[r");
        assert_eq!(output, b"\x1b[1;30r");
    }

    #[test]
    fn test_multiple_resets() {
        let mut filter = ScrollRegionFilter::new(20);
        let result = filter.scan_actions(b"\x1b[H\x1b[r\x1b[2J\x1b[0;0r");
        assert!(result.needs_redraw);
        assert_eq!(
            result.actions,
            vec![
                FilterAction::Output(b"\x1b[H\x1b[1;20r".to_vec()),
                FilterAction::EraseDisplay {
                    kind: EraseDisplay::All { selective: false },
                    raw: b"\x1b[2J".to_vec(),
                    origin_mode: false,
                    region: (1, 20),
                },
                FilterAction::Output(b"\x1b[1;20r".to_vec()),
            ]
        );
    }

    #[test]
    fn test_codex_full_reset_between_subregions_is_translated() {
        let mut filter = ScrollRegionFilter::new(16);
        let (output, needs_redraw) =
            scan_bytes(&mut filter, b"\x1b[1;16r\x1b[1;1H\x1bM\x1bM\x1b[r\x1b[1;10r");

        assert!(needs_redraw);
        assert_eq!(output, b"\x1b[1;16r\x1b[1;1H\x1bM\x1bM\x1b[1;16r\x1b[1;10r");
        assert!(!output.windows(3).any(|w| w == b"\x1b[r"));
    }
}
