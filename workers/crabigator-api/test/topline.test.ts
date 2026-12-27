import { env } from 'cloudflare:test';
import { expect, it } from 'vitest';
import { hmacSign } from '../src/auth/tokens';
import { getPrBoard, getTopline, setSessionToplineDone, setSessionToplineHandled } from '../src/handlers/pr-board';
import { dashboardJs } from '../src/dashboard/js/index';
import { toplinePreviewHtml } from '../src/landing/topline-preview';
import {
    buildToplineFingerprint,
    fallbackTopline,
    resolveToplines,
    sanitizeToplineText,
    setToplineHandled,
    type ToplineSessionInput,
} from '../src/topline';
import type { Env } from '../src/types/env';
import { ensureAccountSchema } from './schema';

function makeInput(overrides: Partial<ToplineSessionInput> = {}): ToplineSessionInput {
    return {
        session_id: 'sess-1',
        active: true,
        state: 'complete',
        title: 'Premium Team plan proposal',
        branch: 'premium-team',
        repo: 'samuelclay/NewsBlur',
        uncommitted: 0,
        additions: 0,
        deletions: 0,
        activity_at: Math.floor(Date.now() / 1000) - 60,
        recap: {
            headline: 'Premium Team PR #2236 updated; waiting on five CI checks.',
            bullets: ['Added team billing seat picker'],
            next_prompt_notes: [],
        },
        prs: [],
        livePrompt: null,
        ...overrides,
    };
}

it('synthesizes, caches, and invalidates 3-10 word toplines per session fingerprint', async () => {
    const testEnv = { ...(env as Env), OPENAI_API_KEY: 'test-key' } as Env;
    await ensureAccountSchema(testEnv);

    let openAiCalls = 0;
    const mockFetch: typeof fetch = async (_url, init) => {
        openAiCalls++;
        const req = JSON.parse(String(init?.body || '{}')) as {
            messages: Array<{ role: string; content: string }>;
        };
        const userPayload = JSON.parse(req.messages[1].content) as { sessions: Array<{ id: string; live_ask: any }> };
        const items = userPayload.sessions.map(s => ({
            id: s.id,
            text: s.live_ask
                ? 'Grandfather existing users or migrate plans?'
                : 'PR #2236 updated, CI running',
            kind: s.live_ask ? 'done' : 'ready', // Intentionally try to downgrade ask to verify floor
            needs_you: false,
        }));
        return new Response(JSON.stringify({
            choices: [{ message: { content: JSON.stringify({ items }) } }],
        }), { status: 200, headers: { 'Content-Type': 'application/json' } });
    };

    const askSession = makeInput({
        session_id: 'sess-ask',
        state: 'question',
        livePrompt: {
            attentionPending: true,
            notificationPrompt: null,
            prompt: {
                prompt_type: 'question',
                questions: [{
                    question: 'Should we grandfather existing users or migrate them to the new team plan?',
                    options: [{ label: 'Grandfather', value: '1' }, { label: 'Migrate', value: '2' }],
                }],
            },
        },
    });
    const doneSession = makeInput({ session_id: 'sess-done', state: 'complete' });

    const first = await resolveToplines(testEnv, 'grp-1', [askSession, doneSession], {
        waitForRefresh: true,
        fetcher: mockFetch,
    });
    expect(openAiCalls).toBe(1);
    expect(first.get('sess-ask')).toMatchObject({
        text: 'Grandfather existing users or migrate plans?',
        kind: 'ask',
        needs_you: true,
    });
    expect(first.get('sess-done')).toMatchObject({
        text: 'PR #2236 updated, CI running',
        kind: 'ready',
        needs_you: false,
    });

    // Identical fingerprints hit D1 cache without calling OpenAI again.
    const second = await resolveToplines(testEnv, 'grp-1', [askSession, doneSession], {
        waitForRefresh: true,
        fetcher: mockFetch,
    });
    expect(openAiCalls).toBe(1);
    expect(second.get('sess-ask')?.text).toBe('Grandfather existing users or migrate plans?');

    // Changing a session's recap invalidates only that session's fingerprint.
    const updatedDone = makeInput({
        session_id: 'sess-done',
        state: 'complete',
        recap: { headline: 'Merged PR #2236 after all checks turned green.', bullets: [], next_prompt_notes: [] },
    });
    expect(await buildToplineFingerprint(updatedDone)).not.toBe(await buildToplineFingerprint(doneSession));
    await resolveToplines(testEnv, 'grp-1', [askSession, updatedDone], {
        waitForRefresh: true,
        fetcher: mockFetch,
    });
    expect(openAiCalls).toBe(2);

    // Unchanged AI text is NOT duplicated in session_topline_history; distinct AI text IS appended.
    const historyAfterRepeat = await testEnv.DB.prepare(
        'SELECT text, kind FROM session_topline_history WHERE session_id = ? ORDER BY id ASC'
    ).bind('sess-done').all<{ text: string; kind: string }>();
    expect(historyAfterRepeat.results).toEqual([
        { text: 'PR #2236 updated, CI running', kind: 'ready' },
    ]);

    const nextFetch: typeof fetch = async (_url, init) => {
        const req = JSON.parse(String(init?.body || '{}')) as { messages: Array<{ content: string }> };
        const userPayload = JSON.parse(req.messages[1].content) as { sessions: Array<{ id: string }> };
        return new Response(JSON.stringify({
            choices: [{
                message: {
                    content: JSON.stringify({
                        items: userPayload.sessions.map(s => ({
                            id: s.id,
                            text: 'Merged PR #2236 after green CI',
                            kind: 'done',
                            needs_you: false,
                        })),
                    }),
                },
            }],
        }), { status: 200, headers: { 'Content-Type': 'application/json' } });
    };
    const thirdDone = makeInput({
        session_id: 'sess-done',
        state: 'complete',
        recap: { headline: 'PR #2236 merged to main.', bullets: [], next_prompt_notes: [] },
    });
    await resolveToplines(testEnv, 'grp-1', [thirdDone], {
        waitForRefresh: true,
        now: Math.floor(Date.now() / 1000) + 120,
        fetcher: nextFetch,
    });
    const historyAfterChange = await testEnv.DB.prepare(
        'SELECT text, kind FROM session_topline_history WHERE session_id = ? ORDER BY id ASC'
    ).bind('sess-done').all<{ text: string; kind: string }>();
    expect(historyAfterChange.results).toEqual([
        { text: 'PR #2236 updated, CI running', kind: 'ready' },
        { text: 'Merged PR #2236 after green CI', kind: 'done' },
    ]);
});

it('streams topline history to connected desktop and viewers and records title timestamps', async () => {
    const testEnv = { ...(env as Env), OPENAI_API_KEY: 'test-key' } as Env;
    await ensureAccountSchema(testEnv);
    const id = 'sess-stream-tl';
    const stub = testEnv.SESSION.get(testEnv.SESSION.idFromName(id));

    const desktopRes = await stub.fetch(`https://internal/connect?sessionId=${id}`, { headers: { Upgrade: 'websocket' } });
    const desktop = desktopRes.webSocket!;
    desktop.accept();
    const desktopMsgs: any[] = [];
    desktop.addEventListener('message', e => desktopMsgs.push(JSON.parse(String(e.data))));

    const viewerRes = await stub.fetch('https://internal/events', { headers: { Upgrade: 'websocket' } });
    const viewer = viewerRes.webSocket!;
    viewer.accept();
    const viewerMsgs: any[] = [];
    viewer.addEventListener('message', e => viewerMsgs.push(JSON.parse(String(e.data))));

    desktop.send(JSON.stringify({ type: 'title_history', history: ['First title', 'Second title'], timestamps: [1000, 1200] }));
    await expect.poll(() => viewerMsgs.some(m => m.type === 'title_history')).toBe(true);
    const titleEvt = viewerMsgs.find(m => m.type === 'title_history');
    expect(titleEvt.timestamps).toEqual([1000, 1200]);

    const mockFetch: typeof fetch = async () => new Response(JSON.stringify({
        choices: [{
            message: {
                content: JSON.stringify({
                    items: [{ id, text: 'Merging topline history with titles', kind: 'working', needs_you: false }],
                }),
            },
        }],
    }), { status: 200, headers: { 'Content-Type': 'application/json' } });

    await resolveToplines(testEnv, 'grp-stream', [makeInput({ session_id: id, state: 'thinking' })], {
        waitForRefresh: true,
        now: 1100,
        fetcher: mockFetch,
    });

    await expect.poll(() => desktopMsgs.some(m => m.type === 'topline_history')).toBe(true);
    await expect.poll(() => viewerMsgs.some(m => m.type === 'topline_history')).toBe(true);
    expect(desktopMsgs.find(m => m.type === 'topline_history').history).toEqual([
        { text: 'Merging topline history with titles', kind: 'working', needs_you: false, updated_at: 1100 },
    ]);

    const snap = await (await stub.fetch('https://internal/snapshot')).json<any>();
    expect(snap.title_timestamps).toEqual([1000, 1200]);
    expect(snap.topline_history).toHaveLength(1);
    expect(snap.topline_history[0].text).toBe('Merging topline history with titles');

    viewer.close();
    desktop.close();
});

it('builds deterministic fallbacks for live asks, failing CI, and working sessions', () => {
    const now = 1_700_000_000;
    const ask = fallbackTopline(makeInput({
        state: 'permission',
        livePrompt: {
            attentionPending: true,
            notificationPrompt: null,
            prompt: {
                prompt_type: 'permission',
                tool_name: 'Bash',
                tool_input: { command: 'git push origin reader-redesign' },
                options: [{ label: 'Yes', value: '1' }],
            },
        },
    }), now);
    expect(ask.needs_you).toBe(true);
    expect(ask.kind).toBe('ask');
    expect(ask.text.split(' ').length).toBeLessThanOrEqual(10);

    const endedSession = fallbackTopline(makeInput({
        active: false,
        state: 'complete',
        prs: [{
            owner: 'samuelclay', repo: 'NewsBlur', number: 2236,
            url: 'https://github.com/samuelclay/NewsBlur/pull/2236',
            branch: 'premium-team', title: 'Premium Team', state: 'OPEN',
            is_draft: false, additions: 10, deletions: 2, changed_files: 1,
            mergeable: 'MERGEABLE', merge_state_status: 'CLEAN',
            checks_passed: 4, checks_failed: 2, checks_pending: 0, checks_total: 6,
            created_here: true, primary: true, refreshed_at: now,
        }],
    }), now);
    expect(endedSession.needs_you).toBe(false);
    expect(endedSession.kind).toBe('done');

    const working = fallbackTopline(makeInput({ state: 'thinking', title: 'Rethink Conductor as Topline' }), now);
    expect(working.needs_you).toBe(false);
    expect(working.kind).toBe('working');
    expect(fallbackTopline(makeInput({ state: 'waiting_on_tasks' }), now))
        .toMatchObject({ kind: 'working', needs_you: false });
    expect(sanitizeToplineText('  - "One two three four five six seven eight nine ten eleven twelve." ', 'fallback'))
        .toBe('One two three four five six seven eight nine ten');
});

it('attaches live question prompts as needs_you toplines on /api/prs/board and /api/topline', async () => {
    const testEnv = env as Env;
    await ensureAccountSchema(testEnv);
    await testEnv.DB.batch([
        testEnv.DB.prepare('ALTER TABLE sessions ADD COLUMN work_seconds INTEGER'),
        testEnv.DB.prepare('ALTER TABLE sessions ADD COLUMN compressions INTEGER NOT NULL DEFAULT 0'),
        testEnv.DB.prepare('ALTER TABLE sessions ADD COLUMN slack_threads TEXT'),
        testEnv.DB.prepare('ALTER TABLE sessions ADD COLUMN context_used INTEGER'),
        testEnv.DB.prepare('ALTER TABLE sessions ADD COLUMN context_limit INTEGER'),
        testEnv.DB.prepare('CREATE TABLE IF NOT EXISTS pr_overrides (group_key TEXT, owner TEXT, repo TEXT, number INTEGER, scope_key TEXT, disposition TEXT)'),
        testEnv.DB.prepare('CREATE TABLE IF NOT EXISTS watched_prs (group_key TEXT, owner TEXT, repo TEXT, number INTEGER, url TEXT, added_at INTEGER, data TEXT, refreshed_at INTEGER)'),
    ]);
    const secret = 'c'.repeat(64);
    const now = Math.floor(Date.now() / 1000);
    await testEnv.DB.prepare("INSERT INTO devices (id, secret_hash, group_id, name, display_name) VALUES ('tl-device', ?, 'tl-group', 'claymac.local', 'ClayMac')")
        .bind(secret).run();
    await testEnv.DB.prepare(`INSERT INTO sessions
        (id, device_id, client_session_id, cwd, platform, state, is_active, started_at, last_seen_at, prompts_changed_at, titles)
        VALUES ('tl-sess', 'tl-device', 'local-tl', '/projects/NewsBlur', 'claude', 'question', 1, ?, ?, ?, ?)`)
        .bind(now - 300, now, now - 10, JSON.stringify(['NewsBlur billing'])).run();

    const wsRes = await testEnv.SESSION.get(testEnv.SESSION.idFromName('tl-sess'))
        .fetch('https://internal/connect?sessionId=tl-sess', { headers: { Upgrade: 'websocket' } });
    const ws = wsRes.webSocket!;
    ws.accept();
    ws.send(JSON.stringify({ type: 'state', state: 'question', timestamp: Date.now() }));
    ws.send(JSON.stringify({
        type: 'prompt',
        prompt: {
            prompt_type: 'question',
            questions: [{ question: 'Ship Topline as a fourth tab?', options: [{ label: 'Yes', value: '1' }] }],
        },
    }));
    await new Promise(resolve => setTimeout(resolve, 40));

    const timestamp = String(Date.now());
    const req = (path: string) => hmacSign(secret, `GET:${path}:${timestamp}`).then(sig =>
        new Request(`https://example.com${path}`, {
            headers: { 'X-Device-Id': 'tl-device', 'X-Timestamp': timestamp, 'X-Signature': sig },
        })
    );

    const boardRes = await getPrBoard(await req('/api/prs/board'), testEnv);
    expect(boardRes.status).toBe(200);
    const board = await boardRes.json() as any;
    expect(board.sessions[0].topline).toMatchObject({
        kind: 'ask',
        needs_you: true,
        text: 'Ship Topline as a fourth tab?',
    });

    const toplineRes = await getTopline(await req('/api/topline'), testEnv);
    expect(toplineRes.status).toBe(200);
    const toplineBody = await toplineRes.json() as any;
    expect(toplineBody.sessions[0].topline.needs_you).toBe(true);
    ws.close();
});

it('bundles dashboardJs with valid JavaScript syntax including Topline helpers', () => {
    expect(() => new Function(dashboardJs)).not.toThrow();
    expect(dashboardJs).toContain('function showTopline()');
    expect(dashboardJs).toContain('function renderToplineBody()');
    expect(dashboardJs).toContain('function mountFlowCanvas(');
    expect(dashboardJs).toContain('tl-pr-diff');
    expect(dashboardJs).not.toContain("mergeText = 'Clean'");
    expect(toplinePreviewHtml).toContain('tp-pr-diff');
    expect(toplinePreviewHtml).toContain('+148');
    expect(toplinePreviewHtml).toContain('−32');
    expect(toplinePreviewHtml).toContain('Conflicts');
    expect(toplinePreviewHtml).toContain('Behind');
    expect(toplinePreviewHtml).not.toContain('>Clean<');
});

it('suppresses inferred needs_you asks when marked handled, survives PR updates, re-arms on new turns, and never hides live prompts', async () => {
    const testEnv = { ...(env as Env), OPENAI_API_KEY: 'test-key' } as Env;
    await ensureAccountSchema(testEnv);
    const now = Math.floor(Date.now() / 1000);
    const baseInput = makeInput({
        session_id: 'handled-sess',
        state: 'complete',
        turn_at: now - 120,
        recap: {
            headline: 'Should I merge PR #2444 after CI finishes?',
            bullets: ['Pushed poller fix'],
            next_prompt_notes: [],
            generated_at: (now - 120) * 1000,
        },
        prs: [{
            owner: 'samuelclay',
            repo: 'NewsBlur',
            number: 2444,
            url: 'https://github.com/samuelclay/NewsBlur/pull/2444',
            title: 'Fix Reddit poller',
            state: 'OPEN',
            is_draft: false,
            checks_total: 1,
            checks_pending: 1,
            checks_failed: 0,
            unresolved_comments: 0,
            review_decision: '',
            mergeable: 'MERGEABLE',
            merge_state_status: 'CLEAN',
            primary: true,
        }],
    });
    const fakeOpenAi: typeof fetch = async () => new Response(JSON.stringify({
        choices: [{
            message: {
                content: JSON.stringify({
                    items: [{
                        id: 'handled-sess',
                        text: 'Merge PR #2444 after CI finishes?',
                        kind: 'ask',
                        needs_you: true,
                    }],
                }),
            },
        }],
    }), { headers: { 'Content-Type': 'application/json' } });

    const initial = await resolveToplines(testEnv, 'g-handled', [baseInput], {
        waitForRefresh: true,
        now,
        fetcher: fakeOpenAi,
    });
    expect(initial.get('handled-sess')).toMatchObject({
        text: 'Merge PR #2444 after CI finishes?',
        kind: 'ask',
        needs_you: true,
    });
    expect(initial.get('handled-sess')?.handled).toBeUndefined();

    // Mark handled -> moves out of Needs you with handled=true.
    expect(await setToplineHandled(testEnv, 'handled-sess', true)).toBe(true);
    const afterHandled = await resolveToplines(testEnv, 'g-handled', [baseInput], {
        waitForRefresh: true,
        now: now + 5,
        fetcher: fakeOpenAi,
    });
    expect(afterHandled.get('handled-sess')).toMatchObject({
        kind: 'done',
        needs_you: false,
        handled: true,
    });

    // Background PR CI change refreshes fingerprint, but same turn_key keeps it handled.
    const prCiFinished = {
        ...baseInput,
        prs: [{ ...baseInput.prs[0], checks_pending: 0 }],
    };
    const afterPrUpdate = await resolveToplines(testEnv, 'g-handled', [prCiFinished], {
        waitForRefresh: true,
        now: now + 30,
        fetcher: fakeOpenAi,
    });
    expect(afterPrUpdate.get('handled-sess')).toMatchObject({
        kind: 'done',
        needs_you: false,
        handled: true,
    });

    // Undo / restore -> immediately returns to Needs you without calling OpenAI.
    expect(await setToplineHandled(testEnv, 'handled-sess', false)).toBe(true);
    const afterUndo = await resolveToplines(testEnv, 'g-handled', [prCiFinished], {
        waitForRefresh: true,
        now: now + 35,
        fetcher: async () => { throw new Error('should use cache on undo'); },
    });
    expect(afterUndo.get('handled-sess')).toMatchObject({
        kind: 'ask',
        needs_you: true,
    });
    expect(afterUndo.get('handled-sess')?.handled).toBeUndefined();

    // Re-handle, then advance turn_at + recap -> auto-rearms Needs you.
    await setToplineHandled(testEnv, 'handled-sess', true);
    const nextTurn = {
        ...prCiFinished,
        turn_at: now + 90,
        recap: {
            headline: 'Deploy the updated worker now?',
            bullets: ['Added tests'],
            next_prompt_notes: [],
            generated_at: (now + 90) * 1000,
        },
    };
    const afterNextTurn = await resolveToplines(testEnv, 'g-handled', [nextTurn], {
        waitForRefresh: true,
        now: now + 95,
        fetcher: fakeOpenAi,
    });
    expect(afterNextTurn.get('handled-sess')).toMatchObject({
        kind: 'ask',
        needs_you: true,
    });
    expect(afterNextTurn.get('handled-sess')?.handled).toBeUndefined();

    // Live question prompt is NEVER suppressed even if handled_turn_key was set.
    await setToplineHandled(testEnv, 'handled-sess', true);
    const liveAsk = {
        ...nextTurn,
        state: 'question',
        livePrompt: {
            attentionPending: true,
            notificationPrompt: 'Proceed with migration?',
            prompt: {
                prompt_type: 'question',
                questions: [{ question: 'Proceed with migration?', options: [{ label: 'Yes', value: '1' }] }],
            },
        },
    };
    const liveResult = await resolveToplines(testEnv, 'g-handled', [liveAsk], {
        waitForRefresh: true,
        now: now + 100,
        fetcher: fakeOpenAi,
    });
    expect(liveResult.get('handled-sess')).toMatchObject({
        kind: 'ask',
        needs_you: true,
    });
    expect(liveResult.get('handled-sess')?.handled).toBeUndefined();
});

it('POST /api/sessions/:id/topline/handled rejects live prompts with 409 and allows toggling inferred asks', async () => {
    const testEnv = env as Env;
    await ensureAccountSchema(testEnv);
    const secret = 'd'.repeat(64);
    const now = Math.floor(Date.now() / 1000);
    await testEnv.DB.prepare("INSERT OR REPLACE INTO devices (id, secret_hash, group_id, name, display_name) VALUES ('h-dev', ?, 'h-group', 'mac.local', 'Mac')")
        .bind(secret).run();
    await testEnv.DB.prepare(`INSERT OR REPLACE INTO sessions
        (id, device_id, client_session_id, cwd, platform, state, is_active, started_at, last_seen_at)
        VALUES ('h-inferred', 'h-dev', 'local-1', '/proj', 'claude', 'complete', 1, ?, ?),
               ('h-live', 'h-dev', 'local-2', '/proj', 'claude', 'question', 1, ?, ?)`)
        .bind(now - 200, now, now - 100, now).run();
    await testEnv.DB.prepare(`INSERT OR REPLACE INTO session_toplines
        (session_id, fingerprint, turn_key, text, kind, needs_you, updated_at)
        VALUES ('h-inferred', 'fp-1', 'tk-1', 'Merge PR #10?', 'ask', 1, ?),
               ('h-live', 'fp-2', 'tk-2', 'Choose an option?', 'ask', 1, ?)`)
        .bind(now, now).run();

    const post = async (id: string, body: Record<string, unknown>) => {
        const path = `/api/sessions/${id}/topline/handled`;
        const ts = String(Date.now());
        const sig = await hmacSign(secret, `POST:${path}:${ts}`);
        return setSessionToplineHandled(
            new Request(`https://example.com${path}`, {
                method: 'POST',
                headers: {
                    'Content-Type': 'application/json',
                    'X-Device-Id': 'h-dev',
                    'X-Timestamp': ts,
                    'X-Signature': sig,
                },
                body: JSON.stringify(body),
            }),
            testEnv,
            { id },
        );
    };

    const liveRes = await post('h-live', { handled: true });
    expect(liveRes.status).toBe(409);

    const okRes = await post('h-inferred', { handled: true });
    expect(okRes.status).toBe(200);
    const rowAfterHandle = await testEnv.DB.prepare('SELECT handled_turn_key FROM session_toplines WHERE session_id = ?')
        .bind('h-inferred').first<{ handled_turn_key: string | null }>();
    expect(rowAfterHandle?.handled_turn_key).toBe('tk-1');

    const undoRes = await post('h-inferred', { handled: false });
    expect(undoRes.status).toBe(200);
    const rowAfterUndo = await testEnv.DB.prepare('SELECT handled_turn_key FROM session_toplines WHERE session_id = ?')
        .bind('h-inferred').first<{ handled_turn_key: string | null }>();
    expect(rowAfterUndo?.handled_turn_key).toBeNull();
});

it('POST /api/sessions/:id/topline/done moves completed sessions to Done until the next prompt and rejects live/thinking sessions', async () => {
    const testEnv = env as Env;
    await ensureAccountSchema(testEnv);
    for (const stmt of [
        'ALTER TABLE sessions ADD COLUMN work_seconds INTEGER',
        'ALTER TABLE sessions ADD COLUMN compressions INTEGER NOT NULL DEFAULT 0',
        'ALTER TABLE sessions ADD COLUMN slack_threads TEXT',
        'ALTER TABLE sessions ADD COLUMN context_used INTEGER',
        'ALTER TABLE sessions ADD COLUMN context_limit INTEGER',
        'CREATE TABLE IF NOT EXISTS pr_overrides (group_key TEXT, owner TEXT, repo TEXT, number INTEGER, scope_key TEXT, disposition TEXT)',
        'CREATE TABLE IF NOT EXISTS watched_prs (group_key TEXT, owner TEXT, repo TEXT, number INTEGER, url TEXT, added_at INTEGER, data TEXT, refreshed_at INTEGER)',
    ]) {
        await testEnv.DB.prepare(stmt).run().catch(() => {});
    }

    const secret = 'e'.repeat(64);
    const now = Math.floor(Date.now() / 1000);
    await testEnv.DB.prepare("INSERT OR REPLACE INTO devices (id, secret_hash, group_id, name, display_name) VALUES ('d-dev', ?, 'd-group', 'mac.local', 'Mac')")
        .bind(secret).run();
    await testEnv.DB.prepare(`INSERT OR REPLACE INTO sessions
        (id, device_id, client_session_id, cwd, platform, state, is_active, started_at, last_seen_at, prompts_changed_at, titles)
        VALUES ('d-complete', 'd-dev', 'local-c', '/proj', 'claude', 'complete', 1, ?, ?, ?, ?),
               ('d-thinking', 'd-dev', 'local-t', '/proj', 'claude', 'thinking', 1, ?, ?, ?, ?),
               ('d-question', 'd-dev', 'local-q', '/proj', 'claude', 'question', 1, ?, ?, ?, ?)`)
        .bind(
            now - 300, now, now - 100, JSON.stringify(['Finished refactor']),
            now - 200, now, now - 20, JSON.stringify(['Running tests']),
            now - 150, now, now - 10, JSON.stringify(['Needs answer']),
        ).run();

    const signReq = async (method: string, path: string, body?: Record<string, unknown>) => {
        const ts = String(Date.now());
        const sig = await hmacSign(secret, `${method}:${path}:${ts}`);
        return new Request(`https://example.com${path}`, {
            method,
            headers: {
                ...(body ? { 'Content-Type': 'application/json' } : {}),
                'X-Device-Id': 'd-dev',
                'X-Timestamp': ts,
                'X-Signature': sig,
            },
            ...(body ? { body: JSON.stringify(body) } : {}),
        });
    };

    // Sessions NEVER move themselves to Done automatically.
    const beforeBoard = await (await getPrBoard(await signReq('GET', '/api/prs/board'), testEnv)).json() as any;
    const beforeComplete = beforeBoard.sessions.find((s: any) => s.session_id === 'd-complete');
    expect(beforeComplete?.topline?.done).toBeUndefined();

    // Live question and thinking sessions are rejected with 409.
    expect((await setSessionToplineDone(
        await signReq('POST', '/api/sessions/d-question/topline/done', { done: true }),
        testEnv,
        { id: 'd-question' },
    )).status).toBe(409);
    expect((await setSessionToplineDone(
        await signReq('POST', '/api/sessions/d-thinking/topline/done', { done: true }),
        testEnv,
        { id: 'd-thinking' },
    )).status).toBe(409);

    await testEnv.DB.prepare("UPDATE sessions SET state = 'waiting_on_tasks' WHERE id = 'd-thinking'").run();
    expect((await setSessionToplineDone(
        await signReq('POST', '/api/sessions/d-thinking/topline/done', { done: true }),
        testEnv,
        { id: 'd-thinking' },
    )).status).toBe(409);

    // Completed session moves to Done when explicitly requested by user.
    const markRes = await setSessionToplineDone(
        await signReq('POST', '/api/sessions/d-complete/topline/done', { done: true }),
        testEnv,
        { id: 'd-complete' },
    );
    expect(markRes.status).toBe(200);

    const afterDoneBoard = await (await getPrBoard(await signReq('GET', '/api/prs/board'), testEnv)).json() as any;
    const doneSession = afterDoneBoard.sessions.find((s: any) => s.session_id === 'd-complete');
    expect(doneSession?.topline?.done).toBe(true);
    expect(doneSession?.topline?.needs_you).toBe(false);

    // A new prompt automatically moves the session back out of Done.
    await testEnv.DB.prepare('UPDATE sessions SET prompts_changed_at = ? WHERE id = ?')
        .bind(now - 50, 'd-complete').run();
    const afterPromptBoard = await (await getPrBoard(await signReq('GET', '/api/prs/board'), testEnv)).json() as any;
    const activeAgain = afterPromptBoard.sessions.find((s: any) => s.session_id === 'd-complete');
    expect(activeAgain?.topline?.done).toBeUndefined();

    // Re-mark Done, then explicitly undo back to Active.
    expect((await setSessionToplineDone(
        await signReq('POST', '/api/sessions/d-complete/topline/done', { done: true }),
        testEnv,
        { id: 'd-complete' },
    )).status).toBe(200);
    expect((await setSessionToplineDone(
        await signReq('POST', '/api/sessions/d-complete/topline/done', { done: false }),
        testEnv,
        { id: 'd-complete' },
    )).status).toBe(200);
    const afterUndoBoard = await (await getPrBoard(await signReq('GET', '/api/prs/board'), testEnv)).json() as any;
    expect(afterUndoBoard.sessions.find((s: any) => s.session_id === 'd-complete')?.topline?.done).toBeUndefined();
});
