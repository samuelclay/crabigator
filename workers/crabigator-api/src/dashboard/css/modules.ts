export const modulesCss = `
/* Shared card heading: expansion reveals the terminal, not a different title. */
.container .session-card:not(.session-fullscreen) { margin-bottom: 12px; border: 1px solid var(--border-dim); border-radius: 10px; }
.container .session-card .session-header { padding: 12px 14px; gap: 10px; border-radius: 10px 10px 0 0; align-items: flex-start; }
.container .session-row .session-header { border-radius: 10px; }
.session-heading-button { background: none; border: 0; padding: 0; text-align: left; color: inherit; font: inherit; cursor: pointer; }
.session-heading-button:focus-visible { outline: 2px solid var(--accent-cyan); outline-offset: 4px; border-radius: 3px; }
.container .session-header .title-row { align-items: baseline; gap: 8px; }
.container .session-header .title { font-size: 0.875rem; font-weight: 500; color: var(--text-bright); white-space: normal; overflow-wrap: anywhere; }
.session-header .session-context { display: flex; flex-wrap: wrap; gap: 4px 10px; font-size: 0.625rem; color: var(--text-dim); }
.container .session-card .session-header .cwd { display: inline; font: inherit; margin: 0; }
.session-header .branch { color: #7ee787; font: inherit; }
.session-header .row-computer { font: inherit; }
.session-header .session-row-lines { display: flex; flex-direction: column; gap: 4px; min-width: 0; }
.session-header .session-row-lines:empty, .session-header .branch:empty, .session-header .row-computer:empty, .session-header .cwd:empty { display: none; }
/* Row spacing in the List: Tight keeps a title on one line, Relaxed gives it room. */
body[data-row-spacing="compact"] .container .session-row .session-header { padding-block: 6px; }
body[data-row-spacing="compact"] .container .session-row .title { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
body[data-row-spacing="compact"] .session-row .session-info, body[data-row-spacing="compact"] .session-row .session-row-lines { gap: 2px; }
body[data-row-spacing="relaxed"] .container .session-row .session-header { padding-block: 18px; }
body[data-row-spacing="relaxed"] .session-row .session-info, body[data-row-spacing="relaxed"] .session-row .session-row-lines { gap: 7px; }
.container .session-header .generated-title { font-family: var(--font-ui); max-width: none; color: #8bbcf0; }
.container .session-header .session-actions { gap: 4px; min-height: 36px; }
.container .session-header .collapse-btn { min-width: 28px; min-height: 28px; font-size: 1.25rem; }
@media (max-width: 720px) {
    .container .session-card .session-header { flex-wrap: wrap; padding: 12px; }
    .session-header .session-info { flex-basis: 100%; }
    .session-header .session-actions { margin-left: auto; }
}
/* A permanent one-line handle, with independently opened modules above it. */
.has-modules .widgets-panel { display: flex; flex-direction: column; min-height: 0; }
.has-modules .widgets-header { flex: none; flex-direction: row; align-items: center; padding: 0 0 0 6px; gap: 8px; height: 44px; font-size: 0.6875rem; border-top: 1px solid var(--border-dim); }
.has-modules .widgets-header > span { flex: none; }
.has-modules .widgets-header-row2 { flex: 1; min-width: 0; flex-wrap: nowrap; overflow-x: auto; scrollbar-width: none; white-space: nowrap; height: 44px; gap: 10px; }
.has-modules .wh-icon { font-size: inherit; }
.has-modules .wh-stat { flex: none; }
.has-modules .widgets-header .collapse-btn { align-self: stretch; width: 44px; padding: 0; background: #d7af5f0b; color: #d7af5f; font-size: 1.25rem; transform: rotate(180deg); transition: transform .3s cubic-bezier(.2,1.5,.5,1); }
.has-modules.widgets-collapsed .widgets-header .collapse-btn { transform: rotate(0); }
.has-modules .wh-stat[data-card-stats="sessionTime"] .wh-value { color: #00afff; }
.has-modules .wh-stat[data-card-stats="thinkingTime"] .wh-value { color: #5fff5f; }
.has-modules .wh-stat[data-card-stats^="prompts"] .wh-icon, .has-modules .wh-stat[data-card-stats^="prompts"] .wh-elapsed { color: #d7af5f !important; }
.has-modules .wh-stat[data-card-stats^="completions"] .wh-icon, .has-modules .wh-stat[data-card-stats^="completions"] .wh-elapsed { color: #ff8700 !important; }
.has-modules .wh-elapsed { font-size: inherit; }
.has-modules .wh-git { display: none; }
.has-modules .widgets-content { display: flex; align-items: stretch; background: var(--bg-card); max-height: min(45vh, 460px); overflow: hidden; transition: max-height .3s cubic-bezier(.2,.8,.2,1), opacity .18s; }
.has-modules.widgets-collapsed .widgets-content { max-height: 0; opacity: 0; overflow: hidden; }
/* The rows scroll; the flow scene beside them fills the drawer's height and never scrolls. */
.module-rows { flex: 1; min-width: 0; overflow-y: auto; }
.module-flow { position: relative; flex: none; width: clamp(96px, 30%, 220px); min-height: 44px; border-left: 1px solid var(--border-dim); background: #0b0f14; }
.module-flow[hidden] { display: none !important; }
.module-flow canvas { position: absolute; inset: 0; width: 100%; height: 100%; }
.session-module { border-bottom: 1px solid var(--border-dim); transform-origin: bottom; transition: transform .3s cubic-bezier(.2,1.4,.5,1), opacity .2s; transition-delay: calc((5 - var(--module-order)) * 25ms); }
.widgets-collapsed .session-module { opacity: 0; transform: translateY(12px) scale(.97); transition-duration: .14s; transition-delay: calc(var(--module-order) * 12ms); }
.session-module[hidden] { display: none; }
.session-module > .module-summary { width: 100%; border: 0; background: transparent; font: inherit; text-align: left; display: flex; align-items: center; gap: 8px; min-height: 44px; padding: 7px 10px; cursor: pointer; font-size: 0.6875rem; color: #d7af5f; }
.module-summary:focus-visible { outline-offset: -3px; }
.module-arrow { font-size: 1.125rem; transition: transform .2s; }
.module-summary[aria-expanded="true"] .module-arrow { transform: rotate(90deg); }
.module-label { font-weight: 600; flex: none; }
.module-preview { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--text-mid); font-weight: normal; }
.module-age { flex: none; color: var(--text-dim); font-size: 0.625rem; white-space: nowrap; }
.module-recap > .module-summary { color: #22d3ee; }
.module-prs > .module-summary { color: #bc8cff; }
.module-titles > .module-summary { color: #58a6ff; }
.module-git > .module-summary { color: #5fff5f; }
.module-commits > .module-summary { color: var(--text-mid); }
/* A zero-fraction track can reopen midway through closing, even as live content changes height. */
.module-reveal { display: grid; grid-template-rows: 0fr; transition: grid-template-rows .19s cubic-bezier(.22,1,.36,1); }
.module-clip { min-height: 0; overflow: hidden; }
.module-reveal .module-body { opacity: 0; transform: translateY(-12px) scale(.99); transform-origin: top; transition: opacity .19s ease-in, transform .19s ease-in; }
.module-summary[aria-expanded="true"] + .module-reveal { grid-template-rows: 1fr; transition-duration: .32s; }
.module-summary[aria-expanded="true"] + .module-reveal .module-body { opacity: 1; transform: none; transition: opacity .24s ease-out, transform .32s cubic-bezier(.2,1.3,.4,1); }
@starting-style {
    .has-modules:not(.widgets-collapsed) .session-module:not([hidden]) { opacity: 0; transform: translateY(12px) scale(.97); }
}
.module-body { padding: 0 10px 10px; }
.module-body .widget, .module-body .session-recap, .module-body .session-prs { padding: 8px 0; background: transparent; border: 0; margin: 0; }
.module-body .session-recap { cursor: default; }
.module-body .pr-list-title, .module-body .session-recap-status, .module-body .changes-session-titles, .module-body .commit-history-title { display: none; }
.module-body .widget-title { margin-bottom: 8px; }
.module-recap .session-recap, .module-recap .session-recap-history { display: none !important; }
.module-recap-row { display: flex; align-items: baseline; gap: 8px; padding: 7px 0; font-size: 0.75rem; line-height: 1.4; }
.module-recap-number { flex: none; color: #22d3ee; font-size: 0.625rem; font-variant-numeric: tabular-nums; }
.module-recap-headline { flex: 1; min-width: 0; overflow-wrap: anywhere; color: var(--text-mid); }
.module-recap-row:first-child .module-recap-headline { color: var(--text-bright); }
.module-body .session-prs .pr-row { padding: 6px 0; background: transparent; border: 0; border-radius: 0; }
.has-modules .widgets-content.no-changes, .has-modules .widgets-content.no-titles { grid-template-columns: none; }
.fullscreen-session-btn { background: none; border: 0; color: var(--text-mid); min-width: 36px; min-height: 36px; font-size: 1.375rem; cursor: pointer; }
.session-fullscreen-open { overflow: hidden; }
.session-card.session-fullscreen { position: fixed; inset: 0; margin: 0; width: 100%; height: 100dvh; max-width: none; max-height: none; border: 0; border-radius: 0; background: var(--bg-card); display: flex; flex-direction: column; padding: env(safe-area-inset-top) env(safe-area-inset-right) env(safe-area-inset-bottom) env(safe-area-inset-left); }
.session-fullscreen::backdrop { background: var(--bg-deep); }
.session-fullscreen > .session-header { flex: none; }
.session-fullscreen > .session-body { display: flex; flex: 1; min-height: 0; }
.session-fullscreen .session-body-inner { display: flex; flex-direction: column; flex: 1; min-height: 0; width: 100%; }
.session-fullscreen .terminal { flex: 1; height: auto !important; min-height: 80px; overflow-y: auto; transition: none; }
.session-fullscreen .widgets-panel, .session-fullscreen .input-area, .session-fullscreen .prompt-panel { flex: none; }
.session-fullscreen .widgets-content { max-height: 40dvh; }
.session-fullscreen.widgets-collapsed .widgets-content { max-height: 0; }
.session-fullscreen .prompt-panel { max-height: 30dvh; overflow-y: auto; }
.session-fullscreen .session-actions > .collapse-btn { display: none; }
.session-fullscreen .session-header .cwd, .session-fullscreen .generated-title { max-width: 70vw; }
@media (prefers-reduced-motion: reduce) {
    .has-modules .widgets-content, .session-module, .module-reveal, .module-reveal .module-body, .module-arrow, .has-modules .widgets-header .collapse-btn { transition: none !important; }
}
`;
