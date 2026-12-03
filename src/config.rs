//! Configuration management for Crabigator
//!
//! Handles loading and saving user preferences, including the default platform.

use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// Crabigator configuration
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Config {
    /// Default platform: "claude", "codex", "opencode", "grok", or "antigravity"
    #[serde(default = "default_platform")]
    pub default_platform: String,

    /// IDE for clickable hyperlinks: "vscode", "cursor", "idea", "zed", "sublime", or "none"
    /// If not set, auto-detects from environment
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ide: Option<String>,

    /// Whether to check for updates on startup
    #[serde(default = "default_true")]
    pub check_for_updates: bool,

    /// Terminal emulator override: "terminal" or "ghostty"
    /// If not set, auto-detects from $TERM_PROGRAM
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal: Option<String>,

    /// Play the system alert when a session starts waiting for an answer.
    #[serde(default = "default_true")]
    pub question_sound: bool,

    /// Whether automatic turn recaps are enabled.
    #[serde(default = "default_true")]
    pub recap_enabled: bool,

    /// Anthropic model used for recap generation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recap_model: Option<String>,

    /// Persistent view preferences for `crabigator prs`.
    #[serde(default)]
    pub pr_board: PrBoardPreferences,

    /// Cloud service used for streaming, pairing, and dashboard links.
    #[serde(default)]
    pub cloud: CloudPreferences,

    /// The flow column: an ambient scene at the right of the status widgets.
    #[serde(default)]
    pub flow: FlowPreferences,

    /// Status bar column visibility and rotatable middle modules.
    #[serde(default)]
    pub modules: ModulePreferences,
}

/// Display mode for the left-hand stats column (cycles via ⌃)).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StatsMode {
    #[default]
    Full,
    Minimal,
    Off,
}

impl StatsMode {
    pub fn next(self) -> Self {
        match self {
            Self::Full => Self::Minimal,
            Self::Minimal => Self::Off,
            Self::Off => Self::Full,
        }
    }

    pub fn is_visible(self) -> bool {
        !matches!(self, Self::Off)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Full => "stats",
            Self::Minimal => "stats min",
            Self::Off => "stats off",
        }
    }
}

/// Modules that can be rotated into either middle status-bar column (⌃{ and ⌃}).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MiddleModule {
    Files,
    Recaps,
    Commits,
    Usage,
    Ports,
    Issues,
    Titles,
    Changes,
}

impl MiddleModule {
    pub const ALL: &'static [Self] = &[
        Self::Files,
        Self::Recaps,
        Self::Commits,
        Self::Usage,
        Self::Ports,
        Self::Issues,
        Self::Titles,
        Self::Changes,
    ];

    /// Short title shown on the separator bar.
    pub fn label(self) -> &'static str {
        match self {
            Self::Files => "files",
            Self::Recaps => "recaps",
            Self::Commits => "commits",
            Self::Usage => "usage",
            Self::Ports => "ports",
            Self::Issues => "issues",
            Self::Titles => "titles",
            Self::Changes => "changes",
        }
    }

    /// Human-readable label shown inside the Settings checklist.
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Files => "Files",
            Self::Recaps => "Recap history",
            Self::Commits => "Commit history",
            Self::Usage => "Usage & cache",
            Self::Ports => "Listening ports",
            Self::Issues => "Linked issues",
            Self::Titles => "Title history",
            Self::Changes => "Function changes",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MiddleSlotPreferences {
    /// Active module for this slot.
    pub active: MiddleModule,
    /// Whether this column is visible. Missing means it is.
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Modules excluded from shortcut cycling for this slot.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub disabled: Vec<MiddleModule>,
}

impl MiddleSlotPreferences {
    pub fn for_left() -> Self {
        Self {
            active: MiddleModule::Files,
            enabled: true,
            disabled: Vec::new(),
        }
    }

    pub fn for_right() -> Self {
        Self {
            active: MiddleModule::Commits,
            enabled: true,
            disabled: Vec::new(),
        }
    }
}

fn default_left_slot() -> MiddleSlotPreferences {
    MiddleSlotPreferences::for_left()
}

fn default_right_slot() -> MiddleSlotPreferences {
    MiddleSlotPreferences::for_right()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModulePreferences {
    #[serde(default)]
    pub stats: StatsMode,
    #[serde(default = "default_left_slot")]
    pub left: MiddleSlotPreferences,
    #[serde(default = "default_right_slot")]
    pub right: MiddleSlotPreferences,
}

impl Default for ModulePreferences {
    fn default() -> Self {
        Self {
            stats: StatsMode::Full,
            left: default_left_slot(),
            right: default_right_slot(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FlowPreferences {
    /// The current session choice. Old saved choices are ignored on load.
    #[serde(skip)]
    pub scene: String,
    /// Whether the Flow column shows. Missing means it does. The Ctrl+]
    /// picker saves this choice and keeps its shortcut available while off.
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Whether each change of state (a turn starting or ending, a permission
    /// asked) relights the scene, easing back over two minutes. Off, the
    /// scene follows the work as flow's plugin does by default.
    #[serde(default)]
    pub fade: bool,
    /// Scenes excluded from startup selection and shortcut cycling. Missing means all scenes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub disabled_scenes: Vec<String>,
    /// None follows activity; 0..10 holds a manual level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<u8>,
    /// None follows the local clock; true is night, false is day.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub night: Option<bool>,
    /// Session mark, natural colors, or a named hue.
    #[serde(default = "default_flow_color")]
    pub color: String,
}

impl Default for FlowPreferences {
    fn default() -> Self {
        Self {
            scene: String::new(),
            enabled: true,
            fade: false,
            disabled_scenes: Vec::new(),
            level: None,
            night: None,
            color: default_flow_color(),
        }
    }
}

fn default_flow_color() -> String {
    "session".to_string()
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CloudPreferences {
    /// Base origin for a compatible Crabigator Worker.
    /// The official service is used when this is not set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PrBoardPreferences {
    /// Whether the board opens with durable ended sessions included.
    #[serde(default)]
    pub include_ended: bool,
    /// Whether sessions on the account's other computers are included.
    /// Missing means they are.
    #[serde(default = "default_true")]
    pub include_remote: bool,
    /// Recap visibility: 0 = hidden, 1 = shown.
    #[serde(default)]
    pub detail: u8,
    /// Oldest activity shown, in hours. None opens at 24 hours. 0 shows every age.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oldest_visible_hours: Option<u64>,
    /// Which grouping the board opens in: "sessions" (one row per session)
    /// or "prs" (one block per primary PR with its sessions beneath).
    #[serde(default = "default_pr_board_view")]
    pub view: String,
}

fn default_true() -> bool {
    true
}

fn default_platform() -> String {
    "claude".to_string()
}

fn default_pr_board_view() -> String {
    "sessions".to_string()
}

impl Default for PrBoardPreferences {
    fn default() -> Self {
        Self {
            include_ended: false,
            include_remote: true,
            detail: 0,
            oldest_visible_hours: None,
            view: default_pr_board_view(),
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            default_platform: default_platform(),
            ide: None,
            check_for_updates: true,
            terminal: None,
            question_sound: true,
            recap_enabled: true,
            recap_model: None,
            pr_board: PrBoardPreferences::default(),
            cloud: CloudPreferences::default(),
            flow: FlowPreferences::default(),
            modules: ModulePreferences::default(),
        }
    }
}

impl Config {
    /// Get config directory path (~/.crabigator)
    pub fn config_dir() -> PathBuf {
        if let Some(path) =
            std::env::var_os("CRABIGATOR_CONFIG_DIR").filter(|path| !path.is_empty())
        {
            return PathBuf::from(path);
        }
        dirs::home_dir()
            .expect("Could not find home directory")
            .join(".crabigator")
    }

    /// Get config file path (~/.crabigator/config.toml)
    pub fn config_path() -> PathBuf {
        Self::config_dir().join("config.toml")
    }

    /// Load config from file, or return default if not found
    pub fn load() -> Result<Self> {
        let path = Self::config_path();
        if !path.exists() {
            return Ok(Self::default());
        }

        let contents = fs::read_to_string(&path)
            .with_context(|| format!("Failed to read config from {}", path.display()))?;

        toml::from_str(&contents)
            .with_context(|| format!("Failed to parse config from {}", path.display()))
    }

    /// Save config to file
    pub fn save(&self) -> Result<()> {
        let dir = Self::config_dir();
        fs::create_dir_all(&dir)
            .with_context(|| format!("Failed to create config directory {}", dir.display()))?;

        let path = Self::config_path();
        let contents = toml::to_string_pretty(self).context("Failed to serialize config")?;

        // Atomic write: write to temp file then rename
        let tmp_path = path.with_extension("tmp");
        fs::write(&tmp_path, &contents)
            .with_context(|| format!("Failed to write config to {}", tmp_path.display()))?;
        fs::rename(&tmp_path, &path)
            .with_context(|| format!("Failed to rename config file to {}", path.display()))?;

        crate::cloud::CloudEndpoints::invalidate_cache();

        Ok(())
    }

    /// Update the default platform and save
    pub fn set_default_platform(&mut self, platform: &str) -> Result<()> {
        self.default_platform = platform.to_string();
        self.save()
    }

    /// Get the secret file path for the Anthropic API key used by recaps.
    pub fn recap_key_path() -> PathBuf {
        Self::config_dir().join("anthropic_api_key")
    }

    /// Read the stored recap API key, if present.
    pub fn read_recap_api_key() -> Result<Option<String>> {
        let path = Self::recap_key_path();
        if !path.exists() {
            return Ok(None);
        }
        let key = fs::read_to_string(&path)
            .with_context(|| format!("Failed to read {}", path.display()))?
            .trim()
            .to_string();
        if key.is_empty() {
            Ok(None)
        } else {
            Ok(Some(key))
        }
    }

    /// Store the recap API key in a separate file so normal config can be shared safely.
    pub fn write_recap_api_key(api_key: &str) -> Result<()> {
        let dir = Self::config_dir();
        fs::create_dir_all(&dir)
            .with_context(|| format!("Failed to create config directory {}", dir.display()))?;

        let path = Self::recap_key_path();
        let tmp_path = path.with_extension("tmp");
        fs::write(&tmp_path, api_key.trim())
            .with_context(|| format!("Failed to write {}", tmp_path.display()))?;

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let perms = fs::Permissions::from_mode(0o600);
            fs::set_permissions(&tmp_path, perms)
                .with_context(|| format!("Failed to chmod {}", tmp_path.display()))?;
        }

        fs::rename(&tmp_path, &path)
            .with_context(|| format!("Failed to rename recap key file to {}", path.display()))?;
        Ok(())
    }

    /// Remove the stored recap API key, if present.
    pub fn remove_recap_api_key() -> Result<()> {
        let path = Self::recap_key_path();
        match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e).with_context(|| format!("Failed to remove {}", path.display())),
        }
    }

    /// Optional Linear API key file (~/.crabigator/linear_api_key) used to
    /// enrich Linear issue links when LINEAR_API_KEY is not in the environment.
    pub fn linear_key_path() -> PathBuf {
        Self::config_dir().join("linear_api_key")
    }

    /// Read the Linear API key from the environment or ~/.crabigator/linear_api_key.
    pub fn read_linear_api_key() -> Option<String> {
        if let Ok(key) = std::env::var("LINEAR_API_KEY") {
            let trimmed = key.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
        let path = Self::linear_key_path();
        let text = fs::read_to_string(path).ok()?;
        let trimmed = text.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_pr_board_preferences_keep_the_existing_defaults() {
        let config: Config = toml::from_str("default_platform = \"codex\"").unwrap();
        assert!(!config.pr_board.include_ended);
        assert!(config.pr_board.include_remote);
        assert_eq!(config.pr_board.detail, 0);
        assert_eq!(config.pr_board.oldest_visible_hours, None);
        assert_eq!(config.pr_board.view, "sessions");
        assert!(config.cloud.url.is_none());
        assert!(config.flow.enabled);
        assert!(config.flow.scene.is_empty());
        assert!(!config.flow.fade);
    }

    #[test]
    fn flow_preferences_round_trip() {
        let config: Config =
            toml::from_str("default_platform = \"claude\"\n[flow]\nenabled = false\nfade = true\n")
                .unwrap();
        assert!(!config.flow.enabled && config.flow.fade);
        assert!(config.flow.scene.is_empty());
        let saved = toml::to_string(&config).unwrap();
        let back: Config = toml::from_str(&saved).unwrap();
        assert!(!back.flow.enabled && back.flow.fade);
        let config: Config = toml::from_str(
            "[flow]\nscene = \"train\"\nlevel = 7\nnight = true\ncolor = \"violet\"\n",
        )
        .unwrap();
        let saved = toml::to_string(&config).unwrap();
        let back: Config = toml::from_str(&saved).unwrap();
        assert_eq!(back.flow.level, Some(7));
        assert_eq!(back.flow.night, Some(true));
        assert_eq!(back.flow.color, "violet");
        let mut config = config;
        config.flow.disabled_scenes = vec!["doom".into(), "doom3d".into()];
        let saved = toml::to_string(&config).unwrap();
        let back: Config = toml::from_str(&saved).unwrap();
        assert_eq!(back.flow.disabled_scenes, ["doom", "doom3d"]);
    }

    #[test]
    fn cloud_preferences_round_trip() {
        let config: Config = toml::from_str(
            "default_platform = \"codex\"\n[cloud]\nurl = \"https://crabigator.example.com\"\n",
        )
        .unwrap();
        assert_eq!(
            config.cloud.url.as_deref(),
            Some("https://crabigator.example.com")
        );

        let encoded = toml::to_string(&config).unwrap();
        assert!(encoded.contains("[cloud]"));
        assert!(encoded.contains("url = \"https://crabigator.example.com\""));
    }

    #[test]
    fn pr_board_preferences_round_trip() {
        let mut config = Config::default();
        config.pr_board.include_ended = true;
        config.pr_board.include_remote = false;
        config.pr_board.detail = 1;
        config.pr_board.oldest_visible_hours = Some(9);
        config.pr_board.view = "prs".to_string();

        let encoded = toml::to_string(&config).unwrap();
        let decoded: Config = toml::from_str(&encoded).unwrap();
        assert!(decoded.pr_board.include_ended);
        assert!(!decoded.pr_board.include_remote);
        assert_eq!(decoded.pr_board.detail, 1);
        assert!(!encoded.contains("linger_days"));
        assert_eq!(decoded.pr_board.oldest_visible_hours, Some(9));
        assert_eq!(decoded.pr_board.view, "prs");
    }

    #[test]
    fn existing_pr_board_detail_is_loaded() {
        // linger_days from older configs is ignored; the field is gone.
        let config: Config =
            toml::from_str("[pr_board]\ninclude_ended = true\ndetail = 3\nlinger_days = 7\n")
                .unwrap();

        assert!(config.pr_board.include_ended);
        assert!(config.pr_board.include_remote);
        assert_eq!(config.pr_board.detail, 3);
        assert_eq!(config.pr_board.oldest_visible_hours, None);
    }

    #[test]
    fn module_preferences_default_and_round_trip() {
        let config: Config = toml::from_str("default_platform = \"claude\"").unwrap();
        assert_eq!(config.modules.stats, StatsMode::Full);
        assert_eq!(config.modules.left.active, MiddleModule::Files);
        assert!(config.modules.left.enabled);
        assert_eq!(config.modules.right.active, MiddleModule::Commits);
        assert!(config.modules.right.enabled);

        let mut edited = config;
        edited.modules.stats = StatsMode::Minimal;
        edited.modules.left.active = MiddleModule::Ports;
        edited.modules.left.disabled = vec![MiddleModule::Changes, MiddleModule::Titles];
        edited.modules.right.enabled = false;

        let encoded = toml::to_string(&edited).unwrap();
        let decoded: Config = toml::from_str(&encoded).unwrap();
        assert_eq!(decoded.modules, edited.modules);
    }
}
