use std::time::{Instant, SystemTime, UNIX_EPOCH};

use crate::platforms::{ActivePrompt, Platform, PlatformKind, PlatformStats, SessionState};
use crate::ui::sparkline::bin_timestamps;

#[derive(Clone, Debug, PartialEq)]
struct QuestionClock {
    /// Structured questions of the active prompt, or `None` for an unstructured
    /// `SessionState::Question` (before structured prompt metadata arrives).
    request: Option<Vec<crate::platforms::Question>>,
    /// Prompt count when this question request opened.
    prompt_count: u32,
    /// True after state leaves Question (or switches to Permission/ExitPlan).
    lapsed: bool,
    /// Question page indices already shown in this request.
    pages: Vec<usize>,
    /// Unix timestamp (seconds) of the newest unseen page shown in this request.
    at: f64,
}

#[derive(Clone, Debug)]
pub struct SessionStats {
    pub work_seconds: u64,
    /// Base accumulated thinking time (before current thinking session)
    thinking_base: u64,
    /// Stats from the platform's hook system
    pub platform_stats: PlatformStats,
    /// Timestamp of last platform stats check
    last_stats_check: f64,
    session_start: Instant,
    /// Unix timestamp when session started (for sparkline binning)
    session_start_unix: f64,
    /// Instant when thinking started (None when not thinking)
    thinking_since: Option<Instant>,
    /// Previous prompts count (for change detection)
    last_prompts: u32,
    /// Unix timestamp when prompts last changed
    pub prompts_changed_at: Option<f64>,
    /// Previous completions count (for change detection)
    last_completions: u32,
    /// Unix timestamp when completions last changed
    pub completions_changed_at: Option<f64>,
    /// Tracks which question pages have already advanced the completion clock.
    question_clock: Option<QuestionClock>,
    /// Previous compressions count (for change detection)
    last_compressions: u32,
    /// Unix timestamp when compressions last changed
    pub compressions_changed_at: Option<f64>,
    /// Whether the user interrupted during thinking (ESC/Ctrl+C)
    /// Cleared when platform reports a new state
    interrupted: bool,
    /// Terminal title currently has Braille spinner prefix (real-time from PTY)
    title_has_spinner: bool,
    /// Screen content shows "Esc to cancel" after last ❯ prompt
    screen_shows_input_wait: bool,
    /// The input wait on screen is a question dialog, not a permission request.
    screen_input_wait_is_question: bool,
    /// Codex is showing a native question menu that may not exist in its log.
    screen_shows_question: bool,
    /// Prompt metadata inferred from the screen when the platform log has none.
    screen_active_prompt: Option<ActivePrompt>,
    /// Codex is running its startup self-update command before restarting.
    screen_updating: bool,
    /// Suppress screen→Permission override after hook transitions away from interactive.
    /// Set when hooks go from Permission/Question → Thinking/Complete; cleared on next
    /// PermissionRequest. Prevents PTY output from resurrecting a stale Permission state
    /// after the user has already answered the prompt.
    screen_override_cooldown: bool,
}

impl SessionStats {
    /// Rebuild the numbers the status bar shows from a published mirror.
    ///
    /// The attach view uses this so its stats column matches the original
    /// session without sharing that session's live clocks.
    pub(crate) fn from_published(
        work_seconds: u64,
        thinking_seconds: u64,
        platform_stats: crate::platforms::PlatformStats,
        prompts_changed_at: Option<f64>,
        completions_changed_at: Option<f64>,
        compressions_changed_at: Option<f64>,
    ) -> Self {
        let mut stats = Self::new();
        stats.work_seconds = work_seconds;
        stats.thinking_base = thinking_seconds;
        stats.platform_stats = platform_stats;
        stats.prompts_changed_at = prompts_changed_at;
        stats.completions_changed_at = completions_changed_at;
        stats.compressions_changed_at = compressions_changed_at;
        stats
    }

    pub fn new() -> Self {
        let now_unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs_f64();
        Self {
            work_seconds: 0,
            thinking_base: 0,
            platform_stats: PlatformStats::default(),
            last_stats_check: 0.0,
            session_start: Instant::now(),
            session_start_unix: now_unix,
            thinking_since: None,
            last_prompts: 0,
            prompts_changed_at: None,
            last_completions: 0,
            completions_changed_at: None,
            question_clock: None,
            last_compressions: 0,
            compressions_changed_at: None,
            interrupted: false,
            title_has_spinner: false,
            screen_shows_input_wait: false,
            screen_input_wait_is_question: false,
            screen_shows_question: false,
            screen_active_prompt: None,
            screen_updating: false,
            screen_override_cooldown: false,
        }
    }

    /// Mark as interrupted (called when ESC/Ctrl+C during thinking)
    pub fn set_interrupted(&mut self) {
        self.interrupted = true;
    }

    /// Clear a local interrupt flag (for example after the child CLI respawns).
    pub fn clear_interrupted(&mut self) {
        self.interrupted = false;
    }

    /// Mark whether the assistant CLI is running an interactive startup update.
    /// Returns true when the state changed.
    pub fn set_screen_updating(&mut self, updating: bool) -> bool {
        let changed = self.screen_updating != updating;
        self.screen_updating = updating;
        changed
    }

    /// Update title spinner state (called from write_pty_output on every title change)
    pub fn set_title_spinner(&mut self, has_spinner: bool, platform: PlatformKind) {
        // Codex spins its title while connecting at startup, before any turn.
        // Its rollout moves Ready to Thinking when real work starts.
        self.title_has_spinner = has_spinner
            && !(platform == PlatformKind::Codex
                && self.platform_stats.state == SessionState::Ready);
    }

    /// Update screen input-wait state (called from handle_pty_output_capture).
    /// `question` says the wait is a question dialog.
    pub fn set_screen_input_wait(&mut self, waiting: bool, question: bool) {
        self.screen_shows_input_wait = waiting;
        self.screen_input_wait_is_question = waiting && question;
        if !waiting && !self.screen_shows_question {
            self.screen_override_cooldown = false;
        }
    }

    /// Update the question signal and optional prompt inferred from the screen.
    /// Returns true when either value changed.
    pub fn set_screen_question(
        &mut self,
        waiting: bool,
        active_prompt: Option<ActivePrompt>,
    ) -> bool {
        let changed =
            self.screen_shows_question != waiting || self.screen_active_prompt != active_prompt;
        self.screen_shows_question = waiting;
        self.screen_active_prompt = if waiting { active_prompt } else { None };
        if !waiting && !self.screen_shows_input_wait {
            self.screen_override_cooldown = false;
        }
        changed
    }

    /// Return prompt data from the platform log, falling back to screen data.
    pub fn active_prompt(&self) -> Option<&ActivePrompt> {
        self.platform_stats
            .active_prompt
            .as_ref()
            .or(self.screen_active_prompt.as_ref())
    }

    /// Get the effective session state (considering secondary signal overrides)
    pub fn effective_state(&self) -> SessionState {
        if self.interrupted {
            return SessionState::Interrupted;
        }

        let hook_state = self.platform_stats.state;

        // Codex renders plan approval as a native menu without a function call.
        // Treat the visible menu as a question while it is on screen.
        if self.screen_shows_question && !self.screen_override_cooldown {
            return SessionState::Question;
        }

        // Show Thinking while Codex runs its startup self-update command.
        if self.screen_updating {
            return SessionState::Thinking;
        }

        // Spinner active but hooks don't say Thinking → override to Thinking.
        // Grok keeps a title spinner while a question or permission card is
        // waiting, so those states must win.
        if self.title_has_spinner
            && !hook_state.is_working()
            && !matches!(hook_state, SessionState::Permission | SessionState::Question)
        {
            return SessionState::Thinking;
        }

        // Screen shows "Esc to cancel" but hooks say Thinking → override to
        // Permission, or Question when the screen shows a question dialog.
        // Skip this override during cooldown (after user answered a permission/question),
        // because the screen lags 0.5-2s behind the hook state machine and would
        // resurrect a stale Permission state.
        if self.screen_shows_input_wait
            && hook_state == SessionState::Thinking
            && !self.screen_override_cooldown
        {
            return if self.screen_input_wait_is_question {
                SessionState::Question
            } else {
                SessionState::Permission
            };
        }

        hook_state
    }

    /// Called each tick to update session time and thinking time
    pub fn tick(&mut self) {
        self.work_seconds = self.session_start.elapsed().as_secs();

        // The same clock covers the main reply and its outstanding tasks.
        if self.effective_state().is_working() {
            if self.thinking_since.is_none() {
                // Just started thinking - start the timer
                self.thinking_since = Some(Instant::now());
            }
        } else if let Some(since) = self.thinking_since.take() {
            // Stopped thinking - add elapsed to base
            self.thinking_base += since.elapsed().as_secs();
        }
    }

    /// Get total thinking time (base + current session if thinking)
    pub fn thinking_seconds(&self) -> u64 {
        self.thinking_base
            + self
                .thinking_since
                .map(|s| s.elapsed().as_secs())
                .unwrap_or(0)
    }

    /// Advance `completions_changed_at` when a new question request or an
    /// unseen question page is shown, without incrementing `completions`.
    /// Returns true when `completions_changed_at` changed.
    pub fn observe_question_clock(
        &mut self,
        question_screen: Option<&crate::parsers::QuestionScreen>,
        question_ui: Option<&str>,
    ) -> bool {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs_f64();
        self.observe_question_clock_at(question_screen, question_ui, now)
    }

    pub(crate) fn observe_question_clock_at(
        &mut self,
        question_screen: Option<&crate::parsers::QuestionScreen>,
        question_ui: Option<&str>,
        now: f64,
    ) -> bool {
        if self.effective_state() != SessionState::Question {
            if let Some(clock) = self.question_clock.as_mut() {
                clock.lapsed = true;
            }
            return false;
        }

        let (request, page) = match self.active_prompt().cloned() {
            Some(ActivePrompt::Permission { .. } | ActivePrompt::ExitPlan) => {
                if let Some(clock) = self.question_clock.as_mut() {
                    clock.lapsed = true;
                }
                return false;
            }
            Some(ActivePrompt::Question { questions }) => {
                if questions.is_empty()
                    || question_ui == Some("codex_confirm")
                    || matches!(
                        question_screen,
                        Some(crate::parsers::QuestionScreen::Review { .. })
                    )
                {
                    return false;
                }
                let page = crate::cloud::shown_question(&questions, question_screen).unwrap_or(0);
                if page >= questions.len() {
                    return false;
                }
                (Some(questions), page)
            }
            None => {
                if question_ui == Some("codex_confirm")
                    || matches!(
                        question_screen,
                        Some(crate::parsers::QuestionScreen::Review { .. })
                    )
                {
                    return false;
                }
                (None, 0)
            }
        };

        let turn = self.platform_stats.prompts;
        let is_fresh = match self.question_clock.as_ref() {
            None => true,
            Some(prev) => {
                let same_open_upgrade =
                    prev.request.is_none() && !prev.lapsed && request.is_some();
                prev.prompt_count != turn
                    || (prev.lapsed && (prev.request.is_none() || request.is_none()))
                    || (!same_open_upgrade
                        && prev.request.is_some()
                        && request.is_some()
                        && prev.request != request)
            }
        };

        let at = if is_fresh {
            // Transcript-backed platforms supply the question's real log timestamp
            // so resuming an already-open question keeps its true age.
            let from_transcript = matches!(
                self.platform_stats.active_prompt,
                Some(ActivePrompt::Question { .. })
            )
            .then_some(self.platform_stats.active_question_at)
            .flatten();
            let candidate = from_transcript.unwrap_or(now);
            let prev_at = self.question_clock.as_ref().map(|c| c.at).unwrap_or(0.0);
            let at = candidate.max(prev_at);
            self.question_clock = Some(QuestionClock {
                request,
                prompt_count: turn,
                lapsed: false,
                pages: vec![page],
                at,
            });
            at
        } else {
            let clock = self.question_clock.as_mut().unwrap();
            if clock.request.is_none() && request.is_some() {
                clock.request = request;
            }
            clock.lapsed = false;
            if clock.pages.contains(&page) {
                return false;
            }
            clock.pages.push(page);
            clock.at = now.max(clock.at);
            clock.at
        };

        if self.completions_changed_at.is_none_or(|cur| at > cur) {
            self.completions_changed_at = Some(at);
            true
        } else {
            false
        }
    }

    /// Refresh platform stats from the platform's data source
    pub fn refresh_platform_stats(&mut self, platform: &dyn Platform, cwd: &str) {
        if let Ok(mut stats) = platform.load_stats(cwd) {
            // The context window and native conversation title can move without
            // the rest of the stats (statusline or conversation DB updates).
            let context = stats.context;
            let native_title = stats.native_title.clone();
            // Only update if stats have changed
            let last_updated = stats.last_updated.unwrap_or(0.0);
            if last_updated > self.last_stats_check {
                self.last_stats_check = last_updated;

                // Clear interrupted flag when any hook event occurs
                // (e.g., user submitted new prompt, Stop event, tool use, etc.)
                // This handles the case where state stays "thinking" after interrupt + new prompt
                self.interrupted = false;

                // When hooks report a state change, clear screen-based signal overrides.
                // Hooks are the authoritative source — they fire synchronously with Claude
                // Code's state machine. Screen content (title spinner, "Esc to cancel")
                // lags behind by 0.5–2s, and the effective_state() overrides can mask real
                // transitions, causing:
                //   - New permission prompts to be invisible on the dashboard (eff stays
                //     "permission" from the screen override through the real permission)
                //   - Stale permission state after answering (screen still has "Esc to cancel")
                //   - Delayed question detection (spinner override keeps eff as "thinking")
                if stats.state != self.platform_stats.state {
                    self.screen_shows_input_wait = false;
                    self.screen_input_wait_is_question = false;
                    self.title_has_spinner = false;

                    let was_interactive = matches!(
                        self.platform_stats.state,
                        SessionState::Permission | SessionState::Question
                    );
                    let is_interactive = matches!(
                        stats.state,
                        SessionState::Permission | SessionState::Question
                    );

                    if was_interactive && !is_interactive {
                        // User answered a prompt — suppress screen override to prevent
                        // "Esc to cancel" from resurrecting a stale Permission state
                        self.screen_override_cooldown = true;
                    } else if is_interactive {
                        // New prompt arriving — allow screen override again
                        self.screen_override_cooldown = false;
                    }
                }

                // Track when prompts/completions change
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs_f64();

                let conversation_switched = (self.platform_stats.transcript_path.is_some()
                    && stats.transcript_path.is_some()
                    && self.platform_stats.transcript_path != stats.transcript_path)
                    || (self.platform_stats.native_session_id.is_some()
                        && stats.native_session_id.is_some()
                        && self.platform_stats.native_session_id != stats.native_session_id);

                if conversation_switched {
                    self.question_clock = None;
                    self.last_prompts = stats.prompts;
                    if stats.prompts_changed_at.is_some() || stats.prompts == 0 {
                        self.prompts_changed_at = stats.prompts_changed_at;
                    }
                    self.last_completions = stats.completions;
                    if stats.completions_changed_at.is_some() || stats.completions == 0 {
                        self.completions_changed_at = stats.completions_changed_at;
                    }
                    self.last_compressions = stats.compressions;
                    if stats.compressions_changed_at.is_some() || stats.compressions == 0 {
                        self.compressions_changed_at = stats.compressions_changed_at;
                    }
                } else {
                    if stats.prompts != self.last_prompts {
                        self.last_prompts = stats.prompts;
                        self.prompts_changed_at = Some(stats.prompts_changed_at.unwrap_or(now));
                    }

                    if stats.completions != self.last_completions {
                        self.last_completions = stats.completions;
                        self.completions_changed_at =
                            Some(stats.completions_changed_at.unwrap_or(now));
                    }

                    // Resuming a different transcript can leave counts unchanged.
                    if stats.prompts_changed_at.is_some() {
                        self.prompts_changed_at = stats.prompts_changed_at;
                    }
                    if let Some(ts) = stats.completions_changed_at {
                        self.completions_changed_at =
                            Some(self.completions_changed_at.map_or(ts, |cur| cur.max(ts)));
                    }

                    if stats.compressions != self.last_compressions {
                        self.last_compressions = stats.compressions;
                        self.compressions_changed_at =
                            Some(stats.compressions_changed_at.unwrap_or(now));
                    }
                    if stats.compressions_changed_at.is_some() {
                        self.compressions_changed_at = stats.compressions_changed_at;
                    }
                }

                if let Some(at) = self.question_clock.as_ref().map(|clock| clock.at) {
                    if self.completions_changed_at.is_none_or(|cur| at > cur) {
                        self.completions_changed_at = Some(at);
                    }
                }

                if self.platform_stats.state == SessionState::WaitingOnTasks
                    && stats.state == SessionState::Complete
                {
                    stats.idle_since = Some(now);
                }
                self.platform_stats = stats;
            }
            self.platform_stats.context = context;
            self.platform_stats.native_title = native_title;
        }
    }

    /// Format a duration in seconds as compact string: "Xm", "Xh Ym", "Xd Yh Zm"
    fn format_duration(seconds: u64) -> String {
        let days = seconds / 86400;
        let hours = (seconds % 86400) / 3600;
        let mins = (seconds % 3600) / 60;

        if days > 0 {
            if hours > 0 && mins > 0 {
                format!("{}d {}h {}m", days, hours, mins)
            } else if hours > 0 {
                format!("{}d {}h", days, hours)
            } else if mins > 0 {
                format!("{}d {}m", days, mins)
            } else {
                format!("{}d", days)
            }
        } else if hours > 0 {
            if mins > 0 {
                format!("{}h {}m", hours, mins)
            } else {
                format!("{}h", hours)
            }
        } else {
            format!("{}m", mins)
        }
    }

    /// Format work/session time as compact string: "just now", "Xm", "Xh Ym", "Xd Yh Zm"
    pub fn format_work(&self) -> String {
        if self.work_seconds < 60 {
            "just now".to_string()
        } else {
            Self::format_duration(self.work_seconds)
        }
    }

    /// Format thinking time as compact string, or None if no thinking has occurred
    pub fn format_thinking(&self) -> Option<String> {
        let secs = self.thinking_seconds();
        if secs == 0 {
            None
        } else if secs < 60 {
            Some(format!("{}s", secs))
        } else {
            Some(Self::format_duration(secs))
        }
    }

    /// Get session start time as Unix timestamp
    pub fn session_start_unix(&self) -> f64 {
        self.session_start_unix
    }

    /// Get binned tool usage for sparkline rendering
    pub fn tool_usage_bins(&self, num_bins: usize) -> Vec<u32> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs_f64();
        bin_timestamps(
            &self.platform_stats.tool_timestamps,
            self.session_start_unix,
            now,
            num_bins,
        )
    }
}

impl Default for SessionStats {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codex_screen_question_overrides_complete_state() {
        let mut stats = SessionStats::new();
        stats.platform_stats.state = SessionState::Complete;

        assert!(stats.set_screen_question(true, Some(ActivePrompt::ExitPlan)));
        assert_eq!(stats.effective_state(), SessionState::Question);
        assert!(matches!(
            stats.active_prompt(),
            Some(ActivePrompt::ExitPlan)
        ));

        assert!(stats.set_screen_question(false, None));
        assert_eq!(stats.effective_state(), SessionState::Complete);
        assert!(stats.active_prompt().is_none());
    }

    /// The screen can show Claude's question dialog before the hook's state
    /// is read. Calling it a permission request sends phones a second alert.
    #[test]
    fn a_question_dialog_on_screen_reads_as_a_question() {
        let mut stats = SessionStats::new();
        stats.platform_stats.state = SessionState::Thinking;
        stats.set_screen_input_wait(true, false);
        assert_eq!(stats.effective_state(), SessionState::Permission);
        stats.set_screen_input_wait(true, true);
        assert_eq!(stats.effective_state(), SessionState::Question);
        stats.set_screen_input_wait(false, true);
        assert_eq!(stats.effective_state(), SessionState::Thinking);
    }

    #[test]
    fn outstanding_tasks_continue_the_same_thinking_clock() {
        let mut stats = SessionStats::new();
        stats.platform_stats.state = SessionState::Thinking;
        stats.tick();
        let start = stats.thinking_since.unwrap();
        stats.set_title_spinner(true, PlatformKind::Grok);
        stats.platform_stats.state = SessionState::WaitingOnTasks;
        stats.tick();
        assert_eq!(stats.effective_state(), SessionState::WaitingOnTasks);
        assert_eq!(stats.thinking_since, Some(start));
        stats.set_title_spinner(false, PlatformKind::Grok);
        stats.platform_stats.state = SessionState::Complete;
        stats.tick();
        assert!(stats.thinking_since.is_none());
    }

    #[test]
    fn title_spinner_does_not_hide_question_or_permission() {
        let mut stats = SessionStats::new();
        stats.set_title_spinner(true, PlatformKind::Grok);

        stats.platform_stats.state = SessionState::Question;
        assert_eq!(stats.effective_state(), SessionState::Question);

        stats.platform_stats.state = SessionState::Permission;
        assert_eq!(stats.effective_state(), SessionState::Permission);

        stats.platform_stats.state = SessionState::Complete;
        assert_eq!(stats.effective_state(), SessionState::Thinking);
    }

    #[test]
    fn platform_question_data_wins_over_screen_fallback() {
        let mut stats = SessionStats::new();
        stats.platform_stats.active_prompt = Some(ActivePrompt::Question {
            questions: vec![crate::platforms::Question {
                question: "Which tests?".to_string(),
                ..Default::default()
            }],
        });
        stats.set_screen_question(true, None);

        match stats.active_prompt() {
            Some(ActivePrompt::Question { questions }) => {
                assert_eq!(questions[0].question, "Which tests?");
            }
            other => panic!("expected structured question, got {other:?}"),
        }
    }

    #[test]
    fn refresh_updates_native_title_even_when_last_updated_does_not_advance() {
        struct StubPlatform(std::sync::Mutex<PlatformStats>);
        impl Platform for StubPlatform {
            fn kind(&self) -> PlatformKind {
                PlatformKind::Antigravity
            }
            fn command(&self) -> &'static str {
                "agy"
            }
            fn ensure_hooks_installed(&self) -> anyhow::Result<()> {
                Ok(())
            }
            fn load_stats(&self, _cwd: &str) -> anyhow::Result<PlatformStats> {
                Ok(self.0.lock().unwrap().clone())
            }
        }

        let initial = PlatformStats {
            state: SessionState::Complete,
            last_updated: Some(100.0),
            native_title: None,
            ..Default::default()
        };
        let stub = StubPlatform(std::sync::Mutex::new(initial));
        let mut stats = SessionStats::new();
        stats.refresh_platform_stats(&stub, "/tmp");
        assert_eq!(stats.platform_stats.native_title, None);

        // Title arrives asynchronously without changing `last_updated`.
        stub.0.lock().unwrap().native_title = Some("Claude Code Autocomplete Regression".into());
        stats.refresh_platform_stats(&stub, "/tmp");
        assert_eq!(
            stats.platform_stats.native_title.as_deref(),
            Some("Claude Code Autocomplete Regression")
        );
    }

    #[test]
    fn screen_updating_shows_thinking_and_clears_after_restart() {
        let mut stats = SessionStats::new();
        assert_eq!(stats.effective_state(), SessionState::Ready);

        assert!(stats.set_screen_updating(true));
        assert_eq!(stats.effective_state(), SessionState::Thinking);

        // Ctrl-C during the update sets interrupted; clearing on respawn restores Ready.
        stats.set_interrupted();
        assert_eq!(stats.effective_state(), SessionState::Interrupted);

        assert!(stats.set_screen_updating(false));
        stats.clear_interrupted();
        assert_eq!(stats.effective_state(), SessionState::Ready);
    }

    #[test]
    fn question_clock_advances_only_for_new_questions_and_unseen_pages() {
        use crate::parsers::QuestionScreen;
        use crate::platforms::Question;

        struct StubPlatform(std::sync::Mutex<PlatformStats>);
        impl Platform for StubPlatform {
            fn kind(&self) -> PlatformKind {
                PlatformKind::Antigravity
            }
            fn command(&self) -> &'static str {
                "agy"
            }
            fn ensure_hooks_installed(&self) -> anyhow::Result<()> {
                Ok(())
            }
            fn load_stats(&self, _cwd: &str) -> anyhow::Result<PlatformStats> {
                Ok(self.0.lock().unwrap().clone())
            }
        }

        let q = |text: &str| Question {
            question: text.to_string(),
            ..Default::default()
        };
        let two_questions = ActivePrompt::Question {
            questions: vec![q("One?"), q("Two?")],
        };
        let page = |index: usize, text: &str| QuestionScreen::Page {
            question: text.to_string(),
            page_index: Some(index),
            rows: vec![],
            submit_row: None,
        };
        let review = QuestionScreen::Review { answers: vec![] };

        let mut stats = SessionStats::new();
        stats.platform_stats.prompts = 6;
        stats.platform_stats.completions = 3;
        stats.last_completions = 3;
        stats.completions_changed_at = Some(100.0);

        // Permission and ExitPlan do not reset the completion clock.
        stats.platform_stats.state = SessionState::Permission;
        stats.platform_stats.active_prompt = Some(ActivePrompt::Permission {
            tool_name: "Bash".into(),
            tool_input: None,
        });
        assert!(!stats.observe_question_clock_at(None, None, 150.0));
        assert_eq!(stats.completions_changed_at, Some(100.0));

        stats.platform_stats.state = SessionState::Question;
        stats.platform_stats.active_prompt = Some(ActivePrompt::ExitPlan);
        assert!(!stats.observe_question_clock_at(None, None, 160.0));
        assert_eq!(stats.completions_changed_at, Some(100.0));

        // Entering an unstructured question advances to `now`, then upgrading
        // to its structured prompt on page 0 does not double-advance.
        stats.platform_stats.state = SessionState::Question;
        stats.platform_stats.active_prompt = None;
        assert!(stats.observe_question_clock_at(None, None, 200.0));
        assert_eq!(stats.completions_changed_at, Some(200.0));
        assert_eq!(stats.platform_stats.completions, 3);

        stats.platform_stats.active_prompt = Some(two_questions.clone());
        assert!(!stats.observe_question_clock_at(Some(&page(0, "One?")), None, 210.0));
        assert_eq!(stats.completions_changed_at, Some(200.0));

        // Moving to unseen page 1 advances the clock.
        assert!(stats.observe_question_clock_at(Some(&page(1, "Two?")), None, 300.0));
        assert_eq!(stats.completions_changed_at, Some(300.0));

        // Review page, codex_confirm, and revisiting seen pages do not advance.
        assert!(!stats.observe_question_clock_at(Some(&review), None, 310.0));
        assert!(!stats.observe_question_clock_at(
            Some(&page(1, "Two?")),
            Some("codex_confirm"),
            315.0
        ));
        assert!(!stats.observe_question_clock_at(Some(&page(0, "One?")), None, 320.0));
        assert!(!stats.observe_question_clock_at(Some(&page(1, "Two?")), None, 330.0));
        assert_eq!(stats.completions_changed_at, Some(300.0));

        // A subsequent platform stats refresh carrying an older transcript timestamp
        // must not clobber the newer live question clock within the same conversation.
        stats.platform_stats.transcript_path = Some("/tmp/conv-a.jsonl".into());
        let stub = StubPlatform(std::sync::Mutex::new(PlatformStats {
            state: SessionState::Question,
            prompts: 6,
            completions: 3,
            completions_changed_at: Some(100.0),
            active_prompt: Some(two_questions.clone()),
            transcript_path: Some("/tmp/conv-a.jsonl".into()),
            last_updated: Some(335.0),
            ..Default::default()
        }));
        stats.refresh_platform_stats(&stub, "/tmp");
        assert_eq!(stats.completions_changed_at, Some(300.0));

        // Leaving question state keeps the advanced completion clock.
        stats.platform_stats.state = SessionState::Thinking;
        stats.platform_stats.active_prompt = None;
        assert!(!stats.observe_question_clock_at(None, None, 350.0));
        assert_eq!(stats.completions_changed_at, Some(300.0));

        // A new question request in the same turn advances the clock again.
        stats.platform_stats.state = SessionState::Question;
        stats.platform_stats.active_prompt = Some(ActivePrompt::Question {
            questions: vec![q("Three?")],
        });
        assert!(stats.observe_question_clock_at(Some(&page(0, "Three?")), None, 400.0));
        assert_eq!(stats.completions_changed_at, Some(400.0));
        assert_eq!(stats.platform_stats.completions, 3);

        // Switching to a different transcript resets the clock and adopts its timestamp.
        stub.0.lock().unwrap().transcript_path = Some("/tmp/conv-b.jsonl".into());
        stub.0.lock().unwrap().completions_changed_at = Some(250.0);
        stub.0.lock().unwrap().active_question_at = Some(250.0);
        stub.0.lock().unwrap().last_updated = Some(410.0);
        stats.refresh_platform_stats(&stub, "/tmp");
        assert_eq!(stats.completions_changed_at, Some(250.0));
        // Resuming an already-open question uses its transcript timestamp, not `now`.
        assert!(!stats.observe_question_clock_at(Some(&page(0, "One?")), None, 500.0));
        assert_eq!(stats.completions_changed_at, Some(250.0));
    }
}
