//! Crabigator App - Scroll region approach
//!
//! Architecture:
//! - Set terminal scroll region to top N rows for the assistant CLI
//! - The assistant CLI renders within that region (thinks it's the full terminal)
//! - We render our status widgets below the scroll region
//! - PTY output passes through untouched

use anyhow::{Context, Result};
use crossterm::event::{Event, EventStream, MouseEvent};
use futures_util::StreamExt;
use std::io::{stdout, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::{mpsc, oneshot};
use tokio::time::interval;

use crate::capture::{screen_to_string, CaptureConfig, CaptureManager, ScrollbackUpdate};
use crate::cloud::{
    CloudClient, KeyStep, PairingSnapshot, PairingStatusResponse, SessionEventBuilder,
};
use crate::config::{Config, MiddleModule, ModulePreferences};
use crate::flow::FlowColumn;
use crate::git::GitState;
use crate::hooks::SessionStats;
use crate::ide::{self, IdeKind};
use crate::issues::IssueTracker;
use crate::mirror::MirrorPublisher;
use crate::parsers::DiffSummary;
use crate::platforms::{Platform, PlatformKind, SessionState};
use crate::ports::PortMonitor;
use crate::pr::PrTracker;
use crate::recap::RecapManager;
use crate::session_mark::SessionMark;
use crate::slack::SlackThread;
use crate::terminal::{
    escape, forward_key_to_pty, forward_mouse_to_pty, DsrChunk, DsrHandler, FilterAction,
    KittyKeyboardTracker, OscScanner, OutputBoundary, PlatformPty, QueryResponder,
    ScrollRegionFilter,
};
use crate::ui::cooldown::{self, Cooldowns};
use crate::ui::{
    compute_dynamic_status_rows_with_modules, flow_column_rect_with_modules, handoff_rows,
    split_terminal_rows, status_bar_shortcut, throbber_frame_index, Layout, MiddleSlot, ModuleData,
    PairingState, SlotContent, StatusBarRenderer, StatusModules, StatusShortcut,
};
use crate::update::{UpdateCheckResult, UpdateState};

/// Time PTY must be quiet before drawing status bar (prevents mid-burst draws)
const PTY_SETTLE_TIME: Duration = Duration::from_millis(30);
/// After this long without output, the status bar draws whatever the stream's
/// state (a synchronized update the assistant never ended, a broken sequence).
const PTY_STALE_TIME: Duration = Duration::from_millis(250);
/// How soon a flow frame that couldn't paint (mid-write) tries again.
const FLOW_RETRY: Duration = Duration::from_millis(10);

/// Git refresh interval when session is active (thinking, permission, etc.)
const GIT_INTERVAL_ACTIVE: Duration = Duration::from_secs(1);
/// Git refresh interval when session is idle (complete, ready)
const GIT_INTERVAL_IDLE: Duration = Duration::from_secs(10);

/// Hook/stats refresh interval when active
const HOOK_INTERVAL_ACTIVE: Duration = Duration::from_millis(500);
/// Hook/stats refresh interval when idle
const HOOK_INTERVAL_IDLE: Duration = Duration::from_secs(2);
/// Minimum time between transcript parses for PR links while a turn streams.
const TRANSCRIPT_SCAN_MIN_INTERVAL: Duration = Duration::from_secs(3);

/// Status draw interval when active (for smooth throbber animation)
const STATUS_DRAW_INTERVAL_ACTIVE: Duration = Duration::from_millis(50);
/// Status draw interval when idle (just needs occasional refresh)
const STATUS_DRAW_INTERVAL_IDLE: Duration = Duration::from_secs(1);
/// Minimum gap between scans of the assistant-rendered status line for cwd.
const CWD_DETECTION_INTERVAL: Duration = Duration::from_millis(100);
/// Liveness ping for long-running idle wrappers.
///
/// The server uses a much larger missed-heartbeat window before culling, so a
/// single missed send does not hide a valid session.
const CLOUD_HEARTBEAT_INTERVAL: Duration = Duration::from_secs(2 * 60 * 60);
/// Give CLIs a moment to consume remote text before submitting it.
const REMOTE_ANSWER_SUBMIT_DELAY: Duration = Duration::from_millis(10);

/// Bytes to inject into the PTY for a named dashboard/MCP key.
///
/// Option+Up uses the same xterm modified-arrow sequence a local
/// Option+Up produces (`CSI 1;3A`).
fn cloud_key_bytes(key: &str) -> Option<&'static [u8]> {
    match key {
        "shift_tab" => Some(b"\x1b[Z"),
        "escape" | "esc" => Some(b"\x1b"),
        "up" => Some(b"\x1b[A"),
        "option_up" | "alt_up" => Some(b"\x1b[1;3A"),
        "shift_left" => Some(escape::key::SHIFT_LEFT),
        "shift_right" => Some(escape::key::SHIFT_RIGHT),
        "down" => Some(b"\x1b[B"),
        "right" => Some(b"\x1b[C"),
        "left" => Some(b"\x1b[D"),
        "ctrl_c" => Some(b"\x03"),
        "tab" => Some(b"\t"),
        "enter" => Some(b"\r"),
        "backspace" => Some(b"\x7f"),
        "space" => Some(b" "),
        _ => None,
    }
}

/// Encode a dashboard/MCP answer for the child prompt.
///
/// Newlines must not be typed as Enter (`\r`), which submits.
/// Claude and Codex receive an explicit paste; opencode uses Ctrl+J (`\n`).
/// Grok uses Alt+Enter (`\x1b\r`) because Ctrl+J is a scroll binding there.
fn encode_remote_answer(text: &str, platform: PlatformKind) -> Vec<u8> {
    let text = text.trim_end().replace("\r\n", "\n").replace('\r', "\n");
    if text.is_empty() {
        return Vec::new();
    }
    match platform {
        PlatformKind::Grok => text.replace('\n', "\x1b\r").into_bytes(),
        // Keep single-key menu choices (digits, y/n) as keystrokes.
        PlatformKind::Claude if text.len() == 1 => text.into_bytes(),
        // Explicit paste boundaries bypass Codex's timing-based paste detection,
        // which otherwise turns the following Enter into another newline.
        // Claude can drop the prefix when a long answer arrives as raw keys.
        PlatformKind::Claude | PlatformKind::Codex | PlatformKind::Antigravity => [
            escape::BRACKETED_PASTE_START,
            text.as_bytes(),
            escape::BRACKETED_PASTE_END,
        ]
        .concat(),
        PlatformKind::Opencode => text.into_bytes(),
    }
}

/// How long Codex takes to open its waiting async questions after Shift+Left.
const CODEX_QUESTIONS_OPEN_DELAY: Duration = Duration::from_millis(150);

/// A remote answer that is only an option number, such as a `choose_option`
/// call. Codex's question views pick an option with its digit key, but take
/// a paste as typed text: the "Other" answer, or a note on the current row.
fn option_digit(text: &str) -> Option<u8> {
    match text.trim().as_bytes() {
        [digit @ b'1'..=b'9'] => Some(*digit),
        _ => None,
    }
}

/// Whether a remote key sequence answers a question rather than types into
/// the terminal. Prompt panels send several steps or named keys; terminal
/// keyboards and the PR board send each keystroke as one text step.
fn answers_question(steps: &[KeyStep]) -> bool {
    steps.len() > 1 || matches!(steps.first(), Some(KeyStep::Key { .. }))
}

/// Prompt panels answer a question that is not on screen as if its view
/// opened on the first row: `down` n times, then `enter`, picks row n + 1.
/// Codex reopens its async questions on the row the cursor last sat on,
/// and its arrows wrap, so send the row's digit instead. A digit picks its
/// row from anywhere, or moves onto the "Other" row for typing.
fn codex_waiting_question_steps(steps: Vec<KeyStep>) -> Vec<KeyStep> {
    let is_key = |step: &KeyStep, name: &str| matches!(step, KeyStep::Key { key } if key == name);
    let downs = steps.iter().take_while(|step| is_key(step, "down")).count();
    let picks = steps.get(downs).is_some_and(|step| is_key(step, "enter"));
    if (downs == 0 && !picks) || downs >= 9 {
        return steps;
    }
    let digit = KeyStep::Text {
        text: (downs + 1).to_string(),
    };
    std::iter::once(digit)
        .chain(steps.into_iter().skip(downs + usize::from(picks)))
        .collect()
}

/// Name the terminal question UI currently on screen so remote clients know
/// which keys select options, navigate back/forth, and confirm review pages.
fn question_ui_for_screen(platform: PlatformKind, screen: &str) -> Option<&'static str> {
    match platform {
        PlatformKind::Grok => Some(
            if crate::parsers::question_prompt::grok_question_editing(screen) {
                "grok_card_editing"
            } else {
                "grok_card"
            },
        ),
        PlatformKind::Opencode => Some(
            if crate::parsers::question_prompt::opencode_question_write_in(screen) {
                "opencode_write_in"
            } else {
                "opencode"
            },
        ),
        PlatformKind::Antigravity => Some(
            if crate::parsers::question_prompt::antigravity_question_write_in(screen) {
                "antigravity_write_in"
            } else {
                "antigravity"
            },
        ),
        PlatformKind::Codex => match crate::parsers::question_prompt::codex_question_view(screen) {
            Some(crate::parsers::CodexQuestionView::Confirm) => Some("codex_confirm"),
            Some(crate::parsers::CodexQuestionView::Sync) => Some(
                if crate::parsers::question_prompt::codex_sync_notes_open(screen) {
                    "codex_sync_notes"
                } else {
                    "codex_sync"
                },
            ),
            Some(crate::parsers::CodexQuestionView::Async) => Some("codex_async"),
            Some(crate::parsers::CodexQuestionView::Update) => Some("codex_update"),
            None => None,
        },
        PlatformKind::Claude => None,
    }
}

/// Result from background git refresh
struct GitRefreshResult {
    cwd: PathBuf,
    generation: u64,
    git_state: GitState,
    diff_summary: DiffSummary,
    /// Time taken for git status refresh (ms)
    git_time_ms: u64,
    /// Time taken for diff summary parsing (ms)
    diff_time_ms: u64,
}

fn spawn_git_refresh(
    tx: mpsc::Sender<GitRefreshResult>,
    cwd: PathBuf,
    generation: u64,
    capture_timing: bool,
) {
    tokio::spawn(async move {
        let git_state_tmp = GitState::new();
        let diff_summary_tmp = DiffSummary::new();

        // Run git status and diff parsing concurrently instead of sequentially.
        let (git_pair, diff_pair) = tokio::join!(
            async {
                let start = Instant::now();
                let res = git_state_tmp.refresh_in_dir(&cwd).await;
                let ms = if capture_timing {
                    start.elapsed().as_millis() as u64
                } else {
                    0
                };
                (res, ms)
            },
            async {
                let start = Instant::now();
                let res = diff_summary_tmp.refresh_in_dir(&cwd).await;
                let ms = if capture_timing {
                    start.elapsed().as_millis() as u64
                } else {
                    0
                };
                (res, ms)
            }
        );

        let (git_result, git_time_ms) = git_pair;
        let (diff_result, diff_time_ms) = diff_pair;
        let git_state = git_result.unwrap_or_default();
        let diff_summary = diff_result.unwrap_or_default();
        let _ = tx
            .send(GitRefreshResult {
                cwd,
                generation,
                git_state,
                diff_summary,
                git_time_ms,
                diff_time_ms,
            })
            .await;
    });
}

pub struct App {
    pub running: bool,
    pub platform: Box<dyn Platform>,
    pub platform_pty: PlatformPty,
    pub git_state: GitState,
    pub diff_summary: DiffSummary,
    pub session_stats: SessionStats,
    herdr: crate::herdr::HerdrReporter,
    pub last_mouse_event: Option<MouseEvent>,

    // Layout
    pub total_rows: u16,
    pub total_cols: u16,
    pub pty_rows: u16,
    pub status_rows: u16,

    /// Current working directory for platform stats
    cwd: std::path::PathBuf,
    /// Launch cwd used to identify platform stats/log files. This stays stable
    /// even when the assistant moves its shell into another worktree.
    stats_cwd: std::path::PathBuf,
    /// 'path:<cwd>' when this session runs in a linked git worktree — its PR
    /// dispositions then stick to the directory. None in a main checkout,
    /// where dispositions key by the cloud session id instead.
    pr_path_scope: Option<String>,
    /// Detected IDE for clickable hyperlinks
    ide: IdeKind,
    pty_rx: mpsc::Receiver<Vec<u8>>,
    /// Mirror publisher for external inspection
    mirror_publisher: MirrorPublisher,
    /// Output capture manager for streaming
    capture_manager: CaptureManager,
    /// Handles terminal DSR responses for CLIs that request cursor position
    dsr_handler: DsrHandler,
    query_responder: QueryResponder,
    /// Follows the child's kitty keyboard protocol push/pop so modified keys
    /// are encoded the way it expects
    kitty_keyboard: KittyKeyboardTracker,
    /// Scans for OSC title sequences from the CLI
    osc_scanner: OscScanner,
    /// Keeps child PTY scroll-region resets constrained to Crabigator's PTY area
    scroll_region_filter: ScrollRegionFilter,
    /// Native terminal title extracted from OSC sequences (e.g., "Claude Code Ghostty Integration")
    terminal_title: Option<String>,
    /// Title actually shown in the changes widget and dashboard.
    display_title: Option<String>,
    /// History of all terminal titles during this session
    title_history: Vec<String>,
    /// Unix timestamps (seconds) matching `title_history`
    title_timestamps: Vec<u64>,
    /// Chronological AI-generated toplines pushed back from the cloud
    topline_history: Vec<crate::cloud::ToplineHistoryEntry>,
    /// Time taken for initial git refresh (set once on first load)
    initial_git_time_ms: Option<u64>,
    /// Time taken for initial diff parsing (set once on first load)
    initial_diff_time_ms: Option<u64>,
    /// Cloud client for streaming to the configured service (optional)
    cloud_client: Option<CloudClient>,
    /// Last state sent to cloud (to avoid duplicate events)
    last_cloud_state: Option<SessionState>,
    /// Only the first key or paste following a completion needs to dismiss a push.
    awaiting_completion_input: bool,
    /// Last title sent to cloud (to avoid duplicate events)
    last_cloud_title: Option<String>,
    /// Last Slack thread list sent to cloud.
    last_cloud_slack_threads: Vec<SlackThread>,
    /// Last PR-attached Slack thread list sent to cloud.
    last_cloud_pr_slack_threads: Vec<SlackThread>,
    /// Whether we've sent an initial stats payload to cloud
    cloud_stats_sent: bool,
    /// The prompt count in the last stats event sent to the cloud.
    last_cloud_stats_prompts: Option<u32>,
    /// The completion timestamp (whole seconds) in the last stats event sent to the cloud.
    last_cloud_stats_completions_at: Option<u64>,
    /// The flow scene last sent to the cloud, and when (see `send_cloud_flow`).
    last_cloud_flow: Option<crate::cloud::FlowEvent>,
    last_cloud_flow_at: Instant,
    /// Whether we've sent a prompt event (to track clearing)
    last_cloud_prompt_sent: bool,
    /// The active prompt last sent to the cloud. Codex's async questions
    /// change while the session stays in the question state.
    last_cloud_active_prompt: Option<crate::platforms::ActivePrompt>,
    /// Number of options in last sent exit plan prompt (for re-sending when options appear)
    last_exit_plan_option_count: usize,
    /// Retry counter for exit plan prompt parsing (limits fallback sends)
    last_exit_plan_retry_count: usize,
    /// The AskUserQuestion page last sent to the cloud, so page changes,
    /// checkbox toggles and the review page reach the dashboard once each
    last_question_screen: Option<crate::parsers::QuestionScreen>,
    /// The question UI variant last sent to the cloud (detects write-in / notes toggles)
    last_question_ui: Option<&'static str>,
    /// Last observed Codex sync unanswered count, so count changes always republish
    last_codex_unanswered: Option<usize>,
    /// Ticks on rows of Claude's question page that are above the screen.
    hidden_ticks: crate::cloud::HiddenTicks,
    /// Tracks answered pages in Codex's synchronous question dialog.
    codex_sync_answers: crate::cloud::CodexSyncAnswers,
    /// The Codex question menu on screen at the last capture. Remote
    /// answers open waiting async questions first, and ctrl+] reaches
    /// Codex's "skip" while its async questions are open.
    codex_question_prompt: Option<crate::parsers::CodexQuestionPrompt>,
    /// Tracks Codex's startup update prompt and in-progress self-update so
    /// Crabigator can show Thinking while updating and respawn Codex in place.
    codex_update: CodexUpdateTracker,
    /// Normalized CLI arguments originally passed to the assistant process,
    /// preserved when respawning Codex after a self-update.
    platform_spawn_args: Vec<String>,
    /// Pairing state for mobile device linking
    pairing_state: PairingState,
    /// Automatic per-turn recap state
    recap_manager: RecapManager,
    /// Tracks PRs created/updated during this session for the recap panel
    pr_tracker: PrTracker,
    /// Tracks GitHub and Linear issues mentioned in the session transcript
    issue_tracker: IssueTracker,
    /// Polls listening TCP ports scoped to this session and repo when Ports is shown
    port_monitor: PortMonitor,
    /// Rotatable status-bar modules (`Stats`, `Left-Mid`, `Right-Mid`) and pickers
    status_modules: StatusModules,
    question_sound: bool,
    /// Where the last per-tick transcript scan for PR links left off, so the
    /// scan skips unchanged transcripts and re-reads only the current turn.
    transcript_scan_cursor: Option<crate::recap::TranscriptCursor>,
    /// When the transcript was last parsed for PR links. While a turn streams,
    /// the file changes on every tick, so parses are rate limited.
    last_transcript_scan: Instant,
    /// Update state for version banner
    update_state: UpdateState,
    /// Last time we polled pairing status
    last_pairing_poll: Instant,
    /// Pending pairing poll result
    pending_pairing_poll: Option<std::sync::mpsc::Receiver<anyhow::Result<PairingStatusResponse>>>,
    /// Whether there are active viewers watching via dashboard/phone
    /// When false, we reduce screen send frequency to save DO costs
    cloud_viewers_active: bool,
    /// Last time we sent a screen event when no viewers are active
    /// Used to throttle to 15s intervals instead of 100ms
    last_reduced_screen_send: Instant,
    /// Last time we flushed all state when no viewers are active
    /// Used for periodic 15s flush to keep DO state somewhat fresh
    last_no_viewer_flush: Instant,
    /// Hash of last git state sent to cloud (for deduplication)
    last_cloud_git_hash: Option<u64>,
    /// Hash of last changes sent to cloud (for deduplication)
    last_cloud_changes_hash: Option<u64>,
    /// Hash of last screen sent to cloud (for deduplication)
    last_cloud_screen_hash: Option<u64>,
    /// Tracks Claude Code autocomplete suggestions from the vt100 screen
    suggestion_tracker: crate::parsers::SuggestionTracker,
    /// Hash of last status bar state (to avoid flickering redraws)
    last_status_bar_hash: Option<u64>,
    /// Stateful differential status bar renderer + per-module row caches.
    status_bar_renderer: StatusBarRenderer,
    /// Monotonic versions bumped only when git_state / diff_summary content changes.
    git_version: u64,
    diff_version: u64,
    last_git_content_hash: Option<u64>,
    last_diff_content_hash: Option<u64>,
    /// Memoized dynamic layout inputs so no-op 50ms ticks skip layout recomputation.
    last_layout_input_hash: Option<u64>,
    last_handoff_rows: u16,
    /// Tracks PTY output chunks so CWD screen scanning skips idle ticks.
    pty_output_seq: u64,
    last_cwd_scan_pty_seq: u64,
    last_cwd_platform_dir: Option<PathBuf>,
    /// Fading tints for the state indicator and PR status cells that changed
    /// recently, matching the PR board's cooldown.
    cooldowns: Cooldowns,
    /// Session ID for cloud registration retry
    session_id: String,
    /// Colored identity chip shown in stats and on the PR board.
    session_mark: SessionMark,
    /// The flow column's scene (off with `[flow] enabled = false`).
    flow: FlowColumn,
    /// Where the assistant's output stands, so the status bar can draw
    /// between its writes rather than only after it falls silent.
    output_boundary: OutputBoundary,
    /// The height of Claude's agent panel under its prompt: when it grows,
    /// the assistant is repainted.
    agent_panel: crate::parsers::AgentPanelWatch,
    /// Number of cloud init retry attempts
    cloud_init_retry_count: u32,
    /// Last cloud init attempt time
    last_cloud_init_attempt: Option<Instant>,
    /// Pending cloud init result
    pending_cloud_init: Option<oneshot::Receiver<anyhow::Result<CloudClient>>>,
    /// Pairing snapshot (linked devices, pairing code) fetched after the
    /// cloud session registers; applied when it lands.
    pending_pairing_init: Option<oneshot::Receiver<PairingSnapshot>>,
    /// Live update check started before raw mode; a newly found update turns
    /// into the handoff banner when the result arrives.
    pending_update_check: Option<oneshot::Receiver<UpdateCheckResult>>,
    /// Last time assistant directory evidence was checked
    last_cwd_detection: Instant,
    /// Attach clients currently connected to this session's socket.
    attach_clients: usize,
}

/// Keep one alert per question, including a replacement that arrives between state polls.
#[derive(Default)]
struct QuestionAlert {
    waiting: bool,
    questions: Option<Vec<crate::platforms::Question>>,
}

impl QuestionAlert {
    fn update(
        &mut self,
        state: SessionState,
        prompt: Option<&crate::platforms::ActivePrompt>,
    ) -> bool {
        if state != SessionState::Question {
            self.waiting = false;
            self.questions = None;
            return false;
        }
        let mut alert = !self.waiting;
        self.waiting = true;
        // Log prompts contain the full question set across page and cursor changes.
        if let Some(crate::platforms::ActivePrompt::Question { questions }) = prompt {
            if self.questions.as_ref() != Some(questions) {
                alert |= self.questions.is_some();
                self.questions = Some(questions.clone());
            }
        }
        alert
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum CodexUpdatePhase {
    #[default]
    Idle,
    PromptVisible {
        cursor_row: u32,
    },
    PromptDismissed,
    Updating,
}

/// Follows Codex's startup update dialog from prompt -> updater -> respawn.
///
/// Only latches updater output after the update prompt has actually been shown
/// in this child process, so normal sessions discussing update strings never
/// trigger a respawn on exit.
#[derive(Debug, Default)]
struct CodexUpdateTracker {
    phase: CodexUpdatePhase,
}

impl CodexUpdateTracker {
    fn is_updating(&self) -> bool {
        self.phase == CodexUpdatePhase::Updating
    }

    fn reset(&mut self) {
        self.phase = CodexUpdatePhase::Idle;
    }

    fn next_row(row: u32) -> u32 {
        match row {
            1 => 2,
            2 => 3,
            _ => 1,
        }
    }

    fn prev_row(row: u32) -> u32 {
        match row {
            1 => 3,
            2 => 1,
            _ => 2,
        }
    }

    fn see_screen(&mut self, screen: &str, update_cursor: Option<u32>) {
        if self.phase == CodexUpdatePhase::Updating {
            if codex_composer_visible(screen) {
                self.phase = CodexUpdatePhase::Idle;
            }
            return;
        }
        if let Some(cursor_row) = update_cursor {
            self.phase = CodexUpdatePhase::PromptVisible { cursor_row };
            return;
        }
        match self.phase {
            CodexUpdatePhase::PromptVisible { .. } => {
                if codex_update_running_text(screen) {
                    self.phase = CodexUpdatePhase::Updating;
                } else if codex_composer_visible(screen) {
                    self.phase = CodexUpdatePhase::Idle;
                } else {
                    self.phase = CodexUpdatePhase::PromptDismissed;
                }
            }
            CodexUpdatePhase::PromptDismissed => {
                if codex_update_running_text(screen) {
                    self.phase = CodexUpdatePhase::Updating;
                } else if codex_composer_visible(screen) {
                    self.phase = CodexUpdatePhase::Idle;
                }
            }
            CodexUpdatePhase::Idle | CodexUpdatePhase::Updating => {}
        }
    }

    fn see_drained_output(&mut self, screen: &str, chunk: &[u8]) {
        if !matches!(
            self.phase,
            CodexUpdatePhase::PromptVisible { .. } | CodexUpdatePhase::PromptDismissed
        ) {
            return;
        }
        let chunk_text = String::from_utf8_lossy(chunk);
        if codex_update_running_text(screen) || codex_update_running_text(&chunk_text) {
            self.phase = CodexUpdatePhase::Updating;
        }
    }

    fn note_key_event(&mut self, key: crossterm::event::KeyEvent) -> bool {
        use crossterm::event::{KeyCode, KeyModifiers};
        let CodexUpdatePhase::PromptVisible { cursor_row } = self.phase else {
            return false;
        };
        let was_updating = self.is_updating();
        if key.modifiers.contains(KeyModifiers::CONTROL)
            && matches!(key.code, KeyCode::Char('c') | KeyCode::Char('d'))
        {
            self.phase = CodexUpdatePhase::Idle;
        } else if key.modifiers.is_empty() {
            match key.code {
                KeyCode::Char('1') => self.phase = CodexUpdatePhase::Updating,
                KeyCode::Char('2') | KeyCode::Char('3') | KeyCode::Esc => {
                    self.phase = CodexUpdatePhase::Idle;
                }
                KeyCode::Enter => {
                    self.phase = if cursor_row == 1 {
                        CodexUpdatePhase::Updating
                    } else {
                        CodexUpdatePhase::Idle
                    };
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    self.phase = CodexUpdatePhase::PromptVisible {
                        cursor_row: Self::next_row(cursor_row),
                    };
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    self.phase = CodexUpdatePhase::PromptVisible {
                        cursor_row: Self::prev_row(cursor_row),
                    };
                }
                _ => {}
            }
        }
        self.is_updating() != was_updating
    }

    fn note_input_bytes(&mut self, bytes: &[u8]) -> bool {
        let was_updating = self.is_updating();
        let mut i = 0;
        while i < bytes.len() {
            let CodexUpdatePhase::PromptVisible { cursor_row } = self.phase else {
                break;
            };
            let rest = &bytes[i..];
            if rest.starts_with(b"\x1b[A") || rest.starts_with(b"\x1bOA") {
                self.phase = CodexUpdatePhase::PromptVisible {
                    cursor_row: Self::prev_row(cursor_row),
                };
                i += 3;
                continue;
            }
            if rest.starts_with(b"\x1b[B") || rest.starts_with(b"\x1bOB") {
                self.phase = CodexUpdatePhase::PromptVisible {
                    cursor_row: Self::next_row(cursor_row),
                };
                i += 3;
                continue;
            }
            match rest[0] {
                b'1' => self.phase = CodexUpdatePhase::Updating,
                b'2' | b'3' | 0x1b | 0x03 | 0x04 => self.phase = CodexUpdatePhase::Idle,
                b'\r' | b'\n' => {
                    self.phase = if cursor_row == 1 {
                        CodexUpdatePhase::Updating
                    } else {
                        CodexUpdatePhase::Idle
                    };
                }
                b'j' => {
                    self.phase = CodexUpdatePhase::PromptVisible {
                        cursor_row: Self::next_row(cursor_row),
                    };
                }
                b'k' => {
                    self.phase = CodexUpdatePhase::PromptVisible {
                        cursor_row: Self::prev_row(cursor_row),
                    };
                }
                _ => {}
            }
            i += 1;
        }
        self.is_updating() != was_updating
    }
}

fn codex_update_cursor_row(screen: &str) -> Option<u32> {
    if crate::parsers::detect_codex_question_prompt(screen)
        != Some(crate::parsers::CodexQuestionPrompt::Update)
    {
        return None;
    }
    Some(
        crate::parsers::QuestionScreen::parse(screen)
            .and_then(|parsed| match parsed {
                crate::parsers::QuestionScreen::Page { rows, .. } => {
                    rows.iter().find(|r| r.cursor).map(|r| r.number)
                }
                _ => None,
            })
            .unwrap_or(1),
    )
}

fn codex_update_running_text(text: &str) -> bool {
    let stripped = crate::parsers::strip_ansi_for_debug(text);
    stripped.contains("Updating Codex via `")
        || stripped.contains("Updating the local background server")
        || stripped.contains("Update ran successfully! Please restart Codex.")
        || stripped.contains("Relaunch Codex to reconnect.")
}

fn codex_composer_visible(screen: &str) -> bool {
    let stripped = crate::parsers::strip_ansi_for_debug(screen);
    stripped.contains("Ask Codex to do anything")
        || stripped.contains("? for shortcuts")
        || stripped.contains("← for agents")
        || stripped.contains("context left")
}

fn last_nonempty_row_count(screen: &vt100::Screen) -> u16 {
    let (rows, cols) = screen.size();
    let mut last_nonempty = 0u16;
    for row in 0..rows {
        let has_content = (0..cols).any(|col| {
            screen
                .cell(row, col)
                .is_some_and(|cell| !cell.contents().trim().is_empty())
        });
        if has_content {
            last_nonempty = row + 1;
        }
    }
    last_nonempty
}

impl App {
    pub async fn new(
        cols: u16,
        rows: u16,
        platform: Box<dyn Platform>,
        platform_args: Vec<String>,
        capture_enabled: bool,
        update_state: UpdateState,
        pending_update_check: Option<oneshot::Receiver<UpdateCheckResult>>,
    ) -> Result<Self> {
        let (pty_tx, pty_rx) = mpsc::channel(256);

        let pairing_state = PairingState::default();
        let recap_manager = RecapManager::load();
        crate::cli::profile_mark("App::new: recap manager loaded");
        let pr_tracker = PrTracker::new();
        crate::cli::profile_mark("App::new: PR tracker created");
        let initial_handoff_rows = handoff_rows(
            cols,
            &pairing_state,
            &update_state,
            recap_manager.state(),
            recap_manager.enabled_toast_visible(),
            pr_tracker.prs(),
        );

        // Reserve only the handoff rows with visible content, keeping at least
        // four widget data rows and one assistant PTY row when possible.
        let (pty_rows, status_rows) = split_terminal_rows(rows, initial_handoff_rows);

        let config = Config::load().unwrap_or_default();
        let status_modules = StatusModules::new(config.modules.clone());

        // Give the assistant CLI only the top portion. CRABIGATOR_FLOW tells
        // flow's Claude Code plugin (if installed) that crabigator draws the
        // scene (or, off, keeps it off), so it doesn't show twice.
        let platform_spawn_args = platform.spawn_args(platform_args);
        let platform_pty = PlatformPty::new(
            pty_tx,
            cols,
            pty_rows,
            platform.command(),
            platform_spawn_args.clone(),
            &[("CRABIGATOR_FLOW", Some("1"))],
        )
        .await?;
        crate::cli::profile_mark("App::new: assistant CLI spawned in PTY");
        let git_state = GitState::new();
        let diff_summary = DiffSummary::new();
        let session_stats = SessionStats::new();

        // Get current working directory for platform stats
        let cwd = std::env::current_dir().unwrap_or_default();
        let cwd_str = cwd.to_string_lossy().to_string();

        // Detect IDE from config or environment
        let ide = config
            .ide
            .as_deref()
            .and_then(IdeKind::from_config)
            .unwrap_or_else(ide::detect_ide);

        // Create mirror publisher (always enabled for inspection by other instances)
        let session_id = std::env::var("CRABIGATOR_SESSION_ID").unwrap_or_default();
        let session_mark = SessionMark::assign(&session_id);
        let mut mirror_publisher = MirrorPublisher::new(
            true,
            session_id.clone(),
            platform.kind(),
            cwd_str.clone(),
            capture_enabled,
        );
        mirror_publisher.set_session_mark(session_mark);
        // The flow column's scene is claimed now, beside the mark, so
        // sessions starting together see each other's claims.
        let hook_log = (platform.kind() == PlatformKind::Claude)
            .then(|| crate::platforms::claude_code::activity_log_path(&session_id));
        let flow = FlowColumn::new(&session_id, session_mark, hook_log, &config.flow);
        mirror_publisher.set_flow_scene(flow.scene());

        // Worktree sessions scope their PR dispositions to the directory, so a
        // dismissal sticks for future sessions there without touching the
        // group's other sessions.
        let pr_path_scope = crate::git::worktree_pr_scope(&cwd);
        mirror_publisher.set_pr_scope(pr_path_scope.clone());
        crate::cli::profile_mark("App::new: config/ide/mirror/worktree scope ready");

        // Create capture manager for output streaming
        // Must match PTY dimensions for escape sequences to work correctly
        let capture_config = CaptureConfig {
            enabled: capture_enabled,
            session_id: session_id.clone(),
        };
        let capture_manager = CaptureManager::new(capture_config, platform.kind(), cols, pty_rows)?;
        crate::cli::profile_mark("App::new: capture manager ready");
        let platform_strips_alt_screen = platform.uses_alt_screen();

        // Note: We don't pre-initialize transcript_path on startup because we can't
        // reliably determine which session is being resumed. Platform stats provide
        // the correct transcript_path once the assistant starts.

        let mut app = Self {
            running: true,
            question_sound: config.question_sound,
            platform,
            platform_pty,
            git_state,
            diff_summary,
            session_stats,
            herdr: crate::herdr::HerdrReporter::from_env(),
            last_mouse_event: None,
            total_rows: rows,
            total_cols: cols,
            pty_rows,
            status_rows,
            cwd: cwd.clone(),
            stats_cwd: cwd,
            pr_path_scope,
            // Registered in the background by spawn_cloud_init below.
            cloud_client: None,
            ide,
            pty_rx,
            mirror_publisher,
            capture_manager,
            dsr_handler: DsrHandler::new(),
            query_responder: QueryResponder::new(platform_strips_alt_screen),
            kitty_keyboard: KittyKeyboardTracker::new(),
            osc_scanner: OscScanner::new(),
            scroll_region_filter: ScrollRegionFilter::new(pty_rows)
                .with_alt_screen_strip(platform_strips_alt_screen),
            terminal_title: None,
            display_title: None,
            title_history: Vec::new(),
            title_timestamps: Vec::new(),
            topline_history: Vec::new(),
            initial_git_time_ms: None,
            initial_diff_time_ms: None,
            last_cloud_state: None,
            awaiting_completion_input: false,
            last_cloud_title: None,
            last_cloud_slack_threads: Vec::new(),
            last_cloud_pr_slack_threads: Vec::new(),
            cloud_stats_sent: false,
            last_cloud_stats_prompts: None,
            last_cloud_stats_completions_at: None,
            last_cloud_flow: None,
            last_cloud_flow_at: Instant::now(),
            last_cloud_prompt_sent: false,
            last_cloud_active_prompt: None,
            last_exit_plan_option_count: 0,
            last_exit_plan_retry_count: 0,
            last_question_screen: None,
            last_question_ui: None,
            last_codex_unanswered: None,
            hidden_ticks: Default::default(),
            codex_sync_answers: Default::default(),
            codex_question_prompt: None,
            codex_update: CodexUpdateTracker::default(),
            platform_spawn_args,
            pairing_state,
            recap_manager,
            pr_tracker,
            issue_tracker: IssueTracker::new(),
            port_monitor: PortMonitor::new(),
            status_modules,
            transcript_scan_cursor: None,
            last_transcript_scan: Instant::now(),
            update_state,
            last_pairing_poll: Instant::now(),
            pending_pairing_poll: None,
            cloud_viewers_active: false,
            last_reduced_screen_send: Instant::now(),
            last_no_viewer_flush: Instant::now(),
            last_cloud_git_hash: None,
            last_cloud_changes_hash: None,
            last_cloud_screen_hash: None,
            suggestion_tracker: crate::parsers::SuggestionTracker::new(),
            last_status_bar_hash: None,
            status_bar_renderer: StatusBarRenderer::new(),
            git_version: 0,
            diff_version: 0,
            last_git_content_hash: None,
            last_diff_content_hash: None,
            last_layout_input_hash: None,
            last_handoff_rows: initial_handoff_rows,
            pty_output_seq: 0,
            last_cwd_scan_pty_seq: u64::MAX,
            last_cwd_platform_dir: None,
            cooldowns: Cooldowns::default(),
            session_mark,
            flow,
            output_boundary: OutputBoundary::default(),
            agent_panel: Default::default(),
            session_id,
            cloud_init_retry_count: 0,
            last_cloud_init_attempt: None,
            pending_cloud_init: None,
            pending_pairing_init: None,
            pending_update_check,
            last_cwd_detection: Instant::now() - CWD_DETECTION_INTERVAL,
            attach_clients: 0,
        };
        // Cloud registration is three network round trips; run it in the
        // background so the assistant's first screen never waits on it.
        app.spawn_cloud_init();
        app.herdr.sync(&app.session_stats, app.platform.kind());
        Ok(app)
    }

    /// Make the cloud (streaming) session ID a way back into this session: alias
    /// the stats file and the session directory under it, and record it in the
    /// mirror. The status bar and dashboard URLs show that ID — often the only one
    /// at hand — so it has to lead back to the session directory and transcript.
    ///
    /// Called from both registration paths (startup and the reconnect retry), and
    /// safe to repeat: aliasing an existing link is a no-op.
    fn link_cloud_session(&mut self) {
        let Some(cloud_id) = self
            .cloud_client
            .as_ref()
            .and_then(|client| client.session_id())
            .map(str::to_string)
        else {
            return;
        };
        #[cfg(unix)]
        {
            symlink_session_alias(
                &format!("/tmp/crabigator-stats-{}.json", self.session_id),
                &format!("/tmp/crabigator-stats-{}.json", cloud_id),
            );
            symlink_session_alias(
                &format!("/tmp/crabigator-{}", self.session_id),
                &format!("/tmp/crabigator-{}", cloud_id),
            );
        }
        self.mirror_publisher.set_cloud_session_id(cloud_id);
    }

    /// Register this session with the cloud: device, then session, then the
    /// event WebSocket. Runs as a background task (see `spawn_cloud_init`).
    async fn init_cloud_client(
        session_id: String,
        cwd: String,
        platform: String,
        pr_scope: Option<String>,
        session_mark: SessionMark,
    ) -> anyhow::Result<CloudClient> {
        let mut client = CloudClient::new()?;
        client
            .register_session(
                &session_id,
                &cwd,
                &platform,
                pr_scope.as_deref(),
                &session_mark,
            )
            .await?;
        Ok(client)
    }

    /// Start cloud registration on the runtime and remember the receiver;
    /// `poll_startup_tasks` adopts the client when it arrives. Spawning on the
    /// main runtime keeps the WebSocket tasks alive for the whole session.
    fn spawn_cloud_init(&mut self) {
        let session_id = self.session_id.clone();
        let cwd = self.cwd.to_string_lossy().to_string();
        let platform = self.platform.kind().as_str().to_string();
        let pr_scope = self.pr_path_scope.clone();
        let session_mark = self.session_mark;
        let (tx, rx) = oneshot::channel();
        tokio::spawn(async move {
            let result =
                Self::init_cloud_client(session_id, cwd, platform, pr_scope, session_mark).await;
            let _ = tx.send(result);
        });
        self.pending_cloud_init = Some(rx);
    }

    /// Take a freshly registered cloud client into service and catch it up on
    /// anything that happened while it was connecting.
    fn adopt_cloud_client(&mut self, client: CloudClient) {
        self.cloud_client = Some(client);
        self.link_cloud_session();
        if let Some(ref cloud) = self.cloud_client {
            cloud.spawn_update_session_mark(self.session_mark);
        }
        self.cloud_init_retry_count = 0;
        // The state goes out with the connection sync in
        // maybe_send_initial_scrollback, the same path a reconnect uses.
        if let Some(title) = self.display_title.clone() {
            self.send_cloud_title_event(title);
        }
        self.send_cloud_slack_threads_event();
        self.spawn_pairing_init();
        crate::cli::profile_mark("cloud: client adopted by main loop");
    }

    /// Fetch linked devices and a pairing code in the background; the status
    /// bar shows the code once `poll_startup_tasks` applies the snapshot.
    fn spawn_pairing_init(&mut self) {
        if let Some(ref client) = self.cloud_client {
            self.pending_pairing_init = Some(client.spawn_pairing_snapshot());
        }
    }

    /// True while any background startup task is still running.
    fn has_pending_startup_tasks(&self) -> bool {
        self.pending_cloud_init.is_some()
            || self.pending_pairing_init.is_some()
            || self.pending_update_check.is_some()
    }

    /// Collect finished background startup work: cloud registration, the
    /// pairing snapshot, and the live update check. Returns true when the
    /// status bar has something new to show.
    fn poll_startup_tasks(&mut self) -> bool {
        use oneshot::error::TryRecvError;
        let mut changed = false;

        if let Some(rx) = self.pending_cloud_init.as_mut() {
            match rx.try_recv() {
                Ok(Ok(client)) => {
                    self.pending_cloud_init = None;
                    self.adopt_cloud_client(client);
                    changed = true;
                }
                Ok(Err(e)) => {
                    self.pending_cloud_init = None;
                    crate::cli::profile_mark(&format!("cloud: registration failed: {e}"));
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Closed) => self.pending_cloud_init = None,
            }
        }

        if let Some(rx) = self.pending_pairing_init.as_mut() {
            match rx.try_recv() {
                Ok(snapshot) => {
                    self.pending_pairing_init = None;
                    if let Some(linked) = snapshot.has_linked_devices {
                        self.pairing_state.has_linked_devices = linked;
                    }
                    if let Some(pairing) = snapshot.pairing {
                        self.pairing_state.pairing_token = Some(pairing.token);
                        self.pairing_state.pairing_code = Some(pairing.code);
                    }
                    changed = true;
                    crate::cli::profile_mark("cloud: pairing snapshot applied");
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Closed) => self.pending_pairing_init = None,
            }
        }

        if let Some(rx) = self.pending_update_check.as_mut() {
            match rx.try_recv() {
                Ok(result) => {
                    self.pending_update_check = None;
                    // The modal is only possible before raw mode, so a newly
                    // found update shows as the banner for this session, as
                    // does a newer version or one-liner than the cache had.
                    if result.update_available
                        && (!self.update_state.update_available
                            || self.update_state.new_version != result.new_version
                            || self.update_state.summary != result.summary)
                    {
                        self.update_state = UpdateState::from_check(&result, true);
                        changed = true;
                    }
                    crate::cli::profile_mark("update check: live result applied");
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Closed) => self.pending_update_check = None,
            }
        }

        if changed {
            self.last_status_bar_hash = None;
        }
        changed
    }

    /// Set scroll region to constrain PTY output to top area
    fn setup_scroll_region(&self, initial: bool) -> Result<()> {
        let mut stdout = stdout();

        // On initial setup, scroll existing content up into scrollback
        // so Claude can start in fresh space without losing history
        if initial {
            // Scroll the entire visible area up by printing newlines
            // This pushes existing content into scrollback
            for _ in 0..self.total_rows {
                writeln!(stdout)?;
            }
            // Move cursor back to top of screen
            write!(stdout, "{}", escape::CURSOR_HOME)?;
            // Clear status bar area
            write!(stdout, "{}", escape::cursor_to(self.pty_rows + 1, 1))?;
            write!(stdout, "{}", escape::CLEAR_TO_END)?;
            // Return to top
            write!(stdout, "{}", escape::CURSOR_HOME)?;
        }

        // DECSTBM: Set Top and Bottom Margins (1-indexed)
        // This constrains scrolling to rows 1 through pty_rows
        write!(stdout, "{}", escape::scroll_region(1, self.pty_rows))?;

        stdout.flush()?;
        Ok(())
    }

    /// Reset scroll region to full screen
    fn reset_scroll_region(&self) -> Result<()> {
        let mut stdout = stdout();
        write!(stdout, "{}", escape::SCROLL_REGION_RESET)?;
        stdout.flush()?;
        Ok(())
    }

    /// How the assistant CLI exited, if the main loop saw it exit.
    pub fn assistant_exit_status(&self) -> Option<portable_pty::ExitStatus> {
        self.platform_pty.exit_status()
    }

    /// A resize round-trip (one row shorter, then back), which makes the
    /// assistant repaint from scratch.
    ///
    /// Sent once shortly after startup, to work around a Claude Code v2.1.117+
    /// rendering regression where, under a constrained scroll region, the
    /// welcome screen stays pinned at the top and subsequent content
    /// overwrites itself once the PTY fills. Also sent when Claude's agent
    /// panel grows, which can leave stale rows in Ghostty. Running the full
    /// resize dance — clear the status area, re-emit the scroll region, PTY
    /// ioctl — kicks Claude out of the bad state; a bare PTY resize alone is
    /// not enough. The user sees a one-frame flicker.
    fn resize_nudge(&mut self) -> Result<()> {
        let orig_rows = self.total_rows;
        if orig_rows >= 2 && self.pty_rows >= 2 {
            self.handle_resize(self.total_cols, orig_rows - 1)?;
            self.handle_resize(self.total_cols, orig_rows)?;
        }
        Ok(())
    }

    /// Clear the status bar area (below scroll region) to remove artifacts
    fn clear_status_area(&self) -> Result<()> {
        let mut stdout = stdout();
        // Save cursor so we don't disrupt PTY cursor position
        write!(stdout, "{}", escape::CURSOR_SAVE)?;
        // Move to first status bar row and clear from there to end of screen
        write!(stdout, "{}", escape::cursor_to(self.pty_rows + 1, 1))?;
        write!(stdout, "{}", escape::CLEAR_TO_END)?;
        // Re-establish scroll region after operating outside it to prevent
        // some terminals from resetting cursor origin or scroll context
        write!(stdout, "{}", escape::scroll_region(1, self.pty_rows))?;
        // Restore cursor to PTY position
        write!(stdout, "{}", escape::CURSOR_RESTORE)?;
        stdout.flush()?;
        Ok(())
    }

    pub async fn run(&mut self) -> Result<()> {
        let mut last_status_draw = Instant::now();
        let mut last_throbber_draw = Instant::now();
        let mut last_pty_output = Instant::now();
        let mut last_settled_screen_output = last_pty_output;
        let mut last_git_refresh = Instant::now();
        let mut last_hook_refresh = Instant::now();
        let mut last_cloud_heartbeat = Instant::now();
        let status_debounce = Duration::from_millis(100);

        // Listen for termination signals so we can run the normal cleanup path
        // (reset scroll region, disable raw mode, etc.) instead of letting the
        // OS terminate the process with the terminal still in raw mode — which
        // leaves the user's shell unable to render newlines correctly.
        let mut term_signals = TermSignals::new()?;

        // Event-driven timers using tokio intervals (no polling!)
        // These tick at the *active* rate; idle throttling is handled by
        // timestamp checks inside each branch to avoid unnecessary work.
        let mut git_interval = interval(GIT_INTERVAL_ACTIVE);
        let mut hook_interval = interval(HOOK_INTERVAL_ACTIVE);
        let mut throbber_interval_timer = interval(Duration::from_millis(100));
        let mut cloud_reconnect_interval = interval(Duration::from_secs(2));
        let mut status_draw_interval = interval(STATUS_DRAW_INTERVAL_ACTIVE);

        // Async terminal event stream (replaces polling)
        let mut event_stream = EventStream::new();

        // Set up scroll region to constrain the CLI to the top area
        // Pass true to scroll existing content up and make room for status bar
        self.setup_scroll_region(true)?;

        // Initial status bar draw (shows "loading" state for git widgets)
        self.draw_status_bar()?;
        crate::cli::profile_mark("run: scroll region + first status bar drawn");

        // Background startup work (cloud registration, pairing, update check)
        // is collected on this tick, which stays quiet once everything landed.
        let mut startup_poll = interval(Duration::from_millis(50));

        // Channel for receiving background git refresh results
        let (git_tx, mut git_rx) = mpsc::channel::<GitRefreshResult>(1);
        let mut git_refresh_pending = true; // Start with refresh pending
        let mut git_refresh_generation = 1u64;

        // Spawn initial git refresh in background (non-blocking)
        // This allows the PTY to be visible immediately while git loads
        spawn_git_refresh(
            git_tx.clone(),
            self.cwd.clone(),
            git_refresh_generation,
            true,
        );

        // Surface the current worktree/branch's existing PR immediately on
        // startup (like Claude Code's "PR #123" status line), rather than
        // waiting for a `gh pr create` this session.
        self.pr_tracker.resolve_current_branch(&self.cwd);

        // Track whether we've sent an initial screen capture (after PTY has rendered)
        let mut sent_initial_screen = false;
        let session_start = std::time::Instant::now();

        // Initial screen send interval
        let mut initial_screen_interval = interval(Duration::from_millis(500));

        // One-shot timer that fires the startup resize nudge (see
        // `resize_nudge`). Enough delay that Claude has completed its
        // initial render; the SIGWINCH we trigger then forces a clean repaint.
        let startup_nudge = tokio::time::sleep(Duration::from_millis(600));
        tokio::pin!(startup_nudge);
        let mut startup_nudged = false;
        let mut focus_repaint_pending = false;
        // Startup-trace markers; pre-set when profiling is off so the
        // per-chunk prompt scan never runs.
        let mut profiled_first_pty_write = !crate::cli::profiling_enabled();
        let mut profiled_prompt_visible = profiled_first_pty_write;
        crate::cli::profile_mark("run: main loop started");

        // Local attach socket. Held until run() returns so the file is removed
        // even when the capture directory cleanup does not run.
        let attach_serve = self
            .capture_manager
            .mirror_dir()
            .and_then(crate::attach::serve);
        let (mut attach_rx, _attach_socket) = match attach_serve {
            Some((rx, guard)) => (Some(rx), Some(guard)),
            None => (None, None),
        };
        let mut attach_live = attach_rx.is_some();

        // The flow column's frames, at the scene's own pace: when the next is
        // due, and a frame still waiting for the PTY to allow a paint.
        let flow_sleep = tokio::time::sleep(Duration::from_millis(70));
        tokio::pin!(flow_sleep);
        let mut flow_next = tokio::time::Instant::now();
        let mut flow_unpainted: Option<crate::flow::FlowChange> = None;

        let mut question_alert = QuestionAlert::default();

        // Event-driven main loop using tokio::select!
        // This replaces the polling loop - we only wake up when something actually happens
        loop {
            // Check if throbber animation is needed (for conditional timer)
            let effective_state = self.session_stats.effective_state();
            if self.question_sound
                && question_alert.update(
                    effective_state,
                    self.session_stats.platform_stats.active_prompt.as_ref(),
                )
            {
                crate::terminal::ring_question_alert();
            }
            let needs_throbber = matches!(
                effective_state,
                SessionState::Thinking | SessionState::Permission
            );
            // Idle = session not actively working (no files changing, no animation needed)
            let is_idle = matches!(
                effective_state,
                SessionState::Complete | SessionState::Ready
            );

            tokio::select! {
                // Adopt background startup results as soon as they land.
                _ = startup_poll.tick(), if self.has_pending_startup_tasks() => {
                    if self.poll_startup_tasks() && self.can_draw_status(last_pty_output) {
                        self.draw_status_bar()?;
                        last_status_draw = Instant::now();
                    }
                }

                // One-shot startup resize nudge (works around Claude Code
                // rendering regression; see resize_nudge).
                () = &mut startup_nudge, if !startup_nudged => {
                    self.resize_nudge()?;
                    startup_nudged = true;
                    crate::cli::profile_mark("run: startup resize nudge sent");
                }

                // PTY output - highest priority, handle immediately
                Some(data) = self.pty_rx.recv() => {
                    self.write_pty_output(&data)?;
                    last_pty_output = Instant::now();
                    if !profiled_first_pty_write {
                        profiled_first_pty_write = true;
                        crate::cli::profile_mark("run: first PTY output written to terminal");
                    }
                    if !profiled_prompt_visible && data.windows(3).any(|w| w == "\u{276F}".as_bytes()) {
                        profiled_prompt_visible = true;
                        crate::cli::profile_mark("run: assistant prompt (\u{276F}) reached terminal");
                    }

                    // Don't draw status bar here - let status_draw_interval handle it
                    // after PTY output settles. This prevents drawing mid-burst.

                    // Update captures and send to cloud
                    let cwd_changed =
                        self.handle_pty_output_capture(&mut sent_initial_screen, false)?;
                    if cwd_changed {
                        git_refresh_generation = git_refresh_generation.saturating_add(1);
                        git_refresh_pending = true;
                        spawn_git_refresh(
                            git_tx.clone(),
                            self.cwd.clone(),
                            git_refresh_generation,
                            false,
                        );
                    }
                }

                // Terminal events (keyboard, resize, paste, mouse) - async stream, no polling!
                Some(event_result) = event_stream.next() => {
                    match event_result {
                        Ok(Event::Key(key)) => {
                            self.handle_key_event(key).await?;
                        }
                        Ok(Event::Resize(width, height)) => {
                            self.handle_resize(width, height)?;
                        }
                        Ok(Event::Paste(text)) => {
                            // crossterm strips the paste markers when parsing Event::Paste,
                            // so re-emit them before forwarding — Claude Code's image-drop
                            // detection only fires on bracketed paste content.
                            self.inject_bracketed_paste(&text)?;
                        }
                        Ok(Event::FocusGained) => {
                            self.platform_pty.write(escape::FOCUS_GAINED)?;
                            focus_repaint_pending = true;
                        }
                        Ok(Event::FocusLost) => {
                            self.platform_pty.write(escape::FOCUS_LOST)?;
                        }
                        Ok(Event::Mouse(mouse)) => {
                            self.last_mouse_event = Some(mouse);
                            // Full-screen TUIs enable mouse tracking; without
                            // this write, wheel-scroll never reaches the child.
                            if self.platform.uses_alt_screen() {
                                forward_mouse_to_pty(mouse, &mut self.platform_pty, self.pty_rows)?;
                            }
                        }
                        Err(e) => {
                            // Log error but continue - terminal events shouldn't crash the app
                            eprintln!("Terminal event error: {}", e);
                        }
                    }
                }

                // Git refresh results
                Some(result) = git_rx.recv() => {
                    if result.generation != git_refresh_generation || result.cwd != self.cwd {
                        continue;
                    }
                    self.git_state = result.git_state;
                    self.diff_summary = result.diff_summary;
                    let git_hash = self.compute_git_hash();
                    if self.last_git_content_hash != Some(git_hash) {
                        self.last_git_content_hash = Some(git_hash);
                        self.git_version = self.git_version.wrapping_add(1);
                    }
                    let diff_hash = self.compute_changes_hash();
                    if self.last_diff_content_hash != Some(diff_hash) {
                        self.last_diff_content_hash = Some(diff_hash);
                        self.diff_version = self.diff_version.wrapping_add(1);
                    }
                    git_refresh_pending = false;
                    if self.initial_git_time_ms.is_none() {
                        crate::cli::profile_mark("run: first git refresh result applied");
                    }

                    // Stream git + changes snapshot to cloud
                    if self.cloud_viewers_active {
                        self.send_cloud_git_changes_events();
                    } else {
                        // Reset hashes so next viewer-active flush triggers a send
                        self.last_cloud_git_hash = None;
                        self.last_cloud_changes_hash = None;
                    }

                    // Capture initial timing (only set once, on first load)
                    if self.initial_git_time_ms.is_none() {
                        self.initial_git_time_ms = Some(result.git_time_ms);
                        self.initial_diff_time_ms = Some(result.diff_time_ms);
                    }

                    // Redraw with new data (if the PTY allows, otherwise status_draw_interval will handle)
                    if self.can_draw_status(last_pty_output) {
                        self.draw_status_bar()?;
                        last_status_draw = Instant::now();
                    }
                }

                // Git refresh timer - only fires when not already pending
                // When idle, throttle from 1s to 10s to avoid spawning git processes needlessly
                _ = git_interval.tick(), if !git_refresh_pending => {
                    let git_throttle = if is_idle { GIT_INTERVAL_IDLE } else { GIT_INTERVAL_ACTIVE };
                    if last_git_refresh.elapsed() < git_throttle {
                        continue; // Skip this tick, check again on next interval
                    }
                    last_git_refresh = Instant::now();
                    git_refresh_pending = true;
                    git_refresh_generation = git_refresh_generation.saturating_add(1);
                    spawn_git_refresh(
                        git_tx.clone(),
                        self.cwd.clone(),
                        git_refresh_generation,
                        false,
                    );
                }

                // Hook/stats refresh timer
                // When idle, throttle from 500ms to 2s
                _ = hook_interval.tick() => {
                    let hook_throttle = if is_idle { HOOK_INTERVAL_IDLE } else { HOOK_INTERVAL_ACTIVE };
                    if last_hook_refresh.elapsed() < hook_throttle {
                        continue;
                    }
                    last_hook_refresh = Instant::now();
                    let previous_cwd = self.cwd.clone();
                    self.handle_hook_refresh(&mut last_status_draw, last_pty_output)?;
                    if previous_cwd != self.cwd {
                        git_refresh_generation = git_refresh_generation.saturating_add(1);
                        git_refresh_pending = true;
                        spawn_git_refresh(git_tx.clone(), self.cwd.clone(), git_refresh_generation, false);
                    }
                }

                // Throbber animation timer - only active when in Thinking/Permission state
                _ = throbber_interval_timer.tick(), if needs_throbber => {
                    // Animate between the assistant's writes, never mid-sequence.
                    // (The timer ticks every 100ms; allow for it firing a little
                    // early, or every other frame would be skipped.)
                    if self.can_draw_status(last_pty_output)
                        && last_throbber_draw.elapsed() >= Duration::from_millis(90)
                    {
                        self.draw_status_bar()?;
                        last_throbber_draw = Instant::now();
                    }
                }

                // Status bar draw timer - draws when PTY output has settled
                // When idle, skip most ticks (1s vs 50ms) since nothing is animating
                _ = status_draw_interval.tick() => {
                    let can_draw = self.can_draw_status(last_pty_output);
                    // Claude's agent panel grew (subagents started): Ghostty
                    // can keep stale rows until a resize, so send one. It
                    // redraws the status bar too, so this tick draws no more.
                    let repainted = can_draw && self.agent_panel.grew(Instant::now());
                    if repainted {
                        crate::cli::profile_mark("agent panel grew: repaint");
                        self.resize_nudge()?;
                        last_status_draw = Instant::now();
                    }
                    let quiet_for = last_pty_output.elapsed();
                    let since_draw = last_status_draw.elapsed();
                    let draw_throttle = if is_idle && !self.status_bar_renderer.needs_full_clear() {
                        STATUS_DRAW_INTERVAL_IDLE
                    } else {
                        status_debounce
                    };

                    // Draw if the PTY allows AND debounce passed
                    if can_draw && !repainted && since_draw >= draw_throttle {
                        // The last PTY chunk can land inside the 100ms capture
                        // throttle. Force one final screen scan after the burst
                        // settles so terminal-only prompts are not missed.
                        if quiet_for >= Duration::from_millis(100)
                            && last_settled_screen_output < last_pty_output
                        {
                            let cwd_changed =
                                self.handle_pty_output_capture(&mut sent_initial_screen, true)?;
                            last_settled_screen_output = last_pty_output;
                            if cwd_changed {
                                git_refresh_generation = git_refresh_generation.saturating_add(1);
                                git_refresh_pending = true;
                                spawn_git_refresh(
                                    git_tx.clone(),
                                    self.cwd.clone(),
                                    git_refresh_generation,
                                    false,
                                );
                            }
                        }
                        let cwd_changed = self.maybe_update_cwd(true);
                        if cwd_changed {
                            git_refresh_generation = git_refresh_generation.saturating_add(1);
                            git_refresh_pending = true;
                            spawn_git_refresh(
                                git_tx.clone(),
                                self.cwd.clone(),
                                git_refresh_generation,
                                false,
                            );
                        }
                        self.draw_status_bar()?;
                        last_status_draw = Instant::now();
                        last_throbber_draw = Instant::now();
                    }
                }

                // Cloud reconnect timer
                _ = cloud_reconnect_interval.tick() => {
                    // Check for commands from cloud
                    self.check_cloud_commands()?;

                    // Retry cloud registration while no attempt is in flight:
                    // every 30s, up to 10 times (5 minutes total). Results are
                    // adopted by poll_startup_tasks.
                    if self.cloud_client.is_none()
                        && self.pending_cloud_init.is_none()
                        && self.cloud_init_retry_count < 10
                    {
                        let should_retry = match self.last_cloud_init_attempt {
                            None => true,
                            Some(last) => last.elapsed() > Duration::from_secs(30),
                        };
                        if should_retry {
                            self.last_cloud_init_attempt = Some(Instant::now());
                            self.cloud_init_retry_count += 1;
                            self.spawn_cloud_init();
                        }
                    }

                    // Keep cloud WebSocket connected
                    if let Some(ref mut client) = self.cloud_client {
                        if !client.is_connected() {
                            client.try_reconnect();
                        }
                    }

                    // Poll viewer status
                    if let Some(ref mut client) = self.cloud_client {
                        let was_active = self.cloud_viewers_active;
                        let viewer_status = client.poll_viewer_status();
                        self.cloud_viewers_active = viewer_status.active;

                        if self.cloud_viewers_active && (!was_active || viewer_status.refresh_screen) {
                            // A viewer arrived, or the cloud lost its screen while
                            // hibernating. Resend even when the terminal is idle.
                            if let Ok(contents) = self.capture_manager.update_screen(self.platform_pty.screen()) {
                                if self.platform.kind() == PlatformKind::Claude {
                                    self.suggestion_tracker.parse_screen(&contents);
                                }
                                self.send_cloud_screen_event(contents);
                            }
                            self.send_cloud_stats_event();
                            self.send_cloud_git_changes_events();
                            // Scrollback history for late joiners
                            if let Some(content) = self.capture_manager.get_full_scrollback() {
                                if let Some(ref mut client) = self.cloud_client {
                                    let event = SessionEventBuilder::scrollback_history(content);
                                    client.send_event(event);
                                }
                            }
                        }
                    }

                    // Periodic no-viewer flush: send latest state every 15s even without viewers
                    // This ensures viewers connecting get at most 15s stale data
                    if !self.cloud_viewers_active && self.last_no_viewer_flush.elapsed() >= Duration::from_secs(15) {
                        self.last_no_viewer_flush = Instant::now();
                        self.send_cloud_stats_event();
                        self.send_cloud_git_changes_events();
                        // Screen is already handled by the 15s throttle in handle_pty_output_capture
                    }

                    if last_cloud_heartbeat.elapsed() >= CLOUD_HEARTBEAT_INTERVAL {
                        self.send_cloud_heartbeat_event();
                        last_cloud_heartbeat = Instant::now();
                    }

                    // Keep the group's PR dispositions fresh (60s cadence) and
                    // apply any that landed since the last tick.
                    if let Some(ref mut client) = self.cloud_client {
                        // Post any "track PR <url>" watch requests the user typed.
                        for add in self.pr_tracker.take_watch_adds() {
                            client.spawn_add_watched_pr(add);
                        }
                        client.maybe_fetch_pr_overrides();
                        if let Some(overrides) = client.try_recv_pr_overrides() {
                            // Keep only what applies to this session: its own
                            // session scope, its worktree path, and the
                            // group-wide rows.
                            let session_scope_id = client.session_id().unwrap_or_default();
                            let cwd_str = self.cwd.to_string_lossy();
                            self.pr_tracker
                                .set_overrides(overrides.session_map(session_scope_id, &cwd_str));
                            if self
                                .pr_tracker
                                .reclassify(&self.git_state.branch, &self.cwd)
                            {
                                // The status-bar hash covers primary/dismissed,
                                // so the next draw repaints on its own.
                                self.send_cloud_prs_event();
                            }
                        }
                    }

                    // Poll pairing status
                    self.maybe_poll_pairing();

                    // Send initial scrollback if needed
                    self.maybe_send_initial_scrollback();
                }

                // Initial screen send timer - only until first screen is sent
                _ = initial_screen_interval.tick(), if !sent_initial_screen => {
                    let elapsed = session_start.elapsed();
                    if let Ok(contents) = self.capture_manager.update_screen(self.platform_pty.screen()) {
                        if contents.len() > 50 || elapsed > Duration::from_secs(5) {
                            self.send_cloud_screen_event(contents);
                            sent_initial_screen = true;
                        }
                    }
                }

                // Keystrokes from a PR-board attach view. One wake can carry
                // a short burst; drain it so a paste is not stuck behind the
                // next timer.
                event = async {
                    match attach_rx.as_mut() {
                        Some(rx) => rx.recv().await,
                        None => std::future::pending().await,
                    }
                }, if attach_live => {
                    if let Some(first) = event {
                        self.apply_attach_event(first).await?;
                        if let Some(rx) = attach_rx.as_mut() {
                            loop {
                                match rx.try_recv() {
                                    Ok(more) => self.apply_attach_event(more).await?,
                                    Err(tokio::sync::mpsc::error::TryRecvError::Empty) => break,
                                    Err(
                                        tokio::sync::mpsc::error::TryRecvError::Disconnected,
                                    ) => {
                                        attach_live = false;
                                        break;
                                    }
                                }
                            }
                        }
                    } else {
                        attach_live = false;
                    }
                }

                // The flow column: step the scene at its pace and paint just
                // the column (the whole bar when the column first appears). A
                // frame that can't paint yet, mid-write, is retried shortly
                // rather than dropped, so the scene moves evenly.
                () = &mut flow_sleep, if self.flow.should_tick() => {
                    let now = tokio::time::Instant::now();
                    if flow_unpainted.is_none() {
                        let change = self.flow.tick();
                        flow_next = now + self.flow.pace();
                        self.send_cloud_flow();
                        if change.column_toggled {
                            self.last_status_bar_hash = None;
                        }
                        if change.new_frame || change.column_toggled {
                            flow_unpainted = Some(change);
                        }
                    }
                    if flow_unpainted.is_some() && self.can_draw_status(last_pty_output) {
                        flow_unpainted = None;
                        if self.last_status_bar_hash.is_none()
                            || self.status_bar_renderer.needs_full_clear()
                        {
                            self.draw_status_bar()?;
                            last_status_draw = Instant::now();
                        } else {
                            self.draw_flow_column();
                        }
                    }
                    // Waiting to paint: try again shortly (the scene holds still
                    // meanwhile); otherwise step again when the next frame is due.
                    flow_sleep.as_mut().reset(if flow_unpainted.is_some() {
                        now + FLOW_RETRY
                    } else {
                        flow_next.max(now)
                    });
                }

                // Termination signals — break out of the loop so the cleanup
                // path below (and main.rs::restore_terminal) restores the
                // terminal before the process exits.
                _ = term_signals.recv() => {
                    self.running = false;
                }
            }

            // Focus can arrive between chunks of a Codex frame. Wait for a
            // complete update before repairing the host from our screen copy.
            if focus_repaint_pending && self.output_boundary.at_rest() && self.pty_rx.is_empty() {
                self.repaint_terminal()?;
                focus_repaint_pending = false;
                last_status_draw = Instant::now();
            }

            // Each change of the session's state relights the flow scene,
            // whichever path noticed it (hooks, the screen, a key).
            self.flow.sync_state(self.session_stats.effective_state());

            // Check if the platform CLI has exited
            if !self.running {
                break;
            }
            if !self.platform_pty.is_running() {
                self.drain_exited_pty_output().await?;
                if self.platform.kind() == PlatformKind::Codex && self.codex_update.is_updating() {
                    self.respawn_after_codex_update().await?;
                    last_pty_output = Instant::now();
                    last_settled_screen_output = last_pty_output;
                    sent_initial_screen = false;
                    continue;
                }
                break;
            }
        }

        // Publish the final frame, pending rows and modules before marking the session ended.
        if self.cloud_client.is_some() {
            self.session_stats.tick();
            if let Ok(Some(update)) = self.capture_manager.update_scrollback() {
                self.send_cloud_scrollback_event(update);
            }
            if let Ok(screen) = self.capture_manager.update_screen(self.platform_pty.screen()) {
                self.send_cloud_screen_event(screen);
            }
            self.send_cloud_git_changes_events();
            self.send_cloud_stats_event();
            if let Some(ref client) = self.cloud_client {
                let _ = client
                    .end_session(&self.session_stats, &self.title_history)
                    .await;
            }
        }

        // Clean up capture directory before exit
        self.capture_manager.cleanup();

        // Clean up mirror file before exit
        self.mirror_publisher.cleanup();

        // Clean up stats file before exit
        self.platform
            .cleanup_stats(&self.stats_cwd.to_string_lossy());

        // Reset scroll region before exit (don't clear status area - it will
        // naturally scroll away, and clearing leaves ugly blank space)
        self.reset_scroll_region()?;

        // Move cursor below the status bar so the next shell prompt
        // appears after our content (pty_rows + handoff rows + status_rows + 1)
        let mut stdout = stdout();
        let reserved_handoff_rows = self
            .total_rows
            .saturating_sub(self.pty_rows + self.status_rows);
        let final_row = self.pty_rows + reserved_handoff_rows + self.status_rows + 1;
        write!(stdout, "{}", escape::cursor_to(final_row, 1))?;
        stdout.flush()?;

        Ok(())
    }

    /// Drain any final PTY chunks already buffered after the child exits so
    /// completion messages (like Codex's self-update result) reach the screen,
    /// scrollback, and update detector before deciding whether to respawn.
    async fn drain_exited_pty_output(&mut self) -> Result<()> {
        let deadline = tokio::time::Instant::now() + Duration::from_millis(300);
        loop {
            match tokio::time::timeout_at(deadline, self.pty_rx.recv()).await {
                Ok(Some(data)) => {
                    self.write_pty_output(&data)?;
                    if self.platform.kind() == PlatformKind::Codex {
                        let screen = screen_to_string(self.platform_pty.screen());
                        self.codex_update.see_drained_output(&screen, &data);
                    }
                }
                Ok(None) | Err(_) => break,
            }
        }
        Ok(())
    }

    /// Respawn Codex inside the same Crabigator session after its self-update
    /// command exits (whether it succeeded or failed).
    async fn respawn_after_codex_update(&mut self) -> Result<()> {
        let notice = match self.platform_pty.exit_status() {
            Some(status) if !status.success() => format!(
                "\r\n{}↻ Codex update failed (status {}). Restarting Codex...{}\r\n",
                escape::fg(escape::color::YELLOW),
                status.exit_code(),
                escape::RESET
            ),
            _ => format!("\r\n{}↻ Restarting Codex...{}\r\n", escape::DIM, escape::RESET),
        };
        self.write_pty_output(notice.as_bytes())?;

        // Push the update output up into scrollback so the restarted Codex
        // starts at (1, 1) without overwriting the update log in place.
        let lines_to_scroll =
            last_nonempty_row_count(self.platform_pty.screen()).min(self.pty_rows);
        if lines_to_scroll > 0 {
            let mut scroll_seq = escape::scroll_region(1, self.pty_rows);
            scroll_seq.push_str(&escape::cursor_to(self.pty_rows, 1));
            for _ in 0..lines_to_scroll {
                scroll_seq.push_str("\r\n");
            }
            scroll_seq.push_str(escape::CURSOR_HOME);
            self.write_pty_output(scroll_seq.as_bytes())?;
        }
        if let Ok(Some(update)) = self.capture_manager.update_scrollback() {
            self.send_cloud_scrollback_event(update);
        }

        let (pty_tx, pty_rx) = mpsc::channel(256);
        let new_pty = PlatformPty::new(
            pty_tx,
            self.total_cols,
            self.pty_rows,
            self.platform.command(),
            self.platform_spawn_args.clone(),
            &[("CRABIGATOR_FLOW", Some("1"))],
        )
        .await?;
        self.platform_pty = new_pty;
        self.pty_rx = pty_rx;

        let platform_strips_alt_screen = self.platform.uses_alt_screen();
        self.platform.note_child_restarted();
        self.codex_update.reset();
        self.session_stats.set_screen_updating(false);
        self.session_stats.clear_interrupted();
        self.session_stats.set_screen_question(false, None);
        self.codex_question_prompt = None;
        self.last_question_screen = None;
        self.last_question_ui = None;
        self.last_codex_unanswered = None;
        self.codex_sync_answers = Default::default();
        self.dsr_handler = DsrHandler::new();
        self.query_responder = QueryResponder::new(platform_strips_alt_screen);
        self.kitty_keyboard = KittyKeyboardTracker::new();
        self.osc_scanner = OscScanner::new();
        self.scroll_region_filter = ScrollRegionFilter::new(self.pty_rows)
            .with_alt_screen_strip(platform_strips_alt_screen);
        self.output_boundary = OutputBoundary::default();
        self.last_cloud_screen_hash = None;

        self.setup_scroll_region(false)?;
        self.last_status_bar_hash = None;
        self.status_bar_renderer.invalidate();
        let new_state = self.session_stats.effective_state();
        self.send_cloud_state_event(new_state);
        if self.last_cloud_prompt_sent {
            self.send_cloud_prompt_event();
        }
        self.draw_status_bar()?;
        Ok(())
    }

    fn sync_codex_update_state(&mut self) {
        let updating = self.codex_update.is_updating();
        let old_state = self.session_stats.effective_state();
        let changed = self.session_stats.set_screen_updating(updating);
        if updating {
            self.codex_question_prompt = None;
            self.session_stats.set_screen_question(false, None);
        }
        let new_state = self.session_stats.effective_state();
        if old_state != new_state || changed {
            self.send_cloud_state_event(new_state);
            if old_state == SessionState::Question && self.last_cloud_prompt_sent {
                self.send_cloud_prompt_event();
            }
            let _ = self.draw_status_bar();
        }
    }

    fn note_codex_update_key(&mut self, key: crossterm::event::KeyEvent) {
        if self.platform.kind() != PlatformKind::Codex {
            return;
        }
        if self.codex_update.phase == CodexUpdatePhase::Idle {
            let screen = screen_to_string(self.platform_pty.screen());
            self.codex_update
                .see_screen(&screen, codex_update_cursor_row(&screen));
        }
        if self.codex_update.note_key_event(key) {
            self.sync_codex_update_state();
        }
    }

    /// Write PTY output directly to stdout - transparent passthrough
    /// V2: DSR handling kept (Claude needs accurate cursor positions in PTY space)
    ///     Scroll region injection removed (was causing visual glitches)
    fn write_pty_output(&mut self, data: &[u8]) -> Result<()> {
        let mut stdout = stdout();
        let mut wrote_output = false;

        // Scan for DSR (cursor position) requests - Claude needs responses in PTY coordinates
        let chunks = self.dsr_handler.scan(data);
        for chunk in chunks {
            match chunk {
                DsrChunk::Output(bytes) => {
                    if bytes.is_empty() {
                        continue;
                    }

                    // Scan for OSC title sequences
                    let (passthrough, title) = self.osc_scanner.scan(&bytes);
                    if let Some(t) = title {
                        // Check for Braille spinner prefix before stripping —
                        // active spinner means Claude is thinking (secondary signal)
                        let has_braille_spinner = t
                            .chars()
                            .next()
                            .is_some_and(|c| ('\u{2800}'..='\u{28FF}').contains(&c));
                        self.session_stats
                            .set_title_spinner(has_braille_spinner, self.platform.kind());

                        // Strip leading progress spinner characters for history
                        let clean_title = t
                            .trim_start_matches(|c: char| {
                                matches!(
                                    c,
                                    '*' | '✱'
                                        | '✲'
                                        | '✳'
                                        | '✴'
                                        | '✵'
                                        | '✶'
                                        | '✷'
                                        | '✸'
                                        | '✹'
                                        | '✺'
                                        | '✻'
                                        | '✼'
                                        | '✽'
                                        | '❇'
                                        | '❈'
                                        | '⟳'
                                        | '◐'
                                        | '◑'
                                        | '◒'
                                        | '◓'
                                        | ' '
                                ) || ('\u{2800}'..='\u{28FF}').contains(&c)
                            })
                            .to_string();

                        self.platform.note_terminal_title(&clean_title);
                        self.terminal_title = Some(clean_title.clone());
                        self.refresh_display_title();
                    }

                    if passthrough.is_empty() {
                        continue;
                    }

                    // Answer terminal capability queries for full-screen TUI
                    // platforms; the host's own answers arrive through
                    // crossterm's event stream and would never reach the PTY.
                    let query_result = self.query_responder.scan(&passthrough);
                    if !query_result.responses.is_empty() {
                        self.platform_pty.write(&query_result.responses)?;
                    }
                    let passthrough = query_result.output;
                    if passthrough.is_empty() {
                        continue;
                    }
                    // The host terminal sees these push/pop sequences too, so
                    // its key reports change mode along with the child.
                    self.kitty_keyboard.scan(&passthrough);

                    let scroll_region_result = self.scroll_region_filter.scan_actions(&passthrough);
                    if scroll_region_result.needs_redraw {
                        self.last_status_bar_hash = None;
                        self.status_bar_renderer.invalidate();
                    }
                    if scroll_region_result.actions.is_empty() {
                        continue;
                    }

                    // History and the live screen stay in lockstep with the child
                    // viewport, while display erases and resets are rewritten for
                    // the host terminal so Crabigator's widgets below `pty_rows`
                    // are never wiped.
                    for action in scroll_region_result.actions {
                        match action {
                            FilterAction::Output(terminal_output) => {
                                if terminal_output.is_empty() {
                                    continue;
                                }
                                wrote_output = true;
                                self.pty_output_seq = self.pty_output_seq.wrapping_add(1);
                                if let Err(e) =
                                    self.capture_manager.capture_output(&terminal_output)
                                {
                                    eprintln!("Capture error: {}", e);
                                }
                                self.platform_pty.process_output(&terminal_output);
                                self.output_boundary.scan(&terminal_output);
                                self.flow.hear_output(terminal_output.len());
                                stdout.write_all(&terminal_output)?;
                            }
                            FilterAction::EraseDisplay {
                                kind,
                                raw,
                                origin_mode,
                                region,
                            } => {
                                wrote_output = true;
                                self.pty_output_seq = self.pty_output_seq.wrapping_add(1);
                                if let Err(e) = self.capture_manager.capture_output(&raw) {
                                    eprintln!("Capture error: {}", e);
                                }
                                self.platform_pty.process_output(&raw);
                                let host_bytes = self.scroll_region_filter.erase_display_for_host(
                                    kind,
                                    origin_mode,
                                    region,
                                    self.platform_pty.screen(),
                                );
                                self.output_boundary.scan(&host_bytes);
                                self.flow.hear_output(raw.len());
                                stdout.write_all(&host_bytes)?;
                            }
                            FilterAction::TerminalReset { kind, raw } => {
                                wrote_output = true;
                                self.pty_output_seq = self.pty_output_seq.wrapping_add(1);
                                if let Err(e) = self.capture_manager.capture_output(&raw) {
                                    eprintln!("Capture error: {}", e);
                                }
                                self.platform_pty.process_output(&raw);
                                let host_bytes = self
                                    .scroll_region_filter
                                    .terminal_reset_for_host(
                                        kind,
                                        &raw,
                                        self.platform_pty.screen(),
                                    );
                                self.output_boundary.scan(&host_bytes);
                                self.flow.hear_output(raw.len());
                                stdout.write_all(&host_bytes)?;
                            }
                        }
                    }
                }
                DsrChunk::Request => {
                    // Respond with cursor position from our vt100 parser
                    // This gives Claude accurate coordinates in PTY space
                    let (row, col) = self.platform_pty.screen().cursor_position();
                    let response = escape::cursor_position_report(
                        row.saturating_add(1),
                        col.saturating_add(1),
                    );
                    self.platform_pty.write(response.as_bytes())?;
                }
            }
        }

        if wrote_output {
            stdout.flush()?;
        }

        Ok(())
    }

    fn status_bar_title(&self) -> &str {
        self.display_title
            .as_deref()
            .unwrap_or_else(|| crate::title::default_platform_title(self.platform.kind()))
    }

    fn module_data(&self, now_ms: u64) -> ModuleData<'_> {
        ModuleData {
            session_stats: &self.session_stats,
            git_state: &self.git_state,
            diff_summary: &self.diff_summary,
            recap_state: self.recap_manager.state(),
            recap_history: self.recap_manager.history(),
            terminal_title: Some(self.status_bar_title()),
            title_history: &self.title_history,
            title_timestamps: &self.title_timestamps,
            topline_history: &self.topline_history,
            prs: self.pr_tracker.prs(),
            slack_threads: self.pr_tracker.slack_threads(),
            ports: self.port_monitor.ports(),
            ports_loading: self.port_monitor.loading(),
            issues: self.issue_tracker.issues(),
            ide: self.ide,
            cwd: &self.cwd,
            session_mark: self.session_mark,
            now_ms,
        }
    }

    /// Lightweight hash of every input that can change `handoff_rows` or
    /// `compute_dynamic_status_rows`. Skipping layout recomputation when this
    /// matches avoids recap word-wrapping and natural-row scans on 50ms ticks.
    fn compute_layout_input_hash(&self, recap_toast_visible: bool) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.total_rows.hash(&mut hasher);
        self.total_cols.hash(&mut hasher);
        self.status_modules.view_hash().hash(&mut hasher);
        self.git_version.hash(&mut hasher);
        self.diff_version.hash(&mut hasher);
        self.display_title.hash(&mut hasher);
        self.title_history.len().hash(&mut hasher);
        self.topline_history.len().hash(&mut hasher);
        self.recap_manager.history().len().hash(&mut hasher);
        self.port_monitor.ports().len().hash(&mut hasher);
        self.issue_tracker.issues().len().hash(&mut hasher);
        self.session_stats
            .platform_stats
            .usage
            .as_ref()
            .map(|u| u.content_hash())
            .hash(&mut hasher);
        self.pr_tracker.slack_threads().len().hash(&mut hasher);
        for t in self.pr_tracker.slack_threads() {
            t.text.is_some().hash(&mut hasher);
        }
        self.pairing_state.banner_rows().hash(&mut hasher);
        self.pairing_state.banner_rows_compact().hash(&mut hasher);
        self.update_state.banner_rows().hash(&mut hasher);
        self.recap_manager.state_hash().hash(&mut hasher);
        recap_toast_visible.hash(&mut hasher);
        self.flow.has_frame().hash(&mut hasher);
        self.flow.should_tick().hash(&mut hasher);
        // Only the idle > 60s threshold can add an 8th stats row.
        let effective = self.session_stats.effective_state();
        std::mem::discriminant(&effective).hash(&mut hasher);
        if matches!(
            effective,
            SessionState::Complete | SessionState::Question | SessionState::Interrupted
        ) {
            if let Some(since) = self.session_stats.platform_stats.idle_since {
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs_f64();
                ((now - since) >= 60.0).hash(&mut hasher);
            }
        }
        let prs = self.pr_tracker.prs();
        prs.len().hash(&mut hasher);
        for pr in prs {
            pr.dismissed.hash(&mut hasher);
            pr.primary.hash(&mut hasher);
            pr.number.hash(&mut hasher);
        }
        hasher.finish()
    }

    /// Resize the widget area to fit the tallest widget's natural content,
    /// capped at the historical 20% ceiling. Called before each status redraw
    /// so the assistant CLI reclaims space when widgets are short.
    fn maybe_apply_dynamic_layout(&mut self, recap_toast_visible: bool) -> Result<u16> {
        let layout_input_hash = self.compute_layout_input_hash(recap_toast_visible);
        if self.last_layout_input_hash == Some(layout_input_hash) {
            return Ok(self.last_handoff_rows);
        }

        let handoff = handoff_rows(
            self.total_cols,
            &self.pairing_state,
            &self.update_state,
            self.recap_manager.state(),
            recap_toast_visible,
            self.pr_tracker.prs(),
        );
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        let data = self.module_data(now_ms);
        let desired_status_rows = compute_dynamic_status_rows_with_modules(
            self.total_rows,
            self.total_cols,
            &self.status_modules,
            &data,
            handoff,
            self.flow.should_tick(),
        );

        // The handoff grows with the PR list, so pty_rows can change even when
        // status_rows is stable — recompute pty_rows and compare that too.
        let new_pty_rows = self
            .total_rows
            .saturating_sub(desired_status_rows + handoff)
            .max(1);

        self.last_layout_input_hash = Some(layout_input_hash);
        self.last_handoff_rows = handoff;

        if desired_status_rows == self.status_rows && new_pty_rows == self.pty_rows {
            return Ok(handoff);
        }

        // Clear the old widget area before the layout shifts so stale rows
        // don't linger in the PTY's newly-claimed space.
        self.clear_status_area()?;

        self.status_rows = desired_status_rows;
        self.pty_rows = new_pty_rows;
        self.scroll_region_filter.set_pty_rows(self.pty_rows);

        self.setup_scroll_region(false)?;
        self.platform_pty.resize(self.total_cols, self.pty_rows)?;
        self.capture_manager.resize(self.total_cols, self.pty_rows);
        self.last_status_bar_hash = None;
        self.status_bar_renderer.invalidate();

        Ok(handoff)
    }

    /// The scope this session's PR action links store dispositions under:
    /// the worktree path when there is one, else the cloud session id, else
    /// empty (group-wide) until cloud registration succeeds.
    fn pr_action_scope(&self) -> String {
        if let Some(scope) = &self.pr_path_scope {
            return scope.clone();
        }
        self.cloud_client
            .as_ref()
            .and_then(|client| client.session_id())
            .map(|id| format!("session:{id}"))
            .unwrap_or_default()
    }

    /// Draw status bar using the widget system
    /// Returns true if status bar was actually redrawn (content changed)
    fn draw_status_bar(&mut self) -> Result<()> {
        // Update stats each draw
        self.session_stats.tick();

        // Recompute the widget area height before drawing so it can shrink to
        // the tallest widget's natural content (capped at the 20% ceiling).
        let recap_toast_visible = self.recap_manager.enabled_toast_visible();
        let handoff_rows = self.maybe_apply_dynamic_layout(recap_toast_visible)?;

        // Record what the state indicator and each PR's status cells show now,
        // so anything that changed since the last frame starts its fading tint
        // — the same cooldown the PR board wears.
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        self.cooldowns.observe_session_state(
            cooldown::SESSION_STATE_KEY.to_string(),
            self.session_stats.effective_state(),
            now_ms,
        );
        for pr in self.pr_tracker.prs() {
            self.cooldowns.observe_pr(pr, now_ms);
        }

        // Where the flow column goes for this layout: its size for the next
        // frame, and where the screen shows it once it has one.
        let left_available_rows = self.status_rows.saturating_sub(2) as usize;
        let left_multi_column = self.status_modules.slot_content(MiddleSlot::Left)
            == SlotContent::Module(MiddleModule::Files)
            && self.git_state.files.len() > left_available_rows;
        let rect = flow_column_rect_with_modules(
            &Layout {
                pty_rows: self.pty_rows,
                total_cols: self.total_cols,
                status_rows: self.status_rows,
                handoff_rows,
            },
            &self.status_modules,
            true,
            left_multi_column,
        );
        self.flow.set_geometry(rect);
        self.flow.set_drawn(rect.filter(|_| self.flow.has_frame()));

        // Compute hash of status bar inputs to detect changes
        let current_hash = {
            use std::hash::{Hash, Hasher};
            let mut hasher = std::collections::hash_map::DefaultHasher::new();

            // Layout & module configuration
            self.pty_rows.hash(&mut hasher);
            self.total_cols.hash(&mut hasher);
            self.status_rows.hash(&mut hasher);
            self.attach_clients.hash(&mut hasher);
            self.status_modules.view_hash().hash(&mut hasher);
            // Whether the flow column shows, and its scene (named over it;
            // its frames paint on their own), or that it's off.
            self.flow.has_frame().hash(&mut hasher);
        self.flow.should_tick().hash(&mut hasher);
            self.flow.scene().hash(&mut hasher);

            // Session stats (key fields that affect display)
            // Use discriminant for enum since SessionState doesn't impl Hash
            std::mem::discriminant(&self.session_stats.effective_state()).hash(&mut hasher);
            self.session_stats.work_seconds.hash(&mut hasher);
            self.session_stats.thinking_seconds().hash(&mut hasher);
            self.session_stats.platform_stats.prompts.hash(&mut hasher);
            self.session_stats
                .prompts_changed_at
                .map(|t| t as u64)
                .hash(&mut hasher);
            self.session_stats
                .platform_stats
                .completions
                .hash(&mut hasher);
            self.session_stats
                .completions_changed_at
                .map(|t| t as u64)
                .hash(&mut hasher);
            self.session_stats
                .platform_stats
                .compressions
                .hash(&mut hasher);
            self.session_stats
                .platform_stats
                .tools
                .len()
                .hash(&mut hasher);
            self.session_stats.platform_stats.context.hash(&mut hasher);
            self.session_stats
                .platform_stats
                .usage
                .as_ref()
                .map(|u| u.content_hash())
                .hash(&mut hasher);

            // Rotatable middle module data (ports, issues, titles, recap history, live timers)
            self.port_monitor.loading().hash(&mut hasher);
            self.port_monitor.ports().hash(&mut hasher);
            self.issue_tracker.issues().hash(&mut hasher);
            self.title_history.hash(&mut hasher);
            self.title_timestamps.hash(&mut hasher);
            self.topline_history.hash(&mut hasher);
            self.recap_manager.history().len().hash(&mut hasher);
            if self.status_modules.shows_module(MiddleModule::Usage) {
                (now_ms / 1_000).hash(&mut hasher);
            } else if self.status_modules.shows_module(MiddleModule::Recaps)
                || self.status_modules.shows_module(MiddleModule::Commits)
            {
                (now_ms / 10_000).hash(&mut hasher);
            }

            // Git state & Diff summary (version covers content changes, not just file counts)
            self.git_version.hash(&mut hasher);
            self.git_state.loading.hash(&mut hasher);
            self.cwd.hash(&mut hasher);
            self.diff_version.hash(&mut hasher);
            self.diff_summary.loading.hash(&mut hasher);

            // Automatic title plus the PR fields that choose the official title.
            self.display_title.hash(&mut hasher);
            self.pr_tracker.slack_threads().hash(&mut hasher);

            // Cloud status
            if let Some(client) = &self.cloud_client {
                let status = client.status();
                status.connected.hash(&mut hasher);
            }

            // Pairing state
            self.pairing_state.has_linked_devices.hash(&mut hasher);
            self.pairing_state.pairing_token.hash(&mut hasher);

            // Update state
            self.update_state.banner_rows().hash(&mut hasher);

            // Recap handoff
            self.recap_manager.state_hash().hash(&mut hasher);

            // PR handoff — url + branch + diff + state + CI/merge so live
            // refreshes redraw.
            for pr in self.pr_tracker.prs() {
                pr.url.hash(&mut hasher);
                pr.title.hash(&mut hasher);
                pr.branch.hash(&mut hasher);
                pr.state.hash(&mut hasher);
                pr.is_draft.hash(&mut hasher);
                pr.additions.hash(&mut hasher);
                pr.deletions.hash(&mut hasher);
                pr.mergeable.hash(&mut hasher);
                pr.merge_state_status.hash(&mut hasher);
                pr.checks_passed.hash(&mut hasher);
                pr.checks_failed.hash(&mut hasher);
                pr.checks_pending.hash(&mut hasher);
                pr.primary.hash(&mut hasher);
                pr.dismissed.hash(&mut hasher);
                pr.last_mentioned_at.hash(&mut hasher);
                pr.refreshed_at.hash(&mut hasher);
                pr.fetch_limited.hash(&mut hasher);
                pr.fetch_error.hash(&mut hasher);
            }

            // Include throbber frame when animating to trigger redraws on frame change
            let needs_animation = matches!(
                self.session_stats.effective_state(),
                crate::platforms::SessionState::Thinking
                    | crate::platforms::SessionState::Permission
            );
            if needs_animation {
                throbber_frame_index().hash(&mut hasher);
            }

            // While a cooldown tint is fading, fold in the fade step so the
            // bar repaints once per shade — and once more when it expires.
            if self.cooldowns.active(now_ms) {
                cooldown::shade_step(now_ms).hash(&mut hasher);
            }

            hasher.finish()
        };

        // Skip redraw if nothing changed and no full repaint is pending
        if !self.status_bar_renderer.needs_full_clear()
            && self.last_status_bar_hash == Some(current_hash)
        {
            return Ok(());
        }
        self.last_status_bar_hash = Some(current_hash);

        // Banner space is reserved at startup (2 rows between PTY and status bar)
        // The layout uses the actual pty_rows which already accounts for this
        let layout = Layout {
            pty_rows: self.pty_rows,
            total_cols: self.total_cols,
            status_rows: self.status_rows,
            handoff_rows,
        };

        let mut stdout = stdout().lock();

        // Get cursor position and text attributes from vt100 parser to restore
        // atomically inside SYNC_BEGIN..SYNC_END.
        let screen = self.platform_pty.screen();
        let cursor_position = Some(screen.cursor_position());
        let child_attrs = screen.attributes_formatted();

        // Get cloud status if connected
        let cloud_status = self.cloud_client.as_ref().map(|c| c.status());
        let pr_scope = self.pr_action_scope();
        let flow_exact_width = self.flow.frame_exact_width() == rect.map(|r| r.width);
        let status_bar_title = self
            .display_title
            .as_deref()
            .unwrap_or_else(|| crate::title::default_platform_title(self.platform.kind()));
        let module_data = ModuleData {
            session_stats: &self.session_stats,
            git_state: &self.git_state,
            diff_summary: &self.diff_summary,
            recap_state: self.recap_manager.state(),
            recap_history: self.recap_manager.history(),
            terminal_title: Some(status_bar_title),
            title_history: &self.title_history,
            title_timestamps: &self.title_timestamps,
            topline_history: &self.topline_history,
            prs: self.pr_tracker.prs(),
            slack_threads: self.pr_tracker.slack_threads(),
            ports: self.port_monitor.ports(),
            ports_loading: self.port_monitor.loading(),
            issues: self.issue_tracker.issues(),
            ide: self.ide,
            cwd: &self.cwd,
            session_mark: self.session_mark,
            now_ms,
        };
        self.status_bar_renderer.draw_with_modules(
            &mut stdout,
            &layout,
            &self.status_modules,
            &module_data,
            self.git_version,
            self.diff_version,
            cloud_status.as_ref(),
            &self.pairing_state,
            &self.update_state,
            recap_toast_visible,
            &pr_scope,
            cursor_position,
            &child_attrs,
            &self.cooldowns,
            self.attach_clients > 0,
            self.flow.view(),
            self.flow.frame_cells(),
            flow_exact_width,
        )?;
        drop(stdout);

        // The transcript path arrives with the first hook/session event, so keep
        // the mirror's copy current for anyone tracing this session back to its log.
        if let Some(path) = self.session_stats.platform_stats.transcript_path.clone() {
            self.mirror_publisher.set_transcript_path(&path);
        }
        let slack_origin = self.pr_tracker.session_slack_origin().map(str::to_string);
        self.mirror_publisher
            .set_slack_origin(slack_origin.as_deref());
        self.mirror_publisher
            .set_slack_threads(self.pr_tracker.slack_threads());
        self.mirror_publisher
            .set_pr_slack_threads(self.pr_tracker.pr_slack_threads());

        // Publish mirror state (throttled, only when --profile)
        let _ = self.mirror_publisher.maybe_publish(
            &self.session_stats,
            &self.git_state,
            &self.diff_summary,
            self.display_title.as_deref(),
            &self.title_history,
            Some(self.recap_manager.state()),
            self.recap_manager.history(),
            self.pr_tracker.prs(),
            self.initial_git_time_ms,
            self.initial_diff_time_ms,
        );

        Ok(())
    }

    /// Whether the status bar may draw now without breaking the assistant's
    /// output: between its writes (no escape sequence or character half
    /// written, no synchronized update open, the cursor not waiting to wrap at
    /// the right edge), or once it has been quiet a moment.
    fn can_draw_status(&self, last_pty_output: Instant) -> bool {
        let quiet = last_pty_output.elapsed();
        if quiet >= PTY_STALE_TIME {
            return true;
        }
        if self.output_boundary.in_synchronized_update() {
            return false;
        }
        if quiet >= PTY_SETTLE_TIME {
            return true;
        }
        // Writing at the last column leaves a wrap pending that moving the
        // cursor back would cancel: wait for the next write instead.
        let (_, col) = self.platform_pty.screen().cursor_position();
        self.output_boundary.at_rest() && col + 1 < self.total_cols
    }

    /// Repair stale host rows when returning to a tab, without resizing the
    /// child or adding the widgets to terminal history.
    fn repaint_terminal(&mut self) -> Result<()> {
        let (cols, rows) = crossterm::terminal::size()?;
        if (cols, rows) != (self.total_cols, self.total_rows) {
            self.handle_resize(cols, rows)?;
        }
        self.maybe_apply_dynamic_layout(self.recap_manager.enabled_toast_visible())?;
        let mut stdout = stdout();
        write!(stdout, "{}", escape::SYNC_BEGIN)?;
        stdout.write_all(
            &self
                .scroll_region_filter
                .repaint(self.platform_pty.screen()),
        )?;
        self.last_status_bar_hash = None;
        self.status_bar_renderer.invalidate();
        self.draw_status_bar()?;
        // Widget drawing moves the cursor. Restore pending wrap as well as
        // position so the child's next character still lands in the right row.
        stdout.write_all(&self.platform_pty.screen().cursor_state_formatted())?;
        stdout.write_all(&self.platform_pty.screen().attributes_formatted())?;
        stdout.flush()?;
        Ok(())
    }

    /// Repaint just the flow column with its latest frame, between full
    /// status-bar draws. Errors are ignored: the scene is decoration.
    fn draw_flow_column(&mut self) {
        let Some(rect) = self.flow.drawn_rect() else {
            return;
        };
        let screen = self.platform_pty.screen();
        let cursor = Some(screen.cursor_position());
        let attrs = screen.attributes_formatted();
        let mut out = stdout().lock();
        if let Some(cells) = self.flow.frame_cells() {
            if cells.columns == rect.width as usize && cells.rows == rect.rows as usize {
                let _ = self
                    .status_bar_renderer
                    .draw_flow_cells_only(&mut out, rect, cells, cursor, &attrs);
                return;
            }
        }
        let Some(rows) = self.flow.frame_rows() else {
            return;
        };
        let exact_width = self.flow.frame_exact_width() == Some(rect.width);
        let _ = self
            .status_bar_renderer
            .draw_flow_only(&mut out, rect, rows, exact_width, cursor, &attrs);
    }

    /// Handle PTY output capture and cloud streaming
    fn handle_pty_output_capture(
        &mut self,
        sent_initial_screen: &mut bool,
        force_screen_update: bool,
    ) -> Result<bool> {
        let cwd_changed = self.maybe_update_cwd(false);

        // Capture at 100ms for local state detection even when nobody is
        // viewing the dashboard. Cloud screen events remain throttled below.
        let should_send_screen = self.cloud_viewers_active
            || self.last_reduced_screen_send.elapsed() >= Duration::from_secs(15);
        let screen_update = if force_screen_update {
            self.capture_manager
                .update_screen(self.platform_pty.screen())
                .ok()
        } else {
            self.capture_manager
                .maybe_update_screen(self.platform_pty.screen())
                .ok()
                .flatten()
        };

        if let Some(screen) = screen_update {
            let old_effective_state = self.session_stats.effective_state();
            let old_active_prompt = self.session_stats.active_prompt().cloned();

            // Detect mode from screen content. opencode and Grok report mode
            // through their event streams instead, so screen detection would
            // stomp Plan / Always-approve with Normal.
            if !matches!(
                self.platform.kind(),
                crate::platforms::PlatformKind::Opencode
                    | crate::platforms::PlatformKind::Grok
                    | crate::platforms::PlatformKind::Antigravity
            ) {
                let new_mode = crate::mode::detect_mode(&screen);
                if new_mode != self.session_stats.platform_stats.mode {
                    self.session_stats.platform_stats.mode = new_mode;
                    self.send_cloud_stats_event();
                }
            }

            // Detect interrupted state from screen
            if crate::parsers::is_interrupted(&screen) {
                let current_state = self.session_stats.effective_state();
                if current_state != SessionState::Interrupted {
                    self.session_stats.set_interrupted();
                    self.send_cloud_state_event(SessionState::Interrupted);
                    self.draw_status_bar().ok();
                }
            }

            // Detect "Esc to cancel" / "esc to cancel" as secondary input-wait signal
            // Anchored to last ❯ prompt to avoid false positives from scrollback
            {
                let stripped = crate::parsers::strip_ansi_for_debug(&screen);
                let shows_input_wait = screen_waits_for_input(self.platform.kind(), &stripped);
                // Claude's question dialog ends in "Esc to cancel" too. Read
                // before the hook's state arrives, it must not pass for a
                // permission request.
                let shows_question = shows_input_wait
                    && self.platform.kind() == PlatformKind::Claude
                    && crate::parsers::QuestionScreen::parse(&screen).is_some();
                self.session_stats
                    .set_screen_input_wait(shows_input_wait, shows_question);
                // The flow scene reads the effort and the running agents there too.
                self.flow.read_screen(&stripped);
                // Claude's agent panel, skipped mid-frame where it may be
                // half drawn.
                if self.platform.kind() == PlatformKind::Claude
                    && !self.output_boundary.in_synchronized_update()
                {
                    let rows = crate::parsers::agent_panel_rows(&stripped);
                    self.agent_panel.see(rows, Instant::now());
                }
            }

            // Codex's plan approval menu is terminal-only: no function call is
            // written to the rollout. Detect it from the current viewport. The
            // question matches are a fallback for log timing or schema
            // changes; structured log data still wins when it is available.
            let mut codex_prompt = if self.platform.kind() == crate::platforms::PlatformKind::Codex
            {
                crate::parsers::detect_codex_question_prompt(&screen)
            } else {
                None
            };
            if self.platform.kind() == crate::platforms::PlatformKind::Codex {
                let update_cursor = (codex_prompt
                    == Some(crate::parsers::CodexQuestionPrompt::Update))
                .then(|| codex_update_cursor_row(&screen).unwrap_or(1));
                self.codex_update.see_screen(&screen, update_cursor);
                let updating = self.codex_update.is_updating();
                self.session_stats.set_screen_updating(updating);
                if updating && codex_prompt == Some(crate::parsers::CodexQuestionPrompt::Update) {
                    codex_prompt = None;
                }
            }
            self.codex_question_prompt = codex_prompt;
            if !self.output_boundary.in_synchronized_update() {
                self.platform.note_terminal_screen(&screen);
            }
            let screen_question_prompt = |view| {
                let question =
                    crate::parsers::QuestionScreen::parse(&screen)?.codex_question(view)?;
                Some(crate::platforms::ActivePrompt::Question {
                    questions: vec![question],
                })
            };
            let (screen_question, screen_active_prompt) = match codex_prompt {
                Some(crate::parsers::CodexQuestionPrompt::ExitPlan) => {
                    (true, Some(crate::platforms::ActivePrompt::ExitPlan))
                }
                Some(crate::parsers::CodexQuestionPrompt::Question) => (
                    true,
                    screen_question_prompt(crate::parsers::CodexQuestionView::Sync),
                ),
                Some(crate::parsers::CodexQuestionPrompt::AsyncQuestion) => (
                    true,
                    screen_question_prompt(crate::parsers::CodexQuestionView::Async),
                ),
                Some(crate::parsers::CodexQuestionPrompt::QuestionsWaiting) => (true, None),
                Some(crate::parsers::CodexQuestionPrompt::Update) => (
                    true,
                    screen_question_prompt(crate::parsers::CodexQuestionView::Update),
                ),
                None => (false, None),
            };
            let screen_prompt_changed = self
                .session_stats
                .set_screen_question(screen_question, screen_active_prompt);

            // Claude's AskUserQuestion dialog, opencode's question card, Grok's
            // question card, Antigravity's question dialog, and Codex's question
            // views turn pages and move the cursor without a log event, so mirror
            // the page on screen to the dashboard as it changes.
            let (parsed_question_screen, current_question_ui, question_screen_changed) =
                if self.question_screen_open() {
                    let parsed_question_screen = crate::parsers::QuestionScreen::parse(&screen);
                    // Antigravity paints onto a stripped alternate screen without
                    // synchronized updates, so mid-repaint frames can briefly clear
                    // the dialog. Keep the previous parsed page until the next
                    // frame paints a dialog or the question state ends.
                    if self.platform.kind() == PlatformKind::Antigravity
                        && parsed_question_screen.is_none()
                        && self.last_question_screen.is_some()
                    {
                        (
                            self.last_question_screen.clone(),
                            self.last_question_ui,
                            false,
                        )
                    } else {
                        let ui = question_ui_for_screen(self.platform.kind(), &screen);
                        let changed = parsed_question_screen != self.last_question_screen
                            || ui != self.last_question_ui
                            || (self.platform.kind() == PlatformKind::Codex
                                && crate::parsers::question_prompt::codex_sync_unanswered(&screen)
                                    != self.last_codex_unanswered);
                        (parsed_question_screen, ui, changed)
                    }
                } else {
                    (None, None, false)
                };

            let question_clock_changed = if !(self.question_screen_open()
                && self.output_boundary.in_synchronized_update())
            {
                self.session_stats
                    .observe_question_clock(parsed_question_screen.as_ref(), current_question_ui)
            } else {
                false
            };

            let new_effective_state = self.session_stats.effective_state();
            let new_active_prompt = self.session_stats.active_prompt().cloned();
            if old_effective_state != new_effective_state {
                self.send_cloud_state_event(new_effective_state);
                let was_interactive = matches!(
                    old_effective_state,
                    SessionState::Question | SessionState::Permission
                );
                let is_interactive = matches!(
                    new_effective_state,
                    SessionState::Question | SessionState::Permission
                );
                if is_interactive || (was_interactive && self.last_cloud_prompt_sent) {
                    self.send_cloud_prompt_event();
                }
                if question_clock_changed {
                    self.send_cloud_stats_event();
                }
                self.draw_status_bar().ok();
            } else if (screen_prompt_changed && old_active_prompt != new_active_prompt)
                || question_screen_changed
            {
                self.send_cloud_prompt_event();
                if question_clock_changed {
                    self.send_cloud_stats_event();
                    self.draw_status_bar().ok();
                }
            } else if question_clock_changed {
                self.send_cloud_stats_event();
                self.draw_status_bar().ok();
            }
            if self.cloud_client.is_none() && question_screen_changed {
                self.last_question_screen = parsed_question_screen;
                self.last_question_ui = current_question_ui;
            }

            // Sync suggestion state from Claude Code's vt100 screen.
            // Parse on every screen update so a suggestion painted just before
            // the Stop hook updates state isn't missed; emit stats once ready/complete.
            if self.platform.kind() == PlatformKind::Claude {
                let was_ready = matches!(
                    old_effective_state,
                    SessionState::Ready | SessionState::Complete
                );
                let is_ready = matches!(
                    new_effective_state,
                    SessionState::Ready | SessionState::Complete
                );
                if is_ready {
                    let changed = self.suggestion_tracker.parse_screen(&screen);
                    if changed || (!was_ready && self.suggestion_tracker.current().is_some()) {
                        self.send_cloud_stats_event();
                    }
                } else if was_ready {
                    if self.suggestion_tracker.clear() {
                        self.send_cloud_stats_event();
                    }
                } else {
                    self.suggestion_tracker.parse_screen(&screen);
                }
            }

            if should_send_screen {
                // Deduplicate cloud screen updates while keeping local state
                // detection independent from the viewer throttle.
                let hash = {
                    use std::hash::{Hash, Hasher};
                    let mut hasher = std::collections::hash_map::DefaultHasher::new();
                    screen.hash(&mut hasher);
                    hasher.finish()
                };

                if self.last_cloud_screen_hash != Some(hash) {
                    self.last_cloud_screen_hash = Some(hash);
                    self.send_cloud_screen_event(screen);
                    if !self.cloud_viewers_active {
                        self.last_reduced_screen_send = Instant::now();
                    }
                }
                *sent_initial_screen = true;
            }
        }

        // Keep shared history readable even when nobody was watching the session.
        if let Ok(Some(update)) = self.capture_manager.maybe_update_scrollback() {
            self.send_cloud_scrollback_event(update);
        }

        Ok(cwd_changed)
    }

    fn maybe_update_cwd(&mut self, force: bool) -> bool {
        if !force && self.last_cwd_detection.elapsed() < CWD_DETECTION_INTERVAL {
            return false;
        }
        let platform_dir = &self.session_stats.platform_stats.working_directory;
        if self.pty_output_seq == self.last_cwd_scan_pty_seq
            && *platform_dir == self.last_cwd_platform_dir
        {
            return false;
        }
        self.last_cwd_detection = Instant::now();
        self.last_cwd_scan_pty_seq = self.pty_output_seq;
        self.last_cwd_platform_dir = platform_dir.clone();

        // Claude's live status line can move before its next hook runs.
        // The resume hook supplies a directory while that line is absent.
        if self.platform.kind() == crate::platforms::PlatformKind::Claude {
            let screen = screen_to_string(self.platform_pty.screen());
            if let Some(path) = crate::parsers::detect_status_line_cwd(&screen) {
                self.pr_tracker.set_command_workdir(false);
                return self.apply_detected_cwd(path);
            }
        }

        if let Some(path) = self
            .session_stats
            .platform_stats
            .working_directory
            .clone()
            .filter(|path| path.is_dir())
        {
            self.pr_tracker.set_command_workdir(
                self.session_stats
                    .platform_stats
                    .working_directory_from_command,
            );
            let path = std::fs::canonicalize(&path).unwrap_or(path);
            return self.apply_detected_cwd(path);
        }
        self.pr_tracker.set_command_workdir(false);

        let screen = screen_to_string(self.platform_pty.screen());
        let Some(next_cwd) = crate::parsers::detect_status_line_cwd(&screen) else {
            return false;
        };
        self.apply_detected_cwd(next_cwd)
    }

    fn apply_detected_cwd(&mut self, next_cwd: PathBuf) -> bool {
        if next_cwd == self.cwd {
            return false;
        }

        self.cwd = next_cwd;
        self.git_state = GitState::new();
        self.diff_summary = DiffSummary::new();
        self.git_version = self.git_version.wrapping_add(1);
        self.diff_version = self.diff_version.wrapping_add(1);
        self.last_git_content_hash = None;
        self.last_diff_content_hash = None;
        self.last_layout_input_hash = None;
        self.mirror_publisher
            .set_cwd(self.cwd.to_string_lossy().to_string());
        // New worktree/branch — surface its existing PR right away.
        self.pr_tracker.resolve_current_branch(&self.cwd);
        self.last_status_bar_hash = None;
        self.last_cloud_git_hash = None;
        self.last_cloud_changes_hash = None;
        true
    }

    /// The pane moved to a different conversation (Codex `/new` or `/resume`,
    /// Claude Code `/clear`): the transcript path changed under a running
    /// session. PRs and Slack threads belong to the conversation that
    /// mentioned them, so drop them, start over from the checkout's own PR,
    /// and tell the cloud so the dashboard and PR boards clear too. The next
    /// transcript scan then reads the new conversation from its start.
    fn on_conversation_switched(&mut self) {
        self.pr_tracker.reset_conversation();
        self.pr_tracker.resolve_current_branch(&self.cwd);
        self.issue_tracker.reset();
        self.transcript_scan_cursor = None;
        self.send_cloud_prs_event();
        self.send_cloud_slack_threads_event();
        self.send_cloud_pr_slack_threads_event();
        self.last_status_bar_hash = None;
    }

    /// Handle hook/stats refresh
    fn handle_hook_refresh(
        &mut self,
        last_status_draw: &mut Instant,
        last_pty_output: Instant,
    ) -> Result<()> {
        let old_effective_state = self.session_stats.effective_state();
        let old_last_updated = self.session_stats.platform_stats.last_updated;
        let old_context = self.session_stats.platform_stats.context;
        let old_usage_hash = self
            .session_stats
            .platform_stats
            .usage
            .as_ref()
            .map(|u| u.content_hash());
        let old_transcript = self.session_stats.platform_stats.transcript_path.clone();
        let old_completions_changed_at = self.session_stats.completions_changed_at;
        self.session_stats
            .refresh_platform_stats(self.platform.as_ref(), &self.stats_cwd.to_string_lossy());
        if self.question_screen_open() {
            if !self.output_boundary.in_synchronized_update() {
                let screen = screen_to_string(self.platform_pty.screen());
                let parsed = crate::parsers::QuestionScreen::parse(&screen);
                let transient_blank = self.platform.kind() == PlatformKind::Antigravity
                    && parsed.is_none()
                    && self.last_question_screen.is_some()
                    && crate::parsers::strip_ansi_for_debug(&screen).trim().is_empty();
                let (question_screen, question_ui) = if transient_blank {
                    (self.last_question_screen.clone(), self.last_question_ui)
                } else {
                    (parsed, question_ui_for_screen(self.platform.kind(), &screen))
                };
                self.session_stats
                    .observe_question_clock(question_screen.as_ref(), question_ui);
            }
        } else {
            self.session_stats.observe_question_clock(None, None);
        }
        let completions_time_changed =
            self.session_stats.completions_changed_at != old_completions_changed_at;
        self.herdr.sync(&self.session_stats, self.platform.kind());
        self.flow.observe_stats(&self.session_stats.platform_stats);
        let new_effective_state = self.session_stats.effective_state();
        let new_last_updated = self.session_stats.platform_stats.last_updated;
        let context_changed = self.session_stats.platform_stats.context != old_context;
        let usage_changed = self
            .session_stats
            .platform_stats
            .usage
            .as_ref()
            .map(|u| u.content_hash())
            != old_usage_hash;
        self.maybe_update_cwd(true);
        let new_transcript = self.session_stats.platform_stats.transcript_path.as_deref();
        if old_transcript.is_some()
            && new_transcript.is_some()
            && old_transcript.as_deref() != new_transcript
        {
            self.on_conversation_switched();
        }

        // Update transcript path for scrollback capture
        if let Some(ref path) = self.session_stats.platform_stats.transcript_path {
            self.capture_manager.set_transcript_path(Some(path.clone()));
        }

        let prev_recap_history_len = self.recap_manager.history().len();
        self.recap_manager.set_pr_context(self.pr_tracker.prs());
        let recap_changed = self.recap_manager.handle_platform_update(
            self.platform.kind(),
            &self.session_stats.platform_stats,
            new_effective_state,
            &self.git_state,
            &self.cwd,
        );

        // Push recap state to the cloud whenever something renderable changed.
        let mut recap_notes_changed = false;
        if recap_changed {
            if let Some(ref mut client) = self.cloud_client {
                client.send_event(SessionEventBuilder::recap(self.recap_manager.state()));
                if self.recap_manager.history().len() != prev_recap_history_len {
                    let history = self.recap_manager.history().to_vec();
                    client.send_event(SessionEventBuilder::recap_history(history));
                }
            }
            // A fresh recap carries per-PR progress notes; stamp them onto the
            // tracked PRs so they travel with the prs stream too.
            if self.recap_manager.history().len() != prev_recap_history_len {
                if let Some(latest) = self.recap_manager.state().latest.clone() {
                    recap_notes_changed = self.pr_tracker.apply_recap_notes(&latest.pr_notes);
                    self.pr_tracker.apply_slack_metadata(&latest.slack_threads);
                }
            }
        }

        // Advance PR tracking on the same tick. Poll finished `gh` jobs, and on a
        // turn completion refresh tracked PRs so their diff stats stay current
        // ("where it starts" vs "where it ends"). Both may change the visible list.
        let turn_completed = old_effective_state != SessionState::Complete
            && new_effective_state == SessionState::Complete;
        let mut prs_changed = recap_notes_changed;
        prs_changed |= self.scan_session_links_from_transcript(turn_completed);
        self.send_cloud_slack_threads_event();
        self.pr_tracker.note_session_activity(
            [
                self.session_stats.prompts_changed_at,
                self.session_stats.completions_changed_at,
            ]
            .into_iter()
            .flatten()
            .max_by(|a, b| a.total_cmp(b)),
        );
        prs_changed |= self.pr_tracker.poll();
        self.send_cloud_pr_slack_threads_event();
        prs_changed |= self
            .pr_tracker
            .reclassify(&self.git_state.branch, &self.cwd);
        if turn_completed {
            // Fetches run on background threads; results land via poll() next tick.
            self.pr_tracker.refresh_stale();
        }
        if prs_changed {
            self.send_cloud_prs_event();
        }

        let issues_changed = self.issue_tracker.poll();
        let ports_changed = self.port_monitor.poll(
            self.status_modules.shows_module(MiddleModule::Ports),
            self.platform_pty.child_pid(),
            &self.cwd,
        );

        // A Codex/Antigravity recap or Antigravity's conversation DB may carry a new title.
        let title_changed = self.refresh_display_title();

        let mut suggestion_changed = false;
        if old_effective_state != new_effective_state
            && self.platform.kind() == PlatformKind::Claude
        {
            if matches!(
                new_effective_state,
                SessionState::Ready | SessionState::Complete
            ) {
                let screen = crate::capture::screen_to_string(self.platform_pty.screen());
                self.suggestion_tracker.parse_screen(&screen);
                // Even if parse_screen already captured the suggestion just before
                // the Stop hook landed, push stats now that the turn is complete.
                suggestion_changed = self.suggestion_tracker.current().is_some();
            } else if matches!(
                old_effective_state,
                SessionState::Ready | SessionState::Complete
            ) {
                // Clear stale suggestion when leaving ready/complete (prompt submitted)
                suggestion_changed = self.suggestion_tracker.clear();
            }
        }

        // Redraw if effective state changed (and PTY is quiet)
        if old_effective_state != new_effective_state || recap_changed {
            if self.can_draw_status(last_pty_output) {
                self.draw_status_bar()?;
                *last_status_draw = Instant::now();
            }
            // If PTY is busy, status_draw_interval will catch this soon
        } else if (context_changed
            || usage_changed
            || issues_changed
            || ports_changed
            || title_changed
            || completions_time_changed)
            && self.can_draw_status(last_pty_output)
        {
            self.draw_status_bar()?;
            *last_status_draw = Instant::now();
        }

        // Send the state whenever the cloud's copy is stale: the first time,
        // on every transition, and after drift. Drift happens when a secondary
        // signal (the title spinner, "Esc to cancel") changes the effective
        // state between two refreshes, so the old/new comparison above never
        // sees a change. The check must not wait for platform activity: a
        // Codex session that never writes a log would otherwise stay wrong in
        // the cloud until its next prompt.
        if self.last_cloud_state != Some(new_effective_state) {
            self.send_cloud_state_event(new_effective_state);

            let is_interactive = matches!(
                new_effective_state,
                SessionState::Question | SessionState::Permission
            );
            let was_interactive = matches!(
                old_effective_state,
                SessionState::Question | SessionState::Permission
            );

            if is_interactive || (was_interactive && self.last_cloud_prompt_sent) {
                self.send_cloud_prompt_event();
            }
        }

        // When stats updated but effective state didn't change, check for:
        // 1. Prompt changes (catches rapid question→thinking→question cycles)
        // 2. Cloud state drift (catches screen override resurrection)
        if new_last_updated != old_last_updated && old_effective_state == new_effective_state {
            // Check if the active prompt changed
            if self.session_stats.active_prompt() != self.last_cloud_active_prompt.as_ref() {
                self.send_cloud_prompt_event();
            }

            // Safety net: correct cloud state drift
            if self.last_cloud_state.is_some() && self.last_cloud_state != Some(new_effective_state)
            {
                self.send_cloud_state_event(new_effective_state);
                self.send_cloud_prompt_event();
            }
        }

        // For ExitPlan prompts, keep checking for options until we find enough
        // or exhaust retries (prevents infinite fallback sends)
        if matches!(
            self.session_stats.active_prompt(),
            Some(crate::platforms::ActivePrompt::ExitPlan)
        ) && self.last_exit_plan_option_count < 3
            && self.last_exit_plan_retry_count < 30
        {
            self.last_exit_plan_retry_count += 1;
            self.send_cloud_prompt_event();
        }

        // Stream stats when platform stats update. Without viewers, send only
        // a new prompt count right away: the cloud uses it to tell a new
        // turn's question from a repeat, so it must arrive before a question
        // asked seconds later.
        // The context window alone changing (Claude Code's statusline) reaches
        // viewers but leaves the session record alone.
        let stats_changed = new_last_updated != old_last_updated || !self.cloud_stats_sent;
        if stats_changed || context_changed || suggestion_changed || completions_time_changed {
            self.cloud_stats_sent = true;
            self.session_stats.tick();
            let prompts = self.session_stats.platform_stats.prompts;
            let completions_at = self.session_stats.completions_changed_at.map(|t| t as u64);
            if self.cloud_viewers_active
                || self.last_cloud_stats_prompts != Some(prompts)
                || self.last_cloud_stats_completions_at != completions_at
                || suggestion_changed
            {
                self.send_cloud_stats_event();
            }
            if stats_changed {
                self.send_cloud_stats_update(); // DB update — keep this for session records
            }
        }

        Ok(())
    }

    /// Apply one frame from the attach socket on the local keyboard path.
    async fn apply_attach_event(&mut self, event: crate::attach::AttachEvent) -> Result<()> {
        use crate::attach::{key_event_from_frame, next_client_count, AttachEvent, AttachFrame};

        if let Some(count) = next_client_count(self.attach_clients, &event) {
            self.attach_clients = count;
            self.draw_status_bar()?;
        }
        if let AttachEvent::Input(frame) = event {
            if let Some(key) = key_event_from_frame(&frame) {
                self.handle_key_event(key).await?;
            } else if let AttachFrame::Paste { text } = frame {
                self.inject_bracketed_paste(&text)?;
            }
        }
        Ok(())
    }

    fn note_local_input(&mut self) {
        self.platform.note_user_input();
        if std::mem::take(&mut self.awaiting_completion_input) {
            if let Some(client) = &mut self.cloud_client {
                client.send_event(SessionEventBuilder::user_input());
            }
        }
    }

    /// Forward a paste the way a local bracketed paste reaches the agent.
    fn inject_bracketed_paste(&mut self, text: &str) -> Result<()> {
        if self.flow.picker_open() || self.status_modules.picker_open() {
            return Ok(());
        }
        use crate::terminal::escape::{BRACKETED_PASTE_END, BRACKETED_PASTE_START};
        let mut buf = Vec::with_capacity(
            text.len() + BRACKETED_PASTE_START.len() + BRACKETED_PASTE_END.len(),
        );
        buf.extend_from_slice(BRACKETED_PASTE_START);
        buf.extend_from_slice(text.as_bytes());
        buf.extend_from_slice(BRACKETED_PASTE_END);
        self.note_local_input();
        self.platform_pty.write(&buf)?;
        Ok(())
    }

    fn cycle_flow(&mut self) -> Result<()> {
        self.status_modules.close_picker();
        if let Some(preferences) = self.flow.cycle_preferences() {
            match save_flow_preferences(&preferences) {
                Ok(preferences) => self.flow.apply_preferences(preferences),
                Err(_) => {
                    self.flow.open_picker();
                    self.flow.picker_save_failed();
                }
            }
        }
        self.mirror_publisher.set_flow_scene(self.flow.scene());
        self.send_cloud_flow();
        self.last_status_bar_hash = None;
        self.last_layout_input_hash = None;
        self.draw_status_bar()
    }

    fn cycle_stats_module(&mut self) -> Result<()> {
        self.flow.close_picker();
        let prefs = self.status_modules.cycle_stats();
        if let Ok(saved) = save_module_preferences(&prefs) {
            self.status_modules.apply_preferences(saved);
        }
        self.last_status_bar_hash = None;
        self.last_layout_input_hash = None;
        self.draw_status_bar()
    }

    fn cycle_middle_module(&mut self, slot: MiddleSlot) -> Result<()> {
        self.flow.close_picker();
        if let Some(prefs) = self.status_modules.cycle_middle(slot) {
            match save_module_preferences(&prefs) {
                Ok(saved) => self.status_modules.apply_preferences(saved),
                Err(_) => self.status_modules.picker_save_failed(slot),
            }
        }
        if self.status_modules.shows_module(MiddleModule::Ports) {
            self.port_monitor
                .poll(true, self.platform_pty.child_pid(), &self.cwd);
        }
        self.last_status_bar_hash = None;
        self.last_layout_input_hash = None;
        self.draw_status_bar()
    }

    async fn handle_key_event(&mut self, key: crossterm::event::KeyEvent) -> Result<()> {
        use crossterm::event::{KeyCode, KeyModifiers};

        if key.kind != crossterm::event::KeyEventKind::Press {
            return Ok(());
        }

        let shortcut = status_bar_shortcut(key);

        if self.flow.picker_open() {
            match shortcut {
                Some(StatusShortcut::Flow) => return self.cycle_flow(),
                Some(StatusShortcut::Stats) => return self.cycle_stats_module(),
                Some(StatusShortcut::Left) => return self.cycle_middle_module(MiddleSlot::Left),
                Some(StatusShortcut::Right) => return self.cycle_middle_module(MiddleSlot::Right),
                None => {}
            }
            if let Some(preferences) = self.flow.picker_key(key) {
                match save_flow_preferences(&preferences) {
                    Ok(preferences) => self.flow.apply_preferences(preferences),
                    Err(_) => self.flow.picker_save_failed(),
                }
            }
            self.mirror_publisher.set_flow_scene(self.flow.scene());
            self.send_cloud_flow();
            self.last_status_bar_hash = None;
            self.draw_status_bar()?;
            return Ok(());
        }

        if let Some(open_slot) = self.status_modules.picker_slot() {
            match shortcut {
                Some(StatusShortcut::Stats) => return self.cycle_stats_module(),
                Some(StatusShortcut::Left) => return self.cycle_middle_module(MiddleSlot::Left),
                Some(StatusShortcut::Right) => return self.cycle_middle_module(MiddleSlot::Right),
                Some(StatusShortcut::Flow) if self.flow.takes_key() => return self.cycle_flow(),
                _ => {}
            }
            if let Some(prefs) = self.status_modules.picker_key(key) {
                match save_module_preferences(&prefs) {
                    Ok(saved) => self.status_modules.apply_preferences(saved),
                    Err(_) => self.status_modules.picker_save_failed(open_slot),
                }
            }
            if self.status_modules.shows_module(MiddleModule::Ports) {
                self.port_monitor
                    .poll(true, self.platform_pty.child_pid(), &self.cwd);
            }
            self.last_status_bar_hash = None;
            self.last_layout_input_hash = None;
            self.draw_status_bar()?;
            return Ok(());
        }

        // Codex's async question view uses ctrl+] to skip a question. Codex
        // logs nothing for a skip, so name the skipped question here.
        if shortcut == Some(StatusShortcut::Flow)
            && self.codex_question_prompt
                == Some(crate::parsers::CodexQuestionPrompt::AsyncQuestion)
        {
            let screen = screen_to_string(self.platform_pty.screen());
            if let Some(crate::parsers::QuestionScreen::Page { question, .. }) =
                crate::parsers::QuestionScreen::parse(&screen)
            {
                self.platform.note_question_skipped(&question);
            }
            self.note_local_input();
            self.platform_pty
                .write(&[escape::key::CTRL_RIGHT_BRACKET])?;
            return Ok(());
        }

        match shortcut {
            Some(StatusShortcut::Stats) => return self.cycle_stats_module(),
            Some(StatusShortcut::Left) => return self.cycle_middle_module(MiddleSlot::Left),
            Some(StatusShortcut::Right) => return self.cycle_middle_module(MiddleSlot::Right),
            Some(StatusShortcut::Flow)
                if self.flow.takes_key() || self.status_rows <= 1 =>
            {
                return self.cycle_flow();
            }
            _ => {}
        }

        self.note_local_input();

        // Detect interrupt keys (ESC or Ctrl+C) while thinking
        let is_interrupt = key.code == KeyCode::Esc
            || (key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL));

        if is_interrupt && self.session_stats.effective_state() == SessionState::Thinking {
            self.session_stats.set_interrupted();
            // Immediately send state update to cloud
            self.send_cloud_state_event(SessionState::Interrupted);
            // Redraw to show interrupted state
            self.draw_status_bar()?;
        }

        // Preempt the recap card on Enter when we're between turns. Without
        // this, the previous turn's recap lingers under "Thinking" until the
        // assistant CLI flushes user_message to its log and the next poll
        // cycle observes prompts++. By that point it's already visually stale.
        if key.code == KeyCode::Enter && !key.modifiers.contains(KeyModifiers::SHIFT) {
            let effective = self.session_stats.effective_state();
            if matches!(effective, SessionState::Ready | SessionState::Complete)
                && self.recap_manager.note_user_submitted_prompt()
            {
                if let Some(ref mut client) = self.cloud_client {
                    client.send_event(SessionEventBuilder::recap(self.recap_manager.state()));
                }
                self.draw_status_bar()?;
            }
        }

        forward_key_to_pty(key, &mut self.platform_pty, self.kitty_keyboard.active())?;
        self.note_codex_update_key(key);
        if let (KeyCode::Char(digit @ '1'..='9'), true) = (key.code, key.modifiers.is_empty()) {
            self.codex_sync_answers.key(&[digit as u8]);
            if self.hidden_ticks.key(&[digit as u8]) {
                self.send_cloud_prompt_event();
            }
        } else if key.modifiers.is_empty() {
            match key.code {
                KeyCode::Enter => self.codex_sync_answers.key(b"\r"),
                KeyCode::Left => self.codex_sync_answers.key(b"\x1b[D"),
                KeyCode::Right => self.codex_sync_answers.key(b"\x1b[C"),
                _ => {}
            }
        }
        Ok(())
    }

    fn handle_resize(&mut self, width: u16, height: u16) -> Result<()> {
        // Clear old status bar area BEFORE changing dimensions
        // This is critical: if terminal grows, old status bar would be above new position
        self.clear_status_area()?;

        self.total_cols = width;
        self.total_rows = height;

        // Pick the natural status height for the new terminal size in one
        // step — going through the preferred max first would briefly show a
        // taller-than-needed widget area before the next draw shrinks it.
        let new_handoff_rows = handoff_rows(
            self.total_cols,
            &self.pairing_state,
            &self.update_state,
            self.recap_manager.state(),
            self.recap_manager.enabled_toast_visible(),
            self.pr_tracker.prs(),
        );
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        let data = self.module_data(now_ms);
        let new_status_rows = compute_dynamic_status_rows_with_modules(
            self.total_rows,
            self.total_cols,
            &self.status_modules,
            &data,
            new_handoff_rows,
            self.flow.should_tick(),
        );
        self.status_rows = new_status_rows;
        self.pty_rows = self
            .total_rows
            .saturating_sub(new_status_rows + new_handoff_rows)
            .max(1);
        self.scroll_region_filter.set_pty_rows(self.pty_rows);

        // Re-setup scroll region for new size (not initial, don't scroll content)
        self.setup_scroll_region(false)?;

        // Resize PTY to new dimensions (only the top portion)
        self.platform_pty.resize(width, self.pty_rows)?;

        // Keep capture manager in sync with PTY dimensions
        self.capture_manager.resize(width, self.pty_rows);

        // Force redraw with new dimensions (draw_status_bar clears internally
        // within its sync block to prevent flickering)
        self.last_status_bar_hash = None;
        self.status_bar_renderer.invalidate();
        self.draw_status_bar()?;

        Ok(())
    }

    /// Send state change event to cloud
    fn send_cloud_state_event(&mut self, state: SessionState) {
        // Skip if state hasn't changed
        if self.last_cloud_state == Some(state) {
            return;
        }

        if let Some(ref mut client) = self.cloud_client {
            // Only mark as sent when client is available to actually send
            self.last_cloud_state = Some(state);
            self.awaiting_completion_input = state == SessionState::Complete;

            let event = SessionEventBuilder::state(state);
            client.send_event(event);
            client.spawn_update_state(session_state_label(state));

            // Also send current screen so dashboard shows latest content
            // This is important when state changes without new PTY output (e.g., Stop event)
            if let Ok(screen_content) = self
                .capture_manager
                .update_screen(self.platform_pty.screen())
            {
                let screen_event = SessionEventBuilder::screen(screen_content);
                client.send_event(screen_event);
            }
        }
    }

    /// Send a liveness-only heartbeat to cloud.
    fn send_cloud_heartbeat_event(&mut self) {
        if let Some(ref mut client) = self.cloud_client {
            client.send_event(SessionEventBuilder::heartbeat());
        }
    }

    /// Send scrollback diff event to cloud
    fn send_cloud_scrollback_event(&mut self, update: ScrollbackUpdate) {
        if let Some(ref mut client) = self.cloud_client {
            let event = if update.reset {
                SessionEventBuilder::scrollback_history(update.diff)
            } else {
                SessionEventBuilder::scrollback(update.diff, update.total_lines)
            };
            client.send_event(event);
        }
    }

    /// Restore PR and Slack links from the full transcript when a conversation
    /// is adopted, then scan its current and newly recorded turns. Returns true
    /// if tracked session links changed.
    fn scan_session_links_from_transcript(&mut self, turn_completed: bool) -> bool {
        let Some(path) = self.session_stats.platform_stats.transcript_path.clone() else {
            return false;
        };
        // Parsing the current turn costs time proportional to its length, and
        // the file changes on every tick while the assistant streams. Rescan at
        // most every few seconds, except at turn completion, when the final
        // PR links should land right away. The first scan always runs.
        if !turn_completed
            && self.transcript_scan_cursor.is_some()
            && self.last_transcript_scan.elapsed() < TRANSCRIPT_SCAN_MIN_INTERVAL
        {
            return false;
        }
        self.last_transcript_scan = Instant::now();
        let had_cursor = self.transcript_scan_cursor.is_some();
        let Ok(Some(update)) = crate::recap::collect_tracking_turns_incremental(
            self.platform.kind(),
            std::path::Path::new(&path),
            &mut self.transcript_scan_cursor,
        ) else {
            return false;
        };
        if update.reset && had_cursor {
            self.pr_tracker.restart_transcript_scan();
            self.issue_tracker.reset();
        }
        let mut changed = update.reset;
        for turn in &update.turns {
            let historical = update.reset
                && (had_cursor
                    || turn.timestamp < (self.session_stats.session_start_unix() * 1000.0) as u64);
            changed |= self
                .pr_tracker
                .scan_transcript_turn(turn, &self.cwd, historical);
            self.issue_tracker.scan_turn(turn);
        }
        if update.reset {
            self.pr_tracker.refresh_restored_prs();
        }
        changed
    }

    /// Send the current session PR list to the cloud (recap panel).
    fn send_cloud_prs_event(&mut self) {
        if let Some(ref mut client) = self.cloud_client {
            let prs = self.pr_tracker.prs().to_vec();
            client.send_event(SessionEventBuilder::prs(prs));
        }
    }

    /// Send screen snapshot event to cloud
    fn send_cloud_screen_event(&mut self, content: String) {
        if let Some(ref mut client) = self.cloud_client {
            let event = SessionEventBuilder::screen(content);
            client.send_event(event);
        }
    }

    /// Claude owns its OSC title. Codex uses the newest recap-generated title,
    /// falling back to any native/default title until its first recap lands.
    /// Antigravity prefers its native conversation title, falling back to recap.
    fn compute_display_title(&self) -> Option<String> {
        let native_title = match self.platform.kind() {
            PlatformKind::Antigravity => {
                crate::title::antigravity_stable_osc_title(self.terminal_title.as_deref())
                    .or(self.session_stats.platform_stats.native_title.as_deref())
            }
            _ => self
                .terminal_title
                .as_deref()
                .or(self.session_stats.platform_stats.native_title.as_deref()),
        };
        let recap_title = self
            .recap_manager
            .history()
            .iter()
            .rev()
            .find_map(|recap| recap.title.as_deref());
        crate::title::display_title(self.platform.kind(), native_title, recap_title)
    }

    /// Recompute the displayed title and, when it changes, force a redraw,
    /// record it in the title history, and publish it to the cloud/dashboard.
    fn refresh_display_title(&mut self) -> bool {
        let mut next = self.compute_display_title();
        // Grok and Antigravity status OSC titles yield no stable name. Keep the
        // last real title so the dashboard does not blank or bounce on updates.
        if next.is_none()
            && matches!(
                self.platform.kind(),
                PlatformKind::Grok | PlatformKind::Antigravity
            )
        {
            next = self.display_title.clone();
        }
        if next == self.display_title {
            return false;
        }
        self.display_title = next.clone();
        self.last_status_bar_hash = None;

        if let Some(title) = next {
            let plain_title = crate::title::strip_provider_title_marker(&title);
            let is_default = matches!(
                plain_title,
                "Claude Code"
                    | "Codex"
                    | "Codex CLI"
                    | "opencode"
                    | "Grok"
                    | "Grok Build"
                    | "Antigravity"
                    | "Antigravity CLI"
            );
            if !is_default && !self.title_history.contains(&title) {
                self.title_history.push(title.clone());
                let now_secs = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                self.title_timestamps.push(now_secs);
            }
            self.send_cloud_title_event(title);
        }
        true
    }

    /// Send title event to cloud
    fn send_cloud_title_event(&mut self, title: String) {
        // Skip if title hasn't changed
        if self.last_cloud_title.as_ref() == Some(&title) {
            return;
        }
        let Some(client) = self.cloud_client.as_mut() else {
            return;
        };

        self.last_cloud_title = Some(title.clone());
        client.send_event(SessionEventBuilder::title(title));

        // Also send the full title history
        if !self.title_history.is_empty() {
            client.send_event(SessionEventBuilder::title_history(
                self.title_history.clone(),
                self.title_timestamps.clone(),
            ));
        }
    }

    /// Send the complete Slack thread list whenever a prompt or recap enriches it.
    fn send_cloud_slack_threads_event(&mut self) {
        let threads = self.pr_tracker.slack_threads().to_vec();
        if threads == self.last_cloud_slack_threads {
            return;
        }
        let Some(client) = self.cloud_client.as_mut() else {
            return;
        };

        self.last_cloud_slack_threads = threads.clone();
        client.send_event(SessionEventBuilder::slack_threads(threads));
    }

    /// Send the PR-attached Slack thread metadata whenever it grows, resolves
    /// a name, or is cleared, so the web PR board labels links like the desktop.
    fn send_cloud_pr_slack_threads_event(&mut self) {
        let threads = self.pr_tracker.pr_slack_threads().to_vec();
        if threads == self.last_cloud_pr_slack_threads {
            return;
        }
        let Some(client) = self.cloud_client.as_mut() else {
            return;
        };

        self.last_cloud_pr_slack_threads = threads.clone();
        client.send_event(SessionEventBuilder::pr_slack_threads(threads));
    }

    /// Send stats event to cloud
    fn send_cloud_stats_event(&mut self) {
        if let Some(ref mut client) = self.cloud_client {
            // Parse permission prompt from screen when in permission state
            let permission_prompt =
                if self.session_stats.effective_state() == SessionState::Permission {
                    if let Ok(screen_content) = self
                        .capture_manager
                        .update_screen(self.platform_pty.screen())
                    {
                        crate::parsers::PermissionPrompt::parse(&screen_content)
                            .filter(|p| p.is_valid())
                    } else {
                        None
                    }
                } else {
                    None
                };

            // Get suggestion from tracker. The tracker is kept in sync by
            // handle_pty_output_capture() which calls parse_screen() on every
            // screen update (~100ms). Only report suggestions for Claude Code
            // when the ❯ input prompt is visible (ready/complete state).
            let suggestion = if self.platform.kind() == PlatformKind::Claude
                && matches!(
                    self.session_stats.effective_state(),
                    SessionState::Ready | SessionState::Complete
                ) {
                self.suggestion_tracker.current().map(|s| s.to_string())
            } else {
                None
            };

            let event = SessionEventBuilder::stats(
                &self.session_stats,
                permission_prompt.as_ref(),
                suggestion,
            );
            client.send_event(event);
            self.last_cloud_stats_prompts = Some(self.session_stats.platform_stats.prompts);
            self.last_cloud_stats_completions_at =
                self.session_stats.completions_changed_at.map(|t| t as u64);
        }
    }

    /// Share the flow scene with the apps and the dashboard: at once when the
    /// scene, its colours, or its look change; when only how busy it is
    /// changes, at most once a second for a half-point move and otherwise
    /// every five seconds.
    fn send_cloud_flow(&mut self) {
        let Some(client) = self.cloud_client.as_mut() else {
            return;
        };
        let next = crate::cloud::FlowEvent::new(self.flow.share().as_ref());
        let since = self.last_cloud_flow_at.elapsed();
        let due = match &self.last_cloud_flow {
            None => true,
            Some(last) if last.differs_beyond_level(&next) => true,
            Some(last) => {
                let moved = (last.level - next.level).abs();
                (moved >= 0.5 && since >= Duration::from_secs(1))
                    || (moved > 0.0 && since >= Duration::from_secs(5))
            }
        };
        if due {
            client.send_event(crate::cloud::CloudEvent::Flow(next.clone()));
            self.last_cloud_flow = Some(next);
            self.last_cloud_flow_at = Instant::now();
        }
    }

    /// Update session stats in cloud DB
    fn send_cloud_stats_update(&mut self) {
        if let Some(ref client) = self.cloud_client {
            let tool_calls = self.session_stats.platform_stats.total_tool_calls();
            client.spawn_update_stats(
                self.session_stats.platform_stats.prompts,
                self.session_stats.platform_stats.completions,
                tool_calls,
                self.session_stats.thinking_seconds(),
                self.session_stats.platform_stats.model.clone(),
            );
        }
    }

    /// Send git + changes snapshot to cloud (with deduplication)
    fn send_cloud_git_changes_events(&mut self) {
        if self.cloud_client.is_none() {
            return;
        }

        // Compute hashes before borrowing cloud_client
        let git_hash = self.compute_git_hash();
        let changes_hash = self.compute_changes_hash();

        // Check if git state changed
        let send_git = self.last_cloud_git_hash != Some(git_hash);
        let send_changes = self.last_cloud_changes_hash != Some(changes_hash);

        if send_git {
            self.last_cloud_git_hash = Some(git_hash);
        }
        if send_changes {
            self.last_cloud_changes_hash = Some(changes_hash);
        }

        // Now borrow client and send events
        if let Some(ref mut client) = self.cloud_client {
            if send_git {
                client.send_event(SessionEventBuilder::git(&self.git_state));
            }
            if send_changes {
                client.send_event(SessionEventBuilder::changes(&self.diff_summary));
            }
        }
    }

    /// Compute hash of git state for deduplication
    fn compute_git_hash(&self) -> u64 {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        let mut hasher = DefaultHasher::new();
        self.git_state.repo_owner.hash(&mut hasher);
        self.git_state.repo_name.hash(&mut hasher);
        self.git_state.branch.hash(&mut hasher);
        self.git_state.files.len().hash(&mut hasher);
        for f in &self.git_state.files {
            f.path.hash(&mut hasher);
            f.status.hash(&mut hasher);
            f.additions.hash(&mut hasher);
            f.deletions.hash(&mut hasher);
        }
        hasher.finish()
    }

    /// Compute hash of changes for deduplication
    ///
    /// Uses by_language() which provides deterministic ordering (sorted by language,
    /// then by name/file_path). This ensures consistent hashes even though the
    /// underlying diff parsers use HashMap with non-deterministic iteration order.
    fn compute_changes_hash(&self) -> u64 {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        let mut hasher = DefaultHasher::new();

        // Use cached by_language_slice() for deterministic ordering
        let by_lang = self.diff_summary.by_language_slice();
        by_lang.len().hash(&mut hasher);
        for lang in by_lang {
            lang.language.hash(&mut hasher);
            lang.changes.len().hash(&mut hasher);
            for c in &lang.changes {
                c.name.hash(&mut hasher);
                c.additions.hash(&mut hasher);
                c.deletions.hash(&mut hasher);
                // Note: intentionally not hashing line_number as it can vary
                // between parses without affecting the semantic content
            }
        }
        hasher.finish()
    }

    /// Whether the assistant is showing a question dialog we can read from
    /// the screen (Claude's AskUserQuestion pages, opencode's question card,
    /// Grok's question card, Antigravity's question dialog, or Codex's
    /// question views).
    fn question_screen_open(&self) -> bool {
        matches!(
            self.platform.kind(),
            crate::platforms::PlatformKind::Claude
                | crate::platforms::PlatformKind::Opencode
                | crate::platforms::PlatformKind::Grok
                | crate::platforms::PlatformKind::Antigravity
                | crate::platforms::PlatformKind::Codex
        ) && matches!(
            self.session_stats.active_prompt(),
            Some(crate::platforms::ActivePrompt::Question { .. })
        )
    }

    /// Send prompt event to cloud (for interactive dashboard)
    fn send_cloud_prompt_event(&mut self) {
        if self.cloud_client.is_none() {
            return;
        }
        // A page redraw can briefly contain neither its header nor its rows.
        // Wait for Claude's completed frame before publishing the next page.
        if self.question_screen_open() && self.output_boundary.in_synchronized_update() {
            return;
        }

        let active_prompt = self.session_stats.active_prompt().cloned();

        // Parse permission prompt from screen for permission and exit_plan prompts
        let permission_prompt = match active_prompt.as_ref() {
            Some(crate::platforms::ActivePrompt::Permission { .. })
            | Some(crate::platforms::ActivePrompt::ExitPlan) => {
                // Get current screen content for parsing
                if let Ok(screen_content) = self
                    .capture_manager
                    .update_screen(self.platform_pty.screen())
                {
                    let parsed = crate::parsers::PermissionPrompt::parse(&screen_content);

                    // Debug logging for exit plan mode
                    #[cfg(debug_assertions)]
                    if matches!(
                        active_prompt.as_ref(),
                        Some(crate::platforms::ActivePrompt::ExitPlan)
                    ) && self.capture_manager.is_enabled()
                    {
                        let debug_path = self.capture_manager.capture_dir().join("parse_debug.txt");
                        let valid = parsed.as_ref().map(|p| p.is_valid()).unwrap_or(false);
                        let debug_info = format!(
                            "=== Parse Debug (ExitPlan) ===\n\
                             Timestamp: {:?}\n\
                             Screen content length: {} bytes\n\n\
                             --- Screen content (ANSI stripped) ---\n{}\n\n\
                             --- Parse result ---\n{:?}\n\n\
                             --- is_valid() ---\n{}\n",
                            std::time::SystemTime::now(),
                            screen_content.len(),
                            crate::parsers::strip_ansi_for_debug(&screen_content),
                            parsed,
                            valid
                        );
                        let _ = std::fs::write(&debug_path, debug_info);
                    }

                    parsed.filter(|p| p.is_valid())
                } else {
                    None
                }
            }
            _ => None,
        };

        // For exit plan prompts, track option count and only send if changed
        // This handles the timing issue where screen isn't ready when hook fires
        if matches!(
            active_prompt.as_ref(),
            Some(crate::platforms::ActivePrompt::ExitPlan)
        ) {
            let new_option_count = permission_prompt
                .as_ref()
                .map(|p| p.options.len())
                .unwrap_or(0);

            // If parse failed (0 options) and we haven't exhausted retries, don't send
            // the fallback yet - give the screen time to render
            if new_option_count == 0 && self.last_exit_plan_retry_count < 30 {
                return;
            }

            // Skip if option count hasn't changed (avoid duplicate sends)
            if new_option_count == self.last_exit_plan_option_count && new_option_count > 0 {
                return;
            }

            self.last_exit_plan_option_count = new_option_count;
        }

        // Read the question page from the screen so the dashboard can
        // mirror it. Read the terminal directly: with --no-capture the
        // capture manager returns nothing.
        let raw_question_screen = if self.question_screen_open() {
            Some(screen_to_string(self.platform_pty.screen()))
        } else {
            None
        };
        let mut question_screen = raw_question_screen
            .as_deref()
            .and_then(crate::parsers::QuestionScreen::parse);
        let transient_antigravity_blank = self.platform.kind() == PlatformKind::Antigravity
            && question_screen.is_none()
            && self.last_question_screen.is_some()
            && raw_question_screen.as_deref().is_some_and(|s| {
                crate::parsers::strip_ansi_for_debug(s).trim().is_empty()
            });
        if transient_antigravity_blank {
            question_screen = self.last_question_screen.clone();
        }
        self.last_question_screen = question_screen.clone();

        // Claude never redraws a row above the screen, so add the ticks we
        // followed there by their keys.
        let claude_questions = match active_prompt.as_ref() {
            Some(crate::platforms::ActivePrompt::Question { questions })
                if self.platform.kind() == crate::platforms::PlatformKind::Claude =>
            {
                questions.as_slice()
            }
            _ => &[],
        };
        self.hidden_ticks
            .see(claude_questions, question_screen.as_ref());
        if let Some(screen) = question_screen.as_mut() {
            self.hidden_ticks.fill(screen);
        }

        let codex_questions = match active_prompt.as_ref() {
            Some(crate::platforms::ActivePrompt::Question { questions })
                if self.platform.kind() == crate::platforms::PlatformKind::Codex =>
            {
                questions.as_slice()
            }
            _ => &[],
        };
        let codex_unanswered = if self.platform.kind() == PlatformKind::Codex {
            raw_question_screen
                .as_deref()
                .and_then(crate::parsers::question_prompt::codex_sync_unanswered)
        } else {
            None
        };
        self.last_codex_unanswered = codex_unanswered;
        self.codex_sync_answers
            .see(codex_questions, question_screen.as_ref(), codex_unanswered);
        if let Some(screen) = question_screen.as_mut() {
            self.codex_sync_answers.fill(codex_questions, screen);
        }

        let question_ui = if transient_antigravity_blank {
            self.last_question_ui
        } else {
            raw_question_screen
                .as_deref()
                .and_then(|screen| question_ui_for_screen(self.platform.kind(), screen))
        };
        self.last_question_ui = question_ui;

        // Build and send the event
        let event = SessionEventBuilder::prompt(
            active_prompt.as_ref(),
            permission_prompt.as_ref(),
            question_screen.as_ref(),
            question_ui,
        );

        // Debug builds keep the last prompt event on disk so a question
        // page can be checked without a dashboard. Without capture there is
        // no session directory to write to.
        #[cfg(debug_assertions)]
        if self.capture_manager.is_enabled() {
            if let Ok(json) = serde_json::to_string_pretty(&event) {
                let debug_path = self.capture_manager.capture_dir().join("prompt_debug.json");
                let _ = std::fs::write(&debug_path, json);
            }
        }
        if let Some(ref mut client) = self.cloud_client {
            client.send_event(event);
        }

        // Reset exit plan counters when leaving exit plan state
        if !matches!(
            active_prompt.as_ref(),
            Some(crate::platforms::ActivePrompt::ExitPlan)
        ) {
            self.last_exit_plan_option_count = 0;
            self.last_exit_plan_retry_count = 0;
        }

        // Track whether we sent a prompt (for clearing later)
        self.last_cloud_prompt_sent = active_prompt.is_some();
        self.last_cloud_active_prompt = active_prompt;
    }

    /// Send full scrollback and screen to cloud after (re)connection
    fn maybe_send_initial_scrollback(&mut self) {
        if let Some(ref mut client) = self.cloud_client {
            if client.take_just_connected() {
                // Reset git/changes hashes to force resend on next refresh
                self.last_cloud_git_hash = None;
                self.last_cloud_changes_hash = None;
                self.last_cloud_flow = None;

                // Reset viewer state so first heartbeat triggers a screen send
                // (in case viewers were already active before disconnect)
                self.cloud_viewers_active = false;

                // Send full scrollback history for initial sync
                if let Some(content) = self.capture_manager.get_full_scrollback() {
                    let event = SessionEventBuilder::scrollback_history(content);
                    client.send_event(event);
                }

                // Send current screen immediately (don't wait for viewer heartbeat)
                if let Ok(contents) = self
                    .capture_manager
                    .update_screen(self.platform_pty.screen())
                {
                    self.send_cloud_screen_event(contents);
                }

                // Resend the state on every (re)connection. Events written
                // while the socket was dropping are lost, so the cloud may
                // still hold the state from before the disconnect.
                self.last_cloud_state = None;
                let state = self.session_stats.effective_state();
                self.send_cloud_state_event(state);
                if matches!(state, SessionState::Question | SessionState::Permission) {
                    self.send_cloud_prompt_event();
                }
            }
        }
    }

    /// Check for answers and key commands from cloud and inject into PTY
    fn check_cloud_commands(&mut self) -> Result<()> {
        let platform_kind = self.platform.kind();
        let ghostty_window_id = self.mirror_publisher.ghostty_window_id();
        use crate::parsers::CodexQuestionPrompt;
        // Codex keeps async questions under the composer until Shift+Left
        // opens them. A remote answer to one opens them first. Codex's
        // question views pick an option with its digit key.
        let codex_question = self.codex_question_prompt;
        let picks_by_digit = matches!(
            codex_question,
            Some(
                CodexQuestionPrompt::Question
                    | CodexQuestionPrompt::AsyncQuestion
                    | CodexQuestionPrompt::QuestionsWaiting
                    | CodexQuestionPrompt::Update
            )
        );
        let picks_by_digit = picks_by_digit || (platform_kind == PlatformKind::Antigravity && matches!(self.session_stats.effective_state(), SessionState::Question | SessionState::Permission));
        let mut questions_waiting = codex_question == Some(CodexQuestionPrompt::QuestionsWaiting);
        let mut hidden_tick_changed = false;
        let mut codex_update_changed = false;
        let open_questions = |pty: &mut PlatformPty, waiting: &mut bool| -> Result<()> {
            if std::mem::take(waiting) {
                pty.write(escape::key::SHIFT_LEFT)?;
                std::thread::sleep(CODEX_QUESTIONS_OPEN_DELAY);
            }
            Ok(())
        };
        let note_codex_bytes = |tracker: &mut CodexUpdateTracker,
                                pty: &PlatformPty,
                                bytes: &[u8],
                                changed: &mut bool| {
            if platform_kind != PlatformKind::Codex {
                return;
            }
            if tracker.phase == CodexUpdatePhase::Idle {
                let screen = screen_to_string(pty.screen());
                tracker.see_screen(&screen, codex_update_cursor_row(&screen));
            }
            *changed |= tracker.note_input_bytes(bytes);
        };
        if let Some(ref mut client) = self.cloud_client {
            while let Some((task_id, text)) = client.try_recv_conductor() {
                let mut attempted = false;
                let result = (|| -> Result<()> {
                    anyhow::ensure!(
                        uuid::Uuid::parse_str(&task_id).is_ok()
                            && text.len() <= 64000
                            && !text.chars().any(|c| c.is_control() && c != '\n'),
                        "Invalid Conductor task or terminal control characters"
                    );
                    anyhow::ensure!(
                        self.codex_question_prompt.is_none(),
                        "Answer the open question before sending a follow-up"
                    );
                    let submit = crate::conductor::followup_key(
                        platform_kind,
                        self.session_stats.effective_state(),
                        self.platform_pty.screen(),
                    )?;
                    let directory = crate::cloud::CloudEndpoints::load()?
                        .state_dir()
                        .join("conductor/delivered");
                    std::fs::create_dir_all(&directory)?;
                    // Reserve before writing bytes. A crash in between remains uncertain, never replayed.
                    attempted = true;
                    std::fs::OpenOptions::new().write(true).create_new(true).open(directory.join(&task_id))
                        .context("This task was already delivered or its delivery record could not be saved")?;
                    // Both supported CLIs need a paste boundary for a long,
                    // multiline task. Raw keystrokes can lose Claude's prefix.
                    self.platform_pty.write(&[
                        escape::BRACKETED_PASTE_START,
                        text.as_bytes(),
                        escape::BRACKETED_PASTE_END,
                    ].concat())?;
                    std::thread::sleep(REMOTE_ANSWER_SUBMIT_DELAY);
                    self.platform_pty.write(&[submit])?;
                    Ok(())
                })();
                match result {
                    Ok(()) => crate::conductor::report_background(task_id, "delivered", "Follow-up submitted without interrupting the current turn. Waiting for the assistant to start it.".into()),
                    Err(error) => crate::conductor::report_background(task_id, if attempted { "delivery_unknown" } else { "failed" }, error.to_string()),
                }
            }
            // Handle incoming text answers
            while let Some(answer) = client.try_recv_answer() {
                if let Some(digit) = option_digit(&answer).filter(|_| picks_by_digit) {
                    self.platform.note_user_input();
                    open_questions(&mut self.platform_pty, &mut questions_waiting)?;
                    self.platform_pty.write(&[digit])?;
                    self.codex_sync_answers.key(&[digit]);
                    note_codex_bytes(
                        &mut self.codex_update,
                        &self.platform_pty,
                        &[digit],
                        &mut codex_update_changed,
                    );
                    continue;
                }
                let bytes = encode_remote_answer(&answer, platform_kind);
                if bytes.is_empty() {
                    continue;
                }
                self.platform.note_user_input();
                self.platform_pty.write(&bytes)?;
                note_codex_bytes(
                    &mut self.codex_update,
                    &self.platform_pty,
                    &bytes,
                    &mut codex_update_changed,
                );
                std::thread::sleep(REMOTE_ANSWER_SUBMIT_DELAY);
                self.platform_pty.write(&[escape::key::CR])?;
                note_codex_bytes(
                    &mut self.codex_update,
                    &self.platform_pty,
                    &[escape::key::CR],
                    &mut codex_update_changed,
                );
            }

            // Handle incoming key commands
            while let Some(key) = client.try_recv_key() {
                self.platform.note_user_input();
                if let Some(bytes) = cloud_key_bytes(&key) {
                    self.platform_pty.write(bytes)?;
                    note_codex_bytes(
                        &mut self.codex_update,
                        &self.platform_pty,
                        bytes,
                        &mut codex_update_changed,
                    );
                }
            }

            // Handle incoming spawn requests
            while let Some(spawn_req) = client.try_recv_spawn() {
                if let Err(error) = crate::terminal_spawner::spawn_terminal_detached(
                    &spawn_req.cwd,
                    spawn_req.platform.as_deref(),
                    ghostty_window_id,
                ) {
                    eprintln!("Failed to spawn terminal: {error}");
                }
            }

            // Handle incoming AI topline history updates from the cloud
            let mut topline_changed = false;
            while let Some(history) = client.try_recv_topline_history() {
                if self.topline_history != history {
                    self.topline_history = history;
                    topline_changed = true;
                }
            }
            if topline_changed {
                self.last_status_bar_hash = None;
            }

            // Handle incoming key sequences (for Tab instructions)
            while let Some(mut steps) = client.try_recv_key_sequence() {
                self.platform.note_user_input();
                if questions_waiting && answers_question(&steps) {
                    open_questions(&mut self.platform_pty, &mut questions_waiting)?;
                    steps = codex_waiting_question_steps(steps);
                }
                for step in steps {
                    match step {
                        crate::cloud::KeyStep::Key { key } => {
                            let Some(bytes) = cloud_key_bytes(&key) else {
                                continue;
                            };
                            self.platform_pty.write(bytes)?;
                            self.codex_sync_answers.key(bytes);
                            note_codex_bytes(
                                &mut self.codex_update,
                                &self.platform_pty,
                                bytes,
                                &mut codex_update_changed,
                            );
                        }
                        crate::cloud::KeyStep::Text { text } => {
                            self.platform_pty.write(text.as_bytes())?;
                            self.codex_sync_answers.key(text.as_bytes());
                            hidden_tick_changed |= self.hidden_ticks.key(text.as_bytes());
                            note_codex_bytes(
                                &mut self.codex_update,
                                &self.platform_pty,
                                text.as_bytes(),
                                &mut codex_update_changed,
                            );
                        }
                        crate::cloud::KeyStep::Delay { ms } => {
                            std::thread::sleep(std::time::Duration::from_millis(ms as u64));
                        }
                    }
                    // Small delay between steps to ensure terminal processes them
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
            }
        }
        if codex_update_changed {
            self.sync_codex_update_state();
        }
        // The screen will not change for a tick above it, so report it here.
        if hidden_tick_changed {
            self.send_cloud_prompt_event();
        }
        // Another Shift+Left before the next capture would skip a question.
        if codex_question == Some(CodexQuestionPrompt::QuestionsWaiting) && !questions_waiting {
            self.codex_question_prompt = Some(CodexQuestionPrompt::AsyncQuestion);
        }
        Ok(())
    }

    // ========================================
    // Pairing Methods
    // ========================================

    /// Poll pairing status periodically (non-blocking)
    fn maybe_poll_pairing(&mut self) {
        // Only poll if we have a pairing token and no linked devices
        if self.pairing_state.has_linked_devices || self.pairing_state.pairing_token.is_none() {
            return;
        }

        // Clear expired toast
        self.pairing_state.maybe_clear_toast();

        // Check for pending poll result
        if let Some(ref rx) = self.pending_pairing_poll {
            match rx.try_recv() {
                Ok(Ok(response)) => {
                    if response.paired {
                        // Pairing complete!
                        let device_name =
                            response.mobile_name.unwrap_or_else(|| "device".to_string());
                        self.pairing_state.set_just_paired(device_name);
                    } else if response.expired {
                        // Token expired - need to regenerate
                        // This will be handled on next poll cycle
                        self.pairing_state.pairing_token = None;
                        self.pairing_state.pairing_code = None;
                    }
                    self.pending_pairing_poll = None;
                }
                Ok(Err(_)) => {
                    // Poll failed - ignore and retry
                    self.pending_pairing_poll = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    // Still polling
                    return;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.pending_pairing_poll = None;
                }
            }
        }

        // Poll every 2 seconds
        if self.last_pairing_poll.elapsed() < Duration::from_secs(2) {
            return;
        }
        self.last_pairing_poll = Instant::now();

        // Start async poll
        let Some(ref token) = self.pairing_state.pairing_token else {
            return;
        };
        let Some(ref client) = self.cloud_client else {
            return;
        };

        // Clone what we need for the async task
        let token = token.clone();
        let http = client.http_client().clone();
        let api_url = client.api_url().to_string();
        let device = client.device().clone();

        let (tx, rx) = std::sync::mpsc::channel();
        self.pending_pairing_poll = Some(rx);

        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();

            let result = rt.block_on(async {
                let url = format!("{}/pairing/{}/status", api_url, token);
                let headers =
                    device.auth_headers("GET", &format!("/api/pairing/{}/status", token))?;

                let mut req = http.get(&url);
                for (key, value) in headers {
                    req = req.header(&key, &value);
                }

                let response = req.send().await?;
                if !response.status().is_success() {
                    anyhow::bail!("Poll failed");
                }

                let data: PairingStatusResponse = response.json().await?;
                Ok(data)
            });

            let _ = tx.send(result);
        });
    }
}

/// Listens for OS termination signals (SIGTERM/SIGHUP/SIGINT on Unix). The
/// `recv()` future resolves when any one of them arrives, so the main loop can
/// exit through the normal cleanup path. On non-Unix targets `recv()` is a
/// future that never resolves — termination handling is best-effort.
struct TermSignals {
    #[cfg(unix)]
    term: tokio::signal::unix::Signal,
    #[cfg(unix)]
    hup: tokio::signal::unix::Signal,
    #[cfg(unix)]
    int: tokio::signal::unix::Signal,
}

impl TermSignals {
    fn new() -> Result<Self> {
        #[cfg(unix)]
        {
            use tokio::signal::unix::{signal, SignalKind};
            Ok(Self {
                term: signal(SignalKind::terminate())?,
                hup: signal(SignalKind::hangup())?,
                int: signal(SignalKind::interrupt())?,
            })
        }
        #[cfg(not(unix))]
        {
            Ok(Self {})
        }
    }

    async fn recv(&mut self) {
        #[cfg(unix)]
        {
            tokio::select! {
                _ = self.term.recv() => {}
                _ = self.hup.recv() => {}
                _ = self.int.recv() => {}
            }
        }
        #[cfg(not(unix))]
        {
            std::future::pending::<()>().await;
        }
    }
}

/// Save Flow settings. The scene choice stays in this session.
/// A config that doesn't parse is left alone.
fn save_flow_preferences(
    preferences: &crate::config::FlowPreferences,
) -> Result<crate::config::FlowPreferences> {
    let mut config = Config::load()?;
    config.flow = FlowColumn::normalize_preferences(preferences.clone());
    config.save()?;
    Ok(config.flow)
}

/// Save rotatable status-bar module preferences (`[modules]` in config.toml).
fn save_module_preferences(preferences: &ModulePreferences) -> Result<ModulePreferences> {
    let mut config = Config::load()?;
    config.modules = preferences.clone();
    config.save()?;
    Ok(config.modules)
}

/// Alias a session path under one of the session's other identifiers, so a
/// session can be found by whichever ID the user happens to have — the crabigator
/// ID, the assistant's conversation UUID, or the cloud/streaming ID. Best effort:
/// an existing link (or a same-name target) is left alone.
#[cfg(unix)]
fn symlink_session_alias(target: &str, link: &str) {
    if target != link {
        let _ = std::os::unix::fs::symlink(target, link);
    }
}

fn screen_waits_for_input(platform: PlatformKind, screen: &str) -> bool {
    // Antigravity shows the shortcut during normal work. Codex can quote it
    // in streamed text and diffs. Both report permissions separately, and
    // Codex's terminal-only question menus have their own parser.
    if matches!(platform, PlatformKind::Antigravity | PlatformKind::Codex) {
        return false;
    }
    let has_esc_cancel = |s: &str| s.contains("Esc to cancel") || s.contains("esc to cancel");
    if let Some(prompt_pos) = screen.rfind('❯') {
        has_esc_cancel(&screen[prompt_pos..])
    } else {
        screen.lines().rev().take(10).any(has_esc_cancel)
    }
}

fn session_state_label(state: SessionState) -> &'static str {
    match state {
        SessionState::Ready => "ready",
        SessionState::Thinking => "thinking",
        SessionState::Permission => "permission",
        SessionState::Question => "question",
        SessionState::Complete => "complete",
        SessionState::Interrupted => "interrupted",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codex_does_not_turn_quoted_shortcuts_into_permissions() {
        let output = "• The terminal displays “esc to cancel” while working.\n› Ask Codex anything";
        assert!(!screen_waits_for_input(PlatformKind::Codex, output));
    }

    #[test]
    fn antigravity_cancel_footer_is_not_a_permission_request() {
        let running = "⣾ 1/3 steps · Running command...\n>\nesc to cancelauto · Gemini Neon · xhigh";
        assert!(!screen_waits_for_input(PlatformKind::Antigravity, running));
        assert!(screen_waits_for_input(
            PlatformKind::Claude,
            "❯ 1. Yes\n  2. No\nEsc to cancel"
        ));
        assert!(!screen_waits_for_input(
            PlatformKind::Claude,
            "Esc to cancel\n❯ new prompt"
        ));
    }

    #[test]
    fn alert_once_per_question_including_replacements() {
        use crate::platforms::{ActivePrompt, Question};
        let prompt = |text: &str| ActivePrompt::Question {
            questions: vec![Question {
                question: text.into(),
                ..Default::default()
            }],
        };
        let mut alert = QuestionAlert::default();
        let first = prompt("Which folder?");
        assert!(!alert.update(SessionState::Permission, None));
        assert!(alert.update(SessionState::Question, None));
        assert!(!alert.update(SessionState::Question, Some(&first)));
        assert!(!alert.update(SessionState::Question, Some(&first)));
        assert!(alert.update(SessionState::Question, Some(&prompt("Which assistant?"))));
        assert!(!alert.update(SessionState::Thinking, None));
        assert!(alert.update(SessionState::Question, Some(&first)));
    }

    #[test]
    fn remote_answer_keeps_a_single_line() {
        assert_eq!(
            encode_remote_answer("hello", PlatformKind::Claude),
            b"\x1b[200~hello\x1b[201~"
        );
        assert_eq!(encode_remote_answer("hello", PlatformKind::Grok), b"hello");
    }

    #[test]
    fn remote_answer_turns_newlines_into_prompt_newlines() {
        assert_eq!(
            encode_remote_answer("hello\nworld", PlatformKind::Claude),
            b"\x1b[200~hello\nworld\x1b[201~"
        );
        assert_eq!(
            encode_remote_answer("hello\nworld", PlatformKind::Grok),
            b"hello\x1b\rworld"
        );
    }

    #[test]
    fn remote_answer_normalizes_line_endings_and_trims_the_tail() {
        assert_eq!(
            encode_remote_answer("hello\r\nworld\n", PlatformKind::Codex),
            b"\x1b[200~hello\nworld\x1b[201~"
        );
        assert!(encode_remote_answer("  \n", PlatformKind::Opencode).is_empty());
    }

    #[test]
    fn remote_claude_answer_preserves_menu_keys() {
        for text in ["1", "2", "9", "y", "n"] {
            assert_eq!(
                encode_remote_answer(text, PlatformKind::Claude),
                text.as_bytes()
            );
        }
    }

    #[test]
    fn remote_claude_answer_pastes_the_whole_long_transcript() {
        // Cross several input-read boundaries, including with multibyte text.
        let text = format!("Beginning: {}\nEnd.", "voice café 🦀 ".repeat(1000));
        let encoded = encode_remote_answer(&text, PlatformKind::Claude);
        assert!(encoded.starts_with(escape::BRACKETED_PASTE_START));
        assert!(encoded.ends_with(escape::BRACKETED_PASTE_END));
        assert_eq!(
            &encoded[escape::BRACKETED_PASTE_START.len()
                ..encoded.len() - escape::BRACKETED_PASTE_END.len()],
            text.as_bytes()
        );
    }

    #[test]
    fn cloud_key_bytes_sends_option_up_as_xterm_alt_up() {
        assert_eq!(cloud_key_bytes("option_up"), Some(&b"\x1b[1;3A"[..]));
        assert_eq!(cloud_key_bytes("alt_up"), Some(&b"\x1b[1;3A"[..]));
        assert_eq!(cloud_key_bytes("up"), Some(&b"\x1b[A"[..]));
        assert_eq!(cloud_key_bytes("shift_left"), Some(&b"\x1b[1;2D"[..]));
        assert_eq!(cloud_key_bytes("not_a_key"), None);
    }

    fn key(name: &str) -> KeyStep {
        KeyStep::Key {
            key: name.to_string(),
        }
    }

    fn text(value: &str) -> KeyStep {
        KeyStep::Text {
            text: value.to_string(),
        }
    }

    fn step_names(steps: &[KeyStep]) -> Vec<String> {
        steps
            .iter()
            .map(|step| match step {
                KeyStep::Key { key } => format!("key:{key}"),
                KeyStep::Text { text } => format!("text:{text}"),
                KeyStep::Delay { ms } => format!("delay:{ms}"),
            })
            .collect()
    }

    /// Codex reopens its async questions on the last cursor row and wraps
    /// its arrows, so a panel's moves from row 1 become the row's digit.
    #[test]
    fn answers_waiting_codex_questions_by_row_digit() {
        let pick_third = codex_waiting_question_steps(vec![key("down"), key("down"), key("enter")]);
        assert_eq!(step_names(&pick_third), ["text:3"]);
        assert_eq!(
            step_names(&codex_waiting_question_steps(vec![key("enter")])),
            ["text:1"]
        );

        // The dashboard's typed answer: down to the Other row, then type.
        let other = codex_waiting_question_steps(vec![
            key("down"),
            key("down"),
            key("down"),
            text("extra large"),
            key("enter"),
        ]);
        assert_eq!(
            step_names(&other),
            ["text:4", "text:extra large", "key:enter"]
        );

        // The phone app already sends the Other row's digit.
        let phone = vec![text("4"), text("extra large"), key("enter")];
        assert_eq!(
            step_names(&codex_waiting_question_steps(phone.clone())),
            step_names(&phone)
        );
    }

    #[test]
    fn tells_question_answers_from_typing() {
        assert!(answers_question(&[key("enter")]));
        assert!(answers_question(&[
            text("4"),
            text("extra large"),
            key("enter")
        ]));
        // Terminal keyboards and the PR board send one keystroke at a time.
        assert!(!answers_question(&[text("2")]));
        assert!(!answers_question(&[text("\x1b[1;2D")]));
    }

    #[test]
    fn reads_bare_option_numbers_for_codex() {
        assert_eq!(option_digit(" 2\n"), Some(b'2'));
        assert_eq!(option_digit("0"), None);
        assert_eq!(option_digit("12"), None);
        assert_eq!(option_digit("2 more things"), None);
    }

    #[test]
    fn codex_update_tracker_follows_local_and_remote_choices() {
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let update_screen = "\
  Update available · 0.176.0 → 0.177.1
  Release notes: https://github.com/openai/codex/releases/latest

› 1. Update now (runs `sh -c 's=$(curl -fsSL https://chatgpt.com/codex/install.sh) && CODEX_NON_INTERACTIVE=1 eval
     \"$s\"'`)
  2. Skip
  3. Skip until next version

  enter continue · esc skip
";
        let composer_screen = "\
  >_ OpenAI Codex (v0.176.0)
› Ask Codex to do anything
  ← for agents · ? for shortcuts
";

        assert_eq!(
            question_ui_for_screen(PlatformKind::Codex, update_screen),
            Some("codex_update")
        );

        // Local Enter on option 1 starts updating.
        let mut tracker = CodexUpdateTracker::default();
        tracker.see_screen(update_screen, codex_update_cursor_row(update_screen));
        assert!(!tracker.is_updating());
        assert!(tracker.note_key_event(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)));
        assert!(tracker.is_updating());

        // Down then Enter selects Skip and never triggers a respawn.
        let mut skipped = CodexUpdateTracker::default();
        skipped.see_screen(update_screen, codex_update_cursor_row(update_screen));
        assert!(!skipped.note_key_event(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE)));
        assert!(!skipped.note_key_event(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)));
        assert!(!skipped.is_updating());

        // Remote digit "1" starts updating, while CSI Down + Enter selects Skip.
        let mut remote_update = CodexUpdateTracker::default();
        remote_update.see_screen(update_screen, Some(1));
        assert!(remote_update.note_input_bytes(b"1"));
        assert!(remote_update.is_updating());

        let mut remote_skip = CodexUpdateTracker::default();
        remote_skip.see_screen(update_screen, Some(1));
        assert!(!remote_skip.note_input_bytes(b"\x1b[B\r"));
        assert!(!remote_skip.is_updating());

        // If the prompt clears without a tracked keystroke, updater output still latches.
        let mut fallback = CodexUpdateTracker::default();
        fallback.see_screen(update_screen, Some(1));
        fallback.see_screen("", None);
        assert!(!fallback.is_updating());
        fallback.see_drained_output(
            "Updating Codex via `npm install -g @openai/codex`...",
            b"\n\xf0\x9f\x8e\x89 Update ran successfully! Please restart Codex.\n",
        );
        assert!(fallback.is_updating());

        // Returning to the normal composer clears Updating, and a normal session
        // that never showed the update prompt never latches on update strings.
        fallback.see_screen(composer_screen, None);
        assert!(!fallback.is_updating());

        let mut normal = CodexUpdateTracker::default();
        normal.see_screen(
            "Updating Codex via `sh -c '...'`\n🎉 Update ran successfully! Please restart Codex.\n",
            None,
        );
        assert!(!normal.is_updating());
    }
}
