-- Persist user-initiated Topline "Done" state per session until the next prompt arrives.
-- Sessions never move themselves into Done; clearing happens automatically when
-- prompts_changed_at advances past done_prompt_at or when a new turn starts.
ALTER TABLE sessions ADD COLUMN done_prompt_at INTEGER;
