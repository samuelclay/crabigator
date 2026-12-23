import { env, evictDurableObject, runInDurableObject } from 'cloudflare:test';
import { beforeAll, expect, it, vi } from 'vitest';
import { hmacSign } from '../src/auth/tokens';
import { listSessions } from '../src/handlers/sessions';
import { registerDevice } from '../src/handlers/devices';
import { desktopProjectFolders } from '../src/handlers/project-folders';
import { getPrBoard } from '../src/handlers/pr-board';
import type { Env } from '../src/types/env';
import { ensureAccountSchema } from './schema';

beforeAll(async () => {
    const testEnv = env as Env;
    await ensureAccountSchema(testEnv);
    await testEnv.DB.batch([
        testEnv.DB.prepare('ALTER TABLE sessions ADD COLUMN work_seconds INTEGER'),
        testEnv.DB.prepare('ALTER TABLE sessions ADD COLUMN compressions INTEGER NOT NULL DEFAULT 0'),
        testEnv.DB.prepare('ALTER TABLE sessions ADD COLUMN slack_threads TEXT'),
        testEnv.DB.prepare('ALTER TABLE sessions ADD COLUMN context_used INTEGER'),
        testEnv.DB.prepare('ALTER TABLE sessions ADD COLUMN context_limit INTEGER'),
        testEnv.DB.prepare('CREATE TABLE pr_overrides (group_key TEXT, owner TEXT, repo TEXT, number INTEGER, scope_key TEXT, disposition TEXT)'),
        testEnv.DB.prepare('CREATE TABLE watched_prs (group_key TEXT, owner TEXT, repo TEXT, number INTEGER, url TEXT, added_at INTEGER, data TEXT, refreshed_at INTEGER)'),
    ]);
});

it('labels idle sessions by assistant until a turn is sent or restored, even in a populated worktree', async () => {
    const testEnv = env as Env;
    const secret = 'a'.repeat(64);
    const now = Math.floor(Date.now() / 1000);
    await testEnv.DB.prepare("INSERT INTO devices (id, secret_hash, group_id) VALUES ('new-device', ?, 'new-group')").bind(secret).run();
    const names = ['Antigravity', 'Codex', 'Claude', 'OpenCode', 'Grok'];
    for (const name of names) {
        await testEnv.DB.prepare(`INSERT INTO sessions
            (id, device_id, client_session_id, cwd, platform, state, is_active, started_at, last_seen_at, titles, branch)
            VALUES (?, 'new-device', ?, '/src/app/.worktree/redesign', ?, 'ready', 1, ?, ?, ?, 'redesign')`)
            .bind(name, name, name.toLowerCase(), now, now, JSON.stringify(['Open PR for reader redesign'])).run();
    }
    const read = async () => {
        const path = '/api/prs/board', timestamp = String(Date.now());
        const response = await getPrBoard(new Request('https://example.com' + path, { headers: {
            'X-Device-Id': 'new-device', 'X-Timestamp': timestamp,
            'X-Signature': await hmacSign(secret, `GET:${path}:${timestamp}`),
        } }), testEnv);
        return (await response.json() as any).sessions;
    };
    const fresh = await read();
    for (const name of names) {
        const title = `New ${name} session`;
        expect(fresh).toContainEqual(expect.objectContaining({
            session_id: name, is_new: true, title,
            topline: expect.objectContaining({ text: title, kind: 'ready', needs_you: false }),
        }));
    }
    await testEnv.DB.batch([
        testEnv.DB.prepare("UPDATE sessions SET prompts = 1 WHERE id = 'Claude'"),
        testEnv.DB.prepare("UPDATE sessions SET completions_changed_at = 100 WHERE id = 'Codex'"),
        testEnv.DB.prepare("UPDATE sessions SET tool_calls = 1 WHERE id = 'Antigravity'"),
        testEnv.DB.prepare("UPDATE sessions SET recap = ? WHERE id = 'OpenCode'").bind(JSON.stringify({ headline: 'Restored work', generated_at: 1000 })),
    ]);
    const after = await read();
    expect(after.filter((s: any) => s.is_new).map((s: any) => s.session_id)).toEqual(['Grok']);
    expect(after.find((s: any) => s.session_id === 'Claude').title).toBe('Open PR for reader redesign');
});

it('returns session statistics for standalone sessions and ended PR sessions', async () => {
    const testEnv = env as Env;
    const secret = 'b'.repeat(64);
    await testEnv.DB.prepare("INSERT INTO devices (id, secret_hash, group_id, name, display_name) VALUES ('stats-device', ?, 'stats-group', 'ClayMacStudio.local', 'ClayMac Studio')").bind(secret).run();
    for (const active of [0, 1]) {
        await testEnv.DB.prepare(`INSERT INTO sessions
            (id, device_id, client_session_id, cwd, platform, is_active, started_at, ended_at, last_seen_at,
             work_seconds, thinking_seconds, prompts, completions, prompts_changed_at, completions_changed_at, tool_calls, compressions)
            VALUES (?, 'stats-device', ?, '/project', 'claude', ?, 1000, ?, 1600, ?, 123, 7, 6, 1400, 1500, 9, 2)`)
            .bind(`stats-${active}`, `local-${active}`, active, active ? null : 1600, active ? null : 590).run();
    }
    // The ended session kept the context numbers its desktop last reported.
    await testEnv.DB.prepare("UPDATE sessions SET context_used = 186000, context_limit = 1000000 WHERE id = 'stats-0'").run();
    const live = await testEnv.SESSION.get(testEnv.SESSION.idFromName('stats-1'))
        .fetch('https://internal/connect', { headers: { Upgrade: 'websocket' } });
    live.webSocket!.accept();
    const pr = { owner: 'o', repo: 'r', number: 1, url: 'https://github.com/o/r/pull/1', branch: 'feature', title: 'Work',
        state: 'OPEN', is_draft: false, additions: 1, deletions: 0, changed_files: 1, mergeable: 'MERGEABLE',
        merge_state_status: 'CLEAN', checks_passed: 0, checks_failed: 0, checks_pending: 0, checks_total: 0,
        created_here: true, primary: true, refreshed_at: 1500 };
    await testEnv.DB.prepare(`INSERT INTO session_prs (session_id, owner, repo, number, url, data, updated_at, is_primary)
        VALUES ('stats-0', 'o', 'r', 1, ?, ?, 1500, 1)`).bind(pr.url, JSON.stringify(pr)).run();
    await testEnv.DB.prepare("UPDATE sessions SET recap = ? WHERE id = 'stats-1'")
        .bind(JSON.stringify({ headline: 'The agent completed the turn without captured transcript output.', generated_at: 1000 })).run();
    await testEnv.DB.prepare("UPDATE sessions SET recap = ? WHERE id = 'stats-0'")
        .bind(JSON.stringify({ headline: 'Shipped the fix', generated_at: 2000 })).run();
    const timestamp = String(Date.now());
    const path = '/api/prs/board';
    const response = await getPrBoard(new Request(`https://example.com${path}`, { headers: {
        'X-Device-Id': 'stats-device', 'X-Timestamp': timestamp,
        'X-Signature': await hmacSign(secret, `GET:${path}:${timestamp}`),
    } }), testEnv);
    const body = await response.json() as any;
    expect(response.status, JSON.stringify(body)).toBe(200);
    expect(body.sessions).toHaveLength(1);
    expect(body.sessions[0]).toMatchObject({ device_name: 'ClayMac Studio', device_id: 'stats-device', cwd: '/project', project_folder: '/project' });
    expect(body.prs[0].sessions[0].device_name).toBe('ClayMac Studio');
    const listPath = '/api/sessions';
    const roster = await listSessions(new Request(`https://example.com${listPath}`, { headers: {
        'X-Device-Id': 'stats-device', 'X-Timestamp': timestamp,
        'X-Signature': await hmacSign(secret, `GET:${listPath}:${timestamp}`),
    } }), testEnv);
    expect((await roster.json() as any).sessions[0].device_name).toBe('ClayMac Studio');
    expect(body.sessions[0].recap).toBeNull();
    expect(body.prs[0].sessions[0].recap).toMatchObject({ headline: 'Shipped the fix', generated_at: 2000 });
    const shared = { started_at: 1000, last_seen_at: 1600, prompts_changed_at: 1400, completions_changed_at: 1500,
        stats: { thinking_seconds: 123, prompts: 7, completions: 6, tools: 9, compressions: 2 } };
    // A desktop that has not reported its context window leaves both numbers null.
    expect(body.sessions[0]).toMatchObject({ ...shared, session_id: 'stats-1', active: true, ended_at: null,
        stats: { ...shared.stats, work_seconds: null, context_used: null, context_limit: null } });
    expect(body.prs[0].sessions[0]).toMatchObject({ ...shared, session_id: 'stats-0', active: false, ended_at: 1600,
        stats: { ...shared.stats, work_seconds: 590, context_used: 186000, context_limit: 1000000 } });
    // Aggregate primary status must not turn another session's secondary into a primary.
    const merged = { ...pr, state: 'MERGED', refreshed_at: 3000 };
    const secondary = { ...merged, primary: false, created_here: false, worktree_visit: true };
    await testEnv.DB.prepare("UPDATE session_prs SET data = ? WHERE session_id = 'stats-0'").bind(JSON.stringify(merged)).run();
    await testEnv.DB.prepare(`INSERT INTO session_prs (session_id, owner, repo, number, url, data, updated_at, is_primary)
        VALUES ('stats-1', 'o', 'r', 1, ?, ?, 3000, 0)`).bind(pr.url, JSON.stringify(secondary)).run();
    const next = await getPrBoard(new Request(`https://example.com${path}`, { headers: {
        'X-Device-Id': 'stats-device', 'X-Timestamp': timestamp,
        'X-Signature': await hmacSign(secret, `GET:${path}:${timestamp}`),
    } }), testEnv);
    const result = await next.json() as any;
    expect(result.prs[0].pr.primary).toBe(true);
    expect(result.prs[0].sessions[0]).toMatchObject({ session_id: 'stats-0', pr_primary: true });
    expect(result.prs[0].touching[0]).toMatchObject({ session_id: 'stats-1', pr_primary: false });

    const read = async () => (await getPrBoard(new Request(`https://example.com${path}`, { headers: {
        'X-Device-Id': 'stats-device', 'X-Timestamp': timestamp,
        'X-Signature': await hmacSign(secret, `GET:${path}:${timestamp}`),
    } }), testEnv)).json() as Promise<any>;
    const liveStats = async () => (await read()).sessions.find((s: any) => s.session_id === 'stats-1').stats;
    // Reconnect as a registered session, so the session knows which row is its own.
    const desktop = (await testEnv.SESSION.get(testEnv.SESSION.idFromName('stats-1'))
        .fetch('https://internal/connect?sessionId=stats-1', { headers: { Upgrade: 'websocket' } })).webSocket!;
    desktop.accept();
    const statsEvent = { type: 'stats', prompts: 7, completions: 6, tools: 9, compressions: 2,
        thinking_seconds: 123, work_seconds: 400, tool_timestamps: [], session_start: 1000 };
    // An old desktop's stats event carries no context, so nothing is stored.
    desktop.send(JSON.stringify(statsEvent));
    desktop.send(JSON.stringify({ ...statsEvent, prompts: 8, prompts_changed_at: 1700 }));
    await expect.poll(async () => (await read()).sessions.find((s: any) => s.session_id === 'stats-1').prompts_changed_at).toBe(1700);
    expect(await liveStats()).toMatchObject({ context_used: null, context_limit: null });
    // The live stats stream is the only place a desktop reports its context
    // window. The board's rows have no stream, so the numbers are stored.
    desktop.send(JSON.stringify({ ...statsEvent, prompts: 8, prompts_changed_at: 1700, context_used: 52000, context_limit: 200000 }));
    await expect.poll(liveStats).toMatchObject({ context_used: 52000, context_limit: 200000 });
    // A change inside the same ten minutes waits, and so does the start of a
    // turn: every session of every account would otherwise write on each one.
    const turn = { ...statsEvent, prompts: 8, prompts_changed_at: 1700, completions: 7, completions_changed_at: 1800 };
    desktop.send(JSON.stringify({ ...statsEvent, prompts: 8, prompts_changed_at: 1700, context_used: 60000, context_limit: 200000 }));
    desktop.send(JSON.stringify(turn));
    await expect.poll(async () => (await read()).sessions.find((s: any) => s.session_id === 'stats-1').completions_changed_at).toBe(1800);
    expect(await liveStats()).toMatchObject({ context_used: 52000, context_limit: 200000 });
    desktop.send(JSON.stringify({ ...turn, prompts: 9, prompts_changed_at: 1900, context_used: 62000, context_limit: 200000 }));
    await expect.poll(async () => (await read()).sessions.find((s: any) => s.session_id === 'stats-1').prompts_changed_at).toBe(1900);
    expect(await liveStats()).toMatchObject({ context_used: 52000, context_limit: 200000 });
    // The end of a turn writes the numbers it reports.
    desktop.send(JSON.stringify({ ...turn, prompts: 9, prompts_changed_at: 1900, completions: 8, completions_changed_at: 2000, context_used: 64000, context_limit: 200000 }));
    await expect.poll(liveStats).toMatchObject({ context_used: 64000, context_limit: 200000 });

    // Live sessions carry their current flow scene onto the PR board; ended or off scenes return null.
    const flowEvent = { type: 'flow', scene: 'train', seed: 737, hue: 210, level: 6.5, waiting: false, night: false, tint: 'normal', boost: 0 };
    desktop.send(JSON.stringify(flowEvent));
    await expect.poll(async () => (await read()).sessions.find((s: any) => s.session_id === 'stats-1').flow).toMatchObject(flowEvent);
    const withFlow = await read();
    expect(withFlow.prs[0].touching.find((s: any) => s.session_id === 'stats-1').flow).toMatchObject(flowEvent);
    expect(withFlow.prs[0].sessions.find((s: any) => s.session_id === 'stats-0').flow).toBeNull();
    // Turning flow off on desktop clears it on the board.
    desktop.send(JSON.stringify({ ...flowEvent, scene: null }));
    await expect.poll(async () => (await read()).sessions.find((s: any) => s.session_id === 'stats-1').flow).toBeNull();

    // A dead desktop retains its last state in D1 until cleanup. Both the
    // standalone row and its PR sub-row must stop appearing live meanwhile.
    desktop.close();
    // Existing sessions from before disconnect timestamps were stored.
    const orphan = testEnv.SESSION.get(testEnv.SESSION.idFromName('stats-orphan'));
    await testEnv.DB.prepare(`INSERT INTO sessions
        (id, device_id, client_session_id, cwd, platform, state, last_seen_at)
        VALUES ('stats-orphan', 'stats-device', 'local-orphan', '/project', 'codex', 'thinking', 1600)`).run();
    await testEnv.DB.prepare(`INSERT INTO session_prs (session_id, owner, repo, number, url, data, updated_at, is_primary)
        VALUES ('stats-orphan', 'o', 'r', 1, ?, ?, 3000, 0)`).bind(pr.url, JSON.stringify(secondary)).run();
    const disconnected = await read();
    expect(disconnected.prs[0].touching.find((s: any) => s.session_id === 'stats-orphan')).toMatchObject({ active: false });
    expect(disconnected.sessions.find((s: any) => s.session_id === 'stats-orphan')).toMatchObject({ active: false });
    const recovered = (await orphan.fetch('https://internal/connect', { headers: { Upgrade: 'websocket' } })).webSocket!;
    recovered.accept();
    try {
        expect((await read()).sessions.find((s: any) => s.session_id === 'stats-orphan')).toMatchObject({ active: true });
    } finally { recovered.close(); }

});


it('keeps the account display name when an old desktop registers its hostname again', async () => {
    const testEnv = env as Env;
    await ensureAccountSchema(testEnv);
    const id = '11111111-2222-3333-4444-555555555555', secret = 'c'.repeat(64);
    await testEnv.DB.prepare("INSERT INTO devices (id, secret_hash, name, display_name) VALUES (?, ?, 'ClayBook.local', 'ClayBook M4')").bind(id, secret).run();
    const response = await registerDevice(new Request('https://example.com/api/devices', { method: 'POST',
        body: JSON.stringify({ device_id: id, secret_hash: secret, name: 'ClayBook.local' }) }), testEnv);
    expect(await response.json()).toEqual({ ok: true, display_name: 'ClayBook M4' });
    expect(await testEnv.DB.prepare('SELECT name, display_name FROM devices WHERE id = ?').bind(id).first())
        .toEqual({ name: 'ClayBook.local', display_name: 'ClayBook M4' });
});

it('offers two weeks of used folders on their own desktop and groups worktrees under the main checkout', async () => {
    const db = env as Env;
    await ensureAccountSchema(db);
    for (const id of ['desk-a', 'desk-b']) {
        await db.DB.prepare("INSERT INTO devices (id, secret_hash, group_id) VALUES (?, 'secret', 'folders')").bind(id).run();
    }
    const now = Math.floor(Date.now() / 1000);
    const paths = [
        ['desk-a', '/src/app/.worktrees/feature', null],
        ['desk-a', '/src/app/.claude/worktrees/another', null],
        ['desk-a', '/elsewhere/branch', '/src/app'],
        ['desk-a', '/archive/older project', null],
        ['desk-b', '/another/computer', null],
    ];
    for (const [index, [device, cwd, root]] of paths.entries()) {
        await db.DB.prepare(`INSERT INTO sessions (id, client_session_id, device_id, cwd, project_folder, platform, is_active, started_at, prompts)
            VALUES (?, ?, ?, ?, ?, 'codex', 0, ?, 1)`).bind('folder-' + index, 'local-' + index, device, cwd, root, now - 13 * 86400).run();
    }
    await db.DB.prepare(`INSERT INTO sessions (id, client_session_id, device_id, cwd, platform, started_at, prompts, prompts_changed_at, last_seen_at)
        VALUES ('empty', 'empty', 'desk-a', '/src', 'codex', ?, 0, NULL, ?),
               ('stale', 'stale', 'desk-a', '/tmp/smoke', 'codex', 1000, 1, ?, ?),
               ('long', 'long', 'desk-a', '/src/long', 'codex', 1000, 3, ?, ?)`)
        .bind(now, now, now - 15 * 86400, now, now - 60, now).run();
    const folders = async (group: string) => (await (await desktopProjectFolders(db, group, 'desk-a')).json() as { folders: { cwd: string }[] }).folders;
    expect((await folders('folders')).map(f => f.cwd).sort()).toEqual(['/archive/older project', '/src/app', '/src/long']);
    expect(await folders('another-account')).toEqual([]);
});

it('advances the completion clock only for new questions and real completions', async () => {
    const testEnv = env as Env, id = 'interview-clock';
    await ensureAccountSchema(testEnv);
    await testEnv.DB.prepare(`INSERT INTO sessions
        (id, device_id, client_session_id, cwd, platform, completions, completions_changed_at)
        VALUES (?, 'desktop', 'local', '/project', 'codex', 4, 100)`).bind(id).run();
    const stub = testEnv.SESSION.get(testEnv.SESSION.idFromName(id));
    const snapshot = async () => (await stub.fetch('https://internal/snapshot?sessionId=' + id))
        .json<{ stats: { completions: number; completions_changed_at: number } }>();
    await snapshot();
    const event = (at: number, value: unknown) => runInDurableObject(stub, async instance => {
        const clock = vi.spyOn(Date, 'now').mockReturnValue(at * 1000);
        try { await (instance as unknown as { handleEvent(event: unknown): Promise<void> }).handleEvent(value); }
        finally { clock.mockRestore(); }
    });
    const stats = { type: 'stats', prompts: 8, completions: 4, completions_changed_at: 100 };
    const prompt = { prompt_type: 'question', questions: [{ question: 'One?', options: [] }, { question: 'Two?', options: [] }] };
    const check = async (at: number, count = 4) => {
        expect((await snapshot()).stats).toMatchObject({ completions_changed_at: at, completions: count });
        expect(await testEnv.DB.prepare('SELECT completions_changed_at, completions FROM sessions WHERE id = ?')
            .bind(id).first()).toEqual({ completions_changed_at: at, completions: 4 });
    };
    await event(101, stats);
    await event(102, { type: 'state', state: 'permission' });
    await check(100);
    await event(200, { type: 'state', state: 'question' });
    await event(210, { type: 'prompt', prompt });
    await event(220, { type: 'prompt', prompt: { ...prompt, cursor_row: 2, checked: [1] } });
    await check(200);
    await event(300, { type: 'prompt', prompt: { ...prompt, current_question: 1 } });
    await event(310, { type: 'prompt', prompt: { ...prompt, review: [] } });
    await event(320, { type: 'prompt', prompt: { ...prompt, current_question: 0 } });
    await evictDurableObject(stub);
    await event(330, { type: 'prompt', prompt: { ...prompt, current_question: 1, custom_text: 'edited' } });
    await event(340, stats);
    await check(300);
    await event(400, { type: 'prompt', prompt: { ...prompt, questions: [{ question: 'Three?', options: [] }] } });
    await event(410, { type: 'state', state: 'thinking' });
    await event(420, stats);
    await check(400);
    await event(500, { ...stats, completions: 5, completions_changed_at: 490 });
    await check(490, 5);
});

it('pushes question completion recency updates to SessionListDO viewers', async () => {
    const testEnv = env as Env, id = 'list-question-clock', groupId = 'group-question-clock';
    await ensureAccountSchema(testEnv);
    await testEnv.DB.prepare(`INSERT INTO devices (id, name, secret_hash, group_id, created_at)
        VALUES ('desktop-q', 'Mac', 'hash', ?, 100)`).bind(groupId).run();
    await testEnv.DB.prepare(`INSERT INTO sessions
        (id, device_id, client_session_id, cwd, platform, completions, completions_changed_at, started_at, is_active)
        VALUES (?, 'desktop-q', 'local-q', '/project', 'antigravity', 3, 100, 100, 1)`).bind(id).run();

    const listStub = testEnv.SESSION_LIST.get(testEnv.SESSION_LIST.idFromName('global'));
    const listResp = await listStub.fetch(`https://internal/subscribe?group_id=${groupId}`, {
        headers: { Upgrade: 'websocket' },
    });
    const listWs = listResp.webSocket!;
    listWs.accept();
    const received: Array<{ type: string; session?: { id?: string; completions_changed_at?: number; stats?: { completions_changed_at?: number } } }> = [];
    listWs.addEventListener('message', event => {
        if (typeof event.data === 'string') received.push(JSON.parse(event.data));
    });

    const stub = testEnv.SESSION.get(testEnv.SESSION.idFromName(id));
    const connectResp = await stub.fetch(
        `https://internal/connect?sessionId=${id}&cwd=/project&platform=antigravity&started_at=100&device_id=desktop-q&group_id=${groupId}`,
        { headers: { Upgrade: 'websocket' } },
    );
    const desktop = connectResp.webSocket!;
    desktop.accept();
    try {
        await runInDurableObject(stub, async instance => {
            const clock = vi.spyOn(Date, 'now').mockReturnValue(250 * 1000);
            try {
                const handle = instance as unknown as { handleEvent(event: unknown): Promise<void> };
                await handle.handleEvent({ type: 'stats', prompts: 6, completions: 3, completions_changed_at: 100 });
                await handle.handleEvent({ type: 'state', state: 'question' });
            } finally {
                clock.mockRestore();
            }
        });
        await expect.poll(() =>
            received.some(msg => msg.type === 'updated'
                && msg.session?.id === id
                && msg.session?.completions_changed_at === 250
                && msg.session?.stats?.completions_changed_at === 250)
        ).toBe(true);
    } finally {
        desktop.close();
        listWs.close();
    }
});
