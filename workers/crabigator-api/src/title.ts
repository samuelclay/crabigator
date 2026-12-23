const PROVIDER_MARKER_PREFIX = /^[ᛝ⟁↯✦✧▣⋀]+\s+/;
const ANTIGRAVITY_MARKER_PREFIX = /^[⋀✧]\s+/;

/**
 * Pull the conversation title out of an Antigravity CLI OSC title, or null
 * when the title is only the bare app name or a live status
 * (`Antigravity CLI`, `⚑ 1 needs you · Antigravity CLI`, …).
 */
export function antigravityStableTitle(raw: string | null | undefined): string | null {
    const stripped = String(raw || '').replace(PROVIDER_MARKER_PREFIX, '').trim();
    if (!stripped) return null;
    let text = stripped;
    const firstDot = text.indexOf('·');
    if (firstDot !== -1) {
        const first = text.slice(0, firstDot).trim();
        const afterFirst = text.slice(firstDot + 1);
        if (first.toLowerCase() === 'antigravity cli') {
            text = afterFirst.trim();
        } else {
            const secondDot = afterFirst.indexOf('·');
            if (secondDot !== -1) {
                const second = afterFirst.slice(0, secondDot).trim();
                if (second.toLowerCase() === 'antigravity cli') {
                    text = afterFirst.slice(secondDot + 1).trim();
                }
            } else if (afterFirst.trim().toLowerCase() === 'antigravity cli') {
                return null;
            }
        }
    }
    const lower = text.toLowerCase();
    if (!text || lower === 'antigravity cli' || lower === 'antigravity') return null;
    return text;
}

function isAntigravityTitle(raw: string, platform?: string | null): boolean {
    if (platform?.toLowerCase() === 'antigravity') return true;
    if (ANTIGRAVITY_MARKER_PREFIX.test(raw)) return true;
    const stripped = raw.replace(PROVIDER_MARKER_PREFIX, '').trim();
    const firstDot = stripped.indexOf('·');
    if (firstDot === -1) return false;
    const first = stripped.slice(0, firstDot).trim().toLowerCase();
    if (first === 'antigravity cli') return true;
    const afterFirst = stripped.slice(firstDot + 1);
    const secondDot = afterFirst.indexOf('·');
    const second = (secondDot === -1 ? afterFirst : afterFirst.slice(0, secondDot)).trim().toLowerCase();
    return second === 'antigravity cli';
}

/**
 * Remove transient CLI status prefixes while keeping provider markers.
 * Returns empty string if an Antigravity title carries no conversation name.
 */
export function cleanSessionTitle(title: string | null | undefined, platform?: string | null): string {
    const raw = String(title || '');
    if (!raw.trim()) return '';
    if (platform?.toLowerCase() === 'codex' || /^⟁\s+/.test(raw)) {
        return raw.replace(/^(⟁\s+)?\[\s*[!.]\s*\]\s+Action Required\s*\|\s*/i, '$1');
    }
    if (!isAntigravityTitle(raw, platform)) return raw;
    const stable = antigravityStableTitle(raw);
    if (!stable) return '';
    const hadMarker = PROVIDER_MARKER_PREFIX.test(raw);
    return hadMarker || platform?.toLowerCase() === 'antigravity' ? `⋀  ${stable}` : stable;
}

/**
 * Normalize a session title history array and collapse consecutive duplicates
 * (such as `Title` -> `⚑ 1 needs you · Antigravity CLI · Title` -> `Antigravity CLI · Title`),
 * preserving the earliest timestamp for each collapsed run.
 */
export function cleanTitleHistory(
    rawHistory: unknown,
    platform?: string | null,
    rawTimestamps?: number[],
): { history: string[]; timestamps: number[] } {
    if (!Array.isArray(rawHistory)) return { history: [], timestamps: [] };
    const history: string[] = [];
    const timestamps: number[] = [];
    for (let i = 0; i < rawHistory.length; i++) {
        const item = rawHistory[i];
        if (typeof item !== 'string') continue;
        const cleaned = cleanSessionTitle(item, platform);
        if (!cleaned) continue;
        if (history.length > 0 && history[history.length - 1] === cleaned) continue;
        history.push(cleaned);
        timestamps.push(rawTimestamps?.[i] || 0);
    }
    return { history, timestamps };
}

/**
 * Extract the newest non-empty cleaned session title from a D1 JSON `titles` column.
 */
export function latestSessionTitle(rawJson: string | null | undefined, platform?: string | null): string {
    try {
        const parsed: unknown = JSON.parse(rawJson || '[]');
        const { history } = cleanTitleHistory(parsed, platform);
        return history.length > 0 ? history[history.length - 1] : '';
    } catch {
        return '';
    }
}
