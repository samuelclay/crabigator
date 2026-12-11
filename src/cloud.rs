//! Cloud integration for streaming sessions to the configured service
//!
//! This module provides:
//! - Device identity management (device_id, device_secret)
//! - CloudClient for registering sessions and streaming events
//! - WebSocket connection for bidirectional communication
//! - Offline queue for when cloud is unreachable

mod client;
mod codex_answers;
mod device;
mod endpoints;
mod events;
mod hidden_ticks;
mod queue;
mod viewer;
mod websocket;

pub use client::{
    add_watched_pr_standalone, fetch_pr_board_standalone, fetch_pr_overrides_standalone,
    fetch_watched_prs_standalone, relay_watched_pr_stats_standalone, CloudBoard, CloudBoardSession,
    CloudClient, CloudStatus, CloudWatchedPr, PairingSnapshot, PairingStatusResponse,
};
pub use codex_answers::CodexSyncAnswers;
pub use device::DeviceIdentity;
pub use endpoints::{print_cloud_status, reset_cloud, set_cloud, CloudEndpoints};
pub use events::{CloudEvent, FlowEvent, KeyStep, SessionEventBuilder, ToplineHistoryEntry};
pub(crate) use events::shown_question;
pub use hidden_ticks::HiddenTicks;
pub use viewer::{trim_scrollback, SessionWatch, ViewerUpdate};
