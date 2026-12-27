import { env, SELF } from 'cloudflare:test';
import { describe, expect, it } from 'vitest';
import { ensureAccountSchema } from './schema';
import { normalizeClientIp } from '../src/auth/guard';
import { handleStripeWebhook } from '../src/handlers/payments/stripe-webhook';
import { handleClaimGift, handleGetGift } from '../src/handlers/gifts';
import type { Env } from '../src/types/env';

const testEnv = env as unknown as Env;
const ORIGIN = 'https://self-host.example';

async function ensureExtraTables(): Promise<void> {
    await ensureAccountSchema(testEnv);
    await testEnv.DB.batch([
        testEnv.DB.prepare(`
            CREATE TABLE IF NOT EXISTS gifts (
                id TEXT PRIMARY KEY,
                duration_type TEXT NOT NULL,
                duration_seconds INTEGER,
                created_at INTEGER NOT NULL DEFAULT (unixepoch()),
                recipient_email TEXT,
                email_sent_at INTEGER,
                claimed_at INTEGER,
                claimed_by_group_id TEXT,
                claimed_by_cookie_id TEXT,
                subscription_id TEXT
            )
        `),
        testEnv.DB.prepare(`
            CREATE TABLE IF NOT EXISTS pending_gift_claims (
                cookie_id TEXT PRIMARY KEY,
                gift_id TEXT NOT NULL,
                claimed_at INTEGER NOT NULL DEFAULT (unixepoch())
            )
        `),
        testEnv.DB.prepare(`
            CREATE TABLE IF NOT EXISTS subscriptions (
                id TEXT PRIMARY KEY,
                group_id TEXT NOT NULL,
                provider TEXT NOT NULL,
                provider_customer_id TEXT,
                provider_subscription_id TEXT NOT NULL,
                status TEXT NOT NULL,
                current_period_start INTEGER,
                current_period_end INTEGER,
                cancel_at_period_end INTEGER NOT NULL DEFAULT 0,
                created_at INTEGER NOT NULL DEFAULT (unixepoch()),
                updated_at INTEGER NOT NULL DEFAULT (unixepoch()),
                UNIQUE(provider, provider_subscription_id)
            )
        `),
    ]);
}

async function seedPairing(code: string, deviceId: string): Promise<string> {
    await testEnv.DB.prepare(`
        INSERT OR IGNORE INTO devices (id, secret_hash, name, created_at, last_seen_at)
        VALUES (?, ?, ?, unixepoch(), unixepoch())
    `).bind(deviceId, 'a'.repeat(64), 'Test Mac').run();
    const token = `tok_${code.toLowerCase().replace(/-/g, '')}_${crypto.randomUUID().slice(0, 8)}`;
    await testEnv.TOKENS.put(`pairing_code:${code}`, token);
    await testEnv.TOKENS.put(`pairing:${token}`, JSON.stringify({
        device_id: deviceId,
        code,
        expires_at: Math.floor(Date.now() / 1000) + 3600,
        claimed: false,
    }));
    return token;
}

async function staffCookie(ip = '198.51.100.250'): Promise<string> {
    const login = await SELF.fetch(`${ORIGIN}/api/staff/login`, {
        method: 'POST',
        headers: {
            'Content-Type': 'application/json',
            Origin: ORIGIN,
            'CF-Connecting-IP': ip,
        },
        body: JSON.stringify({ access_key: 'test-only-staff-access-key' }),
    });
    expect(login.status).toBe(200);
    return login.headers.get('Set-Cookie')!.split(';', 1)[0];
}

describe('brute-force protection and permanent 10-guess bans', () => {
    it('normalizes IPv6 to /64 prefixes and unwraps IPv4-mapped IPv6', () => {
        expect(normalizeClientIp('203.0.113.42')).toBe('203.0.113.42');
        expect(normalizeClientIp('::ffff:203.0.113.42')).toBe('203.0.113.42');
        expect(normalizeClientIp('2001:db8:abcd:1234::1')).toBe('2001:0db8:abcd:1234::/64');
        expect(normalizeClientIp('2001:db8:abcd:1234:ffff:ffff:ffff:9999')).toBe('2001:0db8:abcd:1234::/64');
    });

    it('permanently bans an IP on the 10th wrong pairing code even when attempt 11 is valid', async () => {
        await ensureAccountSchema(testEnv);
        const deviceId = 'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaa1';
        await seedPairing('VLD-COD-E01', deviceId);

        const attackerIp = '198.51.100.10';
        for (let i = 1; i <= 9; i++) {
            const res = await SELF.fetch(`${ORIGIN}/api/pairing/claim`, {
                method: 'POST',
                headers: {
                    'Content-Type': 'application/json',
                    'CF-Connecting-IP': attackerIp,
                },
                body: JSON.stringify({ pairing_token: `BAD-BAD-00${i}` }),
            });
            expect(res.status).toBe(400);
        }

        // 10th wrong guess triggers permanent ban immediately.
        const tenth = await SELF.fetch(`${ORIGIN}/api/pairing/claim`, {
            method: 'POST',
            headers: {
                'Content-Type': 'application/json',
                'CF-Connecting-IP': attackerIp,
            },
            body: JSON.stringify({ pairing_token: 'BAD-BAD-010' }),
        });
        expect(tenth.status).toBe(403);
        expect((await tenth.json() as { code: string }).code).toBe('IP_BANNED');

        // Attempt 11 with a VALID pairing code is rejected before lookup.
        const eleventhValid = await SELF.fetch(`${ORIGIN}/api/pairing/claim`, {
            method: 'POST',
            headers: {
                'Content-Type': 'application/json',
                'CF-Connecting-IP': attackerIp,
            },
            body: JSON.stringify({ pairing_token: 'VLD-COD-E01' }),
        });
        expect(eleventhValid.status).toBe(403);
        expect((await eleventhValid.json() as { code: string }).code).toBe('IP_BANNED');

        // A clean IP is unaffected and can pair with the valid code.
        const legit = await SELF.fetch(`${ORIGIN}/api/pairing/claim`, {
            method: 'POST',
            headers: {
                'Content-Type': 'application/json',
                'CF-Connecting-IP': '198.51.100.11',
            },
            body: JSON.stringify({ pairing_token: 'VLD-COD-E01' }),
        });
        expect(legit.status).toBe(200);

        // Staff sees the ban and can unban the IP.
        const cookie = await staffCookie('198.51.100.251');
        const listRes = await SELF.fetch(`${ORIGIN}/api/staff/security/bans`, {
            headers: { Cookie: cookie, 'CF-Connecting-IP': '198.51.100.251' },
        });
        expect(listRes.status).toBe(200);
        const listBody = await listRes.json() as { banned: Array<{ subject: string; failed_attempts: number }> };
        expect(listBody.banned.some((row) => row.subject === `ip:${attackerIp}` && row.failed_attempts >= 10)).toBe(true);

        const unbanRes = await SELF.fetch(`${ORIGIN}/api/staff/security/unban`, {
            method: 'POST',
            headers: {
                Cookie: cookie,
                Origin: ORIGIN,
                'Content-Type': 'application/json',
                'CF-Connecting-IP': '198.51.100.251',
            },
            body: JSON.stringify({ subject: `ip:${attackerIp}` }),
        });
        expect(unbanRes.status).toBe(200);

        // After staff unban, the IP can pair again.
        const afterUnban = await SELF.fetch(`${ORIGIN}/api/pairing/claim`, {
            method: 'POST',
            headers: {
                'Content-Type': 'application/json',
                'CF-Connecting-IP': attackerIp,
            },
            body: JSON.stringify({ pairing_token: 'VLD-COD-E01' }),
        });
        expect(afterUnban.status).toBe(200);
    });

    it('bans across IPv6 /64 address rotation', async () => {
        await ensureAccountSchema(testEnv);
        for (let i = 1; i <= 10; i++) {
            const res = await SELF.fetch(`${ORIGIN}/api/staff/login`, {
                method: 'POST',
                headers: {
                    'Content-Type': 'application/json',
                    Origin: ORIGIN,
                    'CF-Connecting-IP': `2001:db8:feed:cafe::${i.toString(16)}`,
                },
                body: JSON.stringify({ access_key: `wrong-${i}` }),
            });
            expect(res.status).toBe(i < 10 ? 401 : 403);
        }

        // Fresh IP in the same /64 is blocked even with the real staff key.
        const eleventh = await SELF.fetch(`${ORIGIN}/api/staff/login`, {
            method: 'POST',
            headers: {
                'Content-Type': 'application/json',
                Origin: ORIGIN,
                'CF-Connecting-IP': '2001:db8:feed:cafe:1234:5678:9abc:def0',
            },
            body: JSON.stringify({ access_key: 'test-only-staff-access-key' }),
        });
        expect(eleventh.status).toBe(403);
    });

    it('counts cumulative guesses across endpoints including /share 404 probes', async () => {
        await ensureAccountSchema(testEnv);
        const ip = '198.51.100.30';

        // 4 bad pairing claims
        for (let i = 0; i < 4; i++) {
            const res = await SELF.fetch(`${ORIGIN}/api/pairing/claim`, {
                method: 'POST',
                headers: { 'Content-Type': 'application/json', 'CF-Connecting-IP': ip },
                body: JSON.stringify({ pairing_token: `XXX-YYY-00${i}` }),
            });
            expect(res.status).toBe(400);
        }
        // 3 bad /share probes
        for (let i = 0; i < 3; i++) {
            const res = await SELF.fetch(`${ORIGIN}/share/${crypto.randomUUID()}/data`, {
                headers: { 'CF-Connecting-IP': ip },
            });
            expect(res.status).toBe(404);
        }
        // 2 bad /pair/:token probes
        for (let i = 0; i < 2; i++) {
            const res = await SELF.fetch(`${ORIGIN}/pair/not-a-real-token-${i}`, {
                headers: { 'CF-Connecting-IP': ip },
            });
            expect(res.status).toBe(404);
        }
        // 10th bad guess on /api/staff/login triggers permanent ban
        const tenth = await SELF.fetch(`${ORIGIN}/api/staff/login`, {
            method: 'POST',
            headers: {
                'Content-Type': 'application/json',
                Origin: ORIGIN,
                'CF-Connecting-IP': ip,
            },
            body: JSON.stringify({ access_key: 'nope' }),
        });
        expect(tenth.status).toBe(403);
    });

    it('deduplicates repeated polling with the same revoked bearer token but bans 10 distinct guessed tokens', async () => {
        await ensureAccountSchema(testEnv);
        const legitIp = '198.51.100.40';
        for (let i = 0; i < 15; i++) {
            const res = await SELF.fetch(`${ORIGIN}/api/sessions`, {
                headers: {
                    Authorization: 'Bearer revoked-token-same-every-time',
                    'CF-Connecting-IP': legitIp,
                },
            });
            expect(res.status).toBe(401);
        }

        const sprayerIp = '198.51.100.41';
        for (let i = 1; i <= 10; i++) {
            const res = await SELF.fetch(`${ORIGIN}/api/sessions`, {
                headers: {
                    Authorization: `Bearer guessed-token-${i}`,
                    'CF-Connecting-IP': sprayerIp,
                },
            });
            expect(res.status).toBe(i < 10 ? 401 : 403);
        }
    });
});

describe('mobile_id group takeover prevention', () => {
    it('does not let an unauthenticated claim merge into another group via mobile_id', async () => {
        await ensureAccountSchema(testEnv);
        const victimDevice = 'bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbb1';
        const attackerDevice = 'bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbb2';
        const secondVictimDevice = 'bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbb3';

        await seedPairing('VCT-000-001', victimDevice);
        await seedPairing('ATK-000-001', attackerDevice);
        await seedPairing('VCT-000-002', secondVictimDevice);

        // Victim pairs Desktop 1 with mobile_id "victim-phone-id"
        const victimPair = await SELF.fetch(`${ORIGIN}/api/pairing/claim`, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json', 'CF-Connecting-IP': '198.51.100.50' },
            body: JSON.stringify({ pairing_token: 'VCT-000-001', mobile_id: 'victim-phone-id' }),
        });
        expect(victimPair.status).toBe(200);
        const { mobile_token: victimToken } = await victimPair.json() as { mobile_token: string };

        // Attacker registers own Desktop 2 and claims own pairing code while spoofing victim's mobile_id
        const attackerPair = await SELF.fetch(`${ORIGIN}/api/pairing/claim`, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json', 'CF-Connecting-IP': '198.51.100.51' },
            body: JSON.stringify({ pairing_token: 'ATK-000-001', mobile_id: 'victim-phone-id' }),
        });
        expect(attackerPair.status).toBe(200);

        const groups = await testEnv.DB.prepare(
            'SELECT id, group_id FROM devices WHERE id IN (?, ?)',
        ).bind(victimDevice, attackerDevice).all<{ id: string; group_id: string }>();
        const victimGroup = groups.results.find((d) => d.id === victimDevice)?.group_id;
        const attackerGroup = groups.results.find((d) => d.id === attackerDevice)?.group_id;
        expect(victimGroup).toBeTruthy();
        expect(attackerGroup).toBeTruthy();
        expect(attackerGroup).not.toBe(victimGroup);

        // Authenticated victim claiming a second desktop DOES merge into victimGroup
        const mergeRes = await SELF.fetch(`${ORIGIN}/api/pairing/claim`, {
            method: 'POST',
            headers: {
                'Content-Type': 'application/json',
                Authorization: `Bearer ${victimToken}`,
                'CF-Connecting-IP': '198.51.100.50',
            },
            body: JSON.stringify({ pairing_token: 'VCT-000-002', mobile_id: 'victim-phone-id' }),
        });
        expect(mergeRes.status).toBe(200);
        const secondRow = await testEnv.DB.prepare('SELECT group_id FROM devices WHERE id = ?')
            .bind(secondVictimDevice).first<{ group_id: string }>();
        expect(secondRow?.group_id).toBe(victimGroup);
    });
});

describe('OAuth, Stripe, Gifts, Spawn, and XSS hardening', () => {
    it('blocks open redirect in MCP /authorize pair and invalid schemes in /register', async () => {
        await ensureAccountSchema(testEnv);
        const deviceId = 'cccccccc-cccc-4ccc-8ccc-ccccccccccc1';
        await seedPairing('OAU-TH0-001', deviceId);

        const pairRes = await SELF.fetch(`${ORIGIN}/authorize`, {
            method: 'POST',
            headers: {
                'Content-Type': 'application/x-www-form-urlencoded',
                'CF-Connecting-IP': '198.51.100.60',
            },
            body: new URLSearchParams({
                action: 'pair',
                pairing_code: 'OAU-TH0-001',
                return_to: 'https://evil.example/phish',
            }).toString(),
            redirect: 'manual',
        });
        expect(pairRes.status).toBe(302);
        expect(pairRes.headers.get('Location')).toBe('/authorize');

        const badJs = await SELF.fetch(`${ORIGIN}/register`, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json', 'CF-Connecting-IP': '198.51.100.60' },
            body: JSON.stringify({ redirect_uris: ['javascript:alert(1)'] }),
        });
        expect(badJs.status).toBe(400);

        const badHttp = await SELF.fetch(`${ORIGIN}/register`, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json', 'CF-Connecting-IP': '198.51.100.60' },
            body: JSON.stringify({ redirect_uris: ['http://evil.example/cb'] }),
        });
        expect(badHttp.status).toBe(400);
    });

    it('rejects test-mode Stripe webhook signatures when stripe_mode is live', async () => {
        const payload = JSON.stringify({ id: 'evt_test_1', type: 'checkout.session.completed', data: { object: {} } });
        const ts = Math.floor(Date.now() / 1000);
        const testSecret = 'whsec_test_secret_value';
        const key = await crypto.subtle.importKey(
            'raw',
            new TextEncoder().encode(testSecret),
            { name: 'HMAC', hash: 'SHA-256' },
            false,
            ['sign'],
        );
        const mac = await crypto.subtle.sign('HMAC', key, new TextEncoder().encode(`${ts}.${payload}`));
        const sig = Array.from(new Uint8Array(mac)).map((b) => b.toString(16).padStart(2, '0')).join('');

        const liveEnv = {
            ...testEnv,
            APP_CONFIG: { billing: { stripe_mode: 'live' as const } },
            STRIPE_SECRET_KEY: 'sk_live_x',
            STRIPE_WEBHOOK_SECRET: 'whsec_live_secret_value',
            STRIPE_PRICE_ID: 'price_live_x',
            STRIPE_WEBHOOK_SECRET_TEST: testSecret,
        } as unknown as Env;

        const req = new Request(`${ORIGIN}/api/webhooks/stripe`, {
            method: 'POST',
            headers: { 'stripe-signature': `t=${ts},v1=${sig}` },
            body: payload,
        });
        const res = await handleStripeWebhook(req, liveEnv);
        expect(res.status).toBe(401);
    });

    it('prevents double-claiming a gift and bans after 10 wrong gift guesses', async () => {
        await ensureExtraTables();
        await testEnv.DB.prepare(
            `INSERT INTO gifts (id, duration_type, duration_seconds, created_at)
             VALUES ('GIFT1234', 'month', 2592000, unixepoch())`,
        ).run();

        const req1 = new Request(`${ORIGIN}/api/gifts/GIFT1234/claim`, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json', 'CF-Connecting-IP': '198.51.100.70' },
            body: JSON.stringify({}),
        });
        const req2 = new Request(`${ORIGIN}/api/gifts/GIFT1234/claim`, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json', 'CF-Connecting-IP': '198.51.100.71' },
            body: JSON.stringify({}),
        });
        const [r1, r2] = await Promise.all([
            handleClaimGift(req1, testEnv, { code: 'GIFT1234' }),
            handleClaimGift(req2, testEnv, { code: 'GIFT1234' }),
        ]);
        expect([r1.status, r2.status].sort()).toEqual([200, 400]);

        const probeIp = '198.51.100.72';
        for (let i = 1; i <= 10; i++) {
            const res = await handleGetGift(
                new Request(`${ORIGIN}/api/gifts/NOPE000${i}`, { headers: { 'CF-Connecting-IP': probeIp } }),
                testEnv,
                { code: `NOPE000${i}` },
            );
            expect(res.status).toBe(i < 10 ? 404 : 403);
        }
    });

    it('sets framing and CSP protections on /staff and /pr-action and validates /api/spawn', async () => {
        await ensureAccountSchema(testEnv);
        const cookie = await staffCookie('198.51.100.80');
        const staffPage = await SELF.fetch(`${ORIGIN}/staff`, {
            headers: { Cookie: cookie, 'CF-Connecting-IP': '198.51.100.80' },
        });
        expect(staffPage.status).toBe(200);
        expect(staffPage.headers.get('X-Frame-Options')).toBe('DENY');
        expect(staffPage.headers.get('Content-Security-Policy')).toContain("frame-ancestors 'none'");
        const staffHtml = await staffPage.text();
        expect(staffHtml).toContain('function escapeHtml');
        expect(staffHtml).toContain('security-bans-table');

        const prAction = await SELF.fetch(
            `${ORIGIN}/pr-action?owner=o&repo=r&number=1&disposition=primary`,
            { headers: { 'CF-Connecting-IP': '198.51.100.80' } },
        );
        expect(prAction.status).toBe(200);
        expect(prAction.headers.get('X-Frame-Options')).toBe('DENY');
        expect(prAction.headers.get('Content-Security-Policy')).toContain("frame-ancestors 'none'");
        expect(await prAction.text()).not.toContain("' + e.message");

        const deviceId = 'dddddddd-dddd-4ddd-8ddd-ddddddddddd1';
        await seedPairing('SPW-N00-001', deviceId);
        const pairRes = await SELF.fetch(`${ORIGIN}/api/pairing/claim`, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json', 'CF-Connecting-IP': '198.51.100.81' },
            body: JSON.stringify({ pairing_token: 'SPW-N00-001' }),
        });
        const { mobile_token: token } = await pairRes.json() as { mobile_token: string };

        const badCwd = await SELF.fetch(`${ORIGIN}/api/spawn`, {
            method: 'POST',
            headers: {
                'Content-Type': 'application/json',
                Authorization: `Bearer ${token}`,
                'CF-Connecting-IP': '198.51.100.81',
            },
            body: JSON.stringify({ cwd: 'relative/path', platform: 'codex' }),
        });
        expect(badCwd.status).toBe(400);

        const badPlatform = await SELF.fetch(`${ORIGIN}/api/spawn`, {
            method: 'POST',
            headers: {
                'Content-Type': 'application/json',
                Authorization: `Bearer ${token}`,
                'CF-Connecting-IP': '198.51.100.81',
            },
            body: JSON.stringify({ cwd: '/tmp', platform: 'bash' }),
        });
        expect(badPlatform.status).toBe(400);
    });
});
