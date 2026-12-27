import type { Env } from '../types/env';
import { sha256 } from './tokens';

/** Number of failed key/credential guesses before a client is permanently banned. */
export const BAN_THRESHOLD = 10;

export interface AuthGuardRow {
    subject: string;
    failed_attempts: number;
    banned_at: number | null;
    first_failure_at: number;
    last_failure_at: number;
    last_reason: string | null;
    last_path: string | null;
    last_country: string | null;
    last_user_agent: string | null;
}

export interface FailureResult {
    banned: boolean;
    failed_attempts: number;
}

const GUARD_DDL = [
    `CREATE TABLE IF NOT EXISTS auth_guards (
        subject TEXT PRIMARY KEY,
        failed_attempts INTEGER NOT NULL DEFAULT 0,
        banned_at INTEGER,
        first_failure_at INTEGER NOT NULL,
        last_failure_at INTEGER NOT NULL,
        last_reason TEXT,
        last_path TEXT,
        last_country TEXT,
        last_user_agent TEXT
    )`,
    `CREATE INDEX IF NOT EXISTS idx_auth_guards_banned
        ON auth_guards(banned_at DESC)
        WHERE banned_at IS NOT NULL`,
    `CREATE TABLE IF NOT EXISTS auth_guard_keys (
        subject TEXT NOT NULL,
        key_hash TEXT NOT NULL,
        first_seen_at INTEGER NOT NULL,
        PRIMARY KEY (subject, key_hash)
    )`,
];

function isMissingGuardTable(error: unknown): boolean {
    const message = error instanceof Error ? error.message : String(error);
    return message.includes('no such table: auth_guard');
}

async function ensureGuardTables(env: Env): Promise<void> {
    await env.DB.batch(GUARD_DDL.map((sql) => env.DB.prepare(sql)));
}

async function withGuardTables<T>(env: Env, run: () => Promise<T>): Promise<T> {
    try {
        return await run();
    } catch (error) {
        if (!isMissingGuardTable(error)) throw error;
        await ensureGuardTables(env);
        return run();
    }
}

function parseIpv4(raw: string): string | null {
    const parts = raw.split('.');
    if (parts.length !== 4) return null;
    const octets: number[] = [];
    for (const part of parts) {
        if (!/^\d{1,3}$/.test(part)) return null;
        if (part.length > 1 && part.startsWith('0')) return null;
        const n = Number(part);
        if (n < 0 || n > 255) return null;
        octets.push(n);
    }
    return octets.join('.');
}

function normalizeIpv6To64(raw: string): string | null {
    let input = raw.trim().toLowerCase().replace(/^\[|\]$/g, '').replace(/%.*$/, '');
    let embeddedIpv4: number[] | null = null;
    if (input.includes('.')) {
        const lastColon = input.lastIndexOf(':');
        if (lastColon < 0) return null;
        const v4 = parseIpv4(input.slice(lastColon + 1));
        if (!v4) return null;
        const octets = v4.split('.').map(Number);
        embeddedIpv4 = [(octets[0] << 8) | octets[1], (octets[2] << 8) | octets[3]];
        input = `${input.slice(0, lastColon + 1)}0:0`;
    }

    const halves = input.split('::');
    if (halves.length > 2) return null;

    const parseSide = (part: string): number[] | null => {
        if (!part) return [];
        const parts = part.split(':');
        const values: number[] = [];
        for (const p of parts) {
            if (!/^[0-9a-f]{1,4}$/.test(p)) return null;
            values.push(Number.parseInt(p, 16));
        }
        return values;
    };

    const left = parseSide(halves[0]);
    const right = halves.length === 2 ? parseSide(halves[1]) : [];
    if (!left || !right) return null;

    let groups: number[];
    if (halves.length === 1) {
        if (left.length !== 8) return null;
        groups = left;
    } else {
        const missing = 8 - left.length - right.length;
        if (missing < 0) return null;
        groups = [...left, ...new Array<number>(missing).fill(0), ...right];
    }
    if (groups.length !== 8) return null;

    if (embeddedIpv4) {
        groups[6] = embeddedIpv4[0];
        groups[7] = embeddedIpv4[1];
    }

    // Normalize IPv4-mapped IPv6 (::ffff:a.b.c.d) to its IPv4 address so
    // attackers cannot alternate between IPv4 and ::ffff:IPv4.
    if (groups.slice(0, 5).every((g) => g === 0) && groups[5] === 0xffff) {
        const a = (groups[6] >>> 8) & 0xff;
        const b = groups[6] & 0xff;
        const c = (groups[7] >>> 8) & 0xff;
        const d = groups[7] & 0xff;
        return `${a}.${b}.${c}.${d}`;
    }

    // Group IPv6 clients by their /64 prefix so address rotation inside a
    // standard /64 allocation cannot bypass the 10-guess limit.
    const prefix = groups
        .slice(0, 4)
        .map((g) => g.toString(16).padStart(4, '0'))
        .join(':');
    return `${prefix}::/64`;
}

/**
 * Normalize a client IP into a canonical ban subject.
 * Uses only Cloudflare's trusted CF-Connecting-IP header (never spoofable
 * X-Forwarded-For). Falls back to 127.0.0.1 in local/test runtimes where
 * CF-Connecting-IP is not attached.
 */
export function normalizeClientIp(rawIp: string | null | undefined): string {
    const trimmed = (rawIp || '').trim();
    if (!trimmed) return '127.0.0.1';
    const v4 = parseIpv4(trimmed);
    if (v4) return v4;
    if (trimmed.includes(':')) {
        const v6 = normalizeIpv6To64(trimmed);
        if (v6) return v6;
    }
    return trimmed.slice(0, 128);
}

export function clientIpSubject(request: Request): string {
    return `ip:${normalizeClientIp(request.headers.get('CF-Connecting-IP'))}`;
}

export function accountSubject(accountId: string): string {
    return `account:${accountId}`;
}

function subjectsFor(request: Request, extraSubjects?: string[]): string[] {
    const unique = new Set<string>([clientIpSubject(request)]);
    if (extraSubjects) {
        for (const subject of extraSubjects) {
            if (subject) unique.add(subject);
        }
    }
    return [...unique];
}

export function bannedJsonResponse(): Response {
    return new Response(
        JSON.stringify({
            error: 'Access denied: too many invalid key attempts. This IP has been banned.',
            code: 'IP_BANNED',
        }),
        {
            status: 403,
            headers: {
                'Content-Type': 'application/json',
                'X-Error-Code': 'IP_BANNED',
                'Cache-Control': 'no-store',
                'X-Content-Type-Options': 'nosniff',
            },
        },
    );
}

export function bannedHtmlResponse(): Response {
    const html = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Access Denied · Crabigator</title>
<style>
body{margin:0;min-height:100vh;display:grid;place-items:center;background:#0d1117;color:#e6edf3;font:16px system-ui}
main{max-width:420px;padding:28px;border:1px solid #30363d;border-radius:12px;background:#161b22;text-align:center}
h1{font-size:20px;margin:0 0 12px;color:#f85149}
p{margin:0;color:#8b949e;line-height:1.5}
</style>
</head>
<body><main><h1>Access denied</h1><p>Too many invalid key attempts. This IP has been permanently banned.</p></main></body>
</html>`;
    return new Response(html, {
        status: 403,
        headers: {
            'Content-Type': 'text/html; charset=utf-8',
            'X-Error-Code': 'IP_BANNED',
            'Cache-Control': 'no-store',
            'X-Content-Type-Options': 'nosniff',
            'X-Frame-Options': 'DENY',
            'Referrer-Policy': 'no-referrer',
        },
    });
}

/** Check whether this request's IP (or any extra subject) is banned. */
export async function isBanned(
    request: Request,
    env: Env,
    extraSubjects?: string[],
): Promise<boolean> {
    const subjects = subjectsFor(request, extraSubjects);
    return withGuardTables(env, async () => {
        const placeholders = subjects.map(() => '?').join(',');
        const row = await env.DB.prepare(
            `SELECT 1 AS banned FROM auth_guards
             WHERE subject IN (${placeholders}) AND banned_at IS NOT NULL
             LIMIT 1`,
        ).bind(...subjects).first<{ banned: number }>();
        return Boolean(row);
    });
}

/** Return a 403 response if banned, or null if allowed to proceed. */
export async function requireNotBanned(
    request: Request,
    env: Env,
    options?: { html?: boolean; extraSubjects?: string[] },
): Promise<Response | null> {
    if (await isBanned(request, env, options?.extraSubjects)) {
        return options?.html ? bannedHtmlResponse() : bannedJsonResponse();
    }
    return null;
}

async function recordFailureForSubjects(
    request: Request,
    env: Env,
    reason: string,
    subjects: string[],
): Promise<FailureResult> {
    const now = Math.floor(Date.now() / 1000);
    const path = new URL(request.url).pathname.slice(0, 128);
    const country = request.headers.get('CF-IPCountry')?.slice(0, 8) || null;
    const userAgent = request.headers.get('User-Agent')?.slice(0, 200) || null;

    return withGuardTables(env, async () => {
        let anyBanned = false;
        let maxAttempts = 0;

        for (const subject of subjects) {
            const row = await env.DB.prepare(`
                INSERT INTO auth_guards (
                    subject, failed_attempts, banned_at, first_failure_at, last_failure_at,
                    last_reason, last_path, last_country, last_user_agent
                )
                VALUES (?, 1, CASE WHEN 1 >= ? THEN ? ELSE NULL END, ?, ?, ?, ?, ?, ?)
                ON CONFLICT(subject) DO UPDATE SET
                    failed_attempts = auth_guards.failed_attempts + 1,
                    banned_at = CASE
                        WHEN auth_guards.banned_at IS NOT NULL THEN auth_guards.banned_at
                        WHEN auth_guards.failed_attempts + 1 >= ? THEN excluded.last_failure_at
                        ELSE NULL
                    END,
                    last_failure_at = excluded.last_failure_at,
                    last_reason = excluded.last_reason,
                    last_path = excluded.last_path,
                    last_country = COALESCE(excluded.last_country, auth_guards.last_country),
                    last_user_agent = COALESCE(excluded.last_user_agent, auth_guards.last_user_agent)
                RETURNING failed_attempts, banned_at
            `).bind(
                subject,
                BAN_THRESHOLD,
                now,
                now,
                now,
                reason.slice(0, 64),
                path,
                country,
                userAgent,
                BAN_THRESHOLD,
            ).first<{ failed_attempts: number; banned_at: number | null }>();

            if (row) {
                if (row.banned_at !== null) anyBanned = true;
                if (row.failed_attempts > maxAttempts) maxAttempts = row.failed_attempts;
            }
        }

        return { banned: anyBanned, failed_attempts: maxAttempts };
    });
}

/**
 * Atomically record one failed key/code guess.
 * Permanently bans the subject once failed_attempts reaches BAN_THRESHOLD (10).
 */
export async function recordKeyGuessFailure(
    request: Request,
    env: Env,
    reason: string,
    extraSubjects?: string[],
): Promise<FailureResult> {
    return recordFailureForSubjects(request, env, reason, subjectsFor(request, extraSubjects));
}

/**
 * Record an ambient authentication failure (Bearer token, device signature,
 * or staff session cookie), deduplicated by credential fingerprint so multiple
 * concurrent requests with the same revoked/stale credential count once while
 * 10 distinct guessed credentials permanently ban the IP.
 */
export async function recordDistinctKeyFailure(
    request: Request,
    env: Env,
    reason: string,
    presentedCredential: string,
    extraSubjects?: string[],
): Promise<FailureResult> {
    const subjects = subjectsFor(request, extraSubjects);
    const keyHash = await sha256(`${reason}:${presentedCredential}`);
    const now = Math.floor(Date.now() / 1000);

    return withGuardTables(env, async () => {
        const newlySeenSubjects: string[] = [];
        for (const subject of subjects) {
            const insert = await env.DB.prepare(
                `INSERT OR IGNORE INTO auth_guard_keys (subject, key_hash, first_seen_at)
                 VALUES (?, ?, ?)`,
            ).bind(subject, keyHash, now).run();
            if (insert.meta.changes > 0) {
                newlySeenSubjects.push(subject);
            }
        }

        if (newlySeenSubjects.length === 0) {
            const banned = await isBanned(request, env, extraSubjects);
            return { banned, failed_attempts: 0 };
        }

        return recordFailureForSubjects(request, env, reason, newlySeenSubjects);
    });
}

/** List banned and flagged subjects for the staff security panel. */
export async function listAuthGuards(env: Env): Promise<{
    threshold: number;
    banned: AuthGuardRow[];
    flagged: AuthGuardRow[];
}> {
    return withGuardTables(env, async () => {
        const [bannedRes, flaggedRes] = await Promise.all([
            env.DB.prepare(
                `SELECT subject, failed_attempts, banned_at, first_failure_at, last_failure_at,
                        last_reason, last_path, last_country, last_user_agent
                 FROM auth_guards
                 WHERE banned_at IS NOT NULL
                 ORDER BY banned_at DESC
                 LIMIT 200`,
            ).all<AuthGuardRow>(),
            env.DB.prepare(
                `SELECT subject, failed_attempts, banned_at, first_failure_at, last_failure_at,
                        last_reason, last_path, last_country, last_user_agent
                 FROM auth_guards
                 WHERE banned_at IS NULL AND failed_attempts > 0
                 ORDER BY last_failure_at DESC
                 LIMIT 100`,
            ).all<AuthGuardRow>(),
        ]);

        return {
            threshold: BAN_THRESHOLD,
            banned: bannedRes.results ?? [],
            flagged: flaggedRes.results ?? [],
        };
    });
}

/** Remove a ban and reset tracked failed attempts for a subject. */
export async function unbanSubject(env: Env, subject: string): Promise<boolean> {
    return withGuardTables(env, async () => {
        const [guardResult] = await env.DB.batch([
            env.DB.prepare('DELETE FROM auth_guards WHERE subject = ?').bind(subject),
            env.DB.prepare('DELETE FROM auth_guard_keys WHERE subject = ?').bind(subject),
        ]);
        return (guardResult.meta.changes ?? 0) > 0;
    });
}
