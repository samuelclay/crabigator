// Dashboard CSS - priority Topline view (next to PR board)
export const toplineCss = `
.topline-btn-icon { color: #edb583; }
.topline-btn-badge {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 16px;
    height: 16px;
    padding: 0 5px;
    border-radius: 999px;
    background: rgba(237, 181, 131, 0.22);
    color: #edb583;
    font-size: 10px;
    font-weight: 700;
    line-height: 1;
}
.topline-btn-badge[hidden] { display: none !important; }

.topline-board {
    height: calc(100vh - var(--header-height, 67px));
    height: calc(100dvh - var(--header-height, 67px));
    min-width: 0;
    display: flex;
    flex-direction: column;
    padding: 14px 18px 14px;
    overflow: hidden;
    font-family: var(--font-ui);
    color: var(--text-mid);
}
.topline-board[hidden] { display: none !important; }

.tl-head {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px 14px;
    margin-bottom: 14px;
}
.tl-hdr {
    color: var(--text-bright);
    font-weight: 600;
    font-size: 16px;
    white-space: nowrap;
}
.tl-sub {
    color: var(--text-dim);
    font-size: 12px;
    font-family: 'JetBrains Mono', ui-monospace, monospace;
}
.tl-searchwrap {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 8px;
}
#tl-search {
    background: rgba(255, 255, 255, 0.04);
    border: 1px solid var(--border, #30363d);
    border-radius: 4px;
    color: var(--text-bright, #c9d1d9);
    font-family: 'JetBrains Mono', ui-monospace, monospace;
    font-size: 11px;
    padding: 3px 8px;
    width: 180px;
}
#tl-search:focus { outline: none; border-color: var(--accent-yellow); }

.tl-body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overflow-x: hidden;
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding-bottom: 36px;
    zoom: var(--font-scale);
}

.tl-band {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 5px 10px;
    border-radius: 5px;
    font-family: 'JetBrains Mono', ui-monospace, monospace;
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.01em;
    margin-top: 8px;
}
.tl-band:first-child { margin-top: 0; }
.tl-band.needs {
    background: rgba(237, 181, 131, 0.14);
    color: #edb583;
    border-left: 3px solid #edb583;
}
.tl-band.active {
    background: rgba(154, 201, 223, 0.11);
    color: #9ac9df;
    border-left: 3px solid #537a8c;
}
.tl-band.done {
    background: rgba(126, 231, 135, 0.10);
    color: #7ee787;
    border-left: 3px solid #3fb950;
}
.tl-band-count { opacity: 0.8; font-weight: 500; }

.tl-group-machine {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 4px 8px 2px;
    margin-top: 6px;
    font-family: 'JetBrains Mono', ui-monospace, monospace;
    font-size: 12px;
    font-weight: 600;
}
.tl-group-count {
    color: var(--text-dim, #8b949e);
    font-size: 11px;
    font-weight: 400;
}
.tl-group-project {
    padding: 2px 8px 0;
    margin-top: 4px;
    color: var(--accent-yellow, #e7c78c);
    font-family: 'JetBrains Mono', ui-monospace, monospace;
    font-size: 11px;
    font-weight: 600;
}

.tl-item {
    display: flex;
    flex-direction: column;
    border-radius: 8px;
    border: 1px solid rgba(255, 255, 255, 0.06);
    background: rgba(255, 255, 255, 0.02);
    transition: background 120ms ease, border-color 120ms ease;
}
.tl-item.needs {
    border-color: rgba(237, 181, 131, 0.34);
    background: rgba(237, 181, 131, 0.06);
    border-left: 3px solid #ff8700;
}
.tl-item.needs.recap-needs {
    border-color: rgba(95, 135, 255, 0.32);
    background: rgba(95, 135, 255, 0.055);
    border-left: 3px solid #5f87ff;
}
.tl-kind-pill {
    display: inline-block;
    font-size: 10.5px;
    font-weight: 600;
    padding: 1px 6px;
    border-radius: 4px;
    vertical-align: 1px;
}
.tl-kind-live {
    background: rgba(255, 135, 0, 0.16);
    color: #ff9d3b;
}
.tl-kind-recap {
    background: rgba(95, 135, 255, 0.16);
    color: #82aaff;
}
.tl-kind-handled {
    background: rgba(95, 255, 95, 0.12);
    color: #7ee787;
}
.tl-actions {
    flex: none;
    display: flex;
    align-items: center;
    gap: 6px;
}
.tl-handled-btn {
    flex: none;
    border: 1px solid rgba(95, 255, 95, 0.32);
    background: rgba(95, 255, 95, 0.10);
    color: #7ee787;
    font-family: inherit;
    font-size: 11.5px;
    font-weight: 600;
    padding: 4px 9px;
    border-radius: 6px;
    cursor: pointer;
}
.tl-handled-btn:hover { background: rgba(95, 255, 95, 0.2); }
.tl-restore-btn {
    border-color: rgba(255, 255, 255, 0.14);
    background: rgba(255, 255, 255, 0.05);
    color: var(--text-dim, #9aa3ad);
}
.tl-done-btn {
    flex: none;
    border: 1px solid rgba(255, 255, 255, 0.12);
    background: rgba(255, 255, 255, 0.035);
    color: var(--text-dim, #9aa3ad);
    font-family: inherit;
    font-size: 11.5px;
    font-weight: 600;
    padding: 4px 9px;
    border-radius: 6px;
    cursor: pointer;
    transition: background 120ms ease, border-color 120ms ease, color 120ms ease;
}
.tl-done-btn:hover {
    border-color: rgba(95, 255, 95, 0.36);
    background: rgba(95, 255, 95, 0.14);
    color: #7ee787;
}
.tl-undone-btn:hover {
    border-color: rgba(154, 201, 223, 0.42);
    background: rgba(154, 201, 223, 0.14);
    color: #9ac9df;
}
.tl-item.done { opacity: 0.72; }
.tl-item.done:hover { opacity: 0.92; }
.tl-item.stale { opacity: 0.56; }
@media (hover: hover) and (pointer: fine) {
    .tl-item:hover { background: rgba(255, 255, 255, 0.048); border-color: rgba(255, 255, 255, 0.12); }
    .tl-item.needs:hover { background: rgba(237, 181, 131, 0.09); border-color: rgba(237, 181, 131, 0.46); border-left-color: #ff8700; }
    .tl-item.needs.recap-needs:hover { background: rgba(95, 135, 255, 0.095); border-color: rgba(95, 135, 255, 0.46); border-left-color: #5f87ff; }
    .tl-item.stale:hover { opacity: 0.82; }
}

.tl-row {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 10px 12px;
    cursor: pointer;
    min-height: 54px;
}
body[data-row-spacing="compact"] .tl-row { padding: 6px 10px; min-height: 44px; }
body[data-row-spacing="relaxed"] .tl-row { padding: 14px 14px; min-height: 62px; }

.tl-main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 4px;
}

.tl-text {
    font-size: 17px;
    font-weight: 500;
    line-height: 1.3;
    color: var(--text-bright, #e6edf3);
    overflow-wrap: anywhere;
}
.tl-text .session-mark {
    font-size: 0.72em;
    font-weight: 500;
    line-height: 1.35;
    padding: 0 0.55ch;
    border-radius: 4px;
    margin-right: 7px;
    vertical-align: 0.1em;
}
.tl-item.needs .tl-text {
    color: #f7d2a8;
    font-weight: 600;
}
.tl-item.stale .tl-text {
    color: var(--text-mid, #b4bfc7);
}

.tl-meta {
    font-family: 'JetBrains Mono', ui-monospace, monospace;
    font-size: 12px;
    line-height: 1.4;
    color: var(--text-dim, #8b949e);
    display: -webkit-box;
    -webkit-line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
}
.tl-title { color: var(--accent-blue, #79c0ff); }
.tl-sep { color: var(--text-dim, #6e7681); opacity: 0.7; }
.tl-proj { color: var(--accent-yellow, #e7c78c); font-weight: 600; }
.tl-branch { color: #7ee787; }
.tl-machine { opacity: 0.92; }

.tl-prs {
    flex: none;
    width: 298px;
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 4px;
    font-family: 'JetBrains Mono', ui-monospace, monospace;
    font-size: 11px;
    line-height: 1.35;
    font-variant-numeric: tabular-nums;
}
.tl-body.has-pr-merge .tl-prs { width: 358px; }
.tl-pr-line {
    display: flex;
    align-items: center;
    gap: 6px;
    white-space: nowrap;
}
.tl-pr-line a { text-decoration: none; }
.tl-pr-line a:hover { text-decoration: underline; }
.tl-pr-num { display: inline-block; min-width: 44px; font-weight: 600; }
.tl-pr-state {
    display: inline-block;
    padding: 1px 5px;
    border-radius: 4px;
    font-weight: 500;
}
.tl-pr-diff { display: inline-block; min-width: 78px; white-space: nowrap; }
.tl-pr-add { color: var(--accent-green, #5fff5f); }
.tl-pr-del { color: var(--accent-red, #ff5f5f); }
.tl-pr-ci { display: inline-block; min-width: 48px; }
.tl-pr-comments { display: inline-block; min-width: 28px; }
.tl-pr-rev { display: inline-block; min-width: 14px; text-align: center; }
.tl-pr-merge { display: inline-block; min-width: 54px; }
.tl-pr-more { color: var(--text-dim, #8b949e); }

.tl-times {
    flex: none;
    width: 192px;
    display: flex;
    align-items: center;
    gap: 10px;
    font-family: 'JetBrains Mono', ui-monospace, monospace;
    font-size: 12px;
    line-height: 1.35;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
}
.tl-status {
    font-size: 13px;
    min-width: 18px;
    text-align: center;
    flex: none;
}
.tl-recency {
    display: inline-block;
    min-width: 74px;
}

.tl-flow {
    position: relative;
    flex: none;
    width: clamp(92px, 15%, 176px);
    min-height: 44px;
    border-radius: 6px;
    overflow: hidden;
    background: #0b0f14;
    border: 1px solid rgba(255, 255, 255, 0.08);
    align-self: stretch;
}
.tl-flow-spacer {
    background: transparent;
    border-color: transparent;
}
.tl-flow[hidden] { display: none !important; }
.tl-flow canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    display: block;
}

.tl-item > .session-card {
    margin: 0 8px 8px;
}

.tl-empty {
    color: var(--text-dim, #8b949e);
    font-family: 'JetBrains Mono', ui-monospace, monospace;
    font-size: 12px;
    padding: 24px 6px;
}

@media (max-width: 980px) {
    .tl-row { flex-wrap: wrap; align-items: flex-start; gap: 8px 12px; }
    .tl-prs, .tl-body.has-pr-merge .tl-prs { width: auto; order: 4; flex-basis: 100%; padding-left: 0; }
    .tl-pr-diff { min-width: 0; }
    .tl-pr-diff:empty, .tl-pr-merge:empty { display: none; }
    .tl-prs-empty { display: none; }
    .tl-times { width: auto; }
}

@media (max-width: 640px) {
    .topline-board { padding: 10px 10px 12px; }
    .tl-row { gap: 6px 8px; padding: 8px; }
    .tl-text { font-size: 15.5px; }
    .tl-times { order: 3; flex-basis: 100%; padding-left: 0; }
    .tl-prs { padding-left: 0; }
    .tl-flow { width: 72px; }
    .tl-flow-spacer { display: none; }
    #tl-search { width: 130px; }
}
`;
