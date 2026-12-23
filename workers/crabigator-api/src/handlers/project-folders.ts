import { jsonResponse } from '../router';
import type { Env } from '../types/env';

export function projectHistoryCutoff(): number {
    return Math.floor(Date.now() / 1000) - 14 * 24 * 60 * 60;
}

interface FolderRow {
    cwd: string | null;
    project_folder: string | null;
    pr_scope: string | null;
}

export function projectFolder(row: FolderRow): string {
    if (row.project_folder) return row.project_folder;
    const cwd = row.cwd || '';
    // Older desktops only reported their working directory. Recognize common
    // nested layouts but keep a real path when the main checkout is unknown.
    const nested = cwd.match(/^(.*?)(?:\/\.claude\/worktrees|\/\.worktrees?)\/[^/]+/);
    const linked = row.pr_scope?.startsWith('path:') && cwd.match(/^(.*?)\/worktrees?\/[^/]+/);
    return nested?.[1] || (linked && linked[1]) || cwd;
}

export async function desktopProjectFolders(env: Env, group: string, device: string): Promise<Response> {
    // Opening a shell or leaving it connected does not count as using a project.
    // Older desktops reported turn counts without the corresponding timestamps.
    const rows = await env.DB.prepare(`
        SELECT s.cwd, s.project_folder, s.pr_scope,
               s.repo_owner, s.repo_name,
               MAX(MAX(COALESCE(s.prompts_changed_at, 0), COALESCE(s.completions_changed_at, 0),
                       CASE WHEN s.prompts > 0 OR s.completions > 0 THEN s.started_at ELSE 0 END)) AS last_used
        FROM sessions s JOIN devices d ON d.id = s.device_id
        WHERE d.group_id = ? AND d.id = ? AND s.cwd IS NOT NULL
        GROUP BY s.cwd, s.project_folder, s.pr_scope, s.repo_owner, s.repo_name
        HAVING last_used >= ?
        ORDER BY last_used DESC
    `).bind(group, device, projectHistoryCutoff()).all<FolderRow & { repo_owner: string | null; repo_name: string | null }>();
    const hidden = new Set<string>(JSON.parse(await env.TOKENS.get(`hidden-projects:${group}`) || '[]'));
    const folders = new Map<string, string>();
    // A session on an older client may have used the same linked worktree
    // before a newer desktop reported its main checkout.
    const knownRoots = new Map<string, string>();
    for (const row of rows.results) {
        if (row.cwd && row.project_folder && !knownRoots.has(row.cwd)) knownRoots.set(row.cwd, row.project_folder);
    }
    for (const row of rows.results) {
        const cwd = row.project_folder || knownRoots.get(row.cwd || '') || projectFolder(row);
        if (!cwd.startsWith('/') || hidden.has(cwd) || hidden.has(row.cwd || '')) continue;
        const repo = [row.repo_owner, row.repo_name].filter(Boolean).join('/');
        if (!folders.has(cwd) || !folders.get(cwd)) folders.set(cwd, repo);
    }
    return jsonResponse({ folders: [...folders].map(([cwd, repo]) => ({ cwd, repo })) });
}
