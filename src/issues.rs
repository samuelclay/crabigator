//! Linked issue and ticket tracking (GitHub Issues & Linear).
//!
//! Scrapes session turns for GitHub issue URLs and Linear issue URLs,
//! displays clickable links immediately (using humanized URL slugs for Linear),
//! and enriches live titles and workflow states in the background via `gh`
//! (GitHub) and the Linear GraphQL API (when `LINEAR_API_KEY` or
//! `~/.crabigator/linear_api_key` is available).

use std::collections::{HashMap, HashSet};
use std::process::Command;
use std::sync::{mpsc, OnceLock};
use std::time::{Duration, Instant};

use regex::Regex;

use crate::config::Config;
use crate::recap::TrackingTurn;

const MAX_IN_FLIGHT: usize = 2;
const REFRESH_INTERVAL: Duration = Duration::from_secs(120);

fn github_issue_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"https://github\.com/([A-Za-z0-9_.-]+)/([A-Za-z0-9_.-]+)/issues/(\d+)")
            .expect("valid github issue regex")
    })
}

fn linear_issue_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"https://linear\.app/([A-Za-z0-9_-]+)/issue/([A-Z][A-Z0-9]{1,9}-\d+)(?:/([A-Za-z0-9_-]+))?",
        )
        .expect("valid linear issue regex")
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IssueSource {
    GitHub,
    Linear,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TrackedIssue {
    pub source: IssueSource,
    /// Canonical dedup key (`owner/repo#42` or `ENG-123`).
    pub key: String,
    /// Compact badge label (`#42` or `ENG-123`).
    pub short_key: String,
    /// Repo name for GitHub issues (e.g. `owner/repo`), workspace for Linear.
    pub scope: String,
    pub title: String,
    pub state: String,
    pub url: String,
    pub mentioned_at: u64,
    pub enriched: bool,
}

struct EnrichResult {
    key: String,
    title: Option<String>,
    state: Option<String>,
    url: Option<String>,
}

/// Tracks GitHub and Linear issues mentioned in the current session.
pub struct IssueTracker {
    issues: Vec<TrackedIssue>,
    index: HashMap<String, usize>,
    last_attempt: HashMap<String, Instant>,
    in_flight: HashSet<String>,
    tx: mpsc::Sender<EnrichResult>,
    rx: mpsc::Receiver<EnrichResult>,
}

impl Default for IssueTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl IssueTracker {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            issues: Vec::new(),
            index: HashMap::new(),
            last_attempt: HashMap::new(),
            in_flight: HashSet::new(),
            tx,
            rx,
        }
    }

    pub fn issues(&self) -> &[TrackedIssue] {
        &self.issues
    }

    pub fn reset(&mut self) {
        self.issues.clear();
        self.index.clear();
        self.last_attempt.clear();
        self.in_flight.clear();
    }

    /// Scrape one transcript turn for GitHub and Linear issue URLs.
    /// Returns true if any new issue was discovered or metadata changed.
    pub fn scan_turn(&mut self, turn: &TrackingTurn) -> bool {
        let mut changed = false;
        if let Some(prompt) = &turn.transcript.user_prompt {
            changed |= self.scan_text(prompt, turn.timestamp);
        }
        changed |= self.scan_text(&turn.transcript.activity, turn.timestamp);
        if changed {
            self.sort_issues();
        }
        changed
    }

    pub fn scan_text(&mut self, text: &str, timestamp_ms: u64) -> bool {
        let mut changed = false;

        for caps in github_issue_re().captures_iter(text) {
            let url = caps[0].to_string();
            let owner = &caps[1];
            let repo = &caps[2];
            let number = &caps[3];
            let key = format!("{owner}/{repo}#{number}");
            let short_key = format!("#{number}");
            let scope = format!("{owner}/{repo}");
            changed |= self.upsert(TrackedIssue {
                source: IssueSource::GitHub,
                key,
                short_key,
                scope,
                title: String::new(),
                state: String::new(),
                url,
                mentioned_at: timestamp_ms,
                enriched: false,
            });
        }

        for caps in linear_issue_re().captures_iter(text) {
            let url = caps[0].to_string();
            let workspace = caps[1].to_string();
            let identifier = caps[2].to_string();
            let slug_title = caps
                .get(3)
                .map(|m| humanize_slug(m.as_str()))
                .unwrap_or_default();
            changed |= self.upsert(TrackedIssue {
                source: IssueSource::Linear,
                key: identifier.clone(),
                short_key: identifier,
                scope: workspace,
                title: slug_title,
                state: String::new(),
                url,
                mentioned_at: timestamp_ms,
                enriched: false,
            });
        }

        changed
    }

    fn upsert(&mut self, candidate: TrackedIssue) -> bool {
        if let Some(&idx) = self.index.get(&candidate.key) {
            let existing = &mut self.issues[idx];
            let mut changed = false;
            if candidate.mentioned_at > existing.mentioned_at {
                existing.mentioned_at = candidate.mentioned_at;
                changed = true;
            }
            if existing.title.is_empty() && !candidate.title.is_empty() {
                existing.title = candidate.title;
                changed = true;
            }
            if existing.url.len() < candidate.url.len() {
                existing.url = candidate.url;
                changed = true;
            }
            return changed;
        }
        let idx = self.issues.len();
        self.index.insert(candidate.key.clone(), idx);
        self.issues.push(candidate);
        true
    }

    fn sort_issues(&mut self) {
        self.issues.sort_by(|a, b| {
            b.mentioned_at
                .cmp(&a.mentioned_at)
                .then_with(|| a.key.cmp(&b.key))
        });
        self.index.clear();
        for (i, issue) in self.issues.iter().enumerate() {
            self.index.insert(issue.key.clone(), i);
        }
    }

    /// Collect finished enrichment results and schedule new background lookups.
    /// Returns true when any tracked issue changed.
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        while let Ok(res) = self.rx.try_recv() {
            self.in_flight.remove(&res.key);
            if let Some(&idx) = self.index.get(&res.key) {
                let issue = &mut self.issues[idx];
                if let Some(title) = res.title.filter(|t| !t.trim().is_empty()) {
                    if issue.title != title {
                        issue.title = title;
                        changed = true;
                    }
                }
                if let Some(state) = res.state.filter(|s| !s.trim().is_empty()) {
                    if issue.state != state {
                        issue.state = state;
                        changed = true;
                    }
                }
                if let Some(url) = res.url.filter(|u| !u.trim().is_empty()) {
                    if issue.url != url {
                        issue.url = url;
                        changed = true;
                    }
                }
                if !issue.enriched {
                    issue.enriched = true;
                    changed = true;
                }
            }
        }

        if self.in_flight.len() >= MAX_IN_FLIGHT {
            return changed;
        }

        let linear_key = Config::read_linear_api_key();
        let now = Instant::now();
        let to_fetch: Vec<(IssueSource, String, String)> = self
            .issues
            .iter()
            .filter(|issue| {
                if self.in_flight.contains(&issue.key) {
                    return false;
                }
                if issue.source == IssueSource::Linear && linear_key.is_none() {
                    return false;
                }
                match self.last_attempt.get(&issue.key) {
                    None => true,
                    Some(prev) => now.duration_since(*prev) >= REFRESH_INTERVAL,
                }
            })
            .take(MAX_IN_FLIGHT.saturating_sub(self.in_flight.len()))
            .map(|i| (i.source, i.key.clone(), i.url.clone()))
            .collect();

        for (source, key, url) in to_fetch {
            self.in_flight.insert(key.clone());
            self.last_attempt.insert(key.clone(), now);
            let tx = self.tx.clone();
            match source {
                IssueSource::GitHub => {
                    std::thread::spawn(move || {
                        let res = fetch_github_issue(&key, &url);
                        let _ = tx.send(res);
                    });
                }
                IssueSource::Linear => {
                    if let Some(api_key) = linear_key.clone() {
                        if let Ok(handle) = tokio::runtime::Handle::try_current() {
                            handle.spawn(async move {
                                let res = fetch_linear_issue(&key, &api_key).await;
                                let _ = tx.send(res);
                            });
                        } else {
                            self.in_flight.remove(&key);
                        }
                    }
                }
            }
        }

        changed
    }
}

fn fetch_github_issue(key: &str, url: &str) -> EnrichResult {
    let output = Command::new("gh")
        .args(["issue", "view", url, "--json", "title,state,url"])
        .output();
    if let Ok(out) = output {
        if out.status.success() {
            if let Ok(json) = serde_json::from_slice::<serde_json::Value>(&out.stdout) {
                return EnrichResult {
                    key: key.to_string(),
                    title: json.get("title").and_then(|v| v.as_str()).map(String::from),
                    state: json.get("state").and_then(|v| v.as_str()).map(String::from),
                    url: json.get("url").and_then(|v| v.as_str()).map(String::from),
                };
            }
        }
    }
    EnrichResult {
        key: key.to_string(),
        title: None,
        state: None,
        url: None,
    }
}

async fn fetch_linear_issue(identifier: &str, api_key: &str) -> EnrichResult {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .build();
    let Ok(client) = client else {
        return EnrichResult {
            key: identifier.to_string(),
            title: None,
            state: None,
            url: None,
        };
    };

    let body = serde_json::json!({
        "query": "query($id: String!) { issue(id: $id) { title url state { name } } }",
        "variables": { "id": identifier },
    });

    let resp = client
        .post("https://api.linear.app/graphql")
        .header("Authorization", api_key)
        .json(&body)
        .send()
        .await;

    if let Ok(r) = resp {
        if r.status().is_success() {
            if let Ok(json) = r.json::<serde_json::Value>().await {
                let issue = json.pointer("/data/issue");
                return EnrichResult {
                    key: identifier.to_string(),
                    title: issue
                        .and_then(|i| i.get("title"))
                        .and_then(|v| v.as_str())
                        .map(String::from),
                    state: issue
                        .and_then(|i| i.pointer("/state/name"))
                        .and_then(|v| v.as_str())
                        .map(String::from),
                    url: issue
                        .and_then(|i| i.get("url"))
                        .and_then(|v| v.as_str())
                        .map(String::from),
                };
            }
        }
    }

    EnrichResult {
        key: identifier.to_string(),
        title: None,
        state: None,
        url: None,
    }
}

/// Turn a Linear URL slug (`fix-scroll-jitter`) into a readable title.
fn humanize_slug(slug: &str) -> String {
    let words: Vec<&str> = slug
        .split(['-', '_'])
        .filter(|w| !w.is_empty())
        .collect();
    if words.is_empty() {
        return String::new();
    }
    let mut out = words.join(" ");
    if let Some(first) = out.get_mut(0..1) {
        first.make_ascii_uppercase();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrapes_github_and_linear_issues_with_slug_titles() {
        let mut tracker = IssueTracker::new();
        let text = "Looking at https://github.com/samuelclay/crabigator/issues/42 and \
                    https://linear.app/tavus/issue/ENG-123/fix-scroll-jitter today.";
        assert!(tracker.scan_text(text, 1_000));
        tracker.sort_issues();
        assert_eq!(tracker.issues().len(), 2);

        let linear = tracker
            .issues()
            .iter()
            .find(|i| i.source == IssueSource::Linear)
            .unwrap();
        assert_eq!(linear.short_key, "ENG-123");
        assert_eq!(linear.title, "Fix scroll jitter");
        assert_eq!(
            linear.url,
            "https://linear.app/tavus/issue/ENG-123/fix-scroll-jitter"
        );

        let gh = tracker
            .issues()
            .iter()
            .find(|i| i.source == IssueSource::GitHub)
            .unwrap();
        assert_eq!(gh.key, "samuelclay/crabigator#42");
        assert_eq!(gh.short_key, "#42");
    }

    #[test]
    fn re_mentioning_updates_recency_without_duplicating() {
        let mut tracker = IssueTracker::new();
        tracker.scan_text("https://linear.app/acme/issue/APP-10", 1_000);
        tracker.scan_text("https://linear.app/acme/issue/APP-20/second-bug", 2_000);
        tracker.scan_text("https://linear.app/acme/issue/APP-10/first-bug", 3_000);
        tracker.sort_issues();
        assert_eq!(tracker.issues().len(), 2);
        assert_eq!(tracker.issues()[0].short_key, "APP-10");
        assert_eq!(tracker.issues()[0].title, "First bug");
    }
}
