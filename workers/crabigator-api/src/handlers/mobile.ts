import type { Env } from '../types/env';
import { extractToken, requireMobileAuth, requireSessionAccess } from '../auth/middleware';
import { sha256 } from '../auth/tokens';
import { jsonResponse } from '../router';

/** Durable push audit, restricted to the caller's account group. */
export async function notificationHistory(request: Request, env: Env): Promise<Response> {
    const auth = await requireMobileAuth(request, env);
    if ('error' in auth) return auth.error;
    const params = new URL(request.url).searchParams;
    const cursor = Number(params.get('before') || Number.MAX_SAFE_INTEGER);
    if (!Number.isSafeInteger(cursor) || cursor < 1) return jsonResponse({ error: 'Invalid history cursor' }, 400);
    const rows = await env.DB.prepare(`SELECT rowid AS cursor, * FROM notification_deliveries
        WHERE group_id = ? AND rowid < ? AND (? IS NULL OR mobile_id = ?) AND (? IS NULL OR session_id = ?)
        ORDER BY rowid DESC LIMIT 50`).bind(auth.auth.group_id, cursor,
            params.get('mobile_id'), params.get('mobile_id'), params.get('session_id'), params.get('session_id'))
        .all<{ id: string; cursor: number }>();
    const attempts = rows.results.length ? (await env.DB.prepare(`SELECT * FROM notification_attempts
        WHERE delivery_id IN (${rows.results.map(() => '?').join(',')}) ORDER BY started_at, rowid`)
        .bind(...rows.results.map(row => row.id)).all()).results : [];
    const notifications = rows.results.map(row => ({ ...row, attempts: attempts.filter(attempt => attempt.delivery_id === row.id) }));
    return jsonResponse({ notifications, next_cursor: rows.results.length === 50 ? rows.results.at(-1)!.cursor : null });
}

export async function registerPush(request: Request, env: Env): Promise<Response> {
    const auth = await requireMobileAuth(request, env);
    if ('error' in auth) return auth.error;
    const body = await request.json().catch(() => null) as { token?: unknown; platform?: unknown; environment?: unknown; sound?: unknown; question_sound?: unknown; supports_filter?: unknown } | null;
    if (!body || typeof body.token !== 'string' || body.token.length < 20 || body.token.length > 4096 || !['android', 'ios'].includes(String(body.platform))) {
        return jsonResponse({ error: 'A valid mobile push token is required' }, 400);
    }
    const apple = body.platform === 'ios';
    if (apple && (!/^[a-f0-9]{64,200}$/i.test(body.token) || !['sandbox', 'production'].includes(String(body.environment))
        || (body.sound !== undefined && typeof body.sound !== 'boolean')
        || (body.question_sound !== undefined && typeof body.question_sound !== 'boolean')
        || (body.supports_filter !== undefined && typeof body.supports_filter !== 'boolean'))) {
        return jsonResponse({ error: 'A valid Apple token and push environment are required' }, 400);
    }
    await env.DB.batch([
        // Reinstalling can keep the FCM token while pairing creates a new mobile id.
        env.DB.prepare('DELETE FROM mobile_push_tokens WHERE token = ? AND mobile_id != ?')
            .bind(body.token, auth.auth.mobile_id),
        env.DB.prepare(`INSERT INTO mobile_push_tokens (mobile_id, token, token_hash, platform, environment, sound, question_sound, supports_filter, updated_at)
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?) ON CONFLICT(mobile_id) DO UPDATE SET token = excluded.token,
        token_hash = excluded.token_hash, platform = excluded.platform, environment = excluded.environment,
        sound = excluded.sound, question_sound = excluded.question_sound, supports_filter = excluded.supports_filter, updated_at = excluded.updated_at`)
        .bind(auth.auth.mobile_id, body.token, await sha256(extractToken(request)!), body.platform,
            apple ? body.environment : 'production', apple && body.sound ? 1 : 0,
            apple && typeof body.question_sound === 'boolean' ? Number(body.question_sound) : null,
            apple && body.supports_filter === true ? 1 : 0, Math.floor(Date.now() / 1000)),
    ]);
    return jsonResponse({ ok: true, configured: Boolean(apple ? env.APNS_CREDENTIALS : env.FIREBASE_SERVICE_ACCOUNT) });
}

export async function mobileSnapshot(request: Request, env: Env, params: Record<string, string>): Promise<Response> {
    const auth = await requireMobileAuth(request, env);
    if ('error' in auth) return auth.error;
    const access = await requireSessionAccess(request, env, params.id);
    if ('error' in access) return access.error;
    const stub = env.SESSION.get(env.SESSION.idFromName(params.id));
    const result = await stub.fetch('https://internal/snapshot');
    const snapshot = await result.json() as Record<string, unknown>;
    const terminal = new URL(request.url).searchParams.get('terminal') === '1';
    return jsonResponse({ id: snapshot.id, title: snapshot.title, state: snapshot.state, platform: snapshot.platform,
        completion_id: snapshot.completion_id,
        desktop_connected: snapshot.desktop_connected, prompt: snapshot.prompt,
        notification_id: snapshot.notification_id, prompt_revision: snapshot.prompt_revision, attention_pending: snapshot.attention_pending,
        ...(terminal ? { screen: snapshot.screen, scrollback: snapshot.screen !== null || snapshot.scrollback
            ? snapshot.scrollback : null } : {}) });
}

/** A completion preference belongs to the authenticated phone and one session. */
export async function completionPreference(request: Request, env: Env, params: Record<string, string>): Promise<Response> {
    const access = await requireSessionAccess(request, env, params.id);
    if ('error' in access) return access.error;
    if (!extractToken(request)) return jsonResponse({ error: 'Mobile authentication required' }, 401);
    const stub = env.SESSION.get(env.SESSION.idFromName(params.id));
    return stub.fetch('https://internal/completion-preference', {
        method: request.method,
        headers: { 'X-Mobile-Id': access.auth.mobile_id },
        body: request.method === 'POST' ? await request.text() : undefined,
    });
}

/** Relay a new session through the desktop the mobile user selected. */
export async function spawnOnSessionDesktop(request: Request, env: Env, sessionId: string): Promise<Response> {
    const access = await requireSessionAccess(request, env, sessionId);
    if ('error' in access) return access.error;
    const body = await request.json().catch(() => null) as { cwd?: unknown; platform?: unknown } | null;
    if (!body || typeof body.cwd !== 'string' || !body.cwd.startsWith('/') || body.cwd.includes('\0')
        || typeof body.platform !== 'string' || !['claude', 'codex', 'opencode', 'grok', 'antigravity'].includes(body.platform)) {
        return jsonResponse({ error: 'Choose an assistant and enter an absolute folder path.' }, 400);
    }
    const stub = env.SESSION.get(env.SESSION.idFromName(sessionId));
    return stub.fetch(new Request('https://internal/spawn', {
        method: 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ cwd: body.cwd, platform: body.platform }),
    }));
}
