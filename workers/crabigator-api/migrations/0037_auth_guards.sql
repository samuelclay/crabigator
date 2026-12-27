-- Brute-force protection: track invalid key guesses and permanently ban at 10+ attempts.
CREATE TABLE IF NOT EXISTS auth_guards (
    subject TEXT PRIMARY KEY,
    failed_attempts INTEGER NOT NULL DEFAULT 0,
    banned_at INTEGER,
    first_failure_at INTEGER NOT NULL,
    last_failure_at INTEGER NOT NULL,
    last_reason TEXT,
    last_path TEXT,
    last_country TEXT,
    last_user_agent TEXT
);

CREATE INDEX IF NOT EXISTS idx_auth_guards_banned
    ON auth_guards(banned_at DESC)
    WHERE banned_at IS NOT NULL;

-- Distinct invalid credential hashes for ambient Bearer/HMAC auth so
-- multiple concurrent requests with the same revoked token only count once.
CREATE TABLE IF NOT EXISTS auth_guard_keys (
    subject TEXT NOT NULL,
    key_hash TEXT NOT NULL,
    first_seen_at INTEGER NOT NULL,
    PRIMARY KEY (subject, key_hash)
);
