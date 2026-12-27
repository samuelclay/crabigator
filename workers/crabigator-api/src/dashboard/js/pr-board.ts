// Dashboard JavaScript - cross-session PR board
// A web port of the CLI board (src/prs_board.rs + src/ui/pr_cells.rs): the
// same recency sections, repository groups (owner/repo · machine), row anatomy, colors, ordering,
// view toggles, keyboard shortcuts, and quick look pane, rendered from the
// durable D1 record instead of /tmp mirrors. Search greps each live session's
// scrollback through the Worker, falling back to recaps for sessions that
// have ended and no longer hold one.
export const prBoardJs = `
        let prBoardVisible = false;
        let prBoardTimer = null;
        let prBoardThrobTimer = null;
        let prBoardEntries = [];
        let prBoardSessions = [];
        let prBoardSlack = new Map();
        let prBoardLoaded = false;
        let prBoardQuery = '';
        let prBoardExpanded = false;
        let prBoardRendered = [];
        const PRB_MAX_SESSION_PRS = 8;

        // Scrollback search results, keyed by session, for the query that
        // produced them. The desktop board greps each session's local
        // scrollback.log; the Worker greps the same stream for the web.
        let prBoardHits = new Map();
        let prBoardHitsQuery = '';
        let prBoardSearchTimer = null;

        // Row selection and the ⏎-toggled quick look pane. prBoardPeekScroll
        // anchors the pane into the session's transcript; null mirrors the
        // live screen.
        let prBoardSelected = null;
        let prBoardPeekOpen = false;
        let prBoardPeekScroll = null;
        // Which of the selected row's sessions the pane mirrors (PR-view
        // blocks can hold several; other rows at most one).
        let prBoardPeekIdx = 0;
        let prBoardPeekSessionId = null;
        let prBoardPeekSocket = null;
        let prBoardPeekHeartbeat = null;
        let prBoardPeekScreen = '';
        let prBoardPeekLines = [];

        // The board's stored choices (prBoardViewPrefs) live in view-prefs.ts,
        // with the filter bar and the View panel that edit them.

        // Dashboard status colors; semantic roles match the CLI board.
        const PRB_C = {
            purple: '#c5b0df', gray: '#b4bfc7', darkGray: '#91a1ad',
            green: '#a7cfb6', lightGreen: '#a7cfb6', red: '#f29a98', yellow: '#e7c78c',
            orange: '#edb583', cyan: '#9ac9df',
        };
        // Cooldown tints: a session badge or GitHub status cell that changed
        // lights up bright purple and fades over two minutes to a barely
        // visible purple-gray — the brighter the purple, the more recent the
        // change. The CLI board's fade, interpolated between the same stops.
        const PRB_COOLDOWN_MS = 120000;
        const PRB_COOL_SHADES = 128;
        const PRB_COOL_STOPS = [
            [214, 178, 255], [175, 135, 255], [135, 95, 215], [95, 65, 150], [55, 45, 80],
        ];
        // Activity recency: quiet blue surfaces fade toward slate as sessions age.
        // One bucket per time band, in the order of VIEW_BANDS.
        const PRB_BUCKETS = [
            { max: 3600, label: 'Last hour', bg: '#304d59', text: '#d6e3e9' },
            { max: 10800, label: '1–3 hours', bg: '#2c434f', text: '#d6e3e9' },
            { max: 21600, label: '3–6 hours', bg: '#273b47', text: '#d6e3e9' },
            { max: 32400, label: '6–9 hours', bg: '#243541', text: '#d6e3e9' },
            { max: 43200, label: '9–12 hours', bg: '#21303b', text: '#b4bfc7' },
            { max: 86401, label: '12–24 hours', bg: '#1d2933', text: '#b4bfc7' },
            { max: Infinity, label: 'Older', bg: '#1b2731', text: '#b4bfc7' },
        ];
        const PRB_THROBBER = ['⠋','⠙','⠹','⠸','⠼','⠴','⠦','⠧','⠇','⠏'];
        // Search needs this many characters, like the CLI: one or two letters
        // match nearly every line and would light up the whole board.
        const PRB_QUERY_MIN = 3;
        // The expanded preview shows this many of the most recent matches.
        const PRB_PREVIEW_MATCHES = 3;

        function togglePrBoard() {
            if (typeof conductorVisible !== 'undefined' && conductorVisible) hideConductor();
            if (typeof toplineVisible !== 'undefined' && toplineVisible) hideTopline();
            prBoardVisible = !prBoardVisible;
            const board = document.getElementById('pr-board-view');
            const sessionsEl = document.getElementById('sessions');
            const btn = document.getElementById('pr-board-btn');
            if (board) board.hidden = !prBoardVisible;
            if (sessionsEl) sessionsEl.style.display = prBoardVisible ? 'none' : '';
            if (btn) btn.classList.toggle('active', prBoardVisible);
            document.getElementById('session-list-btn')?.classList.toggle('active', !prBoardVisible);
            // The filter bar and an open View panel follow the view on screen.
            closeViewPanel();
            renderFilterBar();
            if (!prBoardVisible) {
                parkBoardTerminals();
                rerenderSessions();
            }
            if (prBoardVisible) {
                if (board && !board.dataset.shell) {
                    board.dataset.shell = '1';
                    board.innerHTML = prbShellHtml();
                    prbBindSearch();
                    prbBindAdd();
                }
                if (!prOverridesLoadStarted) {
                    prOverridesLoadStarted = true;
                    loadPrOverrides();
                }
                renderPrBoard();
                loadPrBoard();

                prBoardThrobTimer = setInterval(prbTickThrobber, 100);
            } else {
                prbClosePeek();

                if (prBoardThrobTimer) { clearInterval(prBoardThrobTimer); prBoardThrobTimer = null; }
            }
        }

        function parkBoardTerminals() {
            const list = document.getElementById('sessions');
            for (const [, data] of sessions) {
                if (data.element.closest('#pr-board-view')) list.appendChild(data.element);
            }
        }

        function mountBoardTerminals() {
            if (!prBoardVisible) return;
            const board = document.getElementById('pr-board-view');
            const mounted = new Set();
            for (const item of prBoardRendered) {
                const row = board.querySelector('[data-key="' + CSS.escape(item.key) + '"]');
                if (!row) continue;
                for (const session of prbRowSessions(item)) {
                    const id = session.session_id;
                    if (!expandedSessions.has(id) || mounted.has(id)) continue;
                    const card = sessions.get(id)?.element;
                    if (card) { if (card.parentElement !== row) row.appendChild(card); mounted.add(id); }
                }
            }
            // Keep opened terminals reachable when board filters hide their rows.
            for (const id of expandedSessions) {
                const card = sessions.get(id)?.element;
                if (card && !mounted.has(id) && card.parentElement !== board) board.appendChild(card);
            }
            restoreSessionFullscreen();
        }

        // Underline the key in the label, or prefix it when it isn't there.
        function prbMnemonic(key, label) {
            if (key.length === 1) {
                const idx = label.toLowerCase().indexOf(key.toLowerCase());
                if (idx >= 0) {
                    return label.slice(0, idx) + '<u>' + label.charAt(idx) + '</u>' + label.slice(idx + 1);
                }
            }
            return '<u>' + key + '</u> ' + label;
        }

        function prbShellHtml() {
            const keys = [
                prbMnemonic('↑↓', 'select'),
                prbMnemonic('⏎', 'peek'),
                prbMnemonic('/', 'search'),
                prbMnemonic('w', 'watch'),
                prbMnemonic('q', 'quit'),
            ].join(' · ');
            return '<div class="prb-head">'
                + '<span class="prb-hdr">⑆ Crabigator PR board</span>'
                + '<span class="prb-keys">' + keys + '</span>'
                + '<span class="prb-addwrap"><input id="prb-add" placeholder="◉ watch a PR URL (w)" spellcheck="false" autocomplete="off"></span>'
                + '<span class="prb-searchwrap"><input id="prb-search" placeholder="/ search" spellcheck="false" autocomplete="off"><span id="prb-matches"></span></span>'
                + '</div><div class="prb-body" id="prb-body"></div>'
                + '<div class="prb-peek" id="prb-peek" hidden>'
                + '<div class="prb-peek-top"><span class="prb-peek-title" id="prb-peek-title"></span>'
                + '<span class="prb-peek-keys" id="prb-peek-keys"></span></div>'
                + '<div class="prb-peek-body" id="prb-peek-body"></div></div>';
        }

        function prbBindSearch() {
            const input = document.getElementById('prb-search');
            if (!input) return;
            input.addEventListener('input', () => {
                prBoardQuery = input.value;
                prbScheduleSearch();
                renderPrBoardBody();
            });
            input.addEventListener('keydown', e => {
                if (e.key === 'Escape') {
                    prbClearSearch();
                    input.blur();
                } else if (e.key === 'Tab') {
                    // Tab flips the previews between one snippet and the last
                    // few matches with context, like the CLI's Tab context.
                    e.preventDefault();
                    prBoardExpanded = !prBoardExpanded;
                    renderPrBoardBody();
                }
                e.stopPropagation();
            });
        }

        function prbBindAdd() {
            const input = document.getElementById('prb-add');
            if (!input) return;
            input.addEventListener('keydown', e => {
                if (e.key === 'Enter') {
                    prbSubmitWatch(input);
                } else if (e.key === 'Escape') {
                    input.value = '';
                    input.blur();
                }
                e.stopPropagation();
            });
        }

        // Parse a watch target: a full PR URL or owner/repo#123.
        function prbParseWatchTarget(text) {
            const url = /https:\\/\\/github\\.com\\/([A-Za-z0-9_.-]+)\\/([A-Za-z0-9_.-]+)\\/pull\\/(\\d+)/.exec(text);
            if (url) return { owner: url[1], repo: url[2], number: Number(url[3]) };
            const short = /^([A-Za-z0-9_.-]+)\\/([A-Za-z0-9_.-]+)#(\\d+)$/.exec(text.trim());
            if (short) return { owner: short[1], repo: short[2], number: Number(short[3]) };
            return null;
        }

        // Add ({ owner, repo, number, url }) or remove ({ …, remove: true })
        // one watch.
        function prbPostWatch(body) {
            return fetch('/api/prs/watched', {
                method: 'POST',
                headers: Object.assign({ 'Content-Type': 'application/json' }, getAuthHeaders()),
                body: JSON.stringify(body),
            });
        }

        async function prbSubmitWatch(input) {
            const flashError = () => {
                input.classList.add('prb-add-error');
                setTimeout(() => input.classList.remove('prb-add-error'), 1200);
            };
            const target = prbParseWatchTarget(input.value);
            if (!target || !target.number) {
                flashError();
                return;
            }
            try {
                const res = await prbPostWatch(Object.assign({}, target, {
                    url: 'https://github.com/' + target.owner + '/' + target.repo
                        + '/pull/' + target.number,
                }));
                if (!res.ok) throw new Error();
                input.value = '';
                input.blur();
                loadPrBoard();
            } catch (e) {
                flashError();
            }
        }

        async function prbRemoveWatch(pr) {
            try {
                await prbPostWatch({
                    owner: pr.owner, repo: pr.repo, number: pr.number, remove: true,
                });
            } catch (e) {
                // The next board refresh shows whatever actually happened.
            }
            loadPrBoard();
        }

        function prbClearSearch() {
            prBoardQuery = '';
            prBoardExpanded = false;
            prBoardHits = new Map();
            prBoardHitsQuery = '';
            const el = document.getElementById('prb-search');
            if (el) el.value = '';
            renderPrBoardBody();
        }

        // The CLI's keyboard shortcuts, active while the board is open. Keys
        // pressed inside the filter bar, a menu or a panel belong to that control.
        document.addEventListener('keydown', e => {
            if (!prBoardVisible || e.metaKey || e.ctrlKey || e.altKey
                || e.target?.closest('.session-card, .filter-bar, .chip-menu, .view-panel, .settings-container')) return;
            const tag = e.target && e.target.tagName;
            const typing = tag === 'INPUT' || tag === 'TEXTAREA'
                || (e.target && e.target.isContentEditable);
            if (typing) return;
            if (prBoardPeekOpen && prbPeekKey(e)) return;
            if (e.key === 'ArrowUp' || e.key === 'k') {
                e.preventDefault();
                prbStepSelection(-1);
            } else if (e.key === 'ArrowDown' || e.key === 'j') {
                e.preventDefault();
                prbStepSelection(1);
            } else if (e.key === 'Enter') {
                e.preventDefault();
                prbTogglePeek();
            } else if (e.key === '/') {
                e.preventDefault();
                const el = document.getElementById('prb-search');
                if (el) el.focus();
            } else if (e.key === 'w') {
                e.preventDefault();
                const el = document.getElementById('prb-add');
                if (el) el.focus();
            } else if (e.key === 'r') prBoardToggleRecap();
            else if (e.key === 's') prBoardToggleView();
            else if (e.key === 'a') prBoardCycleAge();
            else if (e.key === 'l') prBoardToggleLive();
            else if (e.key === 'Escape' && prBoardQuery) prbClearSearch();
            else if (e.key === 'q' || e.key === 'Escape') togglePrBoard();
        });

        // The same choices the filter bar and the View panel make, on the
        // terminal board's keys: l, r, s and a.
        function prBoardToggleLive() {
            setBoardLiveOnly(!prBoardViewPrefs.liveOnly);
        }
        function prBoardToggleRecap() {
            toggleViewSetItem('board', 'recap');
            renderPrBoard();
            renderViewPanel();
        }
        // Flip between one row per session and one block per primary PR.
        function prBoardToggleView() {
            setBoardLead(prBoardViewPrefs.view === 'prs' ? 'sessions' : 'prs');
        }
        // Selection keys differ between the two, so it starts fresh.
        function setBoardLead(view) {
            if (prBoardViewPrefs.view === view) return;
            prBoardViewPrefs.view = view;
            savePrBoardView();
            prBoardSelected = null;
            prBoardPeekIdx = 0;
            if (prBoardPeekOpen) prbClosePeek();
            renderPrBoard();
            renderViewPanel();
        }
        function prBoardCycleAge() {
            const next = (viewBandIndex(prBoardViewPrefs.maxAgeHours) + 1) % VIEW_BANDS.length;
            setBoardWindow(VIEW_BANDS[next].hours);
        }
        async function loadPrBoard(refreshTopline = false) {
            const body = document.getElementById('prb-body');
            const wantTopline = refreshTopline || (typeof toplineVisible !== 'undefined' && toplineVisible);
            try {
                const res = await fetch(wantTopline ? '/api/prs/board?topline=1' : '/api/prs/board',
                    { headers: getAuthHeaders() });
                if (!res.ok) {
                    if (body && !prBoardLoaded) body.innerHTML = '<div class="prb-empty">Could not load the PR board ('
                        + res.status + '). Pair this browser from a session first.</div>';
                    return;
                }
                const data = await res.json();
                prBoardEntries = data.prs || [];
                prBoardSessions = data.sessions || [];
                prBoardSlack = new Map((data.slack || []).map(t => [t.url, t]));
                prBoardLoaded = true;
                const boardSessions = [...prBoardSessions];
                for (const entry of prBoardEntries) {
                    for (const session of entry.sessions || []) boardSessions.push(session);
                }
                claimMarksFor(boardSessions);
                const metadata = new Map(boardSessions.map(s => [s.session_id, s]));
                allSessions = allSessions.map(session => {
                    const detail = metadata.get(session.id);
                    if (!detail) return session;
                    // A number the board does not have (context from a desktop
                    // that never reported it) must not erase one already known.
                    const known = Object.fromEntries(Object.entries(detail.stats || {}).filter(([, value]) => value != null));
                    return { ...detail, ...session, title: detail.title, recap: detail.recap, branch: detail.branch,
                        stats: { ...session.stats, ...known } };
                });
                for (const session of allSessions) {
                    if (sessions.get(session.id)?.element.classList.contains('session-row')) updateSessionHeader(session);
                }
                scheduleSidebarUpdate();
                // New data can add a computer to the filter bar, or move a
                // session across the edge of the chosen time window.
                renderFilterBar();
                refreshListFilter();
                if (prBoardVisible) renderPrBoardBody();
                if (typeof renderToplineBody === 'function') renderToplineBody();
            } catch (e) {
                if (body && !prBoardLoaded) body.innerHTML = '<div class="prb-empty">Could not load the PR board.</div>';
            }
        }

        function renderPrBoard() {
            renderFilterBar();
            renderPrBoardBody();
        }

        // ── Formatting shared with the CLI ─────────────────────────────

        // Coarse ages so the board doesn't look like it's thrashing.
        function prbAge(secs) {
            if (secs <= 89) return '1m';
            if (secs < 3600) return Math.ceil(secs / 60) + 'm';
            if (secs < 86400) return Math.floor(secs / 3600) + 'h';
            return Math.floor(secs / 86400) + 'd';
        }
        function prbBucketIndex(ageSecs) {
            for (let i = 0; i < PRB_BUCKETS.length; i++) {
                if (ageSecs < PRB_BUCKETS[i].max) return i;
            }
            return PRB_BUCKETS.length - 1;
        }
        function prbRecencyColor(ageSecs) {
            return PRB_BUCKETS[prbBucketIndex(ageSecs)].bg;
        }
        function prbAgePart(icon, ts, now) {
            if (!ts) return '<span style="color:' + PRB_C.darkGray + '">' + icon + ' —</span>';
            const age = Math.max(0, now - ts);
            return '<span style="color:' + prbRecencyColor(age) + '">' + icon + ' ' + prbAge(age) + '</span>';
        }
        // Cut text to a character budget, ellipsizing when it doesn't fit.
        function prbTruncate(text, max) {
            if (max <= 0) return '';
            return text.length <= max ? text : text.slice(0, Math.max(1, max - 1)) + '…';
        }

        function prbThrobFrame() { return Math.floor(Date.now() / 100) % PRB_THROBBER.length; }
        function prbTickThrobber() {
            prbApplyCooldowns();
            const els = document.querySelectorAll('#pr-board-view .prb-throb');
            if (!els.length) return;
            const ch = PRB_THROBBER[prbThrobFrame()];
            els.forEach(el => { el.textContent = ch; });
        }

        function prbSessionState(s) {
            if (!s.active) return 'ended';
            const st = String(s.state || '').toLowerCase();
            return ['ready', 'thinking', 'waiting_on_tasks', 'permission', 'question', 'complete', 'interrupted'].includes(st)
                ? st : (s.active ? 'ready' : 'complete');
        }
        // Pick the state that needs the user's attention when a PR represents
        // more than one session.
        function prbAggregateState(sessions) {
            const rank = { permission: 6, question: 5, thinking: 4, waiting_on_tasks: 3, interrupted: 2, ready: 1, complete: 0, ended: -1 };
            let best = null;
            for (const s of sessions) {
                const st = prbSessionState(s);
                if (best === null || rank[st] > rank[best]) best = st;
            }
            return best;
        }
        // Quiet states are a colored glyph; the two that wait on the user
        // shout — »?« on orange for a question, »!« on yellow for a
        // permission prompt — matching the CLI board's badge.
        function prbStateIcon(state) {
            if (state === null) return '';
            if (state === 'ended') return '<span title="Session disconnected or ended" style="color:' + PRB_C.gray + '">○</span>';
            if (state === 'question') return '<span class="prb-badge prb-ask" title="Asking you a question">»?«</span>';
            if (state === 'permission') return '<span class="prb-badge prb-perm" title="Waiting for permission">»!«</span>';
            if (state === 'waiting_on_tasks') {
                return '<span class="task-layers" role="img" title="Waiting on tasks" aria-label="Waiting on tasks"></span>';
            }
            if (state === 'thinking') {
                return '<span class="prb-throb" style="color:' + PRB_C.green + '">'
                    + PRB_THROBBER[prbThrobFrame()] + '</span>';
            }
            const map = {
                ready: ['○', PRB_C.gray], complete: ['✓', PRB_C.purple],
                interrupted: ['⊘', PRB_C.red],
            };
            const m = map[state] || ['○', PRB_C.gray];
            return '<span style="color:' + m[1] + '">' + m[0] + '</span>';
        }
        // ── Cooldown tints ─────────────────────────────────────────────
        // What each badge and status cell last showed, and when it changed
        // (0 until a change is seen, so the first load lights nothing up).
        const prbCooldowns = new Map();
        function prbSessionCoolKey(s) { return 'session:' + s.session_id; }
        function prbPrCoolKey(pr, col) {
            return 'pr:' + pr.owner + '/' + pr.repo + '#' + pr.number + ':' + col;
        }
        function prbRecordCooldown(key, sig, changedAt) {
            const seen = prbCooldowns.get(key);
            if (!seen) prbCooldowns.set(key, { sig, changedAt: 0 });
            else if (seen.sig !== sig) { seen.sig = sig; seen.changedAt = changedAt; }
        }
        function prbObserveCooldown(key, sig) {
            prbRecordCooldown(key, sig, Date.now());
        }
        // A session entering thinking is the user's own prompt, not news; the
        // change registers but any active glow goes out.
        function prbObserveSession(s) {
            const state = prbSessionState(s);
            if (isWorkingState(state)) prbRecordCooldown(prbSessionCoolKey(s), state, 0);
            else prbObserveCooldown(prbSessionCoolKey(s), state);
        }
        // Counts glow only when they rise — comment threads getting resolved
        // is quiet; new unresolved ones light up.
        function prbObserveCounter(key, count) {
            const seen = prbCooldowns.get(key);
            const rose = !!seen && Number(seen.sig) < count;
            prbRecordCooldown(key, String(count), rose ? Date.now() : 0);
        }
        // The GitHub status columns that cool down; the rest never tint.
        const PRB_COOL_COLUMNS = ['state', 'ci', 'review', 'merge'];
        // Record what every badge and status cell shows now, before rendering.
        function prbObserveBoard() {
            for (const e of prBoardEntries) {
                for (const s of e.sessions || []) prbObserveSession(s);
                const texts = new Map(prbStatusParts(e.pr).map(p => [p.col, p.text]));
                for (const col of PRB_COOL_COLUMNS) {
                    prbObserveCooldown(prbPrCoolKey(e.pr, col), texts.get(col) || '');
                }
                prbObserveCounter(prbPrCoolKey(e.pr, 'comments'), e.pr.unresolved_comments || 0);
            }
            for (const s of prBoardSessions) prbObserveSession(s);
        }
        // The freshest change among keys, as a Date.now() value; 0 when cold.
        function prbCooldownStart(keys) {
            let start = 0;
            for (const key of keys) {
                const seen = prbCooldowns.get(key);
                if (seen && seen.changedAt > start) start = seen.changedAt;
            }
            return Date.now() - start < PRB_COOLDOWN_MS ? start : 0;
        }
        // The background for a change ageMs old; the cell keeps its own text
        // color on top of it. Null once the cooldown has run out.
        function prbCoolTint(ageMs) {
            if (ageMs >= PRB_COOLDOWN_MS) return null;
            // Walk the gradient: which pair of stops this shade falls
            // between, and how far along it sits.
            const step = Math.floor(ageMs * PRB_COOL_SHADES / PRB_COOLDOWN_MS);
            const along = step / (PRB_COOL_SHADES - 1) * (PRB_COOL_STOPS.length - 1);
            const seg = Math.min(Math.floor(along), PRB_COOL_STOPS.length - 2);
            const f = along - seg;
            const from = PRB_COOL_STOPS[seg], to = PRB_COOL_STOPS[seg + 1];
            const mix = i => Math.floor(from[i] + (to[i] - from[i]) * f);
            return 'rgb(' + mix(0) + ',' + mix(1) + ',' + mix(2) + ')';
        }
        // Wrap a cell that changed recently so prbApplyCooldowns can paint it.
        function prbCool(html, keys) {
            const start = prbCooldownStart(keys);
            return start ? '<span class="prb-cool" data-cool="' + start + '">' + html + '</span>' : html;
        }
        // Paint every cooling cell by its age; runs with the throbber tick so
        // the tint moves without re-rendering the board.
        function prbApplyCooldowns() {
            const now = Date.now();
            document.querySelectorAll('#pr-board-view .prb-cool').forEach(el => {
                const tint = prbCoolTint(now - Number(el.dataset.cool));
                if (!tint) {
                    el.classList.remove('prb-cool');
                    el.style.background = '';
                    return;
                }
                el.style.background = tint;
            });
        }

        // "{state} ⟩ prompt-age ⋖ completion-age", each age keeping its own
        // recency color because the two events can be hours apart. The badge
        // wears a cooldown tint after a state change; the two shouting states
        // keep their own backgrounds.
        function prbActivityCell(sessions, now) {
            const prompted = Math.max(0, ...sessions.map(s => s.prompts_changed_at || 0));
            const completed = Math.max(0, ...sessions.map(s => s.completions_changed_at || 0));
            const state = prbAggregateState(sessions);
            const icon = prbStateIcon(state);
            const badge = state === 'question' || state === 'permission' || isWorkingState(state)
                ? icon : prbCool(icon, sessions.map(prbSessionCoolKey));
            // "Last prompt" and "Last completion" each show or hide their column.
            const ages = [];
            if (viewSets.board.promptRecency) ages.push(prbAgePart('⟩', prompted, now));
            if (viewSets.board.completionRecency) ages.push(prbAgePart('⋖', completed, now));
            return [badge].concat(ages).join(' ');
        }
        // The lines a session can add under its title on the board: times,
        // counts, git and changes. The recap and the two ages have their own
        // places in the row.
        function prbSessionLinesHtml(s, now) {
            const show = Object.assign({}, viewSets.board, { recap: false, promptRecency: false, completionRecency: false });
            const html = sessionRowLinesHtml(boardRowFacts(s, now), show);
            return html ? '<div class="prb-lines">' + html + '</div>' : '';
        }
        // Keep unfinished turns current, including while their tasks run.
        function prbSessionIsWorking(s) {
            if (!s || s.active === false) return false;
            const st = prbSessionState(s);
            return isWorkingState(st) || st === 'permission' || st === 'question';
        }
        // Last prompt (or session start before the first), or now while working.
        function prbSessionFreshness(s, now) {
            if (prbSessionIsWorking(s)) return now;
            return s.prompts_changed_at || s.started_at || 0;
        }
        function prbActivityTime(sessions, now) {
            return Math.max(0, ...sessions.map(s => prbSessionFreshness(s, now)));
        }
        // A PR row's recency, unix seconds: its newest session clock. With
        // no session time to follow (for example, a watch) the
        // PR's own events place it — GitHub's updatedAt, the close, or its
        // last mention here.
        // Paired computer, without stray spaces or a trailing .local. Empty
        // when unknown. The filter menu and the List's filter name computers
        // with this too, so one choice matches everywhere.
        function prbDeviceLabel(session) {
            return String((session && session.device_name) || '').trim().replace(/\\.local$/, '').trim();
        }
        // One list per computer, preserving session order. A PR with no
        // sessions is a single unnamed group (a watch).
        function prbSessionsByDevice(sessions) {
            if (!groupByComputer) return [{ machine: '', sessions: sessions || [] }];
            const groups = [];
            const index = new Map();
            for (const session of sessions || []) {
                const machine = prbDeviceLabel(session);
                let group = index.get(machine);
                if (!group) {
                    group = { machine: machine, sessions: [] };
                    index.set(machine, group);
                    groups.push(group);
                }
                group.sessions.push(session);
            }
            if (!groups.length) groups.push({ machine: '', sessions: [] });
            return groups;
        }
        function prbEntryRecency(e, sessions, now) {
            const prompted = prbActivityTime(sessions, now);
            if (prompted) return prompted;
            return Math.max(
                Math.floor((e.pr.updated_at || 0) / 1000),
                Math.floor((e.pr.closed_at || 0) / 1000),
                Math.floor((e.pr.last_mentioned_at || 0) / 1000));
        }
        // Owners first, then other sessions that track the PR, each id once.
        function prbContributorSessions(e) {
            const out = [];
            const seen = new Set();
            for (const list of [e.sessions, e.touching]) {
                for (const s of list || []) {
                    const key = s.session_id || s.dir_name;
                    if (!key || seen.has(key)) continue;
                    seen.add(key);
                    out.push(s);
                }
            }
            return out;
        }

        // Provider markers: ᛝ Claude, ⟁ Codex, ↯ Grok, ▣ opencode, ⋀ Antigravity.
        function prbStripMarker(title) {
            let text = String(title || '').replace(/^[ᛝ⟁↯✦✧▣⋀]+\\s+/, '').trim();
            const firstDot = text.indexOf('·');
            if (firstDot !== -1) {
                const first = text.slice(0, firstDot).trim();
                const afterFirst = text.slice(firstDot + 1);
                if (first.toLowerCase() === 'antigravity cli') {
                    text = afterFirst.trim();
                } else {
                    const secondDot = afterFirst.indexOf('·');
                    if (secondDot !== -1 && afterFirst.slice(0, secondDot).trim().toLowerCase() === 'antigravity cli') {
                        text = afterFirst.slice(secondDot + 1).trim();
                    } else if (secondDot === -1 && afterFirst.trim().toLowerCase() === 'antigravity cli') {
                        return '';
                    }
                }
            }
            const lower = text.toLowerCase();
            if (lower === 'antigravity cli' || lower === 'antigravity') return '';
            return text;
        }
        function prbMarker(platform) {
            if (platform === 'codex') return '⟁ ';
            if (platform === 'antigravity') return '⋀ ';
            if (platform === 'grok') return '↯ ';
            if (platform === 'opencode') return '▣ ';
            return 'ᛝ ';
        }
        // A session's own marked title, falling back to its directory name.
        function prbSessionTitle(s) {
            return prbMarker(s.platform) + (prbStripMarker(s.title) || s.dir_name || 'session');
        }
        function prbProviderMarkers(sessions) {
            const order = ['claude', 'codex', 'grok', 'opencode', 'antigravity'];
            const glyphs = { claude: 'ᛝ', codex: '⟁', grok: '↯', opencode: '▣', antigravity: '⋀' };
            const present = new Set((sessions || []).map(s => s.platform));
            let symbols = '';
            for (const platform of order) {
                if (present.has(platform)) symbols += glyphs[platform];
            }
            return symbols ? symbols + '  ' : '';
        }
        // The newest title among a PR's sessions, by when it was set — the
        // same choice the CLI makes, so a stale session can't win.
        function prbLatestSessionTitle(sessions) {
            let best = null;
            for (const s of sessions) {
                const plain = prbStripMarker(s.title);
                if (!plain || plain === s.dir_name) continue;
                const setAt = s.title_set_at || 0;
                if (!best || setAt >= best.setAt) best = { setAt, text: prbMarker(s.platform) + plain };
            }
            return best ? best.text : '';
        }
        // The title a PR row leads with: GitHub's own title, falling back to
        // the newest session title and then the repository name.
        function prbPrTitle(pr, sessions) {
            const prTitle = String(pr.title || '').trim();
            if (prTitle) return prTitle;
            return prbLatestSessionTitle(sessions) || (prbProviderMarkers(sessions) + (pr.repo || 'PR'));
        }

        // The sessions a row's activity aggregates: every touching session on
        // a PR block, the block's own session on a session or workspace row.
        function prbRowSessions(item) {
            return item.kind === 'session' ? [item.session] : item.sessions;
        }
        function prbActivityHtml(item, idx, now) {
            const cell = prbActivityCell(prbRowSessions(item), now);
            if (!prbPeekSession(item)) return '<span class="prb-activity">' + cell + '</span>';
            return '<span class="prb-activity prb-peek-open" data-act="peek" data-idx="' + idx
                + '" title="Quick look at this session (⏎)">' + cell + '</span>';
        }

        function prbStateLabel(pr) {
            if (pr.state === 'MERGED') return { label: 'merged', color: PRB_C.purple };
            if (pr.state === 'CLOSED') return { label: 'closed', color: PRB_C.red };
            if (pr.is_draft) return { label: 'draft', color: PRB_C.gray };
            if (pr.state === 'OPEN') return { label: 'open', color: PRB_C.lightGreen };
            // No state = never enriched; the desktop retries automatically.
            if (pr.fetch_limited) return { label: 'limit hit', color: PRB_C.yellow };
            if (pr.fetch_error) return { label: 'error', color: PRB_C.red, title: pr.fetch_error };
            if (!pr.refreshed_at) return { label: 'fetch…', color: PRB_C.gray };
            return null;
        }

        // Sort rank for the GitHub state that needs the most attention, and
        // the CLI's whole-board ordering built on it: attention first, then
        // primaries, then recency of discussion.
        function prbAttentionRank(pr) {
            if (!pr.state) return 2;
            if (pr.state === 'MERGED') return 6;
            if (pr.state !== 'OPEN') return 7;
            if (pr.mergeable === 'CONFLICTING' || (pr.checks_failed || 0) > 0) return 0;
            if (pr.review_decision === 'CHANGES_REQUESTED') return 1;
            if (pr.is_draft) return 2;
            if ((pr.checks_pending || 0) > 0) return 3;
            if (pr.review_decision !== 'APPROVED') return 4;
            return 5;
        }
        function prbSortEntries(entries) {
            entries.sort((a, b) => prbAttentionRank(a.entry.pr) - prbAttentionRank(b.entry.pr)
                || (b.primary ? 1 : 0) - (a.primary ? 1 : 0)
                || (b.entry.pr.last_mentioned_at || 0) - (a.entry.pr.last_mentioned_at || 0));
        }

        function prbLink(url, inner) {
            if (!url) return inner;
            return '<a class="prb-a" href="' + escapeHtml(url)
                + '" target="_blank" rel="noopener noreferrer">' + inner + '</a>';
        }

        // GitHub status cells: state, CI, unresolved threads, merge, then the
        // promote/demote and dismiss actions.
        // The GitHub status columns as {col, text, html}. The text is what
        // the cooldown tracker compares between loads.
        function prbStatusParts(pr) {
            const parts = [];
            const st = prbStateLabel(pr);
            if (st) {
                parts.push({ col: 'state', text: st.label, html: '<span style="color:' + st.color + '"'
                    + (st.title ? ' title="' + escapeHtml(st.title) + '"' : '') + '>' + st.label + '</span>' });
            }
            if (pr.checks_total) {
                let label = '✓ CI';
                let color = PRB_C.green;
                if (pr.checks_failed > 0) {
                    label = '✗' + pr.checks_failed + ' CI';
                    color = PRB_C.red;
                } else if (pr.checks_pending > 0) {
                    label = '●' + pr.checks_pending + ' CI';
                    color = PRB_C.yellow;
                }
                parts.push({ col: 'ci', text: label,
                    html: prbLink(pr.ci_url, '<span style="color:' + color + '">' + label + '</span>') });
            }
            if (pr.unresolved_comments) {
                parts.push({ col: 'comments', text: String(pr.unresolved_comments), html: prbLink(pr.comments_url,
                    '<span style="color:' + PRB_C.orange + '">💬' + pr.unresolved_comments + '</span>') });
            }
            // Review approval state, open PRs only: approved, changes
            // requested, a review dismissed by new commits, or still waiting.
            if (pr.state === 'OPEN') {
                let review = { glyph: '◌', color: PRB_C.darkGray, title: 'Awaiting review' };
                if (pr.review_decision === 'APPROVED') {
                    review = { glyph: '✓', color: PRB_C.green, title: 'Approved' };
                } else if (pr.review_decision === 'CHANGES_REQUESTED') {
                    review = { glyph: '✗', color: PRB_C.red, title: 'Changes requested' };
                } else if (pr.review_dismissed) {
                    review = { glyph: '⊘', color: PRB_C.orange, title: 'Approval dismissed by new commits' };
                }
                parts.push({ col: 'review', text: review.glyph,
                    html: '<span style="color:' + review.color + '" title="' + review.title + '">'
                        + review.glyph + '</span>' });
            }
            if (pr.mergeable === 'CONFLICTING') {
                parts.push({ col: 'merge', text: 'conflicts', html: '<span style="color:' + PRB_C.red + '">conflicts</span>' });
            } else if (pr.mergeable === 'MERGEABLE') {
                const behind = pr.merge_state_status === 'BEHIND';
                const text = behind ? 'behind' : 'clean';
                parts.push({ col: 'merge', text,
                    html: '<span style="color:' + (behind ? PRB_C.yellow : PRB_C.green) + '">' + text + '</span>' });
            }
            return parts;
        }

        // Which entry a click acts on: data-idx names the rendered row, and
        // data-sub picks one PR inside a session-view block.
        function prbIdxAttrs(idx, sub) {
            return 'data-idx="' + idx + '"' + (sub === undefined ? '' : ' data-sub="' + sub + '"');
        }
        function prbStatusCells(pr, idx, primary, sub, sessScope) {
            const cells = prbStatusParts(pr).map(part => prbCool(part.html, [prbPrCoolKey(pr, part.col)]));
            // ↑ promotes a secondary PR, ↓ demotes a primary. Unlike the ★/☆
            // glyph, it works on watched PRs too, so a watch can be promoted
            // instead of only unwatched.
            cells.push('<span class="prb-flip" data-act="flip" ' + prbIdxAttrs(idx, sub)
                + ' title="' + (primary ? 'Make secondary' : 'Make primary') + '">'
                + (primary ? '↓' : '↑') + '</span>');
            // A PR-block ✕ dismisses everywhere; a session sub-row ✕ only
            // dismisses from that session (or its worktree, when scoped so).
            const dismissTitle = sub === undefined
                ? 'Dismiss this PR everywhere'
                : String(sessScope || '').startsWith('path:')
                    ? 'Dismiss this PR from this worktree'
                    : 'Dismiss this PR from this session';
            cells.push('<span class="prb-x" data-act="dismiss" ' + prbIdxAttrs(idx, sub)
                + ' title="' + dismissTitle + '">✕</span>');
            return cells.join('');
        }

        // The scope a session's own dispositions use, and the override one
        // session sees for a PR: its session scope beats its worktree-path
        // scope beats the group row.
        function prbSessScope(s) {
            return (s && s.pr_scope) || ('session:' + ((s && s.session_id) || ''));
        }
        function prbSessionDisposition(pr, s) {
            const scopes = prOverrides.get(pr.owner + '/' + pr.repo + '#' + pr.number);
            if (!scopes || !s) return null;
            return scopes.get('session:' + (s.session_id || ''))
                || scopes.get(prbSessScope(s))
                || scopes.get('')
                || null;
        }

        // The diff and file count both point at the PR's Files-changed tab.
        function prbDiffText(additions, deletions) {
            if (!additions && !deletions) return '';
            return '<span class="prb-add">+' + (additions || 0)
                + '</span> <span class="prb-del">-' + (deletions || 0) + '</span>';
        }
        function prbFilesText(count) {
            return count ? count + ' file' + (count === 1 ? '' : 's') : '';
        }
        // PR view's diff and file-count columns, one cell each so they align
        // down the board. Both open the PR's Files-changed tab when there is one.
        function prbStatsCells(url, additions, deletions, count) {
            const cell = (cls, inner) => {
                if (!inner) return '<span class="' + cls + '"></span>';
                if (!url) return '<span class="' + cls + '">' + inner + '</span>';
                return '<a class="' + cls + '" href="' + escapeHtml(url + '/files')
                    + '" target="_blank" rel="noopener noreferrer">' + inner + '</a>';
            };
            return cell('prb-diff', prbDiffText(additions, deletions))
                + cell('prb-files', escapeHtml(prbFilesText(count)));
        }

        // ── Recap detail (the CLI's r toggle) ──────────────────────────

        function prbLabeled(label, value) {
            const v = String(value || '').trim();
            return v.toLowerCase().startsWith(label.toLowerCase()) ? v : label + ' ' + v;
        }
        function prbDelta(recap) {
            const a = recap.additions || 0, d = recap.deletions || 0;
            if (!a && !d) return '';
            if (a >= 0 && d >= 0) {
                return ' · Δ <span class="prb-add">+' + a + '</span> <span class="prb-del">-' + d + '</span>';
            }
            const net = a - d;
            return ' · Δ net ' + (net >= 0 ? '+' : '') + net;
        }
        function prbRecapRows(recap, now) {
            const ageSecs = recap.generated_at
                ? Math.max(0, now - Math.floor(recap.generated_at / 1000)) : null;
            const age = ageSecs === null ? ''
                : '<span style="color:' + prbRecencyColor(ageSecs) + '">' + prbAge(ageSecs) + '</span>';
            const rows = [{
                icon: '↪', iconColor: PRB_C.darkGray,
                html: escapeHtml(recap.headline) + prbDelta(recap), right: age,
            }];
            for (const b of recap.bullets || []) {
                rows.push({ icon: '•', iconColor: PRB_C.darkGray, html: escapeHtml(b) });
            }
            for (const n of recap.next_prompt_notes || []) {
                rows.push({ icon: '', iconColor: '', html: escapeHtml(prbLabeled('Next:', n)) });
            }
            for (const a of recap.artifacts || []) {
                rows.push({ icon: '', iconColor: '', html: escapeHtml(prbLabeled('Artifact:', a)) });
            }
            return rows;
        }
        function prbDlRowHtml(row, right) {
            const icon = row && row.icon
                ? '<span class="prb-dl-icon" style="color:' + row.iconColor + '">' + row.icon + '</span>' : '';
            const left = row
                ? icon + '<span class="prb-dl-text"'
                    + (row.title ? ' title="' + escapeHtml(row.title) + '"' : '') + '>' + row.html + '</span>'
                : '';
            return '<div class="prb-dl"><span class="prb-dl-left">' + left
                + '</span><span class="prb-dl-right">' + (right || '') + '</span></div>';
        }
        // Slack links pair with recap rows on the right, like the CLI's detail
        // column. Sessions stream the channel name and poster they learned
        // locally, so the label reads "#channel · Author · time"; without
        // that the channel ID in the permalink stands in.
        function prbSlackPostedAt(url) {
            const m = /\\/p(\\d{10})/.exec(url);
            return m ? Number(m[1]) : 0;
        }
        function prbSlackChannelId(url) {
            const m = /\\/archives\\/([A-Z0-9]+)/.exec(url);
            return m ? m[1] : url;
        }
        function prbSlackTime(postedAt) {
            if (!postedAt) return '';
            const date = new Date(postedAt * 1000);
            if (Number.isNaN(date.getTime())) return '';
            return new Intl.DateTimeFormat([], {
                month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit',
            }).format(date);
        }
        function prbSlackLabel(url) {
            const thread = prBoardSlack.get(url);
            const idMatch = /\\/archives\\/([A-Z0-9]+)/.exec(url);
            const channel = (thread && thread.channel) || (idMatch ? idMatch[1] : '');
            const parts = [channel ? '#' + String(channel).replace(/^#/, '') : '#thread'];
            if (thread && thread.author) parts.push(thread.author);
            const time = prbSlackTime((thread && thread.posted_at) || prbSlackPostedAt(url));
            if (time) parts.push(time);
            return parts.join(' · ');
        }
        function prbSlackLinks(pr) {
            const origin = pr.slack_origin_url || '';
            const urls = [];
            if (origin) urls.push(origin);
            for (const u of pr.slack_comment_urls || []) {
                if (!urls.includes(u)) urls.push(u);
            }
            // Origin first, then oldest thread to newest, like the CLI.
            urls.sort((a, b) => (a === origin ? 0 : 1) - (b === origin ? 0 : 1)
                || prbSlackPostedAt(a) - prbSlackPostedAt(b));
            // One link per channel, labeled by whichever permalink knows the
            // most about the conversation — many comment links usually point
            // into the same channel.
            const rank = u => {
                const thread = prBoardSlack.get(u);
                return (thread && thread.author ? 2 : 0)
                    + (thread && thread.channel && thread.channel !== prbSlackChannelId(u) ? 1 : 0);
            };
            const byChannel = new Map();
            for (const u of urls) {
                const key = prbSlackChannelId(u);
                const kept = byChannel.get(key);
                const better = kept === undefined || rank(u) > rank(kept)
                    || (rank(u) === rank(kept) && prbSlackPostedAt(u) > prbSlackPostedAt(kept));
                if (better) byChannel.set(key, u);
            }
            return [...byChannel.values()].map(u => '<a class="prb-slack" href="' + escapeHtml(u)
                + '" target="_blank" rel="noopener noreferrer">' + escapeHtml(prbSlackLabel(u)) + '</a>');
        }
        // The ✦ judgment row, which only open PRs with a note carry.
        function prbJudgmentRows(pr) {
            if (!pr.ai_note || pr.state !== 'OPEN') return [];
            return [{
                icon: '✦', iconColor: PRB_C.yellow, html: escapeHtml(pr.ai_note),
                title: pr.ai_confidence ? pr.ai_confidence + ' confidence it is done' : '',
            }];
        }
        // Detail rows and Slack links share the same lines: each row keeps its
        // own right-hand cell, and leftover links get lines of their own.
        function prbDetailRowsHtml(rows, slack) {
            let html = '';
            for (let i = 0; i < Math.max(rows.length, slack.length); i++) {
                const row = rows[i];
                html += prbDlRowHtml(row, ((row && row.right) || '') + (slack[i] || ''));
            }
            return html;
        }
        // ── Search (scrollback, with recaps for ended sessions) ────────

        function prbPrMatches(entry, q) {
            const pr = entry.pr;
            return String(pr.number).includes(q)
                || String(pr.repo || '').toLowerCase().includes(q)
                || String(pr.owner || '').toLowerCase().includes(q)
                || String(pr.title || '').toLowerCase().includes(q)
                || String(pr.branch || '').toLowerCase().includes(q);
        }
        function prbWorkspaceMatches(s, q) {
            return String(s.repo_owner || '').toLowerCase().includes(q)
                || String(s.repo_name || '').toLowerCase().includes(q)
                || String(s.branch || '').toLowerCase().includes(q)
                || String(s.title || '').toLowerCase().includes(q);
        }
        function prbHighlight(text, q) {
            const lower = text.toLowerCase();
            let out = '', i = 0;
            while (true) {
                const idx = lower.indexOf(q, i);
                if (idx === -1) { out += escapeHtml(text.slice(i)); break; }
                out += escapeHtml(text.slice(i, idx))
                    + '<mark class="prb-mark">' + escapeHtml(text.slice(idx, idx + q.length)) + '</mark>';
                i = idx + q.length;
            }
            return out;
        }
        function prbRecapText(recap) {
            if (!recap || !recap.headline) return [];
            const lines = [recap.headline, ...(recap.bullets || [])];
            for (const n of recap.next_prompt_notes || []) lines.push(prbLabeled('Next:', n));
            for (const a of recap.artifacts || []) lines.push(prbLabeled('Artifact:', a));
            return lines;
        }
        // Trim a matched line so the first occurrence stays visible, dropping
        // the front behind a "…" when the match sits far to the right.
        function prbWindowAroundMatch(line, q, max) {
            const trimmed = line.trim();
            const idx = trimmed.toLowerCase().indexOf(q);
            if (idx === -1) return prbTruncate(trimmed, max);
            const lead = Math.min(15, Math.floor(max / 3));
            if (idx + lead <= max) return prbTruncate(trimmed, max);
            return prbTruncate('…' + trimmed.slice(idx - lead), max);
        }
        // Characters that fit across the board, for the snippet budget.
        function prbCharBudget() {
            const body = document.getElementById('prb-body');
            const width = (body && body.clientWidth) || 900;
            return Math.max(20, Math.floor(width / 6.6));
        }
        // Ask the Worker to grep every live session's scrollback, debounced so
        // typing doesn't fan out a request per keystroke.
        function prbScheduleSearch() {
            const q = prBoardQuery.trim();
            if (prBoardSearchTimer) clearTimeout(prBoardSearchTimer);
            if (q.length < PRB_QUERY_MIN) {
                prBoardHits = new Map();
                prBoardHitsQuery = '';
                return;
            }
            prBoardSearchTimer = setTimeout(() => prbRunSearch(q), 200);
        }
        async function prbRunSearch(q) {
            try {
                const res = await fetch('/api/prs/search?q=' + encodeURIComponent(q),
                    { headers: getAuthHeaders() });
                if (!res.ok) return;
                const data = await res.json();
                if (prBoardQuery.trim() !== q) return;
                prBoardHits = new Map((data.results || []).map(hit => [hit.session_id, hit]));
                prBoardHitsQuery = q;
                renderPrBoardBody();
            } catch (e) {
                // A failed search just leaves the metadata filter in place.
            }
        }
        function prbPreviewHtml(dirName, total, rows, collapsed, q) {
            const count = total + ' match' + (total === 1 ? '' : 'es');
            const head = '⌕ <span class="prb-pv-dir">' + escapeHtml(dirName || '') + '</span> · ';
            if (!prBoardExpanded) {
                const budget = Math.max(10,
                    prbCharBudget() - (8 + String(dirName || '').length + count.length + 3));
                const snippet = prbWindowAroundMatch(collapsed, q, budget);
                return ['<div class="prb-pv">' + head + '<span class="prb-pv-text">'
                    + prbHighlight(snippet, q) + '</span> · ' + count + '</div>'];
            }
            const out = ['<div class="prb-pv">' + head + count + '</div>'];
            for (const row of rows) {
                if (row.gap_before) out.push('<div class="prb-pv prb-pv-ctx prb-pv-gap">⋯</div>');
                const text = prbTruncate(row.text.replace(/\\s+$/, ''), prbCharBudget());
                out.push('<div class="prb-pv prb-pv-ctx">│ <span class="'
                    + (row.is_match ? 'prb-pv-text' : 'prb-pv-dim') + '">'
                    + (row.is_match ? prbHighlight(text, q) : escapeHtml(text)) + '</span></div>');
            }
            return out;
        }
        // Inline excerpts confirming why a search hit. Live sessions match on
        // their scrollback, exactly like the CLI; a session that has ended
        // keeps no scrollback in the cloud, so its recap is what is left.
        function prbPreviewLines(sessions, q) {
            if (q.length < PRB_QUERY_MIN) return [];
            const out = [];
            const seen = new Set();
            for (const s of sessions) {
                const key = s.session_id || s.dir_name;
                if (seen.has(key)) continue;
                seen.add(key);
                const hit = prBoardHitsQuery === q ? prBoardHits.get(s.session_id) : null;
                if (hit && hit.rows && hit.rows.length) {
                    out.push(...prbPreviewHtml(s.dir_name, hit.total, hit.rows, hit.collapsed, q));
                    continue;
                }
                const lines = prbRecapText(s.recap).filter(line => line.toLowerCase().includes(q));
                if (!lines.length) continue;
                const rows = lines.slice(-PRB_PREVIEW_MATCHES)
                    .map(text => ({ text, is_match: true, gap_before: false }));
                out.push(...prbPreviewHtml(
                    s.dir_name, lines.length, rows, lines[lines.length - 1], q));
            }
            return out;
        }

        // ── Rows ───────────────────────────────────────────────────────

        // The ★/☆ toggle that flips a PR between primary and secondary; a
        // pure watch shows ◉ and its click removes the watch instead.
        function prbStarHtml(idx, primary, watched, sub) {
            if (!primary && watched) {
                return '<span class="prb-star watched" data-act="unwatch" ' + prbIdxAttrs(idx, sub)
                    + ' title="Watched — click to stop watching">◉</span>';
            }
            return '<span class="prb-star ' + (primary ? 'primary' : 'secondary')
                + '" data-act="flip" ' + prbIdxAttrs(idx, sub) + ' title="'
                + (primary ? 'Primary — click to make secondary' : 'Secondary — click to make primary')
                + '">' + (primary ? '★' : '☆') + '</span>';
        }
        // The "number: title" identity, linking to the PR on GitHub.
        function prbIdentHtml(pr, title) {
            return '<a class="prb-ident" href="' + escapeHtml(pr.url || '')
                + '" target="_blank" rel="noopener noreferrer">'
                + '<span class="prb-num">#' + pr.number + '</span>: ' + escapeHtml(title) + '</a>';
        }

        // The ◆ title — recap headline label shared by the PR view's session
        // sub-rows and the session view's block headers.
        function prbSessionLabelHtml(s, repoName = '') {
            const headline = s.recap && s.recap.headline ? s.recap.headline : '';
            const showRepo = groupingMode !== 'project' && repoName;
            return '<span class="prb-sub-bullet">◆</span>'
                + sessionMarkChipHtml(s)
                + '<span class="prb-sub-title">' + escapeHtml(prbSessionTitle(s)) + '</span>'
                + (showRepo ? '<span class="prb-proj"> · ' + escapeHtml(repoName) + '</span>' : '')
                + (!groupByComputer && prbDeviceLabel(s)
                    ? '<span class="prb-machine" style="color:' + computerColor(s.device_name) + '"> · ' + escapeHtml(prbDeviceLabel(s)) + '</span>' : '')
                + (headline
                    ? '<span class="prb-sub-headline">— ' + escapeHtml(headline) + '</span>'
                    : '');
        }

        // The recap rows under a session whose row already carries its
        // headline, so the expansion starts after it. Empty unless detail is on.
        function prbSessionRecapTailHtml(s, now) {
            if (!viewSets.board.recap || !s.recap || !s.recap.headline) return '';
            return prbRecapRows(s.recap, now).slice(1)
                .map(row => prbDlRowHtml(row, row.right)).join('');
        }

        // One session-view block: the session's title and recap headline with
        // its activity, then one sub-row per PR it touches — the PR-view row
        // anatomy with the activity column left empty, since the header
        // carries it. Detail adds the recap under the header and each PR's
        // ✦ judgment and Slack links under its row.
        function prbSessViewRowHtml(item, idx, now) {
            const s = item.session;
            let html = '<div class="prb-row' + (item.stale ? ' prb-stale' : '')
                + (item.key === prBoardSelected ? ' prb-sel' : '')
                + '" data-key="' + escapeHtml(item.key) + '">';
            html += '<div class="prb-l1"><span class="prb-l1-left">' + prbSessionLabelHtml(s, item.repoLabel || projectDisplayLabel(item.repoName || ''))
                + '</span>' + prbActivityHtml(item, idx, now)
                + '<span class="prb-status"></span></div>';
            html += prbSessionLinesHtml(s, now);
            html += prbSessionRecapTailHtml(s, now);
            item.prs.slice(0, PRB_MAX_SESSION_PRS).forEach((sub, subIdx) => {
                const pr = sub.entry.pr;
                const star = prbStarHtml(idx, sub.primary, pr.watched, subIdx);
                const ident = prbIdentHtml(pr, prbPrTitle(pr, []));
                const branch = pr.branch
                    ? '<span class="prb-branch">⎇ ' + escapeHtml(pr.branch) + '</span>' : '';
                html += '<div class="prb-sub"><span class="prb-l1-left prb-pr-sub">'
                    + star + ident + branch + '</span>'
                    + '<span class="prb-activity"></span>'
                    + prbStatsCells(pr.url, pr.additions, pr.deletions, pr.changed_files)
                    + '<span class="prb-status">' + prbStatusCells(pr, idx, sub.primary, subIdx, prbSessScope(s))
                    + '</span></div>';
                if (viewSets.board.recap) html += prbPrViewDetailHtml(pr);
            });
            const hidden = item.prs.length - PRB_MAX_SESSION_PRS;
            if (hidden > 0) {
                html += '<div class="prb-sub"><span class="prb-sub-left prb-dl-text">+'
                    + hidden + ' more ' + (hidden === 1 ? 'PR' : 'PRs') + '</span></div>';
            }
            html += item.previews.join('') + '</div>';
            return html;
        }

        // One PR-view block: the PR header row with its sessions' activity,
        // the diff and file count beside its GitHub status, the ✦ judgment
        // and Slack links when detail is on, then one sub-row per touching
        // session with its recap headline.
        function prbPrViewRowHtml(item, idx, now) {
            const pr = item.entry.pr;
            // PR view lists primaries and watches, nothing dimmer.
            const star = prbStarHtml(idx, item.primary, pr.watched);
            const ident = prbIdentHtml(pr, prbPrTitle(pr, item.sessions));
            // A PR no session touches (a watch) shows the age of its latest
            // GitHub event where the sessions' activity would go.
            let activity = '<span class="prb-activity"></span>';
            if (item.sessions.length) {
                activity = prbActivityHtml(item, idx, now);
            } else if (item.activity) {
                const ageSecs = Math.max(0, now - item.activity);
                activity = '<span class="prb-activity" style="color:' + prbRecencyColor(ageSecs)
                    + '">' + prbAge(ageSecs) + '</span>';
            }
            let html = '<div class="prb-row' + (item.stale ? ' prb-stale' : '')
                + (item.key === prBoardSelected ? ' prb-sel' : '')
                + '" data-key="' + escapeHtml(item.key) + '">';
            const repoLabel = item.repoLabel || projectDisplayLabel(item.repoName || '');
            const repoBadge = groupingMode !== 'project' && repoLabel
                ? '<span class="prb-proj"> · ' + escapeHtml(repoLabel) + '</span>' : '';
            html += '<div class="prb-l1"><span class="prb-l1-left">' + star + ident + repoBadge + '</span>'
                + activity + prbStatsCells(pr.url, pr.additions, pr.deletions, pr.changed_files)
                + '<span class="prb-status">' + prbStatusCells(pr, idx, item.primary) + '</span></div>';

            if (pr.branch) {
                html += '<div class="prb-l2"><span class="prb-l2-left"><span class="prb-branch">⎇ '
                    + escapeHtml(pr.branch) + '</span></span></div>';
            }
            if (viewSets.board.recap) html += prbPrViewDetailHtml(pr);
            const peekList = prbPeekSessions(item);
            item.sessions.forEach(s => {
                html += prbPrViewSessionHtml(s, idx, peekList.indexOf(s))
                    + prbSessionLinesHtml(s, now)
                    + prbSessionRecapTailHtml(s, now);
            });
            html += item.previews.join('') + '</div>';
            return html;
        }

        // The PR-view header's detail rows: the ✦ judgment and Slack links.
        // Recaps belong to the session sub-rows in this view.
        function prbPrViewDetailHtml(pr) {
            return prbDetailRowsHtml(prbJudgmentRows(pr), prbSlackLinks(pr));
        }

        // One session beneath a PR-view header: ◆ title — recap headline. The
        // state and ages live on the header row, so a live session's title is
        // what opens the quick look pane. Ended sessions dim.
        function prbPrViewSessionHtml(s, idx, sIdx) {
            const peekable = sIdx >= 0;
            const peekClass = peekable ? ' prb-peek-open' : '';
            const peekAttrs = peekable
                ? ' data-act="peek" data-idx="' + idx + '" data-sidx="' + sIdx
                    + '" title="Quick look at this session (⏎)"'
                : '';
            return '<div class="prb-sub' + (s.active ? '' : ' prb-ended') + '">'
                + '<span class="prb-sub-left' + peekClass + '"' + peekAttrs + '>'
                + prbSessionLabelHtml(s)
                + '</span><span class="prb-activity"></span><span class="prb-status"></span></div>';
        }

        function prbSessionRowHtml(item, idx, now) {
            const s = item.session;
            const title = prbSessionTitle(s);
            // Session rows carry the same diff and file-count columns as PR
            // rows, filled from the session's uncommitted worktree changes.
            const repoLabel = item.repoLabel || projectDisplayLabel(item.repoName || '');
            let html = '<div class="prb-row' + (item.key === prBoardSelected ? ' prb-sel' : '')
                + '" data-key="' + escapeHtml(item.key) + '">';
            html += '<div class="prb-l1"><span class="prb-l1-left">'
                + '<span class="prb-diamond">◇</span>'
                + '<span class="prb-session-title">' + escapeHtml(title) + '</span>'
                + (groupingMode !== 'project' && repoLabel ? '<span class="prb-proj"> · ' + escapeHtml(repoLabel) + '</span>' : '')
                + (!groupByComputer && s.device_name ? '<span class="prb-machine" style="color:' + computerColor(s.device_name) + '"> · ' + escapeHtml(prbDeviceLabel(s)) + '</span>' : '')
                + '<span class="prb-branch">⎇ ' + escapeHtml(s.branch || '(no branch)') + '</span></span>'
                + prbActivityHtml(item, idx, now)
                + prbStatsCells('', s.additions, s.deletions, s.uncommitted)
                + '<span class="prb-status"></span></div>';
            html += prbSessionLinesHtml(s, now);
            if (viewSets.board.recap && s.recap && s.recap.headline) {
                for (const row of prbRecapRows(s.recap, now)) {
                    html += prbDlRowHtml(row, row.right);
                }
            }
            html += item.previews.join('') + '</div>';
            return html;
        }

        // ── Selection and the quick look pane ──────────────────────────

        // A row can be peeked when a session is still running: only a live
        // session has a screen to mirror, matching the CLI's local-mirror rule.
        function prbPeekSessions(item) {
            return prbRowSessions(item).filter(s => s && s.active && s.session_id);
        }
        // The session the pane mirrors for this row: the peek index within a
        // PR-view block's sessions, clamped for rows that hold fewer.
        function prbPeekSession(item) {
            const list = prbPeekSessions(item);
            return list[Math.min(prBoardPeekIdx, list.length - 1)] || null;
        }
        function prbSelectable() {
            return prBoardRendered
                .map((item, index) => (prbPeekSession(item) ? index : -1))
                .filter(index => index >= 0);
        }
        function prbSelectedIndex(selectable) {
            return selectable.findIndex(index => prBoardRendered[index].key === prBoardSelected);
        }
        // The selectable row one step away, clamped at the ends; entering the
        // list from nowhere starts at the nearer edge.
        function prbStepSelection(step) {
            const selectable = prbSelectable();
            if (!selectable.length) return;
            const position = prbSelectedIndex(selectable);
            const next = position === -1
                ? (step > 0 ? 0 : selectable.length - 1)
                : Math.min(Math.max(position + step, 0), selectable.length - 1);
            prbSelect(prBoardRendered[selectable[next]].key);
        }
        function prbSelect(key) {
            if (prBoardSelected === key) return;
            prBoardSelected = key;
            prBoardPeekIdx = 0;
            prbPaintSelection();
            if (prBoardPeekOpen) {
                prBoardPeekScroll = null;
                prbSyncPeekStream();
            }
        }

        // ←→ walk peekable sessions: within a PR-view block's sub-rows first,
        // then into the neighboring rows, clamped at the board's ends.
        function prbStepPeekSession(step) {
            const selectable = prbSelectable();
            const flat = [];
            for (const index of selectable) {
                const count = prbPeekSessions(prBoardRendered[index]).length;
                for (let s = 0; s < count; s++) flat.push([index, s]);
            }
            if (!flat.length) return;
            const item = prbSelectedItem();
            const clamped = item
                ? Math.min(prBoardPeekIdx, prbPeekSessions(item).length - 1) : 0;
            let position = flat.findIndex(([index, s]) =>
                prBoardRendered[index].key === prBoardSelected && s === clamped);
            position = position === -1
                ? (step > 0 ? 0 : flat.length - 1)
                : Math.min(Math.max(position + step, 0), flat.length - 1);
            const [index, s] = flat[position];
            const key = prBoardRendered[index].key;
            if (key === prBoardSelected && s === prBoardPeekIdx) return;
            prBoardSelected = key;
            prBoardPeekIdx = s;
            prbPaintSelection();
            prBoardPeekScroll = null;
            prbSyncPeekStream();
        }
        function prbPaintSelection() {
            const body = document.getElementById('prb-body');
            if (!body) return;
            let selected = null;
            body.querySelectorAll('.prb-row').forEach(row => {
                const on = row.dataset.key === prBoardSelected;
                row.classList.toggle('prb-sel', on);
                if (on) selected = row;
            });
            if (selected) selected.scrollIntoView({ block: 'nearest' });
        }
        function prbSelectedItem() {
            return prBoardRendered.find(item => item.key === prBoardSelected) || null;
        }

        function prbTogglePeek() {
            const selectable = prbSelectable();
            if (!selectable.length) return;
            const position = Math.max(0, prbSelectedIndex(selectable));
            const item = prBoardRendered[selectable[position]];
            prBoardSelected = item.key;
            const session = prbPeekSession(item);
            if (session) toggleCollapse(session.session_id);
            prbPaintSelection();
        }
        function prbClosePeek() {
            prBoardPeekOpen = false;
            prBoardPeekScroll = null;
            const pane = document.getElementById('prb-peek');
            if (pane) pane.hidden = true;
            prbStopPeekStream();
        }
        function prbStopPeekStream() {
            if (prBoardPeekSocket) {
                prBoardPeekSocket.onclose = null;
                prBoardPeekSocket.close();
                prBoardPeekSocket = null;
            }
            if (prBoardPeekHeartbeat) { clearInterval(prBoardPeekHeartbeat); prBoardPeekHeartbeat = null; }
            prBoardPeekSessionId = null;
            prBoardPeekScreen = '';
            prBoardPeekLines = [];
        }
        // Terminal styling carries no meaning in the transcript window, which
        // the CLI also reads ANSI-stripped.
        function prbStripAnsi(text) {
            return String(text || '')
                .replace(/\\x1b\\][^\\x07\\x1b]*(?:\\x07|\\x1b\\\\)/g, '')
                .replace(/\\x1b\\[[0-9;?]*[ -\\/]*[@-~]/g, '')
                .replace(/\\x1b[@-Z\\\\-_]/g, '')
                .replace(/\\r/g, '');
        }
        // Point the pane at whichever session the selected row stands for,
        // opening one stream at a time.
        function prbSyncPeekStream() {
            if (!prBoardPeekOpen) return;
            const item = prbSelectedItem();
            const session = item ? prbPeekSession(item) : null;
            const sessionId = session ? session.session_id : null;
            if (sessionId === prBoardPeekSessionId) { prbRenderPeek(); return; }
            prbStopPeekStream();
            prBoardPeekSessionId = sessionId;
            if (!sessionId) { prbRenderPeek(); return; }
            const socket = new WebSocket(getWebSocketUrl('/sessions/' + sessionId + '/events'));
            prBoardPeekSocket = socket;
            socket.onopen = () => sendViewerHeartbeat(sessionId);
            socket.onmessage = event => {
                let data;
                try { data = JSON.parse(event.data); } catch (e) { return; }
                if (data.type === 'screen') {
                    prBoardPeekScreen = data.content || '';
                } else if (data.type === 'scrollback_history') {
                    prBoardPeekLines = prbStripAnsi(data.content).split('\\n');
                } else if (data.type === 'scrollback' && data.diff) {
                    prBoardPeekLines = prBoardPeekLines.concat(prbStripAnsi(data.diff).split('\\n'));
                } else {
                    return;
                }
                prbRenderPeek();
            };
            socket.onerror = error => console.error('PR board peek WebSocket error:', error);
            socket.onclose = () => {
                if (prBoardPeekSocket !== socket) return;
                prBoardPeekSocket = null;
                if (!prBoardPeekOpen || prBoardPeekSessionId !== sessionId) return;
                setTimeout(() => {
                    if (prBoardPeekOpen && prBoardPeekSessionId === sessionId && !prBoardPeekSocket) {
                        prBoardPeekSessionId = null;
                        prbSyncPeekStream();
                    }
                }, 1000);
            };
            // Keep the desktop streaming this session's screen while we watch.
            prBoardPeekHeartbeat = setInterval(() => sendViewerHeartbeat(sessionId), 10000);
            prbRenderPeek();
        }
        // Visible rows inside the pane, so scrolling steps by real lines.
        function prbPeekInterior() {
            const body = document.getElementById('prb-peek-body');
            if (!body) return 1;
            const lineHeight = parseFloat(getComputedStyle(body).lineHeight) || 16;
            return Math.max(1, Math.floor(body.clientHeight / lineHeight));
        }
        // Step the pane's anchor. null is the live screen; scrolling up anchors
        // a fixed window into the transcript so new output can't shift what is
        // being read, and scrolling past the tail returns to the live screen.
        function prbStepPeekScroll(current, delta, total, interior) {
            const tailTop = Math.max(0, total - interior);
            if (current === null) {
                return delta < 0 && tailTop > 0 ? Math.max(0, tailTop - Math.abs(delta)) : null;
            }
            if (delta < 0) return Math.max(0, current - Math.abs(delta));
            const next = current + Math.abs(delta);
            return next < tailTop ? next : null;
        }
        function prbPeekKey(e) {
            const interior = prbPeekInterior();
            const pageStep = Math.max(1, interior - 1);
            let delta = null;
            if (e.key === 'ArrowUp' || e.key === 'k') delta = -1;
            else if (e.key === 'ArrowDown' || e.key === 'j') delta = 1;
            else if (e.key === 'PageUp') delta = -pageStep;
            else if (e.key === 'PageDown') delta = pageStep;
            if (delta !== null || e.key === 'Home' || e.key === 'End') {
                e.preventDefault();
                const total = prBoardPeekLines.length;
                let next;
                if (e.key === 'Home') next = total > interior ? 0 : prBoardPeekScroll;
                else if (e.key === 'End') next = null;
                else next = prbStepPeekScroll(prBoardPeekScroll, delta, total, interior);
                if (next !== prBoardPeekScroll) {
                    prBoardPeekScroll = next;
                    prbRenderPeek();
                }
                return true;
            }
            if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
                e.preventDefault();
                prbStepPeekSession(e.key === 'ArrowLeft' ? -1 : 1);
                return true;
            }
            if (e.key === 'Enter' || e.key === 'Escape') {
                e.preventDefault();
                prbClosePeek();
                return true;
            }
            return false;
        }
        function prbRenderPeek() {
            if (!prBoardPeekOpen) return;
            const titleEl = document.getElementById('prb-peek-title');
            const keysEl = document.getElementById('prb-peek-keys');
            const bodyEl = document.getElementById('prb-peek-body');
            if (!titleEl || !keysEl || !bodyEl) return;
            const item = prbSelectedItem();
            const session = item ? prbPeekSession(item) : null;
            const name = session
                ? (prbStripMarker(session.title) || session.dir_name || 'session')
                : 'quick look';
            const dir = session && session.dir_name && session.dir_name !== name
                ? ' · ' + session.dir_name : '';
            const scrolled = prBoardPeekScroll !== null;
            const interior = prbPeekInterior();
            titleEl.innerHTML = '<span class="prb-peek-glyph">' + (scrolled ? '≡' : '▶') + '</span> '
                + escapeHtml(name) + '<span class="prb-peek-dir">' + escapeHtml(dir) + '</span>';
            if (!session) {
                keysEl.textContent = '⏎ close';
                bodyEl.innerHTML = '<span class="prb-peek-empty">'
                    + 'no live screen — the session ended or isn\\'t captured</span>';
                return;
            }
            if (scrolled) {
                const back = Math.max(0, prBoardPeekLines.length - (prBoardPeekScroll + interior));
                keysEl.textContent = back + ' back · ↓ live · ⏎ close';
                const anchored = prBoardPeekLines.slice(prBoardPeekScroll, prBoardPeekScroll + interior);
                bodyEl.innerHTML = anchored.map(line => '<div class="prb-peek-line">'
                    + (escapeHtml(line) || '&nbsp;') + '</div>').join('');
                return;
            }
            keysEl.textContent = '←→ switch · ↑↓ scroll · ⏎ close';
            if (!prBoardPeekScreen) {
                bodyEl.innerHTML = '<span class="prb-peek-empty">waiting for the session\\'s screen…</span>';
                return;
            }
            const lines = prBoardPeekScreen.split('\\n');
            bodyEl.innerHTML = ansiToHtml(lines.slice(Math.max(0, lines.length - interior)).join('\\n'));
        }

        // ── The board itself ───────────────────────────────────────────

        function renderPrBoardBody() {
            // Leave the composer and keyboard in place while someone is typing.
            const focused = document.activeElement;
            if (focused?.closest('#pr-board-view .session-card')
                && (focused.matches('input, textarea') || focused.isContentEditable)) return;
            preservePageScroll(() => preserveBoardTerminals(renderPrBoardContents));
        }

        function preserveBoardTerminals(update) {
            const positions = Array.from(document.querySelectorAll('#pr-board-view .terminal'))
                .map(terminal => [terminal, terminal.scrollTop, terminal.scrollLeft]);
            const focused = document.activeElement?.closest('#pr-board-view .session-card') ? document.activeElement : null;
            try {
                update();
            } finally {
                // Restore after mounting too: a PR change can move a terminal
                // to a different row, or keep it open outside a filtered row.
                for (const [terminal, top, left] of positions) {
                    if (terminal.scrollTop !== top) terminal.scrollTop = top;
                    if (terminal.scrollLeft !== left) terminal.scrollLeft = left;
                }
                if (focused?.isConnected && document.activeElement !== focused) focused.focus({ preventScroll: true });
            }
        }

        function renderPrBoardContents() {
            const body = document.getElementById('prb-body');
            if (!body) return;
            const now = Math.floor(Date.now() / 1000);
            const q = prBoardQuery.trim().toLowerCase();
            const maxBucket = viewBandIndex(prBoardViewPrefs.maxAgeHours);

            // Dispositions applied server-side too, but a toggle made just now
            // should reshape the board before the next fetch. PR view keeps
            // one block per primary or watched PR, its sessions sorted
            // live-first then freshest-first (the sub-row and ←→ order).
            // Session view transposes that, like the CLI board: one block per
            // session — the board lists sessions one-to-one — with every
            // primary or watched PR the session touches beneath it; sessions
            // that ended render stale so the live ones stand out.
            // Session-less PRs (watches) stay PR blocks in both views.
            const prView = prBoardViewPrefs.view === 'prs';
            // The filter bar's computer and projects: only matching sessions and PRs count.
            const onComputer = s => !prBoardViewPrefs.computer || prbDeviceLabel(s) === prBoardViewPrefs.computer;
            const selectedProjects = prBoardViewPrefs.projects || [];
            const onProject = key => projectMatches(key, selectedProjects);
            prbObserveBoard();
            const entries = [];
            const sessBlocks = new Map();
            for (const e of prBoardEntries) {
                if (!prVisibleOnBoard(e.pr)) continue;
                const disposition = prDisposition(e.pr);
                if (disposition === 'dismissed') continue;
                const primary = disposition === 'primary';
                // The server already drops scope-dismissed sessions; filtering
                // here lets a dismissal made just now reshape the board before
                // the next fetch.
                const notDismissed = s => prbSessionDisposition(e.pr, s) !== 'dismissed';
                const sessions = (e.sessions || []).filter(notDismissed).filter(onComputer);
                const contributors = prView
                    ? sessions
                    : prbContributorSessions(e).filter(notDismissed).filter(onComputer);
                // A PR whose sessions all run on other computers leaves with
                // them. A watched PR belongs to the account, so it stays.
                if (prBoardViewPrefs.computer && !sessions.length && !contributors.length
                    && prbContributorSessions(e).length && !e.pr.watched) continue;
                if (prView || !contributors.length) {
                    if (prView && !primary && !e.pr.watched) continue;
                    if (!onProject(projectKeyFromPr(e))) continue;
                    const ordered = sessions.slice().sort((a, b) =>
                        (a.active ? 0 : 1) - (b.active ? 0 : 1)
                        || prbSessionFreshness(b, now) - prbSessionFreshness(a, now));
                    // The same PR on two computers is two rows. Each row keeps
                    // that computer's sessions, and its own activity clock.
                    for (const group of prbSessionsByDevice(ordered)) {
                        const groupSessions = group.sessions;
                        entries.push({
                            kind: 'prview',
                            entry: e,
                            primary,
                            sessions: groupSessions,
                            machine: group.machine,
                            stale: groupSessions.length ? !groupSessions.some(s => s.active) : !e.pr.watched,
                            activity: prbEntryRecency(e, groupSessions, now),
                            key: e.owner + '/' + e.repo + '#' + e.number
                                + (group.machine ? '@' + group.machine : ''),
                        });
                    }
                    continue;
                }
                for (const s of contributors) {
                    // A flip scoped to this session outranks the entry.
                    // Secondaries stay off the board unless they are watched.
                    const sd = prbSessionDisposition(e.pr, s);
                    const subPrimary = sd ? sd === 'primary' : primary;
                    if (!subPrimary && !e.pr.watched) continue;
                    const sessKey = s.session_id || s.dir_name;
                    if (!sessBlocks.has(sessKey)) {
                        sessBlocks.set(sessKey, {
                            kind: 'sessview',
                            session: s,
                            prs: [],
                            sessions: [s],
                            stale: !s.active,
                            key: 'sess:' + sessKey,
                        });
                    }
                    sessBlocks.get(sessKey).prs.push({ entry: e, primary: subPrimary });
                }
            }
            for (const block of sessBlocks.values()) {
                if (!onProject(projectKeyFromSession(block.session))
                    && !block.prs.some(sub => onProject(projectKeyFromPr(sub.entry)))) {
                    continue;
                }
                // The block's PRs in the board's attention order; the lead
                // PR's repository is where the block sits on the board.
                block.prs.sort((a, b) => prbAttentionRank(a.entry.pr) - prbAttentionRank(b.entry.pr)
                    || (b.primary ? 1 : 0) - (a.primary ? 1 : 0)
                    || (b.entry.pr.last_mentioned_at || 0) - (a.entry.pr.last_mentioned_at || 0));
                block.entry = block.prs[0].entry;
                block.primary = true;
                block.activity = prbSessionFreshness(block.session, now)
                    || Math.max(0, ...block.prs.map(sub => prbEntryRecency(sub.entry, [], now)));
                entries.push(block);
            }
            // Attention first, then primaries, then recency of discussion —
            // the CLI's order, which also breaks ties inside a repository.
            prbSortEntries(entries);

            const activeRepos = new Set();
            for (const s of prBoardSessions) {
                if (s.active && s.repo_name) {
                    activeRepos.add(((s.repo_owner || '') + '/' + s.repo_name).toLowerCase());
                }
            }

            // Active sessions no visible PR row represents keep their own
            // ◇ row, like the CLI's workspace rows. Attachment can be
            // cross-repo (a session working someone else's PR), so any
            // session-id match counts.
            const workspaces = [];
            for (const s of prBoardSessions) {
                if (!s.active || !onComputer(s) || !onProject(projectKeyFromSession(s))) continue;
                const sessKey = s.session_id || s.dir_name;
                if (!prView && sessBlocks.has(sessKey)) continue;
                const represented = !!s.session_id && prBoardEntries.some(e =>
                    prVisibleOnBoard(e.pr)
                    && (!prView || onProject(projectKeyFromPr(e)))
                    && (e.sessions || []).some(es => es.session_id === s.session_id));
                if (represented) continue;
                workspaces.push({
                    kind: 'session',
                    session: s,
                    activity: prbSessionFreshness(s, now),
                    key: 'ws:' + sessKey,
                });
            }

            const visible = [];
            for (const item of entries) {
                // Explicit watches stay on the board in live mode too.
                if (prBoardViewPrefs.liveOnly && !item.entry.pr.watched) {
                    const live = !item.stale
                        || activeRepos.has((item.entry.owner + '/' + item.entry.repo).toLowerCase());
                    if (!live) continue;
                }
                if (prbBucketIndex(now - item.activity) > maxBucket) continue;
                item.previews = prbPreviewLines(item.sessions, q);
                const matches = item.kind === 'sessview'
                    ? item.prs.some(sub => prbPrMatches(sub.entry, q))
                        || String(item.session.title || '').toLowerCase().includes(q)
                    : prbPrMatches(item.entry, q);
                if (q && !matches && !item.previews.length) continue;
                visible.push(item);
            }
            const visibleWs = [];
            for (const item of workspaces) {
                if (prbBucketIndex(now - item.activity) > maxBucket) continue;
                item.previews = prbPreviewLines([item.session], q);
                if (q && !prbWorkspaceMatches(item.session, q) && !item.previews.length) continue;
                visibleWs.push(item);
            }

            const matched = visible.length + visibleWs.length;
            const matches = document.getElementById('prb-matches');
            if (matches) {
                matches.textContent = q
                    ? matched + ' match' + (matched === 1 ? '' : 'es') + ' · Tab context · Esc clears'
                    : '';
            }

            if (!visible.length && !visibleWs.length) {
                reconcilePrBoard(body, '<div class="prb-empty">' + (prBoardLoaded
                    ? 'No live sessions or tracked PRs.'
                    : '<span class="prb-throb" style="color:' + PRB_C.green + '">⠋</span> Loading live sessions…')
                    + '</div>');
                prBoardRendered = [];
                mountBoardTerminals();
                if (prBoardPeekOpen) prbSyncPeekStream();
                return;
            }

            // Recency sections → optional repository/machine groups → rows,
            // newest-first. Time stays the top separator. When grouped by both,
            // the same repository on two computers is two groups: repo · machine.
            const groupByProject = groupingMode === 'project';
            const projectOptions = typeof knownProjects === 'function' ? knownProjects('board') : [];
            const buckets = new Map();
            const addRow = (repoName, machine, item) => {
                item.repoName = repoName;
                item.repoLabel = projectDisplayLabel(repoName, projectOptions);
                const headerRepo = groupByProject ? repoName : '';
                const headerLabel = groupByProject ? item.repoLabel : '';
                const headerMachine = groupByComputer ? machine : '';
                const bucketIdx = prbBucketIndex(now - item.activity);
                if (!buckets.has(bucketIdx)) buckets.set(bucketIdx, new Map());
                const repos = buckets.get(bucketIdx);
                const key = headerRepo.toLowerCase() + String.fromCharCode(1) + String(headerMachine || '').toLowerCase();
                if (!repos.has(key)) repos.set(key, { name: headerRepo, label: headerLabel, machine: headerMachine || '', rows: [] });
                repos.get(key).rows.push(item);
            };
            const itemMachine = (item) => item.kind === 'prview'
                ? (item.machine || '')
                : prbDeviceLabel(item.session);
            for (const item of visible) {
                addRow(item.entry.owner + '/' + item.entry.repo, itemMachine(item), item);
            }
            for (const item of visibleWs) {
                const s = item.session;
                const name = s.repo_name || s.dir_name || 'unknown';
                addRow(s.repo_owner ? s.repo_owner + '/' + name : name, prbDeviceLabel(s), item);
            }

            prBoardRendered = [];
            let html = '';
            for (const bucketIdx of [...buckets.keys()].sort((a, b) => a - b)) {
                const bucket = PRB_BUCKETS[bucketIdx];
                html += '<div class="prb-bucket" data-board-key="bucket:' + bucketIdx + '" style="background:' + bucket.bg
                    + ';color:' + bucket.text + '">● ' + bucket.label + '</div>';
                const repos = [...buckets.get(bucketIdx).values()];
                // PR view keeps sessions without a PR at the end of their
                // repo section; session view interleaves by recency.
                for (const repo of repos) {
                    repo.rows.sort((a, b) => {
                        if (prView && (a.kind === 'session') !== (b.kind === 'session')) {
                            return a.kind === 'session' ? 1 : -1;
                        }
                        return b.activity - a.activity;
                    });
                }
                repos.sort((a, b) => b.rows[0].activity - a.rows[0].activity);
                for (const repo of repos) {
                    if (repo.name || repo.machine) {
                        const heading = [];
                        if (repo.name) heading.push(escapeHtml(repo.label || projectDisplayLabel(repo.name, projectOptions)));
                        if (repo.machine) {
                            heading.push('<span class="prb-machine" style="color:' + computerColor(repo.machine) + '">'
                                + escapeHtml(repo.machine) + '</span>');
                        }
                        html += '<div class="prb-repo" data-board-key="' + escapeHtml(JSON.stringify([bucketIdx, repo.name, repo.machine])) + '">'
                            + heading.join(' <span class="prb-dot">·</span> ') + '</div>';
                    }
                    for (const item of repo.rows) {
                        const idx = prBoardRendered.length;
                        prBoardRendered.push(item);
                        if (item.kind === 'prview') html += prbPrViewRowHtml(item, idx, now);
                        else if (item.kind === 'sessview') html += prbSessViewRowHtml(item, idx, now);
                        else html += prbSessionRowHtml(item, idx, now);
                    }
                }
            }
            reconcilePrBoard(body, html);
            mountBoardTerminals();
            for (const item of prBoardRendered) {
                if (!['session', 'sessview'].includes(item.kind)) continue;
                const label = body.querySelector('[data-key="' + CSS.escape(item.key) + '"] > .prb-l1 > .prb-l1-left');
                const id = item.session?.session_id;
                if (!label || !sessions.has(id)) continue;
                label.setAttribute('role', 'button');
                label.setAttribute('tabindex', '0');
                label.setAttribute('aria-label', 'Toggle terminal: ' + prbSessionTitle(item.session));
                label.setAttribute('aria-expanded', String(expandedSessions.has(id)));
                label.onclick = e => { if (!e.target.closest('a')) { e.stopPropagation(); toggleCollapse(id); label.setAttribute('aria-expanded', String(expandedSessions.has(id))); } };
                label.onkeydown = e => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); e.stopPropagation(); label.click(); } };
            }
            prbApplyCooldowns();

            body.querySelectorAll('[data-act]').forEach(el => {
                if (el.closest('.session-card')) return;
                const item = prBoardRendered[Number(el.dataset.idx)];
                if (!item) return;
                el.onclick = ev => {
                    ev.preventDefault();
                    ev.stopPropagation();
                    if (el.dataset.act === 'peek') {
                        prBoardSelected = item.key;
                        prBoardPeekIdx = Number(el.dataset.sidx || 0);
                        prbTogglePeek();
                        return;
                    }
                    if (item.kind === 'session') return;
                    const target = item.kind === 'sessview'
                        ? item.prs[Number(el.dataset.sub || 0)] || item
                        : item;
                    if (el.dataset.act === 'unwatch') {
                        prbRemoveWatch(target.entry.pr);
                        return;
                    }
                    // Session-view rows act in that session's scope; PR-view
                    // blocks stand for the PR itself, so they act group-wide.
                    const scope = item.kind === 'sessview' ? prbSessScope(item.session) : '';
                    postPrOverride(target.entry.pr, el.dataset.act === 'dismiss'
                        ? 'dismissed'
                        : (target.primary ? 'secondary' : 'primary'), scope);
                    renderPrBoardBody();
                    rerenderAllPrLists();
                };
            });
            // A selected row can disappear between refreshes; the pane follows
            // whatever the selection now points at.
            if (prBoardPeekOpen) prbSyncPeekStream();
        }

        // The View panel's sample: one session block drawn by the board's own
        // row code, from a made-up session and pull request.
        function prbSampleRowHtml(session, now) {
            const pr = {
                owner: 'samuelclay', repo: 'crabigator', number: 2217, url: '',
                title: 'Live updates and a new stories pill', state: 'OPEN', branch: session.branch,
                additions: 9036, deletions: 117, changed_files: 12,
                checks_total: 4, checks_pending: 1, checks_failed: 0,
                mergeable: 'MERGEABLE', merge_state_status: 'CLEAN',
            };
            const entry = { owner: pr.owner, repo: pr.repo, number: pr.number, pr };
            return prbSessViewRowHtml({
                kind: 'sessview', session, sessions: [session], prs: [{ entry, primary: true }],
                repoName: pr.owner + '/' + pr.repo, repoLabel: projectDisplayLabel(pr.owner + '/' + pr.repo), stale: false, key: 'view-sample', previews: [],
            }, 0, now);
        }

        // Keep row and terminal nodes mounted across refreshes. Only changed
        // metadata is replaced; an unchanged row is not even moved.
        function reconcilePrBoard(body, html) {
            const template = document.createElement('template');
            template.innerHTML = html;
            const key = element => element.dataset.key || element.dataset.boardKey;
            const existing = new Map(Array.from(body.children).map(element => [key(element), element]));
            const retained = new Set();
            let cursor = body.firstElementChild;
            for (const fresh of Array.from(template.content.children)) {
                const row = key(fresh) && existing.get(key(fresh)) || fresh;
                const metadataHtml = fresh.innerHTML;
                if (row !== fresh) {
                    row.className = fresh.className;
                    row.style.cssText = fresh.style.cssText;
                    if (row.boardHtml !== metadataHtml) {
                        for (const child of Array.from(row.childNodes)) {
                            if (!child.classList?.contains('session-card')) child.remove();
                        }
                        row.prepend(...Array.from(fresh.childNodes));
                    }
                }
                row.boardHtml = metadataHtml;
                retained.add(row);
                if (row !== cursor) {
                    if (row.parentElement === body && body.moveBefore) body.moveBefore(row, cursor);
                    else body.insertBefore(row, cursor);
                }
                cursor = row.nextElementSibling;
            }
            for (const child of Array.from(body.children)) {
                if (retained.has(child)) continue;
                // Filters can remove a row while its terminal is still open.
                for (const card of child.querySelectorAll('.session-card')) document.getElementById('sessions').appendChild(card);
                child.remove();
            }
        }
`;
