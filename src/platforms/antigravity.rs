//! Google Antigravity CLI reports its active conversation and agent state to a
//! status-line command. Each wrapped CLI gets a private snapshot, including
//! when several panes run in the same checkout or switch conversations.
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use anyhow::Result;
use serde_json::{json, Value};
use tempfile::TempDir;

use super::{
    ActivePrompt, ClaudeMode, ContextUsage, Platform, PlatformKind, PlatformStats, Question,
    QuestionOption, SessionState,
};

#[derive(Default)]
pub struct Antigravity {
    directory: OnceLock<TempDir>,
    history: Mutex<History>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FileStamp {
    modified: Option<SystemTime>,
    len: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DbStamp {
    db: Option<FileStamp>,
    wal: Option<FileStamp>,
}

struct PendingTool {
    index: usize,
    call: Value,
    time: Option<f64>,
}

#[derive(Default)]
struct History {
    stats: PlatformStats,
    offset: u64,
    replay_until: u64,
    /// Commands started since the latest user prompt, keyed by Antigravity task ID.
    turn_commands: HashSet<String>,
    running_subagents: bool,
    awaiting_reply: bool,
    pending_tools: Vec<PendingTool>,
    pending_step_index: Option<u64>,
    pending_truncated: bool,
    full_transcript_len: Option<u64>,
    title_db_stamp: Option<DbStamp>,
    last_title_check: Option<Instant>,
    cwd: AntigravityCwd,
}

/// Follow active git worktrees/checkouts across Antigravity tool calls.
///
/// Antigravity runs every `run_command` in a fresh shell at the launch
/// workspace root, so commands that omit `cd` (such as `gh pr checks`) stay on
/// the active worktree instead of snapping back to the launch root.
#[derive(Default)]
struct AntigravityCwd {
    base: Option<PathBuf>,
    base_git_root: Option<PathBuf>,
    active: Option<PathBuf>,
    pending: Option<PathBuf>,
    from_command: bool,
}

#[cfg(not(windows))]
fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

#[cfg(windows)]
fn quote(value: &str) -> String {
    format!("\"{value}\"")
}

/// "reviewing" means an artifact is available for the user to review.
/// The planner is idle, though commands from this turn may still be running.
fn planner_state(snapshot: &Value) -> Option<&str> {
    match snapshot["agent_state"].as_str() {
        Some("reviewing") => Some("idle"),
        state => state,
    }
}

/// The CLI runs this short-lived command on each status change. Publish a
/// complete snapshot before passing the original input to a user's status line.
pub fn save_status(dir: &Path, forward: bool) -> Result<()> {
    use std::io::{Read, Write};
    let mut input = Vec::new();
    io::stdin().read_to_end(&mut input)?;
    let mut value: Value = serde_json::from_slice(&input)?;
    // Already-running wrappers also read this private snapshot after a binary
    // upgrade. Forward the original bytes to any user-supplied status line.
    if let Some(state) = planner_state(&value) {
        value["agent_state"] = json!(state);
    }
    if let Some(object) = value.as_object_mut() {
        object.retain(|key, _| {
            matches!(
                key.as_str(),
                "conversation_id"
                    | "transcript_path"
                    | "agent_state"
                    | "model"
                    | "context_window"
                    | "cycle_mode"
                    | "tool_confirmation_pending"
                    | "cwd"
                    | "workspace"
            )
        });
    }
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer(tmp.as_file_mut(), &value)?;
    tmp.persist(dir.join("status.json"))?;
    if forward {
        io::stdout().write_all(&input)?;
    }
    Ok(())
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

fn status_settings(settings: &mut Value, dir: &Path, exe: &Path, saved: Option<&Value>) {
    let mut line = settings
        .get("statusLine")
        .or(saved)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let mut command = format!(
        "{} --antigravity-status {}",
        quote(&exe.to_string_lossy()),
        quote(&dir.to_string_lossy())
    );
    if let Some(previous) = line
        .get("command")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        command.push_str(&format!(" --forward | ({previous})"));
    } else {
        line.insert("stack_with_default".into(), json!(true));
    }
    line.insert("command".into(), json!(command));
    settings["statusLine"] = Value::Object(line);
}

impl Platform for Antigravity {
    fn kind(&self) -> PlatformKind {
        PlatformKind::Antigravity
    }
    fn command(&self) -> &'static str {
        self.kind().command()
    }
    fn ensure_hooks_installed(&self) -> Result<()> {
        Ok(())
    }
    fn uses_alt_screen(&self) -> bool {
        true
    }

    fn spawn_args(&self, user_args: Vec<String>) -> Vec<String> {
        let mut args = Vec::new();
        let mut iter = user_args.into_iter().peekable();
        while let Some(arg) = iter.next() {
            match arg.as_str() {
                "--resume" if iter.peek().is_some_and(|v| !v.starts_with('-')) => {
                    args.push("--conversation".into())
                }
                "--resume" => args.push("--continue".into()),
                _ => args.push(arg),
            }
        }
        let supplied = args.iter().enumerate().rev().find_map(|(i, arg)| {
            if arg == "--settings" {
                Some((i, 2, args.get(i + 1)?.as_str()))
            } else {
                arg.strip_prefix("--settings=").map(|s| (i, 1, s))
            }
        });
        let mut settings = match supplied {
            Some((_, _, raw)) => match serde_json::from_str::<Value>(raw)
                .ok()
                .or_else(|| read_json(Path::new(raw)))
            {
                Some(v) if v.is_object() => v,
                _ => return args, // Let agy diagnose invalid settings.
            },
            None => json!({}),
        };
        let mut builder = tempfile::Builder::new();
        builder.prefix("crabigator-agy-");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            builder.permissions(fs::Permissions::from_mode(0o700));
        }
        let Ok(dir) = builder.tempdir() else {
            return args;
        };
        let saved = dirs::home_dir()
            .and_then(|home| read_json(&home.join(".gemini/antigravity-cli/settings.json")));
        let Ok(exe) = std::env::current_exe() else {
            return args;
        };
        status_settings(
            &mut settings,
            dir.path(),
            &exe,
            saved.as_ref().and_then(|v| v.get("statusLine")),
        );
        let config = dir.path().join("settings.json");
        if fs::write(&config, settings.to_string()).is_err() {
            return args;
        }
        let replacement = [
            "--settings".to_owned(),
            config.to_string_lossy().into_owned(),
        ];
        if let Some((i, len, _)) = supplied {
            args.splice(i..i + len, replacement);
        } else {
            args.splice(0..0, replacement);
        }
        let _ = self.directory.set(dir);
        args
    }

    fn note_terminal_screen(&self, screen: &str) {
        // An agent panel can replace the command list. Only the live footer
        // counts, as the transcript may quote earlier agent activity.
        let footer = screen.trim_end().rsplit('\n').next().unwrap_or_default();
        let footer = crate::parsers::strip_ansi_for_debug(footer);
        let running = footer
            .rsplit_once(" · /agents")
            .and_then(|(before, _)| before.rsplit('·').next())
            .and_then(|count| count.trim().split_once(' '))
            .is_some_and(|(n, label)| {
                matches!(label, "subagent" | "subagents") && n.parse::<u32>().is_ok_and(|n| n > 0)
            });
        self.history.lock().unwrap_or_else(|e| e.into_inner()).running_subagents = running;
    }

    fn load_stats(&self, cwd: &str) -> Result<PlatformStats> {
        let mut history = self.history.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(snapshot) = self
            .directory
            .get()
            .and_then(|d| read_json(&d.path().join("status.json")))
        {
            history.update(&snapshot, cwd)?;
        }
        Ok(history.stats.clone())
    }
}

// In 1.5.14 statusLine can report the app's brain directory even for CLI sessions.
fn transcript_path(snapshot: &Value, id: &str, home: Option<&Path>) -> Option<PathBuf> {
    let reported = snapshot["transcript_path"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    if reported.as_ref().is_some_and(|p| p.is_file()) {
        return reported;
    }
    home.map(|p| {
        p.join(".gemini/antigravity-cli/brain")
            .join(id)
            .join(".system_generated/logs/transcript.jsonl")
    })
    .or(reported)
}

fn summaries_db_path(home: Option<&Path>) -> Option<PathBuf> {
    home.map(|p| p.join(".gemini/antigravity-cli/conversation_summaries.db"))
}

fn file_stamp(path: &Path) -> Option<FileStamp> {
    let meta = fs::metadata(path).ok()?;
    Some(FileStamp {
        modified: meta.modified().ok(),
        len: meta.len(),
    })
}

fn db_stamp(db_path: &Path) -> DbStamp {
    let mut wal_os = db_path.as_os_str().to_os_string();
    wal_os.push("-wal");
    DbStamp {
        db: file_stamp(db_path),
        wal: file_stamp(Path::new(&wal_os)),
    }
}

/// Read Antigravity's native conversation title from `conversation_summaries.db`.
///
/// Uses `sqlite3 -readonly` with a short busy timeout so Crabigator never adds
/// a native SQLite build dependency and never blocks on WAL writes.
/// Returns `Ok(Some(title))` when titled, `Ok(None)` when untitled/missing, or
/// `Err(())` when `sqlite3` could not query the DB.
fn read_conversation_title(
    db_path: &Path,
    conversation_id: &str,
) -> std::result::Result<Option<String>, ()> {
    if !db_path.is_file() || uuid::Uuid::parse_str(conversation_id).is_err() {
        return Ok(None);
    }
    #[cfg(windows)]
    let null_init = "NUL";
    #[cfg(not(windows))]
    let null_init = "/dev/null";

    let query = format!(
        "SELECT title FROM conversation_summaries WHERE conversation_id = '{conversation_id}' LIMIT 1;"
    );
    let output = Command::new("sqlite3")
        .args([
            "-batch",
            "-noheader",
            "-init",
            null_init,
            "-readonly",
            "-cmd",
            ".timeout 100",
        ])
        .arg(db_path)
        .arg(&query)
        .output()
        .map_err(|_| ())?;
    if !output.status.success() {
        return Err(());
    }
    let raw = String::from_utf8_lossy(&output.stdout);
    let title = raw
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    Ok((!title.is_empty()).then_some(title))
}

impl History {
    fn refresh_native_title(&mut self, id: Option<&str>, home: Option<&Path>) {
        let Some(conv_id) = id else {
            self.stats.native_title = None;
            return;
        };
        let Some(db_path) = summaries_db_path(home) else {
            return;
        };
        let stamp = db_stamp(&db_path);
        if stamp.db.is_none() {
            return;
        }
        let changed = self.title_db_stamp != Some(stamp);
        if !changed {
            return;
        }
        // Throttle checks during bursts of WAL writes; first lookup runs immediately.
        if self
            .last_title_check
            .is_some_and(|t| t.elapsed() < Duration::from_secs(1))
        {
            return;
        }
        self.last_title_check = Some(Instant::now());
        if let Ok(title) = read_conversation_title(&db_path, conv_id) {
            self.title_db_stamp = Some(stamp);
            self.stats.native_title = title;
        }
    }

    fn update(&mut self, snapshot: &Value, launch_cwd: &str) -> io::Result<()> {
        let home = dirs::home_dir();
        let agent_state = planner_state(snapshot);
        let id = snapshot["conversation_id"]
            .as_str()
            .filter(|s| uuid::Uuid::parse_str(s).is_ok());
        let path = id.and_then(|id| transcript_path(snapshot, id, home.as_deref()));
        let conversation_changed = self.stats.native_session_id.as_deref() != id;
        if conversation_changed {
            // The live screen can arrive before the first status snapshot.
            *self = History {
                running_subagents: self.running_subagents,
                ..History::default()
            };
            self.stats.native_session_id = id.map(str::to_owned);
            if let Some(id) = id {
                super::link_session_dir(id);
            }
        }
        self.cwd.set_base(snapshot_base_cwd(snapshot, launch_cwd));
        let old_prompts = self.stats.prompts;
        let old_completions = self.stats.completions;
        let old_completions_changed_at = self.stats.completions_changed_at;
        let old_compressions = self.stats.compressions;
        let old_tools = self.stats.total_tool_calls();
        let old_mode = self.stats.mode;
        let old_model = self.stats.model.clone();
        let old_prompt = self.stats.active_prompt.clone();
        self.refresh_native_title(id, home.as_deref());
        self.stats.transcript_path = path.as_ref().map(|p| p.to_string_lossy().into_owned());
        if let Some(file) = path.as_deref().and_then(|p| fs::File::open(p).ok()) {
            let len = file.metadata()?.len();
            if len < self.offset {
                self.offset = 0;
                self.replay_until = 0;
                self.turn_commands.clear();
                self.stats.prompts = 0;
                self.stats.prompts_changed_at = None;
                self.stats.completions = 0;
                self.stats.completions_changed_at = None;
                self.stats.compressions = 0;
                self.stats.compressions_changed_at = None;
                self.stats.tools.clear();
                self.stats.tool_timestamps.clear();
                self.awaiting_reply = false;
                self.pending_tools.clear();
                self.pending_step_index = None;
                self.pending_truncated = false;
                self.full_transcript_len = None;
                self.cwd.reset();
            }
            // An idle conversation can reopen with unfinished commands from the
            // previous process. The transcript can take several passes to replay.
            if conversation_changed && agent_state == Some("idle") {
                self.replay_until = len;
            }
            let (lines, offset) = crate::jsonl::read_pass(file, self.offset)?;
            for entry in lines
                .iter()
                .filter_map(|s| serde_json::from_str::<Value>(s).ok())
            {
                self.count(&entry);
            }
            self.offset = offset;
            if offset <= self.replay_until {
                self.turn_commands.clear();
            }
        }
        let (working_directory, from_command) = self.cwd.refresh();
        self.stats.working_directory = working_directory;
        self.stats.working_directory_from_command = from_command;
        let waiting_for_user = snapshot["tool_confirmation_pending"] == true
            || (agent_state == Some("tool_use")
                && self
                    .pending_tools
                    .iter()
                    .any(|p| p.call["name"] == "ask_question"));
        if waiting_for_user && self.pending_truncated {
            if let (Some(transcript), Some(step_index)) = (path.as_deref(), self.pending_step_index)
            {
                self.hydrate_full_tool_calls(transcript, step_index);
            }
        }
        let stats = &mut self.stats;
        stats.model = snapshot["model"]["display_name"]
            .as_str()
            .map(str::to_owned);
        let context = &snapshot["context_window"];
        let used = context["current_usage"]["input_tokens"].as_u64().map(|n| {
            n + context["current_usage"]["cache_read_input_tokens"]
                .as_u64()
                .unwrap_or(0)
                + context["current_usage"]["cache_creation_input_tokens"]
                    .as_u64()
                    .unwrap_or(0)
        });
        stats.context =
            used.and_then(|n| ContextUsage::new(n, context["context_window_size"].as_u64()?));
        stats.mode = match snapshot["cycle_mode"].as_str() {
            Some("plan") => ClaudeMode::Plan,
            Some("auto" | "accept-edits") => ClaudeMode::AutoAccept,
            _ => ClaudeMode::Normal,
        };
        stats.active_prompt = None;
        stats.active_question_at = None;
        let state = if snapshot["tool_confirmation_pending"] == true {
            let call = self
                .pending_tools
                .iter()
                .find(|p| p.call["name"] != "ask_question")
                .or_else(|| self.pending_tools.first())
                .map(|p| &p.call);
            stats.active_prompt = Some(ActivePrompt::Permission {
                tool_name: call
                    .and_then(|c| c["name"].as_str())
                    .unwrap_or("Antigravity")
                    .to_owned(),
                tool_input: call.and_then(|c| c.get("args")).cloned(),
            });
            SessionState::Permission
        } else if agent_state == Some("tool_use")
            && self
                .pending_tools
                .iter()
                .any(|p| p.call["name"] == "ask_question")
        {
            let pending = self
                .pending_tools
                .iter()
                .find(|p| p.call["name"] == "ask_question");
            stats.active_prompt = pending.and_then(|p| question_prompt(&p.call));
            stats.active_question_at = pending.and_then(|p| p.time);
            SessionState::Question
        } else {
            match agent_state {
                Some("working" | "tool_use") => SessionState::Thinking,
                // A progress report can leave the planner idle while its command runs.
                Some("idle") if !self.turn_commands.is_empty() || self.running_subagents => {
                    SessionState::WaitingOnTasks
                }
                Some("idle" | "error") if stats.prompts > 0 => SessionState::Complete,
                _ => SessionState::Ready,
            }
        };
        if stats.state != state
            || stats.prompts != old_prompts
            || stats.completions != old_completions
            || stats.completions_changed_at != old_completions_changed_at
            || stats.compressions != old_compressions
            || stats.total_tool_calls() != old_tools
            || stats.mode != old_mode
            || stats.model != old_model
            || stats.active_prompt != old_prompt
        {
            let now = chrono::Utc::now().timestamp_millis() as f64 / 1000.0;
            stats.last_updated = Some(now);
            if stats.state != state {
                stats.idle_since = (state == SessionState::Complete).then_some(now);
                stats.state = state;
            }
        }
        Ok(())
    }

    fn hydrate_full_tool_calls(&mut self, transcript: &Path, step_index: u64) {
        let full_path = transcript.with_file_name("transcript_full.jsonl");
        if full_path == transcript {
            self.pending_truncated = false;
            return;
        }
        let Ok(meta) = fs::metadata(&full_path) else {
            return;
        };
        let len = meta.len();
        if self.full_transcript_len == Some(len) {
            return;
        }
        self.full_transcript_len = Some(len);
        let Some(full_calls) = read_full_tool_calls(&full_path, step_index) else {
            return;
        };
        for pending in &mut self.pending_tools {
            if let Some(full) = full_calls.get(pending.index) {
                pending.call = full.clone();
            }
        }
        self.pending_truncated = false;
    }

    fn complete_pending_tool(&mut self, content: &str) {
        if self.pending_tools.is_empty() {
            return;
        }
        let is_question_answer = content.lines().any(|line| line.starts_with("A1: "));
        let idx = if is_question_answer {
            self.pending_tools
                .iter()
                .position(|p| p.call["name"] == "ask_question")
        } else {
            self.pending_tools
                .iter()
                .position(|p| p.call["name"] != "ask_question")
        }
        .unwrap_or(0);
        self.pending_tools.remove(idx);
        if self.pending_tools.is_empty() {
            self.pending_step_index = None;
            self.pending_truncated = false;
            self.full_transcript_len = None;
        }
    }

    fn count(&mut self, entry: &Value) {
        let time = entry["created_at"]
            .as_str()
            .and_then(|v| chrono::DateTime::parse_from_rfc3339(v).ok())
            .map(|d| d.timestamp_millis() as f64 / 1000.0);
        match entry["type"].as_str() {
            Some("USER_INPUT" | "PLANNER_RESPONSE" | "ERROR_MESSAGE") => {
                self.pending_tools.clear();
                self.pending_step_index = None;
                self.pending_truncated = false;
                self.full_transcript_len = None;
            }
            Some("GENERIC") => {
                let content = entry["content"].as_str().unwrap_or("");
                self.complete_pending_tool(content);
                if entry["status"] == "RUNNING" {
                    if let Some(id) = background_command_id(content) {
                        self.turn_commands.insert(id.to_owned());
                    }
                }
            }
            Some("SYSTEM_MESSAGE") => {
                if let Some((id, _)) = task_result(entry["content"].as_str().unwrap_or("")) {
                    self.turn_commands.remove(id);
                }
            }
            Some("CHECKPOINT") if entry["status"].as_str().is_none_or(|s| s == "DONE") => {
                self.stats.compressions = self.stats.compressions.saturating_add(1);
                self.stats.compressions_changed_at = time;
            }
            _ => {}
        }
        if user_prompt(entry).is_some() {
            // Older servers can keep running across many unrelated turns.
            self.turn_commands.clear();
            self.stats.prompts += 1;
            self.stats.prompts_changed_at = time;
            self.awaiting_reply = true;
        }
        if entry["type"] != "PLANNER_RESPONSE" {
            return;
        }
        let calls = entry["tool_calls"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        self.pending_tools = calls
            .iter()
            .enumerate()
            .map(|(index, call)| PendingTool {
                index,
                call: call.clone(),
                time,
            })
            .collect();
        self.pending_step_index = entry["step_index"].as_u64();
        self.pending_truncated = entry["truncated_fields"]
            .as_array()
            .is_some_and(|fields| fields.iter().any(|f| f == "tool_calls"))
            || calls
                .iter()
                .any(|c| c["name"] == "ask_question" && question_prompt(c).is_none());
        self.full_transcript_len = None;
        for call in calls {
            if let Some(name) = call["name"].as_str() {
                *self.stats.tools.entry(name.to_owned()).or_default() += 1;
                self.stats.tool_timestamps.extend(time);
            }
            self.cwd.observe_tool_call(call);
        }
        if calls.iter().any(|c| c["name"] == "ask_question") {
            if let Some(t) = time {
                self.stats.completions_changed_at =
                    Some(self.stats.completions_changed_at.map_or(t, |cur| cur.max(t)));
            }
        }
        if self.awaiting_reply
            && calls.is_empty()
            && entry["content"]
                .as_str()
                .is_some_and(|s| !s.trim().is_empty())
        {
            self.stats.completions += 1;
            if let Some(t) = time {
                self.stats.completions_changed_at =
                    Some(self.stats.completions_changed_at.map_or(t, |cur| cur.max(t)));
            }
            self.awaiting_reply = false;
        }
    }
}

fn snapshot_base_cwd(snapshot: &Value, launch_cwd: &str) -> Option<PathBuf> {
    snapshot["cwd"]
        .as_str()
        .or_else(|| snapshot["workspace"]["current_dir"].as_str())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| (!launch_cwd.is_empty()).then(|| PathBuf::from(launch_cwd)))
}

fn canonical_or_self(path: PathBuf) -> PathBuf {
    fs::canonicalize(&path).unwrap_or(path)
}

fn git_root(path: &Path) -> Option<PathBuf> {
    let canonical = canonical_or_self(path.to_path_buf());
    let mut dir = if canonical.is_file() {
        canonical.parent()?
    } else {
        canonical.as_path()
    };
    loop {
        if dir.join(".git").exists() {
            return Some(dir.to_path_buf());
        }
        dir = dir.parent()?;
    }
}

fn decoded_str(value: &Value) -> Option<String> {
    let raw = value.as_str()?;
    if raw.starts_with('"') {
        if let Ok(unwrapped) = serde_json::from_str::<String>(raw) {
            return Some(unwrapped);
        }
        return Some(raw.trim_start_matches('"').to_owned());
    }
    Some(raw.to_owned())
}

fn resolve_path(base: &Path, path: &str) -> Option<PathBuf> {
    if path.is_empty() || path.contains(['$', '`']) || path == "-" {
        return None;
    }
    if path == "~" {
        return dirs::home_dir();
    }
    if let Some(rest) = path.strip_prefix("~/") {
        return dirs::home_dir().map(|home| home.join(rest));
    }
    Some(base.join(path))
}

fn split_shell_segments(command: &str) -> Vec<&str> {
    let bytes = command.as_bytes();
    let mut segments = Vec::new();
    let mut start = 0usize;
    let mut quote: Option<u8> = None;
    let mut escaped = false;
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if escaped {
            escaped = false;
            i += 1;
            continue;
        }
        if b == b'\\' && quote != Some(b'\'') {
            escaped = true;
            i += 1;
            continue;
        }
        if let Some(q) = quote {
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match b {
            b'\'' | b'"' => {
                quote = Some(b);
                i += 1;
            }
            // Stop before a heredoc so embedded scripts cannot look like commands.
            b'<' if bytes.get(i + 1) == Some(&b'<') => {
                let seg = command[start..i].trim();
                if !seg.is_empty() {
                    segments.push(seg);
                }
                return segments;
            }
            b'&' if bytes.get(i + 1) == Some(&b'&') => {
                let seg = command[start..i].trim();
                if !seg.is_empty() {
                    segments.push(seg);
                }
                i += 2;
                start = i;
            }
            b'|' if bytes.get(i + 1) == Some(&b'|') => {
                let seg = command[start..i].trim();
                if !seg.is_empty() {
                    segments.push(seg);
                }
                i += 2;
                start = i;
            }
            b';' | b'\n' | b'|' => {
                let seg = command[start..i].trim();
                if !seg.is_empty() {
                    segments.push(seg);
                }
                i += 1;
                start = i;
            }
            _ => i += 1,
        }
    }
    let seg = command[start..].trim();
    if !seg.is_empty() {
        segments.push(seg);
    }
    segments
}

fn shell_tokens(segment: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_token = false;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for ch in segment.chars() {
        if escaped {
            current.push(ch);
            in_token = true;
            escaped = false;
            continue;
        }
        if ch == '\\' && quote != Some('\'') {
            escaped = true;
            in_token = true;
            continue;
        }
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            } else {
                current.push(ch);
            }
            continue;
        }
        match ch {
            '\'' | '"' => {
                quote = Some(ch);
                in_token = true;
            }
            c if c.is_whitespace() => {
                if in_token {
                    tokens.push(std::mem::take(&mut current));
                    in_token = false;
                }
            }
            _ => {
                current.push(ch);
                in_token = true;
            }
        }
    }
    if in_token {
        tokens.push(current);
    }
    tokens
}

fn is_env_assignment(token: &str) -> bool {
    let Some((name, _)) = token.split_once('=') else {
        return false;
    };
    !name.is_empty()
        && !name.as_bytes()[0].is_ascii_digit()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Extract the active target directory from a `run_command` shell string:
/// - `cd <dir>`
/// - `git worktree add <path>` (excluding detached baseline worktrees)
/// - mutating `git -C <dir> <subcommand>` (ignoring read-only inspections)
fn command_directory_target(base: &Path, command: &str) -> Option<PathBuf> {
    let mut shell_cwd = base.to_path_buf();
    let mut target: Option<PathBuf> = None;

    for segment in split_shell_segments(command) {
        let tokens = shell_tokens(segment);
        let mut idx = 0;
        while idx < tokens.len() && is_env_assignment(&tokens[idx]) {
            idx += 1;
        }
        let Some(cmd) = tokens.get(idx).map(String::as_str) else {
            continue;
        };
        if cmd == "cd" {
            let mut arg_idx = idx + 1;
            if tokens.get(arg_idx).map(String::as_str) == Some("--") {
                arg_idx += 1;
            }
            if let Some(raw_dir) = tokens.get(arg_idx) {
                if let Some(dir) = resolve_path(&shell_cwd, raw_dir) {
                    shell_cwd = dir.clone();
                    target = Some(dir);
                }
            }
        } else if cmd == "git" {
            let mut git_cwd = shell_cwd.clone();
            let mut had_dash_c = false;
            let mut valid = true;
            let mut i = idx + 1;
            while i < tokens.len() {
                let tok = tokens[i].as_str();
                if tok == "-C" {
                    let Some(next) = tokens.get(i + 1) else {
                        valid = false;
                        break;
                    };
                    let Some(dir) = resolve_path(&git_cwd, next) else {
                        valid = false;
                        break;
                    };
                    git_cwd = dir;
                    had_dash_c = true;
                    i += 2;
                } else if let Some(rest) = tok.strip_prefix("-C") {
                    let Some(dir) = resolve_path(&git_cwd, rest) else {
                        valid = false;
                        break;
                    };
                    git_cwd = dir;
                    had_dash_c = true;
                    i += 1;
                } else if matches!(
                    tok,
                    "-c" | "--git-dir" | "--work-tree" | "--namespace" | "--super-prefix" | "--config-env"
                ) {
                    i += 2;
                } else if tok.starts_with('-') {
                    i += 1;
                } else {
                    break;
                }
            }
            if !valid {
                continue;
            }
            let Some(subcommand) = tokens.get(i).map(String::as_str) else {
                continue;
            };
            if subcommand == "worktree" && tokens.get(i + 1).map(String::as_str) == Some("add") {
                let mut j = i + 2;
                let mut after_double_dash = false;
                let mut detached = false;
                let mut worktree_path = None;
                while j < tokens.len() {
                    let tok = tokens[j].as_str();
                    if !after_double_dash {
                        if tok == "--" {
                            after_double_dash = true;
                            j += 1;
                            continue;
                        }
                        if matches!(tok, "-d" | "--detach") {
                            detached = true;
                            break;
                        }
                        if matches!(tok, "-b" | "-B" | "--reason" | "--orphan") {
                            j += 2;
                            continue;
                        }
                        if tok.starts_with('-') {
                            j += 1;
                            continue;
                        }
                    }
                    worktree_path = Some(tok);
                    break;
                }
                if !detached {
                    if let Some(raw_path) = worktree_path {
                        if let Some(dir) = resolve_path(&git_cwd, raw_path) {
                            target = Some(dir);
                        }
                    }
                }
            } else if had_dash_c
                && matches!(
                    subcommand,
                    "add"
                        | "commit"
                        | "push"
                        | "checkout"
                        | "switch"
                        | "rebase"
                        | "merge"
                        | "cherry-pick"
                        | "reset"
                        | "stash"
                        | "am"
                        | "apply"
                )
            {
                target = Some(git_cwd);
            }
        }
    }

    target
}

impl AntigravityCwd {
    fn set_base(&mut self, base: Option<PathBuf>) {
        if self.base == base {
            return;
        }
        self.base_git_root = base.as_deref().and_then(git_root);
        self.base = base;
    }

    fn reset(&mut self) {
        self.active = None;
        self.pending = None;
        self.from_command = false;
    }

    fn observe_tool_call(&mut self, call: &Value) {
        let Some(base) = self.base.as_deref() else {
            return;
        };
        let args = &call["args"];
        match call["name"].as_str() {
            Some("run_command") => {
                if let Some(cmd) = decoded_str(&args["CommandLine"]) {
                    if let Some(dir) = command_directory_target(base, &cmd) {
                        self.consider_dir(dir);
                    }
                }
            }
            Some("edit_file" | "write_file") => {
                if let Some(raw_path) = decoded_str(&args["Path"]) {
                    if let Some(path) = resolve_path(base, &raw_path) {
                        if let Some(parent) = path.parent() {
                            self.consider_existing_ancestor(parent);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn consider_existing_ancestor(&mut self, mut dir: &Path) {
        while !dir.is_dir() {
            let Some(parent) = dir.parent() else {
                return;
            };
            dir = parent;
        }
        if let Some(root) = git_root(dir) {
            self.adopt_git_root(root);
            self.pending = None;
        }
    }

    fn consider_dir(&mut self, dir: PathBuf) {
        if dir.is_dir() {
            if let Some(root) = git_root(&dir) {
                self.adopt_git_root(root);
                self.pending = None;
            }
        } else {
            self.pending = Some(dir);
        }
    }

    fn adopt_git_root(&mut self, root: PathBuf) {
        if self
            .base_git_root
            .as_ref()
            .is_some_and(|base_root| *base_root == root)
        {
            self.active = self.base.clone();
            self.from_command = false;
        } else {
            self.active = Some(root);
            self.from_command = true;
        }
    }

    fn refresh(&mut self) -> (Option<PathBuf>, bool) {
        if let Some(pending) = self.pending.clone() {
            if pending.is_dir() {
                self.pending = None;
                if let Some(root) = git_root(&pending) {
                    self.adopt_git_root(root);
                }
            }
        }
        if self.active.as_ref().is_some_and(|dir| !dir.is_dir()) {
            self.active = self.base.clone();
            self.from_command = false;
        }
        (self.active.clone().or_else(|| self.base.clone()), self.from_command)
    }
}

fn read_full_tool_calls(path: &Path, step_index: u64) -> Option<Vec<Value>> {
    use std::io::BufRead;
    let file = fs::File::open(path).ok()?;
    let step_token = step_index.to_string();
    let mut found = None;
    for line in io::BufReader::new(file).lines().map_while(Result::ok) {
        if !line.contains("PLANNER_RESPONSE") || !line.contains(&step_token) {
            continue;
        }
        let Ok(entry) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if entry["type"] == "PLANNER_RESPONSE" && entry["step_index"].as_u64() == Some(step_index) {
            found = entry["tool_calls"].as_array().cloned();
        }
    }
    found
}

fn question_prompt(call: &Value) -> Option<ActivePrompt> {
    let raw = &call["args"]["questions"];
    let decoded;
    let questions = if let Some(s) = raw.as_str() {
        decoded = serde_json::from_str::<Value>(s).ok()?;
        decoded.as_array()?
    } else {
        raw.as_array()?
    };
    let questions = questions
        .iter()
        .filter_map(|q| {
            Some(Question {
                question: q["question"].as_str()?.to_owned(),
                multi_select: q["is_multi_select"].as_bool().unwrap_or(false),
                options: q["options"]
                    .as_array()?
                    .iter()
                    .filter_map(Value::as_str)
                    .map(|label| QuestionOption {
                        label: label.to_owned(),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            })
        })
        .collect::<Vec<_>>();
    (!questions.is_empty()).then_some(ActivePrompt::Question { questions })
}

/// Discard the environment and settings that agy appends to a user's request.
pub(crate) fn user_prompt(entry: &Value) -> Option<&str> {
    if entry["type"] != "USER_INPUT" {
        return None;
    }
    let text = entry["content"].as_str()?.trim();
    let prompt = match text.strip_prefix("<USER_REQUEST>") {
        Some(body) => body
            .rsplit_once("</USER_REQUEST>")
            .map_or(body, |(request, _)| request),
        None if !text.starts_with('<') => text,
        None => return None,
    }
    .trim();
    (!prompt.is_empty()).then_some(prompt)
}

/// Antigravity encodes each value inside `tool_calls[*].args` as a JSON string
/// (for example `"CommandLine": "\"gh pr ready 2349\""`). Unwrap those encoded
/// values so downstream command scanners, recaps, and scrollback see plain JSON.
fn decode_tool_args(args: &Value) -> Value {
    let Some(map) = args.as_object() else {
        return args.clone();
    };
    let decoded = map
        .iter()
        .map(|(k, v)| {
            let value = v
                .as_str()
                .and_then(|s| serde_json::from_str::<Value>(s).ok())
                .unwrap_or_else(|| v.clone());
            (k.clone(), value)
        })
        .collect();
    Value::Object(decoded)
}

fn background_command_id(content: &str) -> Option<&str> {
    let mut lines = content
        .lines()
        .skip_while(|s| s.starts_with("Created At: "));
    let id = lines
        .next()?
        .strip_prefix("Tool is running as a background task with task id: ")?;
    // Scheduled reminders share this header but never send a command result.
    if lines
        .next()
        .is_some_and(|s| s.starts_with("Task Description: Timer:"))
    {
        return None;
    }
    id.split_whitespace().next()
}

/// A finished or canceled command stops counting as active. Only finished
/// commands supply tool output to transcript readers.
fn task_result(content: &str) -> Option<(&str, Option<&str>)> {
    let body = &content[content.find("Task id \"")?..];
    let header = body.lines().next()?.strip_prefix("Task id \"")?;
    if let Some(id) = header.strip_suffix("\" was canceled with result:") {
        return Some((id, None));
    }
    let id = header.strip_suffix("\" finished with result:")?;
    let result = body
        .rsplit_once("</SYSTEM_MESSAGE>")
        .map_or(body, |(inner, _)| inner)
        .trim();
    Some((id, Some(result)))
}

pub(crate) fn visit_activity(entry: &Value, mut emit: impl FnMut(&str, &str)) {
    let content = entry["content"].as_str().unwrap_or("").trim();
    match entry["type"].as_str() {
        Some("PLANNER_RESPONSE") => {
            if !content.is_empty() {
                emit("assistant", content);
            }
            for call in entry["tool_calls"].as_array().into_iter().flatten() {
                if let Some(name) = call["name"].as_str() {
                    emit(
                        "tool",
                        &format!("{} {}", name, decode_tool_args(&call["args"])),
                    );
                }
            }
        }
        Some("GENERIC") if !content.is_empty() => emit("tool_result", content),
        Some("SYSTEM_MESSAGE") => {
            if let Some((_, Some(result))) = task_result(content) {
                emit("tool_result", result);
            }
        }
        Some("ERROR_MESSAGE") if !content.is_empty() => emit("error", content),
        _ => {}
    }
}

pub fn read_transcript(path: &Path, offset: u64) -> io::Result<(String, u64)> {
    use std::fmt::Write;
    let (lines, offset) = crate::jsonl::read_pass(fs::File::open(path)?, offset)?;
    let mut out = String::new();
    for entry in lines
        .iter()
        .filter_map(|s| serde_json::from_str::<Value>(s).ok())
    {
        if let Some(prompt) = user_prompt(&entry) {
            let _ = writeln!(out, "\n> {prompt}");
        } else {
            visit_activity(&entry, |kind, text| {
                if kind == "tool_result" && text.lines().count() > 1 {
                    let _ = writeln!(out, "  ⎿  {} lines", text.lines().count());
                } else {
                    let _ = writeln!(out, "\n● {text}");
                }
            });
        }
    }
    Ok((out, offset))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resumes_the_native_conversation_and_preserves_settings() {
        let platform = Antigravity::default();
        assert_eq!(PlatformKind::parse("gemini"), Some(platform.kind()));
        assert_eq!(platform.command(), "agy");
        let args = platform.spawn_args(vec!["--resume".into(), "chosen-id".into(), "--settings".into(),
            r#"{"statusLine":{"command":"my-status","stack_with_default":true},"permissions":{"ask":["command(*)"]}}"#.into()]);
        assert_eq!(&args[..3], ["--conversation", "chosen-id", "--settings"]);
        let settings = read_json(Path::new(&args[3])).unwrap();
        assert_eq!(settings["permissions"]["ask"][0], "command(*)");
        assert!(settings["statusLine"]["command"]
            .as_str()
            .unwrap()
            .contains("--forward | (my-status)"));
    }

    #[test]
    fn follows_the_cli_transcript_when_status_reports_the_app_directory() {
        use std::io::Write;
        let root = tempfile::tempdir().unwrap();
        let id = uuid::Uuid::new_v4().to_string();
        let snapshot = json!({"conversation_id": id, "agent_state":"tool_use",
            "transcript_path": root.path().join("missing-app-log")});
        let path = transcript_path(&snapshot, &id, Some(root.path())).unwrap();
        assert!(path.starts_with(root.path().join(".gemini/antigravity-cli/brain").join(&id)));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut log = fs::File::create(&path).unwrap();
        let mut history = History::default();
        let mut status = snapshot;
        status["transcript_path"] = json!(path);
        writeln!(log,"{}", json!({"type":"USER_INPUT","content":"<USER_REQUEST>\nChoose\n</USER_REQUEST>\n<ADDITIONAL_METADATA>ignored</ADDITIONAL_METADATA>"})).unwrap();
        writeln!(log,"{}",json!({"type":"PLANNER_RESPONSE","thinking":"private reasoning","tool_calls":[{"name":"ask_question","args":{"questions":r#"[{"question":"Which?","options":["Blue","Green"],"is_multi_select":false}]"#}}]})).unwrap();
        history.update(&status, "").unwrap();
        assert_eq!(history.stats.state, SessionState::Question);
        assert!(
            matches!(history.stats.active_prompt, Some(ActivePrompt::Question {ref questions}) if questions[0].options[1].label=="Green")
        );
        let (text, offset) = read_transcript(&path, 0).unwrap();
        assert!(
            text.contains("> Choose")
                && !text.contains("ADDITIONAL_METADATA")
                && !text.contains("private reasoning")
        );
        writeln!(log, "{}", json!({"type":"GENERIC","content":"Green"})).unwrap();
        writeln!(
            log,
            "{}",
            json!({"type":"PLANNER_RESPONSE","content":"You chose Green."})
        )
        .unwrap();
        status["agent_state"] = json!("idle");
        history.update(&status, "").unwrap();
        history.update(&status, "").unwrap();
        assert_eq!(
            (
                history.stats.prompts,
                history.stats.completions,
                history.stats.total_tool_calls()
            ),
            (1, 1, 1)
        );
        assert!(history.stats.active_prompt.is_none());
        assert_eq!(history.stats.state, SessionState::Complete);
        assert!(read_transcript(&path, offset)
            .unwrap()
            .0
            .contains("You chose Green."));
    }

    #[test]
    fn only_live_subagents_extend_an_idle_turn() {
        let platform = Antigravity::default();
        let state = |planner: &str| {
            let mut history = platform.history.lock().unwrap();
            history.stats.prompts = 1;
            history.update(&json!({"agent_state":planner}), "").unwrap();
            history.stats.state
        };
        platform.note_terminal_screen("auto · Gemini · 2 subagents · /agents · 1 task · /tasks\n");
        assert_eq!(state("working"), SessionState::Thinking);
        assert_eq!(state("idle"), SessionState::WaitingOnTasks);
        platform.note_terminal_screen("1 subagent · /agents\nauto · Gemini · 0 subagents · /agents");
        assert_eq!(state("idle"), SessionState::Complete);
    }

    #[test]
    fn idle_progress_reports_keep_only_this_turns_background_commands_active() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("transcript.jsonl");
        let mut log = fs::File::create(&path).unwrap();
        let mut history = History::default();
        let mut status = json!({
            "conversation_id": uuid::Uuid::new_v4().to_string(),
            "agent_state": "working",
            "transcript_path": path,
        });
        let mut append = |entry: Value| writeln!(log, "{entry}").unwrap();
        let start = |id: &str, description: &str| {
            json!({
                "type": "GENERIC", "status": "RUNNING",
                "content": format!("Created At: ...\nTool is running as a background task with task id: conv/{id}\nTask Description: {description}")
            })
        };
        let message = |text: &str| json!({"type": "SYSTEM_MESSAGE", "content": format!("[Message] content={text}\n")});
        append(json!({"type":"USER_INPUT","content":"Start a server"}));
        append(start("server", "python -m http.server"));
        append(json!({"type":"USER_INPUT","content":"Deploy and test"}));
        history.update(&status, "").unwrap();

        append(start("deploy", "deploy to staging"));
        append(start("test", "run tests"));
        append(start("timer", "Timer: 5m, Prompt: Check results"));
        append(json!({"type":"PLANNER_RESPONSE","content":"Both are running."}));
        status["agent_state"] = json!("idle");
        history.update(&status, "").unwrap();
        assert_eq!(history.stats.state, SessionState::WaitingOnTasks);
        assert!(history.stats.idle_since.is_none());
        assert!(history.stats.active_prompt.is_none());

        // With an artifact available, Antigravity reports "reviewing" instead
        // of "idle" both during a background command and after the last result.
        status["agent_state"] = json!("reviewing");
        history.update(&status, "").unwrap();
        assert_eq!(history.stats.state, SessionState::WaitingOnTasks);

        // Reopening this log in another process must not resurrect the same jobs.
        let mut reopened = History::default();
        reopened.update(&status, "").unwrap();
        assert_eq!(reopened.stats.state, SessionState::Complete);

        status["tool_confirmation_pending"] = json!(true);
        history.update(&status, "").unwrap();
        assert_eq!(history.stats.state, SessionState::Permission);
        status["tool_confirmation_pending"] = json!(false);
        append(message("Task id \"conv/test\" was canceled with result:"));
        append(message(
            "Background command is still running after 60s: deploy",
        ));
        history.update(&status, "").unwrap();
        assert_eq!(history.stats.state, SessionState::WaitingOnTasks);

        append(message(
            "Task id \"conv/deploy\" finished with result:\nCommand exited with code 0.",
        ));
        history.update(&status, "").unwrap();
        assert_eq!(history.stats.state, SessionState::Complete);
        assert!(history.stats.idle_since.is_some());
    }

    #[test]
    fn reads_native_title_from_conversation_summaries_db() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("conversation_summaries.db");
        let id = uuid::Uuid::new_v4().to_string();
        let empty_id = uuid::Uuid::new_v4().to_string();
        let sql = format!(
            "CREATE TABLE conversation_summaries (conversation_id text PRIMARY KEY, title text NOT NULL DEFAULT ''); \
             INSERT INTO conversation_summaries (conversation_id, title) VALUES ('{id}', 'Fix Autocomplete Suggestions'); \
             INSERT INTO conversation_summaries (conversation_id, title) VALUES ('{empty_id}', '   ');"
        );
        let status = match Command::new("sqlite3").arg(&db).arg(&sql).status() {
            Ok(status) => status,
            Err(_) => return, // Skip if sqlite3 CLI is unavailable in the test environment.
        };
        assert!(status.success());

        assert_eq!(
            read_conversation_title(&db, &id),
            Ok(Some("Fix Autocomplete Suggestions".to_string()))
        );
        assert_eq!(read_conversation_title(&db, &empty_id), Ok(None));
        assert_eq!(
            read_conversation_title(&db, &uuid::Uuid::new_v4().to_string()),
            Ok(None)
        );
        assert_eq!(read_conversation_title(&db, "not-a-uuid"), Ok(None));
    }

    #[test]
    fn keeps_ask_question_open_when_parallel_tool_completes_first() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("transcript.jsonl");
        let id = uuid::Uuid::new_v4().to_string();
        let status = json!({
            "conversation_id": id,
            "agent_state": "tool_use",
            "transcript_path": path,
        });
        let mut log = fs::File::create(&path).unwrap();
        let mut history = History::default();

        // Case 1: [update_steps, ask_question] where update_steps finishes first.
        writeln!(
            log,
            "{}",
            json!({"step_index": 0, "type": "USER_INPUT", "content": "<USER_REQUEST>\nAsk\n</USER_REQUEST>"})
        )
        .unwrap();
        writeln!(
            log,
            "{}",
            json!({
                "step_index": 1,
                "type": "PLANNER_RESPONSE",
                "tool_calls": [
                    {"name": "update_steps", "args": {"steps": []}},
                    {"name": "ask_question", "args": {"questions": r#"[{"question":"Layout?","options":["Compact","Expanded"],"is_multi_select":false}]"#}}
                ]
            })
        )
        .unwrap();
        writeln!(
            log,
            "{}",
            json!({"step_index": 2, "type": "GENERIC", "content": "Created At: ...\nOK"})
        )
        .unwrap();
        history.update(&status, "").unwrap();
        assert_eq!(history.stats.state, SessionState::Question);
        assert!(matches!(
            history.stats.active_prompt,
            Some(ActivePrompt::Question { ref questions })
                if questions.len() == 1 && questions[0].question == "Layout?"
        ));

        // Once ask_question finishes, it clears back to Thinking.
        writeln!(
            log,
            "{}",
            json!({"step_index": 3, "type": "GENERIC", "content": "A1: Compact"})
        )
        .unwrap();
        history.update(&status, "").unwrap();
        assert_eq!(history.stats.state, SessionState::Thinking);
        assert!(history.stats.active_prompt.is_none());

        // Case 2: [ask_question, update_steps] where ask_question is NOT the last call.
        writeln!(
            log,
            "{}",
            json!({
                "step_index": 4,
                "type": "PLANNER_RESPONSE",
                "tool_calls": [
                    {"name": "ask_question", "args": {"questions": r#"[{"question":"Theme?","options":["Dark","Light"],"is_multi_select":false}]"#}},
                    {"name": "update_steps", "args": {"steps": []}}
                ]
            })
        )
        .unwrap();
        history.update(&status, "").unwrap();
        assert_eq!(history.stats.state, SessionState::Question);
        assert!(matches!(
            history.stats.active_prompt,
            Some(ActivePrompt::Question { ref questions }) if questions[0].question == "Theme?"
        ));

        // Sibling finishes while ask_question is still waiting.
        writeln!(
            log,
            "{}",
            json!({"step_index": 5, "type": "GENERIC", "content": "OK"})
        )
        .unwrap();
        history.update(&status, "").unwrap();
        assert_eq!(history.stats.state, SessionState::Question);
        assert!(matches!(
            history.stats.active_prompt,
            Some(ActivePrompt::Question { ref questions }) if questions[0].question == "Theme?"
        ));
    }

    #[test]
    fn hydrates_truncated_ask_question_from_full_transcript() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("transcript.jsonl");
        let full_path = dir.path().join("transcript_full.jsonl");
        let id = uuid::Uuid::new_v4().to_string();
        let status = json!({
            "conversation_id": id,
            "agent_state": "tool_use",
            "transcript_path": path,
        });
        let mut log = fs::File::create(&path).unwrap();
        let mut full_log = fs::File::create(&full_path).unwrap();
        let mut history = History::default();

        writeln!(
            log,
            "{}",
            json!({
                "step_index": 37,
                "type": "PLANNER_RESPONSE",
                "truncated_fields": ["tool_calls"],
                "tool_calls": [
                    {"name": "update_steps", "args": {"steps": []}},
                    {"name": "ask_question", "args": {"questions": "[{\"question\":\"First?\",\"options\":[\"One\n<truncated 200 bytes>"}}
                ]
            })
        )
        .unwrap();
        // Sibling finishes before transcript_full.jsonl has flushed this step.
        writeln!(
            log,
            "{}",
            json!({"step_index": 38, "type": "GENERIC", "content": "OK"})
        )
        .unwrap();
        history.update(&status, "").unwrap();
        assert_eq!(history.stats.state, SessionState::Question);
        assert!(history.stats.active_prompt.is_none());
        let first_updated = history.stats.last_updated;

        // Now transcript_full.jsonl flushes the complete entry (array form).
        writeln!(
            full_log,
            "{}",
            json!({
                "step_index": 37,
                "type": "PLANNER_RESPONSE",
                "tool_calls": [
                    {"name": "update_steps", "args": {"steps": []}},
                    {
                        "name": "ask_question",
                        "args": {
                            "questions": [
                                {"question": "First?", "options": ["One", "Two"], "is_multi_select": false},
                                {"question": "Second?", "options": ["Alpha", "Beta"], "is_multi_select": true}
                            ]
                        }
                    }
                ]
            })
        )
        .unwrap();
        std::thread::sleep(Duration::from_millis(2));
        history.update(&status, "").unwrap();
        assert_eq!(history.stats.state, SessionState::Question);
        assert!(history.stats.last_updated != first_updated);
        assert!(matches!(
            history.stats.active_prompt,
            Some(ActivePrompt::Question { ref questions })
                if questions.len() == 2
                    && questions[0].question == "First?"
                    && questions[1].multi_select
        ));
    }

    #[test]
    fn bumps_last_updated_when_prompts_or_tools_change_while_thinking() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("transcript.jsonl");
        let id = uuid::Uuid::new_v4().to_string();
        let status = json!({
            "conversation_id": id,
            "agent_state": "working",
            "transcript_path": path,
        });
        let mut log = fs::File::create(&path).unwrap();
        let mut history = History::default();

        history.update(&status, "").unwrap();
        assert_eq!(history.stats.state, SessionState::Thinking);
        let t0 = history.stats.last_updated;

        std::thread::sleep(Duration::from_millis(2));
        writeln!(
            log,
            "{}",
            json!({"step_index": 0, "type": "USER_INPUT", "content": "<USER_REQUEST>\nFix it\n</USER_REQUEST>"})
        )
        .unwrap();
        history.update(&status, "").unwrap();
        let t1 = history.stats.last_updated;
        assert_eq!(history.stats.prompts, 1);
        assert!(t1 > t0);

        std::thread::sleep(Duration::from_millis(2));
        writeln!(
            log,
            "{}",
            json!({"step_index": 1, "type": "PLANNER_RESPONSE", "tool_calls": [{"name": "read_file", "args": {}}]})
        )
        .unwrap();
        history.update(&status, "").unwrap();
        let t2 = history.stats.last_updated;
        assert_eq!(history.stats.total_tool_calls(), 1);
        assert!(t2 > t1);
    }

    #[test]
    fn visit_activity_decodes_json_encoded_tool_args_and_finished_tasks() {
        let mut emitted = Vec::new();
        let entry = json!({
            "type": "PLANNER_RESPONSE",
            "tool_calls": [{
                "name": "run_command",
                "args": {
                    "BypassSandbox": "true",
                    "CommandLine": "\"gh pr create --title \\\"fix\\\"\"",
                    "WaitMsBeforeAsync": "5000"
                }
            }]
        });
        visit_activity(&entry, |kind, text| {
            emitted.push((kind.to_string(), text.to_string()));
        });
        assert_eq!(emitted.len(), 1);
        assert_eq!(emitted[0].0, "tool");
        assert!(
            emitted[0].1.contains(r#""CommandLine":"gh pr create --title \"fix\"""#),
            "decoded CommandLine should be a plain JSON string, got: {}",
            emitted[0].1
        );

        let mut task_emitted = Vec::new();
        let finished = json!({
            "type": "SYSTEM_MESSAGE",
            "content": "The following is a <SYSTEM_MESSAGE>.\n\n<SYSTEM_MESSAGE>\n[Message] timestamp=2026-12-04T18:20:00Z sender=conv/task-443 priority=MESSAGE_PRIORITY_HIGH content=Task id \"conv/task-443\" finished with result:\nCommand exited with code 0.\n\nCommand output:\nhttps://github.com/o/r/pull/2349\n</SYSTEM_MESSAGE>"
        });
        visit_activity(&finished, |kind, text| {
            task_emitted.push((kind.to_string(), text.to_string()));
        });
        assert_eq!(task_emitted.len(), 1);
        assert_eq!(task_emitted[0].0, "tool_result");
        assert!(task_emitted[0]
            .1
            .starts_with("Task id \"conv/task-443\" finished with result:"));
        assert!(task_emitted[0]
            .1
            .contains("https://github.com/o/r/pull/2349"));

        let mut reminder_emitted = Vec::new();
        let reminder = json!({
            "type": "SYSTEM_MESSAGE",
            "content": "<SYSTEM_MESSAGE>\n[Message] content=Background command is still running after 300s: gh pr checks 2349 --watch\n</SYSTEM_MESSAGE>"
        });
        visit_activity(&reminder, |kind, text| {
            reminder_emitted.push((kind.to_string(), text.to_string()));
        });
        assert!(reminder_emitted.is_empty());
    }

    #[test]
    fn follows_worktree_via_commands_and_edits_without_snapping_back_on_plain_commands() {
        use std::io::Write;

        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("portal");
        let worktree = repo.join(".worktrees/charlie-fix");
        let worktree_src = worktree.join("src");
        let other_worktree = repo.join(".worktrees/other-pr");
        let scratch = dir.path().join("scratch");
        fs::create_dir_all(repo.join(".git")).unwrap();
        fs::create_dir_all(&other_worktree).unwrap();
        fs::write(other_worktree.join(".git"), "gitdir: ../../.git/worktrees/other-pr").unwrap();
        fs::create_dir_all(&scratch).unwrap();

        let transcript = dir.path().join("transcript.jsonl");
        let id = uuid::Uuid::new_v4().to_string();
        let status = json!({
            "conversation_id": id,
            "agent_state": "working",
            "transcript_path": transcript,
        });
        let launch_cwd = repo.to_string_lossy().into_owned();
        let mut log = fs::File::create(&transcript).unwrap();
        let mut history = History::default();

        // Read-only `git -C` against another worktree does not hijack cwd.
        writeln!(
            log,
            "{}",
            json!({
                "type": "PLANNER_RESPONSE",
                "tool_calls": [{
                    "name": "run_command",
                    "args": {
                        "CommandLine": "\"GIT_CONFIG_GLOBAL=/dev/null git -C .worktrees/other-pr status -sb\""
                    }
                }]
            })
        )
        .unwrap();
        history.update(&status, &launch_cwd).unwrap();
        assert_eq!(history.stats.working_directory.as_deref(), Some(repo.as_path()));
        assert!(!history.stats.working_directory_from_command);

        // `git worktree add` logged before the directory appears on disk promotes
        // as soon as the worktree directory finishes creating.
        writeln!(
            log,
            "{}",
            json!({
                "type": "PLANNER_RESPONSE",
                "tool_calls": [{
                    "name": "run_command",
                    "args": {
                        "CommandLine": "\"git merge --ff-only origin/main && git worktree add .worktrees/charlie-fix sam/charlie-fix\""
                    }
                }]
            })
        )
        .unwrap();
        history.update(&status, &launch_cwd).unwrap();
        assert_eq!(history.stats.working_directory.as_deref(), Some(repo.as_path()));

        fs::create_dir_all(&worktree_src).unwrap();
        fs::write(worktree.join(".git"), "gitdir: ../../.git/worktrees/charlie-fix").unwrap();
        history.update(&status, &launch_cwd).unwrap();
        let expected_worktree = canonical_or_self(worktree.clone());
        assert_eq!(
            history.stats.working_directory.as_deref(),
            Some(expected_worktree.as_path())
        );
        assert!(history.stats.working_directory_from_command);

        // Plain commands (no `cd`), scratch edits, non-git `cd`, detached
        // baseline worktrees, and heredocs all keep the active worktree.
        writeln!(
            log,
            "{}",
            json!({
                "type": "PLANNER_RESPONSE",
                "tool_calls": [
                    {"name": "run_command", "args": {"CommandLine": "\"gh pr checks 2349 --watch\""}},
                    {"name": "edit_file", "args": {"Path": json!(scratch.join("pr-body.md")).to_string()}},
                    {"name": "run_command", "args": {"CommandLine": json!(format!("cd {} && ls", scratch.display())).to_string()}},
                    {"name": "run_command", "args": {"CommandLine": "\"git worktree add --detach .worktrees/other-pr origin/main\""}},
                    {"name": "run_command", "args": {"CommandLine": json!(format!("python3 - <<'PY'\ncd {}\nPY", repo.display())).to_string()}}
                ]
            })
        )
        .unwrap();
        history.update(&status, &launch_cwd).unwrap();
        assert_eq!(
            history.stats.working_directory.as_deref(),
            Some(expected_worktree.as_path())
        );

        // Editing a file back in the main checkout returns to the launch root.
        writeln!(
            log,
            "{}",
            json!({
                "type": "PLANNER_RESPONSE",
                "tool_calls": [{
                    "name": "edit_file",
                    "args": {"Path": json!(repo.join("src/index.ts")).to_string()}
                }]
            })
        )
        .unwrap();
        history.update(&status, &launch_cwd).unwrap();
        assert_eq!(history.stats.working_directory.as_deref(), Some(repo.as_path()));
        assert!(!history.stats.working_directory_from_command);

        // Editing a file inside the worktree moves back into it, and removing
        // the worktree directory falls back cleanly to the launch root.
        writeln!(
            log,
            "{}",
            json!({
                "type": "PLANNER_RESPONSE",
                "tool_calls": [{
                    "name": "edit_file",
                    "args": {"Path": json!(worktree_src.join("builder.ts")).to_string()}
                }]
            })
        )
        .unwrap();
        history.update(&status, &launch_cwd).unwrap();
        assert_eq!(
            history.stats.working_directory.as_deref(),
            Some(expected_worktree.as_path())
        );
        assert!(history.stats.working_directory_from_command);

        fs::remove_dir_all(&worktree).unwrap();
        history.update(&status, &launch_cwd).unwrap();
        assert_eq!(history.stats.working_directory.as_deref(), Some(repo.as_path()));
        assert!(!history.stats.working_directory_from_command);
    }

    #[test]
    fn counts_checkpoint_compactions_with_timestamp_and_resets_on_truncation() {
        use std::io::Write;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("transcript.jsonl");
        let id = uuid::Uuid::new_v4().to_string();
        let status = json!({
            "conversation_id": id,
            "agent_state": "working",
            "transcript_path": path,
        });
        let mut log = fs::File::create(&path).unwrap();
        let mut history = History::default();

        history.update(&status, "").unwrap();
        let t0 = history.stats.last_updated;
        assert_eq!(history.stats.compressions, 0);

        // In-progress checkpoints are ignored until DONE.
        writeln!(
            log,
            "{}",
            json!({
                "step_index": 300,
                "source": "SYSTEM",
                "type": "CHECKPOINT",
                "status": "RUNNING",
                "created_at": "2026-12-04T20:53:00Z",
                "content": "# Resuming from a compaction"
            })
        )
        .unwrap();
        history.update(&status, "").unwrap();
        assert_eq!(history.stats.compressions, 0);

        std::thread::sleep(Duration::from_millis(2));
        writeln!(
            log,
            "{}",
            json!({
                "step_index": 301,
                "source": "SYSTEM",
                "type": "CHECKPOINT",
                "status": "DONE",
                "created_at": "2026-12-04T20:53:05Z",
                "content": "# Resuming from a compaction\n\nSummary body."
            })
        )
        .unwrap();
        writeln!(
            log,
            "{}",
            json!({
                "step_index": 808,
                "source": "SYSTEM",
                "type": "CHECKPOINT",
                "status": "DONE",
                "created_at": "2026-12-04T21:50:46Z",
                "content": "# Resuming from a compaction\n\nSecond summary."
            })
        )
        .unwrap();
        history.update(&status, "").unwrap();
        assert_eq!(history.stats.compressions, 2);
        assert!(history.stats.last_updated > t0);
        let expected_ts = chrono::DateTime::parse_from_rfc3339("2026-12-04T21:50:46Z")
            .unwrap()
            .timestamp_millis() as f64
            / 1000.0;
        assert_eq!(history.stats.compressions_changed_at, Some(expected_ts));
        assert!(
            read_transcript(&path, 0).unwrap().0.is_empty(),
            "compaction checkpoints should not pollute scrollback"
        );

        // Truncating/replacing the log resets compaction count and timestamp.
        fs::write(&path, "").unwrap();
        history.update(&status, "").unwrap();
        assert_eq!(history.stats.compressions, 0);
        assert_eq!(history.stats.compressions_changed_at, None);
    }

    #[test]
    fn ask_question_advances_completion_time_without_incrementing_completions() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("transcript.jsonl");
        let mut log = fs::File::create(&path).unwrap();
        let status = json!({
            "conversation_id": uuid::Uuid::new_v4().to_string(),
            "agent_state": "tool_use",
            "transcript_path": path,
        });

        let ts = |s: &str| {
            chrono::DateTime::parse_from_rfc3339(s)
                .unwrap()
                .timestamp_millis() as f64
                / 1000.0
        };

        writeln!(
            log,
            "{}",
            json!({"step_index": 1, "type": "USER_INPUT", "created_at": "2026-12-10T02:00:00Z", "content": "Start"})
        )
        .unwrap();
        writeln!(
            log,
            "{}",
            json!({"step_index": 2, "type": "PLANNER_RESPONSE", "created_at": "2026-12-10T02:18:28Z", "content": "Done."})
        )
        .unwrap();
        writeln!(
            log,
            "{}",
            json!({"step_index": 3, "type": "USER_INPUT", "created_at": "2026-12-11T22:43:09Z", "content": "ok re-ask please"})
        )
        .unwrap();
        writeln!(
            log,
            "{}",
            json!({
                "step_index": 4,
                "type": "PLANNER_RESPONSE",
                "created_at": "2026-12-11T22:43:11Z",
                "tool_calls": [{
                    "name": "ask_question",
                    "args": {
                        "questions": [{
                            "question": "Which option?",
                            "options": ["One", "Two"]
                        }]
                    }
                }]
            })
        )
        .unwrap();

        // Replaying a resumed session picks up the ask_question timestamp while
        // keeping the completion count at 1.
        let mut history = History::default();
        history.update(&status, "").unwrap();
        assert_eq!(history.stats.completions, 1);
        assert_eq!(history.stats.state, SessionState::Question);
        assert_eq!(
            history.stats.completions_changed_at,
            Some(ts("2026-12-11T22:43:11Z"))
        );
        assert_eq!(
            history.stats.active_question_at,
            Some(ts("2026-12-11T22:43:11Z"))
        );

        // Answering the question clears active_question_at but preserves completions_changed_at.
        writeln!(
            log,
            "{}",
            json!({"step_index": 5, "type": "GENERIC", "created_at": "2026-12-11T22:44:00Z", "content": "A1: One"})
        )
        .unwrap();
        let working = json!({
            "conversation_id": status["conversation_id"],
            "agent_state": "working",
            "transcript_path": path,
        });
        history.update(&working, "").unwrap();
        assert_eq!(history.stats.state, SessionState::Thinking);
        assert_eq!(history.stats.completions, 1);
        assert_eq!(history.stats.active_question_at, None);
        assert_eq!(
            history.stats.completions_changed_at,
            Some(ts("2026-12-11T22:43:11Z"))
        );

        // A follow-up question in the same turn advances the clock again without incrementing completions.
        writeln!(
            log,
            "{}",
            json!({
                "step_index": 6,
                "type": "PLANNER_RESPONSE",
                "created_at": "2026-12-11T22:46:31Z",
                "tool_calls": [{
                    "name": "ask_question",
                    "args": {
                        "questions": [{
                            "question": "Next question?",
                            "options": ["Yes", "No"]
                        }]
                    }
                }]
            })
        )
        .unwrap();
        history.update(&status, "").unwrap();
        assert_eq!(history.stats.completions, 1);
        assert_eq!(
            history.stats.completions_changed_at,
            Some(ts("2026-12-11T22:46:31Z"))
        );
        assert_eq!(
            history.stats.active_question_at,
            Some(ts("2026-12-11T22:46:31Z"))
        );
    }

    #[test]
    #[ignore = "Read-only live audit; set CRABIGATOR_ANTIGRAVITY_TRANSCRIPT and CRABIGATOR_ANTIGRAVITY_CWD"]
    fn audit_live_antigravity_cwd() {
        let transcript = std::env::var("CRABIGATOR_ANTIGRAVITY_TRANSCRIPT").unwrap();
        let launch_cwd = std::env::var("CRABIGATOR_ANTIGRAVITY_CWD").unwrap();
        let status = json!({
            "conversation_id": uuid::Uuid::new_v4().to_string(),
            "agent_state": "idle",
            "transcript_path": transcript,
        });
        let mut history = History::default();
        // Drain multi-pass transcripts (> 512 KiB).
        let mut prev_offset = None;
        while prev_offset != Some(history.offset) {
            prev_offset = Some(history.offset);
            history.update(&status, &launch_cwd).unwrap();
        }
        eprintln!(
            "resolved working_directory={:?} from_command={} compressions={} compressions_changed_at={:?}",
            history.stats.working_directory,
            history.stats.working_directory_from_command,
            history.stats.compressions,
            history.stats.compressions_changed_at
        );
    }
}
