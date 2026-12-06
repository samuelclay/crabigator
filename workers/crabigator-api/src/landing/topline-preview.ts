// Interactive ClayPad Mini (iPad mini, landscape 1133x744) Topline preview.
// Mirrors Crabigator's iPad mini Topline layout (BoardView.swift,
// SessionDetail.swift, SessionModules.swift, BrowserModeControl) using the
// homepage's built-in flowScenes and flowPlayerJs so animations keep playing
// across full-width Topline and Split View with zero extra assets.
import {
    iconCrabigator, iconWifi, iconSearchOutline, iconLines, iconDesktop,
    iconMicrophone, iconKeyboard, iconClaude, iconCodex,
    iconSparkles, iconColumns, iconConductor, iconExpand, iconCollapse, iconBubble,
} from './icons';
import { iconClose, iconFollow, iconPerson, iconSliders } from '../dashboard/icons';
import { flowScenes } from './flow-scenes';

interface PrInfo {
    number: number;
    state: 'Open' | 'Merged' | 'Draft';
    checks: string;
    checksTone: 'mint' | 'yellow' | 'red' | 'muted';
    comments?: number;
    review: '✓' | '◌' | '✗' | '—';
    reviewTone: 'mint' | 'muted' | 'red';
    merge?: 'Behind' | 'Conflicts';
    mergeTone?: 'yellow' | 'red';
}

interface PromptOption {
    label: string;
    detail: string;
    replyLine: string;
    followUpLine: string;
}

interface PromptSpec {
    kind: 'question' | 'permission';
    title: string;
    details?: string;
    options: PromptOption[];
}

interface ToplineSession {
    id: string;
    needsYou?: boolean;
    state: 'question' | 'permission' | 'working' | 'complete';
    mark: { glyph: string; fg: string; bg: string };
    topline: string;
    answeredTopline?: string;
    title: string;
    project: string;
    machine: 'ClayBook' | 'Mac Studio';
    agent: 'Claude Code' | 'Codex';
    modelLine: string;
    branch: string;
    files: number;
    pr: PrInfo;
    promptAge: string;
    completionAge: string;
    flow: keyof typeof flowScenes;
    terminalHtml: string;
    recap: string;
    stats: { session: string; thinking: string; prompts: number; context: string; contextTone: 'blue' | 'yellow'; adds: number; dels: number };
    prompt?: PromptSpec;
}

const MACHINE_COLOR: Record<ToplineSession['machine'], string> = {
    ClayBook: '#ffda49',
    'Mac Studio': '#afafff',
};

const sessions: ToplineSession[] = [
    {
        id: 'retry',
        needsYou: true,
        state: 'question',
        mark: { glyph: '╱◆╲', fg: '#180e09', bg: '#a85b19' },
        topline: 'Asking whether failed webhooks retry with backoff',
        answeredTopline: 'Adding exponential backoff to webhook retries',
        title: 'Webhook delivery retries',
        project: 'billing-api',
        machine: 'ClayBook',
        agent: 'Claude Code',
        modelLine: 'Opus · ~/projects/billing-api',
        branch: 'webhook-backoff',
        files: 4,
        pr: { number: 418, state: 'Open', checks: '✓ 8/8', checksTone: 'mint', comments: 2, review: '◌', reviewTone: 'muted' },
        promptAge: '4m',
        completionAge: '1m',
        flow: 'mosaic_balloon',
        terminalHtml: `
            <div class="tp-term-prompt"><span>❯</span><span>Make webhook retries resilient to short gateway outages.</span></div>
            <div class="tp-term-line"><span class="tp-bullet">●</span><span>Updated <b>src/webhooks/dispatch.ts</b> — retry queue and dead-letter table ready.</span></div>
            <div class="tp-term-diff">
                <div class="add">+ const MAX_ATTEMPTS = 4;</div>
                <div class="add">+ await enqueueRetry(event.id, nextWindow(attempt));</div>
            </div>
            <div class="tp-term-line"><span class="tp-bullet">●</span><span>Before I wire the schedule, how should failed deliveries back off?</span></div>`,
        recap: 'Retry queue and dead-letter table ready.',
        stats: { session: '22m', thinking: '14m', prompts: 6, context: '186k / 1M · 19%', contextTone: 'blue', adds: 148, dels: 32 },
        prompt: {
            kind: 'question',
            title: 'Retry schedule',
            options: [
                {
                    label: 'Exponential backoff (1m, 5m, 30m)',
                    detail: 'Recommended for transient 5xx responses',
                    replyLine: 'Exponential backoff (1m, 5m, 30m)',
                    followUpLine: 'Wiring 1m → 5m → 30m retry windows and updating worker tests…',
                },
                {
                    label: 'Fixed 2-minute intervals',
                    detail: 'Simpler alerting, higher retry volume',
                    replyLine: 'Fixed 2-minute intervals',
                    followUpLine: 'Setting a fixed 120s retry window and updating worker tests…',
                },
                {
                    label: 'Retry once, then dead-letter',
                    detail: 'Surfaces broken customer endpoints faster',
                    replyLine: 'Retry once, then dead-letter',
                    followUpLine: 'Adding single retry pass with immediate dead-letter alerting…',
                },
            ],
        },
    },
    {
        id: 'migrate',
        needsYou: true,
        state: 'permission',
        mark: { glyph: '⢸⣿⡇', fg: '#111827', bg: '#79b8ff' },
        topline: 'Waiting to run database migration on staging',
        answeredTopline: 'Running staging migration for invoice index',
        title: 'Invoice lookup index',
        project: 'billing-api',
        machine: 'Mac Studio',
        agent: 'Codex',
        modelLine: 'GPT-5 · ~/src/billing-api',
        branch: 'invoice-idx',
        files: 2,
        pr: { number: 415, state: 'Open', checks: '✓ 6/6', checksTone: 'mint', review: '✓', reviewTone: 'mint' },
        promptAge: '9m',
        completionAge: '2m',
        flow: 'mosaic_starship',
        terminalHtml: `
            <div class="tp-term-prompt"><span>›</span><span>Add the composite index and verify the query plan on staging.</span></div>
            <div class="tp-term-line"><span class="tp-bullet">•</span><span>Created <b>migrations/0047_invoice_customer_idx.sql</b></span></div>
            <div class="tp-term-diff">
                <div class="add">+ CREATE INDEX CONCURRENTLY idx_invoices_org_created</div>
                <div class="add">+   ON invoices (org_id, created_at DESC);</div>
            </div>
            <div class="tp-term-line"><span class="tp-bullet">•</span><span>Ready to apply on staging and run <b>EXPLAIN ANALYZE</b>.</span></div>`,
        recap: 'Composite index migration ready for staging.',
        stats: { session: '16m', thinking: '9m', prompts: 4, context: '94k / 258k · 36%', contextTone: 'blue', adds: 42, dels: 4 },
        prompt: {
            kind: 'permission',
            title: 'Allow command?',
            details: 'psql "$STAGING_DB" -f migrations/0047_invoice_customer_idx.sql',
            options: [
                {
                    label: 'Allow once',
                    detail: 'Run this migration command on staging',
                    replyLine: 'Allowed once',
                    followUpLine: 'CREATE INDEX CONCURRENTLY finished in 312ms — checking EXPLAIN plan…',
                },
                {
                    label: 'Always allow psql on staging',
                    detail: 'Skip confirmation for staging queries this session',
                    replyLine: 'Always allow psql on staging',
                    followUpLine: 'Applied 0047_invoice_customer_idx.sql — verifying index scan cost…',
                },
                {
                    label: 'Deny',
                    detail: 'Stop and ask for a dry-run script instead',
                    replyLine: 'Denied — generate a dry-run instead',
                    followUpLine: 'Skipped staging run. Writing a local explain fixture instead…',
                },
            ],
        },
    },
    {
        id: 'topline-layout',
        state: 'working',
        mark: { glyph: '⣀⣾⣀', fg: '#eac9e0', bg: '#5d1c40' },
        topline: 'Rebuilding iPad Topline rows between fullscreen and sidebar',
        title: 'Topline sidebar transitions',
        project: 'crabigator',
        machine: 'ClayBook',
        agent: 'Claude Code',
        modelLine: 'Opus · ~/projects/crabigator',
        branch: 'topline-layout',
        files: 3,
        pr: { number: 204, state: 'Open', checks: '◌ 3/5', checksTone: 'yellow', review: '◌', reviewTone: 'muted' },
        promptAge: '3m',
        completionAge: '6m',
        flow: 'mosaic_roadster',
        terminalHtml: `
            <div class="tp-term-prompt"><span>❯</span><span>Keep wide Topline geometry from clipping when collapsing to sidebar.</span></div>
            <div class="tp-term-line"><span class="tp-bullet">●</span><span>Updated <b>Views/BoardView.swift</b> — keyed rows by layout mode without animation.</span></div>
            <div class="tp-term-diff">
                <div class="del">− .id(full)</div>
                <div class="add">+ .id(layoutKey)</div>
                <div class="add">+ .transaction { $0.animation = nil }</div>
            </div>
            <div class="tp-term-done">◌ Running iPad mini UI layout verification…</div>`,
        recap: 'Explicit layout identity keeps wide geometry out of the sidebar.',
        stats: { session: '41m', thinking: '26m', prompts: 9, context: '312k / 1M · 31%', contextTone: 'blue', adds: 84, dels: 19 },
    },
    {
        id: 'voice-dictation',
        state: 'working',
        mark: { glyph: '◉ω◉', fg: '#dfcdec', bg: '#593179' },
        topline: 'Streaming voice transcripts straight into the reply bar',
        title: 'Voice composer draft',
        project: 'ios-app',
        machine: 'ClayBook',
        agent: 'Claude Code',
        modelLine: 'Sonnet · ~/projects/ios-app',
        branch: 'voice-draft',
        files: 5,
        pr: { number: 89, state: 'Draft', checks: '✓ 4/4', checksTone: 'mint', comments: 1, review: '◌', reviewTone: 'muted', merge: 'Behind', mergeTone: 'yellow' },
        promptAge: '11m',
        completionAge: '14m',
        flow: 'mosaic_surf',
        terminalHtml: `
            <div class="tp-term-prompt"><span>❯</span><span>Stream partial transcripts into the composer while recording.</span></div>
            <div class="tp-term-line"><span class="tp-bullet">●</span><span>Wired chunked audio frames in <b>SessionComposer.swift</b>.</span></div>
            <div class="tp-term-diff">
                <div class="add">+ composer.appendPartial(chunk.text, range: chunk.span)</div>
            </div>
            <div class="tp-term-done">◌ Testing reconnect during long voice notes…</div>`,
        recap: 'Partial transcripts stream live as you speak.',
        stats: { session: '28m', thinking: '17m', prompts: 7, context: '142k / 1M · 14%', contextTone: 'blue', adds: 196, dels: 41 },
    },
    {
        id: 'hue-wheel',
        state: 'complete',
        mark: { glyph: '◆◇◆', fg: '#0d1f14', bg: '#7ee787' },
        topline: 'Spreading live session colors evenly around the hue wheel',
        title: 'Session mark palettes',
        project: 'crabigator',
        machine: 'ClayBook',
        agent: 'Codex',
        modelLine: 'GPT-5 · ~/projects/crabigator',
        branch: 'main',
        files: 2,
        pr: { number: 201, state: 'Merged', checks: '✓ 5/5', checksTone: 'mint', review: '—', reviewTone: 'muted' },
        promptAge: '24m',
        completionAge: '18m',
        flow: 'mosaic_train',
        terminalHtml: `
            <div class="tp-term-prompt"><span>›</span><span>Pick the farthest unused hue whenever a new session starts.</span></div>
            <div class="tp-term-line"><span class="tp-bullet">•</span><span>Expanded palette to 24 evenly spaced hues across 50 glyphs.</span></div>
            <div class="tp-term-line"><span class="tp-bullet">•</span><span>All 48 session mark tests passing in Rust and Worker.</span></div>
            <div class="tp-term-done">✓ Merged #201 · Worked for 11m</div>`,
        recap: 'New sessions claim the farthest unused hue automatically.',
        stats: { session: '19m', thinking: '11m', prompts: 4, context: '68k / 258k · 26%', contextTone: 'blue', adds: 214, dels: 63 },
    },
    {
        id: 'offline-queue',
        state: 'complete',
        mark: { glyph: 'ᛏᛏ', fg: '#241c10', bg: '#e4c399' },
        topline: 'Replaying queued terminal replies after train Wi-Fi drops',
        title: 'Offline replay buffer',
        project: 'crabigator',
        machine: 'ClayBook',
        agent: 'Claude Code',
        modelLine: 'Opus · ~/projects/crabigator',
        branch: 'offline-replay',
        files: 4,
        pr: { number: 198, state: 'Open', checks: '✗ 1/5', checksTone: 'red', comments: 3, review: '✗', reviewTone: 'red', merge: 'Conflicts', mergeTone: 'red' },
        promptAge: '46m',
        completionAge: '39m',
        flow: 'mosaic_ski',
        terminalHtml: `
            <div class="tp-term-prompt"><span>❯</span><span>Keep replies in order when the WebSocket drops mid-turn.</span></div>
            <div class="tp-term-line"><span class="tp-bullet">●</span><span>Added sequence-numbered replay buffer in <b>src/cloud/queue.rs</b>.</span></div>
            <div class="tp-term-line"><span class="tp-bullet">●</span><span>PR #198 has a merge conflict with <b>main</b> in queue.rs — ready to rebase when you are.</span></div>
            <div class="tp-term-done">✻ Worked for 6m 14s</div>`,
        recap: 'Offline replies preserve order on reconnect; needs rebase.',
        stats: { session: '52m', thinking: '34m', prompts: 11, context: '718k / 1M · 72%', contextTone: 'yellow', adds: 162, dels: 28 },
    },
    {
        id: 'flow-wasm',
        state: 'working',
        mark: { glyph: '◬▲◬', fg: '#091b22', bg: '#67d7e2' },
        topline: 'Compiling Rust flow scenes to WebAssembly for mobile web',
        title: 'Flow WASM renderer',
        project: 'crabigator',
        machine: 'Mac Studio',
        agent: 'Codex',
        modelLine: 'GPT-5 · ~/projects/crabigator',
        branch: 'flow-wasm',
        files: 6,
        pr: { number: 206, state: 'Open', checks: '✓ 5/5', checksTone: 'mint', review: '✓', reviewTone: 'mint' },
        promptAge: '8m',
        completionAge: '12m',
        flow: 'mosaic_earthrise',
        terminalHtml: `
            <div class="tp-term-prompt"><span>›</span><span>Build flow-render for wasm32 and benchmark frame time.</span></div>
            <div class="tp-term-line"><span class="tp-bullet">•</span><span>Built <b>crates/flow-render</b> (wasm32-unknown-unknown) — 64 KB gzipped.</span></div>
            <div class="tp-term-diff">
                <div class="add">+ earthrise 120×32: 0.24 ms/frame (14 fps budget: 71 ms)</div>
            </div>
            <div class="tp-term-done">◌ Verifying Safari canvas backing store…</div>`,
        recap: 'WASM renderer compiles cleanly at 64 KB gzipped.',
        stats: { session: '35m', thinking: '22m', prompts: 6, context: '128k / 258k · 50%', contextTone: 'blue', adds: 310, dels: 44 },
    },
    {
        id: 'push-badges',
        state: 'complete',
        mark: { glyph: '✦✧✦', fg: '#2b1214', bg: '#f59a95' },
        topline: 'Syncing unread badge counts across iPad and iPhone',
        title: 'Badge sync daemon',
        project: 'ios-app',
        machine: 'Mac Studio',
        agent: 'Claude Code',
        modelLine: 'Sonnet · ~/projects/ios-app',
        branch: 'main',
        files: 2,
        pr: { number: 86, state: 'Merged', checks: '✓ 4/4', checksTone: 'mint', review: '—', reviewTone: 'muted' },
        promptAge: '1h',
        completionAge: '54m',
        flow: 'mosaic_fire',
        terminalHtml: `
            <div class="tp-term-prompt"><span>❯</span><span>Clear the iPad badge as soon as a prompt is answered on iPhone.</span></div>
            <div class="tp-term-line"><span class="tp-bullet">●</span><span>Added silent APNs badge push in <b>workers/src/push.ts</b>.</span></div>
            <div class="tp-term-line"><span class="tp-bullet">●</span><span>Verified instant clear across paired iPhone and ClayPad.</span></div>
            <div class="tp-term-done">✓ Merged #86 · Worked for 8m</div>`,
        recap: 'Silent push keeps iPad and iPhone badges in sync.',
        stats: { session: '14m', thinking: '8m', prompts: 3, context: '51k / 1M · 5%', contextTone: 'blue', adds: 78, dels: 15 },
    },
];

function statusHtml(state: ToplineSession['state']): string {
    if (state === 'working') return '<span class="tp-status tp-st-working" aria-label="Working"></span>';
    if (state === 'question') return '<span class="tp-status tp-st-question" aria-label="Question">?</span>';
    if (state === 'permission') return '<span class="tp-status tp-st-permission" aria-label="Permission">!</span>';
    return '<span class="tp-status tp-st-complete" aria-label="Complete">✓</span>';
}

function prHtml(pr: PrInfo, stats: { adds: number; dels: number }, compact = false): string {
    const stateClass = pr.state.toLowerCase();
    const diff = `<span class="tp-pr-diff"><span class="tp-c-mint">+${stats.adds}</span> <span class="tp-c-red">−${stats.dels}</span></span>`;
    const comments = pr.comments
        ? `<span class="tp-pr-comments">${iconBubble}<span>${pr.comments}</span></span>`
        : compact ? '' : '<span class="tp-pr-comments"></span>';
    const showOpenExtras = !compact || pr.state === 'Open';
    const merge = pr.merge && pr.mergeTone
        ? `<span class="tp-pr-merge tp-c-${pr.mergeTone}">${pr.merge}</span>`
        : compact ? '' : '<span class="tp-pr-merge"></span>';
    return `<span class="${compact ? 'tp-side-pr' : 'tp-pr-col'}" aria-hidden="true">
        <span class="tp-pr-num">#${pr.number}</span>
        <span class="tp-pr-state tp-pr-${stateClass}">${pr.state}</span>
        ${diff}
        <span class="tp-pr-checks tp-c-${pr.checksTone}">${pr.checks}</span>
        ${comments}
        ${showOpenExtras ? `<span class="tp-pr-rev tp-c-${pr.reviewTone}">${pr.review}</span>` : ''}
        ${merge}
    </span>`;
}

function rowHtml(s: ToplineSession): string {
    const machineColor = MACHINE_COLOR[s.machine];
    const classes = ['tp-row', s.needsYou ? 'needs' : '', s.state === 'working' ? 'working' : ''].filter(Boolean).join(' ');
    return `<button type="button" class="${classes}" data-row="${s.id}" data-machine="${s.machine}" aria-label="Open ${s.title}: ${s.topline}">
        <span class="tp-main">
            <span class="tp-text"><span class="tp-chip" style="color:${s.mark.fg};background:${s.mark.bg}" aria-hidden="true">${s.mark.glyph}</span><span class="tp-text-copy">${s.topline}</span></span>
            <span class="tp-meta">
                <span class="tp-title">${s.title}</span><span class="tp-sep"> · </span><span class="tp-proj">${s.project}</span><span class="tp-meta-machine"><span class="tp-sep"> · </span><span class="tp-machine" style="color:${machineColor}">${s.machine}</span></span>
            </span>
            <span class="tp-side-times" aria-hidden="true">${statusHtml(s.state)}<span class="tp-age-prompt">⟩ ${s.promptAge}</span><span class="tp-age-done">⋖ ${s.completionAge}</span></span>
            ${prHtml(s.pr, s.stats, true)}
        </span>
        ${prHtml(s.pr, s.stats, false)}
        <span class="tp-times" aria-hidden="true">
            ${statusHtml(s.state)}
            <span class="tp-age-prompt">⟩ ${s.promptAge}</span>
            <span class="tp-age-done">⋖ ${s.completionAge}</span>
        </span>
        <span class="tp-flow" aria-hidden="true">${flowScenes[s.flow]}</span>
    </button>`;
}

function promptPanelHtml(s: ToplineSession): string {
    if (!s.prompt) return '';
    const isQuestion = s.prompt.kind === 'question';
    const details = s.prompt.details ? `<code class="tp-prompt-cmd">${s.prompt.details}</code>` : '';
    const opts = s.prompt.options.map((opt, idx) => `
        <button type="button" class="tp-opt" data-answer="${s.id}" data-option="${idx}">
            ${isQuestion ? '<span class="tp-opt-radio" aria-hidden="true"></span>' : ''}
            <span class="tp-opt-copy"><strong>${opt.label}</strong><span>${opt.detail}</span></span>
            <span class="tp-opt-sent" aria-hidden="true">✓ Sent</span>
        </button>`).join('');
    return `<div class="tp-prompt-panel" data-prompt-panel="${s.id}">
        <div class="tp-prompt-head">
            <span class="tp-prompt-badge ${isQuestion ? 'q' : 'p'}">${isQuestion ? '?' : '!'}</span>
            <strong>${s.prompt.title}</strong>
        </div>
        ${details}
        <div class="tp-prompt-opts">${opts}</div>
    </div>`;
}

function detailHtml(s: ToplineSession): string {
    const agentIcon = s.agent === 'Claude Code' ? iconClaude : iconCodex;
    return `<div class="tp-detail" data-detail="${s.id}" hidden>
        <div class="tp-detail-bar">
            <button type="button" class="tp-detail-close" data-expand aria-label="Close session and return to full-width Topline" title="Return to full-width Topline">${iconClose}</button>
            <div class="tp-detail-heading">
                <strong>${s.title}</strong>
                <span>${s.machine} · Live <i class="tp-agent-tag">${agentIcon} ${s.agent}</i></span>
            </div>
            <div class="tp-detail-actions" aria-hidden="true">
                <span class="tp-detail-follow">${iconFollow}</span>
                <span class="tp-view-btn">${iconSliders} View</span>
            </div>
        </div>
        <div class="tp-terminal">
            ${s.terminalHtml}
            <div class="tp-reply-log" data-reply-log="${s.id}" hidden>
                <div class="tp-term-prompt tp-reply-prompt"><span>${s.agent === 'Codex' ? '›' : '❯'}</span><b data-reply-text></b></div>
                <div class="tp-term-line tp-reply-follow"><span class="tp-bullet">●</span><span data-reply-follow></span></div>
            </div>
            <div class="tp-term-footer"><span>${s.modelLine}</span><span>⎇ ${s.branch}</span></div>
            <div class="tp-cursor">❯ <i></i></div>
        </div>
        <div class="tp-detail-modules">
            <div class="tp-mod-drawer">
                <div class="tp-mod-rows">
                    <div class="tp-mod-row recap"><i>›</i><b>Recap</b><span>${s.recap}</span><small>now</small></div>
                    <div class="tp-mod-row prs"><i>›</i><b>Pull requests</b><span>#${s.pr.number} · ${s.pr.state.toLowerCase()} · ${s.pr.checks}</span></div>
                    <div class="tp-mod-row git"><i>›</i><b>Git</b><span>${s.branch}</span><small>${s.files} files</small></div>
                </div>
                <div class="tp-mod-flow" aria-hidden="true">${flowScenes[s.flow]}</div>
            </div>
            <div class="tp-detail-summary">
                <span class="tp-chip" style="color:${s.mark.fg};background:${s.mark.bg}">${s.mark.glyph}</span>
                <span class="tp-detail-status" data-detail-status="${s.id}">${statusHtml(s.state)}</span>
                <span class="tp-c-blue">◉ ${s.stats.session}</span>
                <span class="tp-c-mint">◐ ${s.stats.thinking}</span>
                <span class="tp-c-orange">⟩ ${s.stats.prompts}</span>
                <span class="tp-c-${s.stats.contextTone}">◔ ${s.stats.context}</span>
                <span class="tp-detail-diff"><b>#${s.pr.number}</b> · ${s.files} files · <i class="tp-c-mint">+${s.stats.adds}</i> <i class="tp-c-red">−${s.stats.dels}</i></span>
                <span class="tp-summary-chev" aria-hidden="true">⌄</span>
            </div>
        </div>
        ${promptPanelHtml(s)}
        <div class="tp-composer" aria-hidden="true">${iconMicrophone}${iconKeyboard}<span>Message</span><b>↑</b></div>
    </div>`;
}

const needsSessions = sessions.filter(s => s.needsYou);
const claybookSessions = sessions.filter(s => !s.needsYou && s.machine === 'ClayBook');
const studioSessions = sessions.filter(s => !s.needsYou && s.machine === 'Mac Studio');

const clientState = sessions.map(s => ({
    id: s.id,
    needsYou: Boolean(s.needsYou),
    state: s.state,
    topline: s.topline,
    answeredTopline: s.answeredTopline ?? s.topline,
    machine: s.machine,
    promptAge: s.promptAge,
    options: s.prompt?.options.map(o => ({ replyLine: o.replyLine, followUpLine: o.followUpLine })) ?? [],
}));

export const toplinePreviewHtml = `
<figure class="topline-stage" data-mode="full" aria-label="Crabigator’s Topline view on iPad mini in landscape: two sessions waiting on answers pinned at the top, followed by six active and recent sessions across ClayBook and Mac Studio with pull request status and continuous live flow scenes.">
    <div class="tablet-frame tp-frame">
        <div class="tp-screen">
            <div class="tp-status-bar" aria-hidden="true">
                <span>9:41 <span>Thu Dec 3</span></span>
                <i>•••</i>
                <span>${iconWifi}<b>100%</b><span class="tp-battery"></span></span>
            </div>
            <div class="tp-workspace">
                <div class="tp-board-pane">
                    <div class="tp-top-bar">
                        <div class="tp-chips" aria-hidden="true">
                            <span class="tp-filter-chip"><i class="tp-dot"></i>24h ⌄</span>
                            <span class="tp-filter-chip">All projects ⌄</span>
                            <span class="tp-filter-chip tp-chip-comp">All computers ⌄</span>
                        </div>
                        <div class="tp-toolbar">
                            <span class="tp-logo">${iconCrabigator}</span>
                            <button type="button" class="tp-tb-btn tp-tb-toggle" data-toggle-mode aria-label="Expand Topline to full width">${iconExpand}</button>
                            <span class="tp-tb-btn" aria-hidden="true">＋</span>
                            <span class="tp-tb-btn" aria-hidden="true">${iconSearchOutline}</span>
                            <span class="tp-tb-btn" aria-hidden="true">${iconPerson}</span>
                        </div>
                        <span class="tp-view-btn" aria-hidden="true">${iconSliders} View</span>
                    </div>
                    <div class="tp-scroll">
                        <div class="tp-band-group" data-band="needs">
                            <div class="tp-band tp-band-needs">
                                <span>Needs you</span>
                                <span class="tp-band-count" data-needs-count>${needsSessions.length}</span>
                            </div>
                            <div class="tp-rows" data-needs-rows>
                                ${needsSessions.map(rowHtml).join('')}
                            </div>
                        </div>
                        <div class="tp-band-group" data-band="active">
                            <div class="tp-band tp-band-active">
                                <span>Active &amp; recent</span>
                                <span class="tp-band-count" data-active-count>${claybookSessions.length + studioSessions.length}</span>
                            </div>
                            <div class="tp-machine-group" data-machine-group="ClayBook">
                                <div class="tp-machine-head" style="color:${MACHINE_COLOR.ClayBook}">
                                    <span class="tp-machine-icon">${iconDesktop}</span>
                                    <span>ClayBook</span>
                                    <small data-machine-count="ClayBook">${claybookSessions.length} sessions</small>
                                </div>
                                <div class="tp-rows tp-machine-rows" data-machine-rows="ClayBook">
                                    ${claybookSessions.map(rowHtml).join('')}
                                </div>
                            </div>
                            <div class="tp-machine-group" data-machine-group="Mac Studio">
                                <div class="tp-machine-head" style="color:${MACHINE_COLOR['Mac Studio']}">
                                    <span class="tp-machine-icon">${iconDesktop}</span>
                                    <span>Mac Studio</span>
                                    <small data-machine-count="Mac Studio">${studioSessions.length} sessions</small>
                                </div>
                                <div class="tp-rows tp-machine-rows" data-machine-rows="Mac Studio">
                                    ${studioSessions.map(rowHtml).join('')}
                                </div>
                            </div>
                        </div>
                    </div>
                    <div class="tp-footer-dock">
                        <div class="tp-mode-pill">
                            <span class="tp-mode-seg" aria-hidden="true">${iconLines}<span>List</span></span>
                            <span class="tp-mode-seg" aria-hidden="true">${iconColumns}<span>PRs</span></span>
                            <button type="button" class="tp-mode-seg is-active" data-topline-tab aria-label="Toggle full-width Topline">
                                ${iconSparkles}<span>Topline</span>
                                <b class="tp-pill-badge" data-pill-badge>${needsSessions.length}</b>
                                <i class="tp-pill-arrow tp-arrow-collapse">${iconCollapse}</i>
                                <i class="tp-pill-arrow tp-arrow-expand">${iconExpand}</i>
                            </button>
                            <span class="tp-mode-seg" aria-hidden="true">${iconConductor}<span>Conductor</span></span>
                        </div>
                    </div>
                </div>
                <div class="tp-detail-pane" inert>
                    ${sessions.map(detailHtml).join('')}
                </div>
            </div>
            <div class="tp-home" aria-hidden="true"><span></span></div>
        </div>
    </div>
    <figcaption class="topline-caption" hidden>
        <button type="button" class="topline-reset" data-topline-reset>Reset demo</button>
    </figcaption>
</figure>`;

export const toplinePreviewCss = `
.topline-showcase > h2 { text-align: center; }
.topline-stage { max-width: 1133px; margin: 48px auto 0; text-align: left; }
/* iPad mini landscape bezel (1133x744 pt, ratio 1.523) */
.tp-frame { container-type: inline-size; padding: 10px; border-radius: 26px; }
.tp-screen {
    position: relative;
    aspect-ratio: 1133 / 744;
    border-radius: 17px;
    background: #101419;
    color: #e6edf3;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    font-family: -apple-system, BlinkMacSystemFont, 'DM Sans', sans-serif;
}
:where(.tp-screen button) { font: inherit; color: inherit; }
.tp-status-bar {
    display: flex;
    justify-content: space-between;
    align-items: center;
    flex-shrink: 0;
    padding: .75cqw 1.8cqw .5cqw;
    font-size: .96cqw;
    font-weight: 600;
    color: #edf1f4;
}
.tp-status-bar > span { display: flex; align-items: center; gap: .6cqw; }
.tp-status-bar > span > span { font-weight: 500; color: #b8c2cc; }
.tp-status-bar > i { font-style: normal; letter-spacing: .24cqw; color: #77818d; }
.tp-status-bar svg { width: 1.3cqw; height: 1.3cqw; }
.tp-status-bar b { font-size: .85cqw; font-weight: 500; }
.tp-battery { width: 1.85cqw; height: .82cqw; background: #c6d3dc; border-radius: .2cqw; }

.tp-workspace { position: relative; flex: 1; min-height: 0; overflow: hidden; }
/* iPad mini landscape columns: 360pt sidebar (31.8%) + 772pt detail (68.2%) */
.tp-board-pane {
    position: relative;
    display: flex;
    flex-direction: column;
    width: 100%;
    height: 100%;
    background: #101419;
    border-right: 1px solid transparent;
    transition: width .42s cubic-bezier(.22,1,.36,1), border-color .3s;
}
.topline-stage[data-mode="split"] .tp-board-pane {
    width: 31.8%;
    border-right-color: #ffffff18;
}

/* Shared top row in fullscreen, stacked compact header + filter row in sidebar */
.tp-top-bar {
    display: grid;
    grid-template-columns: 1fr auto 1fr;
    align-items: center;
    gap: .8cqw;
    padding: .38cqw 1.1cqw .62cqw;
    flex-shrink: 0;
}
.tp-chips {
    display: flex;
    align-items: center;
    gap: .48cqw;
    min-width: 0;
    overflow: hidden;
    -webkit-mask-image: linear-gradient(90deg, #000 88%, transparent);
    mask-image: linear-gradient(90deg, #000 88%, transparent);
}
.tp-filter-chip, .tp-view-btn {
    display: inline-flex;
    align-items: center;
    gap: .36cqw;
    padding: .38cqw .72cqw;
    border-radius: .6cqw;
    background: #1b2129;
    border: .08cqw solid #ffffff12;
    color: #d3dce5;
    font-size: .92cqw;
    font-weight: 500;
    white-space: nowrap;
}
.tp-dot { width: .5cqw; height: .5cqw; border-radius: 50%; background: #5fff5f; display: inline-block; }
.tp-view-btn { justify-self: end; color: #d7af5f; }
.tp-view-btn svg { width: 1.02cqw; height: 1.02cqw; }
.tp-toolbar {
    display: flex;
    align-items: center;
    gap: .3cqw;
    padding: .26cqw .52cqw;
    border-radius: 999px;
    background: rgba(27, 33, 41, 0.88);
    border: .08cqw solid #ffffff1c;
    box-shadow: 0 .35cqw 1.2cqw #00000045;
}
.tp-logo { display: inline-flex; align-items: center; padding: .18cqw .36cqw; }
.tp-logo svg { width: 1.95cqw; height: 1.95cqw; }
.tp-tb-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 2.25cqw;
    height: 2.25cqw;
    border: 0;
    border-radius: .58cqw;
    background: transparent;
    color: #9aa3ad;
    font-size: 1.3cqw;
    padding: 0;
}
.tp-tb-btn svg { width: 1.22cqw; height: 1.22cqw; }
.tp-tb-toggle { display: none; color: #d7af5f; background: #d7af5f1c; }
.tp-tb-toggle:hover { background: #d7af5f30; }

.topline-stage[data-mode="split"] .tp-top-bar {
    grid-template-columns: 1fr auto;
    grid-template-rows: auto auto;
    padding: .3cqw .9cqw .52cqw;
    row-gap: .45cqw;
}
.topline-stage[data-mode="split"] .tp-toolbar {
    grid-column: 1 / -1;
    grid-row: 1;
    justify-content: flex-end;
    background: transparent;
    border-color: transparent;
    box-shadow: none;
    padding: 0;
}
.topline-stage[data-mode="split"] .tp-logo { margin-right: auto; padding-left: .08cqw; }
.topline-stage[data-mode="split"] .tp-tb-toggle { display: inline-flex; }
.topline-stage[data-mode="split"] .tp-chips { grid-column: 1; grid-row: 2; }
.topline-stage[data-mode="split"] .tp-chip-comp { display: none; }
.topline-stage[data-mode="split"] .tp-view-btn { grid-column: 2; grid-row: 2; }

/* Scrollable Topline board */
.tp-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overflow-x: hidden;
    overscroll-behavior: contain;
    padding: .05cqw 1.06cqw 5.4cqw;
    scrollbar-width: thin;
    scrollbar-color: #303a46 transparent;
}
.topline-stage[data-mode="split"] .tp-scroll { padding: .05cqw .8cqw 5.4cqw; }
.tp-band-group[hidden] { display: none; }
.tp-band-group + .tp-band-group { margin-top: .65cqw; }
.tp-band {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: .36cqw .82cqw;
    border-radius: .42cqw;
    font-family: 'JetBrains Mono', ui-monospace, monospace;
    font-size: .92cqw;
    font-weight: 600;
    letter-spacing: .01em;
    margin-bottom: .45cqw;
}
.tp-band-needs { background: rgba(215, 175, 95, 0.14); color: #edb583; border-left: .26cqw solid #d7af5f; }
.tp-band-active { background: rgba(0, 215, 255, 0.11); color: #70dedf; border-left: .26cqw solid #00d7ff; }
.tp-band-count { opacity: .85; font-variant-numeric: tabular-nums; }

.tp-machine-group + .tp-machine-group { margin-top: .5cqw; }
.tp-machine-head {
    display: flex;
    align-items: center;
    gap: .5cqw;
    padding: .28cqw .5cqw .32cqw;
    font-size: .98cqw;
    font-weight: 600;
}
.tp-machine-icon { display: inline-flex; color: #9aa3ad; }
.tp-machine-icon svg { width: 1.15cqw; height: 1.15cqw; fill: currentColor; }
.tp-machine-head small { margin-left: auto; color: #8a8a8a; font-size: .85cqw; font-weight: 400; font-variant-numeric: tabular-nums; }

.tp-rows { display: flex; flex-direction: column; gap: .44cqw; }
.tp-row {
    position: relative;
    appearance: none;
    display: flex;
    align-items: center;
    gap: .95cqw;
    width: 100%;
    padding: .62cqw 16.5cqw .62cqw .85cqw;
    text-align: left;
    border-radius: .7cqw;
    border: .08cqw solid rgba(255, 255, 255, 0.07);
    background: rgba(27, 33, 41, 0.68);
    transition: background .18s ease, border-color .18s ease, box-shadow .18s ease;
}
.tp-row:hover { background: rgba(38, 47, 59, 0.85); border-color: rgba(255, 255, 255, 0.15); }
.tp-row:focus-visible { outline: 2px solid var(--peach); outline-offset: -2px; }
.tp-row.needs { background: rgba(215, 175, 95, 0.065); border-color: rgba(215, 175, 95, 0.34); }
.tp-row.needs:hover { background: rgba(215, 175, 95, 0.12); border-color: rgba(215, 175, 95, 0.52); }
.tp-row.is-cue { background: rgba(215, 175, 95, 0.18); border-color: #d7af5f; box-shadow: 0 0 0 .12cqw rgba(215, 175, 95, 0.32); }
.tp-row.is-selected { background: rgba(215, 175, 95, 0.15); border-color: #d7af5f; box-shadow: inset 0 0 0 .12cqw #d7af5f; }
.tp-row.just-settled { animation: tp-settle 1.4s ease-out; }
@keyframes tp-settle { 0% { background: rgba(95, 255, 95, 0.14); border-color: rgba(95, 255, 95, 0.45); } 100% { background: rgba(27, 33, 41, 0.68); border-color: rgba(255, 255, 255, 0.07); } }

.tp-chip {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    width: 3.3cqw;
    height: 2.15cqw;
    border-radius: .44cqw;
    font: 600 1.02cqw/1 'JetBrains Mono', monospace;
    letter-spacing: -.02em;
}
.tp-main { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: .22cqw; }
.tp-text {
    font-size: 1.38cqw;
    font-weight: 500;
    line-height: 1.24;
    color: #e6edf3;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
}
.tp-text .tp-chip {
    width: 2.9cqw;
    height: 1.55cqw;
    border-radius: .36cqw;
    font-size: .86cqw;
    margin-right: .48cqw;
    vertical-align: middle;
    transform: translateY(-.09cqw);
}
.tp-row.needs .tp-text { color: #f7d2a8; font-weight: 600; }
.tp-meta {
    font-family: 'JetBrains Mono', ui-monospace, monospace;
    font-size: .92cqw;
    line-height: 1.3;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
}
.tp-title { color: #5fafff; }
.tp-sep { color: #6b7684; }
.tp-proj { color: #ffd700; font-weight: 550; }
.tp-machine-rows .tp-meta-machine { display: none; }
.tp-side-times { display: none; align-items: center; gap: .6cqw; margin-top: .16cqw; font: .86cqw/1 'JetBrains Mono', monospace; font-variant-numeric: tabular-nums; }
.tp-side-pr { display: none; align-items: center; flex-wrap: nowrap; gap: .42cqw; margin-top: .14cqw; font: .82cqw/1.2 'JetBrains Mono', ui-monospace, monospace; font-variant-numeric: tabular-nums; white-space: nowrap; overflow: hidden; }

/* Aligned PR column (full-width iPad mini Topline) */
.tp-pr-col {
    flex: none;
    width: 26.8cqw;
    display: grid;
    grid-template-columns: 3.3cqw 4.2cqw 5.8cqw 4.0cqw 2.1cqw 1.2cqw 4.6cqw;
    align-items: center;
    gap: .26cqw;
    font: .84cqw/1.2 'JetBrains Mono', ui-monospace, monospace;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
}
.tp-pr-diff { white-space: nowrap; }
.tp-pr-num { color: #af87ff; font-weight: 600; }
.tp-pr-state {
    justify-self: start;
    padding: .14cqw .4cqw;
    border-radius: .3cqw;
    font-weight: 550;
}
.tp-pr-open { color: #5fff5f; background: rgba(95, 255, 95, 0.12); }
.tp-pr-merged { color: #af87ff; background: rgba(175, 135, 255, 0.14); }
.tp-pr-draft { color: #9aa3ad; background: rgba(154, 163, 173, 0.14); }
.tp-pr-comments { display: inline-flex; align-items: center; gap: .18cqw; color: #d7af5f; }
.tp-pr-comments svg { width: .86cqw; height: .86cqw; }
.tp-pr-rev { text-align: center; }

/* Status & recency columns */
.tp-times {
    flex: none;
    width: 11.2cqw;
    display: grid;
    grid-template-columns: 1.4cqw 4.2cqw 4.2cqw;
    align-items: center;
    gap: .5cqw;
    font: .92cqw/1.2 'JetBrains Mono', ui-monospace, monospace;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
}
.tp-status {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 1.25cqw;
    height: 1.55cqw;
    border-radius: .28cqw;
    font: 700 1.05cqw/1 'JetBrains Mono', monospace;
}
.tp-st-question { background: #ff8700; color: #101419; }
.tp-st-permission { background: #ffd700; color: #101419; }
.tp-st-complete { color: #af87ff; font-weight: 500; font-size: 1.15cqw; }
.tp-st-working::after { content: '⠋'; color: #5fff5f; font-size: 1.15cqw; font-weight: 500; animation: working-dots 1s step-end infinite; }
.tp-age-prompt { color: #d7af5f; }
.tp-age-done { color: #ff8700; }

/* Full-height 15% FlowView overlay on right of full-width Topline row (BoardView.swift) */
.tp-flow {
    position: absolute;
    top: .34cqw;
    bottom: .34cqw;
    right: .68cqw;
    width: 15cqw;
    border-radius: .52cqw;
    overflow: hidden;
    background: #0b0f14;
    border: .06cqw solid rgba(255, 255, 255, 0.09);
}
.tp-flow > svg, .tp-flow > canvas, .tp-mod-flow > svg, .tp-mod-flow > canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
}

/* Sidebar layout in Split View (360pt column, compact PR line under times) */
.topline-stage[data-mode="split"] .tp-row { align-items: flex-start; gap: .65cqw; padding: .58cqw .65cqw; }
.topline-stage[data-mode="split"] .tp-text { font-size: 1.08cqw; white-space: normal; display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; }
.topline-stage[data-mode="split"] .tp-text .tp-chip { width: 2.35cqw; height: 1.28cqw; font-size: .72cqw; margin-right: .36cqw; border-radius: .3cqw; }
.topline-stage[data-mode="split"] .tp-meta { font-size: .84cqw; }
.topline-stage[data-mode="split"] .tp-pr-col,
.topline-stage[data-mode="split"] .tp-times,
.topline-stage[data-mode="split"] .tp-flow { display: none; }
.topline-stage[data-mode="split"] .tp-side-times,
.topline-stage[data-mode="split"] .tp-side-pr { display: flex; }

/* Floating bottom BrowserModeControl pill */
.tp-footer-dock {
    position: absolute;
    left: 0;
    right: 0;
    bottom: .9cqw;
    display: flex;
    justify-content: center;
    pointer-events: none;
    z-index: 2;
}
.tp-mode-pill {
    display: inline-flex;
    align-items: center;
    gap: .24cqw;
    padding: .32cqw;
    border-radius: 999px;
    background: rgba(20, 26, 33, 0.92);
    backdrop-filter: blur(12px);
    -webkit-backdrop-filter: blur(12px);
    border: .08cqw solid #ffffff1f;
    box-shadow: 0 .5cqw 1.6cqw #00000055;
    pointer-events: auto;
}
.tp-mode-seg {
    display: inline-flex;
    align-items: center;
    gap: .36cqw;
    padding: .46cqw .8cqw;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: #9aa3ad;
    font-size: .95cqw;
    font-weight: 500;
    white-space: nowrap;
}
.tp-mode-seg svg { width: 1.04cqw; height: 1.04cqw; }
.tp-mode-seg svg:not([fill="none"]) { fill: currentColor; }
.tp-mode-seg.is-active { background: rgba(215, 175, 95, 0.2); color: #d7af5f; }
.tp-mode-seg.is-active:hover { background: rgba(215, 175, 95, 0.3); }
.tp-pill-badge {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 1.3cqw;
    height: 1.3cqw;
    padding: 0 .35cqw;
    border-radius: 999px;
    background: rgba(215, 175, 95, 0.28);
    color: #edb583;
    font-size: .82cqw;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
}
.tp-pill-badge[hidden] { display: none; }
.tp-pill-arrow { display: inline-flex; font-style: normal; }
.tp-pill-arrow svg { width: .88cqw; height: .88cqw; }
.topline-stage[data-mode="full"] .tp-arrow-expand { display: none; }
.topline-stage[data-mode="split"] .tp-arrow-collapse { display: none; }
.topline-stage[data-mode="split"] .tp-mode-seg { padding: .4cqw .54cqw; font-size: .84cqw; gap: .25cqw; }
.topline-stage[data-mode="split"] .tp-mode-seg:not(.is-active) > span { display: none; }

/* Right detail pane (68.2% width, exact SessionDetail.swift + SessionModules.swift) */
.tp-detail-pane {
    position: absolute;
    top: 0;
    right: 0;
    bottom: 0;
    width: 68.2%;
    background: #0b0f14;
    transform: translateX(102%);
    opacity: 0;
    transition: transform .42s cubic-bezier(.22,1,.36,1), opacity .3s ease;
    pointer-events: none;
}
.topline-stage[data-mode="split"] .tp-detail-pane {
    transform: translateX(0);
    opacity: 1;
    pointer-events: auto;
}
.tp-detail { display: flex; flex-direction: column; height: 100%; }
.tp-detail[hidden] { display: none; }

.tp-detail-bar {
    display: flex;
    align-items: center;
    gap: .65cqw;
    padding: .55cqw 1.1cqw .55cqw .65cqw;
    background: #101419;
    border-bottom: .08cqw solid #ffffff12;
    flex-shrink: 0;
}
.tp-detail-close {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 2.5cqw;
    height: 2.5cqw;
    padding: 0;
    border: 0;
    border-radius: .65cqw;
    background: transparent;
    color: #9aa3ad;
    flex-shrink: 0;
}
.tp-detail-close:hover { background: #ffffff10; color: #e6edf3; }
.tp-detail-close svg { width: 1.25cqw; height: 1.25cqw; }
.tp-detail-heading { flex: 1; min-width: 0; }
.tp-detail-heading strong { display: block; color: #5fafff; font-size: 1.32cqw; font-weight: 550; line-height: 1.2; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.tp-detail-heading span { display: inline-flex; align-items: center; gap: .55cqw; margin-top: .16cqw; color: #5fff5f; font-size: .92cqw; }
.tp-agent-tag { display: inline-flex; align-items: center; gap: .28cqw; font-style: normal; color: #9aa3ad; }
.tp-agent-tag svg { width: .9cqw; height: .9cqw; }
.tp-detail-actions { display: flex; align-items: center; gap: .55cqw; flex-shrink: 0; }
.tp-detail-follow {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 2.4cqw;
    height: 2.4cqw;
    border-radius: .6cqw;
    background: #d7af5f21;
    color: #d7af5f;
}
.tp-detail-follow svg { width: 1.28cqw; height: 1.28cqw; }
.tp-detail-follow .toggle-off { display: none; }

.tp-terminal {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    padding: 1.05cqw 1.45cqw .75cqw;
    background: #0b0f14;
    color: #dfe6ed;
    font: 1.08cqw/1.52 'JetBrains Mono', ui-monospace, monospace;
    overflow-y: auto;
}
.tp-term-prompt {
    display: flex;
    gap: .5cqw;
    padding: .3cqw .5cqw;
    border-radius: .32cqw;
    background: #1b222a;
    color: #edf1f4;
    margin-bottom: .7cqw;
}
.tp-term-prompt > span:first-child { color: #d7af5f; flex: none; }
.tp-term-line { display: flex; gap: .5cqw; margin-bottom: .45cqw; color: #d4dde5; }
.tp-term-line b { color: #f0f5f9; font-weight: 550; }
.tp-bullet { color: #98dfa7; flex: none; }
.tp-term-diff {
    margin: .1cqw 0 .6cqw 1cqw;
    padding: .38cqw .62cqw;
    border-radius: .32cqw;
    background: #111922;
    font-size: .92em;
    line-height: 1.46;
}
.tp-term-diff .add { color: #98dfa7; }
.tp-term-diff .del { color: #f29a98; }
.tp-term-done { color: #8a99a8; font-size: .92em; margin-top: .2cqw; }
.tp-reply-log { margin-top: .45cqw; animation: tp-fade-in .35s ease-out; }
.tp-reply-log[hidden] { display: none; }
.tp-reply-prompt { background: rgba(215, 175, 95, 0.14); border-left: .2cqw solid #d7af5f; }
.tp-reply-prompt b { font-weight: 500; }
.tp-reply-follow { color: #a7cfb6; }
@keyframes tp-fade-in { from { opacity: 0; transform: translateY(.4cqw); } to { opacity: 1; transform: none; } }
.tp-term-footer {
    margin-top: auto;
    padding-top: .75cqw;
    display: flex;
    justify-content: space-between;
    font-size: .78em;
    color: #7f91a0;
}
.tp-term-footer > span:last-child { color: #7ee787; }
.tp-cursor { padding-top: .42cqw; margin-top: .4cqw; border-top: .08cqw solid #ffffff14; color: #c7d4df; }
.tp-cursor i { display: inline-block; width: .48em; height: 1em; vertical-align: -.12em; background: #9db0be; opacity: .65; margin-left: .25em; }

/* SessionModules drawer (Recap, Pull requests, Git + continuing Flow scene) + SessionSummaryBar */
.tp-detail-modules { flex-shrink: 0; background: #1b2129; border-top: .08cqw solid #ffffff16; }
.tp-mod-drawer { display: flex; align-items: stretch; }
.tp-mod-rows { flex: 1; min-width: 0; }
.tp-mod-row {
    display: flex;
    align-items: center;
    gap: .48cqw;
    height: 2.38cqw;
    padding: 0 .85cqw;
    border-bottom: .05cqw solid #ffffff12;
    font-size: .88cqw;
    white-space: nowrap;
}
.tp-mod-row:last-child { border-bottom: 0; }
.tp-mod-row > i { font-style: normal; font-weight: 600; width: .55cqw; }
.tp-mod-row > b { font-weight: 600; }
.tp-mod-row > span { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; color: #9aa3ad; }
.tp-mod-row > small { color: #8a8a8a; font-size: .85em; }
.tp-mod-row.recap { color: #00d7ff; }
.tp-mod-row.prs { color: #af87ff; }
.tp-mod-row.git { color: #5fff5f; }
.tp-mod-flow {
    position: relative;
    flex: none;
    width: 28.5%;
    border-left: .06cqw solid #ffffff14;
    background: #0b0f14;
}

.tp-detail-summary {
    display: flex;
    align-items: center;
    gap: .7cqw;
    height: 3.15cqw;
    padding-left: .65cqw;
    border-top: .06cqw solid #ffffff18;
    font: .84cqw/1 'JetBrains Mono', monospace;
    white-space: nowrap;
    overflow: hidden;
}
.tp-detail-summary .tp-chip { width: 2.65cqw; height: 1.72cqw; font-size: .82cqw; }
.tp-detail-status { display: inline-flex; align-items: center; }
.tp-detail-diff { margin-left: auto; color: #8a8a8a; }
.tp-detail-diff b { color: #af87ff; font-weight: 500; }
.tp-detail-diff i { font-style: normal; }
.tp-summary-chev {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 3cqw;
    height: 100%;
    background: rgba(215, 175, 95, 0.08);
    color: #d7af5f;
    font: 600 1.05cqw/1 sans-serif;
    flex-shrink: 0;
}

/* Native iOS PromptPanel (sits between SessionSummaryBar and SessionComposer) */
.tp-prompt-panel {
    flex-shrink: 0;
    padding: .75cqw 1.3cqw .82cqw;
    background: rgba(215, 175, 95, 0.075);
    border-top: .1cqw solid rgba(215, 175, 95, 0.34);
    transition: opacity .25s ease;
}
.tp-prompt-panel[hidden] { display: none; }
.tp-prompt-head { display: flex; align-items: center; gap: .5cqw; margin-bottom: .5cqw; }
.tp-prompt-head strong { color: #edb583; font-size: 1.06cqw; font-weight: 600; }
.tp-prompt-badge {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 1.25cqw;
    height: 1.25cqw;
    border-radius: .28cqw;
    font: 700 .9cqw/1 'JetBrains Mono', monospace;
    color: #101419;
}
.tp-prompt-badge.q { background: #ff8700; }
.tp-prompt-badge.p { background: #ffd700; }
.tp-prompt-cmd {
    display: block;
    margin-bottom: .5cqw;
    padding: .36cqw .62cqw;
    border-radius: .4cqw;
    background: #0d131a;
    border: .08cqw solid #ffffff14;
    color: #d5e0ea;
    font: .88cqw/1.3 'JetBrains Mono', monospace;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
}
.tp-prompt-opts { display: flex; flex-direction: column; gap: .36cqw; }
.tp-opt {
    appearance: none;
    display: flex;
    align-items: center;
    gap: .65cqw;
    width: 100%;
    padding: .48cqw .75cqw;
    text-align: left;
    border: .09cqw solid #ffffff12;
    border-radius: .58cqw;
    background: #1b2129;
    transition: background .16s ease, border-color .16s ease;
}
.tp-opt:hover { background: #232b35; border-color: #d7af5f66; }
.tp-opt.is-picked { background: rgba(215, 175, 95, 0.18); border-color: #d7af5f; }
.tp-opt-radio {
    flex: none;
    width: 1.08cqw;
    height: 1.08cqw;
    border-radius: 50%;
    border: .11cqw solid #8a8a8a;
    position: relative;
}
.tp-opt.is-picked .tp-opt-radio { border-color: #d7af5f; background: #d7af5f; }
.tp-opt.is-picked .tp-opt-radio::after {
    content: '';
    position: absolute;
    inset: .24cqw;
    border-radius: 50%;
    background: #101419;
}
.tp-opt-copy { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: .08cqw; }
.tp-opt-copy strong { font-size: .98cqw; font-weight: 550; color: #eef2f6; }
.tp-opt-copy span { font-size: .82cqw; color: #9aa3ad; }
.tp-opt-sent {
    opacity: 0;
    color: #5fff5f;
    font: 600 .88cqw/1 'JetBrains Mono', monospace;
    transition: opacity .18s ease;
}
.tp-opt.is-picked .tp-opt-sent { opacity: 1; }

.tp-composer {
    display: flex;
    align-items: center;
    gap: .85cqw;
    padding: .55cqw 1.1cqw;
    background: #101419;
    border-top: .08cqw solid #ffffff12;
    color: #95a3af;
    flex-shrink: 0;
}
.tp-composer svg { width: 1.38cqw; height: 1.38cqw; }
.tp-composer > span {
    flex: 1;
    padding: .48cqw .85cqw;
    border-radius: .6cqw;
    background: #161d25;
    border: .08cqw solid #ffffff1c;
    font-size: .94cqw;
    color: #7d8c98;
}
.tp-composer > b { font-size: 1.2cqw; color: #a0b8c9; font-weight: 400; }

.tp-home { display: flex; justify-content: center; flex-shrink: 0; padding: .48cqw 0 .36cqw; background: #101419; }
.tp-home > span { width: 22%; height: .3cqw; border-radius: 1cqw; background: #b5bdc4; }

.tp-c-mint { color: #5fff5f; }
.tp-c-yellow { color: #ffd700; }
.tp-c-red { color: #ff5f5f; }
.tp-c-blue { color: #5fafff; }
.tp-c-orange { color: #d7af5f; }
.tp-c-muted { color: #8a8a8a; }

.topline-caption {
    display: flex;
    align-items: center;
    justify-content: center;
    flex-wrap: wrap;
    gap: 10px 16px;
    margin-top: 22px;
    color: var(--muted);
    font-size: 14px;
    text-align: center;
}
.topline-caption[hidden] { display: none; }
.topline-reset {
    padding: 4px 11px;
    border: 1px solid var(--line);
    border-radius: 999px;
    background: transparent;
    color: var(--peach);
    font-size: 13px;
}
.topline-reset:hover { border-color: var(--peach); }

@media (max-width: 700px) {
    .topline-stage { margin-top: 30px; }
    .tp-frame { padding: 5px; border-radius: 12px; }
    .tp-screen { border-radius: 7px; }
    .topline-caption { margin-top: 16px; font-size: 13px; }
}
@media (prefers-reduced-motion: reduce) {
    .tp-board-pane, .tp-detail-pane, .tp-row, .tp-opt, .tp-prompt-panel { transition: none !important; animation: none !important; }
    .tp-st-working::after { animation: none; }
}
`;

export const toplinePreviewJs = `
(() => {
    const stage = document.querySelector('.topline-stage');
    if (!stage) return;
    const DATA = ${JSON.stringify(clientState)};
    const byId = Object.fromEntries(DATA.map(s => [s.id, s]));
    const needsBand = stage.querySelector('[data-band="needs"]');
    const needsRows = stage.querySelector('[data-needs-rows]');
    const needsCountEl = stage.querySelector('[data-needs-count]');
    const activeCountEl = stage.querySelector('[data-active-count]');
    const pillBadge = stage.querySelector('[data-pill-badge]');
    const detailPane = stage.querySelector('.tp-detail-pane');
    const captionEl = stage.querySelector('.topline-caption');
    const motion = matchMedia('(prefers-reduced-motion: reduce)');

    let selectedId = null;
    let lastSelectedId = 'retry';
    let manual = false;
    let visible = false;
    let timer = null;
    const answered = new Set();

    function clearTimer() {
        if (timer) { clearTimeout(timer); timer = null; }
    }

    function setCounts() {
        const needsLeft = needsRows.children.length;
        needsBand.hidden = needsLeft === 0;
        needsCountEl.textContent = String(needsLeft);
        pillBadge.textContent = String(needsLeft);
        pillBadge.hidden = needsLeft === 0;
        let activeTotal = 0;
        stage.querySelectorAll('[data-machine-rows]').forEach(box => {
            const name = box.dataset.machineRows;
            const count = box.children.length;
            activeTotal += count;
            const label = stage.querySelector('[data-machine-count="' + name + '"]');
            if (label) label.textContent = count + (count === 1 ? ' session' : ' sessions');
        });
        activeCountEl.textContent = String(activeTotal);
    }

    function setMode(mode, id = null) {
        if (mode === 'split' && id) lastSelectedId = id;
        selectedId = mode === 'split' ? id : null;
        stage.dataset.mode = mode;
        detailPane.inert = mode !== 'split';
        stage.querySelectorAll('[data-row]').forEach(row => {
            row.classList.remove('is-cue');
            row.classList.toggle('is-selected', mode === 'split' && row.dataset.row === id);
        });
        stage.querySelectorAll('[data-detail]').forEach(panel => {
            panel.hidden = !(mode === 'split' && panel.dataset.detail === id);
        });
    }

    function applyAnswer(id, optIndex, isManual) {
        const s = byId[id];
        if (!s || !s.needsYou || answered.has(id)) return;
        const opt = s.options[optIndex] || s.options[0];
        const panel = stage.querySelector('[data-prompt-panel="' + id + '"]');
        const btn = panel && panel.querySelector('[data-option="' + optIndex + '"]');
        if (btn) btn.classList.add('is-picked');
        answered.add(id);
        if (isManual) captionEl.hidden = false;

        const finish = () => {
            if (!answered.has(id)) return;
            if (panel) panel.hidden = true;
            const log = stage.querySelector('[data-reply-log="' + id + '"]');
            if (log && opt) {
                log.querySelector('[data-reply-text]').textContent = opt.replyLine;
                log.querySelector('[data-reply-follow]').textContent = opt.followUpLine;
                log.hidden = false;
                const term = log.closest('.tp-terminal');
                if (term) term.scrollTop = term.scrollHeight;
            }
            const detailStatus = stage.querySelector('[data-detail-status="' + id + '"]');
            if (detailStatus) detailStatus.innerHTML = '<span class="tp-status tp-st-working" aria-label="Working"></span>';

            const row = stage.querySelector('[data-row="' + id + '"]');
            const targetBox = stage.querySelector('[data-machine-rows="' + s.machine + '"]');
            if (row && targetBox) {
                row.classList.remove('needs');
                row.classList.add('working', 'just-settled');
                row.querySelector('.tp-text-copy').textContent = s.answeredTopline;
                row.querySelectorAll('.tp-status').forEach(el => {
                    el.className = 'tp-status tp-st-working';
                    el.textContent = '';
                    el.setAttribute('aria-label', 'Working');
                });
                row.querySelectorAll('.tp-age-prompt').forEach(el => { el.textContent = '⟩ now'; });
                targetBox.prepend(row);
            }
            setCounts();
        };

        if (motion.matches) finish();
        else setTimeout(finish, 460);
    }

    function resetAll(keepManual = false) {
        clearTimer();
        answered.clear();
        if (!keepManual) manual = false;
        captionEl.hidden = true;
        DATA.filter(s => s.needsYou).forEach(s => {
            const row = stage.querySelector('[data-row="' + s.id + '"]');
            if (row) {
                row.classList.remove('working', 'just-settled', 'is-cue', 'is-selected');
                row.classList.add('needs');
                row.querySelector('.tp-text-copy').textContent = s.topline;
                const cls = s.state === 'question' ? 'tp-st-question' : 'tp-st-permission';
                const sym = s.state === 'question' ? '?' : '!';
                const lbl = s.state === 'question' ? 'Question' : 'Permission';
                row.querySelectorAll('.tp-status').forEach(el => {
                    el.className = 'tp-status ' + cls;
                    el.textContent = sym;
                    el.setAttribute('aria-label', lbl);
                });
                row.querySelectorAll('.tp-age-prompt').forEach(el => { el.textContent = '⟩ ' + s.promptAge; });
                needsRows.append(row);
            }
            const panel = stage.querySelector('[data-prompt-panel="' + s.id + '"]');
            if (panel) {
                panel.hidden = false;
                panel.querySelectorAll('.tp-opt').forEach(o => o.classList.remove('is-picked'));
            }
            const log = stage.querySelector('[data-reply-log="' + s.id + '"]');
            if (log) log.hidden = true;
            const detailStatus = stage.querySelector('[data-detail-status="' + s.id + '"]');
            if (detailStatus) {
                const cls = s.state === 'question' ? 'tp-st-question' : 'tp-st-permission';
                const sym = s.state === 'question' ? '?' : '!';
                const lbl = s.state === 'question' ? 'Question' : 'Permission';
                detailStatus.innerHTML = '<span class="tp-status ' + cls + '" aria-label="' + lbl + '">' + sym + '</span>';
            }
        });
        setMode('full');
        setCounts();
    }

    // Gentle choreography: dwell on full Topline → open first Needs you row →
    // answer it → return to full Topline showing it calmly working → loop.
    function runChoreography() {
        clearTimer();
        if (manual || !visible || document.hidden || motion.matches) return;
        if (stage.dataset.mode !== 'full' || answered.size > 0) resetAll(false);
        const firstRow = stage.querySelector('[data-row="retry"]');
        timer = setTimeout(() => {
            if (manual || !visible) return;
            if (firstRow) firstRow.classList.add('is-cue');
            timer = setTimeout(() => {
                if (manual || !visible) return;
                setMode('split', 'retry');
                timer = setTimeout(() => {
                    if (manual || !visible) return;
                    applyAnswer('retry', 0, false);
                    timer = setTimeout(() => {
                        if (manual || !visible) return;
                        setMode('full');
                        timer = setTimeout(() => {
                            if (manual || !visible) return;
                            resetAll(false);
                            runChoreography();
                        }, 4400);
                    }, 2200);
                }, 2800);
            }, 650);
        }, 4000);
    }

    function takeOver() {
        manual = true;
        clearTimer();
    }

    stage.addEventListener('click', event => {
        const row = event.target.closest('[data-row]');
        if (row) {
            takeOver();
            setMode('split', row.dataset.row);
            return;
        }
        const opt = event.target.closest('[data-answer]');
        if (opt) {
            takeOver();
            applyAnswer(opt.dataset.answer, Number(opt.dataset.option), true);
            return;
        }
        if (event.target.closest('[data-expand], [data-toggle-mode], [data-topline-tab]')) {
            takeOver();
            if (stage.dataset.mode === 'split') setMode('full');
            else setMode('split', lastSelectedId);
            return;
        }
        if (event.target.closest('[data-topline-reset]')) {
            takeOver();
            resetAll(true);
        }
    });

    stage.addEventListener('focusin', event => {
        if (event.target.matches(':focus-visible')) takeOver();
    });

    new IntersectionObserver(([entry]) => {
        visible = entry.isIntersecting && entry.intersectionRatio >= .15;
        if (visible && !manual && !timer) runChoreography();
        else if (!visible) clearTimer();
    }, { threshold: .15 }).observe(stage);

    document.addEventListener('visibilitychange', () => {
        if (document.hidden) clearTimer();
        else if (visible && !manual) runChoreography();
    });

    motion.addEventListener('change', () => {
        if (motion.matches) {
            clearTimer();
            if (!manual) resetAll(false);
        } else if (visible && !manual) {
            runChoreography();
        }
    });
})();
`;
