//! Terminal handling module - V2 simplified
//!
//! Groups all terminal-related functionality:
//! - ANSI escape sequences
//! - Where the assistant's output stands (between sequences, or mid-update)
//! - DSR (Device Status Report) handling
//! - Input encoding
//! - OSC (Operating System Command) scanning
//! - PTY management

pub mod boundary;
pub mod dsr;
pub mod escape;
pub mod ghostty;
pub mod input;
pub mod kitty;
pub mod osc;
pub mod pty;
pub mod queries;

pub mod redraw;

pub use boundary::OutputBoundary;
pub use dsr::{DsrChunk, DsrHandler};
pub use input::{forward_key_to_pty, forward_mouse_to_pty};
pub use kitty::KittyKeyboardTracker;
pub use osc::OscScanner;
pub use pty::PlatformPty;
pub use queries::QueryResponder;
pub use redraw::{FilterAction, ScrollRegionFilter};

/// Play the user's alert sound, independently of cloud streaming.
#[cfg(target_os = "macos")]
pub fn ring_question_alert() {
    #[link(name = "AudioToolbox", kind = "framework")]
    unsafe extern "C" {
        fn AudioServicesPlayAlertSound(sound_id: u32);
    }
    // kSystemSoundID_UserPreferredAlert is a built-in, process-wide sound ID.
    unsafe { AudioServicesPlayAlertSound(0x1000) }
}

#[cfg(not(target_os = "macos"))]
pub fn ring_question_alert() {
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(escape::BELL).and_then(|()| out.flush());
}
