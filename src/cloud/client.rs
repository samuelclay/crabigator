//! CloudClient - main interface for cloud integration
//!
//! Handles:
//! - Device registration
//! - Session registration
//! - Event streaming via WebSocket
//! - Offline queuing

use std::collections::HashMap;

use anyhow::{Context, Result};
use reqwest::Client as HttpClient;
use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;

use super::device::DeviceIdentity;
use super::endpoints::CloudEndpoints;
use super::events::CloudEvent;
use super::queue::OfflineQueue;
use super::websocket::{CloudWebSocket, WebSocketHandle};
use crate::pr_rank::{PrDisposition, ScopedOverrides};
use crate::session_mark::SessionMark;

/// How often to refresh the group's PR dispositions from the cloud.
const PR_OVERRIDES_REFRESH: std::time::Duration = std::time::Duration::from_secs(60);

/// One row from GET /api/pr-overrides.
#[derive(Debug, Deserialize)]
struct PrOverrideRow {
    owner: String,
    repo: String,
    number: u64,
    /// '' for the whole group, 'session:<id>', or 'path:<cwd>'. Absent in
    /// responses from a Worker that predates scoped dispositions.
    #[serde(default)]
    scope_key: String,
    disposition: String,
}

#[derive(Debug, Deserialize)]
struct PrOverridesResponse {
    overrides: Vec<PrOverrideRow>,
}

/// One-shot overrides fetch for CLI commands that run outside a session
/// (the `crabigator prs` board). Uses the same device identity and HMAC
/// auth as a live session.
pub async fn fetch_pr_overrides_standalone() -> Result<ScopedOverrides> {
    let endpoints = CloudEndpoints::load()?;
    let device = DeviceIdentity::load_or_create()?;
    CloudClient::fetch_pr_overrides_with(device, HttpClient::new(), endpoints.api_url()).await
}

/// One aggregated PR from GET /api/prs/board — the durable cross-session
/// record, including sessions that have since ended.
#[derive(Debug, Deserialize)]
pub struct CloudBoardEntry {
    pub pr: crate::pr::SessionPr,
    #[serde(default)]
    pub sessions: Vec<CloudBoardSession>,
    /// Trackers that don't own this PR. Older Workers omit the field.
    #[serde(default)]
    pub touching: Vec<CloudBoardSession>,
}

#[derive(Debug, Deserialize)]
pub struct CloudBoardSession {
    #[serde(default)]
    pub session_id: String,
    /// Local crabigator id used to hash the session mark. Empty on older
    /// Worker responses; the board then hashes `session_id`.
    #[serde(default)]
    pub client_session_id: String,
    /// Provider is absent only when talking to an older Worker response.
    #[serde(default)]
    pub platform: Option<crate::platforms::PlatformKind>,
    /// The scope this session's PR dispositions use ('path:<cwd>' in a linked
    /// worktree, else 'session:<id>'); empty from an older Worker.
    #[serde(default)]
    pub pr_scope: String,
    #[serde(default)]
    pub dir_name: String,
    #[serde(default)]
    pub repo_owner: String,
    #[serde(default)]
    pub repo_name: String,
    #[serde(default)]
    pub branch: String,
    #[serde(default)]
    pub active: bool,
    /// The session's latest effective desktop state.
    #[serde(default)]
    pub state: String,
    /// Unix timestamp when the session last received a prompt.
    #[serde(default)]
    pub prompts_changed_at: f64,
    /// Unix timestamp when the session started.
    #[serde(default)]
    pub started_at: f64,
    /// Unix timestamp when the session's completion count last changed.
    #[serde(default)]
    pub completions_changed_at: f64,
    /// The session's current terminal title.
    #[serde(default)]
    pub title: String,
    /// Unix ms when that title was set; 0 when unknown.
    #[serde(default)]
    pub title_set_at: u64,
    /// Lines added across those uncommitted files.
    #[serde(default)]
    pub additions: i64,
    /// Lines removed across those uncommitted files.
    #[serde(default)]
    pub deletions: i64,
    /// The paired computer this session runs on. Empty from a Worker that
    /// predates machine labels. A trailing `.local` is stripped for display.
    #[serde(default)]
    pub device_name: String,
    /// The session's latest recap brief, when one was recorded.
    #[serde(default)]
    pub recap: Option<CloudSessionRecap>,
}

/// The slice of a session's latest recap the PR board renders.
#[derive(Debug, Deserialize)]
pub struct CloudSessionRecap {
    #[serde(default)]
    pub headline: String,
    #[serde(default)]
    pub bullets: Vec<String>,
    #[serde(default)]
    pub next_prompt_notes: Vec<String>,
    #[serde(default)]
    pub artifacts: Vec<String>,
    /// Unix ms when the recap was generated; 0 when unknown.
    #[serde(default)]
    pub generated_at: u64,
    #[serde(default)]
    pub additions: i64,
    #[serde(default)]
    pub deletions: i64,
}

#[derive(Debug, Deserialize)]
pub struct CloudBoard {
    #[serde(default)]
    pub prs: Vec<CloudBoardEntry>,
    #[serde(default)]
    pub sessions: Vec<CloudBoardSession>,
}

/// Fetch the group's durable PR board from D1 — every PR any session ever
/// tracked, with overrides already applied.
pub async fn fetch_pr_board_standalone() -> Result<CloudBoard> {
    // The standalone board never starts a session, but still needs the account's
    // saved computer name. Refresh it on the board's first background fetch.
    static NAME_REFRESHED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !NAME_REFRESHED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        if let Ok(mut client) = CloudClient::new() {
            let _ = client.register_device().await;
        }
    }
    let endpoints = CloudEndpoints::load()?;
    let device = DeviceIdentity::load_or_create()?;
    let url = format!("{}/prs/board", endpoints.api_url());
    let headers = device.auth_headers("GET", "/api/prs/board")?;
    let mut req = HttpClient::new().get(&url);
    for (key, value) in headers {
        req = req.header(&key, &value);
    }
    let response = req.send().await?;
    if !response.status().is_success() {
        anyhow::bail!("Failed to fetch PR board: {}", response.status());
    }
    Ok(response.json().await?)
}

/// One watched PR from GET /api/prs/watched. The response also carries the
/// watch's url and added_at, which the boards derive locally instead.
#[derive(Debug, Deserialize)]
pub struct CloudWatchedPr {
    pub owner: String,
    pub repo: String,
    pub number: u64,
    /// The stats an open board relayed last; None until first enrichment.
    #[serde(default)]
    pub pr: Option<crate::pr::SessionPr>,
}

#[derive(Debug, Deserialize)]
struct WatchedPrsResponse {
    #[serde(default)]
    watched: Vec<CloudWatchedPr>,
}

/// One-shot fetch of the group's explicitly watched PRs, for the prs board.
pub async fn fetch_watched_prs_standalone() -> Result<Vec<CloudWatchedPr>> {
    let endpoints = CloudEndpoints::load()?;
    let device = DeviceIdentity::load_or_create()?;
    let url = format!("{}/prs/watched", endpoints.api_url());
    let headers = device.auth_headers("GET", "/api/prs/watched")?;
    let mut req = HttpClient::new().get(&url);
    for (key, value) in headers {
        req = req.header(&key, &value);
    }
    let response = req.send().await?;
    if !response.status().is_success() {
        anyhow::bail!("Failed to fetch watched PRs: {}", response.status());
    }
    let data: WatchedPrsResponse = response.json().await?;
    Ok(data.watched)
}

/// Add one PR to the group's cloud watch list (idempotent).
pub async fn add_watched_pr_standalone(add: &crate::pr::WatchAdd) -> Result<()> {
    let endpoints = CloudEndpoints::load()?;
    let device = DeviceIdentity::load_or_create()?;
    post_watched_pr(device, HttpClient::new(), endpoints.api_url(), add).await
}

/// Relay locally fetched GitHub stats for watched PRs, so the web board and
/// other machines see them without running `gh` themselves.
pub async fn relay_watched_pr_stats_standalone(prs: &[crate::pr::SessionPr]) -> Result<()> {
    let endpoints = CloudEndpoints::load()?;
    let device = DeviceIdentity::load_or_create()?;
    let url = format!("{}/prs/watched/stats", endpoints.api_url());
    let headers = device.auth_headers("POST", "/api/prs/watched/stats")?;
    let mut req = HttpClient::new()
        .post(&url)
        .json(&serde_json::json!({ "prs": prs }));
    for (key, value) in headers {
        req = req.header(&key, &value);
    }
    let response = req.send().await?;
    if !response.status().is_success() {
        anyhow::bail!("Failed to relay watched PR stats: {}", response.status());
    }
    Ok(())
}

async fn post_watched_pr(
    device: DeviceIdentity,
    http: HttpClient,
    api_url: String,
    add: &crate::pr::WatchAdd,
) -> Result<()> {
    let url = format!("{}/prs/watched", api_url);
    let headers = device.auth_headers("POST", "/api/prs/watched")?;
    let body = serde_json::json!({
        "owner": add.owner,
        "repo": add.repo,
        "number": add.number,
        "url": add.url,
    });
    let mut req = http.post(&url).json(&body);
    for (key, value) in headers {
        req = req.header(&key, &value);
    }
    let response = req.send().await?;
    if !response.status().is_success() {
        anyhow::bail!("Failed to update watched PRs: {}", response.status());
    }
    Ok(())
}

fn parse_pr_disposition(value: &str) -> Option<PrDisposition> {
    match value {
        "primary" => Some(PrDisposition::Primary),
        "secondary" => Some(PrDisposition::Secondary),
        "dismissed" => Some(PrDisposition::Dismissed),
        _ => None,
    }
}

/// Response from POST /api/sessions
#[derive(Debug, Deserialize)]
struct CreateSessionResponse {
    id: String,
    ws_url: String,
    share_url: Option<reqwest::Url>,
}

#[derive(Debug, Default, Serialize)]
struct UpdateSessionStats {
    prompts: u32,
    completions: u32,
    tool_calls: u32,
    thinking_seconds: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    work_seconds: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    compressions: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tool_breakdown: Option<HashMap<String, u32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    event_history: Option<Vec<UpdateEventHistoryItem>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    titles: Option<Vec<String>>,
}

#[derive(Debug, Serialize)]
struct UpdateEventHistoryItem {
    event_type: String,
    timestamp_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    state_before: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    state_after: Option<String>,
}

#[derive(Debug, Serialize)]
struct UpdateSessionRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    ended_at: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    state: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stats: Option<UpdateSessionStats>,
    /// Glyph and colors this session drew. The dashboard reads this back
    /// instead of assigning its own chip.
    #[serde(skip_serializing_if = "Option::is_none")]
    session_mark: Option<SessionMark>,
}

/// Cloud connection status for display in the UI
#[derive(Clone, Debug)]
pub struct CloudStatus {
    /// Whether currently connected to cloud
    pub connected: bool,
    /// Number of reconnection attempts since last successful connection
    pub reconnect_attempts: u32,
    /// Current backoff in seconds before next retry
    pub _backoff_secs: u64,
    /// Number of queued events waiting to be sent
    pub _queue_len: usize,
    pub session_id: Option<String>,
    pub share_url: Option<reqwest::Url>,
}

/// Cloud client for session streaming
pub struct CloudClient {
    /// Device identity
    device: DeviceIdentity,
    /// Cloud session ID (assigned after registration)
    session_id: Option<String>,
    share_url: Option<reqwest::Url>,
    /// WebSocket URL for reconnection
    ws_url: Option<String>,
    /// WebSocket handle for bidirectional communication
    ws_handle: Option<WebSocketHandle>,
    /// Offline queue for when cloud is unreachable
    queue: OfflineQueue,
    /// HTTP client
    http: HttpClient,
    /// API base URL
    api_url: String,
    /// Whether device is registered with cloud
    device_registered: bool,
    /// Last reconnection attempt time
    last_reconnect_attempt: Option<std::time::Instant>,
    /// Reconnection backoff (starts at 1s, max 30s)
    reconnect_backoff_secs: u64,
    /// Number of reconnection attempts since last successful connection
    reconnect_attempts: u32,
    /// Pending reconnection attempt (receiver for async connection result)
    pending_reconnect: Option<std::sync::mpsc::Receiver<anyhow::Result<WebSocketHandle>>>,
    /// Flag set when a (re)connection just succeeded - cleared after reading
    just_connected: bool,
    /// Whether there are active viewers watching via dashboard/phone
    /// When false, desktop can reduce streaming frequency to save costs
    viewer_active: bool,
    /// Last time we received a viewer_status:true message from the cloud
    /// Used to auto-timeout viewer_active after 15s of no heartbeats
    last_viewer_active_at: Option<std::time::Instant>,
    /// Pending PR-overrides fetch (receiver for the async result)
    pending_pr_overrides: Option<std::sync::mpsc::Receiver<ScopedOverrides>>,
    /// When the last PR-overrides fetch started, for the refresh cadence
    last_pr_overrides_fetch: Option<std::time::Instant>,
    /// The cloud said dispositions changed; fetch as soon as no fetch is in
    /// flight, ignoring the refresh interval.
    pr_overrides_refresh_due: bool,
}

impl CloudClient {
    /// Create a new cloud client
    ///
    /// This loads or creates the device identity and initializes the offline queue.
    /// Call `register_device()` and `register_session()` to connect to the cloud.
    pub fn new() -> Result<Self> {
        let endpoints = CloudEndpoints::load()?;
        let device = DeviceIdentity::load_or_create()?;
        let queue = OfflineQueue::new()?;
        let http = HttpClient::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()?;

        Ok(Self {
            device,
            session_id: None,
            share_url: None,
            ws_url: None,
            ws_handle: None,
            queue,
            http,
            api_url: endpoints.api_url(),
            device_registered: false,
            last_reconnect_attempt: None,
            reconnect_backoff_secs: 1,
            reconnect_attempts: 0,
            pending_reconnect: None,
            just_connected: false,
            viewer_active: false, // Assume no viewers initially, will be notified when one connects
            last_viewer_active_at: None,
            pending_pr_overrides: None,
            last_pr_overrides_fetch: None,
            pr_overrides_refresh_due: false,
        })
    }

    /// Set custom API URL (for testing)
    #[allow(dead_code)]
    pub fn with_api_url(mut self, url: &str) -> Self {
        self.api_url = url.to_string();
        self
    }

    /// Get the device ID (for future CLI commands)
    #[allow(dead_code)]
    pub fn device_id(&self) -> &str {
        &self.device.device_id
    }

    /// Get the cloud session ID (for future CLI commands)
    #[allow(dead_code)]
    pub fn session_id(&self) -> Option<&str> {
        self.session_id.as_deref()
    }

    /// Get the device identity (for pairing)
    pub fn device(&self) -> &DeviceIdentity {
        &self.device
    }

    /// Get the HTTP client (for pairing)
    pub fn http_client(&self) -> &HttpClient {
        &self.http
    }

    /// Get the API URL (for pairing)
    pub fn api_url(&self) -> &str {
        &self.api_url
    }

    /// Check if connected to cloud
    pub fn is_connected(&self) -> bool {
        self.ws_handle
            .as_ref()
            .map(|h| h.is_alive())
            .unwrap_or(false)
    }

    /// Check if we just (re)connected and need to send initial state.
    /// Returns true once after each successful connection, then resets.
    pub fn take_just_connected(&mut self) -> bool {
        let was_connected = self.just_connected;
        self.just_connected = false;
        was_connected
    }

    /// Get current cloud connection status for UI display
    pub fn status(&self) -> CloudStatus {
        CloudStatus {
            connected: self.is_connected(),
            reconnect_attempts: self.reconnect_attempts,
            _backoff_secs: self.reconnect_backoff_secs,
            _queue_len: self.queue.len(),
            session_id: self.session_id.clone(),
            share_url: self.share_url.clone(),
        }
    }

    /// Register device with cloud (idempotent)
    pub async fn register_device(&mut self) -> Result<()> {
        if self.device_registered {
            return Ok(());
        }

        #[derive(Serialize)]
        struct RegisterRequest {
            device_id: String,
            secret_hash: String,
            name: Option<String>,
        }

        let request = RegisterRequest {
            device_id: self.device.device_id.clone(),
            secret_hash: self.device.secret_hash(),
            name: self.device.name.clone(),
        };

        let url = format!("{}/devices", self.api_url);
        let response = self
            .http
            .post(&url)
            .json(&request)
            .send()
            .await
            .with_context(|| "Failed to register device with cloud")?;

        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            anyhow::bail!("Device registration failed: {} - {}", status, body);
        }

        // Save the account name so the local PR board agrees with the other clients.
        if let Ok(body) = response.json::<serde_json::Value>().await {
            if let Some(name) = body.get("display_name").and_then(|value| value.as_str()) {
                if self.device.display_name.as_deref() != Some(name) {
                    self.device.display_name = Some(name.to_string());
                    let _ = self.device.save();
                }
            }
        }
        self.device_registered = true;

        Ok(())
    }

    /// Register a session with the cloud
    pub async fn register_session(
        &mut self,
        client_session_id: &str,
        cwd: &str,
        platform: &str,
        pr_scope: Option<&str>,
        session_mark: &SessionMark,
    ) -> Result<String> {
        // Ensure device is registered first
        self.register_device().await?;
        crate::cli::profile_mark("cloud: device registered");

        #[derive(Serialize)]
        struct CreateSessionRequest {
            client_session_id: String,
            cwd: String,
            project_folder: Option<String>,
            platform: String,
            /// 'path:<cwd>' when the session runs in a linked git worktree,
            /// so boards can build worktree-scoped disposition links for it.
            #[serde(skip_serializing_if = "Option::is_none")]
            pr_scope: Option<String>,
            session_mark: SessionMark,
        }

        let request = CreateSessionRequest {
            client_session_id: client_session_id.to_string(),
            cwd: cwd.to_string(),
            project_folder: crate::git::main_worktree(std::path::Path::new(cwd)),
            platform: platform.to_string(),
            pr_scope: pr_scope.map(str::to_string),
            session_mark: *session_mark,
        };

        let url = format!("{}/sessions", self.api_url);
        let headers = self.device.auth_headers("POST", "/api/sessions")?;

        let mut req = self.http.post(&url).json(&request);
        for (key, value) in headers {
            req = req.header(&key, &value);
        }

        let response = req
            .send()
            .await
            .with_context(|| "Failed to register session with cloud")?;

        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            anyhow::bail!("Session registration failed: {} - {}", status, body);
        }

        let data: CreateSessionResponse = response.json().await?;
        self.session_id = Some(data.id.clone());
        self.share_url = data.share_url.filter(|url| {
            matches!(url.scheme(), "http" | "https")
                && url.origin().ascii_serialization() == self.api_url.trim_end_matches("/api")
        });
        crate::cli::profile_mark("cloud: session registered");

        // Connect WebSocket
        self.connect_websocket(&data.ws_url).await?;
        crate::cli::profile_mark("cloud: websocket connected");

        // Drain any queued events
        self.drain_queue();

        Ok(data.id)
    }

    /// Update session state asynchronously (non-blocking)
    pub fn spawn_update_state(&self, state: &str) {
        self.spawn_session_update(UpdateSessionRequest {
            ended_at: None,
            state: Some(state.to_string()),
            stats: None,
            session_mark: None,
        });
    }

    /// Update session stats asynchronously (non-blocking)
    pub fn spawn_update_stats(
        &self,
        prompts: u32,
        completions: u32,
        tool_calls: u32,
        thinking_seconds: u64,
        model: Option<String>,
    ) {
        self.spawn_session_update(UpdateSessionRequest {
            ended_at: None,
            state: None,
            stats: Some(UpdateSessionStats {
                prompts,
                completions,
                tool_calls,
                thinking_seconds,
                model,
                ..Default::default()
            }),
            session_mark: None,
        });
    }

    /// Store this session's identity chip. Safe to repeat: the value does not change.
    pub fn spawn_update_session_mark(&self, session_mark: SessionMark) {
        self.spawn_session_update(UpdateSessionRequest {
            ended_at: None,
            state: None,
            stats: None,
            session_mark: Some(session_mark),
        });
    }

    /// Connect WebSocket for bidirectional communication
    async fn connect_websocket(&mut self, ws_url: &str) -> Result<()> {
        // Store URL for reconnection
        self.ws_url = Some(ws_url.to_string());

        let timestamp = chrono::Utc::now().timestamp_millis().to_string();
        let message = format!(
            "GET:/api/sessions/{}/connect:{}",
            self.session_id.as_ref().unwrap(),
            timestamp
        );
        let signature = self.device.sign(&message)?;

        let ws =
            CloudWebSocket::connect(ws_url, &self.device.device_id, &signature, &timestamp).await?;

        // Split into handle and shutdown receiver
        // For initial connection, we're in the main runtime so tasks stay alive
        let (handle, _shutdown_rx) = ws.into_parts();
        self.ws_handle = Some(handle);
        // Reset backoff and attempts on successful connection
        self.reconnect_backoff_secs = 1;
        self.reconnect_attempts = 0;
        self.last_reconnect_attempt = None;
        // Mark that we just connected (for initial sync)
        self.just_connected = true;
        Ok(())
    }

    /// Try to reconnect WebSocket if disconnected
    ///
    /// Returns true if connected (already or after reconnect), false if reconnection is pending or failed.
    /// This function is non-blocking - it starts connection attempts asynchronously and checks
    /// for completion on subsequent calls.
    pub fn try_reconnect(&mut self) -> bool {
        // Already connected?
        if self.is_connected() {
            self.pending_reconnect = None;
            return true;
        }

        // Check if there's a pending reconnection attempt
        if let Some(ref rx) = self.pending_reconnect {
            match rx.try_recv() {
                Ok(Ok(handle)) => {
                    // Connection succeeded!
                    self.ws_handle = Some(handle);
                    self.reconnect_backoff_secs = 1;
                    self.reconnect_attempts = 0;
                    self.pending_reconnect = None;
                    self.just_connected = true;
                    // Reset viewer status - server will re-notify if viewers are still active
                    self.viewer_active = false;
                    self.last_viewer_active_at = None;
                    self.drain_queue();
                    return true;
                }
                Ok(Err(_)) => {
                    // Connection failed - increase backoff and clear pending
                    self.reconnect_backoff_secs = (self.reconnect_backoff_secs * 2).min(30);
                    self.last_reconnect_attempt = Some(std::time::Instant::now());
                    self.pending_reconnect = None;
                    return false; // Wait for backoff before retrying
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    // Still connecting - don't start another attempt
                    return false;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    // Thread died unexpectedly - clear and retry
                    self.pending_reconnect = None;
                }
            }
        }

        // No URL to reconnect to?
        let ws_url = match &self.ws_url {
            Some(url) => url.clone(),
            None => return false,
        };

        // Check backoff
        if let Some(last_attempt) = self.last_reconnect_attempt {
            if last_attempt.elapsed().as_secs() < self.reconnect_backoff_secs {
                return false; // Still in backoff period
            }
        }

        // Start new reconnection attempt
        self.last_reconnect_attempt = Some(std::time::Instant::now());
        self.reconnect_attempts += 1;

        let timestamp = chrono::Utc::now().timestamp_millis().to_string();
        let session_id = match &self.session_id {
            Some(id) => id.clone(),
            None => return false,
        };
        let message = format!("GET:/api/sessions/{}/connect:{}", session_id, timestamp);
        let signature = match self.device.sign(&message) {
            Ok(sig) => sig,
            Err(_) => return false,
        };

        // Spawn async reconnection task
        // IMPORTANT: The runtime must stay alive as long as the WebSocket tasks need to run.
        // We split the WebSocket into a handle (sent to main thread) and shutdown receiver
        // (kept in this thread to block until connection closes).
        let device_id = self.device.device_id.clone();
        let (tx, rx) = std::sync::mpsc::channel();

        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();

            let result = rt.block_on(async {
                CloudWebSocket::connect(&ws_url, &device_id, &signature, &timestamp).await
            });

            match result {
                Ok(ws) => {
                    // Split into handle (for main thread) and shutdown receiver (for us)
                    let (handle, mut shutdown_rx) = ws.into_parts();
                    let _ = tx.send(Ok(handle));

                    // Keep runtime alive until connection closes
                    // The read task will signal shutdown when the WebSocket disconnects
                    rt.block_on(async {
                        let _ = shutdown_rx.recv().await;
                    });
                }
                Err(e) => {
                    // Connection failed - just send the error
                    let _ = tx.send(Err(e));
                }
            }
        });

        // Store the receiver to check on next call
        self.pending_reconnect = Some(rx);
        false // Connection in progress, not yet connected
    }

    /// Send an event to the cloud
    ///
    /// If not connected, attempts to reconnect. Events are queued if offline.
    pub fn send_event(&mut self, event: CloudEvent) {
        // Try to send if connected
        if let Some(ref handle) = self.ws_handle {
            if handle.is_alive() {
                if !handle.try_send(event.clone()) {
                    // Channel full, queue it
                    self.queue.enqueue(event);
                }
                return;
            }
        }

        // Not connected - try to reconnect
        if self.try_reconnect() {
            // Reconnected! Try to send
            if let Some(ref handle) = self.ws_handle {
                if handle.try_send(event.clone()) {
                    return;
                }
            }
        }

        // Still not connected, queue it
        self.queue.enqueue(event);
    }

    /// Try to receive an answer from mobile (non-blocking)
    pub fn try_recv_answer(&mut self) -> Option<String> {
        self.ws_handle.as_mut()?.try_recv_answer()
    }

    /// Try to receive a key command from cloud (non-blocking)
    pub fn try_recv_key(&mut self) -> Option<String> {
        self.ws_handle.as_mut()?.try_recv_key()
    }

    /// Try to receive a key sequence from cloud (non-blocking)
    pub fn try_recv_key_sequence(&mut self) -> Option<Vec<super::events::KeyStep>> {
        self.ws_handle.as_mut()?.try_recv_key_sequence()
    }

    /// Try to receive a Conductor follow-up from cloud (non-blocking).
    pub fn try_recv_conductor(&mut self) -> Option<(String, String)> {
        self.ws_handle.as_mut()?.try_recv_conductor()
    }

    /// Try to receive a spawn request from cloud (non-blocking).
    pub fn try_recv_spawn(&mut self) -> Option<super::websocket::SpawnRequest> {
        self.ws_handle.as_mut()?.try_recv_spawn()
    }

    /// Try to receive a topline history update from cloud (non-blocking).
    pub fn try_recv_topline_history(
        &mut self,
    ) -> Option<Vec<super::events::ToplineHistoryEntry>> {
        self.ws_handle.as_mut()?.try_recv_topline_history()
    }

    /// Poll for viewer status changes and update internal state
    /// Keep refresh requests even if a later heartbeat needs no refresh.
    pub fn poll_viewer_status(&mut self) -> super::events::ViewerStatus {
        let mut refresh_screen = false;
        // Check for any status updates from the cloud
        if let Some(handle) = self.ws_handle.as_mut() {
            while let Some(status) = handle.try_recv_viewer_status() {
                self.viewer_active = status.active;
                refresh_screen |= status.refresh_screen;
                if status.active {
                    self.last_viewer_active_at = Some(std::time::Instant::now());
                }
            }
        }

        // Auto-timeout: if no viewer_status:true received in 15s, assume inactive.
        // Viewer heartbeats arrive every 5s, so 15s = 3 missed heartbeats.
        // Without this, viewer_active stays true forever since the server never
        // sends viewer_status:false when viewers disconnect.
        if self.viewer_active {
            if let Some(last) = self.last_viewer_active_at {
                if last.elapsed() > std::time::Duration::from_secs(15) {
                    self.viewer_active = false;
                    self.last_viewer_active_at = None;
                }
            }
        }

        super::events::ViewerStatus {
            active: self.viewer_active,
            refresh_screen,
        }
    }

    /// Drain queued events after reconnection
    fn drain_queue(&mut self) {
        if self.queue.is_empty() {
            return;
        }

        let events = self.queue.drain();
        for queued in events {
            self.send_event(queued.event);
        }
    }

    /// Start a background fetch of the group's PR dispositions when one is
    /// due: on the refresh interval, or at once when the cloud pushed a
    /// "dispositions changed" nudge over the WebSocket. Results land via
    /// [`Self::try_recv_pr_overrides`].
    pub fn maybe_fetch_pr_overrides(&mut self) {
        if self
            .ws_handle
            .as_mut()
            .is_some_and(|ws| ws.take_pr_overrides_changed())
        {
            self.pr_overrides_refresh_due = true;
        }
        if self.pending_pr_overrides.is_some() {
            return;
        }
        // A nudge jumps the queue; otherwise the interval has to run out.
        let within_interval = self
            .last_pr_overrides_fetch
            .is_some_and(|started| started.elapsed() < PR_OVERRIDES_REFRESH);
        if within_interval && !self.pr_overrides_refresh_due {
            return;
        }
        self.pr_overrides_refresh_due = false;
        self.last_pr_overrides_fetch = Some(std::time::Instant::now());
        let device = self.device.clone();
        let http = self.http.clone();
        let api_url = self.api_url.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        self.pending_pr_overrides = Some(rx);
        tokio::spawn(async move {
            if let Ok(map) = Self::fetch_pr_overrides_with(device, http, api_url).await {
                let _ = tx.send(map);
            }
        });
    }

    /// Fire-and-forget add of one PR to the group's cloud watch list, for
    /// in-session "track PR <url>" statements.
    pub fn spawn_add_watched_pr(&self, add: crate::pr::WatchAdd) {
        let device = self.device.clone();
        let http = self.http.clone();
        let api_url = self.api_url.clone();
        tokio::spawn(async move {
            let _ = post_watched_pr(device, http, api_url, &add).await;
        });
    }

    /// The result of a previously started overrides fetch, if it landed.
    pub fn try_recv_pr_overrides(&mut self) -> Option<ScopedOverrides> {
        let rx = self.pending_pr_overrides.as_ref()?;
        match rx.try_recv() {
            Ok(map) => {
                self.pending_pr_overrides = None;
                Some(map)
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.pending_pr_overrides = None;
                None
            }
        }
    }

    async fn fetch_pr_overrides_with(
        device: DeviceIdentity,
        http: HttpClient,
        api_url: String,
    ) -> Result<ScopedOverrides> {
        let url = format!("{}/pr-overrides", api_url);
        let headers = device.auth_headers("GET", "/api/pr-overrides")?;
        let mut req = http.get(&url);
        for (key, value) in headers {
            req = req.header(&key, &value);
        }
        let response = req.send().await?;
        if !response.status().is_success() {
            anyhow::bail!("Failed to fetch PR overrides: {}", response.status());
        }
        let data: PrOverridesResponse = response.json().await?;
        let mut overrides = ScopedOverrides::default();
        for row in &data.overrides {
            let Some(disposition) = parse_pr_disposition(&row.disposition) else {
                continue;
            };
            overrides.insert(
                format!("{}/{}#{}", row.owner, row.repo, row.number),
                row.scope_key.clone(),
                disposition,
            );
        }
        Ok(overrides)
    }

    /// Send a session update asynchronously
    fn spawn_session_update(&self, update: UpdateSessionRequest) {
        let Some(session_id) = self.session_id.clone() else {
            return;
        };
        let device = self.device.clone();
        let http = self.http.clone();
        let api_url = self.api_url.clone();

        tokio::spawn(async move {
            let _ = Self::send_session_update_with(device, http, api_url, session_id, update).await;
        });
    }

    /// Update session state in the cloud (blocking, for CLI commands)
    #[allow(dead_code)]
    pub async fn update_session_state(&self, state: &str) -> Result<()> {
        self.send_session_update(UpdateSessionRequest {
            ended_at: None,
            state: Some(state.to_string()),
            stats: None,
            session_mark: None,
        })
        .await
    }

    /// Update session stats in the cloud (blocking, for CLI commands)
    #[allow(dead_code)]
    pub async fn update_session_stats(
        &self,
        prompts: u32,
        completions: u32,
        tool_calls: u32,
        thinking_seconds: u64,
        model: Option<String>,
    ) -> Result<()> {
        self.send_session_update(UpdateSessionRequest {
            ended_at: None,
            state: None,
            stats: Some(UpdateSessionStats {
                prompts,
                completions,
                tool_calls,
                thinking_seconds,
                model,
                ..Default::default()
            }),
            session_mark: None,
        })
        .await
    }

    /// Mark session as ended with full analytics data
    pub async fn end_session(
        &self,
        stats: &crate::hooks::SessionStats,
        title_history: &[String],
    ) -> Result<()> {
        let platform = &stats.platform_stats;
        let tool_calls = platform.total_tool_calls();

        // Convert event history to serializable format
        let event_history: Vec<UpdateEventHistoryItem> = platform
            .event_history
            .iter()
            .map(|e| UpdateEventHistoryItem {
                event_type: e.event.clone(),
                timestamp_ms: (e.ts * 1000.0) as u64,
                state_before: (!e.state_before.is_empty()).then(|| e.state_before.clone()),
                state_after: None,
            })
            .collect();

        self.send_session_update(UpdateSessionRequest {
            ended_at: Some(chrono::Utc::now().timestamp() as u64),
            state: None,
            stats: Some(UpdateSessionStats {
                prompts: platform.prompts,
                completions: platform.completions,
                tool_calls,
                thinking_seconds: stats.thinking_seconds(),
                work_seconds: Some(stats.work_seconds),
                model: platform.model.clone(),
                compressions: Some(platform.compressions),
                mode: Some(platform.mode.as_str().to_string()),
                tool_breakdown: (!platform.tools.is_empty()).then(|| platform.tools.clone()),
                event_history: (!event_history.is_empty()).then_some(event_history),
                titles: (!title_history.is_empty()).then(|| title_history.to_vec()),
            }),
            session_mark: None,
        })
        .await
    }

    async fn send_session_update(&self, update: UpdateSessionRequest) -> Result<()> {
        let session_id = self
            .session_id
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("No session registered"))?;
        Self::send_session_update_with(
            self.device.clone(),
            self.http.clone(),
            self.api_url.clone(),
            session_id.to_string(),
            update,
        )
        .await
    }

    async fn send_session_update_with(
        device: DeviceIdentity,
        http: HttpClient,
        api_url: String,
        session_id: String,
        update: UpdateSessionRequest,
    ) -> Result<()> {
        let url = format!("{}/sessions/{}", api_url, session_id);
        let headers = device.auth_headers("PATCH", &format!("/api/sessions/{}", session_id))?;

        let mut req = http.patch(&url).json(&update);
        for (key, value) in headers {
            req = req.header(&key, &value);
        }

        let response = req.send().await?;
        if !response.status().is_success() {
            let body = response.text().await.unwrap_or_default();
            anyhow::bail!("Failed to update session: {}", body);
        }

        Ok(())
    }

    // ========================================
    // Pairing API Methods
    // ========================================

    /// Generate a pairing token for mobile device linking
    pub async fn generate_pairing_token(&self) -> Result<PairingTokenResponse> {
        generate_pairing_token(&self.http, &self.api_url, &self.device).await
    }

    /// Fetch the pairing snapshot (linked devices plus a fresh pairing code)
    /// as a detached task. The two requests run concurrently and the caller
    /// picks the result up from the returned receiver, so the main loop never
    /// waits on them.
    pub fn spawn_pairing_snapshot(&self) -> oneshot::Receiver<PairingSnapshot> {
        let http = self.http.clone();
        let api_url = self.api_url.clone();
        let device = self.device.clone();
        let (tx, rx) = oneshot::channel();
        tokio::spawn(async move {
            let (devices, pairing) = tokio::join!(
                get_linked_devices(&http, &api_url, &device),
                generate_pairing_token(&http, &api_url, &device),
            );
            let _ = tx.send(PairingSnapshot {
                has_linked_devices: devices.ok().map(|r| !r.devices.is_empty()),
                pairing: pairing.ok(),
            });
        });
        rx
    }

    /// Poll pairing status to check if mobile device has claimed the token
    #[allow(dead_code)]
    pub async fn poll_pairing_status(&self, token: &str) -> Result<PairingStatusResponse> {
        let url = format!("{}/pairing/{}/status", self.api_url, token);
        let headers = self
            .device
            .auth_headers("GET", &format!("/api/pairing/{}/status", token))?;

        let mut req = self.http.get(&url);
        for (key, value) in headers {
            req = req.header(&key, &value);
        }

        let response = req
            .send()
            .await
            .with_context(|| "Failed to poll pairing status")?;

        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            anyhow::bail!("Failed to poll pairing status: {} - {}", status, body);
        }

        let data: PairingStatusResponse = response.json().await?;
        Ok(data)
    }

    /// Revoke a linked mobile device
    #[allow(dead_code)]
    pub async fn revoke_linked_device(&self, mobile_id: &str) -> Result<()> {
        let url = format!("{}/devices/linked/{}", self.api_url, mobile_id);
        let headers = self
            .device
            .auth_headers("DELETE", &format!("/api/devices/linked/{}", mobile_id))?;

        let mut req = self.http.delete(&url);
        for (key, value) in headers {
            req = req.header(&key, &value);
        }

        let response = req
            .send()
            .await
            .with_context(|| "Failed to revoke linked device")?;

        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            anyhow::bail!("Failed to revoke linked device: {} - {}", status, body);
        }

        Ok(())
    }
}

// ========================================
// Pairing Response Types
// ========================================

/// Response from POST /api/pairing/generate
#[derive(Debug, Deserialize)]
#[allow(dead_code)]
pub struct PairingTokenResponse {
    pub token: String,
    pub expires_at: u64,
    pub code: String,
}

/// Response from GET /api/pairing/{token}/status
#[derive(Debug, Deserialize)]
pub struct PairingStatusResponse {
    /// Whether pairing is complete
    pub paired: bool,
    /// Name of the mobile device (if paired)
    pub mobile_name: Option<String>,
    /// Whether the token has expired
    pub expired: bool,
}

/// Response from GET /api/devices/linked
#[derive(Debug, Deserialize)]
pub struct LinkedDevicesResponse {
    pub devices: Vec<LinkedDevice>,
}

/// A linked mobile device
#[derive(Debug, Deserialize)]
#[allow(dead_code)]
pub struct LinkedDevice {
    pub mobile_id: String,
    pub mobile_name: Option<String>,
    pub paired_at: u64,
}

/// Pairing state fetched once a session is registered: whether any device is
/// already linked, and a fresh token/code for linking another.
pub struct PairingSnapshot {
    /// `None` when the linked-devices request failed.
    pub has_linked_devices: Option<bool>,
    /// `None` when the token request failed; the pairing widget stays hidden.
    pub pairing: Option<PairingTokenResponse>,
}

async fn generate_pairing_token(
    http: &HttpClient,
    api_url: &str,
    device: &DeviceIdentity,
) -> Result<PairingTokenResponse> {
    let url = format!("{}/pairing/generate", api_url);
    let headers = device.auth_headers("POST", "/api/pairing/generate")?;

    let mut req = http.post(&url);
    for (key, value) in headers {
        req = req.header(&key, &value);
    }

    let response = req
        .send()
        .await
        .with_context(|| "Failed to generate pairing token")?;

    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        anyhow::bail!("Failed to generate pairing token: {} - {}", status, body);
    }

    let data: PairingTokenResponse = response.json().await?;
    Ok(data)
}

async fn get_linked_devices(
    http: &HttpClient,
    api_url: &str,
    device: &DeviceIdentity,
) -> Result<LinkedDevicesResponse> {
    let url = format!("{}/devices/linked", api_url);
    let headers = device.auth_headers("GET", "/api/devices/linked")?;

    let mut req = http.get(&url);
    for (key, value) in headers {
        req = req.header(&key, &value);
    }

    let response = req
        .send()
        .await
        .with_context(|| "Failed to get linked devices")?;

    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        anyhow::bail!("Failed to get linked devices: {} - {}", status, body);
    }

    let data: LinkedDevicesResponse = response.json().await?;
    Ok(data)
}
