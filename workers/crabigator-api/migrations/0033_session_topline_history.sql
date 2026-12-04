-- Chronological history of AI-generated toplines per session.
CREATE TABLE IF NOT EXISTS session_topline_history (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id TEXT NOT NULL,
    text TEXT NOT NULL,
    kind TEXT NOT NULL,
    needs_you INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_session_topline_history_session
    ON session_topline_history (session_id, created_at DESC, id DESC);

-- Seed existing cached toplines so active and recent sessions start with their current topline.
INSERT INTO session_topline_history (session_id, text, kind, needs_you, created_at)
SELECT session_id, text, kind, needs_you, updated_at
FROM session_toplines
WHERE NOT EXISTS (
    SELECT 1 FROM session_topline_history h WHERE h.session_id = session_toplines.session_id
);
