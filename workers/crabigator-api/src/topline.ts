import { isWorkingState } from './types/session';
import type { Env } from './types/env';
import type { CloudPromptData, SessionPr } from './types/session';
import { antigravityStableTitle } from './title';
import type { SessionLivePrompt } from './session-presence';

export type ToplineKind = 'ask' | 'ready' | 'working' | 'done';

export interface SessionTopline {
    text: string;
    kind: ToplineKind;
    needs_you: boolean;
    handled?: boolean;
    done?: boolean;
    updated_at: number;
}

export interface ToplineRecapInput {
    headline: string;
    bullets: string[];
    next_prompt_notes: string[];
    generated_at?: number;
}

export interface ToplineSessionInput {
    session_id: string;
    active: boolean;
    state: string;
    title: string;
    branch: string;
    repo: string;
    uncommitted: number;
    additions: number;
    deletions: number;
    activity_at: number;
    /** Session-owned turn timestamp (prompts/completions/recap, excluding PR polls). */
    turn_at?: number;
    recap: ToplineRecapInput | null;
    prs: SessionPr[];
    livePrompt: SessionLivePrompt | null;
}

interface StoredToplineRow {
    session_id: string;
    fingerprint: string;
    turn_key?: string | null;
    handled_turn_key?: string | null;
    text: string;
    kind: string;
    needs_you: number;
    updated_at: number;
}

const FINGERPRINT_VERSION = 'v4';
const OPENAI_MODEL = 'gpt-4o-mini';
const OPENAI_TIMEOUT_MS = 12_000;
const ELIGIBLE_AGE_SECONDS = 24 * 60 * 60;
const MAX_REFRESH_SESSIONS = 24;
const BATCH_SIZE = 6;
const QUERY_CHUNK_SIZE = 80;

const inFlightRefreshes = new Map<string, Promise<Map<string, SessionTopline>>>();

/** Extract concise, human-readable details from a live prompt so both the fallback and OpenAI see the exact ask. */
export function describePrompt(live: SessionLivePrompt | null): {
    kind: 'question' | 'permission' | 'exit_plan' | 'generic' | null;
    summary: string;
    options: string[];
} {
    if (!live) return { kind: null, summary: '', options: [] };
    const p: CloudPromptData | null = live.prompt;
    if (p) {
        if (p.prompt_type === 'question') {
            const idx = typeof p.current_question === 'number' && p.current_question >= 0 && p.current_question < p.questions.length
                ? p.current_question
                : 0;
            const current = p.questions[idx] || p.questions[0];
            const question = cleanSpaces(current?.question || live.notificationPrompt || '');
            const options = (current?.options || []).map(o => cleanSpaces(o.label)).filter(Boolean).slice(0, 4);
            return { kind: 'question', summary: question, options };
        }
        if (p.prompt_type === 'permission') {
            const tool = cleanSpaces(p.tool_name || '');
            const detail = extractToolDetail(p.tool_input);
            const summary = cleanSpaces(
                live.notificationPrompt
                || (tool && detail ? `Allow ${tool}: ${detail}` : tool ? `Allow ${tool}` : '')
            );
            const options = (p.options || []).map(o => cleanSpaces(o.label)).filter(Boolean).slice(0, 3);
            return { kind: 'permission', summary, options };
        }
        if (p.prompt_type === 'exit_plan') {
            return {
                kind: 'exit_plan',
                summary: cleanSpaces(live.notificationPrompt || 'Review and approve the plan'),
                options: (p.options || []).map(o => cleanSpaces(o.label)).filter(Boolean).slice(0, 3),
            };
        }
    }
    if (live.attentionPending || live.notificationPrompt) {
        return { kind: 'generic', summary: cleanSpaces(live.notificationPrompt || ''), options: [] };
    }
    return { kind: null, summary: '', options: [] };
}

function extractToolDetail(input: unknown): string {
    if (!input || typeof input !== 'object') return '';
    const record = input as Record<string, unknown>;
    for (const key of ['command', 'file_path', 'path', 'url', 'pattern', 'description']) {
        const value = record[key];
        if (typeof value === 'string' && value.trim()) {
            return cleanSpaces(value).slice(0, 120);
        }
    }
    return '';
}

function cleanSpaces(text: string): string {
    const raw = String(text || '');
    const normalized = /(?:^|[ᛝ⟁↯✦✧▣⋀\s·])Antigravity CLI(?:\s*·|$)/i.test(raw)
        ? (antigravityStableTitle(raw) || '')
        : raw;
    return normalized
        .replace(/^[ᛝ⟁↯✦✧▣⋀◈●○◉⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏\s]+/, '')
        .replace(/^\[[^\]]{1,6}\]\s*/, '')
        .replace(/\s+/g, ' ')
        .trim();
}

function clampWords(text: string, maxWords = 10): string {
    const cleaned = cleanSpaces(text)
        .replace(/^[-•*▪︎▸→]+\s*/, '')
        .replace(/^["'`]+|["'`]+$/g, '')
        .replace(/\s*[.,;:]+$/, '');
    if (!cleaned) return '';
    const words = cleaned.split(' ').filter(Boolean);
    if (words.length <= maxWords) return words.join(' ');
    const sliced = words.slice(0, maxWords).join(' ').replace(/[,;:\-–—]+$/, '');
    return cleaned.endsWith('?') && !sliced.endsWith('?') ? `${sliced}?` : sliced;
}

export function sanitizeToplineText(raw: unknown, fallback: string): string {
    if (typeof raw !== 'string') return fallback;
    const clamped = clampWords(raw, 10);
    const words = clamped.split(' ').filter(Boolean);
    if (words.length < 2) return fallback;
    return clamped.length > 84 ? clampWords(clamped.slice(0, 84), 10) : clamped;
}

function hasLiveAsk(input: ToplineSessionInput): boolean {
    if (!input.active) return false;
    return input.state === 'question'
        || input.state === 'permission'
        || !!input.livePrompt?.attentionPending
        || !!input.livePrompt?.prompt;
}

function relevantPrs(prs: SessionPr[]): SessionPr[] {
    return [...prs]
        .filter(pr => !pr.dismissed)
        .sort((a, b) => {
            const openDiff = Number(b.state === 'OPEN') - Number(a.state === 'OPEN');
            if (openDiff !== 0) return openDiff;
            const primaryDiff = Number(!!b.primary) - Number(!!a.primary);
            if (primaryDiff !== 0) return primaryDiff;
            return (b.updated_at || b.refreshed_at || 0) - (a.updated_at || a.refreshed_at || 0);
        })
        .slice(0, 3);
}

function prBlockerReason(pr: SessionPr): string | null {
    if (pr.state !== 'OPEN') return null;
    if (pr.checks_failed > 0) return `PR #${pr.number} CI failed (${pr.checks_failed})`;
    if (pr.review_decision === 'CHANGES_REQUESTED') return `Changes requested on PR #${pr.number}`;
    if (pr.mergeable === 'CONFLICTING') return `PR #${pr.number} has merge conflicts`;
    return null;
}

function prReadySummary(pr: SessionPr): string | null {
    if (pr.state === 'MERGED') return `Merged PR #${pr.number}`;
    if (pr.state !== 'OPEN') return null;
    const comments = pr.unresolved_comments || 0;
    if (pr.checks_pending > 0 && comments > 0) {
        return `PR #${pr.number} CI running, ${comments} ${comments === 1 ? 'comment' : 'comments'}`;
    }
    if (pr.checks_pending > 0) return `PR #${pr.number} CI running`;
    if (comments > 0) {
        return `PR #${pr.number} has ${comments} unresolved ${comments === 1 ? 'comment' : 'comments'}`;
    }
    if (pr.review_decision === 'APPROVED' && pr.mergeable === 'MERGEABLE') {
        return `PR #${pr.number} approved and ready to merge`;
    }
    if (pr.checks_total > 0 && pr.checks_failed === 0 && pr.mergeable === 'MERGEABLE') {
        return `PR #${pr.number} CI green, ready to review`;
    }
    return null;
}

/** Deterministic 3–10 word topline used before OpenAI finishes or when no API key is set. */
export function fallbackTopline(input: ToplineSessionInput, now: number): SessionTopline {
    const prs = relevantPrs(input.prs);
    const primaryPr = prs[0] || null;
    const prompt = describePrompt(input.livePrompt);

    if (hasLiveAsk(input)) {
        let text = '';
        if (prompt.kind === 'exit_plan') {
            text = clampWords(prompt.summary || 'Approve implementation plan', 10);
        } else if (prompt.kind === 'permission') {
            text = clampWords(prompt.summary || 'Needs tool permission to continue', 10);
        } else if (prompt.summary) {
            text = clampWords(prompt.summary, 10);
        } else if (input.state === 'permission') {
            text = 'Needs permission approval to continue';
        } else {
            text = 'Waiting for your answer to continue';
        }
        return { text, kind: 'ask', needs_you: true, updated_at: now };
    }

    if (input.active && isWorkingState(input.state)) {
        const subject = cleanSpaces(input.title || input.recap?.headline || primaryPr?.title || input.branch || 'active task');
        const text = /^(working|running|building|fixing|updating|testing|checking|reviewing|adding|planning)/i.test(subject)
            ? clampWords(subject, 10)
            : clampWords(`Working on ${subject}`, 10);
        return { text, kind: 'working', needs_you: false, updated_at: now };
    }

    const recapHeadline = cleanSpaces(input.recap?.headline || '');
    const prReady = primaryPr ? prReadySummary(primaryPr) : null;
    const hasOpenLoop = input.active && !!primaryPr && primaryPr.state === 'OPEN'
        && ((primaryPr.unresolved_comments || 0) > 0
            || primaryPr.checks_pending > 0
            || primaryPr.review_decision === 'APPROVED'
            || (primaryPr.checks_total > 0 && primaryPr.checks_failed === 0));

    if (recapHeadline) {
        return {
            text: clampWords(recapHeadline, 10),
            kind: !input.active ? 'done' : hasOpenLoop ? 'ready' : 'done',
            needs_you: false,
            updated_at: now,
        };
    }

    if (prReady) {
        return {
            text: clampWords(prReady, 10),
            kind: input.active && primaryPr?.state === 'OPEN' ? 'ready' : 'done',
            needs_you: false,
            updated_at: now,
        };
    }

    const fallbackSubject = cleanSpaces(input.title || input.branch || 'Session idle');
    return {
        text: clampWords(fallbackSubject, 10),
        kind: input.active ? 'ready' : 'done',
        needs_you: false,
        updated_at: now,
    };
}

/** Stable hash over the session's meaningful state (excluding ticking timestamps). */
export async function buildToplineFingerprint(input: ToplineSessionInput): Promise<string> {
    const prompt = describePrompt(input.livePrompt);
    const payload = {
        v: FINGERPRINT_VERSION,
        active: input.active,
        state: input.state,
        title: cleanSpaces(input.title).slice(0, 140),
        branch: cleanSpaces(input.branch).slice(0, 80),
        prompt_kind: prompt.kind,
        prompt_summary: prompt.summary.slice(0, 240),
        prompt_options: prompt.options.slice(0, 4),
        recap_headline: cleanSpaces(input.recap?.headline || '').slice(0, 200),
        recap_bullets: (input.recap?.bullets || []).slice(0, 2).map(b => cleanSpaces(b).slice(0, 160)),
        recap_next: (input.recap?.next_prompt_notes || []).slice(0, 2).map(n => cleanSpaces(n).slice(0, 160)),
        uncommitted: input.uncommitted > 0 ? 1 : 0,
        prs: relevantPrs(input.prs).map(pr => ({
            n: pr.number,
            s: pr.state,
            d: pr.is_draft,
            f: pr.checks_failed,
            p: pr.checks_pending,
            t: pr.checks_total > 0,
            c: pr.unresolved_comments || 0,
            r: pr.review_decision || '',
            m: pr.mergeable || '',
            ms: pr.merge_state_status || '',
        })),
    };
    const bytes = new TextEncoder().encode(JSON.stringify(payload));
    const digest = await crypto.subtle.digest('SHA-256', bytes);
    const hex = Array.from(new Uint8Array(digest).slice(0, 8))
        .map(b => b.toString(16).padStart(2, '0'))
        .join('');
    return `${FINGERPRINT_VERSION}:${hex}`;
}

/**
 * Stable hash over the session's own turn/recap state, independent of external
 * PR check/merge polling. Used to scope "Handled" dismissals so a background
 * CI flip never resurrects a dismissed inferred ask, while any real new turn
 * or recap automatically re-arms it.
 */
export async function buildToplineTurnKey(input: ToplineSessionInput): Promise<string> {
    const payload = {
        v: FINGERPRINT_VERSION,
        active: input.active,
        state: input.state,
        title: cleanSpaces(input.title).slice(0, 140),
        recap_headline: cleanSpaces(input.recap?.headline || '').slice(0, 200),
        recap_bullets: (input.recap?.bullets || []).slice(0, 2).map(b => cleanSpaces(b).slice(0, 160)),
        recap_next: (input.recap?.next_prompt_notes || []).slice(0, 2).map(n => cleanSpaces(n).slice(0, 160)),
        turn_at: input.turn_at || 0,
    };
    const bytes = new TextEncoder().encode(JSON.stringify(payload));
    const digest = await crypto.subtle.digest('SHA-256', bytes);
    const hex = Array.from(new Uint8Array(digest).slice(0, 8))
        .map(b => b.toString(16).padStart(2, '0'))
        .join('');
    return `${FINGERPRINT_VERSION}:t:${hex}`;
}

function isStoredHandled(cached: StoredToplineRow | undefined, turnKey: string, fp: string): boolean {
    if (!cached?.handled_turn_key) return false;
    if (cached.turn_key) return cached.handled_turn_key === turnKey;
    return cached.handled_turn_key === turnKey || cached.handled_turn_key === fp;
}

/** Mark or unmark a session's inferred Topline ask as handled for its current turn. */
export async function setToplineHandled(env: Env, sessionId: string, handled: boolean): Promise<boolean> {
    if (!sessionId) return false;
    if (handled) {
        const result = await env.DB.prepare(
            `UPDATE session_toplines
             SET handled_turn_key = COALESCE(turn_key, fingerprint)
             WHERE session_id = ? AND needs_you = 1`
        ).bind(sessionId).run();
        return (result.meta?.changes ?? 0) > 0;
    }
    const result = await env.DB.prepare(
        `UPDATE session_toplines
         SET handled_turn_key = NULL
         WHERE session_id = ?`
    ).bind(sessionId).run();
    return (result.meta?.changes ?? 0) > 0;
}

function serializeForPrompt(input: ToplineSessionInput): Record<string, unknown> {
    const prompt = describePrompt(input.livePrompt);
    const prs = relevantPrs(input.prs).map(pr => ({
        number: pr.number,
        title: cleanSpaces(pr.title).slice(0, 90),
        state: pr.is_draft && pr.state === 'OPEN' ? 'DRAFT' : pr.state,
        ci: pr.checks_failed > 0
            ? `${pr.checks_failed} failed`
            : pr.checks_pending > 0
                ? `${pr.checks_pending} running`
                : pr.checks_total > 0
                    ? 'passed'
                    : 'none',
        comments: pr.unresolved_comments || 0,
        review: pr.review_decision || '',
        mergeable: pr.mergeable === 'CONFLICTING' ? 'conflicts' : pr.merge_state_status === 'BEHIND' ? 'behind' : pr.mergeable === 'MERGEABLE' ? 'clean' : '',
    }));

    return {
        id: input.session_id,
        active: input.active,
        state: input.state,
        title: cleanSpaces(input.title).slice(0, 100),
        branch: cleanSpaces(input.branch).slice(0, 60),
        live_ask: prompt.kind ? { kind: prompt.kind, text: prompt.summary.slice(0, 220), options: prompt.options } : null,
        recap: input.recap ? {
            headline: cleanSpaces(input.recap.headline).slice(0, 180),
            bullets: input.recap.bullets.slice(0, 2).map(b => cleanSpaces(b).slice(0, 140)),
            next: input.recap.next_prompt_notes.slice(0, 2).map(n => cleanSpaces(n).slice(0, 140)),
        } : null,
        prs,
    };
}

const SYSTEM_PROMPT = [
    'You write ultra-short heads-up toplines for coding assistant sessions.',
    'Return a JSON object `{"items": [{"id": "...", "text": "...", "kind": "ask|ready|working|done", "needs_you": true|false}]}` with EXACTLY one item for EVERY session in `sessions`, keeping the exact `id`.',
    'Rules for `text`:',
    '- Strictly 3 to 10 words. Plain, direct English. Active voice. Specific facts (what finished, what is running, or what is being asked). No filler ("The session is...", "Currently...").',
    '- Never repeat the repository or computer name — the UI already shows them.',
    '- NEVER invent a generic question when the assistant did not ask one.',
    'Classification rules:',
    '- If `active` is false: summarize what the session accomplished in 3-10 words. ALWAYS set kind="done" and needs_you=false.',
    '- Else if `live_ask` is non-null: rephrase what it is asking into a sharp 3-10 word question or approval request (e.g. "Grandfather old plans or migrate users?", "Allow pushing to reader-redesign?", "Approve plan to add Topline view?"). Set kind="ask", needs_you=true.',
    '- Else if state="thinking" or state="waiting_on_tasks": 3-10 words on what it is actively building or checking right now. ALWAYS set kind="working" and needs_you=false.',
    '- Else if `recap.headline`, `recap.bullets`, or `recap.next` asks the user a direct unanswered question OR waits for the user to pick between design, copy, UI, or implementation variants/options (e.g. "Pick one of 6 Needs You variants", "Choose a homepage copy variant", "Approve deploying alpha to ClayPad?"): summarize that decision in 3-10 words and set kind="ask", needs_you=true.',
    '- Else (finished/idle): 3-10 words summarizing what finished and what is ready next. Set kind="ready" if work is ready for review/merge, else kind="done". ALWAYS set needs_you=false (do NOT set needs_you=true just because a PR is open, ready for review, or has a suggestion).',
].join('\n');

async function callOpenAiBatch(
    apiKey: string,
    batch: ToplineSessionInput[],
    now: number,
    fetcher: typeof fetch,
): Promise<Map<string, SessionTopline>> {
    const result = new Map<string, SessionTopline>();
    const response = await fetcher('https://api.openai.com/v1/chat/completions', {
        method: 'POST',
        headers: {
            'Authorization': `Bearer ${apiKey}`,
            'Content-Type': 'application/json',
        },
        signal: AbortSignal.timeout(OPENAI_TIMEOUT_MS),
        body: JSON.stringify({
            model: OPENAI_MODEL,
            temperature: 0.2,
            max_tokens: Math.min(1200, 120 + batch.length * 70),
            response_format: { type: 'json_object' },
            messages: [
                { role: 'system', content: SYSTEM_PROMPT },
                { role: 'user', content: JSON.stringify({ sessions: batch.map(serializeForPrompt) }) },
            ],
        }),
    });

    if (!response.ok) {
        const errBody = await response.text().catch(() => '');
        console.error(`Topline OpenAI HTTP ${response.status}: ${errBody.slice(0, 300)}`);
        return result;
    }

    const payload = await response.json() as {
        choices?: Array<{ message?: { content?: string | null } }>;
    };
    const content = payload.choices?.[0]?.message?.content;
    if (!content) return result;

    let parsed: { items?: Array<Record<string, unknown>> };
    try {
        parsed = JSON.parse(content);
    } catch {
        return result;
    }
    if (!Array.isArray(parsed?.items)) return result;

    const byId = new Map(batch.map(item => [item.session_id, item]));
    for (const raw of parsed.items) {
        const id = typeof raw?.id === 'string' ? raw.id : '';
        const input = byId.get(id);
        if (!input) continue;
        const fallback = fallbackTopline(input, now);
        const forcedAsk = hasLiveAsk(input);
        const workingNow = input.active && isWorkingState(input.state) && !forcedAsk;
        const rawKind = typeof raw.kind === 'string' ? raw.kind : '';
        const kind: ToplineKind = !input.active
            ? 'done'
            : forcedAsk
                ? 'ask'
                : workingNow
                    ? 'working'
                    : rawKind === 'ask' || rawKind === 'ready' || rawKind === 'working' || rawKind === 'done'
                        ? rawKind
                        : fallback.kind;
        const needsYou = !input.active || workingNow
            ? false
            : forcedAsk || (typeof raw.needs_you === 'boolean' ? raw.needs_you : kind === 'ask');
        result.set(id, {
            text: sanitizeToplineText(raw.text, fallback.text),
            kind: needsYou ? 'ask' : kind,
            needs_you: needsYou,
            updated_at: now,
        });
    }
    return result;
}

async function loadStoredToplines(env: Env, sessionIds: string[]): Promise<Map<string, StoredToplineRow>> {
    const stored = new Map<string, StoredToplineRow>();
    if (!sessionIds.length) return stored;
    for (let i = 0; i < sessionIds.length; i += QUERY_CHUNK_SIZE) {
        const chunk = sessionIds.slice(i, i + QUERY_CHUNK_SIZE);
        const placeholders = chunk.map(() => '?').join(',');
        try {
            const rows = await env.DB.prepare(
                `SELECT session_id, fingerprint, turn_key, handled_turn_key, text, kind, needs_you, updated_at
                 FROM session_toplines
                 WHERE session_id IN (${placeholders})`
            )
                .bind(...chunk)
                .all<StoredToplineRow>();
            for (const row of rows.results ?? []) {
                stored.set(row.session_id, row);
            }
        } catch {
            try {
                // Fallback before migration 0035 adds turn_key / handled_turn_key.
                const rows = await env.DB.prepare(
                    `SELECT session_id, fingerprint, text, kind, needs_you, updated_at
                     FROM session_toplines
                     WHERE session_id IN (${placeholders})`
                )
                    .bind(...chunk)
                    .all<StoredToplineRow>();
                for (const row of rows.results ?? []) {
                    stored.set(row.session_id, row);
                }
            } catch {
                // Table may not exist yet before migration 0032 is applied.
            }
        }
    }
    return stored;
}

export async function loadToplineHistory(
    env: Env,
    sessionId: string,
    limit = 50,
): Promise<SessionTopline[]> {
    if (!sessionId) return [];
    try {
        const rows = await env.DB.prepare(
            `SELECT text, kind, needs_you, created_at
             FROM session_topline_history
             WHERE session_id = ?
             ORDER BY created_at DESC, id DESC
             LIMIT ?`
        )
            .bind(sessionId, limit)
            .all<{ text: string; kind: string; needs_you: number; created_at: number }>();
        const list = (rows.results ?? []).reverse().map(row => ({
            text: row.text,
            kind: normalizeStoredKind(row.kind),
            needs_you: row.needs_you === 1,
            updated_at: row.created_at,
        }));
        if (list.length > 0) return list;
    } catch {
        // Table may not exist yet before migration 0033 is applied.
    }
    try {
        const row = await env.DB.prepare(
            `SELECT text, kind, needs_you, updated_at
             FROM session_toplines
             WHERE session_id = ?`
        )
            .bind(sessionId)
            .first<{ text: string; kind: string; needs_you: number; updated_at: number }>();
        if (row?.text) {
            return [{
                text: row.text,
                kind: normalizeStoredKind(row.kind),
                needs_you: row.needs_you === 1,
                updated_at: row.updated_at,
            }];
        }
    } catch {
        // Table may not exist yet before migration 0032 is applied.
    }
    return [];
}

async function saveStoredToplines(
    env: Env,
    entries: Array<{ session_id: string; fingerprint: string; turn_key: string; topline: SessionTopline }>,
    historyEntries: Array<{ session_id: string; topline: SessionTopline }>,
): Promise<void> {
    if (!entries.length) return;
    try {
        const statements = entries.map(({ session_id, fingerprint, turn_key, topline }) =>
            env.DB.prepare(
                `INSERT INTO session_toplines (session_id, fingerprint, turn_key, text, kind, needs_you, updated_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?)
                 ON CONFLICT(session_id) DO UPDATE SET
                     fingerprint = excluded.fingerprint,
                     turn_key = excluded.turn_key,
                     text = excluded.text,
                     kind = excluded.kind,
                     needs_you = excluded.needs_you,
                     updated_at = excluded.updated_at,
                     handled_turn_key = CASE
                         WHEN session_toplines.handled_turn_key IS NOT NULL
                              AND (session_toplines.handled_turn_key = excluded.turn_key
                                   OR (session_toplines.turn_key IS NULL
                                       AND session_toplines.handled_turn_key = session_toplines.fingerprint
                                       AND session_toplines.fingerprint = excluded.fingerprint))
                         THEN excluded.turn_key
                         ELSE NULL
                     END`
            ).bind(
                session_id,
                fingerprint,
                turn_key,
                topline.text,
                topline.kind,
                topline.needs_you ? 1 : 0,
                topline.updated_at,
            )
        );
        await env.DB.batch(statements);
    } catch {
        try {
            // Fallback before migration 0035 adds turn_key / handled_turn_key.
            const statements = entries.map(({ session_id, fingerprint, topline }) =>
                env.DB.prepare(
                    `INSERT INTO session_toplines (session_id, fingerprint, text, kind, needs_you, updated_at)
                     VALUES (?, ?, ?, ?, ?, ?)
                     ON CONFLICT(session_id) DO UPDATE SET
                         fingerprint = excluded.fingerprint,
                         text = excluded.text,
                         kind = excluded.kind,
                         needs_you = excluded.needs_you,
                         updated_at = excluded.updated_at`
                ).bind(
                    session_id,
                    fingerprint,
                    topline.text,
                    topline.kind,
                    topline.needs_you ? 1 : 0,
                    topline.updated_at,
                )
            );
            await env.DB.batch(statements);
        } catch {
            // Best-effort persistence: never break the board if migration is pending.
        }
    }

    if (!historyEntries.length) return;
    try {
        const statements = historyEntries.map(({ session_id, topline }) =>
            env.DB.prepare(
                `INSERT INTO session_topline_history (session_id, text, kind, needs_you, created_at)
                 VALUES (?, ?, ?, ?, ?)`
            ).bind(
                session_id,
                topline.text,
                topline.kind,
                topline.needs_you ? 1 : 0,
                topline.updated_at,
            )
        );
        await env.DB.batch(statements);
    } catch {
        // Table may not exist yet before migration 0033 is applied.
    }

    if (env.SESSION) {
        await Promise.allSettled(historyEntries.map(({ session_id, topline }) => {
            const stub = env.SESSION.get(env.SESSION.idFromName(session_id));
            return stub.fetch('https://internal/topline', {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ session_id, ...topline }),
            });
        }));
    }
}

function normalizeStoredKind(kind: string): ToplineKind {
    return kind === 'ask' || kind === 'ready' || kind === 'working' || kind === 'done' ? kind : 'done';
}

export interface ResolveToplinesOptions {
    waitForRefresh?: boolean;
    ctx?: ExecutionContext;
    now?: number;
    fetcher?: typeof fetch;
}

/**
 * Resolve 3-10 word toplines for every session in the board.
 * Cached matches are returned directly from D1; stale active/recent sessions
 * are refreshed in batched OpenAI calls (awaited when `waitForRefresh` is true,
 * otherwise warmed in the background via `ctx.waitUntil`).
 */
export async function resolveToplines(
    env: Env,
    groupId: string,
    inputs: ToplineSessionInput[],
    options: ResolveToplinesOptions = {},
): Promise<Map<string, SessionTopline>> {
    const now = options.now ?? Math.floor(Date.now() / 1000);
    const fetcher = options.fetcher ?? fetch;
    const results = new Map<string, SessionTopline>();
    if (!inputs.length) return results;

    const fingerprints = new Map<string, string>();
    const turnKeys = new Map<string, string>();
    await Promise.all(inputs.map(async input => {
        const [fp, tk] = await Promise.all([
            buildToplineFingerprint(input),
            buildToplineTurnKey(input),
        ]);
        fingerprints.set(input.session_id, fp);
        turnKeys.set(input.session_id, tk);
    }));

    const stored = await loadStoredToplines(env, inputs.map(i => i.session_id));
    const stale: ToplineSessionInput[] = [];
    const inputsById = new Map(inputs.map(i => [i.session_id, i]));

    for (const input of inputs) {
        const fp = fingerprints.get(input.session_id)!;
        const tk = turnKeys.get(input.session_id)!;
        const cached = stored.get(input.session_id);
        if (cached && cached.fingerprint === fp) {
            const forcedAsk = hasLiveAsk(input);
            const workingNow = input.active && isWorkingState(input.state) && !forcedAsk;
            const handled = !forcedAsk && !workingNow && input.active
                && cached.needs_you === 1 && isStoredHandled(cached, tk, fp);
            const needsYou = !input.active || workingNow
                ? false
                : (forcedAsk || (cached.needs_you === 1 && !handled));
            if (!cached.turn_key && options.ctx) {
                options.ctx.waitUntil(
                    env.DB.prepare(
                        `UPDATE session_toplines
                         SET turn_key = ?,
                             handled_turn_key = CASE WHEN handled_turn_key = fingerprint THEN ? ELSE handled_turn_key END
                         WHERE session_id = ? AND turn_key IS NULL`
                    ).bind(tk, tk, input.session_id).run().catch(() => {})
                );
            }
            results.set(input.session_id, {
                text: cached.text,
                kind: !input.active ? 'done' : forcedAsk ? 'ask' : workingNow ? 'working' : handled ? 'done' : normalizeStoredKind(cached.kind),
                needs_you: needsYou,
                ...(handled ? { handled: true } : {}),
                updated_at: cached.updated_at,
            });
            continue;
        }
        // Populate immediate deterministic fallback so every session always has a topline.
        results.set(input.session_id, fallbackTopline(input, now));
        const recent = input.activity_at > 0 && now - input.activity_at <= ELIGIBLE_AGE_SECONDS;
        if (input.active || recent) {
            stale.push(input);
        }
    }

    if (!stale.length || !env.OPENAI_API_KEY) {
        return results;
    }

    // Prioritize asks, active sessions, then freshest activity.
    stale.sort((a, b) => {
        const askDiff = Number(hasLiveAsk(b)) - Number(hasLiveAsk(a));
        if (askDiff !== 0) return askDiff;
        const activeDiff = Number(b.active) - Number(a.active);
        if (activeDiff !== 0) return activeDiff;
        return b.activity_at - a.activity_at;
    });
    const toRefresh = stale.slice(0, MAX_REFRESH_SESSIONS);
    const batchKey = `${groupId}:${toRefresh.map(s => `${s.session_id}@${fingerprints.get(s.session_id)}`).join(',')}`;

    const runRefresh = async (): Promise<Map<string, SessionTopline>> => {
        const generated = new Map<string, SessionTopline>();
        const toSave: Array<{ session_id: string; fingerprint: string; turn_key: string; topline: SessionTopline }> = [];
        const historyEntries: Array<{ session_id: string; topline: SessionTopline }> = [];
        const chunks: ToplineSessionInput[][] = [];
        for (let i = 0; i < toRefresh.length; i += BATCH_SIZE) {
            chunks.push(toRefresh.slice(i, i + BATCH_SIZE));
        }
        await Promise.all(chunks.map(async chunk => {
            try {
                const batchMap = await callOpenAiBatch(env.OPENAI_API_KEY!, chunk, now, fetcher);
                for (const [id, topline] of batchMap) {
                    const fp = fingerprints.get(id);
                    const tk = turnKeys.get(id);
                    const input = inputsById.get(id);
                    const cached = stored.get(id);
                    const forcedAsk = input ? hasLiveAsk(input) : false;
                    const workingNow = input ? (input.active && isWorkingState(input.state) && !forcedAsk) : false;
                    const handled = Boolean(input && tk && fp && !forcedAsk && !workingNow && input.active
                        && topline.needs_you && isStoredHandled(cached, tk, fp));
                    generated.set(id, handled
                        ? { ...topline, kind: 'done', needs_you: false, handled: true }
                        : topline);
                    if (fp && tk) toSave.push({ session_id: id, fingerprint: fp, turn_key: tk, topline });
                    const previous = stored.get(id)?.text.trim().toLowerCase() ?? '';
                    const next = topline.text.trim().toLowerCase();
                    if (next && next !== previous) {
                        historyEntries.push({ session_id: id, topline });
                    }
                }
            } catch (error) {
                console.error('Topline OpenAI batch failed:', error instanceof Error ? error.message : error);
            }
        }));
        if (toSave.length) {
            await saveStoredToplines(env, toSave, historyEntries);
        }
        return generated;
    };

    let promise = inFlightRefreshes.get(batchKey);
    if (!promise) {
        promise = runRefresh().finally(() => {
            inFlightRefreshes.delete(batchKey);
        });
        inFlightRefreshes.set(batchKey, promise);
    }

    if (options.waitForRefresh) {
        try {
            const generated = await promise;
            for (const [id, topline] of generated) {
                results.set(id, topline);
            }
        } catch {
            // Fallbacks already populated.
        }
    } else if (options.ctx) {
        options.ctx.waitUntil(promise.then(() => {}).catch(() => {}));
    }

    return results;
}
