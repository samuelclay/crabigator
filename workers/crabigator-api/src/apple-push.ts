import type { PushFetch } from './notification-history';
import type { Env } from './types/env';

interface AppleCredentials { team_id: string; key_id: string; private_key: string; topic: string }
export interface AppleDevice { mobile_id: string; token: string; environment: string; sound: number; question_sound?: number | null; supports_filter?: number | null }
let cached: { identity: string; token: string; expires: number } | undefined;
const encode = (bytes: Uint8Array) => btoa(String.fromCharCode(...bytes)).replace(/=/g, '').replace(/\+/g, '-').replace(/\//g, '_');
const json64 = (value: unknown) => encode(new TextEncoder().encode(JSON.stringify(value)));

async function providerToken(account: AppleCredentials): Promise<string> {
    const identity = `${account.team_id}:${account.key_id}`;
    if (cached?.identity === identity && cached.expires > Date.now()) return cached.token;
    const now = Math.floor(Date.now() / 1000);
    const unsigned = `${json64({ alg: 'ES256', kid: account.key_id })}.${json64({ iss: account.team_id, iat: now })}`;
    const der = Uint8Array.from(atob(account.private_key.replace(/-----[^-]+-----|\s/g, '')), c => c.charCodeAt(0));
    const key = await crypto.subtle.importKey('pkcs8', der, { name: 'ECDSA', namedCurve: 'P-256' }, false, ['sign']);
    const signature = new Uint8Array(await crypto.subtle.sign({ name: 'ECDSA', hash: 'SHA-256' }, key, new TextEncoder().encode(unsigned)));
    const token = `${unsigned}.${encode(signature)}`;
    cached = { identity, token, expires: Date.now() + 45 * 60 * 1000 };
    return token;
}

/** Alert content is generic. The service extension authenticates to load the current prompt.
 * Page updates send a passive mutable alert that replaces the card in place without sound.
 * Resolution sends a filtered alert when the app build supports notification filtering,
 * or a silent background refresh otherwise. */
export async function sendApplePush(env: Env, device: AppleDevice, sessionId: string, state: { pending: boolean; revision: number; question?: boolean; update?: boolean }, send: PushFetch = fetch): Promise<void> {
    if (!env.APNS_CREDENTIALS) return;
    const { pending, revision, update = false } = state;
    const sound = state.question ? device.question_sound ?? device.sound : device.sound;
    const filteredDismiss = !pending && Boolean(device.supports_filter) && env.APNS_DISMISS_FILTER !== '0';
    const isAlert = pending || filteredDismiss;
    const aps = pending
        ? (update
            ? { alert: { title: 'Crabigator', body: 'Question updated.' }, 'mutable-content': 1, 'interruption-level': 'passive', 'thread-id': sessionId }
            : { alert: { title: 'Crabigator', body: 'A session needs your attention.' }, 'mutable-content': 1, 'thread-id': sessionId, ...(sound ? { sound: 'default' } : {}) })
        : (filteredDismiss
            ? { alert: { title: 'Crabigator', body: 'Resolved' }, 'mutable-content': 1, 'interruption-level': 'passive', 'thread-id': sessionId }
            : { 'content-available': 1 });
    return postApplePush(env, device, sessionId, isAlert, {
        aps,
        session_id: sessionId,
        ...(pending ? { question: !!state.question } : {}),
        ...(pending && update ? { silent_update: true } : {}),
        ...(!pending ? { resolved_revision: revision } : {}),
        ...(filteredDismiss ? { dismiss: true } : {}),
    }, send);
}

/** Keep completions separate from answerable prompts and their dismissal pushes.
 * The phone fetches the session name with its own credentials. */
export function sendAppleCompletion(env: Env, device: AppleDevice, sessionId: string, turn: string, dismiss: boolean, send: PushFetch): Promise<void> {
    if (dismiss) {
        return postApplePush(env, device, 'clear-done:' + sessionId, false, {
            aps: { 'content-available': 1 },
            clear_completed_session_id: sessionId,
            completion_id: turn,
        }, send);
    }
    return postApplePush(env, device, 'done:' + sessionId, true, {
        aps: { alert: { title: 'Turn complete', body: 'Your response is ready. Tap to open the session.' },
            'mutable-content': 1, 'thread-id': sessionId, sound: 'default' },
        completed_session_id: sessionId,
        completion_id: turn,
    }, send);
}

async function postApplePush(env: Env, device: AppleDevice, collapseId: string, isAlert: boolean,
    payload: Record<string, unknown>, send: PushFetch): Promise<void> {
    if (!env.APNS_CREDENTIALS) return;
    const account = JSON.parse(env.APNS_CREDENTIALS) as AppleCredentials;
    const host = device.environment === 'sandbox' ? 'api.sandbox.push.apple.com' : 'api.push.apple.com';
    const response = await send(`https://${host}/3/device/${device.token}`, {
        method: 'POST', headers: {
            authorization: `bearer ${await providerToken(account)}`, 'apns-topic': account.topic,
            'apns-push-type': isAlert ? 'alert' : 'background', 'apns-priority': isAlert ? '10' : '5',
            'apns-collapse-id': collapseId, 'apns-expiration': String(Math.floor(Date.now() / 1000) + 300),
            'content-type': 'application/json',
        }, body: JSON.stringify(payload), signal: AbortSignal.timeout(10000),
    });
    if (response.ok) return;
    const result = await response.json() as { reason?: string; timestamp?: number };
    if (response.status === 410 || result.reason === 'BadDeviceToken') {
        // Do not remove a newer registration after a delayed Unregistered response.
        const cutoff = result.timestamp ? Math.floor(result.timestamp / 1000) : Math.floor(Date.now() / 1000);
        await env.DB.prepare('DELETE FROM mobile_push_tokens WHERE mobile_id = ? AND token = ? AND updated_at <= ?')
            .bind(device.mobile_id, device.token, cutoff).run();
    } else throw new Error(`APNs delivery failed (${response.status}: ${result.reason || 'unknown'})`);
}
