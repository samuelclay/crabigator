mod app;
mod attach;
mod attach_modules;
mod banner;
mod capture;
mod cli;
mod cloud;
mod conductor;
mod config;
mod flow;
mod git;
mod herdr;
mod hooks;
mod ide;
mod inspect;
mod issues;
mod jsonl;
mod launcher;
mod mirror;
mod mode;
mod pair;
mod parsers;
mod platforms;
mod ports;
mod pr;
mod pr_rank;
mod prs_board;
mod recap;
mod session_mark;
mod slack;
mod terminal;
mod terminal_spawner;
mod title;
mod ui;
mod update;
mod usage;

#[cfg(test)]
mod fixtures_tests;

use anyhow::{Context, Result};
use crossterm::{
    cursor::Show,
    event::{
        DisableBracketedPaste, EnableBracketedPaste, KeyboardEnhancementFlags,
        PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
    },
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, size as terminal_size},
};
use std::env;
use std::io::{stdout, Write};
use std::panic;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::oneshot;

use crate::app::App;
use crate::banner::{print_session_banner, print_session_end_line};
use crate::cli::{parse_args, resolve_platform, CloudCommand, Command, DebugTimer};
use crate::config::Config;
use crate::platforms::PlatformKind;
use crate::update::{
    cached_update_check, check_for_update, detect_install_method, dismiss_version, get_cli_version,
    UpdateCheckResult, UpdateState,
};

/// How long to let a hook reinstall finish before spawning the assistant.
/// The usual version check takes well under a millisecond; only an actual
/// reinstall after an upgrade takes longer, and the assistant should start
/// with the fresh settings file when it does.
const HOOK_INSTALL_GRACE: Duration = Duration::from_millis(300);

/// How long the background update check waits before probing the assistant's
/// version, so the probe never runs while the assistant itself is booting.
const UPDATE_CHECK_DELAY: Duration = Duration::from_secs(2);

/// Whether `setup_terminal` pushed Kitty keyboard disambiguation flags so
/// `restore_terminal` and the panic handler pop the matching entry cleanly.
static KITTY_ENHANCEMENT_PUSHED: AtomicBool = AtomicBool::new(false);

/// Whether `setup_terminal` enabled xterm modifyOtherKeys level 2 (`CSI > 4;2m`)
/// for a `csi-u` tmux server so `restore_terminal` and the panic handler reset it.
static MODIFY_OTHER_KEYS_ENABLED: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeyboardDisambiguation {
    None,
    Kitty,
    TmuxModifyOtherKeys,
}

fn tmux_options_use_csi_u(output: &str) -> bool {
    let mut parts = output.split_whitespace();
    let extended_keys = parts.next();
    let format = parts.next();
    matches!(extended_keys, Some("on" | "always")) && format == Some("csi-u")
}

fn query_tmux_uses_csi_u() -> bool {
    let tmux = env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .map(|dir| dir.join("tmux"))
        .chain(["/opt/homebrew/bin/tmux".into(), "/usr/local/bin/tmux".into()])
        .find(|path| path.is_file());
    let Some(tmux) = tmux else {
        return false;
    };
    std::process::Command::new(tmux)
        .args(["display-message", "-p", "#{extended-keys} #{extended-keys-format}"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .is_some_and(|stdout| tmux_options_use_csi_u(&stdout))
}

fn resolve_keyboard_disambiguation(
    in_tmux: bool,
    tmux_csi_u_hint: bool,
    ghostty_or_kitty_env: bool,
    term_program: Option<&str>,
    query_tmux_csi_u: impl FnOnce() -> bool,
) -> KeyboardDisambiguation {
    if in_tmux {
        // tmux ignores Kitty `CSI > 1 u` pushes, so only enable xterm
        // modifyOtherKeys level 2 when tmux is configured for `csi-u` output
        // (crossterm 0.28 drops tmux's default `CSI 27;...~` xterm format).
        if tmux_csi_u_hint || query_tmux_csi_u() {
            KeyboardDisambiguation::TmuxModifyOtherKeys
        } else {
            KeyboardDisambiguation::None
        }
    } else if ghostty_or_kitty_env
        || term_program.is_some_and(|term| {
            term.eq_ignore_ascii_case("ghostty")
                || term.eq_ignore_ascii_case("wezterm")
                || term.eq_ignore_ascii_case("kitty")
        })
    {
        KeyboardDisambiguation::Kitty
    } else {
        KeyboardDisambiguation::None
    }
}

/// Choose the keyboard disambiguation sequence the direct host terminal
/// understands without a blocking stdin capability query at startup.
fn detect_keyboard_disambiguation() -> KeyboardDisambiguation {
    let term_program = env::var("TERM_PROGRAM").ok();
    let has_tmux_env = env::var_os("TMUX").is_some();
    let in_tmux = has_tmux_env
        || term_program
            .as_deref()
            .is_some_and(|term| term.eq_ignore_ascii_case("tmux"));
    let tmux_csi_u_hint = env::var("CRABIGATOR_TMUX_CSI_U").ok().as_deref() == Some("1");
    let ghostty_or_kitty_env =
        env::var_os("GHOSTTY_RESOURCES_DIR").is_some() || env::var_os("KITTY_WINDOW_ID").is_some();
    resolve_keyboard_disambiguation(
        in_tmux,
        tmux_csi_u_hint,
        ghostty_or_kitty_env,
        term_program.as_deref(),
        || has_tmux_env && query_tmux_uses_csi_u(),
    )
}

fn setup_terminal() -> Result<(u16, u16)> {
    let mut stdout = stdout();
    let (cols, rows) = terminal_size()?;
    let keyboard_mode = detect_keyboard_disambiguation();

    // Don't clear the screen - let the CLI start at the bottom
    // and scroll up naturally, preserving existing terminal content above.
    // The scroll region setup will position cursor at the bottom.

    enable_raw_mode()?;

    // Enable bracketed paste
    // Primary screen buffer (no alternate screen) - allows native scrollback
    // Disable mouse capture to allow native text selection
    execute!(stdout, EnableBracketedPaste)?;

    // Push keyboard disambiguation so shifted Ctrl shortcuts (⌃), ⌃{, ⌃})
    // arrive distinctly even before a child CLI enables its own keyboard mode.
    match keyboard_mode {
        KeyboardDisambiguation::Kitty => {
            if execute!(
                stdout,
                PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES)
            )
            .is_ok()
            {
                KITTY_ENHANCEMENT_PUSHED.store(true, Ordering::Relaxed);
            }
        }
        KeyboardDisambiguation::TmuxModifyOtherKeys => {
            if write!(stdout, "{}", terminal::escape::MODIFY_OTHER_KEYS_ENABLE).is_ok()
                && stdout.flush().is_ok()
            {
                MODIFY_OTHER_KEYS_ENABLED.store(true, Ordering::Relaxed);
            }
        }
        KeyboardDisambiguation::None => {}
    }

    Ok((cols, rows))
}

fn restore_terminal(total_rows: u16) -> Result<()> {
    let mut stdout = stdout();
    // Reset scroll region to full screen
    write!(stdout, "{}", terminal::escape::SCROLL_REGION_RESET)?;
    // Move cursor to the bottom of the screen, then down one more line
    // This ensures we're below all content (CLI output + status widgets)
    write!(stdout, "{}", terminal::escape::cursor_to(total_rows, 1))?;
    stdout.flush()?;

    if KITTY_ENHANCEMENT_PUSHED.swap(false, Ordering::Relaxed) {
        let _ = execute!(stdout, PopKeyboardEnhancementFlags);
    }
    if MODIFY_OTHER_KEYS_ENABLED.swap(false, Ordering::Relaxed) {
        let _ = write!(stdout, "{}", terminal::escape::MODIFY_OTHER_KEYS_DISABLE);
    }
    disable_raw_mode()?;
    execute!(stdout, DisableBracketedPaste, Show)?;
    stdout.flush()?;
    Ok(())
}

thread_local! {
    /// When set, the installed panic hook becomes a no-op. Code paths that wrap
    /// known-panic-prone calls (e.g. the vt100 parser) in `catch_unwind` toggle
    /// this on to suppress the full-backtrace dump the default hook emits, which
    /// otherwise floods the terminal.
    static SUPPRESS_PANIC_HOOK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// RAII guard: restores SUPPRESS_PANIC_HOOK to false on drop so the flag can't
/// leak if `catch_quiet`'s body is ever restructured.
struct SuppressGuard;
impl Drop for SuppressGuard {
    fn drop(&mut self) {
        SUPPRESS_PANIC_HOOK.with(|c| c.set(false));
    }
}

/// Run `f` inside `catch_unwind`, suppressing the panic-hook output. Intended for
/// guarding third-party code (vt100) that panics on malformed input; we treat
/// those panics as recoverable and don't want the user's terminal flooded with
/// backtraces.
pub fn catch_quiet<F, R>(f: F) -> std::thread::Result<R>
where
    F: FnOnce() -> R,
{
    SUPPRESS_PANIC_HOOK.with(|c| c.set(true));
    let _guard = SuppressGuard;
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f))
}

/// Run `parser.process(data)` with panic recovery. vt100 can panic on malformed
/// byte sequences and leaves its internal state corrupted afterward, so on panic
/// we replace the parser with a fresh instance preserving dimensions and the
/// caller-supplied scrollback size.
pub fn guarded_process(parser: &mut vt100::Parser, data: &[u8], scrollback: usize) {
    let ptr = parser as *mut vt100::Parser;
    // SAFETY: we only dereference `ptr` inside the closure; the borrow on `parser`
    // is not live during the call, and catch_unwind returns before we resume it.
    let result = catch_quiet(|| unsafe { (*ptr).process(data) });
    if result.is_err() {
        let (rows, cols) = parser.screen().size();
        *parser = vt100::Parser::new(rows, cols, scrollback);
    }
}

/// Run `parser.screen_mut().set_size(rows, cols)` with panic recovery.
pub fn guarded_resize(parser: &mut vt100::Parser, cols: u16, rows: u16) {
    let ptr = parser as *mut vt100::Parser;
    // SAFETY: same reasoning as guarded_process.
    let _ = catch_quiet(|| unsafe { (*ptr).screen_mut().set_size(rows, cols) });
}

fn setup_panic_handler() {
    let original_hook = panic::take_hook();
    panic::set_hook(Box::new(move |panic_info| {
        if SUPPRESS_PANIC_HOOK.with(|c| c.get()) {
            return;
        }
        // First disable raw mode to ensure newlines work
        let _ = disable_raw_mode();
        // Reset scroll region and flush
        let mut stdout = stdout();
        if KITTY_ENHANCEMENT_PUSHED.swap(false, Ordering::Relaxed) {
            let _ = execute!(stdout, PopKeyboardEnhancementFlags);
        }
        if MODIFY_OTHER_KEYS_ENABLED.swap(false, Ordering::Relaxed) {
            let _ = write!(stdout, "{}", terminal::escape::MODIFY_OTHER_KEYS_DISABLE);
        }
        let _ = write!(stdout, "{}", terminal::escape::SCROLL_REGION_RESET);
        let _ = stdout.flush();
        let _ = execute!(stdout, DisableBracketedPaste, Show);
        // Ensure we're on a fresh line
        println!();
        original_hook(panic_info);
    }));
}

/// Generate a unique session ID for this instance
fn generate_session_id() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let pid = std::process::id();
    format!("{:x}{:x}", pid, timestamp % 0xFFFFFFFF)
}

fn main() -> Result<()> {
    let mut args = env::args_os().skip(1);
    if args.next().as_deref() == Some(std::ffi::OsStr::new("--antigravity-status")) {
        let dir = args
            .next()
            .context("Missing Antigravity status directory")?;
        return platforms::antigravity::save_status(
            std::path::Path::new(&dir),
            args.next().as_deref() == Some(std::ffi::OsStr::new("--forward")),
        );
    }
    run()
}

#[tokio::main]
async fn run() -> Result<()> {
    let args = parse_args();

    // Handle subcommands that don't need the full app setup
    match args.command {
        Command::Conductor(args) => return conductor::run(args).await,
        Command::Inspect {
            dir_filter,
            watch,
            raw,
            history,
        } => {
            return inspect::run_inspect(dir_filter, watch, raw, history);
        }
        Command::Pair => {
            return pair::run_pair().await;
        }
        Command::Prs { once } => {
            return prs_board::run_prs_board(once).await;
        }
        Command::InstallLauncher => {
            return launcher::install_launcher().map(|()| {
                println!("URL scheme handler installed.");
                println!("crabigator:// URLs will now open in your terminal.");
            });
        }
        Command::Recap(command) => {
            return recap::run_recap_command(command);
        }
        Command::Key { api_key } => {
            return recap::run_key_command(api_key);
        }
        Command::Cloud(command) => {
            return match command {
                CloudCommand::Set { url, force } => cloud::set_cloud(&url, force).await,
                CloudCommand::Status => cloud::print_cloud_status(),
                CloudCommand::Reset => cloud::reset_cloud(),
            };
        }
        Command::Spawn {
            cwd,
            platform,
            window_id,
        } => {
            let cwd = cwd.unwrap_or_else(|| {
                env::current_dir()
                    .map(|path| path.to_string_lossy().into_owned())
                    .unwrap_or_else(|_| ".".to_string())
            });
            terminal_spawner::spawn_terminal_in_window(
                &cwd,
                platform.map(|kind| kind.as_str()),
                window_id.as_deref(),
            )?;
            println!("Opened a new session in {cwd}");
            return Ok(());
        }
        Command::Run => {}
    }

    // Resolve platform from args, env, or config
    let platform_kind = resolve_platform(args.platform);

    // Generate and set session ID before anything else
    // This ensures the CLI and our stats loading use the same ID
    let session_id = generate_session_id();
    env::set_var("CRABIGATOR_SESSION_ID", &session_id);
    env::set_var("CRABIGATOR_PLATFORM", platform_kind.as_str());
    if args.profile {
        env::set_var("CRABIGATOR_PROFILE", "1");
    }

    let timer = DebugTimer::new(args.profile);

    timer.log("args parsed");
    timer.log(&format!("session_id={}", session_id));
    timer.log(&format!("platform={}", platform_kind.display_name()));

    // Install/update URL scheme handler in background (macOS only, fire and forget)
    #[cfg(target_os = "macos")]
    std::thread::spawn(launcher::ensure_installed);

    // Install/update platform hooks in background thread (fire and forget)
    // Don't block startup - hooks will be ready by the time the CLI needs them
    {
        let timer = timer.clone();
        std::thread::spawn(move || {
            timer.hook_state.store(1, Ordering::SeqCst);
            let begin = Instant::now();
            timer.log("hook install started");

            let result = std::panic::catch_unwind(|| {
                let platform = platforms::platform_for(platform_kind);
                platform.ensure_hooks_installed()
            });

            match result {
                Ok(Ok(())) => {
                    timer.hook_state.store(2, Ordering::SeqCst);
                    timer.duration("hook install finished", begin.elapsed());
                }
                Ok(Err(e)) => {
                    timer.hook_state.store(3, Ordering::SeqCst);
                    timer.set_hook_error(e.to_string());
                    timer.duration("hook install failed", begin.elapsed());
                }
                Err(_) => {
                    timer.hook_state.store(4, Ordering::SeqCst);
                    timer.duration("hook install panicked", begin.elapsed());
                }
            };
        });
    }

    timer.log("Hook installation spawned (background)");

    let begin = Instant::now();
    setup_panic_handler();
    timer.duration("setup panic handler", begin.elapsed());

    // Get terminal size and print session banner BEFORE raw mode
    let (cols, _) = terminal_size()?;
    print_session_banner(&session_id, platform_kind, cols);

    // Make sure the device identity exists before any background task needs
    // it, so two tasks can't each generate a different one on first launch.
    let _ = cloud::DeviceIdentity::load_or_create();

    // Decide about the update prompt from the local cache (instant) and
    // refresh that cache over the network in the background.
    let begin = Instant::now();
    let (update_state, pending_update_check) = start_update_check(platform_kind);
    timer.duration("update check (cached)", begin.elapsed());

    let begin = Instant::now();
    while timer.hook_state.load(Ordering::SeqCst) < 2 && begin.elapsed() < HOOK_INSTALL_GRACE {
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
    timer.duration("hook install wait", begin.elapsed());

    let begin = Instant::now();
    let (cols, rows) = match setup_terminal() {
        Ok(size) => size,
        Err(e) => {
            let _ = disable_raw_mode();
            let _ = execute!(stdout(), DisableBracketedPaste, Show);
            return Err(e);
        }
    };
    timer.duration("setup terminal", begin.elapsed());

    let (result, final_rows, assistant_exit) = {
        let begin = Instant::now();
        let platform = platforms::platform_for(platform_kind);
        let app_result = App::new(
            cols,
            rows,
            platform,
            args.platform_args,
            args.capture,
            update_state,
            pending_update_check,
        )
        .await;
        timer.duration("App::new", begin.elapsed());

        match app_result {
            Ok(mut app) => {
                timer.log("Starting main loop");

                let begin = Instant::now();
                let run_result = app.run().await;
                timer.duration("app.run", begin.elapsed());
                let total_rows = app.total_rows;
                (run_result, total_rows, app.assistant_exit_status())
            }
            Err(e) => {
                let _ = restore_terminal(rows);
                return Err(e);
            }
        }
    };

    let begin = Instant::now();
    let _ = disable_raw_mode();
    let restore_result = restore_terminal(final_rows);
    timer.duration("restore terminal", begin.elapsed());

    if restore_result.is_err() {
        let _ = execute!(stdout(), DisableBracketedPaste, Show);
    }

    println!();

    // Dump startup trace after terminal restore (to stdout, visible in scrollback)
    timer.dump();

    // Surface background hook state/errors after terminal restore.
    match timer.hook_state.load(Ordering::SeqCst) {
        0 => {}
        1 => println!("Warning: Hook installation still running in background."),
        2 => {}
        3 => {
            if let Some(err) = timer
                .hook_error
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .take()
            {
                println!("Warning: Failed to install hooks: {}", err);
            } else {
                println!("Warning: Failed to install hooks.");
            }
        }
        4 => println!("Warning: Hook installation thread panicked."),
        _ => {}
    }

    // An assistant that died on its own is the one thing the session end line
    // cannot show; name it so a startup failure is not mistaken for ours.
    if let Some(status) = assistant_exit.filter(|status| !status.success()) {
        println!(
            "Warning: {} exited with status {}.",
            platform_kind.display_name(),
            status.exit_code()
        );
    }

    // Print session end line with platform and date (get fresh terminal width)
    let end_cols = terminal_size().map(|(c, _)| c).unwrap_or(cols);
    print_session_end_line(platform_kind, end_cols);

    result
}

/// Decide about the update prompt without touching the network.
///
/// The version cache from the previous launch answers instantly: a newer
/// cached version shows the modal prompt (or the banner, if already dismissed).
/// The live check then runs in the background — it records session telemetry
/// and refreshes the cache — and its result reaches the app through the
/// returned receiver so a newly found update still gets a banner this session.
fn start_update_check(
    platform_kind: PlatformKind,
) -> (UpdateState, Option<oneshot::Receiver<UpdateCheckResult>>) {
    let config = Config::load().unwrap_or_default();
    if !config.check_for_updates {
        return (UpdateState::default(), None);
    }

    let state = match cached_update_check() {
        Some(result) if result.update_available && !result.was_dismissed => {
            prompt_for_update(&result)
        }
        Some(result) if result.update_available => UpdateState::from_check(&result, true),
        _ => UpdateState::default(),
    };

    // Spawn only after the prompt so a fresh dismissal isn't overwritten by
    // the check saving its own copy of the cache. The check waits until the
    // assistant has finished starting: probing its version launches a second
    // copy of its binary, and two copies booting at once is a race the CLI
    // was never asked to handle. Telemetry is not urgent.
    let command = platform_kind.command();
    let (tx, rx) = oneshot::channel();
    tokio::spawn(async move {
        tokio::time::sleep(UPDATE_CHECK_DELAY).await;
        let cli_version = tokio::task::spawn_blocking(move || get_cli_version(command))
            .await
            .ok()
            .flatten();
        if let Ok(result) = check_for_update(cli_version).await {
            let _ = tx.send(result);
        }
    });

    (state, Some(rx))
}

/// Show the "Update now?" modal for a known-newer version and return the
/// state the app should display afterwards.
fn prompt_for_update(check_result: &UpdateCheckResult) -> UpdateState {
    let version = check_result.new_version.as_deref().unwrap_or("unknown");
    let current = crate::update::CURRENT_VERSION;
    let install_method = detect_install_method();
    let update_cmd = install_method.update_command();

    // Print update prompt
    println!();
    println!(
        "{}  {}Update available v{} → v{}{}",
        terminal::escape::fg(terminal::escape::color::CYAN),
        terminal::escape::BOLD,
        current,
        version,
        terminal::escape::RESET
    );
    if let Some(summary) = check_result.summary.as_deref() {
        println!(
            "{}  What's new: {}{}{}",
            terminal::escape::fg(terminal::escape::color::GRAY),
            terminal::escape::fg(231),
            summary,
            terminal::escape::RESET
        );
    }
    println!(
        "{}  Run: {}{}{}",
        terminal::escape::fg(terminal::escape::color::GRAY),
        terminal::escape::fg(terminal::escape::color::GREEN),
        update_cmd,
        terminal::escape::RESET
    );
    println!();
    print!(
        "{}  Update now? [y/N] {}",
        terminal::escape::fg(terminal::escape::color::GRAY),
        terminal::escape::RESET
    );
    let _ = stdout().flush();

    // Read single character response (non-blocking with timeout)
    let response = read_single_char_with_timeout(Duration::from_secs(10));

    println!(); // Move to next line after input

    match response {
        Some('y') | Some('Y') => {
            // Run update command
            println!(
                "{}  Running: {}{}{}",
                terminal::escape::fg(terminal::escape::color::GRAY),
                terminal::escape::fg(terminal::escape::color::GREEN),
                update_cmd,
                terminal::escape::RESET
            );
            println!();

            // Execute the update command
            let status = if cfg!(windows) {
                std::process::Command::new("cmd")
                    .arg("/C")
                    .arg(update_cmd)
                    .status()
            } else {
                std::process::Command::new("sh")
                    .arg("-c")
                    .arg(update_cmd)
                    .status()
            };

            match status {
                Ok(s) if s.success() => {
                    println!();
                    println!(
                        "{}  Update complete! Please restart crabigator.{}",
                        terminal::escape::fg(terminal::escape::color::GREEN),
                        terminal::escape::RESET
                    );
                    std::process::exit(0);
                }
                Ok(s) => {
                    println!();
                    println!(
                        "{}  Update failed (exit code: {:?}). Continuing with current version.{}",
                        terminal::escape::fg(terminal::escape::color::RED),
                        s.code(),
                        terminal::escape::RESET
                    );
                }
                Err(e) => {
                    println!();
                    println!(
                        "{}  Update failed: {}. Continuing with current version.{}",
                        terminal::escape::fg(terminal::escape::color::RED),
                        e,
                        terminal::escape::RESET
                    );
                }
            }
            // Continue with current version, show banner
            UpdateState::from_check(check_result, true)
        }
        _ => {
            // User said no or timeout - dismiss this version and show banner
            let _ = dismiss_version(version);
            UpdateState::from_check(check_result, true)
        }
    }
}

/// Read a single character with timeout (for update prompt)
fn read_single_char_with_timeout(timeout: Duration) -> Option<char> {
    use crossterm::event::{self, Event, KeyCode, KeyEventKind};
    use crossterm::terminal::{disable_raw_mode, enable_raw_mode};

    struct RawModeGuard {
        enabled: bool,
    }

    impl RawModeGuard {
        fn new() -> Self {
            Self {
                enabled: enable_raw_mode().is_ok(),
            }
        }
    }

    impl Drop for RawModeGuard {
        fn drop(&mut self) {
            if self.enabled {
                let _ = disable_raw_mode();
            }
        }
    }

    let raw_guard = RawModeGuard::new();
    if !raw_guard.enabled {
        return None;
    }

    let deadline = Instant::now() + timeout;
    let mut result = None;

    loop {
        let remaining = deadline
            .checked_duration_since(Instant::now())
            .unwrap_or(Duration::ZERO);
        if remaining.is_zero() {
            break;
        }

        match event::poll(remaining) {
            Ok(true) => match event::read() {
                Ok(Event::Key(key)) if key.kind == KeyEventKind::Press => match key.code {
                    KeyCode::Char(c) => {
                        result = Some(c);
                        break;
                    }
                    KeyCode::Enter => {
                        result = Some('\n');
                        break;
                    }
                    _ => {}
                },
                Ok(_) => {}
                Err(_) => break,
            },
            Ok(false) => break,
            Err(_) => break,
        }
    }

    // Drain any queued input so it doesn't leak into the main app.
    while event::poll(Duration::from_millis(0)).unwrap_or(false) {
        let _ = event::read();
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tmux_options_require_enabled_extended_keys_and_csi_u_format() {
        assert!(tmux_options_use_csi_u("on csi-u\n"));
        assert!(tmux_options_use_csi_u("always csi-u"));
        assert!(!tmux_options_use_csi_u("off csi-u"));
        assert!(!tmux_options_use_csi_u("on xterm"));
        assert!(!tmux_options_use_csi_u("always xterm"));
        assert!(!tmux_options_use_csi_u(""));
    }

    #[test]
    fn keyboard_disambiguation_handles_tmux_and_direct_terminals() {
        assert_eq!(
            resolve_keyboard_disambiguation(true, true, true, Some("tmux"), || {
                panic!("hint should avoid spawning tmux")
            }),
            KeyboardDisambiguation::TmuxModifyOtherKeys
        );
        assert_eq!(
            resolve_keyboard_disambiguation(true, false, true, Some("tmux"), || true),
            KeyboardDisambiguation::TmuxModifyOtherKeys
        );
        // Inherited GHOSTTY_RESOURCES_DIR inside a non-csi-u tmux must not
        // send Kitty CSI > 1 u or trigger xterm CSI 27;...~ sequences.
        assert_eq!(
            resolve_keyboard_disambiguation(true, false, true, Some("tmux"), || false),
            KeyboardDisambiguation::None
        );
        assert_eq!(
            resolve_keyboard_disambiguation(false, false, true, Some("ghostty"), || false),
            KeyboardDisambiguation::Kitty
        );
        assert_eq!(
            resolve_keyboard_disambiguation(false, false, false, Some("WezTerm"), || false),
            KeyboardDisambiguation::Kitty
        );
        assert_eq!(
            resolve_keyboard_disambiguation(false, true, false, Some("Apple_Terminal"), || false),
            KeyboardDisambiguation::None
        );
    }

    #[test]
    fn rust_module_roots_use_folder_rs_not_mod_rs() {
        fn find_mod_rs(dir: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).expect("read src dir") {
                let path = entry.expect("dir entry").path();
                if path.is_dir() {
                    find_mod_rs(&path, found);
                } else if path.file_name().is_some_and(|name| name == "mod.rs") {
                    found.push(path);
                }
            }
        }
        let mut violations = Vec::new();
        find_mod_rs(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut violations,
        );
        assert!(
            violations.is_empty(),
            "Use folder.rs instead of folder/mod.rs for Rust module roots: {violations:?}"
        );
    }
}
