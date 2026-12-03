-- Cached 3-10 word per-session toplines for the Topline view.
CREATE TABLE IF NOT EXISTS session_toplines (
    session_id TEXT PRIMARY KEY,
    fingerprint TEXT NOT NULL,
    text TEXT NOT NULL,
    kind TEXT NOT NULL,
    needs_you INTEGER NOT NULL DEFAULT 0,
    updated_at INTEGER NOT NULL
);
