import { describe, expect, it } from 'vitest';
import { antigravityStableTitle, cleanSessionTitle, cleanTitleHistory, latestSessionTitle } from '../src/title';

describe('Codex title normalization', () => {
    it('drops both blinking status prefixes from active and stored titles', () => {
        const title = 'Run tests | crabigator';
        const history = ['⟁  ' + title, '⟁  [ . ] Action Required | ' + title, '⟁  [ ! ] Action Required | ' + title];
        expect(cleanTitleHistory(history).history).toEqual(['⟁  ' + title]);
        expect(latestSessionTitle(JSON.stringify(history), 'codex')).toBe('⟁  ' + title);
        expect(cleanSessionTitle('[ ! ] Action Required | ' + title, 'codex')).toBe(title);
        expect(cleanSessionTitle('Check Action Required | docs', 'codex')).toBe('Check Action Required | docs');
    });
});

describe('Antigravity title normalization', () => {
    it('strips Antigravity CLI and middot prefixes while keeping the conversation title', () => {
        expect(antigravityStableTitle('Antigravity CLI · Investigate NewsBlur Reddit RSS Feeds'))
            .toBe('Investigate NewsBlur Reddit RSS Feeds');
        expect(antigravityStableTitle('⋀  Antigravity CLI · Cross-Platform Notification Syncing Fix'))
            .toBe('Cross-Platform Notification Syncing Fix');
        expect(antigravityStableTitle('⋀  ⚑ 1 needs you · Antigravity CLI · Redesigning App Style Presets'))
            .toBe('Redesigning App Style Presets');
        expect(antigravityStableTitle('Antigravity CLI · Redesign · Phase 2'))
            .toBe('Redesign · Phase 2');
        expect(antigravityStableTitle('Fix Antigravity CLI rendering bug'))
            .toBe('Fix Antigravity CLI rendering bug');
        expect(antigravityStableTitle('Antigravity CLI')).toBeNull();
        expect(antigravityStableTitle('⚑ 1 needs you · Antigravity CLI')).toBeNull();
    });

    it('preserves non-Antigravity titles and normalizes Antigravity history runs', () => {
        expect(cleanSessionTitle('⟁  Integrate Gemini Antigravity | crabigator', 'codex'))
            .toBe('⟁  Integrate Gemini Antigravity | crabigator');
        expect(cleanSessionTitle('⋀  Antigravity CLI · Mobile Homepage Copy Variants', 'antigravity'))
            .toBe('⋀  Mobile Homepage Copy Variants');
        expect(cleanSessionTitle('⋀  ⚑ 1 needs you · Antigravity CLI · Mobile Homepage Copy Variants'))
            .toBe('⋀  Mobile Homepage Copy Variants');
        expect(cleanSessionTitle('⋀  Antigravity CLI', 'antigravity')).toBe('');

        const rawHistory = [
            '⋀  Cross-Platform Notification Syncing Fix',
            '⋀  ⚑ 1 needs you · Antigravity CLI · Cross-Platform Notification Syncing Fix',
            '⋀  Antigravity CLI · Cross-Platform Notification Syncing Fix',
        ];
        expect(cleanTitleHistory(rawHistory, 'antigravity', [100, 200, 300])).toEqual({
            history: ['⋀  Cross-Platform Notification Syncing Fix'],
            timestamps: [100],
        });
        expect(latestSessionTitle(JSON.stringify(rawHistory), 'antigravity'))
            .toBe('⋀  Cross-Platform Notification Syncing Fix');
    });
});
