-- Remember when a user marks an inferred Topline "Needs you" ask as handled
-- for the session's current turn so it stays cleared across devices until
-- new session activity arrives (live ?/! prompts are never suppressed).
ALTER TABLE session_toplines ADD COLUMN turn_key TEXT;
ALTER TABLE session_toplines ADD COLUMN handled_turn_key TEXT;
