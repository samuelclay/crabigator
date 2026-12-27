// Dashboard JavaScript - priority Topline view (one 3-10 word bullet per session)
export const toplineJs = `
        let toplineVisible = false;
        let toplineQuery = '';
        let toplineThrobTimer = null;
        let toplineRenderedIds = [];

        function hideTopline() {
            if (!toplineVisible) return;
            toplineVisible = false;
            if (toplineThrobTimer) { clearInterval(toplineThrobTimer); toplineThrobTimer = null; }
            const view = document.getElementById('topline-view');
            if (view) view.hidden = true;
            document.getElementById('topline-btn')?.classList.remove('active');
            parkToplineTerminals();
        }

        function showTopline() {
            if (toplineVisible) return;
            if (typeof conductorVisible !== 'undefined' && conductorVisible) hideConductor();
            if (prBoardVisible) togglePrBoard();
            toplineVisible = true;
            document.getElementById('sessions').style.display = 'none';
            document.getElementById('session-list-btn')?.classList.remove('active');
            document.getElementById('pr-board-btn')?.classList.remove('active');
            document.getElementById('conductor-btn')?.classList.remove('active');
            document.getElementById('topline-btn')?.classList.add('active');
            const view = document.getElementById('topline-view');
            if (view) {
                view.hidden = false;
                if (!view.dataset.shell) {
                    view.dataset.shell = '1';
                    view.innerHTML = '<div class="tl-head">'
                        + '<span class="tl-hdr">✦ Topline</span>'
                        + '<span class="tl-sub" id="tl-summary"></span>'
                        + '<span class="tl-searchwrap"><input id="tl-search" type="search" placeholder="/ filter sessions" spellcheck="false" autocomplete="off"></span>'
                        + '</div><div class="tl-body" id="tl-body"></div>';
                    const input = document.getElementById('tl-search');
                    if (input) {
                        input.value = toplineQuery;
                        input.addEventListener('input', () => {
                            toplineQuery = input.value;
                            renderToplineBody();
                        });
                        input.addEventListener('keydown', e => {
                            if (e.key === 'Escape' && input.value) {
                                e.stopPropagation();
                                toplineQuery = '';
                                input.value = '';
                                renderToplineBody();
                            }
                        });
                    }
                }
            }
            closeViewPanel();
            renderFilterBar();
            renderToplineBody();
            loadPrBoard(true);
            if (!toplineThrobTimer) toplineThrobTimer = setInterval(toplineTickThrobber, 100);
        }

        function toplineTickThrobber() {
            if (!toplineVisible) return;
            const els = document.querySelectorAll('#topline-view .prb-throb');
            if (!els.length) return;
            const ch = PRB_THROBBER[prbThrobFrame()];
            els.forEach(el => { el.textContent = ch; });
        }

        function parkToplineTerminals() {
            const list = document.getElementById('sessions');
            if (!list) return;
            for (const [, data] of sessions) {
                if (data.element.closest('#topline-view')) list.appendChild(data.element);
            }
        }

        function mountToplineTerminals() {
            if (!toplineVisible) return;
            const view = document.getElementById('topline-view');
            if (!view) return;
            const mounted = new Set();
            for (const id of toplineRenderedIds) {
                if (!expandedSessions.has(id) || mounted.has(id)) continue;
                const row = view.querySelector('.tl-item[data-session-id="' + CSS.escape(id) + '"]');
                const card = sessions.get(id)?.element;
                if (row && card) {
                    if (card.parentElement !== row) row.appendChild(card);
                    mounted.add(id);
                }
            }
            for (const id of expandedSessions) {
                const card = sessions.get(id)?.element;
                if (card && !mounted.has(id) && card.parentElement !== view) view.appendChild(card);
            }
            restoreSessionFullscreen();
        }

        function toplineCollectEntries() {
            const byId = new Map();
            const prsBySession = new Map();
            const addSession = s => {
                if (!s || !s.session_id) return;
                const prev = byId.get(s.session_id);
                if (!prev) {
                    byId.set(s.session_id, s);
                    return;
                }
                byId.set(s.session_id, {
                    ...prev,
                    ...s,
                    active: prev.active || s.active,
                    flow: s.flow || prev.flow,
                    topline: s.topline || prev.topline,
                    recap: s.recap || prev.recap,
                    title: s.title || prev.title,
                });
            };
            for (const s of prBoardSessions) addSession(s);
            for (const entry of prBoardEntries) {
                if (!prVisibleOnBoard(entry.pr)) continue;
                if (prDisposition(entry.pr) === 'dismissed') continue;
                for (const s of prbContributorSessions(entry)) {
                    if (prbSessionDisposition(entry.pr, s) === 'dismissed') continue;
                    addSession(s);
                    if (!prsBySession.has(s.session_id)) prsBySession.set(s.session_id, []);
                    const list = prsBySession.get(s.session_id);
                    if (!list.some(p => p.owner === entry.owner && p.repo === entry.repo && p.number === entry.number)) {
                        list.push(entry.pr);
                    }
                }
            }
            return [...byId.values()].map(session => {
                const liveData = sessions.get(session.session_id);
                const liveListing = allSessions.find(x => x.id === session.session_id);
                const merged = {
                    ...session,
                    state: (liveListing && liveListing.state) || session.state,
                    flow: (liveData && liveData.flow) || session.flow,
                    prompts_changed_at: Math.max(
                        session.prompts_changed_at || 0,
                        (liveData && liveData.stats && liveData.stats.prompts_changed_at) || 0,
                        (liveListing && liveListing.prompts_changed_at) || 0,
                    ),
                    completions_changed_at: Math.max(
                        session.completions_changed_at || 0,
                        (liveData && liveData.stats && liveData.stats.completions_changed_at) || 0,
                        (liveListing && liveListing.completions_changed_at) || 0,
                    ),
                };
                const prs = (prsBySession.get(session.session_id) || []).slice().sort((a, b) => {
                    const ap = a.primary || a.watched ? 1 : 0;
                    const bp = b.primary || b.watched ? 1 : 0;
                    if (ap !== bp) return bp - ap;
                    return (b.updated_at || 0) - (a.updated_at || 0);
                });
                return { session: merged, prs };
            });
        }

        function toplineIsDone(session) {
            if (!session.active) return false;
            const st = prbSessionState(session);
            if (st === 'question' || st === 'permission' || isWorkingState(st)) return false;
            return !!(session.topline && session.topline.done);
        }

        function toplineNeedsYou(session) {
            if (!session.active) return false;
            const st = prbSessionState(session);
            if (st === 'question' || st === 'permission') return true;
            if (isWorkingState(st)) return false;
            if (session.topline && session.topline.done) return false;
            return !!(session.topline && session.topline.needs_you);
        }

        function toplineRank(session) {
            if (!session.active) return 5;
            const st = prbSessionState(session);
            if (st === 'permission') return 0;
            if (st === 'question') return 1;
            if (isWorkingState(st)) return 3;
            if (session.topline && session.topline.done) return 5;
            if (session.topline && session.topline.needs_you) return 2;
            return 4;
        }

        function toplineActivity(session, now) {
            if (session.active && isWorkingState(prbSessionState(session))) return now;
            return Math.max(
                session.prompts_changed_at || 0,
                session.completions_changed_at || 0,
                session.recap && session.recap.generated_at ? Math.floor(session.recap.generated_at / 1000) : 0,
                session.ended_at || 0,
                session.started_at || 0,
            );
        }

        function toplineTextFor(session) {
            if (session.topline && session.topline.text) return session.topline.text;
            const st = prbSessionState(session);
            if (session.active && st === 'question') return 'Waiting for your answer to continue';
            if (session.active && st === 'permission') return 'Needs permission approval to continue';
            if (session.recap && session.recap.headline) return session.recap.headline;
            return prbSessionTitle(session);
        }

        function toplineVisibleEntries(now, query) {
            const maxBucket = viewBandIndex(prBoardViewPrefs.maxAgeHours);
            const computer = prBoardViewPrefs.computer;
            const selectedProjects = prBoardViewPrefs.projects;
            const raw = toplineCollectEntries();
            const filtered = raw.filter(({ session, prs }) => {
                if (!session.active) return false;
                const st = prbSessionState(session);
                const liveAttention = st === 'question' || st === 'permission';
                if (computer && prbDeviceLabel(session) !== computer) return false;
                const projKey = projectKeyFromSession(session);
                if (selectedProjects.length && !projectMatches(projKey, selectedProjects)
                    && !prs.some(pr => projectMatches(projectKeyFromPr(pr), selectedProjects))) {
                    return false;
                }
                const activity = toplineActivity(session, now);
                if (!liveAttention && prbBucketIndex(Math.max(0, now - activity)) > maxBucket) return false;
                if (query) {
                    const hay = [
                        toplineTextFor(session),
                        prbSessionTitle(session),
                        projKey,
                        prbDeviceLabel(session),
                    ].join(' ').toLowerCase();
                    if (!hay.includes(query)) return false;
                }
                return true;
            });
            return { raw, filtered };
        }

        function updateToplineBadge() {
            const badge = document.getElementById('topline-needs-badge');
            if (!badge) return;
            const now = Math.floor(Date.now() / 1000);
            const { filtered } = toplineVisibleEntries(now, '');
            const count = filtered.filter(({ session }) => toplineNeedsYou(session)).length;
            badge.textContent = String(count);
            badge.hidden = count === 0;
        }

        function renderToplineBody() {
            updateToplineBadge();
            if (!toplineVisible) return;
            const body = document.getElementById('tl-body');
            if (!body) return;
            if (!prBoardLoaded) {
                body.innerHTML = '<div class="tl-empty">Loading topline…</div>';
                return;
            }
            const now = Math.floor(Date.now() / 1000);
            const selectedProjects = prBoardViewPrefs.projects;
            const query = toplineQuery.trim().toLowerCase();
            const byComputer = groupByComputer;
            const byProject = groupingMode === 'project';

            const { raw, filtered } = toplineVisibleEntries(now, query);
            const allProjectKeys = raw.map(({ session }) => projectKeyFromSession(session)).filter(Boolean);
            const projectOptions = buildProjectOptions(allProjectKeys, selectedProjects, allProjectKeys);
            const displayProject = key => {
                const found = projectOptions.find(opt => projectKeyMatches(key, opt.key));
                return found ? found.label : shortProjectName(key);
            };

            filtered.sort((a, b) => {
                const rankDiff = toplineRank(a.session) - toplineRank(b.session);
                if (rankDiff !== 0) return rankDiff;
                return toplineActivity(b.session, now) - toplineActivity(a.session, now);
            });

            const needsYou = filtered.filter(({ session }) => toplineNeedsYou(session));
            const doneSessions = filtered.filter(({ session }) => toplineIsDone(session));
            const activeRecent = filtered.filter(({ session }) => !toplineNeedsYou(session) && !toplineIsDone(session));

            const summary = document.getElementById('tl-summary');
            if (summary) {
                const parts = [];
                if (needsYou.length) parts.push(needsYou.length + ' need' + (needsYou.length === 1 ? 's' : '') + ' you');
                parts.push(filtered.length + ' ' + (filtered.length === 1 ? 'session' : 'sessions'));
                if (doneSessions.length) parts.push(doneSessions.length + ' done');
                summary.textContent = parts.join(' · ');
            }

            parkToplineTerminals();

            const tlShow = (typeof viewSets !== 'undefined' && viewSets.topline) ? viewSets.topline : {
                chip: true, title: true, repo: true, branch: true, machine: true,
                status: true, promptRecency: true, completionRecency: true, prs: true, flow: true,
            };
            const anyHasPrs = !!tlShow.prs && filtered.some(({ prs }) => prs && prs.length > 0);
            const anyMergeWarning = anyHasPrs && filtered.some(({ prs }) => (prs || []).slice(0, 2).some(pr =>
                pr.state === 'OPEN' && (pr.mergeable === 'CONFLICTING' || pr.merge_state_status === 'BEHIND')
            ));
            body.classList.toggle('has-prs', anyHasPrs);
            body.classList.toggle('has-pr-merge', anyMergeWarning);

            const renderPrColumn = prs => {
                if (!tlShow.prs) return '';
                if (!prs || !prs.length) return anyHasPrs ? '<div class="tl-prs tl-prs-empty"></div>' : '';
                const shown = prs.slice(0, 2);
                const overflow = Math.max(0, prs.length - shown.length);
                const lines = shown.map((pr, idx) => {
                    const numColor = (pr.primary || pr.watched) ? PRB_C.purple : PRB_C.gray;
                    const numHtml = prbLink(pr.url, '<span class="tl-pr-num" style="color:' + numColor + '">#' + pr.number + '</span>');
                    const stateColor = pr.state === 'MERGED' ? PRB_C.purple
                        : pr.state === 'CLOSED' ? PRB_C.red
                        : pr.is_draft ? PRB_C.gray
                        : PRB_C.green;
                    const stateLabel = pr.is_draft && pr.state === 'OPEN' ? 'Draft'
                        : pr.state ? (pr.state.charAt(0) + pr.state.slice(1).toLowerCase()) : 'Pending';
                    const stateHtml = '<span class="tl-pr-state" style="color:' + stateColor + ';background:' + stateColor + '1f">' + escapeHtml(stateLabel) + '</span>';
                    const additions = pr.additions || 0;
                    const deletions = pr.deletions || 0;
                    const diffInner = (additions > 0 || deletions > 0)
                        ? '<span class="tl-pr-add">+' + additions + '</span> <span class="tl-pr-del">−' + deletions + '</span>'
                        : '';
                    const diffHtml = '<span class="tl-pr-diff">' + (diffInner ? prbLink(pr.url ? pr.url + '/files' : '', diffInner) : '') + '</span>';
                    let ciText = '—';
                    let ciColor = PRB_C.gray;
                    if (pr.checks_total) {
                        if (pr.checks_failed > 0) { ciText = '✗' + pr.checks_failed + ' CI'; ciColor = PRB_C.red; }
                        else if (pr.checks_pending > 0) { ciText = '●' + pr.checks_pending + ' CI'; ciColor = PRB_C.yellow; }
                        else { ciText = '✓ CI'; ciColor = PRB_C.green; }
                    }
                    const ciHtml = prbLink(pr.ci_url, '<span class="tl-pr-ci" style="color:' + ciColor + '">' + ciText + '</span>');
                    const commentsHtml = pr.unresolved_comments
                        ? prbLink(pr.comments_url, '<span class="tl-pr-comments" style="color:' + PRB_C.orange + '">💬' + pr.unresolved_comments + '</span>')
                        : '<span class="tl-pr-comments"></span>';
                    let reviewGlyph = '—';
                    let reviewColor = PRB_C.gray;
                    let reviewTitle = 'Not applicable';
                    if (pr.state === 'OPEN') {
                        if (pr.review_decision === 'APPROVED') { reviewGlyph = '✓'; reviewColor = PRB_C.green; reviewTitle = 'Approved'; }
                        else if (pr.review_decision === 'CHANGES_REQUESTED') { reviewGlyph = '✗'; reviewColor = PRB_C.red; reviewTitle = 'Changes requested'; }
                        else if (pr.review_dismissed) { reviewGlyph = '⊘'; reviewColor = PRB_C.orange; reviewTitle = 'Review dismissed'; }
                        else { reviewGlyph = '◌'; reviewColor = PRB_C.darkGray; reviewTitle = 'Awaiting review'; }
                    }
                    const reviewHtml = '<span class="tl-pr-rev" style="color:' + reviewColor + '" title="' + reviewTitle + '">' + reviewGlyph + '</span>';
                    let mergeText = '';
                    let mergeColor = PRB_C.gray;
                    if (pr.state === 'OPEN') {
                        if (pr.mergeable === 'CONFLICTING') { mergeText = 'Conflicts'; mergeColor = PRB_C.red; }
                        else if (pr.merge_state_status === 'BEHIND') { mergeText = 'Behind'; mergeColor = PRB_C.yellow; }
                    }
                    const mergeHtml = anyMergeWarning
                        ? '<span class="tl-pr-merge" style="color:' + mergeColor + '">' + mergeText + '</span>'
                        : '';
                    const moreHtml = (idx === shown.length - 1 && overflow > 0) ? '<span class="tl-pr-more">+' + overflow + '</span>' : '';
                    return '<div class="tl-pr-line">' + numHtml + stateHtml + diffHtml + ciHtml + commentsHtml + reviewHtml + mergeHtml + moreHtml + '</div>';
                });
                return '<div class="tl-prs">' + lines.join('') + '</div>';
            };

            const renderTimes = (session, st) => {
                if (!tlShow.status && !tlShow.promptRecency && !tlShow.completionRecency) return '';
                const promptAt = session.prompts_changed_at || 0;
                const completionAt = session.completions_changed_at || 0;
                const promptVal = promptAt ? rowAge(promptAt) : '—';
                const completionVal = completionAt ? rowAge(completionAt) : '—';
                return '<div class="tl-times">'
                    + (tlShow.status ? '<span class="tl-status">' + prbStateIcon(st) + '</span>' : '')
                    + (tlShow.promptRecency ? '<span class="tl-recency tl-prompt" style="color:' + ROW_TONES.prompt + '" title="Last prompt">⟩ ' + promptVal + '</span>' : '')
                    + (tlShow.completionRecency ? '<span class="tl-recency tl-completion" style="color:' + ROW_TONES.completion + '" title="Last completion">⋖ ' + completionVal + '</span>' : '')
                    + '</div>';
            };

            const renderRow = ({ session, prs }, needs, showProject, showMachine) => {
                const st = prbSessionState(session);
                const liveAttention = Boolean(session.active && (st === 'question' || st === 'permission'));
                const isDone = toplineIsDone(session);
                const canMarkDone = Boolean(!needs && !isDone && session.active && !liveAttention && !isWorkingState(st));
                const recapNeedsYou = Boolean(needs && !liveAttention && session.topline && session.topline.needs_you);
                const handledRecap = Boolean(!needs && !isDone && session.active && !liveAttention && session.topline && session.topline.handled);
                const text = toplineTextFor(session);
                const title = prbSessionTitle(session);
                const projKey = projectKeyFromSession(session);
                const projLabel = showProject && projKey ? displayProject(projKey) : '';
                const branch = String(session.branch || '').trim();
                const machine = showMachine && !computer ? prbDeviceLabel(session) : '';
                const showFlow = !!(tlShow.flow && session.active && session.flow && session.flow.scene);
                const metaParts = [];
                if (tlShow.status) {
                    if (liveAttention) {
                        metaParts.push('<span class="tl-kind-pill tl-kind-live">' + (st === 'permission' ? 'Permission' : 'Live prompt') + '</span>');
                    } else if (recapNeedsYou) {
                        metaParts.push('<span class="tl-kind-pill tl-kind-recap">Recap</span>');
                    } else if (handledRecap) {
                        metaParts.push('<span class="tl-kind-pill tl-kind-handled">✓ Handled</span>');
                    }
                }
                if (tlShow.title && title && title.toLowerCase() !== text.toLowerCase()
                    && (!projLabel || title.toLowerCase() !== projLabel.toLowerCase())) {
                    metaParts.push('<span class="tl-title">' + escapeHtml(title) + '</span>');
                }
                if (tlShow.repo && projLabel) metaParts.push('<span class="tl-proj">' + escapeHtml(projLabel) + '</span>');
                if (tlShow.branch && branch) metaParts.push('<span class="tl-branch">⎇ ' + escapeHtml(branch) + '</span>');
                if (tlShow.machine && machine) metaParts.push('<span class="tl-machine" style="color:' + computerColor(session.device_name || machine) + '">' + escapeHtml(machine) + '</span>');
                const controls = [];
                if (recapNeedsYou) {
                    controls.push('<button type="button" class="tl-handled-btn" data-handled="1" data-session-id="' + escapeHtml(session.session_id) + '" title="Mark this recap ask as handled">✓ Handled</button>');
                } else if (handledRecap) {
                    controls.push('<button type="button" class="tl-handled-btn tl-restore-btn" data-handled="0" data-session-id="' + escapeHtml(session.session_id) + '" title="Move back to Needs you">↩</button>');
                }
                if (canMarkDone) {
                    controls.push('<button type="button" class="tl-done-btn" data-done="1" data-session-id="' + escapeHtml(session.session_id) + '" title="Move to Done until the next prompt">✓ Done</button>');
                } else if (isDone) {
                    controls.push('<button type="button" class="tl-done-btn tl-undone-btn" data-done="0" data-session-id="' + escapeHtml(session.session_id) + '" title="Move back to Active &amp; recent">↩ Active</button>');
                }
                const handleControl = controls.length ? '<div class="tl-actions">' + controls.join('') + '</div>' : '';
                const itemClass = 'tl-item'
                    + (needs ? (recapNeedsYou ? ' needs recap-needs' : ' needs live-needs') : '')
                    + (isDone ? ' done' : '')
                    + (!session.active ? ' stale' : '');
                const flowHtml = tlShow.flow
                    ? (showFlow ? '<div class="tl-flow" id="topline-flow-' + escapeHtml(session.session_id) + '"><canvas></canvas></div>' : '<div class="tl-flow tl-flow-spacer" aria-hidden="true"></div>')
                    : '';
                return '<div class="' + itemClass + '" data-session-id="' + escapeHtml(session.session_id) + '">'
                    + '<div class="tl-row" role="button" tabindex="0" aria-expanded="' + String(expandedSessions.has(session.session_id)) + '">'
                    + '<div class="tl-main">'
                    + '<div class="tl-text">' + (tlShow.chip ? sessionMarkChipHtml(session) : '') + escapeHtml(text) + '</div>'
                    + (metaParts.length ? '<div class="tl-meta">' + metaParts.join('<span class="tl-sep"> · </span>') + '</div>' : '')
                    + '</div>'
                    + renderPrColumn(prs)
                    + renderTimes(session, st)
                    + handleControl
                    + flowHtml
                    + '</div></div>';
            };

            const renderGrouped = items => {
                if (!byComputer && !byProject) {
                    return items.map(item => renderRow(item, false, true, true)).join('');
                }
                const machines = new Map();
                for (const item of items) {
                    const key = byComputer ? (prbDeviceLabel(item.session) || 'Unknown machine') : '';
                    if (!machines.has(key)) machines.set(key, []);
                    machines.get(key).push(item);
                }
                let out = '';
                for (const [machine, list] of machines) {
                    if (byComputer) {
                        out += '<div class="tl-group-machine"><span style="color:' + computerColor(machine) + '">' + escapeHtml(machine) + '</span><span class="tl-group-count">' + list.length + ' ' + (list.length === 1 ? 'session' : 'sessions') + '</span></div>';
                    }
                    if (byProject) {
                        const projects = new Map();
                        for (const item of list) {
                            const key = projectKeyFromSession(item.session) || 'Other';
                            if (!projects.has(key)) projects.set(key, []);
                            projects.get(key).push(item);
                        }
                        for (const [projKey, pList] of projects) {
                            out += '<div class="tl-group-project">' + escapeHtml(displayProject(projKey)) + '</div>';
                            out += pList.map(item => renderRow(item, false, false, !byComputer)).join('');
                        }
                    } else {
                        out += list.map(item => renderRow(item, false, true, !byComputer)).join('');
                    }
                }
                return out;
            };

            let html = '';
            if (needsYou.length) {
                html += '<div class="tl-band needs"><span>Needs you</span><span class="tl-band-count">' + needsYou.length + '</span></div>';
                html += needsYou.map(item => renderRow(item, true, true, true)).join('');
            }
            if (activeRecent.length) {
                html += '<div class="tl-band active"><span>Active &amp; recent</span><span class="tl-band-count">' + activeRecent.length + '</span></div>';
                html += renderGrouped(activeRecent);
            }
            if (doneSessions.length) {
                html += '<div class="tl-band done"><span>Done</span><span class="tl-band-count">' + doneSessions.length + '</span></div>';
                html += doneSessions.map(item => renderRow(item, false, true, true)).join('');
            }
            if (!html) {
                html = '<div class="tl-empty">No sessions match your filters.</div>';
            }

            toplineRenderedIds = [...needsYou, ...activeRecent, ...doneSessions].map(({ session }) => session.session_id);
            body.innerHTML = html;

            body.querySelectorAll('.tl-done-btn').forEach(btn => {
                btn.addEventListener('click', async e => {
                    e.stopPropagation();
                    const id = btn.dataset.sessionId;
                    const done = btn.dataset.done === '1';
                    if (!id) return;
                    const updateLocal = list => {
                        for (const s of list || []) {
                            if (s && s.session_id === id) {
                                const base = s.topline || { text: toplineTextFor(s), kind: 'done', needs_you: false, updated_at: Math.floor(Date.now() / 1000) };
                                s.topline = { ...base, done, needs_you: done ? false : base.needs_you, kind: done ? 'done' : base.kind };
                            }
                        }
                    };
                    updateLocal(prBoardSessions);
                    for (const entry of prBoardEntries || []) {
                        updateLocal(entry.sessions);
                        updateLocal(entry.touching);
                    }
                    renderToplineBody();
                    try {
                        const res = await fetch('/api/sessions/' + encodeURIComponent(id) + '/topline/done', {
                            method: 'POST',
                            headers: { 'Content-Type': 'application/json', ...authHeaders() },
                            body: JSON.stringify({ done }),
                        });
                        if (!res.ok && typeof loadPrBoard === 'function') loadPrBoard(true);
                    } catch {
                        if (typeof loadPrBoard === 'function') loadPrBoard(true);
                    }
                });
            });

            body.querySelectorAll('.tl-handled-btn').forEach(btn => {
                btn.addEventListener('click', async e => {
                    e.stopPropagation();
                    const id = btn.dataset.sessionId;
                    const handled = btn.dataset.handled === '1';
                    if (!id) return;
                    const updateLocal = list => {
                        for (const s of list || []) {
                            if (s && s.session_id === id && s.topline) {
                                s.topline = { ...s.topline, needs_you: !handled, handled, kind: handled ? 'done' : 'ask' };
                            }
                        }
                    };
                    updateLocal(prBoardSessions);
                    for (const entry of prBoardEntries || []) {
                        updateLocal(entry.sessions);
                        updateLocal(entry.touching);
                    }
                    renderToplineBody();
                    try {
                        const res = await fetch('/api/sessions/' + encodeURIComponent(id) + '/topline/handled', {
                            method: 'POST',
                            headers: { 'Content-Type': 'application/json', ...authHeaders() },
                            body: JSON.stringify({ handled }),
                        });
                        if (!res.ok && typeof loadPrBoard === 'function') loadPrBoard(true);
                    } catch {
                        if (typeof loadPrBoard === 'function') loadPrBoard(true);
                    }
                });
            });

            body.querySelectorAll('.tl-item').forEach(el => {
                const id = el.dataset.sessionId;
                const row = el.querySelector('.tl-row');
                const openSession = e => {
                    if (e.target && e.target.closest('a, button')) return;
                    if (!sessions.has(id)) {
                        window.open('/dashboard?session=' + encodeURIComponent(id), '_blank', 'noopener');
                        return;
                    }
                    toggleCollapse(id);
                    if (row) row.setAttribute('aria-expanded', String(expandedSessions.has(id)));
                };
                if (row) {
                    row.addEventListener('click', openSession);
                    row.addEventListener('keydown', e => {
                        if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); openSession(e); }
                    });
                }
            });

            for (const { session } of filtered) {
                if (tlShow.flow && session.active && session.flow && session.flow.scene) {
                    const box = document.getElementById('topline-flow-' + session.session_id);
                    if (box) mountFlowCanvas('topline:' + session.session_id, box, session.flow);
                }
            }
            mountToplineTerminals();
        }

        function toplineSampleRowHtml(sample, now) {
            const tlShow = (typeof viewSets !== 'undefined' && viewSets.topline) ? viewSets.topline : {};
            const metaParts = [];
            if (tlShow.title && sample.title) metaParts.push('<span class="tl-title">' + escapeHtml(sample.title) + '</span>');
            if (tlShow.repo && sample.dir_name) metaParts.push('<span class="tl-proj">' + escapeHtml(sample.dir_name) + '</span>');
            if (tlShow.branch && sample.branch) metaParts.push('<span class="tl-branch">⎇ ' + escapeHtml(sample.branch) + '</span>');
            if (tlShow.machine && sample.device_name) metaParts.push('<span class="tl-machine" style="color:' + computerColor(sample.device_name) + '">' + escapeHtml(sample.device_name) + '</span>');
            const times = (tlShow.status || tlShow.promptRecency || tlShow.completionRecency)
                ? '<div class="tl-times">'
                    + (tlShow.status ? '<span class="tl-status">' + prbStateIcon(sample.state) + '</span>' : '')
                    + (tlShow.promptRecency ? '<span class="tl-recency tl-prompt" style="color:' + ROW_TONES.prompt + '">⟩ 25m ago</span>' : '')
                    + (tlShow.completionRecency ? '<span class="tl-recency tl-completion" style="color:' + ROW_TONES.completion + '">⋖ 24m ago</span>' : '')
                    + '</div>'
                : '';
            const prHtml = tlShow.prs
                ? '<div class="tl-prs"><div class="tl-pr-line"><span class="tl-pr-num" style="color:' + PRB_C.purple + '">#2217</span>'
                    + '<span class="tl-pr-state" style="color:' + PRB_C.green + ';background:' + PRB_C.green + '1f">Open</span>'
                    + '<span class="tl-pr-diff"><span class="tl-pr-add">+212</span> <span class="tl-pr-del">−48</span></span>'
                    + '<span class="tl-pr-ci" style="color:' + PRB_C.yellow + '">●1 CI</span></div></div>'
                : '';
            const flowHtml = tlShow.flow
                ? '<div class="tl-flow" style="background:linear-gradient(135deg,#182436,#27344a);border-color:rgba(255,255,255,0.12)"></div>'
                : '';
            return '<div class="tl-item"><div class="tl-row">'
                + '<div class="tl-main">'
                + '<div class="tl-text">' + (tlShow.chip ? sessionMarkChipHtml(sample) : '') + escapeHtml(sample.topline?.text || sample.title) + '</div>'
                + (metaParts.length ? '<div class="tl-meta">' + metaParts.join('<span class="tl-sep"> · </span>') + '</div>' : '')
                + '</div>'
                + prHtml + times + flowHtml
                + '</div></div>';
        }

        document.addEventListener('keydown', e => {
            if (!toplineVisible || e.metaKey || e.ctrlKey || e.altKey
                || e.target?.closest('.session-card, .filter-bar, .chip-menu, .view-panel, .settings-container')) return;
            const tag = e.target && e.target.tagName;
            if (tag === 'INPUT' || tag === 'TEXTAREA' || (e.target && e.target.isContentEditable)) return;
            if (e.key === '/') {
                e.preventDefault();
                document.getElementById('tl-search')?.focus();
            }
        });
`;
