//! Platform abstraction layer
//!
//! Defines a common interface for Claude Code, Codex CLI, opencode, and Grok.

pub mod antigravity;
pub mod claude_code;
pub mod codex_cli;
pub mod grok;
pub mod opencode;

use std::collections::HashMap;

use anyhow::Result;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlatformKind {
    #[default]
    Claude,
    Codex,
    Opencode,
    Grok,
    Antigravity,
}

impl PlatformKind {
    pub fn parse(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "claude" | "claude-code" | "claude_code" => Some(Self::Claude),
            "codex" | "codecs" | "openai" => Some(Self::Codex),
            "opencode" | "open-code" | "open_code" => Some(Self::Opencode),
            "grok" | "grok-build" | "grok_build" | "xai" => Some(Self::Grok),
            "antigravity" | "anti-gravity" | "agy" | "gemini" => Some(Self::Antigravity),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Opencode => "opencode",
            Self::Grok => "grok",
            Self::Antigravity => "antigravity",
        }
    }

    pub fn command(self) -> &'static str {
        match self {
            Self::Antigravity => "agy",
            _ => self.as_str(),
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Claude => "Claude",
            Self::Codex => "Codex",
            Self::Opencode => "opencode",
            Self::Grok => "Grok",
            Self::Antigravity => "Antigravity",
        }
    }
}

/// Session state - common states across supported assistants
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionState {
    /// Initial state - nothing has happened yet (default on startup)
    #[default]
    Ready,
    /// The assistant is actively processing/generating
    Thinking,
    /// The main assistant has replied, but child work is still running.
    WaitingOnTasks,
    /// The assistant is waiting for permission approval
    Permission,
    /// The assistant asked a question and is waiting for response
    Question,
    /// The assistant finished responding
    Complete,
    /// The user interrupted the assistant (ESC/Ctrl+C during thinking)
    Interrupted,
}

impl SessionState {
    pub fn is_working(self) -> bool {
        matches!(self, Self::Thinking | Self::WaitingOnTasks)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Thinking => "thinking",
            Self::WaitingOnTasks => "waiting_on_tasks",
            Self::Permission => "permission",
            Self::Question => "question",
            Self::Complete => "complete",
            Self::Interrupted => "interrupted",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Ready => "Ready",
            Self::Thinking => "Thinking",
            Self::WaitingOnTasks => "Waiting on tasks",
            Self::Permission => "Permission",
            Self::Question => "Question",
            Self::Complete => "Complete",
            Self::Interrupted => "Interrupted",
        }
    }
}

/// Claude Code operating mode (cycles via Shift+Tab)
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClaudeMode {
    /// Normal mode - no special indicators
    #[default]
    Normal,
    /// Auto-accept mode - shows "accept edits" indicator
    AutoAccept,
    /// Plan mode - shows "plan mode" indicator
    Plan,
}

impl ClaudeMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::AutoAccept => "auto_accept",
            Self::Plan => "plan",
        }
    }
}

/// An option in an AskUserQuestion prompt
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct QuestionOption {
    /// Display label for the option
    pub label: String,
    /// Optional description of what this option does
    #[serde(default)]
    pub description: Option<String>,
    /// ASCII preview shown beside the choices. These pages select with Enter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<String>,
}

/// A single question in an AskUserQuestion prompt
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Question {
    /// The question text
    pub question: String,
    /// Short header/label for the question
    #[serde(default)]
    pub header: Option<String>,
    /// Available options to choose from
    #[serde(default)]
    pub options: Vec<QuestionOption>,
    /// Whether multiple options can be selected
    #[serde(default, rename = "multiSelect")]
    pub multi_select: bool,
    /// Whether a typed answer is possible. `None` means yes. Codex's
    /// `request_user_input` has no typed answer, only notes on a row.
    #[serde(
        default,
        rename = "allowsOther",
        skip_serializing_if = "Option::is_none"
    )]
    pub allows_other: Option<bool>,
}

/// Active prompt awaiting user response
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ActivePrompt {
    /// AskUserQuestion prompt with structured options
    Question { questions: Vec<Question> },
    /// Permission request for a tool
    Permission {
        tool_name: String,
        #[serde(default)]
        tool_input: Option<serde_json::Value>,
    },
    /// ExitPlanMode prompt (plan approval)
    ExitPlan,
}

/// A single hook event entry for debugging
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct HookEvent {
    /// Unix timestamp when event occurred
    pub ts: f64,
    /// Event name (e.g., "PermissionRequest", "PostToolUse")
    pub event: String,
    /// State before the event was processed
    #[serde(default)]
    pub state_before: String,
    /// Additional event-specific details
    #[serde(default)]
    pub details: Option<HashMap<String, serde_json::Value>>,
}

/// Permission suggestion from Claude Code
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PermissionSuggestion {
    #[serde(rename = "type")]
    pub suggestion_type: String,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub rules: Option<Vec<serde_json::Value>>,
    #[serde(default)]
    pub behavior: Option<String>,
    #[serde(default)]
    pub destination: Option<String>,
}

/// Permission request details
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PermissionDetails {
    pub tool: String,
    #[serde(default)]
    pub input: serde_json::Value,
    #[serde(default)]
    pub suggestions: Vec<PermissionSuggestion>,
}

/// One native child agent's current activity for Flow companions.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlatformAgent {
    pub id: String,
    pub state: PlatformAgentState,
    pub ok: bool,
    pub kind: String,
    pub task: String,
    pub ms: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlatformAgentState {
    Working,
    Idle,
    Waiting,
    Done,
}

/// How full the assistant's context window is, as the assistant reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ContextUsage {
    /// Tokens in the context window after the latest model request.
    pub used: u64,
    /// The context window's size for the current model.
    pub limit: u64,
}

impl ContextUsage {
    /// Usage when the assistant reported a window; `None` without one.
    pub fn new(used: u64, limit: u64) -> Option<Self> {
        (limit > 0).then_some(Self { used, limit })
    }

    /// Percent of the window in use, rounded (above 100 if it overflows).
    pub fn percent(&self) -> u64 {
        (self.used.saturating_mul(100) + self.limit / 2) / self.limit
    }

    /// `186k / 1M · 19%`
    pub fn label(&self) -> String {
        format!(
            "{} / {} · {}%",
            format_tokens(self.used),
            format_tokens(self.limit),
            self.percent()
        )
    }

    /// `186k/1M 19%`, for narrow columns.
    pub fn short_label(&self) -> String {
        format!(
            "{}/{} {}%",
            format_tokens(self.used),
            format_tokens(self.limit),
            self.percent()
        )
    }
}

/// A token count in a few characters: `512`, `9.5k`, `186k`, `1M`, `1.5M`.
pub fn format_tokens(tokens: u64) -> String {
    fn one_decimal(value: f64, unit: &str) -> String {
        let text = format!("{value:.1}");
        format!("{}{unit}", text.strip_suffix(".0").unwrap_or(&text))
    }
    if tokens < 1_000 {
        return tokens.to_string();
    }
    if tokens < 9_950 {
        return one_decimal(tokens as f64 / 1_000.0, "k");
    }
    let thousands = (tokens as f64 / 1_000.0).round();
    if thousands < 1_000.0 {
        return format!("{thousands}k");
    }
    one_decimal(tokens as f64 / 1_000_000.0, "M")
}

/// Statistics collected from a platform's hook system
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PlatformStats {
    /// Number of user prompts submitted
    #[serde(default)]
    pub prompts: u32,
    /// Number of assistant responses completed
    #[serde(alias = "messages")]
    pub completions: u32,
    /// Number of subagent task completions
    pub subagent_messages: u32,
    /// Native child agents, in the order their current runs started.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flow_agents: Vec<PlatformAgent>,
    /// Number of context compressions
    pub compressions: u32,
    /// How full the context window is, when the assistant reports it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<ContextUsage>,
    /// Rate limits, spend, token breakdown, and last API timestamp for the Usage module.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<crate::usage::SessionUsage>,
    /// Tool usage counts by tool name
    #[serde(default)]
    pub tools: HashMap<String, u32>,
    /// Unix timestamps of tool calls (for sparkline visualization)
    #[serde(default)]
    pub tool_timestamps: Vec<f64>,
    /// Current session state
    #[serde(default)]
    pub state: SessionState,
    /// Claude keeps "thinking" in the shared hook file for older wrappers.
    /// A finished main turn with that state means background agents remain.
    #[serde(default, skip_serializing)]
    pub turn_active: Option<bool>,
    /// Unix timestamp when idle state began (complete/question)
    #[serde(default)]
    pub idle_since: Option<f64>,
    /// Unix timestamp of last update
    pub last_updated: Option<f64>,
    /// Activity times from the transcript, preserved when replaying a resume.
    #[serde(default)]
    pub prompts_changed_at: Option<f64>,
    #[serde(default)]
    pub completions_changed_at: Option<f64>,
    /// Unix timestamp of the currently pending question from the transcript
    /// (Antigravity / Codex), so resuming an already-open question preserves
    /// its real arrival time instead of resetting to `now`.
    #[serde(default, skip_serializing)]
    pub active_question_at: Option<f64>,
    #[serde(default)]
    pub compressions_changed_at: Option<f64>,
    /// Rolling log of hook events for debugging
    #[serde(default)]
    pub event_history: Vec<HookEvent>,
    /// Current Claude Code operating mode (detected from screen)
    #[serde(default)]
    pub mode: ClaudeMode,
    /// Current permission request details (when state is Permission)
    #[serde(default)]
    pub permission: Option<PermissionDetails>,
    /// Model name (e.g., "claude-opus-4-5-20251101")
    #[serde(default)]
    pub model: Option<String>,
    /// Currently active prompt awaiting user response
    #[serde(default)]
    pub active_prompt: Option<ActivePrompt>,
    /// Path to Claude Code transcript JSONL file
    #[serde(default)]
    pub transcript_path: Option<String>,
    /// Native assistant session id used to resume this conversation.
    /// Claude's hook file stores this as `claude_session_id`.
    #[serde(default, alias = "claude_session_id")]
    pub native_session_id: Option<String>,
    /// Native conversation title reported by the platform itself (when the CLI
    /// does not emit an OSC window title, e.g. Antigravity).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_title: Option<String>,
    /// Effective directory of the assistant's latest command. Used locally to
    /// follow Codex workdirs while retaining the launch cwd for log discovery.
    #[serde(default, skip_serializing)]
    pub working_directory: Option<std::path::PathBuf>,
    #[serde(default, skip_serializing)]
    pub working_directory_from_command: bool,
}

impl PlatformStats {
    /// Derive the visible state on a snapshot. The parent stays complete in
    /// the parser so the last child finishing can reveal it without a new event.
    fn with_running_children(mut self, running: bool) -> Self {
        if running && self.state == SessionState::Complete {
            self.state = SessionState::WaitingOnTasks;
            self.idle_since = None;
        }
        self
    }

    /// Get total number of tool calls across all tools
    pub fn total_tool_calls(&self) -> u32 {
        self.tools.values().sum()
    }

    /// Get top N tools by usage count
    #[allow(dead_code)]
    pub fn top_tools(&self, n: usize) -> Vec<(&str, u32)> {
        let mut sorted: Vec<_> = self.tools.iter().map(|(k, v)| (k.as_str(), *v)).collect();
        sorted.sort_by_key(|item| std::cmp::Reverse(item.1));
        sorted.truncate(n);
        sorted
    }
}

/// Trait for platform-specific implementations
pub trait Platform {
    /// Platform identifier
    fn kind(&self) -> PlatformKind;

    /// Command to launch the platform CLI
    fn command(&self) -> &'static str;

    /// Adjust the pass-through CLI arguments for this platform's flag
    /// dialect and prepend any arguments the platform needs to be
    /// observable (default: unchanged).
    fn spawn_args(&self, user_args: Vec<String>) -> Vec<String> {
        user_args
    }

    /// Whether the platform CLI is a full-screen TUI that renders on the
    /// alternate screen. Crabigator strips the buffer switch so the CLI
    /// paints inside the scroll region on the primary buffer (its final
    /// frame survives in scrollback), and answers the CLI's terminal
    /// capability queries, which would otherwise go unanswered and block
    /// its first paint.
    fn uses_alt_screen(&self) -> bool {
        false
    }

    /// Ensure hooks are installed and up-to-date
    fn ensure_hooks_installed(&self) -> Result<()>;

    /// Record that the user sent input to this pane (a keystroke, a paste,
    /// or a remote command injected into the PTY). Platforms that follow the
    /// pane's conversation across in-pane resumes use this to tell a real
    /// resume from a concurrent same-cwd session in another pane: a resume
    /// always starts with input, an idle pane receives none. Default: ignored.
    fn note_user_input(&self) {}

    /// Native OSC title, used to identify automatically reopened conversations.
    fn note_terminal_title(&self, _title: &str) {}

    /// The user skipped this question in the terminal. Codex writes nothing
    /// to its log when ctrl+] skips an async question, but stops showing
    /// it. Default: ignored.
    fn note_question_skipped(&self, _question: &str) {}

    /// Reconcile prompts that the CLI dismisses without a transcript event.
    fn note_terminal_screen(&self, _screen: &str) {}

    /// Reset startup discovery timing after Crabigator respawns the assistant
    /// CLI inside the same session (for example after a Codex self-update).
    fn note_child_restarted(&self) {}

    /// Load current stats from the platform's data source
    fn load_stats(&self, cwd: &str) -> Result<PlatformStats>;

    /// Clean up stats file on exit (default: no-op)
    fn cleanup_stats(&self, _cwd: &str) {}
}

pub fn platform_for(kind: PlatformKind) -> Box<dyn Platform> {
    match kind {
        PlatformKind::Claude => Box::new(claude_code::ClaudeCodePlatform::new()),
        PlatformKind::Codex => Box::new(codex_cli::CodexPlatform::new()),
        PlatformKind::Opencode => Box::new(opencode::OpencodePlatform::new()),
        PlatformKind::Antigravity => Box::new(antigravity::Antigravity::default()),
        PlatformKind::Grok => Box::new(grok::GrokPlatform::new()),
    }
}

/// Expose the wrapped conversation by its native ID alongside the Crabigator ID.
fn link_session_dir(native_id: &str) {
    #[cfg(not(unix))]
    let _ = native_id;
    #[cfg(unix)]
    {
        let Ok(session_id) = std::env::var("CRABIGATOR_SESSION_ID") else {
            return;
        };
        if session_id.is_empty() || native_id.is_empty() {
            return;
        }
        let target = std::path::PathBuf::from(format!("/tmp/crabigator-{session_id}"));
        let link = std::path::PathBuf::from(format!("/tmp/crabigator-{native_id}"));
        if !target.is_dir() || link.exists() {
            return;
        }
        let _ = std::os::unix::fs::symlink(&target, &link);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_counts_read_in_a_few_characters() {
        let cases = [
            (0, "0"),
            (512, "512"),
            (1_000, "1k"),
            (9_500, "9.5k"),
            (9_960, "10k"),
            (186_002, "186k"),
            (258_400, "258k"),
            (999_600, "1M"),
            (1_000_000, "1M"),
            (1_500_000, "1.5M"),
        ];
        for (tokens, text) in cases {
            assert_eq!(format_tokens(tokens), text, "{tokens}");
        }
    }

    #[test]
    fn context_usage_labels_show_tokens_and_percent() {
        let usage = ContextUsage::new(186_002, 1_000_000).unwrap();
        assert_eq!(usage.percent(), 19);
        assert_eq!(usage.label(), "186k / 1M · 19%");
        assert_eq!(usage.short_label(), "186k/1M 19%");
        assert_eq!(ContextUsage::new(5, 0), None);
    }
}
