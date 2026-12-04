// Widgets panel, tooltips, grid, git files, changes list
export const widgetsCss = `
/* Widgets share the session footer surface. */
.widgets-header {
    display: flex;
    flex-direction: column;
    padding: 10px 14px;
    background: var(--bg-card);
    cursor: pointer;
    user-select: none;
    gap: 6px;
    transition: background 0.2s;
    font-family: 'JetBrains Mono', monospace;
    font-size: 0.625rem;
    overflow: visible;
}
@media (hover: hover) and (pointer: fine) {
.widgets-header:hover { background: var(--bg-surface); }
}
.widgets-header .collapse-btn {
    padding: 2px 6px;
    font-size: 0.625rem;
    flex-shrink: 0;
}
.widgets-header-row1 {
    display: flex;
    align-items: center;
    gap: 10px;
    overflow: visible;
}
.widgets-title {
    color: var(--accent-cyan);
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
}
.widgets-title.official { color: #bc8cff; }
.widgets-state {
    color: var(--text-mid);
    flex-shrink: 0;
}
.widgets-header-spacer {
    flex: 1;
}
.widgets-header-row2 {
    display: flex;
    align-items: center;
    gap: 8px 12px;
    flex-wrap: wrap;
    justify-content: flex-start;
    overflow: visible;
}
.wh-stat {
    display: flex;
    align-items: center;
    gap: 4px;
    overflow: visible;
    color: var(--text-mid);
}
.wh-icon {
    font-size: 0.625rem;
}
.wh-value {
    color: var(--text-bright);
}
.wh-spacer {
    flex: 1;
}
.wh-git {
    display: flex;
    gap: 8px;
    flex-shrink: 0;
    margin-left: auto;
}
.wh-git .green { color: var(--accent-green); }
.wh-git .red { color: var(--accent-red); }
.wh-git .files { color: var(--text-mid); }
.wh-elapsed {
    color: var(--text-dim);
    font-size: 0.5625rem;
    margin-left: 2px;
}
.wh-elapsed:not(:empty)::before {
    content: ' ';
}

/* Custom CSS tooltips */
[data-tooltip] {
    position: relative;
}
@media (hover: hover) and (pointer: fine) {
[data-tooltip]::after {
    content: attr(data-tooltip);
    position: absolute;
    bottom: calc(100% + 4px);
    left: 50%;
    transform: translateX(-50%);
    padding: 4px 8px;
    background: var(--bg-surface);
    border: 1px solid var(--border-dim);
    border-radius: 4px;
    font-size: 0.625rem;
    color: var(--text-bright);
    white-space: nowrap;
    pointer-events: none;
    opacity: 0;
    transition: opacity 0.15s ease;
    transition-delay: 0s;
    z-index: 9999;
    box-shadow: 0 2px 8px rgba(0,0,0,0.3);
}
[data-tooltip]:hover::after {
    opacity: 1;
    transition-delay: 0.5s;
}
}

/* Widgets content grid - now only Git and Changes */
.widgets-content {
    display: grid;
    grid-template-columns: repeat(2, 1fr);
    gap: 1px;
    background: var(--border-dim);
    max-height: 500px;
    overflow: hidden;
    transition: max-height 0.25s ease-out;
}
.widget {
    background: var(--bg-deep);
    padding: 14px;
    font-family: 'JetBrains Mono', monospace;
    font-size: 0.6875rem;
    min-width: 0;
    overflow: hidden;
}
.widget-title {
    color: var(--accent-cyan);
    font-weight: 600;
    margin-bottom: 10px;
    font-size: 0.6875rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    text-transform: none;
    letter-spacing: 0;
    display: flex;
    align-items: center;
    gap: 8px;
}
.widget-title::before {
    content: '';
    width: 6px;
    height: 6px;
    background: var(--accent-cyan);
    border-radius: 50%;
    box-shadow: none;
}
.widget-row {
    display: flex;
    justify-content: space-between;
    padding: 4px 0;
    min-width: 0;
    gap: 10px;
}
.widget-label {
    color: var(--text-dim);
    flex-shrink: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
}
.widget-value {
    color: var(--text-bright);
    flex-shrink: 0;
    font-weight: 500;
}
.widget-value.green { color: var(--accent-green); }
.widget-value.red { color: var(--accent-red); }
.widget-value.cyan { color: var(--accent-cyan); }
.widget-value.purple { color: var(--accent-purple); }
.widget-value.yellow { color: var(--accent-yellow); }

/* Hide empty changes widget */
.widget.hidden-changes { display: none; }

.changes-session-titles {
    display: flex;
    flex-direction: row;
    align-items: center;
    gap: 16px;
    margin-bottom: 10px;
    min-width: 0;
}
.changes-title-stack {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
    flex: 1 1 auto;
}
.changes-session-mark {
    flex: 0 0 auto;
}
.changes-pr-title,
.changes-generated-title {
    display: flex;
    align-items: baseline;
    gap: 6px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 0.75rem;
    font-weight: 600;
}
.changes-pr-title > :last-child,
.changes-generated-title > :last-child {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
}
.changes-session-titles .changes-pr-title:not(:first-child) {
    font-weight: 500;
}
.changes-pr-ident {
    color: inherit;
    text-decoration: none;
}
@media (hover: hover) and (pointer: fine) {
.changes-pr-ident:hover { text-decoration: underline; }
}
.changes-pr-num { font-weight: 700; text-decoration: underline; }
.changes-session-titles .session-mark {
    font-weight: 500;
}
.changes-pr-title { color: #bc8cff; }
.changes-generated-title { color: #58a6ff; }

/* Single column when changes hidden (Git spans full width) */
.widgets-content.no-changes { grid-template-columns: 1fr; }

/* Git status turned off in the drawer (View panel → In the drawer):
   hide the git widget and its header aggregate, let Changes span full width */
body.hide-section-git .widget[id^="git-"] { display: none; }
body.hide-section-git .wh-git { display: none; }
body.hide-section-git .widgets-content { grid-template-columns: 1fr; }

/* Title history widget - spans full width */
.title-history-widget {
    grid-column: 1 / -1;
}

/* Adjust grid when title history is hidden */
.widgets-content.no-titles .title-history-widget { display: none; }
.titles-list {
    display: flex;
    flex-direction: column;
    gap: 5px;
}
.title-history-legend {
    font-size: 0.625rem;
    font-weight: 500;
}
.title-count-titles { color: #58a6ff; }
.title-count-toplines { color: #fbbf24; }
.titles-list .title-entry {
    display: flex;
    align-items: baseline;
    gap: 7px;
    font-size: 0.75rem;
    line-height: 1.4;
}
.titles-list .title-entry-dot {
    flex: none;
    width: 10px;
    text-align: center;
    font-size: 0.6875rem;
}
.titles-list .title-entry-text {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
}
.titles-list .title-entry-title .title-entry-dot,
.titles-list .title-entry-title .title-entry-text {
    color: #58a6ff;
}
.titles-list .title-entry-topline .title-entry-dot,
.titles-list .title-entry-topline .title-entry-text {
    color: #fbbf24;
}

.slack-threads {
    display: flex;
    flex-direction: column;
    gap: 3px;
}
.changes-list.with-divider {
    border-top: 1px solid rgba(88, 214, 255, 0.16);
    margin-top: 6px;
    padding-top: 6px;
}
.slack-thread,
.slack-thread-text {
    font-size: 0.625rem;
    line-height: 1.35;
    overflow: hidden;
    text-decoration: none;
    text-overflow: ellipsis;
    white-space: nowrap;
}
.slack-thread { color: #58d6ff; }
.slack-thread-text {
    color: #8b949e;
    font-style: italic;
    margin-top: -2px;
    padding-left: 10px;
}
@media (hover: hover) and (pointer: fine) {
.slack-thread:hover,
.slack-thread-text:hover { text-decoration: underline; }
}

/* Stack widgets for multi-column layouts */
.container[data-layout="2"] .widgets-content,
.container[data-layout="3"] .widgets-content,
.container[data-layout="4"] .widgets-content,
.container[data-layout="fit"] .widgets-content {
    grid-template-columns: 1fr;
}

/* Mobile responsive */
@media (max-width: 768px) {
    .widgets-content { grid-template-columns: 1fr !important; }
    .widgets-header {
        padding: 8px 10px;
        gap: 4px;
        font-size: 0.5625rem;
    }
    .widgets-header-row2 {
        gap: 6px;
        min-width: 0;
    }
    .widgets-header-row2 .wh-stat {
        flex: 0 0 auto;
        gap: 2px;
        min-width: 0;
    }
    .widgets-header-row2 .wh-tools {
        flex: 1 1 46px;
        max-width: 58px;
        overflow: hidden;
    }
    .widgets-header-row2 .wh-tools .wh-value {
        min-width: 0;
        overflow: hidden;
        white-space: nowrap;
    }
    .widgets-header-row2 .wh-git {
        display: none;
    }
    .widgets-header-row2 .wh-icon {
        font-size: 0.5625rem;
    }
    .container {
        padding: 10px;
    }
    .session-card {
        min-width: 0;
        max-width: 100%;
        border-radius: 8px;
        margin-bottom: 12px;
    }
    .session-card:last-child {
        margin-bottom: 0;
    }
    .session-header {
        padding: 12px 14px;
        gap: 10px;
        border-radius: 7px 7px 0 0;
    }
    .input-area {
        border-radius: 0 0 7px 7px;
    }
    .terminal {
        font-size: 0.625rem;
        line-height: 1;
        padding: 10px;
    }
    .widget {
        padding: 12px;
    }
    .input-area {
        padding: 12px;
    }
    .permission-bar {
        padding: 12px 14px;
    }
    .perm-btn {
        padding: 10px 14px;
        font-size: 0.6875rem;
    }
    .perm-hint {
        display: none;
    }
}

/* Phones: sessions run edge-to-edge (tablets keep the small margin above) */
@media (max-width: 600px) {
    .container {
        padding-left: 0;
        padding-right: 0;
    }
    .session-card {
        border-left: none;
        border-right: none;
        border-radius: 0;
    }
    .session-header,
    .input-area {
        border-radius: 0;
    }
}

/* Git files list */
.git-file {
    display: flex;
    gap: 8px;
    padding: 3px 0;
    align-items: center;
    min-width: 0;
}
.git-file .path {
    color: var(--text-bright);
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
}
.git-file .diff {
    flex-shrink: 0;
    white-space: nowrap;
    display: flex;
    gap: 6px;
    align-items: center;
}

/* Changes list */
.change-item {
    display: flex;
    gap: 6px;
    padding: 3px 0;
    align-items: center;
    min-width: 0;
}
.change-item .name {
    color: var(--text-bright);
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
}
.change-item .name-scope {
    color: var(--text-dim, #8b949e);
}
.commit-history {
    min-width: 0;
}
.commit-history.with-divider {
    margin-top: 10px;
    padding-top: 10px;
    border-top: 1px solid rgba(139, 148, 158, 0.18);
}
.commit-history-title {
    display: flex;
    justify-content: space-between;
    gap: 10px;
    margin-bottom: 6px;
    color: #8b949e;
    font-size: 0.625rem;
    text-transform: none;
    letter-spacing: 0.7px;
}
.commit-list {
    display: flex;
    flex-direction: column;
    gap: 3px;
}
.commit-entry {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    gap: 8px;
    align-items: baseline;
    min-width: 0;
    padding: 2px 0;
}
.commit-sha {
    color: #7ee787;
    font-size: 0.625rem;
}
a.commit-sha {
    text-decoration: none;
}
a.commit-sha:hover {
    text-decoration: underline;
}
.commit-subject {
    color: var(--text-bright);
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
}
.commit-time {
    color: var(--text-dim);
    font-size: 0.625rem;
    white-space: nowrap;
}
`;
