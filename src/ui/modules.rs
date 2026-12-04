//! Rotatable status-bar modules, slot controller, shortcuts, and pickers.
//!
//! Both middle columns (`⌃{` left-mid, `⌃}` right-mid) can rotate across the
//! same 8 modules, a per-slot Settings checklist, and Off. The left-hand Stats
//! column (`⌃)`) cycles Full → Minimal → Off.

mod commits;
mod issues;
mod picker;
mod ports;
mod recaps;
mod titles;
mod usage;

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::Path;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::config::{MiddleModule, MiddleSlotPreferences, ModulePreferences, StatsMode};
use crate::git::GitState;
use crate::hooks::SessionStats;
use crate::ide::IdeKind;
use crate::issues::TrackedIssue;
use crate::parsers::DiffSummary;
use crate::ports::ListeningPort;
use crate::pr::SessionPr;
use crate::recap::{RecapState, TurnRecap};
use crate::session_mark::SessionMark;
use crate::slack::SlackThread;
use crate::title::session_title_hierarchy;

use super::changes::{
    pinned_header_row_count, render_pinned_header_rows, render_semantic_changes_rows,
    semantic_changes_natural_rows,
};
use super::git::{git_natural_rows, render_git_rows_exact};
use picker::{ModulePicker, PickerAction};

pub const STATS_KEY: &str = "⌃)";
pub const LEFT_SLOT_KEY: &str = "⌃{";
pub const RIGHT_SLOT_KEY: &str = "⌃}";

/// Keyboard shortcuts owned by the status bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusShortcut {
    Stats,
    Left,
    Right,
    Flow,
}

/// Decode a terminal key event into a status-bar shortcut, if any.
///
/// - `⌃)` (`Ctrl+Shift+0`) cycles Stats (`Full → Minimal → Off`)
/// - `⌃{` (`Ctrl+Shift+[`) cycles Left-Mid modules → Settings → Off
/// - `⌃}` (`Ctrl+Shift+]`) cycles Right-Mid modules → Settings → Off
/// - `⌃]` (`Ctrl+]` without Shift, or `0x1d` decoded as `Ctrl+5`) cycles Flow
///
/// Plain `Ctrl+[` (without Shift) is never intercepted because legacy
/// terminals send the same byte (`0x1b`) for `Esc`.
pub fn status_bar_shortcut(key: KeyEvent) -> Option<StatusShortcut> {
    if !key.modifiers.contains(KeyModifiers::CONTROL) || key.modifiers.contains(KeyModifiers::ALT) {
        return None;
    }
    let shift = key.modifiers.contains(KeyModifiers::SHIFT);
    match key.code {
        KeyCode::Char(')') => Some(StatusShortcut::Stats),
        KeyCode::Char('0') if shift => Some(StatusShortcut::Stats),
        KeyCode::Char('{') => Some(StatusShortcut::Left),
        KeyCode::Char('[') if shift => Some(StatusShortcut::Left),
        KeyCode::Char('}') => Some(StatusShortcut::Right),
        KeyCode::Char(']') if shift => Some(StatusShortcut::Right),
        KeyCode::Char(']') | KeyCode::Char('5') if !shift => Some(StatusShortcut::Flow),
        _ => None,
    }
}

/// Which of the two middle columns is being addressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MiddleSlot {
    Left,
    Right,
}

impl MiddleSlot {
    pub fn other(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }

    pub fn title_noun(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
        }
    }
}

/// What one middle slot is currently rendering.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SlotContent {
    Module(MiddleModule),
    Settings,
    Off,
}

impl SlotContent {
    pub fn is_visible(self) -> bool {
        !matches!(self, Self::Off)
    }

    pub fn separator_title(self, slot: MiddleSlot) -> &'static str {
        match self {
            Self::Module(m) => m.label(),
            Self::Settings => "settings",
            Self::Off => match slot {
                MiddleSlot::Left => "left off",
                MiddleSlot::Right => "right off",
            },
        }
    }
}

/// Stateful controller for Stats mode and the two rotatable middle slots.
pub struct StatusModules {
    prefs: ModulePreferences,
    picker: Option<(MiddleSlot, ModulePicker)>,
}

impl Default for StatusModules {
    fn default() -> Self {
        Self::new(ModulePreferences::default())
    }
}

impl StatusModules {
    pub fn new(prefs: ModulePreferences) -> Self {
        let mut controller = Self {
            prefs,
            picker: None,
        };
        controller.normalize();
        controller
    }

    pub fn stats_mode(&self) -> StatsMode {
        self.prefs.stats
    }

    pub fn picker_open(&self) -> bool {
        self.picker.is_some()
    }

    pub fn picker_slot(&self) -> Option<MiddleSlot> {
        self.picker.as_ref().map(|(s, _)| *s)
    }

    pub fn slot_content(&self, slot: MiddleSlot) -> SlotContent {
        if let Some((picker_slot, _)) = &self.picker {
            if *picker_slot == slot {
                return SlotContent::Settings;
            }
        }
        let prefs = self.slot_prefs(slot);
        if prefs.enabled {
            SlotContent::Module(prefs.active)
        } else {
            SlotContent::Off
        }
    }

    /// True if either middle slot is actively displaying `module`.
    pub fn shows_module(&self, module: MiddleModule) -> bool {
        self.slot_content(MiddleSlot::Left) == SlotContent::Module(module)
            || self.slot_content(MiddleSlot::Right) == SlotContent::Module(module)
    }

    fn slot_prefs(&self, slot: MiddleSlot) -> &MiddleSlotPreferences {
        match slot {
            MiddleSlot::Left => &self.prefs.left,
            MiddleSlot::Right => &self.prefs.right,
        }
    }

    fn slot_prefs_mut(&mut self, slot: MiddleSlot) -> &mut MiddleSlotPreferences {
        match slot {
            MiddleSlot::Left => &mut self.prefs.left,
            MiddleSlot::Right => &mut self.prefs.right,
        }
    }

    /// Cycle the left-hand Stats column (`Full → Minimal → Off → Full`).
    pub fn cycle_stats(&mut self) -> ModulePreferences {
        self.picker = None;
        self.prefs.stats = self.prefs.stats.next();
        self.prefs.clone()
    }

    /// Cycle a middle column: enabled modules (skipping the other slot's
    /// active module) → Settings checklist → Off → enabled modules.
    ///
    /// Returns `Some(prefs)` when the change should be persisted, or `None`
    /// when transitioning transiently into Settings.
    pub fn cycle_middle(&mut self, slot: MiddleSlot) -> Option<ModulePreferences> {
        // Pressing this slot's shortcut while its Settings picker is open
        // discards the draft and advances to Off (matching Flow).
        if let Some((open_slot, _)) = &self.picker {
            if *open_slot == slot {
                self.picker = None;
                self.slot_prefs_mut(slot).enabled = false;
                return Some(self.prefs.clone());
            }
            // Different slot's picker was open — close it first.
            self.picker = None;
        }

        let other_active = match self.slot_content(slot.other()) {
            SlotContent::Module(m) => Some(m),
            SlotContent::Settings | SlotContent::Off => None,
        };
        let prefs = self.slot_prefs(slot);
        let allowed = allowed_modules(&prefs.disabled, other_active);

        if allowed.is_empty() {
            self.open_picker(slot);
            return None;
        }

        if !prefs.enabled {
            let first = allowed[0];
            let slot_prefs = self.slot_prefs_mut(slot);
            slot_prefs.enabled = true;
            slot_prefs.active = first;
            return Some(self.prefs.clone());
        }

        let current_idx = module_index(prefs.active);
        if let Some(&next) = allowed.iter().find(|&&m| module_index(m) > current_idx) {
            self.slot_prefs_mut(slot).active = next;
            Some(self.prefs.clone())
        } else {
            self.open_picker(slot);
            None
        }
    }

    pub fn open_picker(&mut self, slot: MiddleSlot) {
        let draft = self.slot_prefs(slot).clone();
        self.picker = Some((slot, ModulePicker::new(draft)));
    }

    pub fn close_picker(&mut self) {
        self.picker = None;
    }

    /// Handle a key event while a middle-slot Settings picker is open.
    /// Returns `Some(prefs)` when the user confirms Save.
    pub fn picker_key(&mut self, key: KeyEvent) -> Option<ModulePreferences> {
        let (slot, picker) = self.picker.as_mut()?;
        let slot = *slot;
        match picker.key(key) {
            PickerAction::Edit => None,
            PickerAction::Cancel => {
                self.picker = None;
                None
            }
            PickerAction::Save(draft) => {
                *self.slot_prefs_mut(slot) = draft;
                self.picker = None;
                self.normalize();
                Some(self.prefs.clone())
            }
        }
    }

    pub fn picker_save_failed(&mut self, slot: MiddleSlot) {
        if self.picker.is_none() {
            self.open_picker(slot);
        }
        if let Some((_, picker)) = &mut self.picker {
            picker.error = true;
        }
    }

    pub fn apply_preferences(&mut self, prefs: ModulePreferences) {
        self.prefs = prefs;
        self.normalize();
    }

    fn normalize(&mut self) {
        normalize_slot(&mut self.prefs.left, None);
        let left_active = self.prefs.left.enabled.then_some(self.prefs.left.active);
        normalize_slot(&mut self.prefs.right, left_active);
    }

    /// Render the active Settings picker rows for `slot`, if open.
    pub(crate) fn render_picker_rows(
        &self,
        slot: MiddleSlot,
        width: u16,
        data_rows: u16,
    ) -> Option<Vec<String>> {
        let (open_slot, picker) = self.picker.as_ref()?;
        if *open_slot != slot {
            return None;
        }
        Some(picker.render_rows(width, data_rows, slot.title_noun()))
    }

    /// Hash capturing module selection, visibility, and picker cursor state.
    pub fn view_hash(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        self.prefs.stats.hash(&mut hasher);
        self.slot_content(MiddleSlot::Left).hash(&mut hasher);
        self.slot_content(MiddleSlot::Right).hash(&mut hasher);
        if let Some((slot, picker)) = &self.picker {
            slot.hash(&mut hasher);
            picker.draft.enabled.hash(&mut hasher);
            picker.draft.disabled.hash(&mut hasher);
            picker.error.hash(&mut hasher);
            // Force picker redraws on every key edit by hashing rendered preview size/selection.
            picker.render_rows(24, 5, slot.title_noun()).hash(&mut hasher);
        }
        hasher.finish()
    }
}

fn module_index(m: MiddleModule) -> usize {
    MiddleModule::ALL
        .iter()
        .position(|&candidate| candidate == m)
        .unwrap_or(0)
}

fn allowed_modules(disabled: &[MiddleModule], skip: Option<MiddleModule>) -> Vec<MiddleModule> {
    let mut allowed: Vec<MiddleModule> = MiddleModule::ALL
        .iter()
        .copied()
        .filter(|m| !disabled.contains(m) && Some(*m) != skip)
        .collect();
    // If the only enabled module is the one open in the other slot, keep it
    // reachable so the slot isn't locked out of cycling.
    if allowed.is_empty() {
        if let Some(other) = skip {
            if !disabled.contains(&other) {
                allowed.push(other);
            }
        }
    }
    allowed
}

fn normalize_slot(slot: &mut MiddleSlotPreferences, prefer_not: Option<MiddleModule>) {
    let enabled_all: Vec<MiddleModule> = MiddleModule::ALL
        .iter()
        .copied()
        .filter(|m| !slot.disabled.contains(m))
        .collect();
    if enabled_all.is_empty() {
        slot.enabled = false;
        return;
    }
    if slot.disabled.contains(&slot.active) {
        slot.active = enabled_all
            .iter()
            .copied()
            .find(|m| Some(*m) != prefer_not)
            .unwrap_or(enabled_all[0]);
    }
}

/// Borrowed data bundle consumed by the middle-slot renderers.
pub struct ModuleData<'a> {
    pub session_stats: &'a SessionStats,
    pub git_state: &'a GitState,
    pub diff_summary: &'a DiffSummary,
    pub recap_state: &'a RecapState,
    pub recap_history: &'a [TurnRecap],
    pub terminal_title: Option<&'a str>,
    pub title_history: &'a [String],
    pub title_timestamps: &'a [u64],
    pub topline_history: &'a [crate::cloud::ToplineHistoryEntry],
    pub prs: &'a [SessionPr],
    pub slack_threads: &'a [SlackThread],
    pub ports: &'a [ListeningPort],
    pub ports_loading: bool,
    pub issues: &'a [TrackedIssue],
    pub ide: IdeKind,
    pub cwd: &'a Path,
    pub session_mark: SessionMark,
    pub now_ms: u64,
}

/// Whether `slot` should host the pinned Session Title + identity chip + Slack
/// threads header (the right-most visible middle column, unless it is showing
/// the Settings checklist).
pub(crate) fn slot_hosts_pinned_header(
    slot: MiddleSlot,
    left: SlotContent,
    right: SlotContent,
) -> bool {
    match slot {
        MiddleSlot::Right => matches!(right, SlotContent::Module(_)),
        MiddleSlot::Left => !right.is_visible() && matches!(left, SlotContent::Module(_)),
    }
}

/// Natural rows needed by one middle slot's current content (plus any pinned
/// session title + Slack rows when this slot hosts them).
pub(crate) fn middle_slot_natural_rows(
    content: SlotContent,
    width: u16,
    hosts_pinned_header: bool,
    data: &ModuleData<'_>,
) -> u16 {
    match content {
        SlotContent::Off => 0,
        SlotContent::Settings => 6,
        SlotContent::Module(module) => {
            let pinned = if hosts_pinned_header {
                let titles = session_title_hierarchy(data.prs, data.terminal_title);
                pinned_header_row_count(titles, data.slack_threads)
            } else {
                0
            };
            let body = match module {
                MiddleModule::Files => git_natural_rows(data.git_state, width),
                MiddleModule::Recaps => {
                    recaps::recaps_natural_rows(data.recap_history, data.recap_state)
                }
                MiddleModule::Commits => commits::commits_natural_rows(data.git_state),
                MiddleModule::Usage => usage::usage_natural_rows(data.session_stats),
                MiddleModule::Ports => ports::ports_natural_rows(data.ports),
                MiddleModule::Issues => issues::issues_natural_rows(data.issues),
                MiddleModule::Titles => {
                    titles::titles_natural_rows(data.title_history, data.topline_history)
                }
                MiddleModule::Changes => {
                    if pinned > 0 && data.diff_summary.by_language_slice().is_empty() {
                        0
                    } else {
                        semantic_changes_natural_rows(data.diff_summary, width)
                    }
                }
            };
            pinned.saturating_add(body).max(1)
        }
    }
}

/// Render `data_rows` exact-width strings for a middle slot.
pub(crate) fn render_middle_slot_rows(
    slot: MiddleSlot,
    modules: &StatusModules,
    width: u16,
    data_rows: u16,
    hosts_pinned_header: bool,
    data: &ModuleData<'_>,
) -> Vec<String> {
    if data_rows == 0 || width == 0 {
        return Vec::new();
    }
    if let Some(picker_rows) = modules.render_picker_rows(slot, width, data_rows) {
        return picker_rows;
    }
    let SlotContent::Module(module) = modules.slot_content(slot) else {
        return Vec::new();
    };
    render_module_rows(module, width, data_rows, hosts_pinned_header, data)
}

/// Render `data_rows` exact-width strings for a specific `MiddleModule`,
/// optionally prefixed by the pinned session title + Slack header.
pub(crate) fn render_module_rows(
    module: MiddleModule,
    width: u16,
    data_rows: u16,
    hosts_pinned_header: bool,
    data: &ModuleData<'_>,
) -> Vec<String> {
    if data_rows == 0 || width == 0 {
        return Vec::new();
    }

    let mut out = if hosts_pinned_header {
        let titles = session_title_hierarchy(data.prs, data.terminal_title);
        render_pinned_header_rows(
            width,
            data_rows,
            titles,
            data.slack_threads,
            data.session_mark,
        )
    } else {
        Vec::new()
    };

    let remaining = data_rows.saturating_sub(out.len() as u16);
    if remaining == 0 {
        return out;
    }

    let standalone = out.is_empty();
    let body = match module {
        MiddleModule::Files => {
            render_git_rows_exact(width, remaining, data.git_state, data.ide, data.cwd)
        }
        MiddleModule::Recaps => {
            recaps::render_recaps_rows(width, remaining, data.recap_history, data.recap_state)
        }
        MiddleModule::Commits => commits::render_commits_rows(width, remaining, data.git_state),
        MiddleModule::Usage => {
            usage::render_usage_rows(width, remaining, data.session_stats, data.now_ms)
        }
        MiddleModule::Ports => {
            ports::render_ports_rows(width, remaining, data.ports, data.ports_loading)
        }
        MiddleModule::Issues => issues::render_issues_rows(width, remaining, data.issues),
        MiddleModule::Titles => titles::render_titles_rows(
            width,
            remaining,
            data.title_history,
            data.title_timestamps,
            data.topline_history,
        ),
        MiddleModule::Changes => render_semantic_changes_rows(
            width,
            remaining,
            standalone,
            data.diff_summary,
            data.ide,
            data.cwd,
        ),
    };

    out.extend(body);
    out
}

/// Content hash for caching one middle slot's rendered rows.
#[allow(clippy::too_many_arguments)]
pub(crate) fn middle_slot_content_hash(
    slot: MiddleSlot,
    modules: &StatusModules,
    width: u16,
    data_rows: u16,
    hosts_pinned_header: bool,
    git_version: u64,
    diff_version: u64,
    data: &ModuleData<'_>,
) -> u64 {
    let mut hasher = DefaultHasher::new();
    width.hash(&mut hasher);
    data_rows.hash(&mut hasher);
    hosts_pinned_header.hash(&mut hasher);
    let content = modules.slot_content(slot);
    content.hash(&mut hasher);

    if hosts_pinned_header {
        let titles = session_title_hierarchy(data.prs, data.terminal_title);
        titles.generated_title.hash(&mut hasher);
        if let Some(pr) = titles.official_pr {
            pr.number.hash(&mut hasher);
            pr.title.hash(&mut hasher);
            pr.url.hash(&mut hasher);
        }
        data.slack_threads.hash(&mut hasher);
        data.session_mark.bg.hash(&mut hasher);
        data.session_mark.fg.hash(&mut hasher);
        data.session_mark.glyph.hash(&mut hasher);
    }

    match content {
        SlotContent::Off => {}
        SlotContent::Settings => {
            modules.view_hash().hash(&mut hasher);
        }
        SlotContent::Module(MiddleModule::Files) => {
            git_version.hash(&mut hasher);
            data.git_state.loading.hash(&mut hasher);
            std::mem::discriminant(&data.ide).hash(&mut hasher);
            data.cwd.hash(&mut hasher);
        }
        SlotContent::Module(MiddleModule::Changes) => {
            diff_version.hash(&mut hasher);
            data.diff_summary.loading.hash(&mut hasher);
            std::mem::discriminant(&data.ide).hash(&mut hasher);
            data.cwd.hash(&mut hasher);
        }
        SlotContent::Module(MiddleModule::Recaps) => {
            std::mem::discriminant(&data.recap_state.status).hash(&mut hasher);
            data.recap_state.latest.hash(&mut hasher);
            data.recap_history.hash(&mut hasher);
            // Age text ticks at 1-minute resolution; bucket by 10s.
            (data.now_ms / 10_000).hash(&mut hasher);
        }
        SlotContent::Module(MiddleModule::Commits) => {
            git_version.hash(&mut hasher);
            data.git_state.loading.hash(&mut hasher);
            (data.now_ms / 10_000).hash(&mut hasher);
        }
        SlotContent::Module(MiddleModule::Usage) => {
            data.session_stats.platform_stats.context.hash(&mut hasher);
            data.session_stats
                .platform_stats
                .usage
                .as_ref()
                .map(|u| u.content_hash())
                .hash(&mut hasher);
            // Cache TTL countdown ticks at 1-second resolution.
            (data.now_ms / 1_000).hash(&mut hasher);
        }
        SlotContent::Module(MiddleModule::Ports) => {
            data.ports_loading.hash(&mut hasher);
            data.ports.hash(&mut hasher);
        }
        SlotContent::Module(MiddleModule::Issues) => {
            data.issues.hash(&mut hasher);
        }
        SlotContent::Module(MiddleModule::Titles) => {
            data.title_history.hash(&mut hasher);
            data.title_timestamps.hash(&mut hasher);
            data.topline_history.hash(&mut hasher);
        }
    }

    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_distinguish_all_four_slots_and_never_intercept_ctrl_left_bracket() {
        // Plain Ctrl+[ is legacy Esc — must never be intercepted.
        assert_eq!(
            status_bar_shortcut(KeyEvent::new(KeyCode::Char('['), KeyModifiers::CONTROL)),
            None
        );
        // Ctrl+] without shift is Flow; Ctrl+Shift+] is Right-Mid.
        assert_eq!(
            status_bar_shortcut(KeyEvent::new(KeyCode::Char(']'), KeyModifiers::CONTROL)),
            Some(StatusShortcut::Flow)
        );
        assert_eq!(
            status_bar_shortcut(KeyEvent::new(
                KeyCode::Char(']'),
                KeyModifiers::CONTROL | KeyModifiers::SHIFT
            )),
            Some(StatusShortcut::Right)
        );
        assert_eq!(
            status_bar_shortcut(KeyEvent::new(KeyCode::Char('}'), KeyModifiers::CONTROL)),
            Some(StatusShortcut::Right)
        );
        // Ctrl+Shift+[ / Ctrl+{ is Left-Mid.
        assert_eq!(
            status_bar_shortcut(KeyEvent::new(
                KeyCode::Char('['),
                KeyModifiers::CONTROL | KeyModifiers::SHIFT
            )),
            Some(StatusShortcut::Left)
        );
        assert_eq!(
            status_bar_shortcut(KeyEvent::new(KeyCode::Char('{'), KeyModifiers::CONTROL)),
            Some(StatusShortcut::Left)
        );
        // Ctrl+Shift+0 / Ctrl+) is Stats.
        assert_eq!(
            status_bar_shortcut(KeyEvent::new(
                KeyCode::Char('0'),
                KeyModifiers::CONTROL | KeyModifiers::SHIFT
            )),
            Some(StatusShortcut::Stats)
        );
        assert_eq!(
            status_bar_shortcut(KeyEvent::new(KeyCode::Char(')'), KeyModifiers::CONTROL)),
            Some(StatusShortcut::Stats)
        );
        assert_eq!(
            status_bar_shortcut(KeyEvent::new(KeyCode::Char('0'), KeyModifiers::CONTROL)),
            None
        );
    }

    #[test]
    fn middle_cycling_skips_other_slots_active_module_then_visits_settings_and_off() {
        let mut mods = StatusModules::default();
        assert_eq!(
            mods.slot_content(MiddleSlot::Left),
            SlotContent::Module(MiddleModule::Files)
        );
        assert_eq!(
            mods.slot_content(MiddleSlot::Right),
            SlotContent::Module(MiddleModule::Commits)
        );

        // Left starts on Files; next advances to Recaps, then skips Commits (currently on Right).
        mods.cycle_middle(MiddleSlot::Left);
        assert_eq!(
            mods.slot_content(MiddleSlot::Left),
            SlotContent::Module(MiddleModule::Recaps)
        );

        // Cycle through remaining modules until Settings, then Off, then back to Files.
        let mut visited = vec![MiddleModule::Recaps];
        loop {
            let saved = mods.cycle_middle(MiddleSlot::Left);
            match mods.slot_content(MiddleSlot::Left) {
                SlotContent::Module(m) => {
                    assert!(saved.is_some());
                    visited.push(m);
                }
                SlotContent::Settings => {
                    assert!(saved.is_none());
                    break;
                }
                SlotContent::Off => panic!("should hit Settings before Off"),
            }
        }
        assert!(!visited.contains(&MiddleModule::Commits));
        assert_eq!(
            visited,
            vec![
                MiddleModule::Recaps,
                MiddleModule::Usage,
                MiddleModule::Ports,
                MiddleModule::Issues,
                MiddleModule::Titles,
                MiddleModule::Changes,
            ]
        );

        // Next press from Settings goes to Off.
        assert!(mods.cycle_middle(MiddleSlot::Left).is_some());
        assert_eq!(mods.slot_content(MiddleSlot::Left), SlotContent::Off);

        // Next press from Off brings back the first enabled module (Files).
        assert!(mods.cycle_middle(MiddleSlot::Left).is_some());
        assert_eq!(
            mods.slot_content(MiddleSlot::Left),
            SlotContent::Module(MiddleModule::Files)
        );
    }

    #[test]
    fn pinned_header_moves_to_left_column_when_right_is_hidden() {
        assert!(slot_hosts_pinned_header(
            MiddleSlot::Right,
            SlotContent::Module(MiddleModule::Files),
            SlotContent::Module(MiddleModule::Recaps),
        ));
        assert!(!slot_hosts_pinned_header(
            MiddleSlot::Left,
            SlotContent::Module(MiddleModule::Files),
            SlotContent::Module(MiddleModule::Recaps),
        ));
        assert!(slot_hosts_pinned_header(
            MiddleSlot::Left,
            SlotContent::Module(MiddleModule::Files),
            SlotContent::Off,
        ));
    }
}
