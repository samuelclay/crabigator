// Dashboard JavaScript - format
export const sessionFormatJs = `
        function formatElapsed(timestamp) {
            if (!timestamp) return '';
            const now = Date.now() / 1000;
            const secs = Math.floor(now - timestamp);
            if (secs < 60) return 'just now';
            const mins = Math.floor(secs / 60);
            if (mins < 60) return mins + 'm ago';
            const hours = Math.floor(mins / 60);
            if (hours < 24) return hours + 'h ago';
            const days = Math.floor(hours / 24);
            return days + 'd ago';
        }

        function updateRecencyElement(element, timestamp) {
            if (!element) return;
            if (!timestamp) {
                element.textContent = '';
                element.removeAttribute('data-recency-timestamp');
                return;
            }
            element.dataset.recencyTimestamp = String(timestamp);
            element.textContent = formatElapsed(timestamp);
        }

        function refreshRecencyLabels() {
            document.querySelectorAll('[data-recency-timestamp]').forEach(element => {
                const timestamp = Number(element.dataset.recencyTimestamp);
                if (timestamp) element.textContent = formatElapsed(timestamp);
            });
            sessions.forEach((_data, id) => fitSummaryAges(id));
        }

        setInterval(refreshRecencyLabels, 30000);

        function formatShortDate(timestamp) {
            if (!timestamp) return '';
            const date = new Date(timestamp * 1000);
            const months = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
            const month = months[date.getMonth()];
            const day = date.getDate();
            let hours = date.getHours();
            const mins = date.getMinutes().toString().padStart(2, '0');
            const ampm = hours >= 12 ? 'PM' : 'AM';
            hours = hours % 12 || 12;
            return month + ' ' + day + ', ' + hours + ':' + mins + ' ' + ampm;
        }

        function formatStartedAt(timestamp) {
            if (!timestamp) return 'Unknown';
            return formatElapsed(timestamp) + ' · ' + formatShortDate(timestamp);
        }

        function formatTime(timestamp) {
            if (!timestamp) return '—';
            const date = new Date(timestamp * 1000);
            return date.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
        }

        function sessionStateLabel(state) {
            return state === 'waiting_on_tasks' ? 'Waiting on tasks' : state;
        }

        function isWorkingState(state) {
            return state === 'thinking' || state === 'waiting_on_tasks';
        }

        function formatStateIndicator(state) {
            switch (state) {
                case 'ready': return '<span style="color:#8b949e">○ Ready</span>';
                case 'waiting_on_tasks': return '<span class="task-layers">Waiting on tasks</span>';
                case 'thinking': return '<span class="thinking-spinner" style="color:#3fb950">⠋</span>';
                case 'permission': return '<span style="color:#d29922">» ? « Perm</span>';
                case 'question': return '<span style="color:#db6d28">» ? « Ask</span>';
                case 'complete': return '<span style="color:#bc8cff">✓ Complete</span>';
                case 'interrupted': return '<span style="color:#f85149">⊘ Interrupted</span>';
                default: return '<span style="color:#8b949e">○ ' + escapeHtml(state) + '</span>';
            }
        }

`;

export const formatJs = sessionFormatJs + `
        function formatModeIndicator(mode, sessionId) {
            const modeConfig = {
                'plan': { icon: '⏸', label: 'Plan', color: '#a371f7' },
                'auto_accept': { icon: '⏵⏵', label: 'Auto', color: '#3fb950' },
                'normal': { icon: '●', label: 'Normal', color: '#8b949e' }
            };
            const cfg = modeConfig[mode] || modeConfig['normal'];
            return '<span class="mode-indicator" onclick="switchMode(\\'' + sessionId + '\\')" style="cursor:pointer;padding:2px 6px;border-radius:4px;color:' + cfg.color + '" title="Click to switch mode (Shift+Tab)">' + cfg.icon + ' ' + cfg.label + '</span>';
        }

        async function switchMode(sessionId) {
            try {
                const resp = await fetch(API_BASE + '/sessions/' + sessionId + '/key', {
                    method: 'POST',
                    headers: getAuthHeaders(),
                    body: JSON.stringify({ key: 'shift_tab' })
                });

                if (handleAuthFailure(resp)) return;
                if (!resp.ok) {
                    const err = await resp.json();
                    console.error('Mode switch failed:', err);
                }
            } catch (err) {
                console.error('Failed to switch mode:', err);
            }
        }

`;
