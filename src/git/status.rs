use anyhow::Result;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::process::Command;

const REPO_IDENTITY_CACHE_TTL: Duration = Duration::from_secs(60);

fn repo_identity_cache() -> &'static Mutex<HashMap<PathBuf, (Instant, (String, String))>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, (Instant, (String, String))>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

#[derive(Clone, Debug)]
pub struct FileStatus {
    pub status: String,
    pub path: String,
    pub additions: usize,
    pub deletions: usize,
    pub is_folder: bool,
    pub file_count: usize,
}

impl FileStatus {
    /// Total lines changed (additions + deletions)
    pub fn total_changes(&self) -> usize {
        self.additions + self.deletions
    }
}

#[derive(Clone, Debug, Default)]
pub struct GitCommit {
    pub hash: String,
    pub short_hash: String,
    pub timestamp: u64,
    pub subject: String,
}

#[derive(Clone, Debug, Default)]
pub struct GitState {
    pub files: Vec<FileStatus>,
    pub recent_commits: Vec<GitCommit>,
    /// Commits ahead of the upstream tracking branch, if one exists.
    pub ahead: usize,
    /// Commits behind the upstream tracking branch, if one exists.
    pub behind: usize,
    /// Repository owner parsed from the origin remote, when available.
    pub repo_owner: String,
    /// Repository name parsed from the origin remote or worktree root.
    pub repo_name: String,
    pub branch: String,
    pub is_repo: bool,
    pub loading: bool,
}

impl GitState {
    pub fn new() -> Self {
        Self {
            loading: true,
            ..Self::default()
        }
    }

    #[allow(dead_code)]
    pub async fn refresh(&self) -> Result<Self> {
        let cwd = std::env::current_dir()?;
        self.refresh_in_dir(&cwd).await
    }

    pub async fn refresh_in_dir(&self, dir: &Path) -> Result<Self> {
        let profile = std::env::var("CRABIGATOR_PROFILE").is_ok();
        let start = std::time::Instant::now();
        let mut state = GitState::default();

        // Check if we're in a git repo
        let status_output = Command::new("git")
            .args(["rev-parse", "--is-inside-work-tree"])
            .env("GIT_OPTIONAL_LOCKS", "0")
            .current_dir(dir)
            .output()
            .await;

        match status_output {
            Ok(output) if output.status.success() => {
                state.is_repo = true;
            }
            _ => {
                return Ok(state);
            }
        }

        // Run branch, recent commits, upstream ahead/behind, status, and numstats concurrently.
        let (
            repo_id,
            branch_out,
            recent_commits,
            ahead_behind,
            status_out,
            numstat_out,
            cached_numstat_out,
        ) = tokio::join!(
            Self::repository_identity(dir),
            Command::new("git")
                .args(["branch", "--show-current"])
                .env("GIT_OPTIONAL_LOCKS", "0")
                .current_dir(dir)
                .output(),
            Self::recent_commits(dir),
            Self::upstream_ahead_behind(dir),
            Command::new("git")
                .args(["status", "--porcelain", "-uall"])
                .env("GIT_OPTIONAL_LOCKS", "0")
                .current_dir(dir)
                .output(),
            Command::new("git")
                .args(["diff", "--numstat"])
                .env("GIT_OPTIONAL_LOCKS", "0")
                .current_dir(dir)
                .output(),
            Command::new("git")
                .args(["diff", "--cached", "--numstat"])
                .env("GIT_OPTIONAL_LOCKS", "0")
                .current_dir(dir)
                .output(),
        );

        (state.repo_owner, state.repo_name) = repo_id;
        state.recent_commits = recent_commits;
        (state.ahead, state.behind) = ahead_behind;

        if let Ok(output) = branch_out {
            if output.status.success() {
                state.branch = String::from_utf8_lossy(&output.stdout).trim().to_string();
            }
        }

        // Get file statuses using porcelain format
        // -uall shows individual files in untracked directories instead of aggregating
        if let Ok(output) = status_out {
            if output.status.success() {
                let stdout = String::from_utf8_lossy(&output.stdout);
                for line in stdout.lines() {
                    if line.len() >= 3 {
                        let status = line[0..2].trim().to_string();
                        let path = unquote_git_path(&line[3..]);

                        // Detect if this is an untracked folder
                        let is_folder = status == "??" && path.ends_with('/');

                        state.files.push(FileStatus {
                            status,
                            path,
                            additions: 0,
                            deletions: 0,
                            is_folder,
                            file_count: 0,
                        });
                    }
                }
            }
        }

        // Count files in untracked folders
        // Note: This can be slow on large directories (node_modules, venv, etc.)
        let folder_start = std::time::Instant::now();
        for file in &mut state.files {
            if file.is_folder {
                file.file_count = Self::count_files_in_folder(dir, &file.path).await;
            }
        }
        if profile && folder_start.elapsed().as_millis() > 100 {
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open("/tmp/crabigator-profile.log")
            {
                use std::io::Write;
                let _ = writeln!(
                    f,
                    "[profile] count_files_in_folder took {:?}",
                    folder_start.elapsed()
                );
            }
        }

        // Apply diff --numstat and --cached --numstat using an O(1) index map.
        if !state.files.is_empty() {
            let mut path_index: HashMap<String, usize> =
                HashMap::with_capacity(state.files.len());
            for (idx, file) in state.files.iter().enumerate() {
                path_index.entry(file.path.clone()).or_insert(idx);
            }
            if let Ok(output) = numstat_out {
                if output.status.success() {
                    let stdout = String::from_utf8_lossy(&output.stdout);
                    Self::parse_numstat_indexed(&stdout, &mut state.files, &path_index);
                }
            }
            if let Ok(output) = cached_numstat_out {
                if output.status.success() {
                    let stdout = String::from_utf8_lossy(&output.stdout);
                    Self::parse_numstat_indexed(&stdout, &mut state.files, &path_index);
                }
            }
        }

        // Count lines for untracked files and newly added files without diff stats
        for file in &mut state.files {
            // Skip folders and files that already have stats
            if file.is_folder || file.additions > 0 || file.deletions > 0 {
                continue;
            }
            // Count lines for untracked (??) or newly added (A) files
            if file.status == "??" || file.status == "A" {
                file.additions = Self::count_lines_in_file(dir, &file.path).await;
            }
        }

        // Sort files by total changes (descending)
        state
            .files
            .sort_by_key(|f| std::cmp::Reverse(f.total_changes()));

        if profile && start.elapsed().as_millis() > 100 {
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open("/tmp/crabigator-profile.log")
            {
                use std::io::Write;
                let _ = writeln!(f, "[profile] GitState::refresh took {:?}", start.elapsed());
            }
        }

        Ok(state)
    }

    fn parse_numstat_indexed(
        numstat: &str,
        files: &mut [FileStatus],
        path_index: &HashMap<String, usize>,
    ) {
        for line in numstat.lines() {
            let mut parts = line.split('\t');
            let (Some(add_s), Some(del_s), Some(path)) = (parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            if let Some(&idx) = path_index.get(path) {
                let additions = add_s.parse::<usize>().unwrap_or(0);
                let deletions = del_s.parse::<usize>().unwrap_or(0);
                files[idx].additions += additions;
                files[idx].deletions += deletions;
            }
        }
    }

    async fn recent_commits(base_dir: &Path) -> Vec<GitCommit> {
        let result = tokio::time::timeout(
            std::time::Duration::from_millis(300),
            Command::new("git")
                .args(["log", "-n", "20", "--format=%H%x1f%h%x1f%ct%x1f%s"])
                .env("GIT_OPTIONAL_LOCKS", "0")
                .current_dir(base_dir)
                .output(),
        )
        .await;

        match result {
            Ok(Ok(output)) if output.status.success() => {
                let stdout = String::from_utf8_lossy(&output.stdout);
                stdout
                    .lines()
                    .filter_map(|line| {
                        let parts: Vec<&str> = line.splitn(4, '\x1f').collect();
                        if parts.len() != 4 || parts[0].is_empty() || parts[1].is_empty() {
                            return None;
                        }

                        let timestamp = parts[2].parse::<u64>().ok()?;
                        Some(GitCommit {
                            hash: parts[0].to_string(),
                            short_hash: parts[1].to_string(),
                            timestamp,
                            subject: parts[3].to_string(),
                        })
                    })
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    async fn upstream_ahead_behind(base_dir: &Path) -> (usize, usize) {
        let result = tokio::time::timeout(
            std::time::Duration::from_millis(200),
            Command::new("git")
                .args(["rev-list", "--left-right", "--count", "@{u}...HEAD"])
                .env("GIT_OPTIONAL_LOCKS", "0")
                .current_dir(base_dir)
                .output(),
        )
        .await;
        match result {
            Ok(Ok(output)) if output.status.success() => {
                let text = String::from_utf8_lossy(&output.stdout);
                let mut parts = text.split_whitespace();
                let behind = parts
                    .next()
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or(0);
                let ahead = parts
                    .next()
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or(0);
                (ahead, behind)
            }
            _ => (0, 0),
        }
    }

    async fn repository_identity(base_dir: &Path) -> (String, String) {
        if let Ok(cache) = repo_identity_cache().lock() {
            if let Some((cached_at, identity)) = cache.get(base_dir) {
                if cached_at.elapsed() < REPO_IDENTITY_CACHE_TTL {
                    return identity.clone();
                }
            }
        }

        let identity = if let Ok(output) = Command::new("git")
            .args(["remote", "get-url", "origin"])
            .env("GIT_OPTIONAL_LOCKS", "0")
            .current_dir(base_dir)
            .output()
            .await
        {
            if output.status.success() {
                let remote = String::from_utf8_lossy(&output.stdout);
                parse_remote_identity(remote.trim())
            } else {
                None
            }
        } else {
            None
        };

        let result = match identity {
            Some(pair) => pair,
            None => {
                let name = Command::new("git")
                    .args(["rev-parse", "--show-toplevel"])
                    .env("GIT_OPTIONAL_LOCKS", "0")
                    .current_dir(base_dir)
                    .output()
                    .await
                    .ok()
                    .filter(|output| output.status.success())
                    .and_then(|output| {
                        Path::new(String::from_utf8_lossy(&output.stdout).trim())
                            .file_name()
                            .map(|name| name.to_string_lossy().into_owned())
                    })
                    .unwrap_or_default();
                (String::new(), name)
            }
        };

        if let Ok(mut cache) = repo_identity_cache().lock() {
            if cache.len() > 64 {
                cache.clear();
            }
            cache.insert(base_dir.to_path_buf(), (Instant::now(), result.clone()));
        }
        result
    }

    /// Count lines in a file by reading it directly
    async fn count_lines_in_file(base_dir: &Path, path: &str) -> usize {
        let file_path = base_dir.join(path);

        // Read the file content with a timeout
        let result = tokio::time::timeout(
            std::time::Duration::from_millis(200),
            tokio::fs::read(&file_path),
        )
        .await;

        match result {
            Ok(Ok(contents)) => {
                // Count newlines (each \n is a line)
                // Add 1 if file doesn't end with newline but has content
                let newlines = contents.iter().filter(|&&b| b == b'\n').count();
                if contents.is_empty() {
                    0
                } else if contents.last() == Some(&b'\n') {
                    newlines
                } else {
                    newlines + 1
                }
            }
            _ => 0,
        }
    }

    /// Count files inside an untracked folder using find
    async fn count_files_in_folder(base_dir: &Path, path: &str) -> usize {
        // Skip known slow directories
        let slow_dirs = [
            "node_modules",
            "venv",
            ".venv",
            "__pycache__",
            "target",
            ".git",
            "vendor",
        ];
        if slow_dirs.iter().any(|d| path.contains(d)) {
            return 0;
        }

        // Use timeout to prevent blocking on large directories
        let folder_path = path.trim_end_matches('/').to_string();
        let result = tokio::time::timeout(
            std::time::Duration::from_millis(200),
            Command::new("find")
                .args([&folder_path, "-type", "f", "-maxdepth", "3"])
                .current_dir(base_dir)
                .output(),
        )
        .await;

        match result {
            Ok(Ok(output)) if output.status.success() => {
                let stdout = String::from_utf8_lossy(&output.stdout);
                stdout.lines().count()
            }
            _ => 0,
        }
    }
}

/// Unquote a git-quoted path (paths with spaces are quoted by git status --porcelain)
/// Git uses C-style quoting: "path with \"quotes\" and spaces"
fn unquote_git_path(path: &str) -> String {
    let path = path.trim();
    if path.starts_with('"') && path.ends_with('"') && path.len() >= 2 {
        let inner = &path[1..path.len() - 1];
        // Unescape C-style escape sequences
        let mut result = String::with_capacity(inner.len());
        let mut chars = inner.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.next() {
                    Some('\\') => result.push('\\'),
                    Some('"') => result.push('"'),
                    Some('n') => result.push('\n'),
                    Some('t') => result.push('\t'),
                    Some('r') => result.push('\r'),
                    Some(other) => {
                        result.push('\\');
                        result.push(other);
                    }
                    None => result.push('\\'),
                }
            } else {
                result.push(c);
            }
        }
        result
    } else {
        path.to_string()
    }
}

/// Git lists the main checkout first, even when called from a linked worktree.
pub fn main_worktree(dir: &Path) -> Option<String> {
    let output = std::process::Command::new("git")
        .args(["worktree", "list", "--porcelain", "-z"])
        .current_dir(dir)
        .output()
        .ok()?;
    let listing = std::str::from_utf8(&output.stdout).ok()?;
    let first = listing.split("\0\0").next()?;
    let mut fields = first.split('\0');
    let folder = fields.next()?.strip_prefix("worktree ")?;
    (output.status.success() && !fields.any(|field| field == "bare")).then(|| folder.to_owned())
}

/// The scope this directory's PR dispositions should use: `path:<dir>` when
/// it is a linked git worktree, so a dismissal there sticks to the worktree
/// and future sessions in it inherit the decision. A main checkout returns
/// None — several sessions can share it at once, so its dispositions key by
/// session instead.
pub fn worktree_pr_scope(dir: &Path) -> Option<String> {
    let output = std::process::Command::new("git")
        .args(["rev-parse", "--git-dir", "--git-common-dir"])
        .env("GIT_OPTIONAL_LOCKS", "0")
        .current_dir(dir)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut lines = stdout.lines();
    let git_dir = lines.next()?.trim();
    let common_dir = lines.next()?.trim();
    // A linked worktree's private git dir lives under the main checkout's
    // (`…/.git/worktrees/<name>` vs `…/.git`); in the main checkout the two
    // answers are the same directory.
    if git_dir.is_empty() || common_dir.is_empty() || git_dir == common_dir {
        return None;
    }
    Some(format!("path:{}", dir.display()))
}

/// Parse the final owner/repository pair from common HTTPS, SSH, and scp-like
/// Git remotes. The host is intentionally irrelevant: the PR board is scoped
/// to the user's sessions, not to one GitHub organization.
pub(crate) fn parse_remote_identity(remote: &str) -> Option<(String, String)> {
    let normalized = remote
        .trim()
        .trim_end_matches('/')
        .trim_end_matches(".git")
        .replace(':', "/");
    let mut parts = normalized.split('/').filter(|part| !part.is_empty()).rev();
    let repo = parts.next()?.to_string();
    let owner = parts.next()?.rsplit('@').next()?.to_string();
    (!owner.is_empty() && !repo.is_empty()).then_some((owner, repo))
}

#[cfg(test)]
mod tests {
    use super::{main_worktree, parse_remote_identity, worktree_pr_scope};

    /// Only a linked worktree gets a path scope; the main checkout (shared by
    /// parallel sessions) and a non-repo directory key by session instead.
    #[test]
    fn worktree_scope_only_for_linked_worktrees() {
        let temp = tempfile::tempdir().expect("temp dir");
        let main = temp.path().join("main");
        std::fs::create_dir(&main).expect("main dir");
        let git = |args: &[&str], dir: &std::path::Path| {
            let output = std::process::Command::new("git")
                .args(args)
                .current_dir(dir)
                .output()
                .expect("git runs");
            assert!(output.status.success(), "git {args:?} failed");
        };
        git(&["init", "-q"], &main);
        git(
            &[
                "-c",
                "user.email=t@t",
                "-c",
                "user.name=t",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "init",
            ],
            &main,
        );

        assert_eq!(
            worktree_pr_scope(&main),
            None,
            "main checkout has no path scope"
        );
        assert_eq!(worktree_pr_scope(temp.path()), None, "non-repo dir");

        let linked = temp.path().join("linked");
        git(
            &[
                "worktree",
                "add",
                "-q",
                linked.to_str().unwrap(),
                "-b",
                "scoped",
            ],
            &main,
        );
        assert_eq!(main_worktree(&linked), main_worktree(&main));
        assert_eq!(main_worktree(&main).as_deref(), main.canonicalize().unwrap().to_str());
        assert_eq!(main_worktree(temp.path()), None);
        assert_eq!(
            worktree_pr_scope(&linked),
            Some(format!("path:{}", linked.display()))
        );
    }

    #[test]
    fn parses_repository_identity_from_common_remotes() {
        for remote in [
            "git@github.com:samuelclay/crabigator.git",
            "ssh://git@github.com/samuelclay/crabigator.git",
            "https://github.com/samuelclay/crabigator.git",
        ] {
            assert_eq!(
                parse_remote_identity(remote),
                Some(("samuelclay".to_string(), "crabigator".to_string()))
            );
        }
    }
}
