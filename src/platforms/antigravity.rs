//! Google Antigravity CLI reports its active conversation and agent state to a
//! status-line command. Each wrapped CLI gets a private snapshot, including
//! when several panes run in the same checkout or switch conversations.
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

#[derive(Default)]
struct History {
    stats: PlatformStats,
    offset: u64,
    awaiting_reply: bool,
    pending_tool: Option<Value>,
    title_db_stamp: Option<DbStamp>,
    last_title_check: Option<Instant>,
}

#[cfg(not(windows))]
fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

#[cfg(windows)]
fn quote(value: &str) -> String {
    format!("\"{value}\"")
}

/// The CLI runs this short-lived command on each status change. Publish a
/// complete snapshot before passing the original input to a user's status line.
pub fn save_status(dir: &Path, forward: bool) -> Result<()> {
    use std::io::{Read, Write};
    let mut input = Vec::new();
    io::stdin().read_to_end(&mut input)?;
    let mut value: Value = serde_json::from_slice(&input)?;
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

    fn load_stats(&self, _cwd: &str) -> Result<PlatformStats> {
        let mut history = self.history.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(snapshot) = self
            .directory
            .get()
            .and_then(|d| read_json(&d.path().join("status.json")))
        {
            history.update(&snapshot)?;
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

    fn update(&mut self, snapshot: &Value) -> io::Result<()> {
        let home = dirs::home_dir();
        let id = snapshot["conversation_id"]
            .as_str()
            .filter(|s| uuid::Uuid::parse_str(s).is_ok());
        let path = id.and_then(|id| transcript_path(snapshot, id, home.as_deref()));
        if self.stats.native_session_id.as_deref() != id {
            *self = History::default();
            self.stats.native_session_id = id.map(str::to_owned);
            if let Some(id) = id {
                super::link_session_dir(id);
            }
        }
        self.refresh_native_title(id, home.as_deref());
        self.stats.transcript_path = path.as_ref().map(|p| p.to_string_lossy().into_owned());
        if let Some(file) = path.and_then(|p| fs::File::open(p).ok()) {
            if file.metadata()?.len() < self.offset {
                self.offset = 0;
                self.stats.prompts = 0;
                self.stats.completions = 0;
                self.stats.tools.clear();
                self.stats.tool_timestamps.clear();
                self.awaiting_reply = false;
            }
            let (lines, offset) = crate::jsonl::read_pass(file, self.offset)?;
            for entry in lines
                .iter()
                .filter_map(|s| serde_json::from_str::<Value>(s).ok())
            {
                self.count(&entry);
            }
            self.offset = offset;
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
        let state = if snapshot["tool_confirmation_pending"] == true {
            let call = self.pending_tool.as_ref();
            stats.active_prompt = Some(ActivePrompt::Permission {
                tool_name: call
                    .and_then(|c| c["name"].as_str())
                    .unwrap_or("Antigravity")
                    .to_owned(),
                tool_input: call.and_then(|c| c.get("args")).cloned(),
            });
            SessionState::Permission
        } else if snapshot["agent_state"] == "tool_use"
            && self
                .pending_tool
                .as_ref()
                .is_some_and(|c| c["name"] == "ask_question")
        {
            stats.active_prompt = self.pending_tool.as_ref().and_then(question_prompt);
            SessionState::Question
        } else {
            match snapshot["agent_state"].as_str() {
                Some("working" | "tool_use" | "reviewing") => SessionState::Thinking,
                Some("idle" | "error") if stats.prompts > 0 => SessionState::Complete,
                _ => SessionState::Ready,
            }
        };
        if stats.state != state {
            let now = chrono::Utc::now().timestamp_millis() as f64 / 1000.0;
            stats.last_updated = Some(now);
            stats.idle_since = (state == SessionState::Complete).then_some(now);
            stats.state = state;
        }
        Ok(())
    }

    fn count(&mut self, entry: &Value) {
        let time = entry["created_at"]
            .as_str()
            .and_then(|v| chrono::DateTime::parse_from_rfc3339(v).ok())
            .map(|d| d.timestamp_millis() as f64 / 1000.0);
        if matches!(
            entry["type"].as_str(),
            Some("GENERIC" | "USER_INPUT" | "PLANNER_RESPONSE" | "ERROR_MESSAGE")
        ) {
            self.pending_tool = None;
        }
        if user_prompt(entry).is_some() {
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
        self.pending_tool = calls.last().cloned();
        for call in calls {
            if let Some(name) = call["name"].as_str() {
                *self.stats.tools.entry(name.to_owned()).or_default() += 1;
                self.stats.tool_timestamps.extend(time);
            }
        }
        if self.awaiting_reply
            && calls.is_empty()
            && entry["content"]
                .as_str()
                .is_some_and(|s| !s.trim().is_empty())
        {
            self.stats.completions += 1;
            self.stats.completions_changed_at = time;
            self.awaiting_reply = false;
        }
    }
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

pub(crate) fn visit_activity(entry: &Value, mut emit: impl FnMut(&str, &str)) {
    let content = entry["content"].as_str().unwrap_or("").trim();
    match entry["type"].as_str() {
        Some("PLANNER_RESPONSE") => {
            if !content.is_empty() {
                emit("assistant", content);
            }
            for call in entry["tool_calls"].as_array().into_iter().flatten() {
                if let Some(name) = call["name"].as_str() {
                    emit("tool", &format!("{} {}", name, call["args"]));
                }
            }
        }
        Some("GENERIC") if !content.is_empty() => emit("tool_result", content),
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
        history.update(&status).unwrap();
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
        history.update(&status).unwrap();
        history.update(&status).unwrap();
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
}
