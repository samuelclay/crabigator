// Dashboard JavaScript - events
export const eventsJs = `
        // Coalesce received history and screen events into one paint, avoiding
        // intermediate frames with new history alongside the previous screen.
        const pendingTerminalUpdates = new Map();
        const terminalUpdateTimers = new Map();

        function sessionInputIsFocused(sessionId) {
            const input = document.getElementById('input-' + sessionId);
            return !!(input && document.activeElement === input);
        }

        function scheduleTerminalUpdate(sessionId, event) {
            let pending = pendingTerminalUpdates.get(sessionId);
            if (!pending) {
                pending = { history: null, diffs: [], screen: undefined };
                pendingTerminalUpdates.set(sessionId, pending);
            }
            if (event.type === 'screen') pending.screen = event.content;
            else if (event.type === 'scrollback_history') {
                pending.history = scrollbackLines(event.content || '');
                pending.diffs = [];
            } else if (event.diff) pending.diffs.push(event.diff);
            if (terminalUpdateTimers.has(sessionId)) return;
            const delay = sessionInputIsFocused(sessionId) ? 250 : 80;
            terminalUpdateTimers.set(sessionId, setTimeout(() => {
                terminalUpdateTimers.delete(sessionId);
                pendingTerminalUpdates.delete(sessionId);
                preserveTerminalScroll(sessionId, () => {
                    if (pending.history !== null) renderScrollback(sessionId, pending.history);
                    for (const diff of pending.diffs) appendScrollback(sessionId, diff);
                    if (pending.screen !== undefined) {
                        const screen = document.getElementById('screen-' + sessionId);
                        if (screen) screen.innerHTML = ansiToHtml(pending.screen);
                    }
                });
            }, delay));
        }

        function grokStatusLooksLike(text) {
            return /^(Waiting for response|Thinking|Responding|Preparing\b|Running:|Writing edit|Updating todo)/i.test(String(text || '').trim());
        }

        function grokStableTitle(title) {
            let text = String(title || '').replace(/^↯\s+/, '').trim();
            text = text.replace(/\s+-\s+grok$/i, '').trim();
            text = text.replace(/^-\s+/, '').trim();
            if (!text || /^grok( build)?$/i.test(text)) return null;
            const sep = text.lastIndexOf(' - ');
            if (sep !== -1) {
                const status = text.slice(0, sep).trim();
                const prompt = text.slice(sep + 3).trim();
                if (prompt && grokStatusLooksLike(status)) return '↯  ' + prompt;
            }
            if (grokStatusLooksLike(text)) return null;
            return '↯  ' + text;
        }

        function sessionLooksLikeGrok(sessionId) {
            const sessionData = sessions.get(sessionId);
            const card = document.getElementById('session-' + sessionId);
            const platform = sessionData?.platform || card?.dataset?.platform || '';
            return String(platform).toLowerCase() === 'grok';
        }

        function antigravityStableTitle(title) {
            let text = String(title || '').replace(/^[ᛝ⟁↯✦✧▣⋀]+\\s+/, '').trim();
            if (!text) return null;
            const firstDot = text.indexOf('·');
            if (firstDot !== -1) {
                const first = text.slice(0, firstDot).trim();
                const afterFirst = text.slice(firstDot + 1);
                if (first.toLowerCase() === 'antigravity cli') {
                    text = afterFirst.trim();
                } else {
                    const secondDot = afterFirst.indexOf('·');
                    if (secondDot !== -1) {
                        if (afterFirst.slice(0, secondDot).trim().toLowerCase() === 'antigravity cli') {
                            text = afterFirst.slice(secondDot + 1).trim();
                        }
                    } else if (afterFirst.trim().toLowerCase() === 'antigravity cli') {
                        return null;
                    }
                }
            }
            const lower = text.toLowerCase();
            if (!text || lower === 'antigravity cli' || lower === 'antigravity') return null;
            return '⋀  ' + text;
        }

        function sessionLooksLikeAntigravity(sessionId) {
            const sessionData = sessions.get(sessionId);
            const card = document.getElementById('session-' + sessionId);
            const platform = sessionData?.platform || card?.dataset?.platform || '';
            return String(platform).toLowerCase() === 'antigravity';
        }

        function isActiveRecapTurnState(state) {
            return isWorkingState(state) || state === 'permission' || state === 'question';
        }

        function normalizeRecapForSession(sessionData, recap) {
            if (recap?.status === 'updating' && isActiveRecapTurnState(sessionData?.state)) {
                return { ...recap, status: 'waiting' };
            }
            return recap;
        }

        const sessionReconnectTimers = new Map();

        function cancelSessionReconnect(sessionId) {
            const timer = sessionReconnectTimers.get(sessionId);
            if (!timer) return;
            clearTimeout(timer);
            sessionReconnectTimers.delete(sessionId);
        }

        function closeSessionSocket(session) {
            if (session?.sessionId) {
                cancelSessionReconnect(session.sessionId);
                clearTimeout(terminalUpdateTimers.get(session.sessionId));
                terminalUpdateTimers.delete(session.sessionId);
                pendingTerminalUpdates.delete(session.sessionId);
            }
            const ws = session?.eventSocket;
            if (!ws) return;
            session.eventSocket = null;
            ws.onclose = null;
            ws.onerror = null;
            ws.onmessage = null;
            ws.onopen = null;
            if (ws.readyState === WebSocket.OPEN || ws.readyState === WebSocket.CONNECTING) {
                ws.close();
            }
        }

        function scheduleSessionReconnect(sessionId) {
            if (document.visibilityState === 'hidden') return;
            if (sessionReconnectTimers.has(sessionId)) return;
            sessionReconnectTimers.set(sessionId, setTimeout(() => {
                sessionReconnectTimers.delete(sessionId);
                if (!sessions.has(sessionId)) return;
                connectToSession(sessionId);
            }, 250));
        }

        function connectToSession(sessionId) {
            if (!expandedSessions.has(sessionId) || !sessions.has(sessionId)) return;
            closeSessionSocket(sessions.get(sessionId));
            console.log('Connecting WebSocket for session:', sessionId);
            const eventSocket = new WebSocket(getWebSocketUrl('/sessions/' + sessionId + '/events'));

            eventSocket.onopen = () => {
                console.log('WebSocket connected for session:', sessionId);
                const screenEl = document.getElementById('screen-' + sessionId);
                if (screenEl && screenEl.innerHTML === 'Connecting...') {
                    screenEl.innerHTML = '<span style="color:#8b949e">Connected, waiting for screen data...</span>';
                }
                // Send viewer heartbeat immediately - this triggers desktop to send screen
                // Must happen after the socket connects so we can receive the screen event.
                sendViewerHeartbeat(sessionId);
            };

            eventSocket.onmessage = (event) => {
                try {
                    const data = JSON.parse(event.data);
                    const shortId = sessionId.split('-')[0];
                    const typeColors = {
                        screen: '#8b5cf6',
                        state: '#f59e0b',
                        stats: '#10b981',
                        git: '#3b82f6',
                        changes: '#ec4899',
                        scrollback: '#6b7280',
                        scrollback_history: '#6b7280',
                        title: '#06b6d4',
                        title_history: '#06b6d4',
                        topline_history: '#fbbf24',
                        slack_threads: '#58d6ff',
                        desktop_status: '#ef4444',
                        prompt: '#f97316',
                        recap: '#22d3ee',
                        recap_history: '#22d3ee',
                        prs: '#a371f7',
                        commit_history: '#db6d28',
                    };
                    const color = typeColors[data.type] || '#9ca3af';
                    if (data.type !== 'screen') {
                        console.log('%c[' + shortId + '] ' + data.type, 'color:' + color + ';font-weight:bold', data);
                    }
                    handleSessionEvent(sessionId, data);
                } catch (err) {
                    console.error('Failed to parse event:', err, event.data);
                }
            };

            eventSocket.onerror = (err) => {
                console.error('WebSocket error for session ' + sessionId, err);
            };

            eventSocket.onclose = () => {
                const session = sessions.get(sessionId);
                if (!session || session.eventSocket !== eventSocket) return;
                session.eventSocket = null;
                // Keep the card. Phone lock and tab freezes drop sockets;
                // tearing down the card is what makes the dashboard reload
                // and lose the session you were looking at.
                if (isDeploying) {
                    scheduleReconnect();
                    return;
                }
                scheduleSessionReconnect(sessionId);
            };

            const session = sessions.get(sessionId);
            if (session) {
                session.eventSocket = eventSocket;
            }
        }

        function handleSessionEvent(sessionId, event) {
            const terminal = document.getElementById('terminal-' + sessionId);
            const card = document.getElementById('session-' + sessionId);
            if (!terminal || !card) return;

            const sessionData = sessions.get(sessionId);
            if (sessionData) {
                const nowSeconds = Math.floor(Date.now() / 1000);
                sessionData.lastActivityAt = nowSeconds;
                const listSession = allSessions.find(session => session.id === sessionId);
                if (listSession) {
                    listSession.last_activity_at = nowSeconds;
                }
            }

            switch (event.type) {
                case 'screen':
                case 'scrollback':
                case 'scrollback_history':
                    scheduleTerminalUpdate(sessionId, event);
                    break;
                case 'state':
                    // Update state badge
                    const stateEl = card.querySelector('.state');
                    if (stateEl) {
                        stateEl.className = 'state ' + event.state;
                        stateEl.textContent = sessionStateLabel(event.state);
                    }
                    // Update session state for stats widget
                    if (sessionData) {
                        sessionData.state = event.state;
                        if (sessionData.recap?.status === 'updating' && isActiveRecapTurnState(event.state)) {
                            const waitingRecap = { ...sessionData.recap, status: 'waiting' };
                            sessionData.recap = waitingRecap;
                            updateRecapCard(sessionId, waitingRecap);
                        }
                        // Clear permission/prompt when leaving interactive states
                        // This is a safety net in case the prompt event was missed
                        if (event.state !== 'permission' && event.state !== 'question') {
                            sessionData.permission = null;
                            updatePromptPanel(sessionId, null);
                        }
                        if (event.state !== 'ready' && event.state !== 'complete') {
                            updateInputSuggestion(sessionId, null);
                        }
                        updateStatsWidget(sessionId, sessionData.stats || {});
                        updateSessionSummary(sessionId, sessionData);
                    }
                    scheduleSidebarUpdate();
                    break;
                case 'git':
                    if (sessionData) {
                        const prevProject = projectKeyFromSession(sessionData.git)
                            || projectKeyFromSession({ repo_owner: sessionData.repoOwner, repo_name: sessionData.repoName });
                        sessionData.git = event;
                        if (event.repo_owner !== undefined) sessionData.repoOwner = event.repo_owner || '';
                        if (event.repo_name !== undefined) sessionData.repoName = event.repo_name || '';
                        const listSession = allSessions.find(session => session.id === sessionId);
                        if (listSession) {
                            if (event.repo_owner !== undefined) listSession.repo_owner = event.repo_owner || '';
                            if (event.repo_name !== undefined) listSession.repo_name = event.repo_name || '';
                        }
                        if (projectKeyFromSession(event) !== prevProject) {
                            refreshListFilter();
                            renderFilterBar();
                            renderViewPanel();
                        }
                        updateSessionSummary(sessionId, sessionData);
                        if (sessionData.prs?.length) {
                            updatePrList(sessionId, sessionData.prs);
                        } else {
                            updateSessionTitleHierarchy(sessionId);
                            updateChangesWidget(sessionId, sessionData.changes || { by_language: [] });
                            scheduleSidebarUpdate();
                        }
                    }
                    updateGitWidget(sessionId, event);
                    break;
                case 'changes':
                    if (sessionData) {
                        sessionData.changes = event;
                        updateSessionSummary(sessionId, sessionData);
                    }
                    updateChangesWidget(sessionId, event);
                    break;
                case 'commit_history':
                    if (sessionData) {
                        sessionData.commitHistory = event.history || [];
                        updateChangesWidget(sessionId, sessionData.changes || { by_language: [] });
                    }
                    break;
                case 'flow':
                    applyFlowEvent(sessionId, event);
                    break;
                case 'stats':
                    // Store stats in session data
                    if (sessionData) {
                        sessionData.stats = event;
                        updateSessionSummary(sessionId, sessionData);
                    }
                    updateStatsWidget(sessionId, event);
                    // Update suggestion in input field (always sync — absent field means no suggestion)
                    updateInputSuggestion(sessionId, event.suggestion || null);
                    scheduleSidebarUpdate();
                    break;
                case 'title':
                    // Keep the assistant's title separately. A primary PR title,
                    // when present, is the official title shown above it.
                    // Grok's OSC title is a live status line; keep the prompt.
                    {
                        let title = event.title;
                        if (sessionLooksLikeGrok(sessionId)) {
                            title = grokStableTitle(title);
                            if (!title) break;
                        } else if (sessionLooksLikeAntigravity(sessionId)) {
                            title = antigravityStableTitle(title);
                            if (!title) break;
                        }
                        if (sessionData && sessionData.title === title) {
                            break;
                        }
                        if (sessionData) {
                            sessionData.title = title;
                            sessionData.generatedTitle = title;
                        }
                        updateSessionTitleHierarchy(sessionId);
                        updateTitlesWidget(sessionId, [title]);
                    }
                    if (sessionData) {
                        updateChangesWidget(sessionId, sessionData.changes || { by_language: [] });
                    }
                    scheduleSidebarUpdate();
                    break;
                case 'desktop_status':
                    // Desktop connected/disconnected
                    if (!event.connected) {
                        // Check for version change FIRST - likely a deploy
                        // Do this before DOM cleanup that might throw
                        void checkVersionAndReload();

                        // Wrap the whole teardown in preservePageScroll so the
                        // scroll position is captured BEFORE the card is removed.
                        // Otherwise removing a card above the viewport collapses
                        // the page and pins the viewport to the top — which fires
                        // for every session at once whenever WebSockets drop (e.g.
                        // a deploy), hoisting the user to the top repeatedly.
                        preservePageScroll(() => {
                            // Desktop disconnected - remove session from view
                            const session = sessions.get(sessionId);
                            if (session) {
                                if (fullscreenSessionId === sessionId) exitSessionFullscreen();
                                session.moduleResize?.disconnect();
                                closeSessionSocket(session);
                                sessions.delete(sessionId);
                                inputSuggestions.delete(sessionId);
                                if (activeTerminalId === sessionId) activeTerminalId = null;
                            }
                            // Also remove from allSessions for accurate count
                            const allIdx = allSessions.findIndex(s => s.id === sessionId);
                            if (allIdx !== -1) {
                                allSessions.splice(allIdx, 1);
                                updateSessionsCount();
                            }
                            const cwd = session?.cwd;
                            card.remove();
                            // Update project group count if in grouped mode
                            if (groupingMode === 'project' && cwd) {
                                updateProjectGroupCount(cwd);
                            }
                            updateFitLayout();
                            syncRenderedSessions();
                            // Update status
                            const statusEl = document.getElementById('status');
                            if (statusEl) statusEl.textContent = sessionCount(sessions.size);
                        });
                    }
                    break;
                case 'title_history':
                    {
                        let history = event.history;
                        let timestamps = Array.isArray(event.timestamps) ? event.timestamps : [];
                        if (sessionLooksLikeGrok(sessionId) && Array.isArray(history)) {
                            const seen = new Set();
                            history = [];
                            const nextTs = [];
                            for (let i = 0; i < event.history.length; i++) {
                                const stable = grokStableTitle(event.history[i]);
                                if (stable && !seen.has(stable)) {
                                    seen.add(stable);
                                    history.push(stable);
                                    nextTs.push(timestamps[i] || 0);
                                }
                            }
                            timestamps = nextTs;
                        } else if (sessionLooksLikeAntigravity(sessionId) && Array.isArray(history)) {
                            history = [];
                            const nextTs = [];
                            for (let i = 0; i < event.history.length; i++) {
                                const stable = antigravityStableTitle(event.history[i]);
                                if (stable && history[history.length - 1] !== stable) {
                                    history.push(stable);
                                    nextTs.push(timestamps[i] || 0);
                                }
                            }
                            timestamps = nextTs;
                        }
                        updateTitlesWidget(sessionId, history, timestamps);
                    }
                    if (sessionData) {
                        updateChangesWidget(sessionId, sessionData.changes || { by_language: [] });
                    }
                    scheduleSidebarUpdate();
                    break;
                case 'topline_history':
                    updateToplineHistoryWidget(sessionId, event.history || []);
                    break;
                case 'slack_threads':
                    if (sessionData) {
                        sessionData.slackThreads = event.threads || [];
                        updateChangesWidget(sessionId, sessionData.changes || { by_language: [] });
                    }
                    break;
                case 'prompt':
                    // Interactive prompt (question or permission)
                    updatePromptPanel(sessionId, event.prompt);
                    break;
                case 'recap':
                    const recap = normalizeRecapForSession(sessionData, event);
                    if (sessionData) {
                        sessionData.recap = recap;
                    }
                    updateRecapCard(sessionId, recap);
                    break;
                case 'recap_history':
                    updateRecapHistoryWidget(sessionId, event.history || []);
                    if (sessionData) {
                        updateChangesWidget(sessionId, sessionData.changes || { by_language: [] });
                    }
                    break;
                case 'prs':
                    updatePrList(sessionId, event.prs || []);
                    break;
            }
            if (!['screen', 'scrollback', 'scrollback_history'].includes(event.type)) refreshSessionModules(sessionId);
        }

        function updatePromptPanel(sessionId, prompt) {
`;
