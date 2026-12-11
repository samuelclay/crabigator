//! Widget state mirroring for external inspection
//!
//! When --profile is enabled, periodically writes widget state to JSON.
//! Another crabigator instance can inspect this state via `crabigator inspect`.

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::Result;
use serde::Serialize;

use crate::git::GitState;
use crate::hooks::SessionStats;
use crate::parsers::{ChangeType, DiffSummary};
use crate::platforms::{ActivePrompt, ContextUsage, PlatformKind};
use crate::pr::SessionPr;
use crate::recap::{RecapState, TurnRecap};
use crate::session_mark::SessionMark;
use crate::slack::SlackThread;
use crate::terminal::ghostty::GhosttyContext;

/// Minimum interval between publishes (1 second)
const PUBLISH_INTERVAL: Duration = Duration::from_secs(1);

/// Mirror state for a single widget
#[derive(Serialize)]
pub struct WidgetMirror<T: Serialize> {
    pub data: T,
    pub rendered: Vec<String>,
}

/// Complete mirrored state
#[derive(Serialize)]
pub struct MirrorState {
    pub session_id: String,
    pub platform: PlatformKind,
    /// Identity chip hashed from `session_id`.
    pub session_mark: SessionMark,
    /// The flow scene this session claimed for its column, so other sessions
    /// claim different ones (absent when the column is off).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flow_scene: Option<String>,
    /// Cloud session id used for streaming — the status bar shows its first 8
    /// characters as "Streaming <id>", and `/tmp/crabigator-<cloud id>` links here.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cloud_session_id: Option<String>,
    /// The assistant transcript this session reads (Claude or Codex JSONL), so a
    /// session found by any of its ids leads straight to its conversation log.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transcript_path: Option<String>,
    /// 'path:<cwd>' when this session runs in a linked git worktree — the
    /// scope its PR dispositions use. Absent otherwise; readers fall back to
    /// 'session:<cloud id>'.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pr_scope: Option<String>,
    pub cwd: String,
    /// Stable live Ghostty surface IDs captured when this session starts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ghostty: Option<GhosttyContext>,
    pub terminal_title: Option<String>,
    /// Unix ms when `terminal_title` last changed in this session.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub terminal_title_changed_at: Option<u64>,
    /// All terminal titles from this session (for history display)
    pub title_history: Vec<String>,
    /// Current recap state (status, latest, line delta).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recap: Option<RecapState>,
    /// Every recap generated this session, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recap_history: Vec<TurnRecap>,
    /// PRs created or updated during this session.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub prs: Vec<SessionPr>,
    /// The most recent Slack permalink the user pasted into a prompt.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slack_origin: Option<String>,
    /// Every Slack permalink pasted during this session.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub slack_threads: Vec<SlackThread>,
    /// Enriched metadata for Slack permalinks attached to tracked PRs (origin
    /// and GitHub comment links), so the PR boards can label them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pr_slack_threads: Vec<SlackThread>,
    pub last_updated: f64,
    pub capture: CaptureMirror,
    pub launch_timing: LaunchTimingMirror,
    pub widgets: MirrorWidgets,
}

/// Launch timing information
#[derive(Serialize, Clone, Default)]
pub struct LaunchTimingMirror {
    /// Time since app started (seconds)
    pub uptime_secs: u64,
    /// Time for initial git status refresh (ms), None if still loading
    pub git_time_ms: Option<u64>,
    /// Time for initial diff parsing (ms), None if still loading
    pub diff_time_ms: Option<u64>,
}

/// Capture file info
#[derive(Serialize, Clone)]
pub struct CaptureMirror {
    pub enabled: bool,
    pub directory: String,
    pub scrollback_path: String,
    pub screen_path: String,
}

#[derive(Serialize)]
pub struct MirrorWidgets {
    pub stats: WidgetMirror<StatsMirrorData>,
    pub git: WidgetMirror<GitMirrorData>,
    pub changes: WidgetMirror<ChangesMirrorData>,
}

/// Simplified stats data for JSON
#[derive(Serialize)]
pub struct StatsMirrorData {
    pub work_seconds: u64,
    pub thinking_seconds: u64,
    pub state: String,
    pub mode: String,
    pub prompts: u32,
    /// Unix timestamp when the prompt count last changed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompts_changed_at: Option<f64>,
    pub completions: u32,
    /// Unix timestamp when the completion count last changed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completions_changed_at: Option<f64>,
    pub tools: u32,
    pub compressions: u32,
    /// How full the context window is, when the assistant reports it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<ContextUsage>,
    /// Unix timestamps of tool calls (for sparkline visualization)
    pub tool_timestamps: Vec<f64>,
    /// Session start time as Unix timestamp
    pub session_start: f64,
    /// Question or permission waiting on the user, when one is open.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_prompt: Option<ActivePrompt>,
}

/// Simplified git data for JSON
#[derive(Serialize)]
pub struct GitMirrorData {
    pub repo_owner: String,
    pub repo_name: String,
    pub branch: String,
    pub is_repo: bool,
    pub files: Vec<GitFileMirror>,
}

#[derive(Serialize)]
pub struct GitFileMirror {
    pub path: String,
    pub status: String,
    pub additions: usize,
    pub deletions: usize,
}

/// Simplified changes data for JSON - grouped by language
#[derive(Serialize)]
pub struct ChangesMirrorData {
    pub by_language: Vec<LanguageChangesMirror>,
    pub total: usize,
}

#[derive(Serialize)]
pub struct LanguageChangesMirror {
    pub language: String,
    pub changes: Vec<ChangeMirror>,
}

#[derive(Serialize)]
pub struct ChangeMirror {
    pub kind: String,
    pub name: String,
    pub change_type: String, // "added", "modified", "deleted"
    pub additions: usize,
    pub deletions: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line_number: Option<usize>,
}

/// Publisher that handles throttled state mirroring
pub struct MirrorPublisher {
    enabled: bool,
    session_id: String,
    platform: PlatformKind,
    cloud_session_id: Option<String>,
    transcript_path: Option<String>,
    pr_scope: Option<String>,
    slack_origin: Option<String>,
    slack_threads: Vec<SlackThread>,
    pr_slack_threads: Vec<SlackThread>,
    cwd: String,
    ghostty: Option<GhosttyContext>,
    terminal_title: Option<String>,
    terminal_title_changed_at: Option<u64>,
    capture: CaptureMirror,
    last_publish: Instant,
    last_hash: u64,
    app_start: Instant,
    session_mark: SessionMark,
    flow_scene: Option<String>,
}

impl MirrorPublisher {
    pub fn new(
        enabled: bool,
        session_id: String,
        platform: PlatformKind,
        cwd: String,
        capture_enabled: bool,
    ) -> Self {
        let session_dir = format!("/tmp/crabigator-{}", session_id);
        let capture = CaptureMirror {
            enabled: capture_enabled,
            directory: session_dir.clone(),
            scrollback_path: format!("{}/scrollback.log", session_dir),
            screen_path: format!("{}/screen.txt", session_dir),
        };

        Self {
            enabled,
            session_mark: SessionMark::from_seed(&session_id),
            session_id,
            platform,
            cloud_session_id: None,
            transcript_path: None,
            pr_scope: None,
            slack_origin: None,
            slack_threads: Vec::new(),
            pr_slack_threads: Vec::new(),
            cwd,
            ghostty: GhosttyContext::focused(),
            terminal_title: None,
            terminal_title_changed_at: None,
            capture,
            // Allow immediate first publish
            last_publish: Instant::now() - Duration::from_secs(10),
            last_hash: 0,
            app_start: Instant::now(),
            flow_scene: None,
        }
    }

    pub fn set_session_mark(&mut self, session_mark: SessionMark) {
        if self.session_mark != session_mark {
            self.session_mark = session_mark;
            self.last_hash = 0;
        }
    }

    /// The flow scene this session claimed (None: no flow column).
    pub fn set_flow_scene(&mut self, flow_scene: Option<&str>) {
        if self.flow_scene.as_deref() != flow_scene {
            self.flow_scene = flow_scene.map(str::to_string);
            self.last_hash = 0;
        }
    }

    /// Ghostty window that launched this session, when we captured one.
    pub fn ghostty_window_id(&self) -> Option<&str> {
        self.ghostty
            .as_ref()
            .map(|context| context.window_id.as_str())
    }

    /// Get the session directory path
    pub fn session_dir(&self) -> PathBuf {
        PathBuf::from(format!("/tmp/crabigator-{}", self.session_id))
    }

    /// Get the mirror file path (inside session directory)
    pub fn mirror_path(&self) -> PathBuf {
        self.session_dir().join("inspect.json")
    }

    /// Update the mirrored working directory when Crabigator detects that the
    /// assistant has moved to another project/worktree.
    pub fn set_cwd(&mut self, cwd: String) {
        if self.cwd != cwd {
            self.cwd = cwd;
            self.last_hash = 0;
        }
    }

    /// Record the session's other identifiers once they're known: the cloud
    /// (streaming) session id and the assistant transcript path. Publishing them
    /// is what lets a bare streaming id be traced back to its conversation log.
    pub fn set_cloud_session_id(&mut self, cloud_session_id: String) {
        if self.cloud_session_id.as_deref() != Some(cloud_session_id.as_str()) {
            self.cloud_session_id = Some(cloud_session_id);
            self.last_hash = 0;
        }
    }

    pub fn set_transcript_path(&mut self, transcript_path: &str) {
        if self.transcript_path.as_deref() != Some(transcript_path) {
            self.transcript_path = Some(transcript_path.to_string());
            self.last_hash = 0;
        }
    }

    /// Record the worktree scope this session's PR dispositions use, so the
    /// PR boards can build matching action links for it.
    pub fn set_pr_scope(&mut self, pr_scope: Option<String>) {
        if self.pr_scope != pr_scope {
            self.pr_scope = pr_scope;
            self.last_hash = 0;
        }
    }

    /// The most recent Slack permalink pasted into a prompt — the session's
    /// likely origin conversation, for readers that aggregate across sessions.
    pub fn set_slack_origin(&mut self, slack_origin: Option<&str>) {
        if self.slack_origin.as_deref() != slack_origin {
            self.slack_origin = slack_origin.map(str::to_string);
            self.last_hash = 0;
        }
    }

    pub fn set_slack_threads(&mut self, slack_threads: &[SlackThread]) {
        if self.slack_threads != slack_threads {
            self.slack_threads = slack_threads.to_vec();
            self.last_hash = 0;
        }
    }

    pub fn set_pr_slack_threads(&mut self, pr_slack_threads: &[SlackThread]) {
        if self.pr_slack_threads != pr_slack_threads {
            self.pr_slack_threads = pr_slack_threads.to_vec();
            self.last_hash = 0;
        }
    }

    /// Attempt to publish if conditions are met (enabled, changed, throttle elapsed)
    /// Returns true if publish occurred
    #[allow(clippy::too_many_arguments)]
    pub fn maybe_publish(
        &mut self,
        stats: &SessionStats,
        git: &GitState,
        diff: &DiffSummary,
        terminal_title: Option<&str>,
        title_history: &[String],
        recap: Option<&RecapState>,
        recap_history: &[TurnRecap],
        prs: &[SessionPr],
        initial_git_time_ms: Option<u64>,
        initial_diff_time_ms: Option<u64>,
    ) -> Result<bool> {
        if self.terminal_title.as_deref() != terminal_title {
            self.terminal_title = terminal_title.map(str::to_string);
            self.terminal_title_changed_at = terminal_title.and_then(|_| title_changed_at_ms());
            self.last_hash = 0;
        }
        if !self.enabled {
            return Ok(false);
        }

        // Check throttle
        if self.last_publish.elapsed() < PUBLISH_INTERVAL {
            return Ok(false);
        }

        // Compute hash for change detection
        let hash = self.compute_hash(
            stats,
            git,
            diff,
            terminal_title,
            title_history,
            recap,
            recap_history,
            prs,
        );
        if hash == self.last_hash {
            return Ok(false);
        }

        // Publish
        let launch_timing = LaunchTimingMirror {
            uptime_secs: self.app_start.elapsed().as_secs(),
            git_time_ms: initial_git_time_ms,
            diff_time_ms: initial_diff_time_ms,
        };
        let state = self.build_state(
            stats,
            git,
            diff,
            terminal_title,
            title_history,
            recap,
            recap_history,
            prs,
            launch_timing,
        );
        let json = serde_json::to_string_pretty(&state)?;

        // Ensure session directory exists
        let session_dir = self.session_dir();
        fs::create_dir_all(&session_dir)?;

        // Atomic write via temp file + rename
        let path = self.mirror_path();
        let tmp_path = path.with_extension("tmp");
        fs::write(&tmp_path, &json)?;
        fs::rename(&tmp_path, &path)?;

        self.last_publish = Instant::now();
        self.last_hash = hash;
        Ok(true)
    }

    #[allow(clippy::too_many_arguments)]
    fn compute_hash(
        &self,
        stats: &SessionStats,
        git: &GitState,
        diff: &DiffSummary,
        terminal_title: Option<&str>,
        title_history: &[String],
        recap: Option<&RecapState>,
        recap_history: &[TurnRecap],
        prs: &[SessionPr],
    ) -> u64 {
        let mut hasher = DefaultHasher::new();

        // Hash terminal title and history
        self.cwd.hash(&mut hasher);
        terminal_title.hash(&mut hasher);
        title_history.hash(&mut hasher);

        // Hash key fields from stats
        stats.work_seconds.hash(&mut hasher);
        stats.thinking_seconds().hash(&mut hasher);
        stats.platform_stats.prompts.hash(&mut hasher);
        stats.prompts_changed_at.map(|t| t as u64).hash(&mut hasher);
        stats.platform_stats.completions.hash(&mut hasher);
        stats
            .completions_changed_at
            .map(|t| t as u64)
            .hash(&mut hasher);
        stats.platform_stats.total_tool_calls().hash(&mut hasher);
        stats.platform_stats.compressions.hash(&mut hasher);
        stats.platform_stats.context.hash(&mut hasher);
        format!("{:?}", stats.effective_state()).hash(&mut hasher);
        stats.platform_stats.mode.as_str().hash(&mut hasher);
        if let Some(prompt) = stats.active_prompt() {
            serde_json::to_string(prompt)
                .unwrap_or_default()
                .hash(&mut hasher);
        }

        // Hash key fields from git
        git.repo_owner.hash(&mut hasher);
        git.repo_name.hash(&mut hasher);
        git.branch.hash(&mut hasher);
        git.files.len().hash(&mut hasher);
        for f in &git.files {
            f.path.hash(&mut hasher);
            f.status.hash(&mut hasher);
            f.additions.hash(&mut hasher);
            f.deletions.hash(&mut hasher);
        }

        // Hash key fields from diff using cached by_language_slice() for deterministic ordering
        let by_lang = diff.by_language_slice();
        by_lang.len().hash(&mut hasher);
        for lang in by_lang {
            lang.language.hash(&mut hasher);
            lang.changes.len().hash(&mut hasher);
            for c in &lang.changes {
                c.name.hash(&mut hasher);
                c.additions.hash(&mut hasher);
                c.deletions.hash(&mut hasher);
            }
        }

        // Hash recap state — captures status changes and the latest headline
        // identity. recap_history.len() is enough to detect new entries since
        // older entries are immutable once written.
        if let Some(state) = recap {
            format!("{:?}", state.status).hash(&mut hasher);
            state.line_delta.hash(&mut hasher);
            state.latest.hash(&mut hasher);
        }
        recap_history.len().hash(&mut hasher);

        // Hash PR state — url + branch + diff stats + state so live refreshes redraw.
        prs.len().hash(&mut hasher);
        for pr in prs {
            pr.url.hash(&mut hasher);
            pr.author_login.hash(&mut hasher);
            pr.authored_by_viewer.hash(&mut hasher);
            pr.branch.hash(&mut hasher);
            pr.state.hash(&mut hasher);
            pr.is_draft.hash(&mut hasher);
            pr.additions.hash(&mut hasher);
            pr.deletions.hash(&mut hasher);
            pr.changed_files.hash(&mut hasher);
            pr.title.hash(&mut hasher);
            pr.fetch_limited.hash(&mut hasher);
            pr.fetch_error.hash(&mut hasher);
            pr.mergeable.hash(&mut hasher);
            pr.merge_state_status.hash(&mut hasher);
            pr.checks_passed.hash(&mut hasher);
            pr.checks_failed.hash(&mut hasher);
            pr.checks_pending.hash(&mut hasher);
            // A rerun can keep the same counts while moving the failing job.
            pr.ci_url.hash(&mut hasher);
            pr.unresolved_comments.hash(&mut hasher);
            pr.comments_url.hash(&mut hasher);
            pr.created_here.hash(&mut hasher);
            pr.updated_here.hash(&mut hasher);
            pr.review_decision.hash(&mut hasher);
            // Mention signals republish so external readers see recency live.
            pr.mentions.hash(&mut hasher);
            pr.user_mentions.hash(&mut hasher);
            pr.last_mentioned_at.hash(&mut hasher);
            pr.last_mention_prompt.hash(&mut hasher);
            pr.branch_matched.hash(&mut hasher);
            pr.primary.hash(&mut hasher);
            pr.primary_source.hash(&mut hasher);
            pr.dismissed.hash(&mut hasher);
            pr.slack_origin_url.hash(&mut hasher);
            pr.slack_comment_urls.hash(&mut hasher);
            pr.ai_note.hash(&mut hasher);
            pr.ai_confidence.hash(&mut hasher);
        }

        hasher.finish()
    }

    #[allow(clippy::too_many_arguments)]
    fn build_state(
        &self,
        stats: &SessionStats,
        git: &GitState,
        diff: &DiffSummary,
        terminal_title: Option<&str>,
        title_history: &[String],
        recap: Option<&RecapState>,
        recap_history: &[TurnRecap],
        prs: &[SessionPr],
        launch_timing: LaunchTimingMirror,
    ) -> MirrorState {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs_f64();

        let session_mark = self.session_mark;
        MirrorState {
            session_id: self.session_id.clone(),
            platform: self.platform,
            session_mark,
            flow_scene: self.flow_scene.clone(),
            cloud_session_id: self.cloud_session_id.clone(),
            transcript_path: self.transcript_path.clone(),
            pr_scope: self.pr_scope.clone(),
            cwd: self.cwd.clone(),
            ghostty: self.ghostty.clone(),
            terminal_title: terminal_title.map(String::from),
            terminal_title_changed_at: self.terminal_title_changed_at,
            title_history: title_history.to_vec(),
            recap: recap.cloned(),
            recap_history: recap_history.to_vec(),
            prs: prs.to_vec(),
            slack_origin: self.slack_origin.clone(),
            slack_threads: self.slack_threads.clone(),
            pr_slack_threads: self.pr_slack_threads.clone(),
            last_updated: timestamp,
            capture: self.capture.clone(),
            launch_timing,
            widgets: MirrorWidgets {
                stats: WidgetMirror {
                    data: StatsMirrorData {
                        work_seconds: stats.work_seconds,
                        thinking_seconds: stats.thinking_seconds(),
                        state: format!("{:?}", stats.effective_state()).to_lowercase(),
                        mode: stats.platform_stats.mode.as_str().to_string(),
                        prompts: stats.platform_stats.prompts,
                        prompts_changed_at: stats.prompts_changed_at,
                        completions: stats.platform_stats.completions,
                        completions_changed_at: stats.completions_changed_at,
                        tools: stats.platform_stats.total_tool_calls(),
                        compressions: stats.platform_stats.compressions,
                        context: stats.platform_stats.context,
                        tool_timestamps: stats.platform_stats.tool_timestamps.clone(),
                        session_start: stats.session_start_unix(),
                        active_prompt: stats.active_prompt().cloned(),
                    },
                    rendered: render_stats_preview(stats),
                },
                git: WidgetMirror {
                    data: GitMirrorData {
                        repo_owner: git.repo_owner.clone(),
                        repo_name: git.repo_name.clone(),
                        branch: git.branch.clone(),
                        is_repo: git.is_repo,
                        files: git
                            .files
                            .iter()
                            .map(|f| GitFileMirror {
                                path: f.path.clone(),
                                status: f.status.clone(),
                                additions: f.additions,
                                deletions: f.deletions,
                            })
                            .collect(),
                    },
                    rendered: render_git_preview(git),
                },
                changes: WidgetMirror {
                    data: ChangesMirrorData {
                        by_language: diff
                            .by_language_slice()
                            .iter()
                            .map(|lc| LanguageChangesMirror {
                                language: lc.language.clone(),
                                changes: lc
                                    .changes
                                    .iter()
                                    .map(|c| ChangeMirror {
                                        kind: format!("{:?}", c.kind).to_lowercase(),
                                        name: c.name.clone(),
                                        change_type: format!("{:?}", c.change_type).to_lowercase(),
                                        additions: c.additions,
                                        deletions: c.deletions,
                                        file_path: c.file_path.clone(),
                                        line_number: c.line_number,
                                    })
                                    .collect(),
                            })
                            .collect(),
                        total: diff.total_changes(),
                    },
                    rendered: render_changes_preview(diff),
                },
            },
        }
    }

    /// Clean up mirror file on exit
    pub fn cleanup(&self) {
        if self.enabled {
            let _ = fs::remove_file(self.mirror_path());
        }
    }
}

#[cfg(not(test))]
fn title_changed_at_ms() -> Option<u64> {
    Some(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64,
    )
}

// Fixture snapshots must stay deterministic. PR-board tests cover explicit
// title timestamps without making every mirror fixture depend on the clock.
#[cfg(test)]
fn title_changed_at_ms() -> Option<u64> {
    None
}

// Preview rendering functions (ANSI-stripped text)

fn render_stats_preview(stats: &SessionStats) -> Vec<String> {
    let mut lines = vec![
        format!("Stats - {:?}", stats.effective_state()),
        format!("Session: {}", stats.format_work()),
    ];
    let thinking = stats.format_thinking().unwrap_or_else(|| "—".to_string());
    lines.push(format!("Thinking: {}", thinking));
    lines.extend([
        format!("Prompts: {}", stats.platform_stats.prompts),
        format!("Completions: {}", stats.platform_stats.completions),
        format!("Tools: {}", stats.platform_stats.total_tool_calls()),
    ]);
    if stats.platform_stats.compressions > 0 {
        lines.push(format!(
            "Compressions: {}",
            stats.platform_stats.compressions
        ));
    }
    if let Some(context) = stats.platform_stats.context {
        lines.push(format!("Context: {}", context.label()));
    }
    // Show idle time if >= 60 seconds
    if let Some(idle_since) = stats.platform_stats.idle_since {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs_f64();
        let idle_secs = (now - idle_since) as u64;
        if idle_secs >= 60 {
            let idle_str = if idle_secs >= 3600 {
                format!("{}h{}m", idle_secs / 3600, (idle_secs % 3600) / 60)
            } else {
                format!("{}m", idle_secs / 60)
            };
            lines.push(format!("Idle: {}", idle_str));
        }
    }
    lines
}

fn render_git_preview(git: &GitState) -> Vec<String> {
    let mut lines = vec![];
    if git.branch.is_empty() {
        lines.push("Git (no branch)".to_string());
    } else {
        lines.push(format!("{} - {} files", git.branch, git.files.len()));
    }
    for f in git.files.iter().take(5) {
        lines.push(format!(
            "  {} {} +{}-{}",
            f.status, f.path, f.additions, f.deletions
        ));
    }
    if git.files.len() > 5 {
        lines.push(format!("  ... and {} more", git.files.len() - 5));
    }
    lines
}

fn render_changes_preview(diff: &DiffSummary) -> Vec<String> {
    let by_language = diff.by_language_slice();
    let mut lines = Vec::new();

    for lc in by_language {
        let count = lc.changes.len();
        let label = if count == 1 { "change" } else { "changes" };
        lines.push(format!("{} - {} {}", lc.language, count, label));

        for c in lc.changes.iter().take(3) {
            let modifier = match c.change_type {
                ChangeType::Added => "+",
                ChangeType::Modified => "~",
                ChangeType::Deleted => "-",
            };
            let stats = if c.additions > 0 || c.deletions > 0 {
                format!(" +{}-{}", c.additions, c.deletions)
            } else {
                String::new()
            };
            lines.push(format!("  {}{:?} {}{}", modifier, c.kind, c.name, stats));
        }
        if lc.changes.len() > 3 {
            lines.push(format!("  ... and {} more", lc.changes.len() - 3));
        }
    }

    if lines.is_empty() {
        lines.push("No changes".to_string());
    }

    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limit_changes_republish_the_pr_mirror_without_other_activity() {
        let unique = tempfile::tempdir().unwrap();
        let mut publisher = MirrorPublisher::new(
            true,
            format!(
                "limit-test-{}",
                unique.path().file_name().unwrap().to_string_lossy()
            ),
            PlatformKind::Claude,
            String::new(),
            false,
        );
        let stats = SessionStats::new();
        let git = GitState::new();
        let diff = DiffSummary::new();
        let mut pr = SessionPr::test_stub(123, "o", "r");
        for limited in [false, true, false] {
            pr.fetch_limited = limited;
            publisher.last_publish = Instant::now() - PUBLISH_INTERVAL;
            assert!(publisher
                .maybe_publish(
                    &stats,
                    &git,
                    &diff,
                    None,
                    &[],
                    None,
                    &[],
                    std::slice::from_ref(&pr),
                    None,
                    None,
                )
                .unwrap());
            let saved: serde_json::Value =
                serde_json::from_str(&fs::read_to_string(publisher.mirror_path()).unwrap())
                    .unwrap();
            assert_eq!(saved["prs"][0]["fetch_limited"], limited);
        }
        fs::remove_dir_all(publisher.session_dir()).unwrap();
    }

    #[test]
    fn the_flow_scene_is_published_when_claimed_and_absent_otherwise() {
        let unique = tempfile::tempdir().unwrap();
        let mut publisher = MirrorPublisher::new(
            true,
            format!(
                "flow-scene-test-{}",
                unique.path().file_name().unwrap().to_string_lossy()
            ),
            PlatformKind::Claude,
            String::new(),
            false,
        );
        let (stats, git, diff) = (SessionStats::new(), GitState::new(), DiffSummary::new());
        let saved = |publisher: &mut MirrorPublisher| -> serde_json::Value {
            publisher.last_publish = Instant::now() - PUBLISH_INTERVAL;
            publisher
                .maybe_publish(&stats, &git, &diff, None, &[], None, &[], &[], None, None)
                .unwrap();
            serde_json::from_str(&fs::read_to_string(publisher.mirror_path()).unwrap()).unwrap()
        };
        assert!(saved(&mut publisher).get("flow_scene").is_none());
        publisher.set_flow_scene(Some("surf"));
        assert_eq!(saved(&mut publisher)["flow_scene"], "surf");
        fs::remove_dir_all(publisher.session_dir()).unwrap();
    }
}
