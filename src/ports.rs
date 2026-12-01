//! Local listening-port monitor scoped to the active session and repository.
//!
//! Runs `lsof` + `ps` on a background thread only while a Ports module is
//! visible, keeping only listeners spawned by the assistant PTY process tree
//! or whose working directory lies inside this session's repository directory.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const SCAN_INTERVAL: Duration = Duration::from_secs(5);

/// One listening TCP port associated with this session or repository.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ListeningPort {
    pub port: u16,
    pub pid: u32,
    pub command: String,
    pub address: String,
    pub url: String,
    /// True when the listener is a descendant of the assistant PTY PID.
    pub from_session: bool,
}

/// Asynchronous monitor that polls listening ports only when needed.
pub struct PortMonitor {
    ports: Vec<ListeningPort>,
    pending: Option<mpsc::Receiver<Vec<ListeningPort>>>,
    last_scan: Option<Instant>,
    last_pid: Option<u32>,
    last_cwd: PathBuf,
    scanning: bool,
}

impl Default for PortMonitor {
    fn default() -> Self {
        Self::new()
    }
}

impl PortMonitor {
    pub fn new() -> Self {
        Self {
            ports: Vec::new(),
            pending: None,
            last_scan: None,
            last_pid: None,
            last_cwd: PathBuf::new(),
            scanning: false,
        }
    }

    pub fn ports(&self) -> &[ListeningPort] {
        &self.ports
    }

    /// True before the first scan completes.
    pub fn loading(&self) -> bool {
        self.last_scan.is_none() && self.scanning
    }

    /// Poll finished background results and start a fresh scan when `active`
    /// is true and the cache is stale. Returns true when `ports()` changed.
    pub fn poll(&mut self, active: bool, pty_pid: Option<u32>, cwd: &Path) -> bool {
        let mut changed = false;
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(found) => {
                    self.pending = None;
                    self.scanning = false;
                    self.last_scan = Some(Instant::now());
                    if self.ports != found {
                        self.ports = found;
                        changed = true;
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.pending = None;
                    self.scanning = false;
                    self.last_scan = Some(Instant::now());
                }
            }
        }

        if !active || self.pending.is_some() {
            return changed;
        }

        let scope_changed = self.last_pid != pty_pid || self.last_cwd != cwd;
        let stale = self
            .last_scan
            .is_none_or(|t| t.elapsed() >= SCAN_INTERVAL);
        if scope_changed || stale {
            self.last_pid = pty_pid;
            self.last_cwd = cwd.to_path_buf();
            self.scanning = true;
            let cwd_owned = cwd.to_path_buf();
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || {
                let found = scan_ports(pty_pid, &cwd_owned);
                let _ = tx.send(found);
            });
            self.pending = Some(rx);
        }

        changed
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct RawListener {
    pid: u32,
    command: String,
    address: String,
    port: u16,
}

#[cfg(unix)]
fn scan_ports(pty_pid: Option<u32>, cwd: &Path) -> Vec<ListeningPort> {
    use std::process::Command;

    let Ok(output) = Command::new("lsof")
        .args(["-nP", "-iTCP", "-sTCP:LISTEN", "-F", "pcn"])
        .output()
    else {
        return Vec::new();
    };
    if !output.status.success() && output.stdout.is_empty() {
        return Vec::new();
    }
    let listeners = parse_lsof_listeners(&String::from_utf8_lossy(&output.stdout));
    if listeners.is_empty() {
        return Vec::new();
    }

    let session_pids = pty_pid
        .map(|root| {
            let ps_out = Command::new("ps")
                .args(["-eo", "pid=,ppid="])
                .output()
                .ok()
                .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
                .unwrap_or_default();
            collect_descendants(root, &ps_out)
        })
        .unwrap_or_default();

    let mut non_session_pids: Vec<u32> = listeners
        .iter()
        .map(|l| l.pid)
        .filter(|pid| !session_pids.contains(pid))
        .collect();
    non_session_pids.sort_unstable();
    non_session_pids.dedup();

    let cwd_map = if non_session_pids.is_empty() {
        HashMap::new()
    } else {
        let pid_arg = non_session_pids
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(",");
        Command::new("lsof")
            .args(["-a", "-d", "cwd", "-Fn", "-p", &pid_arg])
            .output()
            .ok()
            .map(|o| parse_lsof_cwds(&String::from_utf8_lossy(&o.stdout)))
            .unwrap_or_default()
    };

    let canonical_target = std::fs::canonicalize(cwd).unwrap_or_else(|_| cwd.to_path_buf());
    filter_and_dedup_listeners(&listeners, &session_pids, &cwd_map, &canonical_target)
}

#[cfg(not(unix))]
fn scan_ports(_pty_pid: Option<u32>, _cwd: &Path) -> Vec<ListeningPort> {
    Vec::new()
}

fn filter_and_dedup_listeners(
    listeners: &[RawListener],
    session_pids: &HashSet<u32>,
    cwd_map: &HashMap<u32, PathBuf>,
    target_cwd: &Path,
) -> Vec<ListeningPort> {
    let mut seen: HashSet<(u16, u32)> = HashSet::new();
    let mut result = Vec::new();

    for l in listeners {
        let from_session = session_pids.contains(&l.pid);
        let in_repo = if from_session {
            true
        } else if let Some(proc_cwd) = cwd_map.get(&l.pid) {
            let canonical_proc =
                std::fs::canonicalize(proc_cwd).unwrap_or_else(|_| proc_cwd.clone());
            canonical_proc.starts_with(target_cwd)
        } else {
            false
        };

        if !in_repo || !seen.insert((l.port, l.pid)) {
            continue;
        }

        result.push(ListeningPort {
            port: l.port,
            pid: l.pid,
            command: l.command.clone(),
            address: l.address.clone(),
            url: format!("http://localhost:{}", l.port),
            from_session,
        });
    }

    result.sort_by(|a, b| {
        b.from_session
            .cmp(&a.from_session)
            .then_with(|| a.port.cmp(&b.port))
            .then_with(|| a.pid.cmp(&b.pid))
    });
    result
}

/// Parse `lsof -nP -iTCP -sTCP:LISTEN -F pcn` output.
fn parse_lsof_listeners(stdout: &str) -> Vec<RawListener> {
    let mut out = Vec::new();
    let mut cur_pid: Option<u32> = None;
    let mut cur_cmd = String::new();

    for line in stdout.lines() {
        let Some(tag) = line.as_bytes().first().copied() else {
            continue;
        };
        let rest = &line[1..];
        match tag {
            b'p' => {
                cur_pid = rest.trim().parse::<u32>().ok();
                cur_cmd.clear();
            }
            b'c' => {
                cur_cmd = rest.trim().to_string();
            }
            b'n' => {
                if let (Some(pid), Some((address, port))) = (cur_pid, extract_host_port(rest)) {
                    out.push(RawListener {
                        pid,
                        command: if cur_cmd.is_empty() {
                            "process".to_string()
                        } else {
                            cur_cmd.clone()
                        },
                        address,
                        port,
                    });
                }
            }
            _ => {}
        }
    }
    out
}

/// Extract `(host, port)` from an `lsof` `n` line such as `127.0.0.1:3000`,
/// `[::1]:8787`, or `*:5173`.
fn extract_host_port(raw: &str) -> Option<(String, u16)> {
    let trimmed = raw.trim().split("->").next()?.trim();
    let colon = trimmed.rfind(':')?;
    let host = trimmed[..colon].trim();
    let port_str = trimmed[colon + 1..].trim();
    let port = port_str.parse::<u16>().ok()?;
    let normalized_host = host.trim_start_matches('[').trim_end_matches(']');
    Some((normalized_host.to_string(), port))
}

/// Collect `root` and every descendant PID from `ps -eo pid=,ppid=` output.
fn collect_descendants(root: u32, ps_stdout: &str) -> HashSet<u32> {
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    for line in ps_stdout.lines() {
        let mut parts = line.split_whitespace();
        let (Some(pid_s), Some(ppid_s)) = (parts.next(), parts.next()) else {
            continue;
        };
        if let (Ok(pid), Ok(ppid)) = (pid_s.parse::<u32>(), ppid_s.parse::<u32>()) {
            children.entry(ppid).or_default().push(pid);
        }
    }

    let mut result = HashSet::new();
    let mut stack = vec![root];
    while let Some(pid) = stack.pop() {
        if result.insert(pid) {
            if let Some(kids) = children.get(&pid) {
                stack.extend(kids.iter().copied());
            }
        }
    }
    result
}

/// Parse `lsof -a -d cwd -Fn -p ...` output into `pid -> cwd`.
fn parse_lsof_cwds(stdout: &str) -> HashMap<u32, PathBuf> {
    let mut out = HashMap::new();
    let mut cur_pid: Option<u32> = None;

    for line in stdout.lines() {
        let Some(tag) = line.as_bytes().first().copied() else {
            continue;
        };
        let rest = &line[1..];
        match tag {
            b'p' => cur_pid = rest.trim().parse::<u32>().ok(),
            b'n' => {
                if let Some(pid) = cur_pid {
                    let path = rest.trim();
                    if !path.is_empty() {
                        out.insert(pid, PathBuf::from(path));
                    }
                }
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lsof_listeners_and_ipv6_addresses() {
        let sample = "p1234\ncnode\nf22\nn127.0.0.1:3000\nn[::1]:3000\np5678\ncwrangler\nn*:8787\n";
        let listeners = parse_lsof_listeners(sample);
        assert_eq!(listeners.len(), 3);
        assert_eq!(listeners[0].pid, 1234);
        assert_eq!(listeners[0].command, "node");
        assert_eq!(listeners[0].port, 3000);
        assert_eq!(listeners[1].address, "::1");
        assert_eq!(listeners[2].port, 8787);
        assert_eq!(listeners[2].address, "*");
    }

    #[test]
    fn collects_session_descendants_and_filters_to_session_or_repo_cwd() {
        let ps = "100 1\n200 100\n300 200\n999 1\n888 1\n";
        let session = collect_descendants(100, ps);
        assert!(session.contains(&100));
        assert!(session.contains(&200));
        assert!(session.contains(&300));
        assert!(!session.contains(&999));

        let cwds = parse_lsof_cwds("p999\nn/tmp/myrepo/web\np888\nn/tmp/other\n");
        let listeners = vec![
            RawListener {
                pid: 300,
                command: "vite".into(),
                address: "127.0.0.1".into(),
                port: 5173,
            },
            RawListener {
                pid: 300,
                command: "vite".into(),
                address: "::1".into(),
                port: 5173,
            },
            RawListener {
                pid: 999,
                command: "wrangler".into(),
                address: "127.0.0.1".into(),
                port: 8787,
            },
            RawListener {
                pid: 888,
                command: "postgres".into(),
                address: "127.0.0.1".into(),
                port: 5432,
            },
        ];

        let filtered =
            filter_and_dedup_listeners(&listeners, &session, &cwds, Path::new("/tmp/myrepo"));
        assert_eq!(filtered.len(), 2);
        assert_eq!(filtered[0].port, 5173);
        assert!(filtered[0].from_session);
        assert_eq!(filtered[1].port, 8787);
        assert!(!filtered[1].from_session);
    }
}
