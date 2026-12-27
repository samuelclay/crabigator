import { projectFolder } from './project-folders';
import { hasRecapContent } from '../recap';
import { sessionPresence } from '../session-presence';
import { resolveToplines, setToplineHandled, type SessionTopline, type ToplineSessionInput } from '../topline';
import { isWorkingState } from '../types/session';
import type { Env } from '../types/env';
import type { FlowEvent, SessionPr } from '../types/session';
import { jsonResponse } from '../router';
import { requireDeviceAuth, requireMobileAuth } from '../auth/middleware';
import { watchedPrRows, watchedPlaceholderPr } from './watched-prs';
import { assignSessionMarks, parseStoredSessionMark, withSessionMark, type SessionMark } from '../session-mark';
import { latestSessionTitle } from '../title';

interface BoardSessionRow {
    session_id: string;
    client_session_id: string | null;
    platform: 'antigravity' | 'claude' | 'codex' | 'grok' | 'opencode' | null;
    cwd: string | null;
    project_folder: string | null;
    device_id: string;
    pr_scope: string | null;
    session_state: string | null;
    is_active: number | null;
    last_seen_at: number | null;
    started_at: number;
    ended_at: number | null;
    work_seconds: number | null;
    thinking_seconds: number;
    tool_calls: number;
    compressions: number;
    context_used: number | null;
    context_limit: number | null;
    prompts: number;
    completions: number;
    prompts_changed_at: number | null;
    completions_changed_at: number | null;
    done_prompt_at: number | null;
    titles: string | null;
    titles_changed_at: number | null;
    recap: string | null;
    repo_owner: string | null;
    repo_name: string | null;
    branch: string | null;
    uncommitted_files: number | null;
    additions: number | null;
    deletions: number | null;
    slack_threads: string | null;
    session_mark: string | null;
    device_name: string | null;
}

interface SessionPrRow extends BoardSessionRow {
    owner: string;
    repo: string;
    number: number;
    data: string;
    updated_at: number;
    is_primary: number;
}

/** The group's overrides, keyed owner/repo#number then scope_key. */
type OverrideMap = Map<string, Map<string, string>>;

async function loadOverrides(env: Env, groupId: string): Promise<OverrideMap> {
    const rows = await env.DB.prepare(
        'SELECT owner, repo, number, scope_key, disposition FROM pr_overrides WHERE group_key = ?'
    )
        .bind(groupId)
        .all<{ owner: string; repo: string; number: number; scope_key: string; disposition: string }>();
    const map: OverrideMap = new Map();
    for (const row of rows.results ?? []) {
        const key = `${row.owner}/${row.repo}#${row.number}`;
        let scopes = map.get(key);
        if (!scopes) {
            scopes = new Map();
            map.set(key, scopes);
        }
        scopes.set(row.scope_key, row.disposition);
    }
    return map;
}

/** The disposition one session sees for a PR: its own session scope beats its
 * worktree-path scope beats the group-wide row. */
function overrideForSession(
    overrides: OverrideMap,
    key: string,
    sessionId: string,
    cwd: string | null
): string | null {
    const scopes = overrides.get(key);
    if (!scopes) return null;
    return scopes.get(`session:${sessionId}`)
        ?? (cwd ? scopes.get(`path:${cwd}`) : undefined)
        ?? scopes.get('')
        ?? null;
}

/** Per-session recap brief stored in sessions.recap (see SessionDO). */
interface SessionRecapBrief {
    headline: string;
    bullets: string[];
    next_prompt_notes: string[];
    artifacts: string[];
    generated_at: number;
    additions: number;
    deletions: number;
}

/** Resolve the caller's group from desktop HMAC or dashboard bearer auth. */
async function boardGroupId(request: Request, env: Env): Promise<string | Response> {
    if (request.headers.get('X-Device-Id')) {
        const result = await requireDeviceAuth(request, env);
        if ('error' in result) return result.error;
        const row = await env.DB.prepare('SELECT group_id FROM devices WHERE id = ?')
            .bind(result.auth.device_id)
            .first<{ group_id: string | null }>();
        return row?.group_id || result.auth.device_id;
    }
    const result = await requireMobileAuth(request, env);
    if ('error' in result) return result.error;
    return result.auth.group_id;
}

/**
 * POST /api/prs/backfill - Populate session_prs for sessions that streamed
 * PRs before the D1 write-through existed. Each SessionDO has durably stored
 * its last PR list since PR streaming shipped; this walks the group's
 * sessions that have no session_prs rows yet, reads that stored list, and
 * writes it through with the session's last activity as the timestamp.
 */
export async function backfillSessionPrs(request: Request, env: Env): Promise<Response> {
    const groupId = await boardGroupId(request, env);
    if (groupId instanceof Response) return groupId;

    const sessions = await env.DB.prepare(
        `SELECT s.id, COALESCE(s.ended_at, s.last_seen_at, s.started_at) AS seen_at
         FROM sessions s
         JOIN devices d ON d.id = s.device_id
         WHERE d.group_id = ?
           AND s.id NOT IN (SELECT DISTINCT session_id FROM session_prs)
         ORDER BY s.started_at DESC
         LIMIT 200`
    )
        .bind(groupId)
        .all<{ id: string; seen_at: number | null }>();

    let sessionsBackfilled = 0;
    let prsWritten = 0;
    const rows = sessions.results ?? [];
    // Small batches keep DO wakes and subrequests well inside limits.
    for (let i = 0; i < rows.length; i += 10) {
        const chunk = rows.slice(i, i + 10);
        await Promise.all(
            chunk.map(async (session) => {
                try {
                    const stub = env.SESSION.get(env.SESSION.idFromName(session.id));
                    const response = await stub.fetch(new Request('https://internal/prs'));
                    if (!response.ok) return;
                    const data: unknown = await response.json();
                    const prs = prsFromPayload(data);
                    if (prs.length === 0) return;
                    const seenAt = session.seen_at || Math.floor(Date.now() / 1000);
                    await env.DB.batch(
                        prs.map((pr) =>
                            env.DB.prepare(
                                `INSERT INTO session_prs (session_id, owner, repo, number, url, state, is_primary, data, updated_at)
                                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
                                 ON CONFLICT (session_id, owner, repo, number) DO NOTHING`
                            ).bind(
                                session.id,
                                pr.owner,
                                pr.repo,
                                pr.number,
                                pr.url || '',
                                pr.state || '',
                                pr.primary ? 1 : 0,
                                JSON.stringify(pr),
                                seenAt
                            )
                        )
                    );
                    sessionsBackfilled += 1;
                    prsWritten += prs.length;
                } catch {
                    // A dead or unreachable DO just contributes nothing.
                }
            })
        );
    }

    return jsonResponse({
        sessions_checked: rows.length,
        sessions_backfilled: sessionsBackfilled,
        prs_written: prsWritten,
    });
}

/** One session's scrollback matches, as SessionDO's /search returns them. */
interface ScrollbackHit {
    session_id: string;
    total: number;
    /** The newest matching line, for the collapsed one-line preview. */
    collapsed: string;
    /** The last few matches with context, for the expanded preview. */
    rows: { text: string; is_match: boolean; gap_before: boolean }[];
}

/** The desktop board needs three characters before it greps transcripts. */
const SEARCH_QUERY_MIN = 3;
/** Enough live sessions to cover any real board without a runaway fan-out. */
const SEARCH_SESSION_LIMIT = 60;

/**
 * GET /api/prs/search?q= - Grep the group's live session scrollback, so the
 * web PR board's search reaches the same text the desktop board greps in each
 * session's local scrollback.log. Only running sessions hold scrollback, so
 * ended sessions contribute nothing.
 */
export async function searchSessionScrollback(request: Request, env: Env): Promise<Response> {
    const groupId = await boardGroupId(request, env);
    if (groupId instanceof Response) return groupId;

    const query = (new URL(request.url).searchParams.get('q') || '').trim();
    if (query.length < SEARCH_QUERY_MIN) return jsonResponse({ results: [] });

    const sessions = await env.DB.prepare(
        `SELECT s.id
         FROM sessions s
         JOIN devices d ON d.id = s.device_id
         WHERE d.group_id = ? AND s.is_active = 1
         ORDER BY s.last_seen_at DESC
         LIMIT ?`
    )
        .bind(groupId, SEARCH_SESSION_LIMIT)
        .all<{ id: string }>();

    const rows = sessions.results ?? [];
    const results: ScrollbackHit[] = [];
    // Small batches keep DO wakes and subrequests well inside limits.
    for (let i = 0; i < rows.length; i += 10) {
        const chunk = rows.slice(i, i + 10);
        const hits = await Promise.all(
            chunk.map(async (session): Promise<ScrollbackHit | null> => {
                try {
                    const stub = env.SESSION.get(env.SESSION.idFromName(session.id));
                    const response = await stub.fetch(
                        new Request(`https://internal/search?q=${encodeURIComponent(query)}`)
                    );
                    if (!response.ok) return null;
                    const data = (await response.json()) as Omit<ScrollbackHit, 'session_id'>;
                    if (!data?.total) return null;
                    return { session_id: session.id, ...data };
                } catch {
                    // A dead or unreachable DO just contributes no matches.
                    return null;
                }
            })
        );
        for (const hit of hits) {
            if (hit) results.push(hit);
        }
    }

    return jsonResponse({ results });
}

/** One aggregated PR on the board: freshest data + per-session engagement. */
interface BoardEntry {
    owner: string;
    repo: string;
    number: number;
    pr: SessionPr;
    updated_at: number;
    /** Sessions created with this PR or currently working on its branch. */
    sessions: {
        session_id: string;
        /** Primary classification for this session, before aggregation. */
        pr_primary: boolean;
        /** Local crabigator id. Fallback chips hash this when no mark is stored. */
        client_session_id: string;
        /** Glyph and colors the desktop stored for this session. */
        session_mark: SessionMark | null;
        platform: 'antigravity' | 'claude' | 'codex' | 'grok' | 'opencode';
        /** The scope this session's own PR dispositions use: 'path:<cwd>'
         * inside a linked worktree, else 'session:<id>'. */
        pr_scope: string;
        cwd: string;
        project_folder: string;
        device_id: string;
        dir_name: string;
        repo_owner: string;
        repo_name: string;
        branch: string;
        state: string;
        active: boolean;
        last_seen_at: number;
        started_at: number;
        ended_at: number | null;
        stats: {
            work_seconds: number | null;
            thinking_seconds: number;
            tools: number;
            compressions: number;
            prompts: number;
            completions: number;
            /** Tokens in the context window; null until the desktop reports it. */
            context_used: number | null;
            /** The context window's size for the session's model; null until reported. */
            context_limit: number | null;
        };
        /** When the session last received a prompt, as Unix seconds. */
        prompts_changed_at: number;
        /** When the session's completion count last changed, as Unix seconds. */
        completions_changed_at: number;
        /** True until the first turn in a new, idle session. */
        is_new: boolean;
        /** The assistant label for a new session, otherwise the current terminal title. */
        title: string;
        /** Unix ms when that title was set; 0 when unknown. */
        title_set_at: number;
        /** Uncommitted files in the session's worktree. */
        uncommitted: number;
        /** Lines added across those uncommitted files. */
        additions: number;
        /** Lines removed across those uncommitted files. */
        deletions: number;
        /** Paired computer this session runs on, without a trailing `.local`. */
        device_name: string;
        /** The session's latest recap brief, when one was recorded. */
        recap: SessionRecapBrief | null;
        /** The live session's current flow scene and dials, or null when ended or off. */
        flow: FlowEvent | null;
        /** Short 3-10 word status or rephrased ask for the Topline view. */
        topline: SessionTopline | null;
    }[];
    /** Trackers that don't own this PR. Session view still groups them here. */
    touching: BoardEntry['sessions'];
}

type BoardSession = BoardEntry['sessions'][number];

const assistantNames = {
    antigravity: 'Antigravity', claude: 'Claude', codex: 'Codex', grok: 'Grok', opencode: 'OpenCode',
};

function sessionTitle(raw: string | null, platform?: string | null): string {
    return latestSessionTitle(raw, platform);
}

function sessionRecap(raw: string | null): SessionRecapBrief | null {
    try {
        const parsed = JSON.parse(raw || 'null');
        if (!hasRecapContent(parsed)) return null;
        return {
            headline: String(parsed.headline),
            bullets: stringArray(parsed.bullets),
            next_prompt_notes: stringArray(parsed.next_prompt_notes),
            artifacts: stringArray(parsed.artifacts),
            generated_at: parsed.generated_at || 0,
            additions: parsed.additions || 0,
            deletions: parsed.deletions || 0,
        };
    } catch {
        return null;
    }
}

/**
 * A Slack permalink's display identity, as the desktop learned it. The board
 * labels links `#channel · Author`, falling back to the channel ID in the
 * permalink when a session never carried the enriched metadata.
 */
interface BoardSlackThread {
    url: string;
    channel?: string;
    author?: string;
}

/** Collect every session's enriched Slack threads, newest label winning. */
function collectSlackThreads(
    rows: BoardSessionRow[],
    into: Map<string, BoardSlackThread>
): void {
    for (const row of rows) {
        if (!row.slack_threads) continue;
        let parsed: unknown;
        try {
            parsed = JSON.parse(row.slack_threads);
        } catch {
            continue;
        }
        if (!Array.isArray(parsed)) continue;
        for (const thread of parsed) {
            const url = typeof thread?.url === 'string' ? thread.url : '';
            if (!url) continue;
            const existing = into.get(url);
            const channel = typeof thread.channel === 'string' ? thread.channel : '';
            const author = typeof thread.author === 'string' ? thread.author : '';
            into.set(url, {
                url,
                channel: channel || existing?.channel || '',
                author: author || existing?.author || '',
            });
        }
    }
}

function stringArray(value: unknown): string[] {
    return Array.isArray(value)
        ? value.filter((item): item is string => typeof item === 'string' && item.trim() !== '')
        : [];
}

function hasBoardSession(sessions: BoardSession[], sessionId: string): boolean {
    return sessions.some((session) => session.session_id === sessionId);
}

function boardSession(row: BoardSessionRow, primary: boolean): BoardSession {
    const cwd = row.cwd || '';
    const dirName = cwd.split('/').filter(Boolean).pop() || cwd;
    return {
        session_id: row.session_id,
        pr_primary: primary,
        client_session_id: row.client_session_id || '',
        session_mark: parseStoredSessionMark(row.session_mark),
        platform: row.platform || 'claude',
        pr_scope: row.pr_scope || `session:${row.session_id}`,
        cwd,
        project_folder: projectFolder(row),
        device_id: row.device_id,
        dir_name: dirName,
        repo_owner: row.repo_owner || '',
        repo_name: row.repo_name || dirName,
        branch: row.branch || '',
        state: row.session_state || '',
        active: !!row.is_active,
        last_seen_at: row.last_seen_at || 0,
        started_at: row.started_at,
        ended_at: row.ended_at,
        stats: {
            work_seconds: row.work_seconds,
            thinking_seconds: row.thinking_seconds,
            tools: row.tool_calls,
            compressions: row.compressions,
            prompts: row.prompts,
            completions: row.completions,
            context_used: row.context_used ?? null,
            context_limit: row.context_limit ?? null,
        },
        prompts_changed_at: row.prompts_changed_at || 0,
        completions_changed_at: row.completions_changed_at || 0,
        is_new: false,
        title: sessionTitle(row.titles, row.platform),
        title_set_at: row.titles_changed_at || 0,
        uncommitted: row.uncommitted_files || 0,
        additions: row.additions || 0,
        deletions: row.deletions || 0,
        device_name: deviceLabel(row.device_name),
        recap: sessionRecap(row.recap),
        flow: null,
        topline: null,
    };
}

/** macOS hostnames arrive as `claybook-m4.local`. The boards show the short name. */
function deviceLabel(name: string | null | undefined): string {
    return (name || '').trim().replace(/\.local$/, '');
}

function isSessionPr(value: unknown): value is SessionPr {
    if (!value || typeof value !== 'object') return false;
    const pr = value as Record<string, unknown>;
    return typeof pr.number === 'number'
        && typeof pr.owner === 'string'
        && typeof pr.repo === 'string'
        && typeof pr.url === 'string'
        && typeof pr.branch === 'string'
        && typeof pr.title === 'string'
        && typeof pr.state === 'string'
        && typeof pr.is_draft === 'boolean'
        && typeof pr.additions === 'number'
        && typeof pr.deletions === 'number'
        && typeof pr.changed_files === 'number'
        && typeof pr.mergeable === 'string'
        && typeof pr.merge_state_status === 'string'
        && typeof pr.checks_passed === 'number'
        && typeof pr.checks_failed === 'number'
        && typeof pr.checks_pending === 'number'
        && typeof pr.checks_total === 'number'
        && typeof pr.created_here === 'boolean'
        && typeof pr.refreshed_at === 'number';
}

function parseSessionPr(data: string): SessionPr | null {
    try {
        const parsed: unknown = JSON.parse(data);
        return isSessionPr(parsed) ? parsed : null;
    } catch {
        return null;
    }
}

function prsFromPayload(payload: unknown): SessionPr[] {
    if (!payload || typeof payload !== 'object') return [];
    const prs = (payload as Record<string, unknown>).prs;
    return Array.isArray(prs) ? prs.filter(isSessionPr) : [];
}

function primarySourceRank(source?: string): number {
    if (source === 'override') return 3;
    if (source === 'session') return 2;
    if (source === 'auto') return 1;
    return 0;
}

function combinedPrimarySource(existing: SessionPr, incoming: SessionPr): string {
    if (existing.primary && incoming.primary) {
        return primarySourceRank(incoming.primary_source) > primarySourceRank(existing.primary_source)
            ? incoming.primary_source || ''
            : existing.primary_source || '';
    }
    if (existing.primary) return existing.primary_source || '';
    if (incoming.primary) return incoming.primary_source || '';
    return '';
}

function mergeSlackUrls(existing?: string[], incoming?: string[]): string[] {
    const merged = [...(existing || [])];
    for (const url of incoming || []) {
        if (!merged.includes(url)) merged.push(url);
    }
    return merged;
}

function foreignWithoutExplicitInterest(pr: SessionPr): boolean {
    return pr.authored_by_viewer === false
        && (pr.user_mentions || 0) === 0
        && pr.primary_source !== 'session'
        && pr.primary_source !== 'override';
}

function sessionRepositoryMatchesPr(row: BoardSessionRow, pr: SessionPr): boolean {
    const cwdRepo = (row.cwd || '').split('/').filter(Boolean).pop() || '';
    const currentRepo = row.repo_name || cwdRepo;
    const ownerMatches = row.repo_owner
        ? row.repo_owner.toLowerCase() === pr.owner.toLowerCase()
        : !!pr.created_here;
    return ownerMatches && currentRepo.toLowerCase() === pr.repo.toLowerCase();
}

// A PR the session opened itself is the session's own work even when it lives
// in a sibling repository of the same organization — a fix paired with the
// checkout's own PR. Other organizations still need a matching checkout.
function sessionCreatedPr(row: BoardSessionRow, pr: SessionPr): boolean {
    if (!pr.created_here) return false;
    if (!row.repo_owner) return sessionRepositoryMatchesPr(row, pr);
    return row.repo_owner.toLowerCase() === (pr.owner || '').toLowerCase();
}

function prAttachedToSession(row: BoardSessionRow, pr: SessionPr): boolean {
    if (!pr.branch || ['main', 'master', 'develop'].includes(pr.branch)) return false;
    if (!sessionRepositoryMatchesPr(row, pr)) return false;
    if (row.branch === pr.branch) return true;
    const worktree = (row.cwd || '').split('/').filter(Boolean).pop() || '';
    return !!worktree && (pr.branch === worktree || pr.branch.endsWith(`/${worktree}`));
}

/** Derive worktree ownership from durable session data written by older clients. */
function effectiveSessionPr(
    row: SessionPrRow,
    stored: SessionPr,
    disposition: string | null
): SessionPr {
    const pr = { ...stored };
    if (disposition === 'primary') {
        return { ...pr, primary: true, primary_source: 'override', dismissed: false };
    }
    if (disposition === 'secondary') {
        return { ...pr, primary: false, primary_source: 'override', dismissed: false };
    }
    if (disposition === 'dismissed') {
        return { ...pr, primary: false, primary_source: 'override', dismissed: true };
    }

    const explicitlySecondary = !pr.primary
        && (pr.primary_source === 'session' || pr.primary_source === 'override');
    if (
        !explicitlySecondary
        && !pr.worktree_visit
        && !pr.dismissed
        && pr.state !== 'CLOSED'
        && prAttachedToSession(row, pr)
    ) {
        pr.primary = true;
        pr.primary_source = 'auto';
    }
    return pr;
}

function visiblePr(pr: SessionPr): boolean {
    if (pr.dismissed || !(pr.primary || pr.watched)) return false;
    // Unrefreshed and open PRs stay. Finished foreign primaries with no
    // explicit interest hide. Age filtering happens on the client, not here.
    return !pr.refreshed_at
        || pr.state === 'OPEN'
        || !!pr.watched
        || !foreignWithoutExplicitInterest(pr);
}

/**
 * GET /api/prs/board - Every PR the group's sessions have tracked, deduped
 * across sessions with the same merge rules the desktop board uses: newest
 * GitHub stats win, engagement counters sum, Slack links union, and stored
 * dispositions override classification (dismissed PRs are omitted).
 * Accepts dashboard bearer auth or desktop HMAC auth (the TUI's all-sessions
 * view).
 */
export async function getPrBoard(
    request: Request,
    env: Env,
    _params?: Record<string, string>,
    ctx?: ExecutionContext,
): Promise<Response> {
    const groupId = await boardGroupId(request, env);
    if (groupId instanceof Response) return groupId;
    const waitForRefresh = new URL(request.url).searchParams.get('topline') === '1';
    try {
        return await buildPrBoard(env, groupId, { waitForRefresh, ctx });
    } catch (error) {
        // Authed endpoint: the message helps the TUI/dashboard report failures.
        return jsonResponse(
            { error: `PR board failed: ${error instanceof Error ? error.message : error}` },
            500
        );
    }
}

/**
 * GET /api/topline - Board payload with freshly generated 3-10 word toplines
 * awaited before responding.
 */
export async function getTopline(
    request: Request,
    env: Env,
    _params?: Record<string, string>,
    ctx?: ExecutionContext,
): Promise<Response> {
    const groupId = await boardGroupId(request, env);
    if (groupId instanceof Response) return groupId;
    try {
        return await buildPrBoard(env, groupId, { waitForRefresh: true, ctx });
    } catch (error) {
        return jsonResponse(
            { error: `Topline failed: ${error instanceof Error ? error.message : error}` },
            500
        );
    }
}

async function buildPrBoard(
    env: Env,
    groupId: string,
    options: { waitForRefresh?: boolean; ctx?: ExecutionContext } = {},
): Promise<Response> {
    const overrides = await loadOverrides(env, groupId);
    const rows = await env.DB.prepare(
        `SELECT sp.owner, sp.repo, sp.number, sp.data, sp.updated_at, sp.session_id,
                sp.is_primary,
                s.client_session_id,
                s.platform, s.cwd, s.project_folder, s.device_id, s.pr_scope, s.state AS session_state, s.is_active, s.last_seen_at,
                s.started_at, s.ended_at, s.work_seconds, s.thinking_seconds, s.prompts, s.completions, s.tool_calls, s.compressions,
                s.context_used, s.context_limit,
                s.prompts_changed_at, s.completions_changed_at, s.done_prompt_at,
                s.titles, s.titles_changed_at, s.recap,
                s.repo_owner, s.repo_name, s.branch,
                s.uncommitted_files, s.additions, s.deletions, s.slack_threads,
                s.session_mark,
                COALESCE(d.display_name, d.name) as device_name
         FROM session_prs sp
         JOIN sessions s ON s.id = sp.session_id
         JOIN devices d ON d.id = s.device_id
         WHERE d.group_id = ?1
         ORDER BY sp.updated_at DESC
         LIMIT 1000`
    )
        .bind(groupId)
        .all<SessionPrRow>();

    const merged = new Map<string, BoardEntry & { disposition: string | null }>();
    // PRs a session holds a verified claim on, and primary PRs that do not
    // match its checkout. Resolve the latter after the merge pass so a
    // verified owner wins; otherwise every primary PR keeps the session
    // title, state, and activity that it shares.
    const verifiedOwnerKeys = new Set<string>();
    const primaryCandidates: Array<{ key: string; row: SessionPrRow }> = [];
    const touchingCandidates: Array<{ key: string; row: SessionPrRow; primary: boolean }> = [];
    for (const row of rows.results ?? []) {
        const storedPr = parseSessionPr(row.data);
        if (!storedPr) continue;
        const key = `${row.owner}/${row.repo}#${row.number}`;
        const pr = effectiveSessionPr(
            row,
            storedPr,
            overrideForSession(overrides, key, row.session_id, row.cwd)
        );
        let entry = merged.get(key);
        if (!entry) {
            entry = {
                owner: row.owner,
                repo: row.repo,
                number: row.number,
                // Engagement counters accumulate per contributing session.
                pr: { ...pr, mentions: 0, user_mentions: 0, last_mentioned_at: 0 },
                updated_at: row.updated_at,
                sessions: [],
                touching: [],
                disposition: overrides.get(key)?.get('') ?? null,
            };
            merged.set(key, entry);
        }
        const aggregatePrimary = !!entry.pr.primary || !!pr.primary;
        const aggregatePrimarySource = combinedPrimarySource(entry.pr, pr);
        // A PR dismissed in one session can still be another session's live
        // work: the merged copy reads dismissed only when every contribution
        // does (a group-wide dismissal is handled by `disposition` instead).
        const aggregateDismissed = !!entry.pr.dismissed && !!pr.dismissed;
        if (pr.refreshed_at > entry.pr.refreshed_at) {
            const previous = entry.pr;
            entry.pr = {
                ...pr,
                mentions: previous.mentions,
                user_mentions: previous.user_mentions,
                last_mentioned_at: previous.last_mentioned_at,
                author_login: pr.author_login || previous.author_login,
                authored_by_viewer: pr.authored_by_viewer ?? previous.authored_by_viewer,
                slack_comment_urls: mergeSlackUrls(
                    pr.slack_comment_urls,
                    previous.slack_comment_urls
                ),
            };
            if (!entry.pr.slack_origin_url) {
                entry.pr.slack_origin_url = previous.slack_origin_url || '';
            }
        }
        entry.updated_at = Math.max(entry.updated_at, row.updated_at);
        entry.pr.mentions = (entry.pr.mentions || 0) + (pr.mentions || 0);
        entry.pr.user_mentions = (entry.pr.user_mentions || 0) + (pr.user_mentions || 0);
        entry.pr.last_mentioned_at = Math.max(
            entry.pr.last_mentioned_at || 0,
            pr.last_mentioned_at || 0
        );
        entry.pr.primary = aggregatePrimary;
        entry.pr.primary_source = aggregatePrimarySource;
        entry.pr.dismissed = aggregateDismissed;
        if (!entry.pr.slack_origin_url) entry.pr.slack_origin_url = pr.slack_origin_url || '';
        entry.pr.slack_comment_urls = mergeSlackUrls(
            entry.pr.slack_comment_urls,
            pr.slack_comment_urls
        );
        if (!entry.pr.ai_note && pr.ai_note) {
            entry.pr.ai_note = pr.ai_note;
            entry.pr.ai_confidence = pr.ai_confidence || '';
        }
        const representsSession = !!pr.primary
            && (sessionCreatedPr(row, pr) || prAttachedToSession(row, pr));
        if (representsSession) {
            verifiedOwnerKeys.add(key);
            entry.sessions.push(boardSession(row, true));
        } else if (pr.primary && !pr.dismissed) {
            // The session's own primary still identifies the PR when nobody
            // else owns it — including a checkout in another repo or org.
            primaryCandidates.push({ key, row });
            touchingCandidates.push({ key, row, primary: !!pr.primary });
        } else if (!pr.dismissed) {
            touchingCandidates.push({ key, row, primary: !!pr.primary });
        }
    }

    // Carry the session onto every unowned primary so each block shows its
    // title, chip, state, and activity. A verified claim from another
    // session still wins.
    for (const candidate of primaryCandidates) {
        if (verifiedOwnerKeys.has(candidate.key)) continue;
        merged.get(candidate.key)?.sessions.push(boardSession(candidate.row, true));
    }

    // Session view lists every primary or watched PR a session still tracks,
    // even when PR view will not put that session under the PR.
    for (const candidate of touchingCandidates) {
        const entry = merged.get(candidate.key);
        if (!entry) continue;
        const id = candidate.row.session_id;
        if (hasBoardSession(entry.sessions, id) || hasBoardSession(entry.touching, id)) continue;
        entry.touching.push(boardSession(candidate.row, candidate.primary));
    }

    // Explicitly watched PRs join the board even when no session tracks
    // them, carrying whatever stats an open prs board relayed last. The
    // watch marks session-tracked copies too, so clients render the watch
    // glyph and keep the PR through the primary-only PR view.
    const watched = await watchedPrRows(env, groupId);
    const watchedKeys = new Set(watched.map((row) => `${row.owner}/${row.repo}#${row.number}`));
    for (const entry of merged.values()) {
        if (watchedKeys.has(`${entry.owner}/${entry.repo}#${entry.number}`)) {
            entry.pr.watched = true;
        }
    }

    const prs = [...merged.values()]
        .filter((entry) => {
            if (entry.disposition === 'dismissed') return false;
            if (entry.disposition === 'primary') {
                entry.pr.primary = true;
                entry.pr.primary_source = 'override';
            }
            if (entry.disposition === 'secondary') {
                entry.pr.primary = false;
                entry.pr.primary_source = 'override';
            }
            return visiblePr(entry.pr);
        })
        .map(({ disposition: _disposition, ...entry }) => entry);

    // Watch-only PRs (no session row) render from their relayed stats.
    const seenKeys = new Set(prs.map((entry) => `${entry.owner}/${entry.repo}#${entry.number}`));
    for (const row of watched) {
        if (seenKeys.has(`${row.owner}/${row.repo}#${row.number}`)) continue;
        const pr = parseSessionPr(row.data || '') ?? watchedPlaceholderPr(row);
        pr.watched = true;
        if (!visiblePr(pr)) continue;
        prs.push({
            owner: row.owner,
            repo: row.repo,
            number: row.number,
            pr,
            updated_at: row.refreshed_at || row.added_at,
            sessions: [],
            touching: [],
        });
    }

    // Return every active account session separately. Clients keep any session
    // without a same-repository primary PR as its own peer row.
    const sessionRows = await env.DB.prepare(
        `SELECT s.id AS session_id, s.client_session_id, s.platform, s.cwd, s.project_folder, s.device_id, s.pr_scope, s.state AS session_state,
                s.is_active, s.last_seen_at,
                s.started_at, s.ended_at, s.work_seconds, s.thinking_seconds, s.prompts, s.completions, s.tool_calls, s.compressions,
                s.context_used, s.context_limit,
                s.prompts_changed_at, s.completions_changed_at, s.done_prompt_at,
                s.titles, s.titles_changed_at, s.recap,
                s.repo_owner, s.repo_name, s.branch,
                s.uncommitted_files, s.additions, s.deletions, s.slack_threads,
                s.session_mark,
                COALESCE(d.display_name, d.name) as device_name
         FROM sessions s
         JOIN devices d ON d.id = s.device_id
         WHERE d.group_id = ? AND s.is_active = 1
         ORDER BY s.last_seen_at DESC
         LIMIT 200`
    )
        .bind(groupId)
        .all<BoardSessionRow>();
    const sessions = (sessionRows.results ?? []).map(row => boardSession(row, false));

    const slack = new Map<string, BoardSlackThread>();
    collectSlackThreads(rows.results ?? [], slack);
    collectSlackThreads(sessionRows.results ?? [], slack);

    const donePromptAtBySession = new Map<string, number>();
    for (const row of [...(rows.results ?? []), ...(sessionRows.results ?? [])]) {
        if (typeof row.done_prompt_at === 'number' && Number.isFinite(row.done_prompt_at)) {
            donePromptAtBySession.set(row.session_id, row.done_prompt_at);
        }
    }

    const markPool = [...sessions];
    for (const entry of prs) {
        markPool.push(...entry.sessions, ...entry.touching);
    }
    const candidates = new Map(markPool.filter(session => session.active).map(session => [session.session_id, {
        id: session.session_id, lastSeen: session.last_seen_at || session.started_at,
    }]));
    const { disconnected, flows, prompts, states } = await sessionPresence(env, [...candidates.values()]);
    for (const session of markPool) {
        if (disconnected.has(session.session_id)) {
            session.active = false;
            session.flow = null;
        } else if (session.active) {
            session.flow = flows.get(session.session_id) ?? null;
            const liveState = states.get(session.session_id);
            if (liveState) session.state = liveState;
            // A worktree's branch, PR and terminal title can all predate the first prompt.
            // Retained turn timestamps and recaps also protect resumed conversations.
            const stats = session.stats;
            session.is_new = session.state === 'ready' && !prompts.has(session.session_id)
                && !session.recap && !session.prompts_changed_at && !session.completions_changed_at
                && stats.prompts === 0 && stats.completions === 0 && !stats.tools && !stats.compressions;
            if (session.is_new) session.title = `New ${assistantNames[session.platform]} session`;
        }
    }

    const prsBySession = new Map<string, SessionPr[]>();
    for (const entry of prs) {
        const seenForPr = new Set<string>();
        for (const session of [...entry.sessions, ...entry.touching]) {
            if (seenForPr.has(session.session_id)) continue;
            seenForPr.add(session.session_id);
            let list = prsBySession.get(session.session_id);
            if (!list) {
                list = [];
                prsBySession.set(session.session_id, list);
            }
            list.push(entry.pr);
        }
    }
    const uniqueSessions = new Map<string, BoardSession>();
    for (const session of markPool) {
        if (!uniqueSessions.has(session.session_id)) {
            uniqueSessions.set(session.session_id, session);
        }
    }
    const conversations = [...uniqueSessions.values()].filter(session => !session.is_new);
    const toplineInputs: ToplineSessionInput[] = conversations.map(session => {
        const sessionPrs = prsBySession.get(session.session_id) ?? [];
        const prActivity = sessionPrs.reduce(
            (best, pr) => Math.max(best, Math.floor((pr.updated_at || 0) / 1000), Math.floor((pr.last_mentioned_at || 0) / 1000)),
            0,
        );
        const activityAt = Math.max(
            session.prompts_changed_at || 0,
            session.completions_changed_at || 0,
            session.ended_at || 0,
            session.started_at || 0,
            prActivity,
        );
        const turnAt = Math.max(
            session.prompts_changed_at || 0,
            session.completions_changed_at || 0,
            Math.floor((session.recap?.generated_at || 0) / 1000),
        );
        return {
            session_id: session.session_id,
            active: session.active,
            state: session.state,
            title: session.title,
            branch: session.branch,
            repo: [session.repo_owner, session.repo_name].filter(Boolean).join('/') || session.dir_name,
            uncommitted: session.uncommitted,
            additions: session.additions,
            deletions: session.deletions,
            activity_at: activityAt,
            turn_at: turnAt,
            recap: session.recap,
            prs: sessionPrs,
            livePrompt: session.active ? (prompts.get(session.session_id) ?? null) : null,
        };
    });
    const toplines = await resolveToplines(env, groupId, toplineInputs, {
        waitForRefresh: options.waitForRefresh,
        ctx: options.ctx,
    });
    const nowSec = Math.floor(Date.now() / 1000);
    for (const session of markPool) {
        const base: SessionTopline | null = session.is_new
            ? { text: session.title, kind: 'ready', needs_you: false, updated_at: session.started_at }
            : toplines.get(session.session_id) ?? null;
        const donePromptAt = donePromptAtBySession.get(session.session_id);
        const livePrompt = session.active ? (prompts.get(session.session_id) ?? null) : null;
        const liveAttention = session.active && (
            session.state === 'question'
            || session.state === 'permission'
            || Boolean(livePrompt?.attentionPending)
            || Boolean(livePrompt?.prompt)
        );
        const workingNow = session.active && isWorkingState(session.state);
        const userDone = session.active
            && donePromptAt !== undefined
            && !liveAttention
            && !workingNow
            && (session.prompts_changed_at || 0) <= donePromptAt;
        if (userDone) {
            session.topline = base
                ? { ...base, kind: 'done', needs_you: false, done: true }
                : {
                    text: session.recap?.headline || session.title || session.branch || 'Done',
                    kind: 'done',
                    needs_you: false,
                    done: true,
                    updated_at: nowSec,
                };
        } else {
            session.topline = base;
        }
    }

    const marks = assignSessionMarks(markPool);

    return jsonResponse({
        prs: prs.map((entry) => ({
            ...entry,
            sessions: entry.sessions.map((session) => withSessionMark(session, marks)),
            touching: entry.touching.map((session) => withSessionMark(session, marks)),
        })),
        sessions: sessions.map((session) => withSessionMark(session, marks)),
        slack: [...slack.values()],
    });
}

/**
 * POST /api/sessions/:id/topline/handled - Mark or unmark a session's
 * Topline-inferred "Needs you" ask as handled for its current turn.
 * Live CLI questions and permissions cannot be dismissed as handled.
 */
export async function setSessionToplineHandled(
    request: Request,
    env: Env,
    params: Record<string, string>,
): Promise<Response> {
    const groupId = await boardGroupId(request, env);
    if (groupId instanceof Response) return groupId;

    const sessionId = params.id;
    if (!sessionId) return jsonResponse({ error: 'Missing session id' }, 400);

    let handled = true;
    try {
        const text = await request.text();
        if (text.trim()) {
            const body = JSON.parse(text) as { handled?: unknown };
            if (typeof body.handled === 'boolean') handled = body.handled;
        }
    } catch {
        return jsonResponse({ error: 'Invalid JSON body' }, 400);
    }

    const row = await env.DB.prepare(
        `SELECT s.id, s.state, s.is_active
         FROM sessions s
         JOIN devices d ON d.id = s.device_id
         WHERE s.id = ? AND d.group_id = ?`
    )
        .bind(sessionId, groupId)
        .first<{ id: string; state: string | null; is_active: number | null }>();
    if (!row) return jsonResponse({ error: 'Session not found' }, 404);

    if (handled) {
        let liveAttention = row.is_active === 1 && (row.state === 'question' || row.state === 'permission');
        try {
            const stub = env.SESSION.get(env.SESSION.idFromName(sessionId));
            const stateRes = await stub.fetch('https://internal/state');
            if (stateRes.ok) {
                const live = await stateRes.json() as {
                    state?: string;
                    attention_pending?: boolean;
                    desktop_connected?: boolean;
                };
                if (live.desktop_connected) {
                    liveAttention = Boolean(
                        live.attention_pending
                        || live.state === 'question'
                        || live.state === 'permission'
                    );
                }
            }
        } catch {
            // Fall back to D1 state when DO is unavailable.
        }
        if (liveAttention) {
            return jsonResponse({ error: 'Live questions and permissions cannot be marked handled.' }, 409);
        }
    }

    const updated = await setToplineHandled(env, sessionId, handled);
    try {
        const list = env.SESSION_LIST.get(env.SESSION_LIST.idFromName('global'));
        await list.fetch('https://internal/notify', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({
                type: 'topline_handled',
                session: { id: sessionId, group_id: groupId, handled },
            }),
        });
    } catch {
        // Best-effort broadcast; polling clients still pick up the D1 change.
    }

    return jsonResponse({ ok: true, session_id: sessionId, handled, updated });
}

/**
 * POST /api/sessions/:id/topline/done - Move a completed/idle session into or
 * out of the user's Topline "Done" band until the next prompt arrives.
 * Live questions, permissions, and actively thinking sessions cannot be moved
 * to Done.
 */
export async function setSessionToplineDone(
    request: Request,
    env: Env,
    params: Record<string, string>,
): Promise<Response> {
    const groupId = await boardGroupId(request, env);
    if (groupId instanceof Response) return groupId;

    const sessionId = params.id;
    if (!sessionId) return jsonResponse({ error: 'Missing session id' }, 400);

    let done = true;
    try {
        const text = await request.text();
        if (text.trim()) {
            const body = JSON.parse(text) as { done?: unknown };
            if (typeof body.done === 'boolean') done = body.done;
        }
    } catch {
        return jsonResponse({ error: 'Invalid JSON body' }, 400);
    }

    const row = await env.DB.prepare(
        `SELECT s.id, s.state, s.is_active, s.prompts_changed_at
         FROM sessions s
         JOIN devices d ON d.id = s.device_id
         WHERE s.id = ? AND d.group_id = ?`
    )
        .bind(sessionId, groupId)
        .first<{ id: string; state: string | null; is_active: number | null; prompts_changed_at: number | null }>();
    if (!row) return jsonResponse({ error: 'Session not found' }, 404);

    if (done) {
        let liveAttention = row.is_active === 1 && (row.state === 'question' || row.state === 'permission');
        let workingNow = row.is_active === 1 && isWorkingState(row.state);
        try {
            const stub = env.SESSION.get(env.SESSION.idFromName(sessionId));
            const stateRes = await stub.fetch('https://internal/state');
            if (stateRes.ok) {
                const live = await stateRes.json() as {
                    state?: string;
                    attention_pending?: boolean;
                    desktop_connected?: boolean;
                };
                if (live.desktop_connected) {
                    liveAttention = Boolean(
                        live.attention_pending
                        || live.state === 'question'
                        || live.state === 'permission'
                    );
                    workingNow = isWorkingState(live.state);
                }
            }
        } catch {
            // Fall back to D1 state when DO is unavailable.
        }
        if (liveAttention) {
            return jsonResponse({ error: 'Live questions and permissions cannot be moved to Done.' }, 409);
        }
        if (workingNow) {
            return jsonResponse({ error: 'Sessions with work in progress cannot be moved to Done.' }, 409);
        }
    }

    if (done) {
        await env.DB.prepare(
            `UPDATE sessions
             SET done_prompt_at = COALESCE(prompts_changed_at, 0)
             WHERE id = ?`
        ).bind(sessionId).run();
    } else {
        await env.DB.prepare(
            `UPDATE sessions
             SET done_prompt_at = NULL
             WHERE id = ?`
        ).bind(sessionId).run();
    }

    try {
        const list = env.SESSION_LIST.get(env.SESSION_LIST.idFromName('global'));
        await list.fetch('https://internal/notify', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({
                type: 'topline_done',
                session: { id: sessionId, group_id: groupId, done },
            }),
        });
    } catch {
        // Best-effort broadcast; polling clients still pick up the D1 change.
    }

    return jsonResponse({ ok: true, session_id: sessionId, done });
}
