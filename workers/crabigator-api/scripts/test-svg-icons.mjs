import { readdirSync, readFileSync } from 'node:fs';
import { join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';
import { test } from 'node:test';
import assert from 'node:assert/strict';

const srcDir = fileURLToPath(new URL('../src', import.meta.url));

const ICON_FILES = new Set([
    'dashboard/icons.ts',
    'landing/icons.ts',
]);

// Generated pixel-art flow snapshots and dynamic layout overlays, not UI icons.
const NON_ICON_ARTWORK = new Set([
    'landing/desktop-capture.ts',
    'landing/flow-scenes.ts',
    'landing/harbor.ts',
]);

// Existing inline icons in internal staff pages; frozen so no new ones are added.
const LEGACY_INLINE_COUNTS = new Map([
    ['staff-dashboard.ts', 15],
    ['staff-dashboard/js.ts', 4],
]);

function walkTs(dir) {
    const out = [];
    for (const entry of readdirSync(dir, { withFileTypes: true })) {
        const full = join(dir, entry.name);
        if (entry.isDirectory()) {
            out.push(...walkTs(full));
        } else if (entry.name.endsWith('.ts')) {
            out.push(full);
        }
    }
    return out.sort();
}

test('Worker SVG icons live in dashboard/icons.ts or landing/icons.ts', () => {
    const violations = [];
    const staleBaselines = [];

    for (const file of walkTs(srcDir)) {
        const rel = relative(srcDir, file).replaceAll('\\', '/');
        if (ICON_FILES.has(rel) || NON_ICON_ARTWORK.has(rel)) {
            continue;
        }
        const source = readFileSync(file, 'utf8');
        const svgOpenTag = /<svg\b(?:\s+[a-zA-Z_:][\w:.-]*(?:\s*=\s*(?:"[^"]*"|'[^']*'|`[^`]*`|\$\{[^}]*\}))?)*\s*\/?>/g;
        const count = (source.match(svgOpenTag) ?? []).length;
        const allowed = LEGACY_INLINE_COUNTS.get(rel) ?? 0;
        if (count > allowed) {
            violations.push(`${rel}: found ${count} inline <svg> tag(s) (allowed: ${allowed})`);
        } else if (count < allowed) {
            staleBaselines.push(`${rel}: found ${count}, lower LEGACY_INLINE_COUNTS from ${allowed}`);
        }
    }

    assert.deepEqual(
        violations,
        [],
        'Move inline SVG icons into src/dashboard/icons.ts or src/landing/icons.ts:\n' +
            violations.join('\n'),
    );
    assert.deepEqual(
        staleBaselines,
        [],
        'Tighten LEGACY_INLINE_COUNTS in scripts/test-svg-icons.mjs:\n' +
            staleBaselines.join('\n'),
    );
});

test('data-URI favicon SVGs in icons.ts encode # as %23', () => {
    const source = readFileSync(join(srcDir, 'dashboard/icons.ts'), 'utf8');
    const favicons = [...source.matchAll(/export const (favicon\w*Svg)\s*=\s*`([^`]*)`/g)];
    assert.ok(favicons.length > 0, 'expected favicon*Svg exports in dashboard/icons.ts');
    for (const [, name, svg] of favicons) {
        assert.ok(
            !svg.includes('#'),
            `${name} contains raw '#' — encode hex colors as '%23' for data:image/svg+xml URIs`,
        );
    }
});
