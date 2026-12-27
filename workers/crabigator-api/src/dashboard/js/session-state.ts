// Dashboard JavaScript - session-state
export const sessionStateJs = `
        function updateSessionHeader(session, refreshMetadata = true) {
            const card = document.getElementById('session-' + session.id);
            if (!card) return;
            const sessionData = sessions.get(session.id);
            if (session.state) {
                const stateEl = card.querySelector('.state');
                stateEl.className = 'state ' + session.state;
                stateEl.textContent = sessionStateLabel(session.state);
            }
            if (session.cwd) {
                const cwdEl = card.querySelector('.cwd');
                if (cwdEl && cwdEl.textContent !== session.cwd) {
                    cwdEl.textContent = session.cwd;
                }
            }
            if (sessionData && refreshMetadata) {
                if (session.title !== undefined && session.title !== sessionData.title) {
                    sessionData.title = session.title;
                    sessionData.generatedTitle = null;
                }
                if (session.cwd) sessionData.cwd = session.cwd;
                if (session.device_name !== undefined) sessionData.deviceName = session.device_name;
                if (session.branch !== undefined) sessionData.git = { ...sessionData.git, branch: session.branch };
                if (session.stats) sessionData.stats = { ...sessionData.stats, ...session.stats };
                if (session.recap) sessionData.recap = { ...sessionData.recap, latest: session.recap };
                updateSessionTitleHierarchy(session.id);
            }
            setSessionPlatform(session.id, session.platform);
            if (sessionData) {
                if (session.state) sessionData.state = session.state;
                if (session.last_activity_at || session.last_seen_at || session.last_seen) {
                    sessionData.lastActivityAt = getSessionActivityTime(session);
                }
                updateSessionSummary(session.id, sessionData);
            }
        }

        function updatePinButton(sessionId, pinned) {
            sessions.get(sessionId)?.refreshPromptNavigation?.();
            const el = document.getElementById('pin-' + sessionId);
            if (!el) return;
            const parent = el.parentNode;
            if (!parent) return;

            if (pinned) {
                // Show neutral indicator
                const indicator = document.createElement('span');
                indicator.id = 'pin-' + sessionId;
                indicator.className = 'pin-indicator pinned';
                indicator.title = 'Auto-scroll enabled';
                indicator.textContent = '⇣';
                parent.replaceChild(indicator, el);
            } else {
                // Show clickable button
                const btn = document.createElement('button');
                btn.id = 'pin-' + sessionId;
                btn.className = 'pin-btn';
                btn.title = 'Click to pin to bottom';
                btn.textContent = 'pin scroll ⇣';
                btn.onclick = () => togglePin(sessionId);
                parent.replaceChild(btn, el);
            }
        }

        function togglePin(sessionId) {
            const sessionData = sessions.get(sessionId);
            if (!sessionData) return;

            const terminal = document.getElementById('terminal-' + sessionId);
            if (!terminal) return;

            if (sessionData.pinned) {
                // Unpin
                sessionData.pinned = false;
                updatePinButton(sessionId, false);
            } else {
                // Pin and scroll to bottom
                sessionData.pinned = true;
                updatePinButton(sessionId, true);
                activateTerminalScroll(sessionId);
                terminal.scrollTop = terminal.scrollHeight;
                sessionData.lastScrollTop = terminal.scrollTop;
            }
        }

        // Only expanded sessions own terminal DOM, buffers and a live connection.
        function toggleCollapse(sessionId) {
            setSessionExpanded(sessionId, !expandedSessions.has(sessionId));
        }

        const sessionCardTransitions = new Map();

        function animateSessionCard(card, fromHeight, toHeight, opening, complete = () => {}) {
            const id = card.id.slice(8);
            if (window.matchMedia('(prefers-reduced-motion: reduce)').matches || !card.animate) {
                complete();
                return;
            }
            const oldOverflow = card.style.overflow;
            card.style.overflow = 'clip';
            const duration = opening ? 320 : 190;
            const height = card.animate([{ height: fromHeight + 'px' }, { height: toHeight + 'px' }],
                { duration, easing: 'cubic-bezier(.22,1,.36,1)' });
            const body = card.querySelector('.session-body');
            const tucked = { opacity: 0, transform: 'translateY(-12px) scale(.99)' };
            const shown = { opacity: 1, transform: 'translateY(0) scale(1)' };
            const reveal = body?.animate(opening ? [tucked, shown] : [shown, tucked],
                { duration, easing: opening ? 'cubic-bezier(.2,1.3,.4,1)' : 'ease-in' });
            let finished = false;
            const finish = () => {
                if (finished) return;
                finished = true;
                height.cancel(); reveal?.cancel();
                card.style.overflow = oldOverflow;
                sessionCardTransitions.delete(id);
                complete();
            };
            sessionCardTransitions.set(id, finish);
            height.onfinish = finish;
        }

        function setSessionExpanded(sessionId, expanded) {
            sessionCardTransitions.get(sessionId)?.();
            if (expandedSessions.has(sessionId) === expanded) return;
            const data = sessions.get(sessionId);
            const session = allSessions.find(s => s.id === sessionId);
            if (!data || !session) return;
            const oldCard = data.element;
            if (fullscreenSessionId === sessionId) exitSessionFullscreen();
            selectViewedSession(sessionId, 'header');
            data.moduleResize?.disconnect();
            closeSessionSocket(data);
            if (activeTerminalId === sessionId) activeTerminalId = null;
            if (expanded) {
                expandedSessions.add(sessionId);
                sendViewerHeartbeat(sessionId, true);
            } else expandedSessions.delete(sessionId);
            const height = oldCard.offsetHeight;
            function replaceCard() {
                if (sessions.get(sessionId) !== data || !oldCard.isConnected) return;
                preservePageScroll(() => {
                    createSessionCard(session, false, oldCard, expanded);
                    if (!expanded && (prBoardVisible || (typeof toplineVisible !== 'undefined' && toplineVisible))) {
                        document.getElementById('sessions').appendChild(sessions.get(sessionId).element);
                    }
                    if (expanded) connectToSession(sessionId);
                    if (prBoardVisible) mountBoardTerminals();
                    if (typeof toplineVisible !== 'undefined' && toplineVisible) mountToplineTerminals();
                });
            }
            if (expanded) {
                replaceCard();
                const card = sessions.get(sessionId).element;
                animateSessionCard(card, height, card.offsetHeight, true);
            } else {
                // Keep the actual terminal visible through the closing motion,
                // then release its DOM and buffers when the animation finishes.
                animateSessionCard(oldCard, height, oldCard.querySelector('.session-header').offsetHeight + 2, false, replaceCard);
            }
        }

        // Widgets collapse state persistence
        function getWidgetsCollapsedSessions() {
            try {
                return JSON.parse(localStorage.getItem('widgetsCollapsedSessions') || '{}');
            } catch { return {}; }
        }

        function setWidgetsCollapsedSession(sessionId, collapsed) {
            const state = getWidgetsCollapsedSessions();
            if (collapsed) {
                state[sessionId] = true;
            } else {
                state[sessionId] = false;
            }
            localStorage.setItem('widgetsCollapsedSessions', JSON.stringify(state));
        }

        function isWidgetsCollapsed(sessionId) {
            // Check per-session override first, then fall back to global setting
            const perSession = getWidgetsCollapsedSessions();
            if (sessionId in perSession) {
                return perSession[sessionId] === true;
            }
            // Use global setting (widgetsExpanded is the global default)
            return !widgetsExpanded;
        }

        function toggleWidgets(sessionId) {
            const card = document.getElementById('session-' + sessionId);
            if (!card) return;

            const isCollapsed = card.classList.contains('widgets-collapsed');
            if (isCollapsed) {
                card.classList.remove('widgets-collapsed');
                setWidgetsCollapsedSession(sessionId, false);
            } else {
                card.classList.add('widgets-collapsed');
                setWidgetsCollapsedSession(sessionId, true);
            }
            syncModuleDrawer(sessionId);
        }

        function applyWidgetsCollapsedState(sessionId) {
            if (isWidgetsCollapsed(sessionId)) {
                const card = document.getElementById('session-' + sessionId);
                if (card) card.classList.add('widgets-collapsed');
            }
            syncModuleDrawer(sessionId);
        }

        function updateSessionSummary(sessionId, sessionData) {
            updateSessionHeaderContext(sessionId);
            // Stats summary
            const statsEl = document.getElementById('summary-stats-' + sessionId);
            if (statsEl) {
                const s = sessionData.stats || {};
                const parts = [];
                // Show state first
                const state = sessionData.state || s.state;
                if (state) parts.push(sessionStateLabel(state));
                if (s.prompts) parts.push(s.prompts + ' prompts');
                if (s.tools) parts.push(s.tools + ' tools');
                if (s.thinking_seconds) parts.push(formatDuration(s.thinking_seconds) + ' thinking');
                statsEl.textContent = parts.length ? parts.join(', ') : '—';
            }

            // Git summary
            const gitEl = document.getElementById('summary-git-' + sessionId);
            if (gitEl && sessionData.git) {
                const g = sessionData.git;
                const adds = g.files?.reduce((sum, f) => sum + (f.additions || 0), 0) || 0;
                const dels = g.files?.reduce((sum, f) => sum + (f.deletions || 0), 0) || 0;
                const fileCount = g.files?.length || 0;
                if (fileCount > 0) {
                    gitEl.innerHTML = '<span class="green">+' + adds + '</span> <span class="red">-' + dels + '</span> in ' + fileCount + ' file' + (fileCount !== 1 ? 's' : '');
                } else {
                    gitEl.textContent = 'clean';
                }
            }

            // Changes summary
            const changesEl = document.getElementById('summary-changes-' + sessionId);
            if (changesEl && sessionData.changes) {
                const c = sessionData.changes;
                const total = c.by_language?.reduce((sum, l) => sum + l.changes.length, 0) || 0;
                if (total > 0) {
                    const langs = c.by_language?.map(l => l.language).join(', ') || '';
                    changesEl.innerHTML = '<span class="purple">' + total + '</span> change' + (total !== 1 ? 's' : '') + (langs ? ' (' + langs + ')' : '');
                } else {
                    changesEl.textContent = 'none';
                }
            }
        }

        let activePopover = null;

        function toggleInfoPopover(sessionId) {
            const popover = document.getElementById('info-popover-' + sessionId);
            if (!popover) return;

            // Close any other open popover
            if (activePopover && activePopover !== popover) {
                activePopover.classList.remove('visible');
            }

            const isVisible = popover.classList.contains('visible');
            if (isVisible) {
                popover.classList.remove('visible');
                activePopover = null;
            } else {
                popover.classList.add('visible');
                activePopover = popover;
            }
        }

        function copyToClipboard(text) {
            navigator.clipboard.writeText(text).then(() => {
                // Brief visual feedback could be added here
                console.log('Copied to clipboard:', text);
            }).catch(err => {
                console.error('Failed to copy:', err);
            });
        }

        // Close popover when clicking outside
        document.addEventListener('click', (e) => {
            if (!activePopover) return;

            const target = e.target;
            // Check if click is on info button or inside popover
            const isInfoBtn = target.closest('.info-btn');
            const isInsidePopover = target.closest('.info-popover');

            if (!isInfoBtn && !isInsidePopover) {
                activePopover.classList.remove('visible');
                activePopover = null;
            }
        });

        // Terminal scroll activation - click to enable scrolling
        function activateTerminalScroll(sessionId) {
            if (activeTerminalId && activeTerminalId !== sessionId) {
                deactivateTerminalScroll(activeTerminalId);
            }

            const terminal = document.getElementById('terminal-' + sessionId);
            if (!terminal) return;

            terminal.classList.add('scroll-active');
            activeTerminalId = sessionId;

            // Update sidebar to highlight the activated session
            if (typeof sidebarActiveSessionId !== 'undefined') {
                sidebarActiveSessionId = sessionId;
                updateSidebarActiveState();
                const sidebarItem = document.querySelector('.sidebar .session-item[data-session-id="' + sessionId + '"]');
                if (sidebarItem) revealSidebarItem(sidebarItem);
            }

            // Render buffered scrollback now that scroll is active
            flushScrollback(sessionId);

            const sessionData = sessions.get(sessionId);
            if (sessionData) {
                if (sessionData.pinned) {
                    terminal.scrollTop = terminal.scrollHeight;
                } else {
                    terminal.scrollTop = sessionData.lastScrollTop || 0;
                }
                sessionData.lastScrollTop = terminal.scrollTop;
            }
        }

        function deactivateTerminalScroll(sessionId) {
            const terminal = document.getElementById('terminal-' + sessionId);
            if (!terminal) return;

            const sessionData = sessions.get(sessionId);
            if (sessionData) {
                sessionData.lastScrollTop = terminal.scrollTop;
            }

            terminal.classList.remove('scroll-active');
            if (activeTerminalId === sessionId) {
                activeTerminalId = null;
            }
        }

        // Deactivate terminal scroll when clicking outside
        document.addEventListener('click', (e) => {
            if (!activeTerminalId) return;

            if (e.target.closest('.terminal-frame, .terminal')) return;
            if (e.target.closest('.pin-btn')) return;
            // Fullscreen scrolling stays active while using its drawer and
            // composer, so a wheel gesture can still stop following output.
            if (e.target.closest('.session-fullscreen')) return;

            deactivateTerminalScroll(activeTerminalId);
        });

`;
