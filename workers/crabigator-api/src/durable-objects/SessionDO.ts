import { SessionArchive } from './session-archive';
import { cleanRecap, cleanRecapEvent, hasRecapContent } from '../recap';
import { cleanSessionTitle, cleanTitleHistory } from '../title';
import { SESSION_DISCONNECT_GRACE_MS } from '../session-presence';
import { notifyMobileCompletion, notifyMobilePrompt } from '../mobile-push';
import { loadToplineHistory } from '../topline';
import { isWorkingState } from '../types/session';
import type {
    SessionEvent,
    SessionState,
    CloudToDesktopMessage,
    CloudPromptData,
    KeyStep,
    GitEvent,
    GitCommitInfo,
    ChangesEvent,
    SlackThread,
    StatsEvent, FlowEvent,
    ToplineHistoryEntry,
    ToplineHistoryEvent,
} from '../types/session';
import type { Env } from '../types/env';
import {
    McpEventName,
    commitEventData,
    compactSessionPrs,
    promptEventData,
    recapEventData,
    sessionDashboardUrl,
} from '../mcp/events';
import { deliverMcpEvent, type McpEventOccurrence } from '../mcp/subscriptions';

// Named keys older desktops do not recognize. Send the PTY bytes as a
// text step so a dashboard Option+Up still reaches Codex.
const NAMED_KEY_BYTES: Record<string, string> = {
    option_up: '\x1b[1;3A',
    alt_up: '\x1b[1;3A',
    shift_left: '\x1b[1;2D',
    shift_right: '\x1b[1;2C',
};

/** Stored on each desktop socket; it survives hibernation. */
interface DesktopAttachment {
    connectedAt?: number;
    /** When the cloud last asked an older desktop to resend its screen. */
    screenRequestedAt?: number;
}

function desktopAttachment(ws: WebSocket): DesktopAttachment {
    return (ws.deserializeAttachment() ?? {}) as DesktopAttachment;
}

function setScreenRequestedAt(ws: WebSocket, at: number | undefined): void {
    const { connectedAt } = desktopAttachment(ws);
    ws.serializeAttachment(at === undefined ? { connectedAt } : { connectedAt, screenRequestedAt: at });
}

function desktopKeyMessage(key: string): CloudToDesktopMessage {
    const bytes = NAMED_KEY_BYTES[key];
    if (bytes) {
        return { type: 'key_sequence', steps: [{ type: 'text', text: bytes }] };
    }
    return { type: 'key', key };
}

function expandKeySequenceSteps(steps: KeyStep[]): KeyStep[] {
    return steps.map((step) => {
        if (step.type === 'key' && NAMED_KEY_BYTES[step.key]) {
            return { type: 'text', text: NAMED_KEY_BYTES[step.key] };
        }
        return step;
    });
}

/**
 * Persistent state - written to storage only on meaningful changes
 * (state transitions, prompt changes, title changes)
 */
interface PersistentState {
    /** The session's flow scene for late viewers; stored when its look changes or it goes to or from idle. */
    lastFlow?: FlowEvent | null;
    /** lastFlow was stored with its move to idle (older versions kept a stale busy level). */
    flowRestStored?: boolean;
    conductorCommand?: string;
    sessionId: string;
    state: SessionState;
    currentPrompt: CloudPromptData | null;
    promptRevision?: number;
    answeredRevision?: number;
    /** A cleared structured prompt must not become a generic question at Stop. */
    unstructuredAttentionBlocked?: boolean;
    attentionPromptCount?: number;
    /** Missing entries mean only prompts composed on that phone. */
    completionModes?: Record<string, 'all' | 'off'>;
    pendingPhonePrompt?: { mobileId: string; sentAt: number };
    completionTurn?: { id: string; mobileId?: string; priorTasks?: AntigravityTasks; checkAt?: number };
    completionAlert?: { id: string; recipients: string[] };
    notificationId?: string;
    notificationPrompt?: string;
    notificationTurn?: number;
    notificationKind?: string;
    /** Active page of the current notification (e.g. "q:0", "q:1", "review"). */
    notificationPage?: string;
    /** Increments each time the active page moves on the same notification. */
    notificationPageSeq?: number;
    /** Pages already shown for notificationId so transient repaints do not re-push. */
    notificationPagesSeen?: string[];
    /** An intermediate mobile answer deferred dismissal; clear if the prompt ends instead of advancing. */
    resolutionPushPending?: boolean;
    /** First display of each page in the current question request, across reconnects. */
    questionClock?: { requestId: string; pages: number[]; at: number };
    /** The request behind notificationId was answered or closed. */
    notificationLapsed?: boolean;
    lastTitle: string | null;
    lastTitleHistory: string[] | null;
    /** Unix timestamp (seconds) when each title in lastTitleHistory was first seen. */
    lastTitleTimestamps?: Record<string, number>;
    /** Chronological AI-generated toplines for this session, oldest first. */
    lastToplineHistory?: ToplineHistoryEntry[];
    /** Most recent recap event (status + latest finished recap). */
    lastRecap: any | null;
    /** Full recap history for this session, oldest first. */
    lastRecapHistory: any[] | null;
    /** Slack permalinks pasted during this session. */
    lastSlackThreads: SlackThread[] | null;
    /** Enriched metadata for Slack permalinks attached to tracked PRs. */
    lastPrSlackThreads: SlackThread[] | null;
    /** PRs created/updated during this session (recap panel). */
    lastPrs: any[] | null;
    /** Commits detected after this web session established a baseline, oldest first. */
    lastCommitHistory: GitCommitInfo[] | null;
    /** Last git HEAD hash seen by the web side. */
    lastCommitHeadHash: string | null;
}

/**
 * Ephemeral state - kept in memory only, rebuilt from desktop on reconnect
 * This is the high-frequency data that was causing excessive storage writes
 */
interface EphemeralState {
    lastScrollbackLine: number;
    /** Accumulated scrollback content (capped at ~500KB) */
    scrollbackContent: string;
    lastScreen: string | null;
    lastGit: GitEvent | null;
    lastChanges: ChangesEvent | null;
    lastStats: StatsEvent | null;
    eventSequence: number;
}

/**
 * The slice of a recap event the PR board needs, as the JSON string stored
 * in sessions.recap: display text, generation time, and the turn's line delta.
 * Null when the event carries no finished recap.
 */
function recapBrief(event: any): string | null {
    const latest = event?.latest;
    if (!hasRecapContent(latest)) return null;
    return JSON.stringify({
        headline: latest.headline,
        bullets: Array.isArray(latest.bullets) ? latest.bullets : [],
        next_prompt_notes: Array.isArray(latest.next_prompt_notes)
            ? latest.next_prompt_notes
            : [],
        artifacts: Array.isArray(latest.artifacts) ? latest.artifacts : [],
        generated_at: latest.generated_at || 0,
        additions: latest.line_delta?.additions || 0,
        deletions: latest.line_delta?.deletions || 0,
    });
}

/**
 * Scrollback search, matching the desktop board's transcript search: one or
 * two letters hit nearly every line, so a query needs three characters; the
 * expanded preview shows the last few matches with a little context each.
 */
/** The context window a stats event reports, or null when it reports none. */
function contextWindow(stats: StatsEvent): { used: number; limit: number } | null {
    const { context_used: used, context_limit: limit } = stats;
    if (!Number.isSafeInteger(used) || !Number.isSafeInteger(limit)) return null;
    return used! >= 0 && limit! > 0 ? { used: used!, limit: limit! } : null;
}

const SCROLLBACK_QUERY_MIN = 3;
const SCROLLBACK_PREVIEW_MATCHES = 3;
const SCROLLBACK_PREVIEW_CONTEXT = 2;

/** One line of a scrollback preview, before the client styles it. */
interface ScrollbackPreviewRow {
    text: string;
    is_match: boolean;
    /** This row opens a new context group — the client draws a `⋯` first. */
    gap_before: boolean;
}

/**
 * Terminal styling has no meaning in a text search, so drop it first: OSC
 * strings (including hyperlinks), then CSI and other escape sequences.
 */
function stripAnsi(text: string): string {
    return text
        .replace(/\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)/g, '')
        .replace(/\x1b\[[0-9;?]*[ -/]*[@-~]/g, '')
        .replace(/\x1b[@-Z\\-_]/g, '')
        .replace(/\r/g, '');
}

// Antigravity can go idle after a progress report, then wake up when a
// background command finishes. The desktop sends its screen just after state.
const ANTIGRAVITY_SETTLE_MS = 3_000;
type AntigravityTasks = { count: number; starts: string[]; agents: number };

function antigravityTasks(screen: string | null): AntigravityTasks {
    // Read only the CLI footer. Keep start times, never command text or agent names.
    const panel = stripAnsi(screen?.slice(-8192) ?? '').trimEnd();
    const footer = panel.slice(panel.lastIndexOf('\n') + 1);
    const agents = Number(footer.match(/\b(\d+) subagents?\s*·\s*\/agents\b/)?.[1] ?? 0);
    const count = Number(footer.match(/\b(\d+) task(?:\(s\)|s)?\s*·\s*\/tasks\b/)?.[1] ?? 0);
    if (!count) return { count: 0, starts: [], agents };
    const starts = Array.from(panel.matchAll(/^ *● +\[(\d\d:\d\d:\d\d)\] .* running *$/gm), m => m[1]);
    return { count, starts: starts.slice(-count), agents };
}

function stillWorking(before: AntigravityTasks, now: AntigravityTasks): boolean {
    // A persistent server from an earlier turn should not block later alerts.
    // A test can also replace an old task without changing the count.
    return now.agents > 0 || now.count > before.count || (before.starts.length === before.count
        && now.starts.some(start => !before.starts.includes(start)));
}

/** JSON body for the DO's internal search route. */
function searchResponse(data: unknown): Response {
    return new Response(JSON.stringify(data), {
        headers: { 'Content-Type': 'application/json' },
    });
}

/**
 * Context windows around the last few matches, merged where they touch —
 * the same shape the desktop board's expanded preview uses.
 */
function previewRows(lines: string[], matches: number[]): ScrollbackPreviewRow[] {
    const recent = matches.slice(-SCROLLBACK_PREVIEW_MATCHES);
    const ranges: [number, number][] = [];
    for (const index of recent) {
        const start = Math.max(0, index - SCROLLBACK_PREVIEW_CONTEXT);
        const end = Math.min(lines.length - 1, index + SCROLLBACK_PREVIEW_CONTEXT);
        const last = ranges[ranges.length - 1];
        if (last && start <= last[1] + 1) last[1] = Math.max(last[1], end);
        else ranges.push([start, end]);
    }
    const matched = new Set(matches);
    const rows: ScrollbackPreviewRow[] = [];
    ranges.forEach(([start, end], group) => {
        for (let index = start; index <= end; index++) {
            rows.push({
                text: lines[index],
                is_match: matched.has(index),
                gap_before: group > 0 && index === start,
            });
        }
    });
    return rows;
}

/** Viewer activity timeout - 35s to allow for 5s heartbeat intervals */
const VIEWER_ACTIVITY_TIMEOUT_MS = 35_000;

interface SessionInfo {
    id: string;
    cwd: string;
    platform: string;
    state: string;
    started_at: number;
    device_id?: string;
    device_name?: string;
    group_id?: string | null;
}

/**
 * Durable Object for managing a single crabigator session
 *
 * Handles:
 * - Desktop WebSocket connection (receives events, sends answers)
 * - Hibernatable WebSocket streams for mobile/web viewers
 * - Session history and snapshots for read-only links
 * - Late-joiner state catchup
 *
 * Cost optimization:
 * - Appends terminal history separately from the small live replay buffer
 * - Coalesces fast screen and widget changes before checkpointing the archive
 * - Tracks viewer activity to notify desktop for streaming optimization
 */
export class SessionDO implements DurableObject {
    private state: DurableObjectState;
    private env: Env;
    private desktopWs: WebSocket | null = null;
    private disconnectedAt: number | null = null;
    private persistentState: PersistentState;
    private ephemeralState: EphemeralState;
    private sessionInfo: SessionInfo | null = null;
    /** Last time a viewer (dashboard/phone) signaled activity */
    private lastViewerActivity: number = 0;
    private completionDelivery = Promise.resolve();
    /** Whether we've notified desktop that viewers are active */
    private desktopNotifiedViewerActive: boolean = false;
    /** Last time we notified SessionListDO of activity (throttled) */
    private lastSeenNotifiedAt: number = 0;
    /** Last time we updated D1 last_seen_at (throttled separately, 60s) */
    private lastD1SeenUpdate: number = 0;
    /** Last time session_prs rows were written to D1 (60s throttle) */
    private lastD1PrsUpdate: number = 0;
    /** Serialized form of the last session_prs write, to skip no-op writes */
    private lastD1PrsSnapshot: string = '';
    /** Last repository identity and worktree numbers written to the session row. */
    private lastD1RepositorySnapshot: string = '';
    /** Last Slack thread list written to the session row. */
    private lastD1SlackSnapshot: string = '';
    /** Last context window numbers written to the session row ("used/limit"). */
    private lastD1ContextSnapshot: string = '';
    /** Last time those numbers were written (ten-minute throttle within a turn). */
    private lastD1ContextUpdate: number = 0;
    /** Serializes stats persistence so external D1 I/O cannot reorder updates. */
    private statsUpdateQueue: Promise<void> = Promise.resolve();
    private lastD1QuestionTime = 0;
    /** Recently-answering mobile device, skipped on immediate page repaints so its open card is not disrupted. */
    private lastAnsweredBy: { mobileId: string; at: number } | null = null;

    private archive: SessionArchive;
    private archiveTimer: ReturnType<typeof setTimeout> | null = null;
    private lastArchiveFlush = 0;
    private archiveDirty = new Set<'lastScreen' | 'lastGit' | 'lastChanges' | 'lastStats'>();

    constructor(state: DurableObjectState, env: Env) {
        this.state = state;
        this.env = env;
        this.archive = new SessionArchive(state.storage);
        this.persistentState = {
            sessionId: '',
            state: 'ready',
            currentPrompt: null,
            lastTitle: null,
            lastTitleHistory: null,
            lastRecap: null,
            lastRecapHistory: null,
            lastSlackThreads: null,
            lastPrSlackThreads: null,
            lastPrs: null,
            lastCommitHistory: null,
            lastCommitHeadHash: null,
        };
        this.ephemeralState = {
            lastScrollbackLine: 0,
            scrollbackContent: '',
            lastScreen: null,
            lastGit: null,
            lastChanges: null,
            lastStats: null,
            eventSequence: 0,
        };

        // Restore persistent state from storage
        state.blockConcurrencyWhile(async () => {
            const stored = await state.storage.get<PersistentState>('persistentState');
            if (stored) {
                this.persistentState = { ...this.persistentState, ...stored };
                // Existing accepted prompts also need the latch after an upgrade.
                this.persistentState.unstructuredAttentionBlocked ??=
                    stored.currentPrompt !== null || stored.answeredRevision !== undefined;
            }
            // Restore the actual arrival time for questions already open during the upgrade.
            if (stored?.notificationId && !stored.questionClock && stored.sessionId
                && this.hasPendingAttention() && this.questionPage() !== null) {
                const receipt = await this.env.DB.prepare(`
                    SELECT MIN(created_at) AS at FROM notification_deliveries
                    WHERE session_id = ? AND notification_key = ? AND kind = 'alert'
                `).bind(stored.sessionId, stored.notificationId).first<{ at: number | null }>();
                const at = receipt?.at ? Math.floor(receipt.at / 1000)
                    : Math.floor(this.archive.getJson<StatsEvent>('lastStats')?.idle_since || 0);
                this.recordQuestionPage(at);
                await this.persistQuestionTime();
                await state.storage.put('persistentState', this.persistentState);
            }
            // Sessions stored before the move to idle was kept: settle the idle ones once.
            if (!this.persistentState.flowRestStored) {
                this.persistentState.flowRestStored = true;
                const flow = this.persistentState.lastFlow;
                if (flow && flow.level > 1 && !isWorkingState(this.persistentState.state)
                    && !['permission', 'question'].includes(this.persistentState.state)) {
                    this.persistentState.lastFlow = { ...flow, level: 1 };
                    await state.storage.put('persistentState', this.persistentState);
                }
            }
            if (this.persistentState.lastRecap) {
                this.persistentState.lastRecap = cleanRecap(this.persistentState.lastRecap);
            }
            this.persistentState.lastRecapHistory = this.persistentState.lastRecapHistory?.filter(hasRecapContent) ?? null;
            const storedInfo = await state.storage.get<SessionInfo>('sessionInfo');
            if (storedInfo) {
                this.sessionInfo = storedInfo;
            }
            // Backfill title history from D1 if missing from DO storage
            if (!this.persistentState.lastTitleHistory && this.persistentState.sessionId) {
                const row = await this.env.DB.prepare(
                    'SELECT titles FROM sessions WHERE id = ?'
                ).bind(this.persistentState.sessionId).first<{ titles: string | null }>();
                if (row?.titles) {
                    try {
                        this.persistentState.lastTitleHistory = JSON.parse(row.titles);
                        await state.storage.put('persistentState', this.persistentState);
                    } catch {}
                }
            }

            // Restore desktop WebSocket reference after hibernation wake-up
            this.desktopWs = this.liveDesktopSocket();
            // Existing viewers can survive a Worker upgrade without another
            // desktop Flow event. Resume any scene paused by a false permission.
            const resumed = this.resumedFlow();
            if (resumed) this.broadcast(resumed);
            this.disconnectedAt = await state.storage.get<number>('disconnectedAt') ?? null;
        });
    }

    async fetch(request: Request): Promise<Response> {
        const url = new URL(request.url);

        // Extract session ID from query params if provided
        const sessionId = url.searchParams.get('sessionId');
        if (sessionId && !this.persistentState.sessionId) {
            this.persistentState.sessionId = sessionId;
            await this.state.storage.put('persistentState', this.persistentState);
        }

        switch (url.pathname) {
            case '/connect':
                return this.handleDesktopWebSocket(request);
            case '/events':
                return this.handleViewerWebSocket(request);
            case '/conductor-input': {
                if (request.method !== 'POST') return Response.json({ error: 'Method not allowed' }, { status: 405 });
                const body = await request.json() as { task_id: string; text: string };
                if (!this.persistentState.conductorCommand || !this.liveDesktopSocket()) return Response.json({ error: 'This session needs the new desktop build and an active connection.' }, { status: 409 });
                if (this.hasPendingAttention() || this.persistentState.currentPrompt) return Response.json({ error: 'This session has a question or permission prompt. Open it to answer first.' }, { status: 409 });
                if (await this.state.storage.get<string>('draft')) return Response.json({ error: 'This session has an unsent draft.' }, { status: 409 });
                this.sendToDesktop({ type: 'conductor_input', task_id: body.task_id, text: body.text });
                return Response.json({ ok: true });
            }
            case '/answer':
                return this.handleAnswer(request);
            case '/completion-preference':
                return this.handleCompletionPreference(request);
            case '/key':
                return this.handleKey(request);
            case '/key-sequence':
                return this.handleKeySequence(request);
            case '/draft':
                if (request.method === 'POST') {
                    return this.handleSaveDraft(request);
                } else {
                    return this.handleGetDraft();
                }
            case '/state':
                return this.handleGetState();
            case '/shared-view':
                return this.sharedView(url);
            case '/snapshot':
                return this.handleSnapshot();
            case '/prs':
                // Dump the stored PR list — used to backfill session_prs in
                // D1 for sessions that predate the write-through.
                return new Response(
                    JSON.stringify({ prs: this.persistentState.lastPrs || [] }),
                    { headers: { 'Content-Type': 'application/json' } }
                );
            case '/search':
                // Grep this session's accumulated scrollback — the web PR
                // board's search, standing in for the desktop board's read of
                // the session's local scrollback.log.
                return this.handleScrollbackSearch(request);
            case '/viewer-active':
                if (url.searchParams.get('interaction') === '1') this.clearCompletion({ viewing: true });
                return this.handleViewerActive();
            case '/pr-overrides-changed':
                return this.handlePrOverridesChanged();
            case '/topline':
                return this.handleToplineUpdate(request);
            case '/spawn':
                return this.handleSpawn(request);
            default:
                return new Response('Not found', { status: 404 });
        }
    }

    /**
     * The desktop's live socket: the newest one still open. A desktop that
     * reconnects after sleep or a network change can leave its old socket
     * listed for minutes, because nothing answers the close. Taking the first
     * listed socket after a wake sent input to that dead socket while the
     * desktop kept streaming on its new one.
     */
    private liveDesktopSocket(except?: WebSocket): WebSocket | null {
        let live: WebSocket | null = null;
        for (const ws of this.state.getWebSockets('desktop')) {
            if (ws === except || ws.readyState !== WebSocket.OPEN) continue;
            if (!live || (desktopAttachment(ws).connectedAt ?? 0) > (desktopAttachment(live).connectedAt ?? 0)) live = ws;
        }
        return live;
    }

    /** Send to the desktop, moving to its newest open socket if this one fails. */
    private sendToDesktop(message: CloudToDesktopMessage): void {
        const payload = JSON.stringify(message);
        try {
            if (!this.desktopWs) throw new Error('Desktop not connected');
            this.desktopWs.send(payload);
        } catch (error) {
            const replacement = this.liveDesktopSocket(this.desktopWs ?? undefined);
            if (!replacement) throw error;
            this.desktopWs = replacement;
            replacement.send(payload);
        }
        if (message.type === 'answer' || message.type === 'key' || message.type === 'key_sequence' || message.type === 'conductor_input') {
            this.clearCompletion();
        }
    }

    /**
     * Handle WebSocket connection from desktop crabigator
     */
    private async handleDesktopWebSocket(request: Request): Promise<Response> {
        // Check for WebSocket upgrade
        const upgradeHeader = request.headers.get('Upgrade');
        if (upgradeHeader !== 'websocket') {
            return new Response('Expected WebSocket', { status: 426 });
        }

        this.persistentState.conductorCommand = undefined;
        // Close every earlier desktop socket, not just the one in memory. A
        // socket left open could outlive this connection and take its input.
        for (const old of this.state.getWebSockets('desktop')) {
            try {
                old.close(1000, 'New connection');
            } catch {
                // Ignore errors closing old connection
            }
        }

        // Get session info from query params
        const url = new URL(request.url);
        const cwd = url.searchParams.get('cwd') || '';
        const platform = url.searchParams.get('platform') || 'claude';
        const startedAt = parseInt(url.searchParams.get('started_at') || '0', 10);
        const deviceId = url.searchParams.get('device_id') || undefined;
        const deviceName = url.searchParams.get('device_name') || undefined;
        const groupId = url.searchParams.get('group_id') || undefined;

        // Store session info for disconnect notification
        if (this.persistentState.sessionId) {
            this.sessionInfo = {
                id: this.persistentState.sessionId,
                cwd,
                platform,
                state: this.persistentState.state,
                started_at: startedAt || Math.floor(Date.now() / 1000),
                device_id: deviceId,
                device_name: deviceName,
                group_id: groupId || null,
            };
            await this.state.storage.put('sessionInfo', this.sessionInfo);

            // Notify SessionListDO that desktop connected
            await this.notifySessionList('connect', this.sessionInfo);

            // Mark D1 active for zombie detection and recovery after transient
            // disconnects or a prior stale cleanup.
            this.updateD1LastSeen(true);

            this.publishMcp(McpEventName.connected, {
                state: this.persistentState.state,
                ...(deviceName ? { device_name: deviceName } : {}),
            });
        }

        const pair = new WebSocketPair();
        const [client, server] = [pair[0], pair[1]];

        // Use Hibernation API - DO can sleep between messages, reducing billed duration
        this.state.acceptWebSocket(server, ['desktop']);
        server.serializeAttachment({ connectedAt: Date.now() } satisfies DesktopAttachment);
        this.desktopWs = server;
        this.disconnectedAt = null;
        await this.state.storage.delete('disconnectedAt');
        const checkAt = this.persistentState.completionTurn?.checkAt;
        if (checkAt) await this.state.storage.setAlarm(Math.max(checkAt, Date.now() + ANTIGRAVITY_SETTLE_MS));
        else await this.state.storage.deleteAlarm();
        this.broadcastDesktopStatus(true);
        if (this.hasActiveViewers() || this.state.getWebSockets('viewer').length > 0) {
            this.notifyDesktopViewerStatus(true);
        }
        if (this.hasPendingAttention()) this.notifyMobileAttention();
        if (this.persistentState.lastToplineHistory && this.persistentState.lastToplineHistory.length > 0) {
            try {
                this.sendToDesktop({
                    type: 'topline_history',
                    history: this.persistentState.lastToplineHistory,
                });
            } catch {
                // Socket may close before replay completes.
            }
        } else if (this.persistentState.sessionId) {
            this.state.waitUntil(this.hydrateToplineHistory(true));
        }

        // Event handling is done via webSocketMessage/webSocketClose/webSocketError methods
        // instead of addEventListener, enabling the DO to hibernate between messages

        return new Response(null, {
            status: 101,
            webSocket: client,
        });
    }

    /**
     * Notify SessionListDO about connect/disconnect
     */
    private async notifySessionList(action: 'connect' | 'disconnect', data: unknown): Promise<void> {
        try {
            const doId = this.env.SESSION_LIST.idFromName('global');
            const stub = this.env.SESSION_LIST.get(doId);
            await stub.fetch(new Request(`https://internal/${action}`, {
                method: 'POST',
                body: JSON.stringify(data),
                headers: { 'Content-Type': 'application/json' },
            }));
        } catch (error) {
            console.error('Error notifying SessionListDO:', error);
        }
    }

    /**
     * Push one occurrence to MCP event subscriptions for this session's account.
     * Screen and scrollback updates stay off this path; they are too frequent
     * to deliver as webhooks. Delivery runs after the desktop event is stored.
     */
    private publishMcp(name: string, data: Record<string, unknown>): void {
        const groupId = this.sessionInfo?.group_id;
        const sessionId = this.persistentState.sessionId || this.sessionInfo?.id;
        if (!groupId || !sessionId) return;
        const url = sessionDashboardUrl(this.env, sessionId);
        const occurrence: McpEventOccurrence = {
            eventId: `evt_${crypto.randomUUID().replace(/-/g, '')}`,
            name,
            timestamp: new Date().toISOString(),
            data: {
                session_id: sessionId,
                platform: this.sessionInfo?.platform || '',
                cwd: this.sessionInfo?.cwd || '',
                title: this.normalizedTitle(this.persistentState.lastTitle) || '',
                ...(url ? { url } : {}),
                ...data,
            },
            cursor: null,
        };
        this.state.waitUntil(
            deliverMcpEvent(this.env, groupId, occurrence).catch((error) => {
                console.error('MCP event delivery', error);
            }),
        );
    }

    private notifySessionStateUpdate(sessionId: string, state: string): void {
        // Fire and forget - don't await to avoid blocking event handling
        const doId = this.env.SESSION_LIST.idFromName('global');
        const stub = this.env.SESSION_LIST.get(doId);
        stub.fetch(new Request('https://internal/update', {
            method: 'POST',
            body: JSON.stringify({ id: sessionId, state }),
            headers: { 'Content-Type': 'application/json' },
        })).catch((error) => {
            console.error('Error updating session state in SessionListDO:', error);
        });
    }

    private notifySessionRecencyUpdate(completionsChangedAt: number): void {
        if (!this.sessionInfo) return;
        const doId = this.env.SESSION_LIST.idFromName('global');
        const stub = this.env.SESSION_LIST.get(doId);
        const stats = this.latestStats();
        this.state.waitUntil(
            stub.fetch(new Request('https://internal/notify', {
                method: 'POST',
                body: JSON.stringify({
                    type: 'updated',
                    session: {
                        id: this.sessionInfo.id,
                        group_id: this.sessionInfo.group_id,
                        device_name: this.sessionInfo.device_name,
                        completions_changed_at: completionsChangedAt,
                        stats: {
                            ...(stats ? {
                                prompts: stats.prompts,
                                completions: stats.completions,
                                tool_calls: stats.tools,
                                thinking_seconds: stats.thinking_seconds,
                                prompts_changed_at: stats.prompts_changed_at,
                            } : {}),
                            completions_changed_at: completionsChangedAt,
                        },
                    },
                }),
                headers: { 'Content-Type': 'application/json' },
            })).catch((error) => {
                console.error('Error notifying SessionListDO of completion recency:', error);
            }),
        );
    }

    /**
     * Check if enough time has passed to send another last_seen update
     * Throttles to every 10 seconds to avoid excessive updates
     */
    private shouldUpdateLastSeen(): boolean {
        return Date.now() - this.lastSeenNotifiedAt > 10_000; // 10s throttle
    }

    /**
     * Notify SessionListDO of session activity (for deploy grace period)
     *
     * This updates the last_seen timestamp in SessionListDO, which prevents
     * the session from being cleaned up during deploy validation.
     */
    private notifySessionLastSeen(): void {
        this.lastSeenNotifiedAt = Date.now();
        const doId = this.env.SESSION_LIST.idFromName('global');
        const stub = this.env.SESSION_LIST.get(doId);
        stub.fetch(new Request('https://internal/touch', {
            method: 'POST',
            body: JSON.stringify({ id: this.sessionInfo!.id }),
            headers: { 'Content-Type': 'application/json' },
        })).catch(() => {
            // Ignore errors - this is a best-effort update
        });
    }

    /**
     * Check if enough time has passed to send another D1 last_seen_at update
     * Throttles to every 60 seconds to minimize D1 writes
     */
    private shouldUpdateD1LastSeen(): boolean {
        return Date.now() - this.lastD1SeenUpdate > 60_000; // 60s throttle
    }

    /**
     * Update last_seen_at in D1 for zombie session detection
     *
     * This is used by the scheduled cleanup job to identify sessions that
     * have stopped sending activity. Fire-and-forget to avoid blocking.
     */
    private updateD1LastSeen(reactivate = false): void {
        if (!this.sessionInfo) return;
        this.lastD1SeenUpdate = Date.now();
        const now = Math.floor(Date.now() / 1000);

        const query = reactivate
            ? `UPDATE sessions SET last_seen_at = ?, is_active = 1, ended_at = NULL WHERE id = ?`
            : `UPDATE sessions SET last_seen_at = ? WHERE id = ? AND is_active = 1`;

        this.env.DB.prepare(query).bind(now, this.sessionInfo.id).run().catch((error) => {
            console.error('Error updating last_seen_at:', error);
        });
    }

    /**
     * Keep the session row's context window numbers current for the PR board,
     * whose rows have no live stats stream. The numbers move with every model
     * call, and every session of every account would write them, so they are
     * written when a turn ends and otherwise at most once every ten minutes.
     * Desktops that never report context write nothing.
     */
    private async persistContextToD1(stats: StatsEvent, turnEnded: boolean): Promise<void> {
        const sessionId = this.persistentState.sessionId || this.sessionInfo?.id;
        const context = contextWindow(stats);
        if (!sessionId || !context) return;
        const snapshot = `${context.used}/${context.limit}`;
        if (snapshot === this.lastD1ContextSnapshot) return;
        if (!turnEnded && Date.now() - this.lastD1ContextUpdate < 600_000) return;
        // Set before the write, so a failing write is retried at the same pace.
        this.lastD1ContextUpdate = Date.now();
        try {
            await this.env.DB.prepare(
                'UPDATE sessions SET context_used = ?, context_limit = ? WHERE id = ?'
            ).bind(context.used, context.limit, sessionId).run();
            this.lastD1ContextSnapshot = snapshot;
        } catch (error) {
            console.error('Failed to persist session context', { sessionId, error });
        }
    }

    /**
     * Write the session's PR list through to D1 for the cross-session PR
     * board. Diffed (no-op events skipped) and throttled to one write per
     * minute per session — prs events fire on every enrichment poll and the
     * write is fire-and-forget, matching the titles precedent.
     */
    private persistPrsToD1(prs: any[]): void {
        const sessionId = this.persistentState.sessionId || this.sessionInfo?.id;
        if (!sessionId || prs.length === 0) return;
        const snapshot = JSON.stringify(prs);
        if (snapshot === this.lastD1PrsSnapshot) return;
        const firstWrite = this.lastD1PrsSnapshot === '';
        if (!firstWrite && Date.now() - this.lastD1PrsUpdate < 60_000) return;
        this.lastD1PrsUpdate = Date.now();
        this.lastD1PrsSnapshot = snapshot;

        const now = Math.floor(Date.now() / 1000);
        const statements = prs
            .filter((pr) => pr && pr.owner && pr.repo && pr.number)
            .map((pr) =>
                this.env.DB.prepare(
                    `INSERT INTO session_prs (session_id, owner, repo, number, url, state, is_primary, data, updated_at)
                     VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
                     ON CONFLICT (session_id, owner, repo, number)
                     DO UPDATE SET url = excluded.url, state = excluded.state,
                                   is_primary = excluded.is_primary, data = excluded.data,
                                   updated_at = excluded.updated_at`
                ).bind(
                    sessionId,
                    pr.owner,
                    pr.repo,
                    pr.number,
                    pr.url || '',
                    pr.state || '',
                    pr.primary ? 1 : 0,
                    JSON.stringify(pr),
                    now
                )
            );
        if (statements.length > 0) {
            this.env.DB.batch(statements).catch(() => {});
        }
    }

    /**
     * Search this session's scrollback and return the same preview rows the
     * desktop board builds: the newest matching line on its own, plus the
     * last few matches with surrounding context for the expanded view.
     */
    private handleScrollbackSearch(request: Request): Response {
        const query = (new URL(request.url).searchParams.get('q') || '').toLowerCase();
        const empty = { total: 0, collapsed: '', rows: [] as ScrollbackPreviewRow[] };
        if (query.length < SCROLLBACK_QUERY_MIN || !this.ephemeralState.scrollbackContent) {
            return searchResponse(empty);
        }
        const lines = stripAnsi(this.ephemeralState.scrollbackContent).split('\n');
        const matches: number[] = [];
        for (let i = 0; i < lines.length; i++) {
            if (lines[i].toLowerCase().includes(query)) matches.push(i);
        }
        if (matches.length === 0) return searchResponse(empty);
        return searchResponse({
            total: matches.length,
            collapsed: lines[matches[matches.length - 1]],
            rows: previewRows(lines, matches),
        });
    }

    /**
     * Keep the Slack threads seen in this session beside its durable record.
     * The desktop enriches each permalink with its channel name and author
     * from local Slack metadata; storing the enriched thread lets the web PR
     * board label Slack links the same way instead of showing channel IDs.
     */
    /**
     * Pasted permalinks plus the PR-attached ones, deduped by URL. Pasted
     * threads come first and win, since the session enriches them earliest.
     */
    private mergedSlackThreads(): SlackThread[] {
        const merged: SlackThread[] = [];
        const seen = new Set<string>();
        for (const thread of [
            ...(this.persistentState.lastSlackThreads || []),
            ...(this.persistentState.lastPrSlackThreads || []),
        ]) {
            if (!thread?.url || seen.has(thread.url)) continue;
            seen.add(thread.url);
            merged.push(thread);
        }
        return merged;
    }

    private persistSlackThreadsToD1(threads: SlackThread[]): void {
        const sessionId = this.persistentState.sessionId || this.sessionInfo?.id;
        if (!sessionId || threads.length === 0) return;
        const snapshot = JSON.stringify(threads);
        if (snapshot === this.lastD1SlackSnapshot) return;
        this.env.DB.prepare('UPDATE sessions SET slack_threads = ? WHERE id = ?')
            .bind(snapshot, sessionId)
            .run()
            .then(() => {
                this.lastD1SlackSnapshot = snapshot;
            })
            .catch(() => {});
    }

    /**
     * Keep the session's repository, branch, and working-tree numbers beside
     * its durable session record. This lets the PR board retain active
     * sessions before they have created or mentioned a pull request, and draw
     * their uncommitted diff the way the desktop board does.
     */
    private persistRepositoryToD1(event: GitEvent): void {
        const sessionId = this.persistentState.sessionId || this.sessionInfo?.id;
        if (!sessionId) return;
        const files = event.files || [];
        const additions = files.reduce((sum, file) => sum + (file.additions || 0), 0);
        const deletions = files.reduce((sum, file) => sum + (file.deletions || 0), 0);
        const snapshot = JSON.stringify([
            event.repo_owner || '',
            event.repo_name || '',
            event.branch || '',
            files.length,
            additions,
            deletions,
        ]);
        if (snapshot === this.lastD1RepositorySnapshot) return;
        this.env.DB.prepare(
            `UPDATE sessions
             SET repo_owner = ?, repo_name = ?, branch = ?,
                 uncommitted_files = ?, additions = ?, deletions = ?
             WHERE id = ?`
        ).bind(
            event.repo_owner || '',
            event.repo_name || '',
            event.branch || '',
            files.length,
            additions,
            deletions,
            sessionId
        ).run()
            .then(() => {
                this.lastD1RepositorySnapshot = snapshot;
            })
            .catch((error) => {
                console.error('Error persisting session repository:', error);
            });
    }

    /**
     * Build web-only commit history from the bounded recent log desktop sends
     * with git status. If no history has been recorded yet, backfill commits
     * from this session's start time so late Worker/client upgrades don't
     * silently discard commits that already happened in the session.
     */
    private updateCommitHistoryFromGit(event: GitEvent): {
        persistentChanged: boolean;
        historyEvent: SessionEvent | null;
        added: GitCommitInfo[];
    } {
        const recentCommits = event.recent_commits || [];
        const currentHead = recentCommits[0]?.hash;
        if (!currentHead) {
            return { persistentChanged: false, historyEvent: null, added: [] as GitCommitInfo[] };
        }

        let persistentChanged = false;
        let historyChanged = false;
        const hasCommitHistory = (this.persistentState.lastCommitHistory?.length || 0) > 0;
        const previousHead =
            this.persistentState.lastCommitHeadHash ||
            this.ephemeralState.lastGit?.recent_commits?.[0]?.hash ||
            null;

        let newCommits: GitCommitInfo[] = [];
        if (!hasCommitHistory) {
            newCommits = this.commitsSinceSessionStart(recentCommits);
        }

        if (newCommits.length === 0 && previousHead && previousHead !== currentHead) {
            const previousIndex = recentCommits.findIndex(commit => commit.hash === previousHead);
            newCommits = previousIndex === -1
                ? recentCommits.slice(0, 1)
                : recentCommits.slice(0, previousIndex);
        }

        let added: GitCommitInfo[] = [];
        if (newCommits.length > 0) {
            added = this.appendCommitHistory(newCommits.slice().reverse());
            historyChanged = added.length > 0;
            persistentChanged = persistentChanged || historyChanged;
        }

        if (this.persistentState.lastCommitHeadHash !== currentHead) {
            this.persistentState.lastCommitHeadHash = currentHead;
            persistentChanged = true;
        }

        if (!historyChanged) {
            return { persistentChanged, historyEvent: null, added: [] as GitCommitInfo[] };
        }

        return {
            persistentChanged,
            historyEvent: {
                type: 'commit_history',
                history: this.persistentState.lastCommitHistory || [],
            },
            added,
        };
    }

    private commitsSinceSessionStart(recentCommits: GitCommitInfo[]): GitCommitInfo[] {
        const sessionStartedAt = this.sessionInfo?.started_at || 0;
        if (!sessionStartedAt) return [];

        return recentCommits.filter(commit => commit.timestamp >= sessionStartedAt);
    }

    private appendCommitHistory(commits: GitCommitInfo[]): GitCommitInfo[] {
        if (commits.length === 0) return [];

        const existing = this.persistentState.lastCommitHistory || [];
        const seenHashes = new Set(existing.map(commit => commit.hash));
        const merged = [...existing];
        const added: GitCommitInfo[] = [];

        for (const commit of commits) {
            if (!commit.hash || seenHashes.has(commit.hash)) continue;
            merged.push(commit);
            seenHashes.add(commit.hash);
            added.push(commit);
        }

        if (!added.length) return [];

        this.persistentState.lastCommitHistory = merged.slice(-100);
        return added;
    }

    private trimScrollback(content: string): string {
        const limit = 500 * 1024;
        if (content.length <= limit) return content;
        const start = content.length - limit;
        const newline = content.indexOf('\n', start);
        return content.slice(newline >= 0 ? newline + 1 : start);
    }

    /** Handle incoming event from desktop. */
    private async handleEvent(event: SessionEvent): Promise<void> {
        if (event.type === 'user_input') {
            this.clearCompletion();
            return;
        }
        event = cleanRecapEvent(event);
        if (event.type === 'heartbeat') {
            if (event.conductor_command && event.conductor_command !== this.persistentState.conductorCommand) {
                this.persistentState.conductorCommand = event.conductor_command;
                await this.state.storage.put('persistentState', this.persistentState);
            }
            if (this.sessionInfo) {
                await this.notifySessionList('connect', this.sessionInfo);
                this.updateD1LastSeen(true);
            }
            return;
        }

        const hadPendingAttention = this.hasPendingAttention();
        // Track whether persistent state changed (requires storage write)
        // Only these events change attention. Comparing across an awaited stats
        // update can otherwise count another event's prompt change twice.
        const previousAttention = event.type === 'state' || event.type === 'prompt'
            ? JSON.stringify([this.persistentState.state, this.persistentState.currentPrompt])
            : null;
        const wasInferredPermission = previousAttention !== null && this.isInferredPermission();
        let persistentChanged = false;
        let suppressBroadcast = false;
        let attentionTurnChanged = false;
        let newQuestion = false;
        const postBroadcastEvents: SessionEvent[] = [];

        // Update local state based on event type
        switch (event.type) {
            case 'state':
                if (this.persistentState.state !== event.state) {
                    const previousState = this.persistentState.state;
                    this.persistentState.state = event.state;
                    persistentChanged = true;
                    if (event.state !== 'complete') {
                        this.clearCompletion();
                        const turn = this.persistentState.completionTurn;
                        if (turn) delete turn.checkAt;
                    }
                    // Questions and permission dialogs suspend the same turn. Replaying
                    // a completed session on connect must never create a new alert.
                    if (isWorkingState(event.state) && !this.persistentState.completionTurn) {
                        this.startCompletionTurn();
                    } else if (event.state === 'complete') {
                        if (this.sessionInfo?.platform === 'antigravity' && this.completionRecipients().length) {
                            this.scheduleCompletionCheck();
                        } else this.finishCompletion();
                    } else if (event.state === 'ready' || event.state === 'interrupted') {
                        this.persistentState.completionTurn = undefined;
                        this.persistentState.pendingPhonePrompt = undefined;
                    }
                    if (event.state === 'ready' || event.state === 'complete') {
                        this.persistentState.unstructuredAttentionBlocked = false;
                    }
                    // Clear prompt when leaving interactive states (permission/question)
                    // This prevents stale prompts from being sent to reconnecting viewers
                    if (event.state !== 'permission' && event.state !== 'question') {
                        this.persistentState.currentPrompt = null;
                    }
                    // Notify SessionListDO so /api/sessions returns correct state
                    if (this.sessionInfo) {
                        this.notifySessionStateUpdate(this.sessionInfo.id, this.visibleState());
                    }
                    if ((isWorkingState(event.state) || event.state === 'question' || event.state === 'permission')
                        && this.persistentState.sessionId) {
                        this.env.DB.prepare(
                            'UPDATE sessions SET done_prompt_at = NULL WHERE id = ? AND done_prompt_at IS NOT NULL'
                        ).bind(this.persistentState.sessionId).run().catch(() => {});
                    }
                    this.publishMcp(McpEventName.stateChanged, {
                        previous_state: previousState,
                        state: event.state,
                    });
                }
                break;
            case 'scrollback_history':
                this.archive.history(event.content, true);
                // A full snapshot replaces history, including after reconnect.
                this.ephemeralState.scrollbackContent = this.trimScrollback(event.content);
                this.ephemeralState.lastScrollbackLine = event.content.split('\n').length;
                break;
            case 'scrollback':
                this.archive.history(event.diff, false);
                this.ephemeralState.lastScrollbackLine = event.total_lines;
                this.ephemeralState.scrollbackContent = this.trimScrollback(
                    this.ephemeralState.scrollbackContent + event.diff);
                break;
            case 'screen':
                this.ephemeralState.lastScreen = event.content;
                // A task may leave the panel without another state change.
                if (this.persistentState.state === 'complete') {
                    const turn = this.persistentState.completionTurn;
                    if (turn?.priorTasks && !turn.checkAt && !stillWorking(turn.priorTasks, antigravityTasks(event.content))) {
                        this.scheduleCompletionCheck();
                        persistentChanged = true;
                    }
                }
                if (this.desktopWs && desktopAttachment(this.desktopWs).screenRequestedAt !== undefined) {
                    setScreenRequestedAt(this.desktopWs, undefined);
                }
                break;
            case 'title': {
                const cleaned = cleanSessionTitle(event.title, this.sessionInfo?.platform);
                if (!cleaned) {
                    suppressBroadcast = true;
                    break;
                }
                event = { ...event, title: cleaned };
                if (this.persistentState.lastTitle !== cleaned) {
                    const previousTitle = this.normalizedTitle(this.persistentState.lastTitle) || '';
                    this.persistentState.lastTitle = cleaned;
                    persistentChanged = true;
                    this.publishMcp(McpEventName.titleChanged, {
                        title: cleaned,
                        previous_title: previousTitle,
                    });
                }
                break;
            }
            case 'title_history': {
                const cleaned = cleanTitleHistory(
                    event.history || [],
                    this.sessionInfo?.platform,
                    Array.isArray(event.timestamps) ? event.timestamps : undefined,
                );
                const incomingHistory = cleaned.history;
                if (incomingHistory.length === 0) {
                    suppressBroadcast = true;
                    break;
                }
                const history = JSON.stringify(incomingHistory);
                const changed = history !== JSON.stringify(this.persistentState.lastTitleHistory);
                this.persistentState.lastTitleHistory = incomingHistory;
                const tsMap = { ...(this.persistentState.lastTitleTimestamps || {}) };
                const incomingTs = cleaned.timestamps;
                const nowSec = Math.floor(Date.now() / 1000);
                for (let i = 0; i < incomingHistory.length; i++) {
                    const title = incomingHistory[i];
                    const explicit = incomingTs[i];
                    if (typeof explicit === 'number' && Number.isFinite(explicit) && explicit > 0) {
                        tsMap[title] = Math.floor(explicit);
                    } else if (!tsMap[title]) {
                        tsMap[title] = nowSec - (incomingHistory.length - 1 - i);
                    }
                }
                this.persistentState.lastTitleTimestamps = tsMap;
                event = {
                    ...event,
                    history: incomingHistory,
                    timestamps: this.titleTimestampsFor(incomingHistory),
                };
                persistentChanged = true;
                const newest = incomingHistory[incomingHistory.length - 1] || '';
                if (changed && newest && newest !== (this.normalizedTitle(this.persistentState.lastTitle) || '')) {
                    const previousTitle = this.normalizedTitle(this.persistentState.lastTitle) || '';
                    this.persistentState.lastTitle = newest;
                    this.publishMcp(McpEventName.titleChanged, {
                        title: newest,
                        previous_title: previousTitle,
                    });
                }
                // Persist to D1 for analytics. The change time rides along so
                // the PR board can pick the newest title among a PR's sessions
                // the way the desktop board does — which means only a real
                // change may move it.
                if (changed && incomingHistory.length && this.persistentState.sessionId) {
                    this.env.DB.prepare(
                        'UPDATE sessions SET titles = ?, titles_changed_at = ? WHERE id = ?'
                    )
                        .bind(history, Date.now(), this.persistentState.sessionId)
                        .run()
                        .catch(() => {});
                }
                break;
            }
            case 'recap': {
                // Store the most recent recap state for late-joining viewers.
                const incoming = JSON.stringify(event);
                const stored = JSON.stringify(this.persistentState.lastRecap);
                if (stored !== incoming) {
                    const previousBrief = recapBrief(this.persistentState.lastRecap);
                    this.persistentState.lastRecap = event;
                    persistentChanged = true;
                    // Persist a small brief to D1 so the PR board can show
                    // what each session was doing — and how stale that
                    // picture is — after it ends (titles precedent).
                    const brief = recapBrief(event);
                    if (brief && brief !== previousBrief && this.persistentState.sessionId) {
                        this.env.DB.prepare('UPDATE sessions SET recap = ? WHERE id = ?')
                            .bind(brief, this.persistentState.sessionId)
                            .run()
                            .catch(() => {});
                        const recap = recapEventData(event);
                        if (recap) this.publishMcp(McpEventName.recap, recap);
                    }
                }
                break;
            }
            case 'recap_history': {
                this.persistentState.lastRecapHistory = (event as any).history || [];
                persistentChanged = true;
                break;
            }
            case 'slack_threads': {
                this.persistentState.lastSlackThreads = event.threads;
                persistentChanged = true;
                this.persistSlackThreadsToD1(this.mergedSlackThreads());
                break;
            }
            case 'pr_slack_threads': {
                this.persistentState.lastPrSlackThreads = (event as any).threads || [];
                persistentChanged = true;
                this.persistSlackThreadsToD1(this.mergedSlackThreads());
                break;
            }
            case 'prs': {
                const nextPrs = event.prs || [];
                const previousPrs = JSON.stringify(compactSessionPrs(this.persistentState.lastPrs));
                const compact = compactSessionPrs(nextPrs);
                this.persistentState.lastPrs = nextPrs;
                persistentChanged = true;
                this.persistPrsToD1(this.persistentState.lastPrs || []);
                if (JSON.stringify(compact) !== previousPrs) {
                    this.publishMcp(McpEventName.prsChanged, { prs: compact });
                }
                break;
            }
            case 'git':
                {
                    const gitEvent = event as GitEvent;
                    const hadCommitHistory = (this.persistentState.lastCommitHistory?.length || 0) > 0;
                    const commitUpdate = this.updateCommitHistoryFromGit(gitEvent);
                    if (hadCommitHistory) {
                        for (const commit of commitUpdate.added) {
                            this.publishMcp(McpEventName.commit, commitEventData(commit));
                        }
                    }
                    persistentChanged = persistentChanged || commitUpdate.persistentChanged;
                    if (commitUpdate.historyEvent) {
                        postBroadcastEvents.push(commitUpdate.historyEvent);
                    }
                    this.persistRepositoryToD1(gitEvent);
                }
                // Git status itself is ephemeral; commit history above is web-only persistent state.
                this.ephemeralState.lastGit = event as GitEvent;
                break;
            case 'changes':
                // Ephemeral state - no storage write
                this.ephemeralState.lastChanges = event as ChangesEvent;
                break;
            case 'flow': {
                // The level moves often; store only a new scene or look, or a move
                // to or from idle (level 1), so an idle scene stays still after hibernation.
                const flow = event as FlowEvent;
                const previous = this.persistentState.lastFlow;
                this.persistentState.lastFlow = flow;
                if (!previous || (previous.level <= 1) !== (flow.level <= 1)
                    || JSON.stringify({ ...previous, level: 0 }) !== JSON.stringify({ ...flow, level: 0 })) {
                    persistentChanged = true;
                }
                break;
            }
            case 'stats': {
                const stats = event as StatsEvent;
                const previousPrompts = this.persistentState.attentionPromptCount;
                if (Number.isSafeInteger(stats.prompts) && stats.prompts >= 0
                    && (previousPrompts === undefined || stats.prompts > previousPrompts)) {
                    this.persistentState.attentionPromptCount = stats.prompts;
                    persistentChanged = true;
                    // A queued prompt can start without a second thinking event.
                    if (previousPrompts !== undefined && this.persistentState.pendingPhonePrompt) {
                        this.startCompletionTurn();
                    }
                    if (previousPrompts !== undefined && this.persistentState.currentPrompt === null) {
                        // Thinking is also emitted while an answered dialog closes.
                        // Only a new user turn (or ready/complete) resets its latch.
                        this.persistentState.unstructuredAttentionBlocked = false;
                        this.persistentState.promptRevision = (this.persistentState.promptRevision || 0) + 1;
                        attentionTurnChanged = true;
                    }
                }
                this.statsUpdateQueue = this.statsUpdateQueue.then(async () => {
                    // Cache for late-joining viewers and persist low-frequency
                    // prompt/completion timestamps for the D1-backed session list.
                    const previousStats = this.ephemeralState.lastStats;
                    const promptTimestampChanged = stats.prompts_changed_at !== undefined
                        && stats.prompts_changed_at !== previousStats?.prompts_changed_at;
                    const completionTimestampChanged = stats.completions_changed_at !== undefined
                        && stats.completions_changed_at !== previousStats?.completions_changed_at;
                    let recencyPersisted = true;

                    if ((promptTimestampChanged || completionTimestampChanged)
                        && this.persistentState.sessionId) {
                        try {
                            const promptAt = stats.prompts_changed_at === undefined
                                ? null : Math.floor(stats.prompts_changed_at);
                            const completionAt = stats.completions_changed_at === undefined
                                ? null : Math.floor(this.withQuestionTime(stats).completions_changed_at!);
                            await this.env.DB.prepare(`
                                UPDATE sessions
                                SET prompts_changed_at = COALESCE(?, prompts_changed_at),
                                    completions_changed_at = COALESCE(?, completions_changed_at),
                                    done_prompt_at = CASE
                                        WHEN done_prompt_at IS NOT NULL
                                             AND ? IS NOT NULL
                                             AND ? > done_prompt_at
                                        THEN NULL
                                        ELSE done_prompt_at
                                    END
                                WHERE id = ?
                            `).bind(
                                promptAt,
                                completionAt,
                                promptAt,
                                promptAt,
                                this.persistentState.sessionId,
                            ).run();
                            if (completionTimestampChanged && completionAt !== null) {
                                this.notifySessionRecencyUpdate(completionAt);
                            }
                        } catch (error) {
                            recencyPersisted = false;
                            console.error('Failed to persist session recency timestamps', {
                                sessionId: this.persistentState.sessionId,
                                error,
                            });
                        }
                    }

                    await this.persistQuestionTime();
                    await this.persistContextToD1(stats, completionTimestampChanged);

                    this.ephemeralState.lastStats = recencyPersisted
                        ? stats
                        : {
                            ...stats,
                            prompts_changed_at: previousStats?.prompts_changed_at,
                            completions_changed_at: previousStats?.completions_changed_at,
                        };
                });
                await this.statsUpdateQueue;
                break;
            }
            case 'prompt':
                // Compare prompts - this is critical for dashboard interaction
                const currentPromptJson = JSON.stringify(this.persistentState.currentPrompt);
                const newPromptJson = JSON.stringify(event.prompt);
                if (currentPromptJson !== newPromptJson) {
                    const before = this.visibleState();
                    this.persistentState.currentPrompt = event.prompt;
                    const after = this.visibleState();
                    if (before !== after) {
                        if (this.sessionInfo) this.notifySessionStateUpdate(this.sessionInfo.id, after);
                        postBroadcastEvents.push({ type: 'state', state: after, timestamp: Date.now() });
                    }
                    if (event.prompt) this.persistentState.unstructuredAttentionBlocked = true;
                    persistentChanged = true;
                    if (event.prompt) {
                        if (this.persistentState.sessionId) {
                            this.env.DB.prepare(
                                'UPDATE sessions SET done_prompt_at = NULL WHERE id = ? AND done_prompt_at IS NOT NULL'
                            ).bind(this.persistentState.sessionId).run().catch(() => {});
                        }
                        this.publishMcp(McpEventName.prompt, promptEventData(event.prompt));
                    }
                }
                break;
        }

        // Coalesce fast screen and stats updates. A close flushes the final frame.
        const cacheFields = { screen: 'lastScreen', git: 'lastGit', changes: 'lastChanges', stats: 'lastStats' } as const;
        if (event.type === 'screen' || event.type === 'git' || event.type === 'changes' || event.type === 'stats') {
            this.archiveDirty.add(cacheFields[event.type]);
            if (Date.now() - this.lastArchiveFlush >= 15_000) {
                this.flushArchive();
            } else {
                if (this.archiveTimer !== null) clearTimeout(this.archiveTimer);
                this.archiveTimer = setTimeout(() => this.flushArchive(), 750);
            }
        }

        // Increment ephemeral sequence
        this.ephemeralState.eventSequence++;

        const attentionChanged = previousAttention !== null && previousAttention !== JSON.stringify([this.persistentState.state, this.persistentState.currentPrompt]);
        if (attentionChanged) {
            // A prompt can arrive or clear without a new Flow event.
            const flow = this.persistentState.lastFlow;
            if (flow?.waiting && wasInferredPermission !== this.isInferredPermission()) {
                postBroadcastEvents.push(this.resumedFlow() ?? flow);
            }
            this.persistentState.promptRevision = (this.persistentState.promptRevision || 0) + 1;
            persistentChanged = true;
        }
        let pageAdvanced = false;
        let attentionClearedNow = false;
        if (this.hasPendingAttention()) {
            const previousId = this.persistentState.notificationId;
            const previousKind = this.persistentState.notificationKind;
            const identity = this.updateNotificationIdentity();
            if (identity.changed) persistentChanged = true;
            pageAdvanced = identity.pageAdvanced;
            if (this.persistentState.resolutionPushPending) {
                this.persistentState.resolutionPushPending = false;
                persistentChanged = true;
            }
            if (attentionChanged || attentionTurnChanged) {
                newQuestion = this.recordQuestionPage(Math.floor(Date.now() / 1000));
                if (newQuestion) persistentChanged = true;
            }
            if (this.sessionInfo && this.persistentState.state === 'question'
                && (previousKind !== 'question' || previousId !== this.persistentState.notificationId)) {
                const { id, group_id, device_name } = this.sessionInfo;
                const list = this.env.SESSION_LIST.get(this.env.SESSION_LIST.idFromName('global'));
                this.state.waitUntil(list.fetch('https://internal/notify', {
                    method: 'POST', body: JSON.stringify({ type: 'question', session: { id, group_id, device_name } }),
                }).then(() => {}));
            }
            if (pageAdvanced) {
                this.notifySessionListAttention('prompt_updated', {
                    prompt_revision: this.persistentState.promptRevision || 0,
                    notification_id: this.persistentState.notificationId,
                    prompt_page: this.promptPageKey(),
                });
            }
        } else if (hadPendingAttention || (attentionChanged && this.persistentState.resolutionPushPending)) {
            this.persistentState.notificationLapsed = true;
            this.persistentState.resolutionPushPending = false;
            attentionClearedNow = true;
            persistentChanged = true;
            this.notifySessionListAttention('attention_cleared', {
                resolved_revision: this.persistentState.promptRevision || 0,
            });
        }
        // Only persist to storage on meaningful state changes
        // This is the key optimization: screen/scrollback updates (high frequency)
        // no longer trigger storage writes
        if (persistentChanged) {
            await this.state.storage.put('persistentState', this.persistentState);
        }

        // Broadcast to all dashboard viewers (still immediate for real-time feel)
        if (((attentionChanged || attentionTurnChanged) && (hadPendingAttention || this.hasPendingAttention())) || attentionClearedNow) {
            const excludeMobileId = (pageAdvanced || attentionClearedNow) ? this.recentAnswererMobileId() : undefined;
            this.notifyMobileAttention(excludeMobileId);
        }
        if (!suppressBroadcast) {
            if (event.type === 'state') event = { ...event, state: this.visibleState() };
            if (event.type === 'flow') event = this.resumedFlow() ?? event;
            this.broadcast(event.type === 'stats' ? this.withQuestionTime(event) : event);
        }
        if (newQuestion) {
            const stats = this.latestStats();
            if (stats) this.broadcast(stats);
            this.statsUpdateQueue = this.statsUpdateQueue.then(() => this.persistQuestionTime());
            await this.statsUpdateQueue;
        }
        for (const followupEvent of postBroadcastEvents) {
            this.broadcast(followupEvent);
        }

        // Notify SessionListDO of activity (throttled to every 10s)
        // This keeps sessions alive during deploys via the grace period
        if (this.sessionInfo && this.shouldUpdateLastSeen()) {
            this.notifySessionLastSeen();
        }

        // Update D1 last_seen_at for zombie detection (throttled to every 60s)
        if (this.sessionInfo && this.shouldUpdateD1LastSeen()) {
            this.updateD1LastSeen();
        }
    }

    /**
     * Handle a hibernatable WebSocket connection from a mobile/web viewer.
     */
    private handleViewerWebSocket(request: Request): Response {
        if (request.headers.get('Upgrade')?.toLowerCase() !== 'websocket') {
            return new Response('Expected WebSocket', { status: 426 });
        }

        const pair = new WebSocketPair();
        const [client, server] = [pair[0], pair[1]];
        this.state.acceptWebSocket(server, ['viewer']);

        try {
            this.sendCurrentState(server);
        } catch (error) {
            console.error('Error sending initial viewer state:', error);
            server.close(1011, 'Initial state failed');
        }

        return new Response(null, { status: 101, webSocket: client });
    }

    /**
     * Send current state to a newly connected viewer.
     */
    private sendCurrentState(viewer: WebSocket): void {
        // Send desktop connection status first
        // This allows dashboard to immediately remove cards for disconnected sessions
        const desktopStatusEvent: SessionEvent = {
            type: 'desktop_status',
            connected: this.desktopWs !== null,
            timestamp: Date.now(),
        };
        this.sendViewerEvent(viewer, desktopStatusEvent);

        // If desktop is disconnected, no need to send other state
        if (!this.desktopWs) {
            return;
        }

        // Send the small current screen before the potentially large history.
        // Note: This is ephemeral state - may be empty after DO hibernation
        if (this.ephemeralState.lastScreen !== null) {
            const screenEvent: SessionEvent = {
                type: 'screen',
                content: this.ephemeralState.lastScreen,
            };
            this.sendViewerEvent(viewer, screenEvent);
        } else {
            // An idle desktop will not send an unchanged screen on its own.
            // Recover immediately on connect; viewer heartbeats retry if needed.
            this.notifyDesktopViewerStatus(true);
        }

        if (this.ephemeralState.scrollbackContent) {
            this.sendViewerEvent(viewer, {
                type: 'scrollback_history',
                content: this.ephemeralState.scrollbackContent,
            });
        }

        // Send current state (persistent)
        const stateEvent: SessionEvent = {
            type: 'state',
            state: this.visibleState(),
            timestamp: Date.now(),
        };
        this.sendViewerEvent(viewer, stateEvent);

        // Send current title if available (persistent)
        const currentTitle = this.normalizedTitle(this.persistentState.lastTitle);
        if (currentTitle) {
            const titleEvent: SessionEvent = {
                type: 'title',
                title: currentTitle,
            };
            this.sendViewerEvent(viewer, titleEvent);
        }

        // Send title history if available (persistent)
        const currentTitleHistory = this.normalizedTitleHistory(this.persistentState.lastTitleHistory);
        if (currentTitleHistory && currentTitleHistory.length > 0) {
            const titleHistoryEvent: SessionEvent = {
                type: 'title_history',
                history: currentTitleHistory,
                timestamps: this.titleTimestampsFor(currentTitleHistory),
            };
            this.sendViewerEvent(viewer, titleHistoryEvent);
        }

        // Send AI-generated topline history if available, or hydrate once from D1.
        if (this.persistentState.lastToplineHistory && this.persistentState.lastToplineHistory.length > 0) {
            const toplineHistoryEvent: ToplineHistoryEvent = {
                type: 'topline_history',
                history: this.persistentState.lastToplineHistory,
            };
            this.sendViewerEvent(viewer, toplineHistoryEvent);
        } else if (this.persistentState.lastToplineHistory === undefined && (this.persistentState.sessionId || this.sessionInfo?.id)) {
            this.state.waitUntil(this.hydrateToplineHistory(false));
        }

        // Send the latest recap (and its full history) so a freshly-loaded
        // dashboard tab paints the recap card without waiting for the next turn.
        if (this.persistentState.lastRecap) {
            this.sendViewerEvent(viewer, this.persistentState.lastRecap as SessionEvent);
        }
        if (this.persistentState.lastRecapHistory && this.persistentState.lastRecapHistory.length > 0) {
            const historyEvent = {
                type: 'recap_history' as const,
                history: this.persistentState.lastRecapHistory,
            };
            this.sendViewerEvent(viewer, historyEvent as SessionEvent);
        }
        if (this.persistentState.lastSlackThreads && this.persistentState.lastSlackThreads.length > 0) {
            const slackThreadsEvent = {
                type: 'slack_threads' as const,
                threads: this.persistentState.lastSlackThreads,
            };
            this.sendViewerEvent(viewer, slackThreadsEvent as SessionEvent);
        }
        if (this.persistentState.lastPrs && this.persistentState.lastPrs.length > 0) {
            const prsEvent = {
                type: 'prs' as const,
                prs: this.persistentState.lastPrs,
            };
            this.sendViewerEvent(viewer, prsEvent as SessionEvent);
        }
        if (this.persistentState.lastCommitHistory && this.persistentState.lastCommitHistory.length > 0) {
            const historyEvent = {
                type: 'commit_history' as const,
                history: this.persistentState.lastCommitHistory,
            };
            this.sendViewerEvent(viewer, historyEvent as SessionEvent);
        }

        // Send git state if available (ephemeral)
        if (this.ephemeralState.lastGit) {
            this.sendViewerEvent(viewer, this.ephemeralState.lastGit);
        }

        // Send changes state if available (ephemeral)
        if (this.ephemeralState.lastChanges) {
            this.sendViewerEvent(viewer, this.ephemeralState.lastChanges);
        }

        // Send stats if available (ephemeral - cached from last desktop push)
        const stats = this.latestStats();
        if (stats) {
            this.sendViewerEvent(viewer, stats);
        }

        const flow = this.visibleFlow();
        if (flow) this.sendViewerEvent(viewer, flow);

        // Never replay a consumed prompt while the desktop is still repainting.
        if (this.persistentState.currentPrompt && this.hasPendingAttention()) {
            const promptEvent: SessionEvent = {
                type: 'prompt',
                prompt: this.persistentState.currentPrompt,
            };
            this.sendViewerEvent(viewer, promptEvent);
        }
    }

    /**
     * Send one event to a dashboard viewer.
     */
    private sendViewerEvent(viewer: WebSocket, event: SessionEvent): void {
        viewer.send(JSON.stringify(event));
    }

    /**
     * Broadcast an event to all hibernatable viewer WebSockets.
     */
    private broadcast(event: SessionEvent): void {
        const data = JSON.stringify(event);
        for (const viewer of this.state.getWebSockets('viewer')) {
            try {
                viewer.send(data);
            } catch {
                // The runtime removes closed sockets from getWebSockets().
            }
        }
    }

    /**
     * Broadcast desktop connection status to dashboard viewers.
     */
    private broadcastDesktopStatus(connected: boolean): void {
        const event: SessionEvent = {
            type: 'desktop_status',
            connected,
            timestamp: Date.now(),
        };
        this.broadcast(event);
    }

    private questionPage(): number | null {
        const { state, currentPrompt: prompt } = this.persistentState;
        if (!prompt) return state === 'question' ? 0 : null;
        if (prompt.prompt_type !== 'question' || prompt.review || prompt.ui === 'codex_confirm') return null;
        const page = prompt.current_question ?? 0;
        return Number.isInteger(page) && page >= 0 && page < prompt.questions.length ? page : null;
    }

    private recordQuestionPage(at: number): boolean {
        const page = this.questionPage();
        const { notificationId: requestId, questionClock: previous } = this.persistentState;
        if (page === null || !requestId) return false;
        const pages = previous?.requestId === requestId ? previous.pages : [];
        if (pages.includes(page)) return false;
        this.persistentState.questionClock = { requestId, pages: [...pages, page], at };
        return true;
    }

    private withQuestionTime(stats: StatsEvent): StatsEvent {
        const at = this.persistentState.questionClock?.at ?? 0;
        return at > (stats.completions_changed_at ?? 0) ? { ...stats, completions_changed_at: at } : stats;
    }

    private latestStats(): StatsEvent | null {
        const stats = this.ephemeralState.lastStats ?? this.archive.getJson<StatsEvent>('lastStats');
        return stats && this.withQuestionTime(stats);
    }

    private async persistQuestionTime(): Promise<void> {
        const { sessionId, questionClock } = this.persistentState;
        if (!sessionId || !questionClock?.at || this.lastD1QuestionTime === questionClock.at) return;
        try {
            await this.env.DB.prepare(`
                UPDATE sessions SET completions_changed_at = ?
                WHERE id = ? AND COALESCE(completions_changed_at, 0) < ?
            `).bind(questionClock.at, sessionId, questionClock.at).run();
            this.lastD1QuestionTime = questionClock.at;
            this.notifySessionRecencyUpdate(questionClock.at);
        } catch (error) {
            // The durable clock is retained. Retry on the next desktop stats update.
            console.error('Failed to persist question recency', error);
        }
    }

    private isInferredPermission(): boolean {
        // Older desktops infer a permission from the cancel shortcut in a
        // running Antigravity footer or quoted Codex output. Both assistants
        // send a structured prompt for real confirmations, sometimes just
        // after the state event.
        const platform = this.sessionInfo?.platform;
        return (platform === 'antigravity' || platform === 'codex')
            && this.persistentState.state === 'permission' && !this.persistentState.currentPrompt;
    }

    private visibleState(): SessionState {
        return this.isInferredPermission() ? 'thinking' : this.persistentState.state;
    }

    private visibleFlow(): FlowEvent | null {
        return this.resumedFlow() ?? this.persistentState.lastFlow ?? null;
    }

    private resumedFlow(): FlowEvent | null {
        const flow = this.persistentState.lastFlow;
        if (!flow?.scene || !flow.waiting || !this.isInferredPermission()) return null;
        // A permission freezes motion and caps the level at 2. Restore the
        // desktop's default working floor, keeping the original for a real prompt.
        return { ...flow, waiting: false, level: Math.max(3, flow.level) };
    }

    private hasPendingAttention(): boolean {
        return ['question', 'permission'].includes(this.visibleState())
            && (this.persistentState.currentPrompt !== null || !this.persistentState.unstructuredAttentionBlocked)
            && this.persistentState.answeredRevision !== (this.persistentState.promptRevision || 0);
    }

    private promptPageKey(): string | null {
        const prompt = this.persistentState.currentPrompt;
        if (!prompt) return null;
        if (prompt.prompt_type === 'question') {
            return prompt.review ? 'review' : `q:${prompt.current_question ?? 0}`;
        }
        return prompt.prompt_type;
    }

    private recentAnswererMobileId(): string | undefined {
        if (!this.lastAnsweredBy) return undefined;
        if (Date.now() - this.lastAnsweredBy.at > 5_000) {
            this.lastAnsweredBy = null;
            return undefined;
        }
        return this.lastAnsweredBy.mobileId;
    }

    private isIntermediatePromptAction(steps?: KeyStep[], key?: string): boolean {
        const prompt = this.persistentState.currentPrompt;
        if (!prompt || prompt.prompt_type !== 'question') return false;
        if (key === 'escape') return false;
        if (steps?.length === 1 && steps[0].type === 'key' && steps[0].key === 'escape') return false;
        const hasEnter = key === 'enter' || steps?.some(s => s.type === 'key' && s.key === 'enter') === true;
        const hasNav = steps?.some(s => s.type === 'key' && ['left', 'right', 'shift_left', 'shift_right'].includes(s.key)) === true;
        if (prompt.review) {
            return hasNav && !hasEnter;
        }
        const total = prompt.questions.length;
        const index = prompt.current_question ?? 0;
        const current = prompt.questions[index];
        if (current?.multi_select && !hasEnter && !(hasNav && index + 1 >= total)) return true;
        if (total > 1 && index + 1 < total) return true;
        const ui = prompt.ui || '';
        if (total > 1 && (ui === '' || ui === 'claude' || ui.startsWith('opencode'))) return true;
        return false;
    }

    /** Answer revisions track every edit; notification identity tracks the question itself. */
    private updateNotificationIdentity(): { changed: boolean; pageAdvanced: boolean } {
        const prompt = this.persistentState.currentPrompt;
        const signature = prompt ? JSON.stringify(prompt.prompt_type === 'question'
            ? { prompt_type: prompt.prompt_type, questions: prompt.questions }
            : prompt.prompt_type === 'permission'
                ? { prompt_type: prompt.prompt_type, tool_name: prompt.tool_name, tool_input: prompt.tool_input, options: prompt.options }
                : prompt) : undefined;
        const turn = this.persistentState.attentionPromptCount || 0;
        const kind = this.persistentState.state;
        const wasLapsed = this.persistentState.notificationLapsed === true;
        const previousPage = this.persistentState.notificationPage;
        const nextPage = this.promptPageKey() ?? undefined;
        // Desktops can report a question dialog as a permission request until its
        // hook arrives. While a request is open and has no content yet, a change of
        // kind is the same request.
        const sameOpenRequest = this.persistentState.notificationPrompt === undefined
            && !wasLapsed;
        // Once an unstructured request closes or is answered, a later request in
        // the same turn (even of the same kind) needs a new notification ID.
        const fresh = !this.persistentState.notificationId || turn !== this.persistentState.notificationTurn
            || (kind !== this.persistentState.notificationKind && !sameOpenRequest)
            || (wasLapsed
                && (this.persistentState.notificationPrompt === undefined || signature === undefined))
            || (signature !== undefined && this.persistentState.notificationPrompt !== undefined
                && signature !== this.persistentState.notificationPrompt);
        let pageAdvanced = false;
        let changed = fresh || (signature !== undefined && signature !== this.persistentState.notificationPrompt)
            || wasLapsed;
        if (fresh) {
            this.persistentState.notificationId = crypto.randomUUID();
            this.persistentState.notificationPrompt = undefined;
            this.persistentState.notificationPage = nextPage;
            this.persistentState.notificationPageSeq = 0;
            this.persistentState.notificationPagesSeen = nextPage ? [nextPage] : [];
        } else if (nextPage) {
            const seen = this.persistentState.notificationPagesSeen ?? (previousPage ? [previousPage] : []);
            if (previousPage && nextPage !== previousPage) {
                const isTransientRepaint = wasLapsed && !this.persistentState.resolutionPushPending && seen.includes(nextPage);
                if (!isTransientRepaint) {
                    this.persistentState.notificationPageSeq = (this.persistentState.notificationPageSeq || 0) + 1;
                    pageAdvanced = true;
                    changed = true;
                }
            }
            if (this.persistentState.notificationPage !== nextPage) {
                this.persistentState.notificationPage = nextPage;
                changed = true;
            }
            if (!seen.includes(nextPage)) {
                this.persistentState.notificationPagesSeen = [...seen, nextPage];
                changed = true;
            }
        }
        if (signature !== undefined) this.persistentState.notificationPrompt = signature;
        this.persistentState.notificationTurn = turn;
        this.persistentState.notificationKind = kind;
        this.persistentState.notificationLapsed = false;
        return { changed, pageAdvanced };
    }

    private notifySessionListAttention(type: 'attention_cleared' | 'prompt_updated', extra: Record<string, unknown>): void {
        if (!this.sessionInfo) return;
        const { id, group_id, device_name } = this.sessionInfo;
        const list = this.env.SESSION_LIST.get(this.env.SESSION_LIST.idFromName('global'));
        this.state.waitUntil(list.fetch('https://internal/notify', {
            method: 'POST',
            body: JSON.stringify({ type, session: { id, group_id, device_name, ...extra } }),
            headers: { 'Content-Type': 'application/json' },
        }).then(() => {}).catch(() => {}));
    }

    private notifyMobileAttention(excludeMobileId?: string): void {
        if (!this.sessionInfo?.group_id) return;
        this.state.waitUntil(notifyMobilePrompt(this.env, this.sessionInfo.group_id, this.sessionInfo.id, excludeMobileId)
            .catch(error => console.error('Mobile notification failed:', error)));
    }

    private checkPromptRevision(revision: number | undefined): Response | null {
        if (revision === undefined) return null;
        if (Number.isSafeInteger(revision) && revision === (this.persistentState.promptRevision || 0)
            && this.hasPendingAttention()) return null;
        return new Response(JSON.stringify({ error: 'This question has changed or was already answered.' }),
            { status: 409, headers: { 'Content-Type': 'application/json' } });
    }

    private async consumePromptRevision(
        revision: number | undefined,
        options?: { excludeMobileId?: string; intermediate?: boolean },
    ): Promise<void> {
        if (revision === undefined) return;
        const excludeMobileId = options?.excludeMobileId;
        const intermediate = options?.intermediate === true;
        if (excludeMobileId) {
            this.lastAnsweredBy = { mobileId: excludeMobileId, at: Date.now() };
        }
        // Reserve synchronously before yielding so simultaneous phone replies
        // cannot both reach the terminal. A changed prompt opens a new revision.
        this.persistentState.answeredRevision = revision;
        this.persistentState.unstructuredAttentionBlocked = true;
        this.persistentState.notificationLapsed = true;
        this.persistentState.resolutionPushPending = intermediate;
        // Connected phones must resolve their panels even if the desktop takes
        // time to repaint. On final answers, clear notifications on other devices immediately.
        this.broadcast({ type: 'prompt', prompt: null });
        await this.state.storage.put('persistentState', this.persistentState);
        if (!intermediate) {
            this.notifySessionListAttention('attention_cleared', { resolved_revision: revision });
            this.notifyMobileAttention(excludeMobileId);
        }
    }

    private async handleCompletionPreference(request: Request): Promise<Response> {
        const mobileId = request.headers.get('X-Mobile-Id');
        if (!mobileId) return Response.json({ error: 'Missing phone' }, { status: 400 });
        const state = this.persistentState;
        if (request.method === 'POST') {
            const body = await request.json<{ mode?: unknown }>().catch(() => null);
            const mode = body?.mode;
            if (mode !== 'all' && mode !== 'phone' && mode !== 'off') {
                return Response.json({ error: 'Invalid completion setting' }, { status: 400 });
            }
            if (mode === 'phone') delete state.completionModes?.[mobileId];
            else state.completionModes = { ...state.completionModes, [mobileId]: mode };
            // Allow watching a turn already in progress during an app upgrade.
            if (mode === 'all' && isWorkingState(this.visibleState()) && !state.completionTurn) {
                this.startCompletionTurn();
            }
            await this.state.storage.put('persistentState', state);
        }
        return Response.json({ mode: state.completionModes?.[mobileId] ?? 'phone' });
    }

    private startCompletionTurn(): void {
        const pending = this.persistentState.pendingPhonePrompt;
        this.persistentState.pendingPhonePrompt = undefined;
        // Don't attach an abandoned send to an unrelated desktop prompt later.
        const mobileId = pending && Date.now() - pending.sentAt < 120_000 ? pending.mobileId : undefined;
        const priorTasks = this.sessionInfo?.platform === 'antigravity' ? this.currentTasks() : undefined;
        this.persistentState.completionTurn = { id: crypto.randomUUID(), mobileId, priorTasks };
    }

    private currentTasks(): AntigravityTasks {
        return antigravityTasks(this.ephemeralState.lastScreen ?? this.archive.getJson<string>('lastScreen'));
    }

    private scheduleCompletionCheck(): void {
        const turn = this.persistentState.completionTurn;
        if (!turn) return;
        // A turn already in progress at deployment has no saved starting panel.
        turn.priorTasks ??= this.currentTasks();
        turn.checkAt = Date.now() + ANTIGRAVITY_SETTLE_MS;
        this.state.waitUntil(this.state.storage.setAlarm(turn.checkAt));
    }

    private completionRecipients(): string[] {
        const turn = this.persistentState.completionTurn;
        if (!turn) return [];
        const modes = this.persistentState.completionModes ?? {};
        const recipients = Object.keys(modes).filter(id => modes[id] === 'all');
        if (turn.mobileId && !modes[turn.mobileId]) recipients.push(turn.mobileId);
        return recipients;
    }

    private finishCompletion(): void {
        const turn = this.persistentState.completionTurn;
        if (!turn) return;
        const recipients = this.completionRecipients();
        this.persistentState.completionTurn = undefined;
        if (recipients.length) {
            this.persistentState.completionAlert = { id: turn.id, recipients };
            this.notifyCompletion(turn.id, recipients);
        }
    }

    private clearCompletion({ viewing = false } = {}): void {
        const turn = this.persistentState.completionTurn;
        // Viewing a progress report must not cancel the phone's eventual completion.
        if (this.persistentState.state === 'complete' && turn
            && !(viewing && turn.priorTasks && stillWorking(turn.priorTasks, this.currentTasks()))) {
            this.persistentState.completionTurn = undefined;
            this.state.waitUntil(this.state.storage.put('persistentState', this.persistentState));
        }
        const alert = this.persistentState.completionAlert;
        if (!alert) return;
        this.persistentState.completionAlert = undefined;
        this.state.waitUntil(this.state.storage.put('persistentState', this.persistentState));
        this.notifyCompletion(alert.id, alert.recipients, true);
    }

    private notifyCompletion(turnId: string, recipients: string[], dismiss = false): void {
        const group = this.sessionInfo?.group_id, session = this.sessionInfo?.id;
        if (!group || !session) return;
        const title = this.normalizedTitle(this.persistentState.lastTitle);
        // Don't let a fast first keystroke put the dismissal ahead of its alert.
        this.completionDelivery = this.completionDelivery.then(() =>
            notifyMobileCompletion(this.env, group, session, turnId, recipients, title, dismiss))
            .catch(error => console.error('Completion notification failed:', error));
        this.state.waitUntil(this.completionDelivery);
    }

    /** Handle answer from mobile, forward to desktop. */
    private async handleAnswer(request: Request): Promise<Response> {
        if (request.method !== 'POST') {
            return new Response('Method not allowed', { status: 405 });
        }

        let body: { text: string; expected_prompt_revision?: number; phone_prompt?: boolean };
        try {
            body = await request.json();
        } catch {
            return new Response(
                JSON.stringify({ error: 'Invalid JSON', code: 'INVALID_JSON' }),
                { status: 400, headers: { 'Content-Type': 'application/json' } }
            );
        }

        const stalePrompt = this.checkPromptRevision(body.expected_prompt_revision);
        if (stalePrompt) return stalePrompt;

        if (typeof body.text !== 'string' || !body.text) {
            return new Response(
                JSON.stringify({ error: 'Missing text', code: 'MISSING_TEXT' }),
                { status: 400, headers: { 'Content-Type': 'application/json' } }
            );
        }

        if (!this.desktopWs) {
            return new Response(
                JSON.stringify({ error: 'Desktop not connected', code: 'DESKTOP_OFFLINE' }),
                { status: 503, headers: { 'Content-Type': 'application/json' } }
            );
        }

        const message: CloudToDesktopMessage = {
            type: 'answer',
            text: body.text,
        };

        try {
            const excludeMobileId = request.headers.get('X-Answer-Mobile-Id') || undefined;
            const intermediate = this.isIntermediatePromptAction();
            this.sendToDesktop(message);
            if (body.phone_prompt === true && excludeMobileId && body.expected_prompt_revision === undefined
                && !this.hasPendingAttention() && !/^\s*\/[\w-]+(?:\s|$)/.test(body.text)) {
                this.persistentState.pendingPhonePrompt = { mobileId: excludeMobileId, sentAt: Date.now() };
                await this.state.storage.put('persistentState', this.persistentState);
            }
            await this.consumePromptRevision(body.expected_prompt_revision, { excludeMobileId, intermediate });
        } catch (error) {
            console.error('Error sending to desktop:', error);
            return new Response(
                JSON.stringify({ error: 'Failed to send', code: 'SEND_FAILED' }),
                { status: 500, headers: { 'Content-Type': 'application/json' } }
            );
        }

        return new Response(
            JSON.stringify({ ok: true }),
            { headers: { 'Content-Type': 'application/json' } }
        );
    }

    /**
     * Handle key command from dashboard, forward to desktop
     * Used for mode switching via Shift+Tab
     */
    private async handleKey(request: Request): Promise<Response> {
        if (request.method !== 'POST') {
            return new Response('Method not allowed', { status: 405 });
        }

        let body: { key: string; expected_prompt_revision?: number };
        try {
            body = await request.json();
        } catch {
            return new Response(
                JSON.stringify({ error: 'Invalid JSON', code: 'INVALID_JSON' }),
                { status: 400, headers: { 'Content-Type': 'application/json' } }
            );
        }

        const stalePrompt = this.checkPromptRevision(body.expected_prompt_revision);
        if (stalePrompt) return stalePrompt;

        if (!body.key) {
            return new Response(
                JSON.stringify({ error: 'Missing key', code: 'MISSING_KEY' }),
                { status: 400, headers: { 'Content-Type': 'application/json' } }
            );
        }

        if (!this.desktopWs) {
            return new Response(
                JSON.stringify({ error: 'Desktop not connected', code: 'DESKTOP_OFFLINE' }),
                { status: 503, headers: { 'Content-Type': 'application/json' } }
            );
        }

        const message = desktopKeyMessage(body.key);

        try {
            const excludeMobileId = request.headers.get('X-Answer-Mobile-Id') || undefined;
            const intermediate = this.isIntermediatePromptAction(undefined, body.key);
            this.sendToDesktop(message);
            await this.consumePromptRevision(body.expected_prompt_revision, { excludeMobileId, intermediate });
        } catch (error) {
            console.error('Error sending key to desktop:', error);
            return new Response(
                JSON.stringify({ error: 'Failed to send', code: 'SEND_FAILED' }),
                { status: 500, headers: { 'Content-Type': 'application/json' } }
            );
        }

        return new Response(
            JSON.stringify({ ok: true }),
            { headers: { 'Content-Type': 'application/json' } }
        );
    }

    /**
     * Handle key sequence from dashboard, forward to desktop
     * Used for Tab instructions (navigate + tab + type + enter)
     */
    private async handleKeySequence(request: Request): Promise<Response> {
        if (request.method !== 'POST') {
            return new Response('Method not allowed', { status: 405 });
        }

        let body: { steps: KeyStep[]; expected_prompt_revision?: number };
        try {
            body = await request.json();
        } catch {
            return new Response(
                JSON.stringify({ error: 'Invalid JSON', code: 'INVALID_JSON' }),
                { status: 400, headers: { 'Content-Type': 'application/json' } }
            );
        }

        const stalePrompt = this.checkPromptRevision(body.expected_prompt_revision);
        if (stalePrompt) return stalePrompt;

        if (!body.steps || !Array.isArray(body.steps) || body.steps.length === 0) {
            return new Response(
                JSON.stringify({ error: 'Missing or empty steps', code: 'MISSING_STEPS' }),
                { status: 400, headers: { 'Content-Type': 'application/json' } }
            );
        }

        if (!this.desktopWs) {
            return new Response(
                JSON.stringify({ error: 'Desktop not connected', code: 'DESKTOP_OFFLINE' }),
                { status: 503, headers: { 'Content-Type': 'application/json' } }
            );
        }

        const message: CloudToDesktopMessage = {
            type: 'key_sequence',
            steps: expandKeySequenceSteps(body.steps),
        };

        try {
            const excludeMobileId = request.headers.get('X-Answer-Mobile-Id') || undefined;
            const intermediate = this.isIntermediatePromptAction(body.steps);
            this.sendToDesktop(message);
            await this.consumePromptRevision(body.expected_prompt_revision, { excludeMobileId, intermediate });
        } catch (error) {
            console.error('Error sending key sequence to desktop:', error);
            return new Response(
                JSON.stringify({ error: 'Failed to send', code: 'SEND_FAILED' }),
                { status: 500, headers: { 'Content-Type': 'application/json' } }
            );
        }

        return new Response(
            JSON.stringify({ ok: true }),
            { headers: { 'Content-Type': 'application/json' } }
        );
    }

    /**
     * Handle spawn request from dashboard, forward to desktop
     * Desktop will open a new terminal window with crabigator
     */
    private async handleSpawn(request: Request): Promise<Response> {
        if (request.method !== 'POST') {
            return new Response('Method not allowed', { status: 405 });
        }

        let body: { cwd: string; platform?: string };
        try {
            body = await request.json();
        } catch {
            return new Response(
                JSON.stringify({ error: 'Invalid JSON', code: 'INVALID_JSON' }),
                { status: 400, headers: { 'Content-Type': 'application/json' } }
            );
        }

        if (!body.cwd) {
            return new Response(
                JSON.stringify({ error: 'Missing cwd', code: 'MISSING_CWD' }),
                { status: 400, headers: { 'Content-Type': 'application/json' } }
            );
        }

        if (!this.desktopWs) {
            return new Response(
                JSON.stringify({ error: 'Desktop not connected', code: 'DESKTOP_OFFLINE' }),
                { status: 503, headers: { 'Content-Type': 'application/json' } }
            );
        }

        // Match sessions.started_at on the server clock, even when the phone's
        // last roster is stale or the new desktop connects before this reply.
        const requestedAt = Math.floor(Date.now() / 1000);
        const message: CloudToDesktopMessage = {
            type: 'spawn',
            cwd: body.cwd,
            ...(body.platform ? { platform: body.platform } : {}),
        };

        try {
            this.sendToDesktop(message);
        } catch (error) {
            console.error('Error sending spawn to desktop:', error);
            return new Response(
                JSON.stringify({ error: 'Failed to send', code: 'SEND_FAILED' }),
                { status: 500, headers: { 'Content-Type': 'application/json' } }
            );
        }

        return new Response(
            JSON.stringify({ ok: true, requested_at: requestedAt }),
            { headers: { 'Content-Type': 'application/json' } }
        );
    }

    /**
     * Save draft input text (for persistence across deploys)
     */
    private async handleSaveDraft(request: Request): Promise<Response> {
        try {
            const body = await request.json() as { text?: string };
            const text = body.text || '';
            if (text) this.clearCompletion();
            await this.state.storage.put('draft', text);
            return new Response(JSON.stringify({ ok: true }), {
                headers: { 'Content-Type': 'application/json' }
            });
        } catch {
            return new Response(JSON.stringify({ error: 'Invalid request' }), {
                status: 400,
                headers: { 'Content-Type': 'application/json' }
            });
        }
    }

    /**
     * Get draft input text
     */
    private async handleGetDraft(): Promise<Response> {
        const text = await this.state.storage.get<string>('draft') || '';
        return new Response(JSON.stringify({ text }), {
            headers: { 'Content-Type': 'application/json' }
        });
    }

    private flushArchive(): void {
        if (this.archiveTimer !== null) clearTimeout(this.archiveTimer);
        this.archiveTimer = null;
        this.lastArchiveFlush = Date.now();
        for (const field of this.archiveDirty) {
            this.archive.set(field, JSON.stringify(this.ephemeralState[field]));
        }
        this.archiveDirty.clear();
    }

    private normalizedTitle(title: string | null | undefined): string | null {
        const cleaned = cleanSessionTitle(title, this.sessionInfo?.platform);
        return cleaned || null;
    }

    private normalizedTitleHistory(history: string[] | null | undefined): string[] | null {
        if (!history) return null;
        const { history: cleaned } = cleanTitleHistory(history, this.sessionInfo?.platform);
        return cleaned.length > 0 ? cleaned : null;
    }

    private titleTimestampsFor(history: string[] | null | undefined): number[] {
        if (!history?.length) return [];
        const map = this.persistentState.lastTitleTimestamps || {};
        return history.map(title => map[title] || 0);
    }

    private async hydrateToplineHistory(notifyDesktop: boolean, sessionIdOverride?: string): Promise<boolean> {
        const sessionId = sessionIdOverride || this.persistentState.sessionId || this.sessionInfo?.id;
        if (!sessionId || this.persistentState.lastToplineHistory !== undefined) return false;
        const rows = await loadToplineHistory(this.env, sessionId, 50);
        if (this.persistentState.lastToplineHistory !== undefined) return false;
        this.persistentState.lastToplineHistory = rows;
        if (!rows.length) return false;
        await this.state.storage.put('persistentState', this.persistentState);
        const event: ToplineHistoryEvent = { type: 'topline_history', history: rows };
        this.broadcast(event);
        if (notifyDesktop && this.liveDesktopSocket()) {
            try {
                this.sendToDesktop(event);
            } catch {
                // Ignore if desktop closed mid-replay.
            }
        }
        return true;
    }

    private async handleToplineUpdate(request: Request): Promise<Response> {
        if (request.method !== 'POST') {
            return new Response('Method not allowed', { status: 405 });
        }
        let body: Partial<ToplineHistoryEntry> & { session_id?: string };
        try {
            body = await request.json();
        } catch {
            return new Response('Invalid JSON', { status: 400 });
        }
        const text = typeof body.text === 'string' ? body.text.trim() : '';
        if (!text) return new Response('Missing text', { status: 400 });
        const kind = body.kind === 'ask' || body.kind === 'ready' || body.kind === 'working' || body.kind === 'done'
            ? body.kind
            : 'done';
        const entry: ToplineHistoryEntry = {
            text,
            kind,
            needs_you: Boolean(body.needs_you),
            updated_at: typeof body.updated_at === 'number' && Number.isFinite(body.updated_at) && body.updated_at > 0
                ? Math.floor(body.updated_at)
                : Math.floor(Date.now() / 1000),
        };
        const sessionId = body.session_id || this.persistentState.sessionId || this.sessionInfo?.id;
        let hydrated = false;
        if (this.persistentState.lastToplineHistory === undefined && sessionId) {
            const loaded = await loadToplineHistory(this.env, sessionId, 50);
            this.persistentState.lastToplineHistory = loaded;
            hydrated = loaded.length > 0;
        }
        const history = [...(this.persistentState.lastToplineHistory || [])];
        const last = history[history.length - 1];
        const sameAsLast = last && last.text.trim().toLowerCase() === text.toLowerCase();
        if (!sameAsLast) {
            history.push(entry);
        }
        const trimmed = history.slice(-50);
        if (sameAsLast && !hydrated) {
            return Response.json({ ok: true, count: trimmed.length });
        }
        this.persistentState.lastToplineHistory = trimmed;
        await this.state.storage.put('persistentState', this.persistentState);
        const event: ToplineHistoryEvent = { type: 'topline_history', history: trimmed };
        this.broadcast(event);
        if (this.liveDesktopSocket()) {
            try {
                this.sendToDesktop(event);
            } catch {
                // Desktop reconnect replays stored topline history.
            }
        }
        return Response.json({ ok: true, count: trimmed.length });
    }

    // Explicit read model. Drafts, input controls, prompts, device and account
    // credentials have no representation on the public channel.
    private async sharedView(url: URL): Promise<Response> {
        if (this.desktopWs && Date.now() - this.lastViewerActivity >= 4000) this.handleViewerActive();
        if (this.persistentState.lastToplineHistory === undefined && (this.persistentState.sessionId || this.sessionInfo?.id)) {
            await this.hydrateToplineHistory(false);
        }
        const saved = this.persistentState;
        const live = this.ephemeralState;
        const cached = <K extends 'lastScreen' | 'lastGit' | 'lastChanges'>(field: K) =>
            live[field] ?? this.archive.getJson<typeof live[K]>(field);
        const stats = this.latestStats();
        const history = this.archive.page(url.searchParams.get('generation'), Number(url.searchParams.get('cursor')));
        const title = this.normalizedTitle(saved.lastTitle);
        const titles = this.normalizedTitleHistory(saved.lastTitleHistory);
        return Response.json({
            title, titles,
            title_timestamps: this.titleTimestampsFor(titles),
            topline_history: saved.lastToplineHistory || [],
            state: this.visibleState(),
            connected: this.liveDesktopSocket() !== null,
            screen: cached('lastScreen'), git: cached('lastGit'), changes: cached('lastChanges'),
            stats: stats && { prompts: stats.prompts, tools: stats.tools, model: stats.model,
                completions: stats.completions, thinking_seconds: stats.thinking_seconds, work_seconds: stats.work_seconds,
                session_start: stats.session_start, tool_timestamps: stats.tool_timestamps, compressions: stats.compressions,
                idle_since: stats.idle_since, prompts_changed_at: stats.prompts_changed_at,
                completions_changed_at: stats.completions_changed_at, compressions_changed_at: stats.compressions_changed_at,
                context_used: stats.context_used, context_limit: stats.context_limit },
            history,
            recap: saved.lastRecap?.latest, recaps: saved.lastRecapHistory,
            prs: saved.lastPrs, commits: saved.lastCommitHistory, flow: this.visibleFlow(),
            threads: saved.lastSlackThreads,
        }, {
            headers: {
                'X-Archive-Generation': history.generation,
                'X-Archive-Latest': String(this.archive.latest()),
            },
        });
    }

    /**
     * One JSON blob for MCP tools and other late joiners that do not want
     * a WebSocket replay of every event type.
     */
    private async handleSnapshot(): Promise<Response> {
        const draft = await this.state.storage.get<string>('draft') || '';
        const attentionPending = this.hasPendingAttention();
        const title = this.normalizedTitle(this.persistentState.lastTitle);
        const titleHistory = this.normalizedTitleHistory(this.persistentState.lastTitleHistory);
        return new Response(
            JSON.stringify({
                id: this.persistentState.sessionId || this.sessionInfo?.id || null,
                cwd: this.sessionInfo?.cwd || null,
                platform: this.sessionInfo?.platform || null,
                completion_id: this.persistentState.completionAlert?.id ?? null,
                started_at: this.sessionInfo?.started_at || null,
                conductor_command: this.persistentState.conductorCommand || null,
                desktop_connected: this.liveDesktopSocket() !== null,
                disconnected_at: this.disconnectedAt,
                state: this.visibleState(),
                title,
                title_history: titleHistory,
                title_timestamps: this.titleTimestampsFor(titleHistory),
                topline_history: this.persistentState.lastToplineHistory || [],
                prompt: attentionPending ? this.persistentState.currentPrompt : null,
                prompt_revision: this.persistentState.promptRevision || 0,
                prompt_page: this.promptPageKey(),
                prompt_page_seq: this.persistentState.notificationPageSeq || 0,
                attention_pending: attentionPending,
                notification_id: this.persistentState.notificationId || `legacy:${this.persistentState.promptRevision || 0}`,
                notification_prompt: this.persistentState.notificationPrompt || null,
                recap: this.persistentState.lastRecap,
                recap_history: this.persistentState.lastRecapHistory,
                prs: this.persistentState.lastPrs,
                slack_threads: this.persistentState.lastSlackThreads,
                pr_slack_threads: this.persistentState.lastPrSlackThreads,
                commit_history: this.persistentState.lastCommitHistory,
                git: this.ephemeralState.lastGit,
                changes: this.ephemeralState.lastChanges,
                stats: this.latestStats(),
                flow: this.visibleFlow(),
                screen: this.ephemeralState.lastScreen,
                scrollback: this.ephemeralState.scrollbackContent,
                scrollback_lines: this.ephemeralState.lastScrollbackLine,
                draft,
                hibernated_ephemeral: !this.ephemeralState.lastScreen
                    && !this.ephemeralState.scrollbackContent
                    && this.desktopWs !== null,
            }),
            { headers: { 'Content-Type': 'application/json' } },
        );
    }

    /**
     * Get current session state (for debugging)
     */
    private handleGetState(): Response {
        const attentionPending = this.hasPendingAttention();
        return new Response(
            JSON.stringify({
                state: this.visibleState(),
                scrollback_lines: this.ephemeralState.lastScrollbackLine,
                has_screen: this.ephemeralState.lastScreen !== null,
                title: this.normalizedTitle(this.persistentState.lastTitle),
                event_sequence: this.ephemeralState.eventSequence,
                prompt_revision: this.persistentState.promptRevision || 0,
                answered_prompt_revision: this.persistentState.answeredRevision ?? null,
                attention_pending: attentionPending,
                prompt: attentionPending ? this.persistentState.currentPrompt : null,
                notification_prompt: attentionPending ? (this.persistentState.notificationPrompt || null) : null,
                unstructured_attention_blocked: this.persistentState.unstructuredAttentionBlocked ?? false,
                attention_prompt_count: this.persistentState.attentionPromptCount ?? null,
                desktop_connected: this.liveDesktopSocket() !== null,
                disconnected_at: this.disconnectedAt,
                flow: this.visibleFlow(),
                viewer_websockets: this.state.getWebSockets('viewer').length,
                has_active_viewers: this.hasActiveViewers(),
            }),
            { headers: { 'Content-Type': 'application/json' } }
        );
    }

    /**
     * Handle viewer activity heartbeat from dashboard
     * Viewers send this every 5s while active, stops after 30s inactivity
     */
    private handleViewerActive(): Response {
        this.lastViewerActivity = Date.now();

        // Always notify desktop that viewers are active
        // This ensures desktop knows even if previous notifications were missed
        if (this.desktopWs) {
            this.notifyDesktopViewerStatus(true);
        }

        // Note: Usage tracking is now handled by /api/usage/heartbeat (one per browser)
        // NOT per-session, to avoid multiplying usage when viewing multiple sessions

        return new Response(JSON.stringify({ ok: true }), {
            headers: { 'Content-Type': 'application/json' },
        });
    }

    /**
     * Tell the desktop the group's PR dispositions changed so it refetches
     * them now instead of on its next poll. Sent after a ★/☆, ↑/↓, or ✕
     * click on the dashboard or an action link.
     */
    private handlePrOverridesChanged(): Response {
        const message: CloudToDesktopMessage = { type: 'pr_overrides_changed' };
        let delivered = false;
        if (this.desktopWs) {
            try {
                this.sendToDesktop(message);
                delivered = true;
            } catch {
                // Connection may have failed, ignore
            }
        }
        return new Response(JSON.stringify({ ok: true, delivered }), {
            headers: { 'Content-Type': 'application/json' },
        });
    }

    /**
     * Check if there are active viewers (heartbeat within timeout)
     */
    private hasActiveViewers(): boolean {
        return Date.now() - this.lastViewerActivity < VIEWER_ACTIVITY_TIMEOUT_MS;
    }

    /**
     * Notify desktop WebSocket about viewer status change
     */
    private notifyDesktopViewerStatus(active: boolean): void {
        if (!this.desktopWs) return;

        // Older desktops cannot honor refresh_screen while viewers are already
        // active. Reopen only the cloud connection if requests go unanswered;
        // reconnecting makes them replay their current screen without terminal input.
        // The attachment survives hibernation, unlike ordinary instance fields.
        if (active && this.ephemeralState.lastScreen === null) {
            const requestedAt = desktopAttachment(this.desktopWs).screenRequestedAt;
            if (requestedAt === undefined) {
                setScreenRequestedAt(this.desktopWs, Date.now());
            } else if (Date.now() - requestedAt >= 10_000) {
                this.desktopWs.close(1012, 'Refresh missing terminal screen');
                return;
            }
        }

        // For inactive notifications, still track to avoid spam
        // For active notifications, always send (heartbeats are throttled to 5s anyway)
        if (!active && this.desktopNotifiedViewerActive === active) return;
        this.desktopNotifiedViewerActive = active;

        const message: CloudToDesktopMessage = {
            type: 'viewer_status',
            active,
            refresh_screen: active && this.ephemeralState.lastScreen === null,
        };

        try {
            this.sendToDesktop(message);
        } catch {
            // Connection may have failed, ignore
        }
    }

    /**
     * WebSocket Hibernation API - called when a message arrives on an accepted WebSocket.
     * The DO wakes from hibernation if needed, allowing it to sleep between messages.
     */
    async webSocketMessage(ws: WebSocket, message: string | ArrayBuffer): Promise<void> {
        if (!this.state.getTags(ws).includes('desktop')) {
            return;
        }
        // The open socket the desktop is talking on is the live one.
        if (ws.readyState === WebSocket.OPEN) this.desktopWs = ws;

        try {
            const data = JSON.parse(message as string) as SessionEvent;
            await this.handleEvent(data);
        } catch (error) {
            console.error('Error handling WebSocket message:', error);
        }
    }

    /**
     * WebSocket Hibernation API - called when an accepted WebSocket closes.
     */
    async webSocketClose(ws: WebSocket, _code: number, _reason: string, _wasClean: boolean): Promise<void> {
        if (!this.state.getTags(ws).includes('desktop')) {
            return;
        }
        if (this.desktopWs && this.desktopWs !== ws) {
            return;
        }
        // A newer connection may still be open; keep using it.
        const replacement = this.liveDesktopSocket(ws);
        if (replacement) {
            this.desktopWs = replacement;
            return;
        }

        this.flushArchive();
        this.desktopWs = null;
        this.disconnectedAt = Date.now();
        await this.state.storage.put('disconnectedAt', this.disconnectedAt);
        if (this.hasPendingAttention()) {
            this.notifySessionListAttention('attention_cleared', {
                resolved_revision: this.persistentState.promptRevision || 0,
            });
            this.notifyMobileAttention();
        }
        if (this.persistentState.lastToplineHistory && this.persistentState.lastToplineHistory.length > 0) {
            try {
                this.sendToDesktop({
                    type: 'topline_history',
                    history: this.persistentState.lastToplineHistory,
                });
            } catch {
                // Socket may close before replay completes.
            }
        } else if (this.persistentState.sessionId) {
            this.state.waitUntil(this.hydrateToplineHistory(true));
        }
        this.broadcastDesktopStatus(false);
        if (this.sessionInfo) {
            await this.notifySessionList('disconnect', { id: this.sessionInfo.id });
        }
        // Give the desktop time to reconnect, then end a disconnected session.
        await this.state.storage.setAlarm(Date.now() + SESSION_DISCONNECT_GRACE_MS);
    }

    /**
     * WebSocket Hibernation API - called when an accepted WebSocket errors.
     */
    async webSocketError(ws: WebSocket, error: unknown): Promise<void> {
        if (!this.state.getTags(ws).includes('desktop')) {
            return;
        }
        if (this.desktopWs && this.desktopWs !== ws) {
            return;
        }
        // A newer connection may still be open; keep using it.
        const replacement = this.liveDesktopSocket(ws);
        if (replacement) {
            this.desktopWs = replacement;
            return;
        }

        console.error('Desktop WebSocket error:', error);
        this.flushArchive();
        this.desktopWs = null;
        this.disconnectedAt = Date.now();
        await this.state.storage.put('disconnectedAt', this.disconnectedAt);
        if (this.hasPendingAttention()) {
            this.notifySessionListAttention('attention_cleared', {
                resolved_revision: this.persistentState.promptRevision || 0,
            });
            this.notifyMobileAttention();
        }
        if (this.persistentState.lastToplineHistory && this.persistentState.lastToplineHistory.length > 0) {
            try {
                this.sendToDesktop({
                    type: 'topline_history',
                    history: this.persistentState.lastToplineHistory,
                });
            } catch {
                // Socket may close before replay completes.
            }
        } else if (this.persistentState.sessionId) {
            this.state.waitUntil(this.hydrateToplineHistory(true));
        }
        this.broadcastDesktopStatus(false);
        if (this.sessionInfo) {
            await this.notifySessionList('disconnect', { id: this.sessionInfo.id });
        }
        await this.state.storage.setAlarm(Date.now() + SESSION_DISCONNECT_GRACE_MS);
    }

    /**
     * Connected desktops use the alarm to verify an Antigravity completion.
     * Disconnect replaces that alarm with the existing cleanup deadline.
     */
    async alarm(): Promise<void> {
        if (this.liveDesktopSocket() !== null) {
            const turn = this.persistentState.completionTurn;
            if (this.persistentState.state !== 'complete' || !turn?.checkAt) return;
            if (Date.now() < turn.checkAt) {
                await this.state.storage.setAlarm(turn.checkAt);
                return;
            }
            delete turn.checkAt;
            // Keep the same turn (including its originating phone) across
            // task results. Wait for the next screen or state instead of polling.
            if (!turn.priorTasks || !stillWorking(turn.priorTasks, this.currentTasks())) this.finishCompletion();
            await this.state.storage.put('persistentState', this.persistentState);
            return;
        }

        // Desktop is still disconnected after the reconnect grace period.
        if (!this.sessionInfo) {
            return;
        }

        const sessionId = this.sessionInfo.id;
        const endedAt = Math.floor(Date.now() / 1000);

        // D1 awaits otherwise allow a reconnect to interleave with cleanup.
        // Keep only the D1 transition inside the gate; roster notification must
        // stay outside because roster reads call this object's /state endpoint.
        const ended = await this.state.blockConcurrencyWhile(async () => {
            if (this.liveDesktopSocket() !== null) return false;
            const row = await this.env.DB.prepare(`
                SELECT started_at, last_seen_at, is_active FROM sessions WHERE id = ?
            `).bind(sessionId).first<{ started_at: number; last_seen_at: number | null; is_active: number }>();
            if (!row || row.is_active !== 1) return false;
            const lastSeen = row.last_seen_at || row.started_at;
            const cleanupAt = (this.disconnectedAt ?? lastSeen * 1000) + SESSION_DISCONNECT_GRACE_MS;
            if (Date.now() < cleanupAt) {
                await this.state.storage.setAlarm(cleanupAt);
                return false;
            }
            await this.env.DB.prepare(`
                UPDATE sessions SET is_active = 0, ended_at = ? WHERE id = ? AND is_active = 1
            `).bind(endedAt, sessionId).run();
            return true;
        });
        if (!ended || this.liveDesktopSocket() !== null) return;
        this.publishMcp(McpEventName.ended, {
            state: this.persistentState.state,
            ended_at: new Date(endedAt * 1000).toISOString(),
            ...(this.sessionInfo.device_name ? { device_name: this.sessionInfo.device_name } : {}),
        });

        // Notify SessionListDO to remove from active sessions
        try {
            const doId = this.env.SESSION_LIST.idFromName('global');
            const stub = this.env.SESSION_LIST.get(doId);
            await stub.fetch(new Request('https://internal/notify', {
                method: 'POST',
                body: JSON.stringify({
                    type: 'updated',
                    session: {
                        id: sessionId,
                        ended_at: endedAt,
                        is_active: false,
                        group_id: this.sessionInfo.group_id,
                    },
                }),
                headers: { 'Content-Type': 'application/json' },
            }));
        } catch (error) {
            console.error('Error notifying SessionListDO:', error);
        }
    }
}
