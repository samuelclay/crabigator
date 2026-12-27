//! Pairing code generation for Chrome MCP auto-login
//!
//! This module provides a simple command that outputs a pairing code
//! for use with the dashboard's `?setup=<code>` URL parameter.
//!
//! Pairing codes are cached in `~/.crabigator/.pairing-cache` to avoid
//! generating new codes on every call. Cached codes are reused until
//! they expire (with a 30-second buffer).

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::cloud::{CloudClient, CloudEndpoints};

/// Cached pairing code
#[derive(Serialize, Deserialize)]
struct PairingCache {
    #[serde(default)]
    token: Option<String>,
    code: String,
    expires_at: u64,
}

/// Get the cache file path (~/.crabigator/.pairing-cache)
fn cache_path() -> Option<PathBuf> {
    CloudEndpoints::load()
        .ok()
        .map(|endpoints| endpoints.state_dir().join(".pairing-cache"))
}

/// Get current unix timestamp
fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// Try to load a valid cached pairing code and token
fn load_cached_pairing() -> Option<(String, String)> {
    let path = cache_path()?;
    let content = fs::read_to_string(&path).ok()?;
    let cache: PairingCache = serde_json::from_str(&content).ok()?;

    // Check if still valid (with 30-second buffer for network latency)
    if cache.expires_at > now_secs() + 30 {
        let token = cache.token?;
        Some((token, cache.code))
    } else {
        // Expired - remove stale cache
        let _ = fs::remove_file(&path);
        None
    }
}

/// Save a pairing token and code to cache with 0600 permissions
fn save_cached_pairing(token: &str, code: &str, expires_at: u64) {
    let Some(path) = cache_path() else { return };

    // Ensure directory exists
    let Some(parent) = path.parent() else { return };
    if fs::create_dir_all(parent).is_err() {
        return;
    }

    let cache = PairingCache {
        token: Some(token.to_string()),
        code: code.to_string(),
        expires_at,
    };

    let Ok(content) = serde_json::to_string(&cache) else {
        return;
    };
    let Ok(mut temporary) = tempfile::NamedTempFile::new_in(parent) else {
        return;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(temporary.path(), fs::Permissions::from_mode(0o600));
    }
    if temporary.write_all(content.as_bytes()).is_ok() {
        let _ = temporary.persist(&path);
    }
}

/// Generate and print a pairing code
///
/// This is designed for Chrome MCP auto-login:
/// 1. Run `crabigator pair` to get a code
/// 2. Open the configured cloud dashboard with `?setup=<code>`
/// 3. Dashboard authenticates automatically
///
/// Codes are cached and reused until expiry or claimed by a browser.
pub async fn run_pair() -> Result<()> {
    let mut client = CloudClient::new()?;
    client.register_device().await?;

    // Check for valid cached code first
    if let Some((token, code)) = load_cached_pairing() {
        // Verify the cached token hasn't been claimed yet
        match client.poll_pairing_status(&token).await {
            Ok(status) if !status.paired && !status.expired => {
                // Code is still valid and unclaimed
                println!("{}", code);
                return Ok(());
            }
            _ => {
                // Code was claimed or expired - clear cache and generate new
                if let Some(path) = cache_path() {
                    let _ = fs::remove_file(&path);
                }
            }
        }
    }

    // Generate new code
    let pairing = client.generate_pairing_token().await?;

    // Cache it for future calls
    save_cached_pairing(&pairing.token, &pairing.code, pairing.expires_at);

    // Output just the code - easy to capture programmatically
    println!("{}", pairing.code);

    Ok(())
}
