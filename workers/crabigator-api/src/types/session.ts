/**
 * Session state matching crabigator's Rust SessionState enum
 */
export type SessionState = 'ready' | 'thinking' | 'waiting_on_tasks' | 'permission' | 'question' | 'complete' | 'interrupted';

export function isWorkingState(state: string | null | undefined): boolean {
    return state === 'thinking' || state === 'waiting_on_tasks';
}

/**
 * Scrollback event - append-only diff of newly added lines
 */
export interface ScrollbackEvent {
    type: 'scrollback';
    diff: string;           // Newly appended lines since last update
    total_lines: number;    // Total line count (for verification)
}

/**
 * Scrollback history event - full accumulated scrollback for late joiners
 */
export interface ScrollbackHistoryEvent {
    type: 'scrollback_history';
    content: string;        // Full accumulated scrollback content
}

/**
 * State change event
 */
export interface StateEvent {
    type: 'state';
    state: SessionState;
    timestamp: number;      // Unix timestamp (ms)
}

/**
 * Liveness-only heartbeat from desktop.
 */
export interface HeartbeatEvent {
    conductor_command?: string;
    type: 'heartbeat';
    timestamp: number;      // Unix timestamp (ms)
}

/**
 * Git file status
 */
export interface GitFile {
    path: string;
    status: string;         // Git porcelain format: "M ", "??", "A ", etc.
    additions: number;
    deletions: number;
}

/**
 * Recent git commit metadata, newest first in git events.
 */
export interface GitCommitInfo {
    hash: string;
    short_hash: string;
    timestamp: number;      // Unix timestamp (seconds)
    subject: string;
}

/**
 * Git status event
 */
export interface GitEvent {
    type: 'git';
    repo_owner?: string;
    repo_name?: string;
    branch: string;
    files: GitFile[];
    recent_commits?: GitCommitInfo[];
}

/**
 * Commits detected during this web session, oldest first.
 */
export interface CommitHistoryEvent {
    type: 'commit_history';
    history: GitCommitInfo[];
}

/**
 * Code change (function, method, class modification)
 */
export interface CodeChange {
    kind: string;           // "Function", "Method", "Class", etc.
    name: string;           // Symbol name
    change_type: string;    // "added", "modified", "deleted"
    additions: number;
    deletions: number;
    file_path?: string;
    line_number?: number;
}

/**
 * Changes grouped by language
 */
export interface LanguageChanges {
    language: string;
    changes: CodeChange[];
}

/**
 * Code changes event
 */
export interface ChangesEvent {
    type: 'changes';
    by_language: LanguageChanges[];
}

/**
 * Claude Code operating mode
 */
export type ClaudeMode = 'normal' | 'auto_accept' | 'plan';

/**
 * Permission option extracted from screen content
 */
export interface PermissionOption {
    /** Option number (1, 2, 3, etc.) */
    number: number;
    /** Full text of the option */
    text: string;
    /** Whether this option is currently selected */
    selected: boolean;
}

/**
 * Permission suggestion metadata
 */
export interface PermissionSuggestion {
    type: string;
    mode?: string;
    behavior?: string;
}

/**
 * Permission details when in permission state
 */
export interface PermissionInfo {
    tool: string;
    suggestions: PermissionSuggestion[];
    /** Options extracted from screen content (the actual menu items shown to user) */
    options?: PermissionOption[];
    /** The question being asked (e.g., "Do you want to create test-file.txt?") */
    question?: string;
}

/**
 * Session statistics event
 */
/**
 * The session's flow scene and dials, as the desktop's column has them. The apps
 * and the dashboard draw the same scene with crates/flow-render (as WebAssembly
 * on the web). `scene` is null while the column is off.
 */
export interface FlowEvent {
    type: 'flow';
    scene: string | null;
    seed: number;
    /** The session's hue in OKLCH degrees; absent for the scene's own colours. */
    hue?: number;
    /** 0 draws nothing; 1 is calm; 10 the busiest. */
    level: number;
    waiting: boolean;
    night: boolean;
    tint: 'normal' | 'smoke' | 'blue';
    /** Above 0 while subagents run. */
    boost: number;
}

export interface StatsEvent {
    type: 'stats';
    prompts: number;
    completions: number;
    tools: number;
    compressions: number;
    thinking_seconds: number;
    work_seconds: number;
    mode?: ClaudeMode;
    /** Permission details when in permission state */
    permission?: PermissionInfo;
    /** Model name (e.g., "claude-opus-4-5-20251101") */
    model?: string;
    /** Unix timestamp when prompts count last changed */
    prompts_changed_at?: number;
    /** Unix timestamp when completions count last changed */
    completions_changed_at?: number;
    /** Unix timestamp when compressions count last changed */
    compressions_changed_at?: number;
    /** Tokens in the context window, when the assistant reports it */
    context_used?: number;
    /** The context window's size for the current model */
    context_limit?: number;
    /** Unix timestamps of tool invocations for sparkline */
    tool_timestamps: number[];
    /** Unix timestamp when session started */
    session_start: number;
    /** Unix timestamp when session became idle (for idle time display) */
    idle_since?: number;
    /** Autocomplete suggestion from Claude Code's input line */
    suggestion?: string;
}

/**
 * ANSI screen snapshot (for late joiners)
 */
export interface ScreenEvent {
    type: 'screen';
    content: string;        // ANSI-escaped screen content
}

/**
 * Terminal title event (from OSC sequences)
 */
export interface TitleEvent {
    type: 'title';
    title: string;          // Terminal title extracted from OSC sequences
}

/**
 * Title history event - all titles from the session
 */
export interface TitleHistoryEvent {
    type: 'title_history';
    history: string[];      // All terminal titles from this session
    /** Unix timestamps (seconds) matching each entry in `history`, when known. */
    timestamps?: number[];
}

/**
 * A single AI-generated topline entry recorded for a session.
 */
export interface ToplineHistoryEntry {
    text: string;
    kind: 'ask' | 'ready' | 'working' | 'done';
    needs_you: boolean;
    updated_at: number;     // Unix timestamp (seconds)
}

/**
 * Chronological history of AI-generated toplines for this session, oldest first.
 */
export interface ToplineHistoryEvent {
    type: 'topline_history';
    history: ToplineHistoryEntry[];
}

/**
 * A single recap entry generated after a completed turn.
 */
export interface TurnRecap {
    prompt_count: number;
    generated_at: number;
    title?: string;
    variant: 'brief' | 'bullets';
    headline: string;
    bullets: string[];
    next_prompt_notes: string[];
    artifacts: string[];
    line_delta: { additions: number; deletions: number };
    slack_threads?: SlackThread[];
}

export interface SlackThread {
    url: string;
    posted_at: number;
    channel?: string;
    author?: string;
    /** The message body on one line, once the desktop has read the thread. */
    text?: string;
}

export interface SlackThreadsEvent {
    type: 'slack_threads';
    threads: SlackThread[];
}

/**
 * Enriched metadata for Slack permalinks attached to the session's tracked
 * PRs (origin and GitHub comment links). Feeds the PR board's link labels;
 * the session card keeps showing only pasted threads.
 */
export interface PrSlackThreadsEvent {
    type: 'pr_slack_threads';
    threads: SlackThread[];
}

/**
 * Latest recap state. status is one of: ready, updating, failed,
 * missing_key, waiting, disabled. `latest` is present only when ready.
 */
export interface RecapEvent {
    type: 'recap';
    status: 'ready' | 'updating' | 'failed' | 'missing_key' | 'waiting' | 'disabled';
    error?: string;
    latest?: TurnRecap;
    line_delta?: { additions: number; deletions: number };
}

/**
 * All recaps from this session, oldest first.
 */
export interface RecapHistoryEvent {
    type: 'recap_history';
    history: TurnRecap[];
}

/**
 * A pull request created or updated during this session, shown in the recap panel.
 */
export interface SessionPr {
    number: number;
    owner: string;
    repo: string;
    url: string;
    author_login?: string;        // GitHub login that opened the PR
    authored_by_viewer?: boolean; // Whether the authenticated gh account opened it
    branch: string;
    title: string;
    state: string;          // OPEN / MERGED / CLOSED
    is_draft: boolean;
    additions: number;
    deletions: number;
    changed_files: number;
    mergeable: string;      // MERGEABLE / CONFLICTING / UNKNOWN
    merge_state_status: string; // CLEAN / DIRTY / BEHIND / BLOCKED / UNSTABLE / …
    checks_passed: number;
    checks_failed: number;
    checks_pending: number;
    checks_total: number;
    ci_url?: string;        // Failing job's page, else the PR's Checks tab
    unresolved_comments?: number; // Unresolved review threads (open PRs only)
    comments_url?: string;  // Anchor of the first unresolved thread
    comments_refreshed_at?: number;
    created_here: boolean;
    mentions?: number;      // Counted mentions this session (bulk listings excluded)
    user_mentions?: number; // Mentions typed by the user — strongest primacy signal
    first_mentioned_at?: number; // Unix ms (0 = never mentioned)
    last_mentioned_at?: number;  // Unix ms (0 = never mentioned)
    last_mention_prompt?: number; // Session prompt counter at the latest mention
    branch_matched?: boolean; // Head branch matched session branch/worktree/pasted URL
    review_decision?: string; // APPROVED / CHANGES_REQUESTED / REVIEW_REQUIRED / ''
    review_dismissed?: boolean; // A review was dismissed by new commits and never redone
    closed_at?: number;       // Unix ms of the merge/close (0 while open)
    updated_at?: number;      // Unix ms of GitHub's updatedAt — any activity at all
    primary?: boolean;        // The PR this session is actually working on
    primary_source?: string;  // 'auto' | 'session' | 'override'
    worktree_visit?: boolean; // Temporary command directory; preserve secondary classification
    watched?: boolean;        // Explicitly added to the boards' watch list
    dismissed?: boolean;      // User dismissed — do not render
    slack_origin_url?: string;    // Slack permalink pasted in the prompt that led here
    slack_comment_urls?: string[]; // Slack permalinks found in the PR's GitHub comments
    ai_note?: string;         // Latest recap's one-line read on this PR's progress
    ai_confidence?: string;   // 'high' | 'medium' | 'low' — confidence the PR is finished
    fetch_error?: string;     // Why the last gh fetch failed; '' after a success
    fetch_limited?: boolean;  // Initial details are waiting for a read limit to reset
    refreshed_at: number;
}

/**
 * Current set of PRs created/updated during this session.
 */
export interface PrsEvent {
    type: 'prs';
    prs: SessionPr[];
}

/**
 * Desktop connection status event (for dashboard)
 */
export interface DesktopStatusEvent {
    type: 'desktop_status';
    connected: boolean;
    timestamp: number;
}

/**
 * A selectable option in a prompt
 */
export interface PromptOption {
    label: string;
    value: string;           // What to send back when selected (e.g., "1", "y", "n")
    description?: string;
    preview?: string;
}

/**
 * A question in an AskUserQuestion prompt
 */
export interface QuestionData {
    question: string;
    header?: string;
    options: PromptOption[];
    multi_select?: boolean;
    allows_other?: boolean;  // Whether free-text "Other" input is allowed
}

/**
 * One answered question on the "Review your answers" page
 */
export interface QuestionReviewAnswer {
    question: string;
    answer: string;
}

/**
 * Question prompt data (AskUserQuestion)
 *
 * The page fields mirror what Claude Code's dialog shows on the terminal
 * right now. The desktop reads them from the screen because page changes,
 * checkbox toggles and the review page send no hook event. They are absent
 * when the desktop could not read the screen (or predates them).
 */
export interface QuestionPrompt {
    prompt_type: 'question';
    questions: QuestionData[];
    /** Index into `questions` of the page on screen */
    current_question?: number;
    /** Selected rows on the current page (1-indexed; free-text row is options.length + 1).
     * Populated for both multi-select checkboxes and chosen single-select answers. */
    checked?: number[];
    /** Text typed into the "Type something" row */
    custom_text?: string;
    /** Row the terminal cursor is on: the options, then "Type something", then Submit */
    cursor_row?: number;
    /** The review page: every question with the answer it will send */
    review?: QuestionReviewAnswer[];
    /** Native question UI variant on screen (`"grok_card"`, `"opencode"`,
     * `"opencode_write_in"`, `"codex_sync"`, `"codex_sync_notes"`,
     * `"codex_confirm"`, `"codex_async"`, `"antigravity"`, `"antigravity_write_in"`) */
    ui?: string;
}

/**
 * Permission prompt data
 */
export interface PermissionPrompt {
    prompt_type: 'permission';
    tool_name: string;
    tool_input?: unknown;
    options: PromptOption[];
    /** Whether "Tab to add additional instructions" is available */
    allows_tab_instructions?: boolean;
    /** Currently selected option number (1-indexed) */
    selected_option?: number;
}

/**
 * ExitPlanMode prompt data
 */
export interface ExitPlanPrompt {
    prompt_type: 'exit_plan';
    options: PromptOption[];
}

/**
 * Union of prompt data types
 */
export type CloudPromptData = QuestionPrompt | PermissionPrompt | ExitPlanPrompt;

/**
 * Prompt event - sent when entering/leaving interactive states
 */
export interface PromptEvent {
    type: 'prompt';
    prompt: CloudPromptData | null;  // null to clear
}

/**
 * Union of all session event types
 */
export type SessionEvent =
    | ScrollbackEvent
    | ScrollbackHistoryEvent
    | StateEvent
    | { type: 'user_input' }
    | HeartbeatEvent
    | GitEvent
    | CommitHistoryEvent
    | ChangesEvent
    | StatsEvent
    | ScreenEvent
    | TitleEvent
    | TitleHistoryEvent
    | ToplineHistoryEvent
    | SlackThreadsEvent
    | PrSlackThreadsEvent
    | DesktopStatusEvent
    | PromptEvent
    | RecapEvent
    | RecapHistoryEvent
    | PrsEvent
    | FlowEvent;

/**
 * Message from cloud to desktop (via WebSocket)
 */
export interface AnswerMessage {
    type: 'answer';
    text: string;           // Text to inject into PTY
}

export interface PingMessage {
    type: 'ping';
}

/**
 * Key command to send to desktop (e.g., Shift+Tab for mode switching)
 */
export interface KeyMessage {
    type: 'key';
    key: string;            // Key identifier: "shift_tab", "option_up", etc.
}

/**
 * A single step in a key sequence
 */
export type KeyStep =
    | { type: 'key'; key: string }      // Named key: "up", "down", "left", "right", "tab", "enter", "backspace"
    | { type: 'text'; text: string }    // Raw text to type
    | { type: 'delay'; ms: number };    // Wait in milliseconds

/**
 * Multi-step key sequence to send to desktop (for Tab instructions)
 */
export interface KeySequenceMessage {
    type: 'key_sequence';
    steps: KeyStep[];
}

/**
 * Viewer status notification to desktop
 * Sent when dashboard/phone viewer becomes active/inactive
 * Desktop can use this to adjust streaming frequency
 */
export interface ViewerStatusMessage {
    type: 'viewer_status';
    active: boolean;        // True if viewers are actively watching
    refresh_screen?: boolean; // Resend the current screen after the cache is lost
}

/**
 * Request to spawn a new crabigator instance in a directory
 */
export interface SpawnMessage {
    type: 'spawn';
    cwd: string;
    platform?: string;
}

/**
 * The group's PR dispositions changed, so the desktop should refetch them
 * now instead of waiting for its next poll.
 */
export interface PrOverridesChangedMessage {
    type: 'pr_overrides_changed';
}

export type CloudToDesktopMessage = { type: 'conductor_input'; task_id: string; text: string } | AnswerMessage | PingMessage | KeyMessage | KeySequenceMessage | ViewerStatusMessage | SpawnMessage | PrOverridesChangedMessage | ToplineHistoryEvent;

/**
 * Session info for listing
 */
export interface SessionInfo {
    id: string;
    client_session_id: string;
    cwd: string;
    repo_owner?: string;
    repo_name?: string;
    platform: 'antigravity' | 'claude' | 'codex' | 'grok' | 'opencode';
    /** 'path:<cwd>' when the session runs in a linked git worktree; the scope
     * its own PR dispositions use (else 'session:<id>'). */
    pr_scope?: string;
    state: SessionState;
    started_at: number;
    last_activity_at?: number;
    ended_at: number | null;
    is_active: boolean;
    device_name?: string;
    stats: {
        prompts: number;
        completions: number;
        tool_calls: number;
        thinking_seconds: number;
        /** Unix timestamp when prompts count last changed */
        prompts_changed_at?: number;
        /** Unix timestamp when completions count last changed */
        completions_changed_at?: number;
    };
    /** Glyph and colors the desktop stored for this session. */
    session_mark?: {
        glyph: string;
        fg: [number, number, number];
        bg: [number, number, number];
    } | null;
}
