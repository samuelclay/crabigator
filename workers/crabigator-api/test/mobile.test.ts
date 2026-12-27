import { env, evictDurableObject, runInDurableObject } from 'cloudflare:test';
import { beforeAll, expect, it, vi } from 'vitest';
import { notifyMobileCompletion, notifyMobilePrompt } from '../src/mobile-push';
import { sha256 } from '../src/auth/tokens';
import { completionPreference, mobileSnapshot, registerPush, spawnOnSessionDesktop, notificationHistory } from '../src/handlers/mobile';
import type { Env } from '../src/types/env';
import type { CloudToDesktopMessage, FlowEvent } from '../src/types/session';
import { ensureAccountSchema } from './schema';
import migration from '../migrations/0022_mobile_push.sql?raw';
import questionSoundMigration from '../migrations/0031_question_sound.sql?raw';
import pushFilterMigration from '../migrations/0034_push_filter.sql?raw';
import appleMigration from '../migrations/0023_apple_push.sql?raw';
import historyMigration from '../migrations/0024_notification_history.sql?raw';

const testEnv = env as unknown as Env;

beforeAll(async () => {
    await ensureAccountSchema(testEnv);
    await testEnv.DB.prepare(migration).run();
    for (const sql of historyMigration.split(';').map(s => s.trim()).filter(Boolean)) await testEnv.DB.prepare(sql).run();
    for (const sql of appleMigration.split(';').map(s => s.trim()).filter(Boolean)) await testEnv.DB.prepare(sql).run();
    await testEnv.DB.prepare(questionSoundMigration).run();
    await testEnv.DB.prepare(pushFilterMigration).run();
});

async function pairedMobile(name: string, group = 'mobile-group') {
    const token = `${name}-credential`;
    const hash = await sha256(token);
    await testEnv.DB.prepare('INSERT INTO devices (id, secret_hash, group_id) VALUES (?, ?, ?)')
        .bind(`${name}-desktop`, 'test-secret', group).run();
    await testEnv.DB.prepare(`INSERT INTO linked_devices (id, desktop_id, mobile_id, mobile_token_hash)
        VALUES (?, ?, ?, ?)`).bind(name, `${name}-desktop`, name, hash).run();
    await testEnv.TOKENS.put(`mobile:${hash}`, JSON.stringify({ desktop_id: `${name}-desktop`, mobile_id: name, group_id: group }));
    return { token, hash, request: (path: string, body?: unknown) => new Request(`https://example.com${path}`, {
        headers: { Authorization: `Bearer ${token}`, 'Content-Type': 'application/json' },
        ...(body === undefined ? {} : { method: 'POST', body: JSON.stringify(body) }),
    }) };
}

it('authenticates push registration, rotates tokens, and transfers a reinstalled token', async () => {
    expect((await registerPush(new Request('https://example.com/api/mobile/push', { method: 'POST' }), testEnv)).status).toBe(401);
    const first = await pairedMobile('push-first');
    const token = 'firebase-token-for-the-first-install';
    const register = (mobile: typeof first, token: string) => registerPush(mobile.request('/api/mobile/push', { platform: 'android', token }), testEnv);
    expect((await register(first, token)).status).toBe(200);
    const rotated = token + '-rotated';
    expect((await register(first, rotated)).status).toBe(200);
    expect(await testEnv.DB.prepare('SELECT token, token_hash FROM mobile_push_tokens WHERE mobile_id = ?')
        .bind('push-first').first()).toEqual({ token: rotated, token_hash: first.hash });
    const reinstalled = await pairedMobile('push-reinstalled');
    expect((await register(reinstalled, rotated)).status).toBe(200);
    expect(await testEnv.DB.prepare('SELECT mobile_id FROM mobile_push_tokens WHERE token = ?').bind(rotated).first())
        .toEqual({ mobile_id: 'push-reinstalled' });
    await testEnv.DB.prepare('UPDATE linked_devices SET revoked_at = 1 WHERE id = ?').bind('push-reinstalled').run();
    expect((await register(reinstalled, rotated)).status).toBe(401);
});

it('keeps mobile snapshots within the paired device group', async () => {
    const owner = await pairedMobile('snapshot-owner', 'snapshot-group');
    const stranger = await pairedMobile('snapshot-stranger', 'another-group');
    await testEnv.DB.prepare(`INSERT INTO sessions (id, device_id, client_session_id, cwd, platform)
        VALUES ('mobile-snapshot', 'snapshot-owner-desktop', 'local', '/tmp/project', 'claude')`).run();
    const params = { id: 'mobile-snapshot' };
    expect((await mobileSnapshot(stranger.request('/api/mobile/sessions/mobile-snapshot'), testEnv, params)).status).toBe(403);
    const response = await mobileSnapshot(owner.request('/api/mobile/sessions/mobile-snapshot'), testEnv, params);
    expect(response.status).toBe(200);
    expect(await response.json()).toMatchObject({ prompt: null, notification_id: 'legacy:0', prompt_revision: 0, desktop_connected: false });
});

it('recovers cached terminal output over HTTP without a viewer socket', async () => {
    const owner = await pairedMobile('terminal-owner', 'terminal-group');
    const stranger = await pairedMobile('terminal-stranger', 'other-terminal-group');
    const id = 'mobile-terminal';
    await testEnv.DB.prepare('INSERT INTO sessions (id, device_id, client_session_id, cwd, platform) VALUES (?, ?, ?, ?, ?)')
        .bind(id, 'terminal-owner-desktop', 'terminal-local', '/tmp/terminal', 'claude').run();
    const path = `/api/mobile/sessions/${id}?terminal=1`;
    expect((await mobileSnapshot(stranger.request(path), testEnv, { id })).status).toBe(403);
    const read = async () => (await mobileSnapshot(owner.request(path), testEnv, { id })).json<{ screen: string | null; scrollback: string | null }>();
    expect(await read()).toMatchObject({ screen: null, scrollback: null });
    const stub = testEnv.SESSION.get(testEnv.SESSION.idFromName(id));
    const response = await stub.fetch('https://internal/connect', { headers: { Upgrade: 'websocket' } });
    const desktop = response.webSocket!;
    desktop.accept();
    try {
        desktop.send(JSON.stringify({ type: 'scrollback_history', content: 'Actual terminal history\n' }));
        desktop.send(JSON.stringify({ type: 'screen', content: 'Current terminal screen' }));
        await expect.poll(read).toMatchObject({ screen: 'Current terminal screen', scrollback: 'Actual terminal history\n' });
        const promptOnly = await mobileSnapshot(owner.request(`/api/mobile/sessions/${id}`), testEnv, { id });
        expect(await promptOnly.json()).not.toHaveProperty('screen');
        await evictDurableObject(stub);
        expect(await read()).toMatchObject({ screen: null, scrollback: null });
        desktop.send(JSON.stringify({ type: 'screen', content: '' }));
        await expect.poll(read).toMatchObject({ screen: '', scrollback: '' });
    } finally { desktop.close(); }
});

it('forwards only one concurrent reply per prompt and rejects old revisions after hibernation', async () => {
    const stub = testEnv.SESSION.get(testEnv.SESSION.idFromName('mobile-revisions'));
    const response = await stub.fetch('https://internal/connect', { headers: { Upgrade: 'websocket' } });
    const desktop = response.webSocket!;
    desktop.accept();
    const forwarded: CloudToDesktopMessage[] = [];
    desktop.addEventListener('message', event => { forwarded.push(JSON.parse(String(event.data))); });
    const snapshot = async () => (await stub.fetch('https://internal/snapshot')).json<{ prompt: unknown; prompt_revision: number; attention_pending: boolean; state: string; desktop_connected: boolean }>();
    const send = (path: string, body: unknown) => stub.fetch(`https://internal/${path}`, { method: 'POST', body: JSON.stringify(body) });
    const prompt = { prompt_type: 'question', questions: [{ question: 'Where?', options: [{ label: 'Here', value: '1' }], multi_select: true }], cursor_row: 1 };
    try {
        desktop.send(JSON.stringify({ type: 'state', state: 'question' }));
        await expect.poll(async () => (await snapshot()).attention_pending).toBe(true);
        const unstructuredRevision = (await snapshot()).prompt_revision;
        expect((await snapshot()).prompt).toBeNull();
        const genericReply = await send('answer', { text: 'A typed answer', expected_prompt_revision: unstructuredRevision });
        expect(genericReply.status).toBe(200);
        await genericReply.text();
        expect((await snapshot()).attention_pending).toBe(false);
        await evictDurableObject(stub);
        expect((await snapshot()).attention_pending).toBe(false);
        await expect.poll(() => forwarded.filter(m => m.type === 'answer').length).toBe(1);
        forwarded.length = 0;
        desktop.send(JSON.stringify({ type: 'prompt', prompt }));
        await expect.poll(async () => (await snapshot()).prompt).toEqual(prompt);
        const revision = (await snapshot()).prompt_revision;
        const replies = await Promise.all([
            send('answer', { text: 'Here', expected_prompt_revision: revision }),
            send('key-sequence', { steps: [{ type: 'key', key: 'enter' }], expected_prompt_revision: revision }),
        ]);
        expect(replies.map(r => r.status).sort()).toEqual([200, 409]);
        await Promise.all(replies.map(reply => reply.text()));
        await expect.poll(() => forwarded.filter(m => m.type === 'answer' || m.type === 'key_sequence').length).toBe(1);
        expect((await snapshot()).prompt).toBeNull();
        await evictDurableObject(stub);
        expect((await snapshot()).prompt).toBeNull();
        expect((await send('key', { key: 'enter', expected_prompt_revision: revision })).status).toBe(409);

        // A checkbox/page change reopens interaction using the new screen revision.
        const changed = { ...prompt, checked: [1] };
        desktop.send(JSON.stringify({ type: 'prompt', prompt: changed }));
        await expect.poll(async () => (await snapshot()).prompt).toEqual(changed);
        const next = (await snapshot()).prompt_revision;
        expect(next).toBeGreaterThan(revision);
        expect((await send('answer', { text: 'stale', expected_prompt_revision: revision })).status).toBe(409);
        expect((await send('key', { key: 'enter', expected_prompt_revision: next })).status).toBe(200);

        // A desktop answer clears the prompt and every delayed phone reply.
        desktop.send(JSON.stringify({ type: 'state', state: 'thinking' }));
        await expect.poll(async () => (await snapshot()).state).toBe('thinking');
        expect((await snapshot()).prompt).toBeNull();
        expect((await send('answer', { text: 'late', expected_prompt_revision: next })).status).toBe(409);
    } finally {
        desktop.close();
    }
    await expect.poll(async () => (await snapshot()).desktop_connected).toBe(false);
});


it('sends only refresh hints to current paired devices and removes invalid FCM tokens', async () => {
    const group = 'push-delivery-group';
    const valid = await pairedMobile('delivery-valid', group);
    const expired = await pairedMobile('delivery-expired', group);
    const revoked = await pairedMobile('delivery-revoked', group);
    const unregistered = await pairedMobile('delivery-unregistered', group);
    for (const [name, mobile] of [['valid', valid], ['expired', expired], ['revoked', revoked], ['unregistered', unregistered]] as const) {
        expect((await registerPush(mobile.request('/api/mobile/push', {
            platform: 'android', token: `firebase-delivery-token-${name}`,
        }), testEnv)).status).toBe(200);
    }
    await testEnv.TOKENS.delete(`mobile:${expired.hash}`);
    await testEnv.DB.prepare("UPDATE linked_devices SET revoked_at = 1 WHERE id = 'delivery-revoked'").run();
    const keys = await crypto.subtle.generateKey({ name: 'RSASSA-PKCS1-v1_5', modulusLength: 2048,
        publicExponent: new Uint8Array([1, 0, 1]), hash: 'SHA-256' }, true, ['sign', 'verify']) as CryptoKeyPair;
    const der = new Uint8Array(await crypto.subtle.exportKey('pkcs8', keys.privateKey));
    const account = { project_id: 'test-project', client_email: 'test@firebase.example',
        private_key: `-----BEGIN PRIVATE KEY-----\n${btoa(String.fromCharCode(...der))}\n-----END PRIVATE KEY-----` };
    const messages: Record<string, unknown>[] = [];
    const fetch = vi.spyOn(globalThis, 'fetch').mockImplementation(async (input, init) => {
        if (String(input) === 'https://oauth2.googleapis.com/token') {
            return Response.json({ access_token: 'test-access', expires_in: 3600 });
        }
        expect(String(input)).toBe('https://fcm.googleapis.com/v1/projects/test-project/messages:send');
        const { message } = JSON.parse(String(init?.body));
        messages.push(message);
        return message.token.endsWith('-unregistered')
            ? Response.json({ error: { details: [{ errorCode: 'UNREGISTERED' }] } }, { status: 404 })
            : Response.json({ name: 'message-id' });
    });
    try {
        await notifyMobilePrompt({ ...testEnv, FIREBASE_SERVICE_ACCOUNT: JSON.stringify(account) }, group, 'session-needing-attention');
        expect(messages).toHaveLength(2);
        for (const message of messages) {
            expect(message).toEqual({ token: expect.any(String), data: { session_id: 'session-needing-attention', resolved_revision: '0' },
                android: { priority: 'high', ttl: '300s' } });
        }
        expect(messages.map(m => m.token).sort()).toEqual(['firebase-delivery-token-unregistered', 'firebase-delivery-token-valid']);
        expect(await testEnv.DB.prepare("SELECT mobile_id FROM mobile_push_tokens WHERE mobile_id = 'delivery-unregistered'").first()).toBeNull();
    } finally {
        fetch.mockRestore();
    }
});


it.each(['antigravity', 'codex'])('waits for a real %s permission prompt before alerting on an older desktop', async platform => {
    const id = 'mobile-running-' + platform;
    const stub = testEnv.SESSION.get(testEnv.SESSION.idFromName(id));
    const desktop = (await stub.fetch('https://internal/connect?sessionId=' + id + '&platform=' + platform,
        { headers: { Upgrade: 'websocket' } })).webSocket!;
    desktop.accept();
    try {
        await runInDurableObject(stub, async instance => {
            const session = instance as unknown as {
                handleEvent(event: unknown): Promise<void>; notifyMobileAttention(): void; visibleState(): string;
            };
            const notify = vi.spyOn(session, 'notifyMobileAttention').mockImplementation(() => {});
            try {
                for (const state of ['thinking', 'permission', 'thinking', 'permission']) {
                    await session.handleEvent({ type: 'state', state });
                    expect(session.visibleState()).toBe('thinking');
                }
                expect(notify).not.toHaveBeenCalled();
                await session.handleEvent({ type: 'prompt', prompt: { prompt_type: 'permission', tool_name: 'run_command', options: [] } });
                expect(session.visibleState()).toBe('permission');
                expect(notify).toHaveBeenCalledTimes(1);
                await session.handleEvent({ type: 'prompt', prompt: null });
                expect(session.visibleState()).toBe('thinking');
                expect(notify).toHaveBeenCalledTimes(2);
                await session.handleEvent({ type: 'state', state: 'ready' });
                await session.handleEvent({ type: 'state', state: 'question' });
                expect(notify).toHaveBeenCalledTimes(3);
            } finally { notify.mockRestore(); }
        });
    } finally { desktop.close(); }
});

it.each(['antigravity', 'codex'])('animates Flow for an inferred %s permission until a real prompt arrives', async platform => {
    const id = 'running-flow-' + platform;
    const stub = testEnv.SESSION.get(testEnv.SESSION.idFromName(id));
    const connect = async (path: string) => (await stub.fetch('https://internal/' + path,
        { headers: { Upgrade: 'websocket' } })).webSocket!;
    const desktop = await connect('connect?sessionId=' + id + '&platform=' + platform);
    desktop.accept();
    const read = async (path: string) => (await stub.fetch('https://internal/' + path)).json<{ state: string; flow: FlowEvent }>();
    const paused: FlowEvent = { type: 'flow', scene: 'synth', seed: 7, hue: 18, level: 2, waiting: true, night: false, tint: 'normal', boost: 0 };
    const running = { ...paused, waiting: false, level: 3 };
    const viewer = await connect('events');
    const flows: FlowEvent[] = [];
    const watch = (socket: WebSocket) => {
        socket.addEventListener('message', e => {
            const event = JSON.parse(String(e.data));
            if (event.type === 'flow') flows.push(event);
        });
        socket.accept();
    };
    watch(viewer);
    let late: WebSocket | undefined;
    try {
        desktop.send(JSON.stringify({ type: 'state', state: 'permission' }));
        desktop.send(JSON.stringify(paused));
        await expect.poll(() => flows.at(-1)).toEqual(running);
        // A connected viewer may still have the old, paused scene after deployment.
        flows.length = 0;
        await evictDurableObject(stub);
        for (const path of ['state', 'snapshot', 'shared-view']) {
            expect(await read(path)).toMatchObject({ state: 'thinking', flow: running });
        }
        await expect.poll(() => flows.at(-1)).toEqual(running);
        flows.length = 0;
        late = await connect('events');
        watch(late);
        await expect.poll(() => flows.at(-1)).toEqual(running);
        late.close();

        // The desktop sends no new dials when a structured prompt arrives or clears.
        desktop.send(JSON.stringify({ type: 'prompt', prompt: { prompt_type: 'permission', tool_name: 'run_command', options: [] } }));
        await expect.poll(() => flows.at(-1)).toEqual(paused);
        expect(await read('snapshot')).toMatchObject({ state: 'permission', flow: paused });
        desktop.send(JSON.stringify({ type: 'prompt', prompt: null }));
        await expect.poll(() => flows.at(-1)).toEqual(running);

        // A real question still waits. State can arrive after the dials.
        desktop.send(JSON.stringify({ type: 'state', state: 'question' }));
        await expect.poll(() => flows.at(-1)).toEqual(paused);
        desktop.send(JSON.stringify({ type: 'state', state: 'permission' }));
        await expect.poll(() => flows.at(-1)).toEqual(running);
        desktop.send(JSON.stringify({ ...paused, scene: null, level: 0, waiting: false }));
        await expect.poll(() => flows.at(-1)?.scene).toBeNull();
    } finally { late?.close(); viewer.close(); desktop.close(); }
});

it('remembers completion settings per phone and session and attributes a turn across questions and sleep', async () => {
    const group = 'completion-group', id = 'completion-session';
    const phone = await pairedMobile('phone', group);
    const other = await pairedMobile('other', group);
    const stranger = await pairedMobile('outside', 'different-group');
    for (const session of [id, 'unrelated']) {
        await testEnv.DB.prepare('INSERT INTO sessions (id, device_id, client_session_id, cwd, platform) VALUES (?, ?, ?, ?, ?)')
            .bind(session, 'phone-desktop', session, '/work', 'codex').run();
    }
    const mode = (device: typeof phone, value?: string, session = id) =>
        completionPreference(device.request('/api/mobile/sessions/' + session + '/completion',
            value ? { mode: value, mobile_id: 'other' } : undefined), testEnv, { id: session });
    expect((await mode(stranger, 'all')).status).toBe(403);
    const invalid = await mode(phone, 'bad');
    expect(invalid.status).toBe(400);
    await invalid.text();
    expect(await (await mode(phone)).json()).toEqual({ mode: 'phone' });
    expect(await (await mode(other, 'all')).json()).toEqual({ mode: 'all' });
    expect(await (await mode(other, undefined, 'unrelated')).json()).toEqual({ mode: 'phone' });
    const stub = testEnv.SESSION.get(testEnv.SESSION.idFromName(id));
    const desktop = (await stub.fetch('https://internal/connect?sessionId=' + id, { headers: { Upgrade: 'websocket' } })).webSocket!;
    desktop.accept();
    const submit = async (text: string) => {
        const response = await stub.fetch('https://internal/answer', { method: 'POST', headers: { 'X-Answer-Mobile-Id': 'phone' },
            body: JSON.stringify({ text, phone_prompt: true }) });
        expect(await response.json()).toMatchObject({ ok: true });
    };
    const states = (...values: (string | number)[]) => runInDurableObject(stub, async instance => {
        const session = instance as unknown as { handleEvent(event: unknown): Promise<void>; notifyCompletion(id: string, recipients: string[], dismiss?: boolean): void };
        const notify = vi.spyOn(session, 'notifyCompletion').mockImplementation(() => {});
        try {
            for (const state of values) {
                await session.handleEvent(typeof state === 'number' ? { type: 'stats', prompts: state } : { type: 'state', state });
            }
            return notify.mock.calls.filter(([, , dismiss]) => !dismiss).map(([, ids]) => ids.sort());
        } finally { notify.mockRestore(); }
    });
    try {
        expect(await states('complete')).toEqual([]);
        await submit('Check the tests');
        expect(await states('thinking', 'question')).toEqual([]);
        await evictDurableObject(stub);
        expect(await (await mode(other)).json()).toEqual({ mode: 'all' });
        expect(await states('thinking', 'permission', 'thinking', 'waiting_on_tasks')).toEqual([]);
        await evictDurableObject(stub);
        expect(await states('waiting_on_tasks', 'complete', 'complete')).toEqual([['other', 'phone']]);
        expect(await states('waiting_on_tasks', 'complete')).toEqual([['other']]);
        expect(await states('thinking', 'complete')).toEqual([['other']]);
        await submit('Try another');
        await states('thinking');
        expect(await (await mode(phone, 'off')).json()).toEqual({ mode: 'off' });
        expect(await (await mode(other, 'phone')).json()).toEqual({ mode: 'phone' });
        expect(await states('complete')).toEqual([]);
        expect(await (await mode(phone, 'phone')).json()).toEqual({ mode: 'phone' });
        await submit('Cancel this');
        expect(await states('thinking', 'interrupted', 'thinking', 'complete')).toEqual([]);
        await submit('/model');
        expect(await states('thinking', 'complete')).toEqual([]);
        await states(4, 'thinking');
        await submit('/Users/me/project has a flaky test');
        expect(await states(4, 5, 5, 'complete', 'complete')).toEqual([['phone']]);
        const current = async () => (await (await mobileSnapshot(phone.request('/api/mobile/sessions/' + id), testEnv, { id })).json() as { completion_id: string | null }).completion_id;
        const turn = await current();
        expect(turn).toBeTruthy();
        await (await stub.fetch('https://internal/viewer-active', { method: 'POST' })).text();
        expect(await current()).toBe(turn);
        await evictDurableObject(stub);
        await runInDurableObject(stub, async instance => {
            const session = instance as unknown as { handleEvent(event: unknown): Promise<void>; notifyCompletion(id: string, recipients: string[], dismiss?: boolean): void };
            const notify = vi.spyOn(session, 'notifyCompletion').mockImplementation(() => {});
            try {
                await session.handleEvent({ type: 'user_input' });
                await session.handleEvent({ type: 'user_input' });
                expect(notify).toHaveBeenCalledExactlyOnceWith(turn, ['phone'], true);
            } finally { notify.mockRestore(); }
        });
        expect(await current()).toBeNull();
        await submit('Check another turn');
        await states('thinking', 'complete');
        expect(await current()).toBeTruthy();
        await (await stub.fetch('https://internal/viewer-active?interaction=1', { method: 'POST' })).text();
        expect(await current()).toBeNull();
        expect(await states('thinking', 'complete')).toEqual([]);
    } finally { desktop.close(); }
});

it('keeps the originating phone through Antigravity progress reports and alerts once after the tests finish', async () => {
    const id = 'antigravity-completion';
    const stub = testEnv.SESSION.get(testEnv.SESSION.idFromName(id));
    const desktop = (await stub.fetch('https://internal/connect?sessionId=' + id + '&platform=antigravity',
        { headers: { Upgrade: 'websocket' } })).webSocket!;
    desktop.accept();
    const tasks = (...starts: string[]) => ({ type: 'screen', content: [
        'Progress report', '────────────', '>', '────────────',
        ...starts.map(time => '  \x1b[33m●\x1b[m [' + time + '] command \x1b[33mrunning\x1b[0m'),
        '────────────', '? for shortcuts\x1b[22Cauto · Gemini · ' + starts.length + ' task(s) · /tasks\x1b[0m\n',
    ].join('\n') });
    const servers = tasks('13:41:11', '11:58:50');
    const running = tasks('19:12:33', '13:41:11', '11:58:50');
    const agents = (label: string) => ({ type: 'screen',
        content: '  ● Agent(self: Fix layout) · Running command\n──────\n? for shortcuts\x1b[30Cauto · Gemini · ' + label + ' · /agents · 2 task(s) · /tasks\n' });
    const events = (...values: unknown[]) => runInDurableObject(stub, async (instance, state) => {
        const session = instance as unknown as {
            handleEvent(event: unknown): Promise<void>;
            notifyCompletion(id: string, recipients: string[], dismiss?: boolean): void;
            alarm(): Promise<void>;
        };
        const notify = vi.spyOn(session, 'notifyCompletion').mockImplementation(() => {});
        try {
            for (const event of values) {
                if (event === 'settle') {
                    const alarm = await state.storage.getAlarm();
                    expect(alarm).not.toBeNull();
                    await state.storage.deleteAlarm();
                    const now = vi.spyOn(Date, 'now').mockReturnValue(alarm! + 1);
                    try { await session.alarm(); } finally { now.mockRestore(); }
                } else {
                    await session.handleEvent(typeof event === 'string' ? { type: 'state', state: event } : event);
                }
            }
            return notify.mock.calls.filter(([, , dismiss]) => !dismiss).map(([, recipients]) => recipients.sort());
        } finally { notify.mockRestore(); }
    });
    try {
        await events(servers);
        const answer = await stub.fetch('https://internal/answer', { method: 'POST', headers: { 'X-Answer-Mobile-Id': 'phone' },
            body: JSON.stringify({ text: 'Fix the reader and run tests', phone_prompt: true }) });
        expect(await answer.json()).toMatchObject({ ok: true });
        // The desktop sends complete before the screen showing the new background test.
        expect(await events('thinking', 'complete', running, 'settle')).toEqual([]);
        const open = async () => (await stub.fetch('https://internal/viewer-active?interaction=1', { method: 'POST' })).text();
        await open();
        await evictDurableObject(stub);
        // A second test can replace the first. Permission dialogs belong to the same turn.
        expect(await events('thinking', 'permission', 'thinking', 'complete',
            tasks('19:15:03', '11:58:50'), 'settle')).toEqual([]);
        // The task disappears and Antigravity resumes working before the alert goes out.
        expect(await events(servers, 'thinking', 'settle')).toEqual([]);
        // The active agents panel replaces command rows even with both servers still up.
        expect(await events('complete', agents('2 subagents'), 'settle')).toEqual([]);
        expect(await events('thinking', 'complete', agents('1 subagent'), 'settle')).toEqual([]);
        expect(await events('thinking', 'complete', servers, 'settle', 'complete', servers)).toEqual([['phone']]);

        await (await stub.fetch('https://internal/completion-preference', { method: 'POST',
            headers: { 'X-Mobile-Id': 'watcher' }, body: JSON.stringify({ mode: 'all' }) })).text();
        expect(await events('thinking', 'waiting_on_tasks', running)).toEqual([]);
        expect(await events('complete', servers, 'settle')).toEqual([['watcher']]);
        expect(await events('thinking', 'complete', running, 'settle', servers, 'settle')).toEqual([['watcher']]);
        expect(await events('thinking', 'complete', { type: 'user_input' }, 'settle')).toEqual([]);
        expect(await events('thinking', 'complete', 'interrupted', 'settle')).toEqual([]);
        await events('thinking', 'complete', servers);
        await open();
        expect(await events('settle')).toEqual([]);
        expect(await events('thinking', 'complete', { type: 'screen', content: 'Tests passed' }, 'settle')).toEqual([['watcher']]);
    } finally { desktop.close(); }
});

it('sends one private completion alert per turn to the selected linked phone only', async () => {
    const group = 'completion-push', id = 'completed';
    for (const [name, accountGroup, digit] of [['watcher', group, '4'], ['quiet', group, '5'], ['outsider', 'another', '6']]) {
        const device = await pairedMobile(name, accountGroup);
        await registerPush(device.request('/api/mobile/push', { platform: 'ios', token: digit.repeat(64), environment: 'sandbox' }), testEnv);
    }
    const { account } = await appleCredentials('COMPLETION');
    const pushEnv = { ...testEnv, APNS_CREDENTIALS: JSON.stringify(account) };
    const send = vi.spyOn(globalThis, 'fetch').mockResolvedValue(new Response(null, { status: 200 }));
    try {
        const notify = () => notifyMobileCompletion(pushEnv, group, id, 'turn-1', ['watcher', 'outsider'], 'Secret title');
        await Promise.all([notify(), notify()]);
        expect(send).toHaveBeenCalledTimes(1);
        const [url, options] = send.mock.calls[0];
        expect(String(url)).toContain('4'.repeat(64));
        expect(new Headers(options?.headers).get('apns-collapse-id')).toBe('done:' + id);
        expect(String(options?.body)).not.toContain('Secret title');
        const payload = JSON.parse(String(options?.body));
        expect(payload).toMatchObject({ completed_session_id: id, completion_id: 'turn-1', aps: { alert: { title: 'Turn complete' }, sound: 'default' } });
        expect(payload).not.toHaveProperty('session_id');
        expect(await testEnv.DB.prepare('SELECT kind, status FROM notification_deliveries WHERE session_id = ?').bind(id).first())
            .toEqual({ kind: 'completion', status: 'accepted' });
        await notifyMobileCompletion(pushEnv, group, id, 'turn-1', ['watcher'], 'Secret title', true);
        expect(send).toHaveBeenCalledTimes(2);
        const [, clear] = send.mock.calls[1];
        expect(new Headers(clear?.headers).get('apns-push-type')).toBe('background');
        expect(JSON.parse(String(clear?.body))).toEqual({
            clear_completed_session_id: id, completion_id: 'turn-1', aps: { 'content-available': 1 },
        });
    } finally { send.mockRestore(); }
});

it('pushes only transitions that create, update, or clear pending attention', async () => {
    const stub = testEnv.SESSION.get(testEnv.SESSION.idFromName('mobile-attention-transitions'));
    await runInDurableObject(stub, async instance => {
        const session = instance as unknown as { handleEvent(event: unknown): Promise<void>; notifyMobileAttention(): void };
        const notify = vi.spyOn(session, 'notifyMobileAttention').mockImplementation(() => {});
        try {
            for (const state of ['thinking', 'complete', 'ready', 'thinking']) {
                await session.handleEvent({ type: 'state', state });
            }
            expect(notify).not.toHaveBeenCalled();
            await session.handleEvent({ type: 'state', state: 'permission' });
            expect(notify).toHaveBeenCalledTimes(1);
            await session.handleEvent({ type: 'prompt', prompt: { prompt_type: 'permission', tool_name: 'Bash', options: [] } });
            expect(notify).toHaveBeenCalledTimes(2);
            await session.handleEvent({ type: 'state', state: 'thinking' });
            expect(notify).toHaveBeenCalledTimes(3);
            await session.handleEvent({ type: 'state', state: 'complete' });
            expect(notify).toHaveBeenCalledTimes(3);
        } finally {
            notify.mockRestore();
        }
    });
});

it('retries transient delivery failures with a limit and leaves permanent errors alone', async () => {
    const group = 'retry-group';
    for (const name of ['recover', 'persistent', 'permanent', 'quota', 'retry-after']) {
        const mobile = await pairedMobile(`retry-${name}`, group);
        await registerPush(mobile.request('/api/mobile/push', { platform: 'android', token: `firebase-retry-token-${name}` }), testEnv);
    }
    const keys = await crypto.subtle.generateKey({ name: 'RSASSA-PKCS1-v1_5', modulusLength: 2048,
        publicExponent: new Uint8Array([1, 0, 1]), hash: 'SHA-256' }, true, ['sign', 'verify']) as CryptoKeyPair;
    const der = new Uint8Array(await crypto.subtle.exportKey('pkcs8', keys.privateKey));
    const account = { project_id: 'test-project', client_email: 'retry@firebase.example',
        private_key: `-----BEGIN PRIVATE KEY-----\n${btoa(String.fromCharCode(...der))}\n-----END PRIVATE KEY-----` };
    const calls = new Map<string, number>();
    const fetch = vi.spyOn(globalThis, 'fetch').mockImplementation(async (input, init) => {
        if (String(input) === 'https://oauth2.googleapis.com/token') return Response.json({ access_token: 'retry-access', expires_in: 3600 });
        const { message } = JSON.parse(String(init?.body));
        const token = message.token as string;
        const attempt = (calls.get(token) || 0) + 1;
        calls.set(token, attempt);
        expect(init?.signal).toBeInstanceOf(AbortSignal);
        if (token.endsWith('-recover')) {
            return Response.json({}, { status: attempt < 3 ? 503 : 200 });
        }
        if (token.endsWith('-retry-after')) return Response.json({}, { status: 503, headers: { 'Retry-After': '60' } });
        const status = token.endsWith('-persistent') ? 503 : token.endsWith('-quota') ? 429 : 400;
        return Response.json({ error: {} }, { status });
    });
    try {
        await expect(notifyMobilePrompt({ ...testEnv, FIREBASE_SERVICE_ACCOUNT: JSON.stringify(account) }, group, 'retry-session')).rejects.toBeInstanceOf(AggregateError);
        expect(Object.fromEntries(calls)).toEqual({
            'firebase-retry-token-recover': 3, 'firebase-retry-token-persistent': 3,
            'firebase-retry-token-permanent': 1, 'firebase-retry-token-quota': 1, 'firebase-retry-token-retry-after': 1,
        });
    } finally {
        fetch.mockRestore();
    }
}, 10000);


it.each([false, true])('does not recreate a cleared structured question after answering (thinking transition: %s)', async thinking => {
    const stub = testEnv.SESSION.get(testEnv.SESSION.idFromName(`mobile-cleared-prompt-${thinking}`));
    const response = await stub.fetch('https://internal/connect', { headers: { Upgrade: 'websocket' } });
    const desktop = response.webSocket!;
    desktop.accept();
    const snapshot = async () => (await stub.fetch('https://internal/snapshot')).json<{ prompt: unknown; attention_pending: boolean; prompt_revision: number; state: string }>();
    const prompt = { prompt_type: 'question', questions: [{ question: 'Choose?', options: [{ label: 'First', value: '1' }] }] };
    const event = (value: unknown) => desktop.send(JSON.stringify(value));
    try {
        event({ type: 'stats', prompts: 1 });
        event({ type: 'state', state: 'question' });
        event({ type: 'prompt', prompt });
        await expect.poll(async () => (await snapshot()).prompt).toEqual(prompt);
        const revision = (await snapshot()).prompt_revision;
        const answered = await stub.fetch('https://internal/answer', { method: 'POST',
            body: JSON.stringify({ text: 'First', expected_prompt_revision: revision }) });
        expect(answered.status).toBe(200);
        await answered.text();
        if (thinking) event({ type: 'state', state: 'thinking' });
        event({ type: 'prompt', prompt: null });
        event({ type: 'state', state: 'question' });
        await expect.poll(async () => (await snapshot()).prompt_revision).toBeGreaterThan(revision);
        await expect.poll(async () => (await snapshot()).state).toBe('question');
        expect(await snapshot()).toMatchObject({ prompt: null, attention_pending: false });
        await evictDurableObject(stub);
        expect(await snapshot()).toMatchObject({ prompt: null, attention_pending: false });
        const stale = await stub.fetch('https://internal/answer', { method: 'POST',
            body: JSON.stringify({ text: 'Ghost reply', expected_prompt_revision: (await snapshot()).prompt_revision }) });
        expect(stale.status).toBe(409);
        await stale.text();

        // A new structured page is still actionable in the same assistant turn.
        const nextPrompt = { ...prompt, current_question: 1 };
        event({ type: 'prompt', prompt: nextPrompt });
        await expect.poll(async () => (await snapshot()).prompt).toEqual(nextPrompt);
        expect((await snapshot()).attention_pending).toBe(true);
        event({ type: 'prompt', prompt: null });
        await expect.poll(async () => (await snapshot()).attention_pending).toBe(false);

        // A new user turn can genuinely ask an unstructured question.
        event({ type: 'state', state: 'thinking' });
        event({ type: 'stats', prompts: 2 });
        event({ type: 'state', state: 'question' });
        await expect.poll(async () => (await snapshot()).attention_pending).toBe(true);
        expect((await snapshot()).prompt).toBeNull();
    } finally {
        desktop.close();
    }
});

it('keeps pre-upgrade accepted questions resolved when their structured prompt is already gone', async () => {
    const stub = testEnv.SESSION.get(testEnv.SESSION.idFromName('mobile-legacy-answered'));
    await runInDurableObject(stub, async (_instance, state) => {
        await state.storage.put('persistentState', {
            sessionId: '', state: 'question', currentPrompt: null,
            promptRevision: 6, answeredRevision: 4,
        });
    });
    await evictDurableObject(stub);
    const snapshot = await (await stub.fetch('https://internal/snapshot')).json();
    expect(snapshot).toMatchObject({ prompt: null, prompt_revision: 6, attention_pending: false });
    const diagnostics = await (await stub.fetch('https://internal/state')).json();
    expect(diagnostics).toMatchObject({ unstructured_attention_blocked: true, answered_prompt_revision: 4, attention_prompt_count: null });
});

it('registers Apple environments and silent defaults, rejecting invalid tokens', async () => {
    const mobile = await pairedMobile('apple-registration');
    const register = (body: unknown) => registerPush(mobile.request('/api/mobile/push', body), testEnv);
    expect((await register({ platform: 'ios', token: 'a'.repeat(64), environment: 'sandbox' })).status).toBe(200);
    expect(await testEnv.DB.prepare('SELECT platform, environment, sound, supports_filter FROM mobile_push_tokens WHERE mobile_id = ?')
        .bind('apple-registration').first()).toEqual({ platform: 'ios', environment: 'sandbox', sound: 0, supports_filter: 0 });
    expect((await register({ platform: 'ios', token: 'b'.repeat(64), environment: 'production', sound: true, supports_filter: true })).status).toBe(200);
    expect(await testEnv.DB.prepare('SELECT token, environment, sound, supports_filter FROM mobile_push_tokens WHERE mobile_id = ?')
        .bind('apple-registration').first()).toEqual({ token: 'b'.repeat(64), environment: 'production', sound: 1, supports_filter: 1 });
    for (const body of [
        { token: 'not-a-device-token', environment: 'sandbox' },
        { token: 'b'.repeat(64), environment: 'unknown' },
        { token: 'b'.repeat(64), environment: 'sandbox', sound: 'false' },
        { token: 'b'.repeat(64), environment: 'sandbox', supports_filter: 'true' },
    ]) expect((await register({ platform: 'ios', ...body })).status).toBe(400);
    expect((await register({ platform: 'android', token: 'firebase-migrated-device-token' })).status).toBe(200);
    expect(await testEnv.DB.prepare('SELECT platform, environment, sound, supports_filter FROM mobile_push_tokens WHERE mobile_id = ?')
        .bind('apple-registration').first()).toEqual({ platform: 'android', environment: 'production', sound: 0, supports_filter: 0 });
});

async function appleCredentials(keyId: string) {
    const keys = await crypto.subtle.generateKey({ name: 'ECDSA', namedCurve: 'P-256' }, true, ['sign', 'verify']) as CryptoKeyPair;
    const der = new Uint8Array(await crypto.subtle.exportKey('pkcs8', keys.privateKey));
    return { keys, account: { team_id: 'TEAM', key_id: keyId, topic: 'com.newsblur.crabigator',
        private_key: `-----BEGIN PRIVATE KEY-----\n${btoa(String.fromCharCode(...der))}\n-----END PRIVATE KEY-----` } };
}

it('signs Apple alerts and sends silent background refreshes for resolution', async () => {
    const { sendApplePush } = await import('../src/apple-push');
    const { keys, account } = await appleCredentials('APPLE_TEST');
    const appleEnv = { ...testEnv, APNS_CREDENTIALS: JSON.stringify(account) };
    const device = { mobile_id: 'apple-registration', token: 'c'.repeat(64), environment: 'sandbox', sound: 0 };
    const calls: { headers: Headers; body: Record<string, any>; url: string }[] = [];
    const mocked = vi.spyOn(globalThis, 'fetch').mockImplementation(async (input, init) => {
        calls.push({ headers: new Headers(init?.headers), body: JSON.parse(String(init?.body)), url: String(input) });
        return new Response(null, { status: 200 });
    });
    try {
        await sendApplePush(appleEnv, device, 'apple-session', { pending: true, revision: 7 });
        await sendApplePush(appleEnv, { ...device, environment: 'production' }, 'apple-session', { pending: false, revision: 8 });
        await sendApplePush(appleEnv, { ...device, question_sound: 1 }, 'apple-session', { pending: true, question: true, revision: 9 });
        await sendApplePush(appleEnv, { ...device, question_sound: 1 }, 'apple-session', { pending: true, question: true, update: true, revision: 10 });
        await sendApplePush(appleEnv, { ...device, supports_filter: 1 }, 'apple-session', { pending: false, revision: 11 });
        await sendApplePush({ ...appleEnv, APNS_DISMISS_FILTER: '0' }, { ...device, supports_filter: 1 }, 'apple-session', { pending: false, revision: 12 });
        expect(calls[2].body.aps.sound).toBe('default');
        expect(calls[2].body.question).toBe(true);
        expect(calls[0].url).toContain('api.sandbox.push.apple.com');
        expect(calls[0].headers.get('apns-push-type')).toBe('alert');
        expect(calls[0].headers.get('apns-topic')).toBe('com.newsblur.crabigator');
        expect(calls[0].body.aps['mutable-content']).toBe(1);
        expect(calls[0].body.aps['content-available']).toBeUndefined();
        expect(calls[0].body.aps.sound).toBeUndefined();
        expect(calls[0].body.session_id).toBe('apple-session');
        expect(calls[0].body.resolved_revision).toBeUndefined();
        const jwt = calls[0].headers.get('authorization')!.slice(7).split('.');
        const signature = Uint8Array.from(atob(jwt[2].replace(/-/g, '+').replace(/_/g, '/')), c => c.charCodeAt(0));
        expect(await crypto.subtle.verify({ name: 'ECDSA', hash: 'SHA-256' }, keys.publicKey, signature, new TextEncoder().encode(jwt.slice(0, 2).join('.')))).toBe(true);
        expect(calls[1].url).toContain('api.push.apple.com');
        expect(calls[1].headers.get('apns-push-type')).toBe('background');
        expect(calls[1].headers.get('apns-priority')).toBe('5');
        expect(calls[1].body.aps).toEqual({ 'content-available': 1 });
        expect(calls[1].body.resolved_revision).toBe(8);
        // Passive page update replaces the card silently without sound.
        expect(calls[3].headers.get('apns-push-type')).toBe('alert');
        expect(calls[3].headers.get('apns-priority')).toBe('10');
        expect(calls[3].body.aps['interruption-level']).toBe('passive');
        expect(calls[3].body.aps.sound).toBeUndefined();
        expect(calls[3].body.silent_update).toBe(true);
        // Filtered dismissal sends a mutable passive alert when the build opts in.
        expect(calls[4].headers.get('apns-push-type')).toBe('alert');
        expect(calls[4].headers.get('apns-priority')).toBe('10');
        expect(calls[4].body.aps['mutable-content']).toBe(1);
        expect(calls[4].body.aps['interruption-level']).toBe('passive');
        expect(calls[4].body.dismiss).toBe(true);
        expect(calls[4].body.resolved_revision).toBe(11);
        // Server kill switch forces background fallback even for opted-in builds.
        expect(calls[5].headers.get('apns-push-type')).toBe('background');
        expect(calls[5].body.dismiss).toBeUndefined();
        expect(calls[5].body.resolved_revision).toBe(12);
    } finally { mocked.mockRestore(); }
});

it.each([false, true])('keeps a queued resolution unless a new question arrives (new question: %s)', async newQuestion => {
    const group = `resolution-race-${newQuestion}`, sessionId = `${group}-session`;
    const mobile = await pairedMobile(group, group);
    await registerPush(mobile.request('/api/mobile/push', {
        platform: 'ios', token: (newQuestion ? 'a1' : 'b2').repeat(32), environment: 'sandbox',
    }), testEnv);
    const { account } = await appleCredentials('RESOLUTION_RACE');
    let reads = 0;
    const pushEnv = { ...testEnv, APNS_CREDENTIALS: JSON.stringify(account), SESSION: {
        idFromName: (name: string) => testEnv.SESSION.idFromName(name),
        get: () => ({ fetch: async () => {
            reads++;
            // The prompt clears first; thinking advances the revision while the
            // delivery is being reserved. It does not queue a second dismissal.
            return Response.json({ attention_pending: reads > 1 && newQuestion, desktop_connected: true,
                notification_id: 'answered-question', notification_prompt: null,
                prompt_revision: reads === 1 ? 7 : 8, title: 'Session' });
        } }),
    } as unknown as Env['SESSION'] };
    const calls: Record<string, any>[] = [];
    const mocked = vi.spyOn(globalThis, 'fetch').mockImplementation(async (_input, init) => {
        calls.push(JSON.parse(String(init?.body)));
        return new Response(null, { status: 200 });
    });
    try {
        await notifyMobilePrompt(pushEnv, group, sessionId);
        expect(reads).toBe(2);
        expect(calls).toEqual(newQuestion ? [] : [{
            aps: { 'content-available': 1 }, session_id: sessionId, resolved_revision: 8,
        }]);
    } finally { mocked.mockRestore(); }
});

it('continues Apple delivery when Firebase authentication fails', async () => {
    const group = 'provider-isolation';
    const apple = await pairedMobile('isolation-apple', group), android = await pairedMobile('isolation-android', group);
    await registerPush(apple.request('/api/mobile/push', { platform: 'ios', token: 'd'.repeat(64), environment: 'sandbox' }), testEnv);
    await registerPush(android.request('/api/mobile/push', { platform: 'android', token: 'isolation-android-token' }), testEnv);
    const { account } = await appleCredentials('ISOLATION');
    const mocked = vi.spyOn(globalThis, 'fetch').mockResolvedValue(new Response(null, { status: 200 }));
    try {
        await expect(notifyMobilePrompt({ ...testEnv, APNS_CREDENTIALS: JSON.stringify(account), FIREBASE_SERVICE_ACCOUNT: '{invalid' }, group, 'isolation-session')).rejects.toBeInstanceOf(AggregateError);
        expect(mocked).toHaveBeenCalledOnce();
        expect(String(mocked.mock.calls[0][0])).toContain('api.sandbox.push.apple.com');
    } finally { mocked.mockRestore(); }
});

it('spawns only on the selected desktop and rejects another account or invalid inputs', async () => {
    const owner = await pairedMobile('spawn-owner', 'spawn-group');
    const stranger = await pairedMobile('spawn-stranger', 'spawn-other-group');
    const ids = ['spawn-selected', 'spawn-unselected'];
    const desktops: WebSocket[] = [];
    const received: CloudToDesktopMessage[][] = [[], []];
    for (const [index, id] of ids.entries()) {
        await testEnv.DB.prepare('INSERT INTO sessions (id, device_id, client_session_id, cwd, platform) VALUES (?, ?, ?, ?, ?)')
            .bind(id, 'spawn-owner-desktop', id, '/test/project', 'codex').run();
        const stub = testEnv.SESSION.get(testEnv.SESSION.idFromName(id));
        const response = await stub.fetch('https://internal/connect', { headers: { Upgrade: 'websocket' } });
        const socket = response.webSocket!;
        socket.accept();
        socket.addEventListener('message', event => { received[index].push(JSON.parse(String(event.data))); });
        desktops.push(socket);
    }
    try {
        const path = '/api/sessions/spawn-selected/spawn';
        const body = { cwd: '/test/project with spaces', platform: 'codex' };
        expect((await spawnOnSessionDesktop(stranger.request(path, body), testEnv, ids[0])).status).toBe(403);
        expect((await spawnOnSessionDesktop(owner.request(path, { ...body, cwd: 'relative' }), testEnv, ids[0])).status).toBe(400);
        expect((await spawnOnSessionDesktop(owner.request(path, { ...body, platform: 'shell' }), testEnv, ids[0])).status).toBe(400);
        expect((await spawnOnSessionDesktop(owner.request(path, { ...body, platform: ['codex'] }), testEnv, ids[0])).status).toBe(400);
        const before = Math.floor(Date.now() / 1000);
        const response = await spawnOnSessionDesktop(owner.request(path, body), testEnv, ids[0]);
        expect(response.status).toBe(200);
        const { requested_at } = await response.json() as { requested_at: number };
        expect(requested_at).toBeGreaterThanOrEqual(before);
        expect(requested_at).toBeLessThanOrEqual(Math.floor(Date.now() / 1000));
        await expect.poll(() => received[0].filter(m => m.type === 'spawn')).toEqual([{ type: 'spawn', ...body }]);
        expect(received[1].filter(m => m.type === 'spawn')).toEqual([]);
    } finally {
        for (const socket of desktops) socket.close();
    }
});

it('resolves connected panels after an answer and never replays the consumed prompt', async () => {
    const stub = testEnv.SESSION.get(testEnv.SESSION.idFromName('mobile-panel-resolution'));
    const desktop = (await stub.fetch('https://internal/connect', { headers: { Upgrade: 'websocket' } })).webSocket!;
    desktop.accept();
    const events: unknown[] = [];
    const connectViewer = async () => {
        const viewer = (await stub.fetch('https://internal/events', { headers: { Upgrade: 'websocket' } })).webSocket!;
        viewer.addEventListener('message', event => { events.push(JSON.parse(String(event.data))); });
        viewer.accept();
        return viewer;
    };
    const snapshot = async () => (await stub.fetch('https://internal/snapshot')).json<{ prompt_revision: number; attention_pending: boolean }>();
    let viewer = await connectViewer();
    const prompt = { prompt_type: 'question', questions: [{ question: 'Where?', options: [{ label: 'Here', value: '1' }] }] };
    try {
        desktop.send(JSON.stringify({ type: 'state', state: 'question' }));
        desktop.send(JSON.stringify({ type: 'prompt', prompt }));
        await expect.poll(() => events).toContainEqual({ type: 'prompt', prompt });
        events.length = 0;
        const reply = await stub.fetch('https://internal/answer', { method: 'POST',
            body: JSON.stringify({ text: 'Here', expected_prompt_revision: (await snapshot()).prompt_revision }) });
        expect(reply.status).toBe(200);
        await reply.text();
        await expect.poll(() => events).toContainEqual({ type: 'prompt', prompt: null });
        viewer.close(); events.length = 0;
        viewer = await connectViewer();
        // A later screen frame fences the initial event replay on this socket.
        desktop.send(JSON.stringify({ type: 'screen', content: 'Answer accepted' }));
        await expect.poll(() => events).toContainEqual({ type: 'screen', content: 'Answer accepted' });
        expect(events).not.toContainEqual({ type: 'prompt', prompt });
        // A new question answered locally must clear the same connected panel.
        desktop.send(JSON.stringify({ type: 'prompt', prompt: { ...prompt, current_question: 1 } }));
        await expect.poll(async () => (await snapshot()).attention_pending).toBe(true);
        events.length = 0;
        desktop.send(JSON.stringify({ type: 'prompt', prompt: null }));
        await expect.poll(() => events).toContainEqual({ type: 'prompt', prompt: null });
        expect((await snapshot()).attention_pending).toBe(false);
    } finally { viewer.close(); desktop.close(); }
});

it('alerts a dashboard viewer once per new question even with no session card open', async () => {
    const group = 'browser-alerts', id = 'browser-question';
    const stub = testEnv.SESSION.get(testEnv.SESSION.idFromName(id));
    const list = testEnv.SESSION_LIST.get(testEnv.SESSION_LIST.idFromName('global'));
    const viewer = (await list.fetch('https://internal/subscribe?group_id=' + group, { headers: { Upgrade: 'websocket' } })).webSocket!;
    viewer.accept();
    const alerts: string[] = [];
    viewer.addEventListener('message', e => {
        const event = JSON.parse(String(e.data));
        if (event.type === 'question') alerts.push(event.session.id);
    });
    const desktop = (await stub.fetch('https://internal/connect?sessionId=' + id + '&group_id=' + group + '&device_name=Desk',
        { headers: { Upgrade: 'websocket' } })).webSocket!;
    desktop.accept();
    const send = (event: unknown) => desktop.send(JSON.stringify(event));
    try {
        send({ type: 'state', state: 'permission' });
        send({ type: 'state', state: 'question' });
        await expect.poll(() => alerts.length).toBe(1);
        const prompt = { prompt_type: 'question', questions: [{ question: 'Which folder?', options: [] }] };
        send({ type: 'prompt', prompt });
        send({ type: 'prompt', prompt: { ...prompt, cursor: 1 } });
        send({ type: 'prompt', prompt: { ...prompt, questions: [{ question: 'Which assistant?', options: [] }] } });
        await expect.poll(() => alerts).toEqual([id, id]);
    } finally { viewer.close(); desktop.close(); }
});

it('sends one Apple alert while answering locally, across concurrent sends and hibernation', async () => {
    const group = 'dedupe-group', sessionId = 'dedupe-session';
    const owner = await pairedMobile('dedupe-ipad', group);
    const outsider = await pairedMobile('dedupe-outsider', 'other-dedupe-group');
    await registerPush(owner.request('/api/mobile/push', { platform: 'ios', token: 'e'.repeat(64), environment: 'sandbox' }), testEnv);
    const { account } = await appleCredentials('DEDUPE');
    const pushEnv = { ...testEnv, APNS_CREDENTIALS: JSON.stringify(account) };
    const stub = testEnv.SESSION.get(testEnv.SESSION.idFromName(sessionId));
    const desktop = (await stub.fetch('https://internal/connect', { headers: { Upgrade: 'websocket' } })).webSocket!;
    desktop.accept();
    const event = async (value: unknown) => runInDurableObject(stub, async instance => {
        await (instance as unknown as { handleEvent(value: unknown): Promise<void> }).handleEvent(value);
    });
    const snapshot = async () => (await stub.fetch('https://internal/snapshot')).json<{ notification_id: string; prompt_revision: number }>();
    const calls: { type: string; silentUpdate: boolean }[] = [];
    const mocked = vi.spyOn(globalThis, 'fetch').mockImplementation(async (_input, init) => {
        const body = JSON.parse(String(init?.body));
        calls.push({ type: new Headers(init?.headers).get('apns-push-type')!, silentUpdate: Boolean(body.silent_update) });
        return new Response(null, { status: 200, headers: { 'apns-id': 'apple-receipt-id' } });
    });
    const notify = () => notifyMobilePrompt(pushEnv, group, sessionId);
    const prompt = { prompt_type: 'question', questions: [{ question: 'Choose?', options: [{ label: 'Here', value: '1' }], multi_select: true }] };
    try {
        await event({ type: 'stats', prompts: 1 });
        await event({ type: 'state', state: 'question' });
        const original = await snapshot();
        // A previous task lost the race with a temporary prompt clear before it
        // reached APNs. It must not permanently suppress the returning question.
        await testEnv.DB.prepare(`INSERT INTO notification_deliveries
            (id, group_id, session_id, mobile_id, platform, environment, notification_key, kind,
             prompt_revision, status, created_at) VALUES (?, ?, ?, ?, 'ios', 'sandbox', ?, 'alert', ?, 'superseded', ?)`)
            .bind('unsent-reservation', group, sessionId, 'dedupe-ipad', original.notification_id,
                original.prompt_revision, Date.now()).run();
        await Promise.all([notify(), notify(), notify()]);
        await event({ type: 'prompt', prompt });
        await notify();
        // Cursor, checkbox and typed-text edits must not push again.
        for (const edit of [{ cursor_row: 2 }, { checked: [1] }, { custom_text: 'My answer' }]) {
            await event({ type: 'prompt', prompt: { ...prompt, ...edit } });
            await notify();
        }
        expect(calls).toEqual([{ type: 'alert', silentUpdate: false }]);
        // Advancing to another question page or Review sends a passive in-place update.
        for (const edit of [{ current_question: 1 }, { review: [{ question: 'Choose?', answer: 'Here' }] }]) {
            await event({ type: 'prompt', prompt: { ...prompt, ...edit } });
            await notify();
        }
        expect((await snapshot()).notification_id).toBe(original.notification_id);
        expect((await snapshot()).prompt_revision).toBeGreaterThan(original.prompt_revision);
        await evictDurableObject(stub);
        await notify();
        expect(calls).toEqual([
            { type: 'alert', silentUpdate: false },
            { type: 'alert', silentUpdate: true },
            { type: 'alert', silentUpdate: true },
        ]);
        await event({ type: 'prompt', prompt: null });
        await notify();
        expect(calls).toEqual([
            { type: 'alert', silentUpdate: false },
            { type: 'alert', silentUpdate: true },
            { type: 'alert', silentUpdate: true },
            { type: 'background', silentUpdate: false },
        ]);
        // A transient repaint of the same question must not alert or update again.
        await event({ type: 'prompt', prompt });
        await notify();
        expect(calls).toEqual([
            { type: 'alert', silentUpdate: false },
            { type: 'alert', silentUpdate: true },
            { type: 'alert', silentUpdate: true },
            { type: 'background', silentUpdate: false },
        ]);
        await event({ type: 'prompt', prompt: { ...prompt, questions: [{ question: 'A different question?', options: [] }] } });
        await notify();
        expect(calls).toHaveLength(5);
        expect(calls[4]).toEqual({ type: 'alert', silentUpdate: false });
        // The same wording on a later user turn is a new request.
        await event({ type: 'state', state: 'thinking' });
        await event({ type: 'stats', prompts: 2 });
        await event({ type: 'prompt', prompt });
        await event({ type: 'state', state: 'question' });
        await notify();
        expect(calls).toHaveLength(6);
        expect(calls[5]).toEqual({ type: 'alert', silentUpdate: false });
        const history = await (await notificationHistory(owner.request('/api/mobile/notifications'), testEnv)).json<any>();
        expect(history.notifications).toHaveLength(6);
        for (const row of history.notifications) {
            expect(row).toMatchObject({ status: 'accepted', mobile_id: 'dedupe-ipad', session_id: sessionId });
            expect(row.attempts).toHaveLength(1);
            expect(row.attempts[0]).toMatchObject({ status: 'accepted', http_status: 200, provider_id: 'apple-receipt-id' });
        }
        expect(JSON.stringify(history)).not.toContain('e'.repeat(64));
        const foreign = await (await notificationHistory(outsider.request('/api/mobile/notifications'), testEnv)).json<any>();
        expect(foreign.notifications).toEqual([]);
        const older = await (await notificationHistory(owner.request(`/api/mobile/notifications?before=${history.notifications[1].cursor}`), testEnv)).json<any>();
        expect(older.notifications.map((row: { id: string }) => row.id)).toEqual(history.notifications.slice(2).map((row: { id: string }) => row.id));
        const absentDevice = await (await notificationHistory(owner.request('/api/mobile/notifications?mobile_id=someone-else'), testEnv)).json<any>();
        expect(absentDevice.notifications).toEqual([]);
        expect((await notificationHistory(new Request('https://example.com/api/mobile/notifications'), testEnv)).status).toBe(401);
    } finally { mocked.mockRestore(); desktop.close(); }
});

it.each([false, true])('alerts on a permission that becomes a question with question sound %s', async questionSound => {
    const group = 'kind-flip-group-' + questionSound, sessionId = group + '-session';
    const owner = await pairedMobile(group + '-phone', group);
    await registerPush(owner.request('/api/mobile/push', { platform: 'ios', token: (questionSound ? '8' : 'd').repeat(64), environment: 'sandbox', question_sound: questionSound }), testEnv);
    const { account } = await appleCredentials('KINDFLIP');
    const pushEnv = { ...testEnv, APNS_CREDENTIALS: JSON.stringify(account) };
    const stub = testEnv.SESSION.get(testEnv.SESSION.idFromName(sessionId));
    const desktop = (await stub.fetch('https://internal/connect', { headers: { Upgrade: 'websocket' } })).webSocket!;
    desktop.accept();
    const event = async (value: unknown) => runInDurableObject(stub, async instance => {
        await (instance as unknown as { handleEvent(value: unknown): Promise<void> }).handleEvent(value);
    });
    const calls: string[] = [];
    const sounds: unknown[] = [];
    const mocked = vi.spyOn(globalThis, 'fetch').mockImplementation(async (_input, init) => {
        sounds.push(JSON.parse(String(init?.body)).aps.sound);
        calls.push(new Headers(init?.headers).get('apns-push-type')!);
        return new Response(null, { status: 200, headers: { 'apns-id': 'apple-receipt-id' } });
    });
    const notify = () => notifyMobilePrompt(pushEnv, group, sessionId);
    const prompt = { prompt_type: 'question', questions: [{ question: 'Which room?', options: [{ label: 'Third floor', value: '1' }] }] };
    try {
        await event({ type: 'stats', prompts: 1 });
        await event({ type: 'state', state: 'thinking' });
        // Older desktops read the dialog's "Esc to cancel" before the hook.
        await event({ type: 'state', state: 'permission' });
        await event({ type: 'prompt', prompt: null });
        await notify();
        await event({ type: 'state', state: 'question' });
        await event({ type: 'prompt', prompt });
        await notify();
        expect(calls).toEqual(questionSound ? ['alert', 'alert'] : ['alert']);
        expect(sounds).toEqual(questionSound ? [undefined, 'default'] : [undefined]);
        calls.length = 0;
        await event({ type: 'state', state: 'thinking' });
        await notify();
        // Once a request without content is answered, a permission request
        // in the same turn is new.
        await event({ type: 'stats', prompts: 2 });
        await event({ type: 'state', state: 'question' });
        await notify();
        await event({ type: 'state', state: 'thinking' });
        await notify();
        await event({ type: 'state', state: 'permission' });
        await notify();
        expect(calls).toEqual(['background', 'alert', 'background', 'alert']);
        calls.length = 0;
        // Sequential questions in the same turn also alert again after the prior
        // unstructured question closes, both unstructured and structured.
        await event({ type: 'state', state: 'thinking' });
        await notify();
        await event({ type: 'stats', prompts: 3 });
        await event({ type: 'state', state: 'question' });
        await notify();
        await event({ type: 'state', state: 'thinking' });
        await notify();
        await event({ type: 'state', state: 'question' });
        await notify();
        await event({ type: 'state', state: 'thinking' });
        await notify();
        await event({ type: 'state', state: 'question' });
        await event({ type: 'prompt', prompt });
        await notify();
        expect(calls).toEqual(['background', 'alert', 'background', 'alert', 'background', 'alert']);
    } finally { mocked.mockRestore(); desktop.close(); }
});

it.each(['ios', 'android'])('records unknown %s outcomes without resending', async platform => {
    const group = `unknown-push-group-${platform}`, sessionId = `unknown-push-session-${platform}`;
    const owner = await pairedMobile(`unknown-${platform}`, group);
    await registerPush(owner.request('/api/mobile/push', { platform, token: platform === 'ios' ? 'f'.repeat(64) : 'unknown-android-push-token', environment: 'sandbox' }), testEnv);
    const { account } = await appleCredentials('UNKNOWN');
    const keys = await crypto.subtle.generateKey({ name: 'RSASSA-PKCS1-v1_5', modulusLength: 2048,
        publicExponent: new Uint8Array([1, 0, 1]), hash: 'SHA-256' }, true, ['sign', 'verify']) as CryptoKeyPair;
    const der = new Uint8Array(await crypto.subtle.exportKey('pkcs8', keys.privateKey));
    const firebase = { project_id: 'unknown-project', client_email: 'unknown@firebase.example',
        private_key: `-----BEGIN PRIVATE KEY-----\n${btoa(String.fromCharCode(...der))}\n-----END PRIVATE KEY-----` };
    const pushEnv = { ...testEnv, APNS_CREDENTIALS: JSON.stringify(account), FIREBASE_SERVICE_ACCOUNT: JSON.stringify(firebase) };
    let sends = 0;
    const mocked = vi.spyOn(globalThis, 'fetch').mockImplementation(async input => {
        if (String(input) === 'https://oauth2.googleapis.com/token') return Response.json({ access_token: 'unknown-test', expires_in: 3600 });
        sends++;
        throw new TypeError('Connection lost');
    });
    try {
        await expect(notifyMobilePrompt(pushEnv, group, sessionId)).rejects.toBeInstanceOf(AggregateError);
        await notifyMobilePrompt(pushEnv, group, sessionId);
        expect(sends).toBe(1);
        const history = await (await notificationHistory(owner.request('/api/mobile/notifications'), testEnv)).json<any>();
        expect(history.notifications[0]).toMatchObject({ status: 'unknown', attempts: [{ status: 'unknown', http_status: null }] });
    } finally { mocked.mockRestore(); }
});

it('shows the next page after a phone ticks boxes and continues', async () => {
    const stub = testEnv.SESSION.get(testEnv.SESSION.idFromName('mobile-multi-select-pages'));
    const desktop = (await stub.fetch('https://internal/connect', { headers: { Upgrade: 'websocket' } })).webSocket!;
    desktop.accept();
    const snapshot = async () => (await stub.fetch('https://internal/snapshot'))
        .json<{ prompt_revision: number; attention_pending: boolean; prompt: { current_question?: number; checked?: number[] } | null }>();
    const questions = [
        { question: 'Toppings?', multi_select: true, options: [{ label: 'Cheese', value: '1' }, { label: 'Olives', value: '2' }] },
        { question: 'Crust?', options: [{ label: 'Thin', value: '1' }] },
    ];
    const page = (fields: object) => desktop.send(JSON.stringify({ type: 'prompt', prompt: { prompt_type: 'question', questions, ...fields } }));
    const keys = async (steps: unknown[]) => {
        const reply = await stub.fetch('https://internal/key-sequence', { method: 'POST',
            body: JSON.stringify({ steps, expected_prompt_revision: (await snapshot()).prompt_revision }) });
        await reply.text();
        return reply.status;
    };
    try {
        desktop.send(JSON.stringify({ type: 'state', state: 'question' }));
        page({ current_question: 0, cursor_row: 1 });
        await expect.poll(async () => (await snapshot()).attention_pending).toBe(true);
        expect(await keys([{ type: 'text', text: '1' }])).toBe(200);
        expect((await snapshot()).attention_pending).toBe(false);
        page({ current_question: 0, checked: [1], cursor_row: 1 });
        await expect.poll(async () => (await snapshot()).prompt?.checked).toEqual([1]);
        expect(await keys([{ type: 'text', text: '2' }])).toBe(200);
        page({ current_question: 0, checked: [1, 2], cursor_row: 1 });
        await expect.poll(async () => (await snapshot()).prompt?.checked).toEqual([1, 2]);
        expect(await keys([{ type: 'key', key: 'down' }, { type: 'key', key: 'enter' }])).toBe(200);
        page({ current_question: 1, cursor_row: 1 });
        await expect.poll(async () => (await snapshot()).prompt?.current_question).toBe(1);
        expect((await snapshot()).attention_pending).toBe(true);
    } finally { desktop.close(); }
});

it('restores an open question clock from its original alert on upgrade', async () => {
    const id = 'old-question-clock', key = 'open-question';
    await testEnv.DB.prepare(`INSERT INTO sessions
        (id, device_id, client_session_id, cwd, platform, state, completions, completions_changed_at)
        VALUES (?, 'desktop', 'local', '/sample', 'codex', 'question', 3, 100)`).bind(id).run();
    for (const [device, milliseconds] of [['phone', 200000], ['mac', 240000]] as const) {
        await testEnv.DB.prepare(`INSERT INTO notification_deliveries
            (id, group_id, session_id, mobile_id, platform, environment, notification_key, kind, prompt_revision, created_at)
            VALUES (?, 'g', ?, ?, 'ios', 'sandbox', ?, 'alert', 1, ?)`).bind(id + device, id, device, key, milliseconds).run();
    }
    const stub = testEnv.SESSION.get(testEnv.SESSION.idFromName(id));
    await runInDurableObject(stub, async (_instance, state) => {
        await state.storage.put('persistentState', { sessionId: id, state: 'question', notificationId: key,
            notificationKind: 'question', currentPrompt: { prompt_type: 'question', questions: [{ question: 'Continue?', options: [] }] } });
    });
    await evictDurableObject(stub);
    await stub.fetch('https://internal/snapshot');
    expect(await testEnv.DB.prepare('SELECT completions_changed_at, completions FROM sessions WHERE id = ?').bind(id).first())
        .toEqual({ completions_changed_at: 200, completions: 3 });
});

it('broadcasts prompt_updated on page advance and attention_cleared on CLI answer, mobile answer, and disconnect', async () => {
    const group = 'stream-attention-group', id = 'stream-attention-session';
    const stub = testEnv.SESSION.get(testEnv.SESSION.idFromName(id));
    const list = testEnv.SESSION_LIST.get(testEnv.SESSION_LIST.idFromName('global'));
    const viewer = (await list.fetch('https://internal/subscribe?group_id=' + group, { headers: { Upgrade: 'websocket' } })).webSocket!;
    viewer.accept();
    const events: { type: string; session?: Record<string, unknown> }[] = [];
    viewer.addEventListener('message', e => { events.push(JSON.parse(String(e.data))); });
    const desktop = (await stub.fetch('https://internal/connect?sessionId=' + id + '&group_id=' + group + '&device_name=Desk',
        { headers: { Upgrade: 'websocket' } })).webSocket!;
    desktop.accept();
    const send = (event: unknown) => desktop.send(JSON.stringify(event));
    const snapshot = async () => (await stub.fetch('https://internal/snapshot')).json<{ prompt_revision: number; prompt_page: string | null; prompt_page_seq: number }>();
    const questions = [
        { question: 'First?', options: [{ label: 'One', value: '1' }] },
        { question: 'Second?', options: [{ label: 'Two', value: '2' }] },
    ];
    try {
        // 1. CLI multi-question advance Q1 -> Q2 broadcasts prompt_updated, then CLI finish broadcasts attention_cleared.
        send({ type: 'state', state: 'question' });
        send({ type: 'prompt', prompt: { prompt_type: 'question', ui: 'antigravity', current_question: 0, questions } });
        await expect.poll(async () => (await snapshot()).prompt_page).toBe('q:0');
        events.length = 0;
        send({ type: 'prompt', prompt: { prompt_type: 'question', ui: 'antigravity', current_question: 1, questions } });
        await expect.poll(() => events.find(e => e.type === 'prompt_updated')).toMatchObject({
            type: 'prompt_updated',
            session: { id, prompt_page: 'q:1' },
        });
        events.length = 0;
        send({ type: 'prompt', prompt: null });
        send({ type: 'state', state: 'thinking' });
        await expect.poll(() => events.find(e => e.type === 'attention_cleared')).toMatchObject({
            type: 'attention_cleared',
            session: { id, resolved_revision: expect.any(Number) },
        });

        // 2. Answering Q1 on mobile defers attention_cleared (intermediate), Q2 broadcasts prompt_updated,
        //    answering final Q2 broadcasts attention_cleared immediately.
        events.length = 0;
        send({ type: 'stats', prompts: 2 });
        send({ type: 'state', state: 'question' });
        send({ type: 'prompt', prompt: { prompt_type: 'question', ui: 'antigravity', current_question: 0, questions } });
        await expect.poll(async () => (await snapshot()).prompt_page).toBe('q:0');
        const q1Rev = (await snapshot()).prompt_revision;
        events.length = 0;
        const q1Reply = await stub.fetch('https://internal/key-sequence', {
            method: 'POST',
            headers: { 'X-Answer-Mobile-Id': 'iphone-1' },
            body: JSON.stringify({ steps: [{ type: 'text', text: '1' }], expected_prompt_revision: q1Rev }),
        });
        expect(q1Reply.status).toBe(200);
        await q1Reply.text();
        send({ type: 'prompt', prompt: { prompt_type: 'question', ui: 'antigravity', current_question: 1, questions } });
        await expect.poll(() => events.find(e => e.type === 'prompt_updated')).toMatchObject({
            type: 'prompt_updated',
            session: { id, prompt_page: 'q:1' },
        });
        expect(events.some(e => e.type === 'attention_cleared')).toBe(false);

        const q2Rev = (await snapshot()).prompt_revision;
        events.length = 0;
        const q2Reply = await stub.fetch('https://internal/key-sequence', {
            method: 'POST',
            headers: { 'X-Answer-Mobile-Id': 'iphone-1' },
            body: JSON.stringify({ steps: [{ type: 'text', text: '1' }], expected_prompt_revision: q2Rev }),
        });
        expect(q2Reply.status).toBe(200);
        await q2Reply.text();
        await expect.poll(() => events.find(e => e.type === 'attention_cleared')).toMatchObject({
            type: 'attention_cleared',
            session: { id, resolved_revision: q2Rev },
        });

        // 3. Intermediate answer where desktop unexpectedly ends the prompt still broadcasts attention_cleared.
        send({ type: 'stats', prompts: 3 });
        send({ type: 'state', state: 'question' });
        send({ type: 'prompt', prompt: { prompt_type: 'question', ui: 'antigravity', current_question: 0, questions } });
        await expect.poll(async () => (await snapshot()).prompt_page).toBe('q:0');
        const abortedRev = (await snapshot()).prompt_revision;
        events.length = 0;
        const abortedReply = await stub.fetch('https://internal/key-sequence', {
            method: 'POST',
            body: JSON.stringify({ steps: [{ type: 'text', text: '1' }], expected_prompt_revision: abortedRev }),
        });
        expect(abortedReply.status).toBe(200);
        await abortedReply.text();
        expect(events.some(e => e.type === 'attention_cleared')).toBe(false);
        send({ type: 'state', state: 'ready' });
        await expect.poll(() => events.find(e => e.type === 'attention_cleared')).toMatchObject({
            type: 'attention_cleared',
            session: { id },
        });

        // 4. Desktop disconnect while attention is pending broadcasts attention_cleared.
        send({ type: 'stats', prompts: 4 });
        send({ type: 'state', state: 'question' });
        send({ type: 'prompt', prompt: { prompt_type: 'question', ui: 'antigravity', current_question: 0, questions: [questions[0]] } });
        await expect.poll(async () => (await snapshot()).prompt_page).toBe('q:0');
        events.length = 0;
        desktop.close();
        await expect.poll(() => events.find(e => e.type === 'attention_cleared')).toMatchObject({
            type: 'attention_cleared',
            session: { id },
        });
    } finally { viewer.close(); desktop.close(); }
});

it('excludes the answering mobile device from its own dismissal push while notifying other devices', async () => {
    const group = 'exclude-answerer-group', sessionId = 'exclude-answerer-session';
    const iphone = await pairedMobile('answer-iphone', group);
    const mac = await pairedMobile('answer-mac', group);
    await registerPush(iphone.request('/api/mobile/push', { platform: 'ios', token: '1'.repeat(64), environment: 'sandbox' }), testEnv);
    await registerPush(mac.request('/api/mobile/push', { platform: 'ios', token: '2'.repeat(64), environment: 'sandbox' }), testEnv);
    const { account } = await appleCredentials('EXCLUDE');
    const pushEnv = { ...testEnv, APNS_CREDENTIALS: JSON.stringify(account) };
    const sentTokens: string[] = [];
    const mocked = vi.spyOn(globalThis, 'fetch').mockImplementation(async (input) => {
        sentTokens.push(String(input).split('/').pop()!);
        return new Response(null, { status: 200 });
    });
    try {
        await notifyMobilePrompt(pushEnv, group, sessionId, 'answer-iphone');
        expect(sentTokens).toEqual(['2'.repeat(64)]);
    } finally { mocked.mockRestore(); }
});
