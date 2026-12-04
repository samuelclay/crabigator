import { SESSION_MARK_GLYPHS, SESSION_MARK_PALETTES } from '../../session-mark';

// Glyphs and palettes are inlined from src/session_mark.json at build time.
export const sessionMarkJs = `
        const SESSION_MARK_GLYPHS = ${JSON.stringify(SESSION_MARK_GLYPHS)};
        const SESSION_MARK_PALETTES = ${JSON.stringify(SESSION_MARK_PALETTES)};

        function sessionMarkFnv1a(seed) {
            let hash = 0xcbf29ce484222325n;
            for (const byte of new TextEncoder().encode(String(seed || ''))) {
                hash ^= BigInt(byte);
                hash = (hash * 0x100000001b3n) & 0xffffffffffffffffn;
            }
            return hash;
        }

        const sessionMarkAssigned = new Map();

        function sessionMarkColorKey(mark) {
            return mark.bg.join(',') + '/' + mark.fg.join(',');
        }

        function sessionMarkAccentHue(bg, fg) {
            const chroma = c => Math.max(c[0], c[1], c[2]) - Math.min(c[0], c[1], c[2]);
            const pick = chroma(fg) >= chroma(bg) ? fg : bg;
            const max = Math.max(pick[0], pick[1], pick[2]);
            const min = Math.min(pick[0], pick[1], pick[2]);
            const d = max - min;
            if (d < 48) return null;
            let raw;
            if (max === pick[0]) raw = Math.trunc((60 * (pick[1] - pick[2])) / d);
            else if (max === pick[1]) raw = 120 + Math.trunc((60 * (pick[2] - pick[0])) / d);
            else raw = 240 + Math.trunc((60 * (pick[0] - pick[1])) / d);
            return ((raw % 360) + 360) % 360;
        }

        function sessionMarkHueDist(a, b) {
            if (a === null && b === null) return 0;
            if (a === null || b === null) return 60;
            const diff = Math.abs(a - b);
            return Math.min(diff, 360 - diff);
        }

        function sessionMarkPickPalette(preferred, glyph, taken) {
            const count = SESSION_MARK_PALETTES.length;
            if (taken.length === 0) return SESSION_MARK_PALETTES[preferred];
            const keyToIndex = new Map();
            for (let i = 0; i < count; i++) {
                keyToIndex.set(SESSION_MARK_PALETTES[i][0].join(',') + '/' + SESSION_MARK_PALETTES[i][1].join(','), i);
            }
            const glyphUses = new Array(count).fill(0);
            const totalUses = new Array(count).fill(0);
            for (const mark of taken) {
                const idx = keyToIndex.get(sessionMarkColorKey(mark));
                if (idx !== undefined) {
                    totalUses[idx] += 1;
                    if (mark.glyph === glyph) glyphUses[idx] += 1;
                }
            }
            let minGlyph = Infinity, minTotal = Infinity;
            for (let i = 0; i < count; i++) {
                if (glyphUses[i] < minGlyph || (glyphUses[i] === minGlyph && totalUses[i] < minTotal)) {
                    minGlyph = glyphUses[i];
                    minTotal = totalUses[i];
                }
            }
            const peerHues = [];
            for (const mark of taken) {
                const idx = keyToIndex.get(sessionMarkColorKey(mark));
                if (idx === undefined || totalUses[idx] > minTotal) {
                    peerHues.push(sessionMarkAccentHue(mark.bg, mark.fg));
                }
            }
            let bestIdx = preferred, bestDist = -1;
            for (let offset = 0; offset < count; offset++) {
                const idx = (preferred + offset) % count;
                if (glyphUses[idx] !== minGlyph || totalUses[idx] !== minTotal) continue;
                let dist = 360;
                if (peerHues.length > 0) {
                    const hue = sessionMarkAccentHue(SESSION_MARK_PALETTES[idx][0], SESSION_MARK_PALETTES[idx][1]);
                    for (const peer of peerHues) {
                        const d = sessionMarkHueDist(hue, peer);
                        if (d < dist) dist = d;
                    }
                }
                if (dist > bestDist) {
                    bestDist = dist;
                    bestIdx = idx;
                }
            }
            return SESSION_MARK_PALETTES[bestIdx];
        }

        function sessionMarkClaim(seed, taken) {
            const hash = sessionMarkFnv1a(seed);
            const preferredGlyph = Number(hash % BigInt(SESSION_MARK_GLYPHS.length));
            const preferredPalette = Number((hash >> 8n) % BigInt(SESSION_MARK_PALETTES.length));
            const usedGlyphs = new Set(taken.map(mark => mark.glyph));
            let glyph = SESSION_MARK_GLYPHS[preferredGlyph];
            if (usedGlyphs.size < SESSION_MARK_GLYPHS.length) {
                for (let offset = 0; offset < SESSION_MARK_GLYPHS.length; offset++) {
                    const candidate = SESSION_MARK_GLYPHS[(preferredGlyph + offset) % SESSION_MARK_GLYPHS.length];
                    if (!usedGlyphs.has(candidate)) {
                        glyph = candidate;
                        break;
                    }
                }
            }
            const pair = sessionMarkPickPalette(preferredPalette, glyph, taken);
            return { glyph, bg: pair[0], fg: pair[1] };
        }

        function sessionMarkSeed(session) {
            return (session && (session.client_session_id || session.session_id || session.id)) || '';
        }

        function storedSessionMark(session) {
            const mark = session && session.session_mark;
            if (!mark || typeof mark.glyph !== 'string' || !mark.glyph) return null;
            if (!Array.isArray(mark.bg) || !Array.isArray(mark.fg)) return null;
            if (mark.bg.length !== 3 || mark.fg.length !== 3) return null;
            return { glyph: mark.glyph, bg: mark.bg, fg: mark.fg };
        }

        function sessionForMark(session) {
            if (storedSessionMark(session)) return session;
            const id = session && (session.id || session.sessionId || session.session_id);
            if (!id || typeof allSessions === 'undefined') return session;
            const listed = allSessions.find(function (item) {
                return item && (item.id === id || item.session_id === id);
            });
            return listed || session;
        }

        function sessionMarkFor(session) {
            const record = sessionForMark(session);
            const stored = storedSessionMark(record);
            const seed = sessionMarkSeed(record);
            if (stored) {
                if (seed) sessionMarkAssigned.set(seed, stored);
                return stored;
            }
            if (sessionMarkAssigned.has(seed)) return sessionMarkAssigned.get(seed);
            const mark = sessionMarkClaim(seed, Array.from(sessionMarkAssigned.values()));
            sessionMarkAssigned.set(seed, mark);
            return mark;
        }

        function claimMarksFor(sessions) {
            const list = sessions || [];
            for (const session of list) {
                const stored = storedSessionMark(session);
                const seed = sessionMarkSeed(session);
                if (stored && seed) sessionMarkAssigned.set(seed, stored);
            }
            const pending = list
                .filter(session => sessionMarkSeed(session) && !sessionMarkAssigned.has(sessionMarkSeed(session)))
                .sort((a, b) => sessionMarkSeed(a).localeCompare(sessionMarkSeed(b)));
            for (const session of pending) sessionMarkFor(session);
        }

        function sessionMarkChipHtml(session) {
            const mark = sessionMarkFor(session);
            if (!mark) return '';
            return '<span class="session-mark" style="background:rgb(' + mark.bg.join(',')
                + ');color:rgb(' + mark.fg.join(',') + ')">' + escapeHtml(mark.glyph) + '</span>';
        }
`;
