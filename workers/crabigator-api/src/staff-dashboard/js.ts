// Staff dashboard JavaScript
import { iconGift } from '../dashboard/icons';

export const staffDashboardJs = `
        // ============================================
        // Collapsible Sections
        // ============================================

        // Get collapsed sections from cookie
        function getCollapsedSections() {
            const cookie = document.cookie.split('; ').find(c => c.startsWith('collapsed_sections='));
            if (!cookie) return [];
            try {
                return JSON.parse(decodeURIComponent(cookie.split('=')[1]));
            } catch (e) {
                return [];
            }
        }

        // Save collapsed sections to cookie
        function saveCollapsedSections(sections) {
            const expires = new Date(Date.now() + 365 * 24 * 60 * 60 * 1000).toUTCString();
            document.cookie = 'collapsed_sections=' + encodeURIComponent(JSON.stringify(sections)) + '; expires=' + expires + '; path=/';
        }

        // Toggle a section
        function toggleSection(name) {
            const section = document.getElementById('section-' + name);
            if (!section) return;

            const collapsed = getCollapsedSections();
            const isCollapsed = section.classList.contains('collapsed');

            if (isCollapsed) {
                section.classList.remove('collapsed');
                const idx = collapsed.indexOf(name);
                if (idx > -1) collapsed.splice(idx, 1);
            } else {
                section.classList.add('collapsed');
                if (!collapsed.includes(name)) collapsed.push(name);
            }

            saveCollapsedSections(collapsed);
        }

        // Initialize collapsed state from cookie
        function initCollapsedSections() {
            const collapsed = getCollapsedSections();
            collapsed.forEach(name => {
                const section = document.getElementById('section-' + name);
                if (section) section.classList.add('collapsed');
            });
        }

        // Initialize on load
        initCollapsedSections();

        // Chart instances
        let checksChart = null;
        let versionChart = null;

        // Current gift state
        let currentGiftId = null;
        let currentGiftEmail = null;

        // Show toast notification
        function showToast(message, type = 'success') {
            const toast = document.getElementById('toast');
            toast.textContent = message;
            toast.className = 'toast ' + type + ' visible';
            setTimeout(() => {
                toast.classList.remove('visible');
            }, 3000);
        }

        // Escape untrusted text before inserting into HTML
        function escapeHtml(value) {
            return String(value ?? '').replace(/[&<>"']/g, function(ch) {
                return ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[ch];
            });
        }

        // Format relative time
        function timeAgo(timestamp) {
            const now = Math.floor(Date.now() / 1000);
            const diff = now - timestamp;

            if (diff < 60) return 'just now';
            if (diff < 3600) return Math.floor(diff / 60) + 'm ago';
            if (diff < 86400) return Math.floor(diff / 3600) + 'h ago';
            return Math.floor(diff / 86400) + 'd ago';
        }

        // Format timezone offset
        function formatTimezone(offset) {
            if (offset === null) return '-';
            const hours = Math.floor(Math.abs(offset) / 60);
            const mins = Math.abs(offset) % 60;
            const sign = offset <= 0 ? '+' : '-';
            return 'UTC' + sign + hours + (mins ? ':' + mins.toString().padStart(2, '0') : '');
        }

        // Render telemetry table
        function renderTable(rows, stats) {
            const tbody = document.getElementById('telemetry-table');
            document.getElementById('table-count').textContent = rows.length + ' entries';

            // Update section summary (unique machines 24h / all time)
            document.getElementById('sum-machines-24h').textContent = (stats?.devices_24h || 0).toLocaleString();
            document.getElementById('sum-machines-all').textContent = (stats?.total_devices || 0).toLocaleString();
            if (rows.length > 0) {
                document.getElementById('sum-telemetry-last').textContent = timeAgo(rows[0].created_at);
            }

            if (rows.length === 0) {
                tbody.innerHTML = '<tr><td colspan="8" class="loading">No telemetry data yet</td></tr>';
                return;
            }

            tbody.innerHTML = rows.map(row => {
                const safeDeviceId = escapeHtml(row.device_id || '');
                const safeShortId = escapeHtml(String(row.device_id || '').substring(0, 8));
                const safeOsClass = String(row.os || '').replace(/[^a-zA-Z0-9_-]/g, '');
                return \`
                <tr>
                    <td class="device-id" title="\${safeDeviceId}">\${safeShortId}...</td>
                    <td>\${escapeHtml(row.machine_name || '-')}</td>
                    <td><span class="os-badge \${safeOsClass}">\${escapeHtml(row.os || '-')}</span></td>
                    <td class="os-version">\${escapeHtml(row.os_version || '-')}</td>
                    <td class="cli-version">\${escapeHtml(row.cli_version || '-')}</td>
                    <td><span class="version-badge">\${escapeHtml(row.app_version)}</span></td>
                    <td>\${escapeHtml(formatTimezone(row.timezone_offset))}</td>
                    <td class="time-ago">\${escapeHtml(timeAgo(row.created_at))}</td>
                </tr>
            \`;
            }).join('');
        }

        // Update stats
        function updateStats(stats) {
            document.getElementById('total-devices').textContent = stats.total_devices.toLocaleString();
            document.getElementById('checks-24h').textContent = stats.checks_24h.toLocaleString();
            document.getElementById('checks-7d').textContent = stats.checks_7d.toLocaleString();
            document.getElementById('latest-version').textContent = stats.top_version || '-';

            // Update section summary
            document.getElementById('sum-checks-24h').textContent = stats.checks_24h.toLocaleString();
            document.getElementById('sum-checks-all').textContent = stats.total_checks.toLocaleString();
            document.getElementById('sum-devices-all').textContent = stats.total_devices.toLocaleString();
            document.getElementById('sum-version').textContent = stats.top_version || '-';

            if (stats.new_devices_24h > 0) {
                document.getElementById('devices-change').textContent = '+' + stats.new_devices_24h + ' today';
                document.getElementById('devices-change').className = 'stat-change positive';
            }
        }

        // Update checks chart
        function updateChecksChart(data) {
            const ctx = document.getElementById('checks-chart').getContext('2d');

            if (checksChart) {
                checksChart.data.labels = data.labels;
                checksChart.data.datasets[0].data = data.values;
                checksChart.update();
            } else {
                checksChart = new Chart(ctx, {
                    type: 'line',
                    data: {
                        labels: data.labels,
                        datasets: [{
                            label: 'Update Checks',
                            data: data.values,
                            borderColor: '#58a6ff',
                            backgroundColor: 'rgba(88, 166, 255, 0.1)',
                            fill: true,
                            tension: 0.3
                        }]
                    },
                    options: {
                        responsive: true,
                        maintainAspectRatio: false,
                        plugins: {
                            legend: { display: false }
                        },
                        scales: {
                            x: {
                                grid: { color: '#30363d' },
                                ticks: { color: '#8b949e' }
                            },
                            y: {
                                beginAtZero: true,
                                grid: { color: '#30363d' },
                                ticks: { color: '#8b949e' }
                            }
                        }
                    }
                });
            }
        }

        // Update version chart
        function updateVersionChart(data) {
            const ctx = document.getElementById('version-chart').getContext('2d');

            if (versionChart) {
                versionChart.data.labels = data.labels;
                versionChart.data.datasets[0].data = data.values;
                versionChart.update();
            } else {
                versionChart = new Chart(ctx, {
                    type: 'doughnut',
                    data: {
                        labels: data.labels,
                        datasets: [{
                            data: data.values,
                            backgroundColor: [
                                '#58a6ff',
                                '#3fb950',
                                '#d29922',
                                '#f85149',
                                '#a371f7',
                                '#8b949e'
                            ]
                        }]
                    },
                    options: {
                        responsive: true,
                        maintainAspectRatio: false,
                        plugins: {
                            legend: {
                                position: 'right',
                                labels: { color: '#e6edf3' }
                            }
                        }
                    }
                });
            }
        }

        // Fetch and update data
        async function fetchData() {
            try {
                const response = await fetch('/api/staff/telemetry');
                if (!response.ok) throw new Error('Failed to fetch');
                const data = await response.json();

                renderTable(data.recent, data.stats);
                updateStats(data.stats);
                updateChecksChart(data.checks_by_day);
                updateVersionChart(data.version_distribution);

                document.getElementById('last-update').textContent =
                    '· Updated ' + new Date().toLocaleTimeString();
            } catch (err) {
                console.error('Fetch error:', err);
            }
        }

        async function fetchMcpLogs() {
            try {
                const response = await fetch('/api/staff/mcp-logs?limit=80');
                if (!response.ok) throw new Error('Failed to fetch MCP logs');
                const data = await response.json();
                renderMcpLogs(data.calls || []);
            } catch (err) {
                console.error('MCP log fetch error:', err);
            }
        }

        function renderMcpLogs(calls) {
            const tbody = document.getElementById('mcp-log-table');
            const count = document.getElementById('mcp-log-count');
            const sumCount = document.getElementById('sum-mcp-count');
            const sumSlow = document.getElementById('sum-mcp-slow');
            if (!tbody) return;
            if (count) count.textContent = String(calls.length);
            if (sumCount) sumCount.textContent = String(calls.length);
            const slowest = calls.reduce((max, call) => Math.max(max, call.ms || 0), 0);
            if (sumSlow) sumSlow.textContent = slowest ? slowest + 'ms' : '-';
            if (!calls.length) {
                tbody.innerHTML = '<tr><td colspan="8" class="loading">No MCP calls yet</td></tr>';
                return;
            }
            tbody.innerHTML = calls.map((call) => {
                const when = escapeHtml(new Date(call.ts).toLocaleTimeString());
                const label = escapeHtml(call.tool || call.resource || call.method || '');
                const session = escapeHtml(call.session_id ? String(call.session_id).slice(0, 8) : '');
                const group = escapeHtml(call.group_id ? String(call.group_id).slice(0, 8) : '');
                const spans = escapeHtml((call.spans || []).map((span) => span.name + ':' + span.ms + 'ms').join(', '));
                const rowClass = call.ok === false ? 'mcp-log-error' : (call.ms >= 1000 ? 'mcp-log-slow' : '');
                const error = escapeHtml(call.error ? String(call.error).slice(0, 120) : '');
                const method = escapeHtml((call.method || '') + (call.sse ? ' sse' : ''));
                const ms = escapeHtml(call.ms);
                return '<tr class="' + rowClass + '">'
                    + '<td>' + when + '</td>'
                    + '<td>' + ms + '</td>'
                    + '<td>' + method + '</td>'
                    + '<td>' + label + '</td>'
                    + '<td>' + session + '</td>'
                    + '<td>' + group + '</td>'
                    + '<td>' + spans + '</td>'
                    + '<td>' + error + '</td>'
                    + '</tr>';
            }).join('');
        }

        async function fetchSecurityBans() {
            try {
                const response = await fetch('/api/staff/security/bans');
                if (!response.ok) throw new Error('Failed to fetch security bans');
                const data = await response.json();
                renderSecurityBans(data);
            } catch (err) {
                console.error('Security bans fetch error:', err);
            }
        }

        function renderSecurityBans(data) {
            const tbody = document.getElementById('security-bans-table');
            const countEl = document.getElementById('security-ban-count');
            const sumBanned = document.getElementById('sum-banned-count');
            const sumFlagged = document.getElementById('sum-flagged-count');
            if (!tbody) return;
            const banned = Array.isArray(data?.banned) ? data.banned : [];
            const flagged = Array.isArray(data?.flagged) ? data.flagged : [];
            if (sumBanned) sumBanned.textContent = String(banned.length);
            if (sumFlagged) sumFlagged.textContent = String(flagged.length);
            if (countEl) countEl.textContent = banned.length + ' banned · ' + flagged.length + ' watching';

            const combined = [...banned, ...flagged];
            if (!combined.length) {
                tbody.innerHTML = '<tr><td colspan="8" class="loading">No banned or flagged clients</td></tr>';
                return;
            }
            tbody.innerHTML = combined.map((entry) => {
                const isBannedEntry = entry.banned_at != null;
                const statusBadge = isBannedEntry
                    ? '<span class="status-badge" style="background:rgba(248,81,73,0.18);color:#f85149;">Banned</span>'
                    : '<span class="status-badge pending">Watching</span>';
                const actionLabel = isBannedEntry ? 'Unban' : 'Reset';
                return '<tr>'
                    + '<td class="device-id" title="' + escapeHtml(entry.last_user_agent || '') + '">' + escapeHtml(entry.subject) + '</td>'
                    + '<td>' + statusBadge + '</td>'
                    + '<td>' + escapeHtml(entry.failed_attempts) + '</td>'
                    + '<td>' + escapeHtml(entry.last_reason || '-') + '</td>'
                    + '<td>' + escapeHtml(entry.last_path || '-') + '</td>'
                    + '<td>' + escapeHtml(entry.last_country || '-') + '</td>'
                    + '<td class="time-ago">' + escapeHtml(timeAgo(entry.last_failure_at)) + '</td>'
                    + '<td><button type="button" class="btn btn-secondary btn-small" data-unban-subject="' + escapeHtml(entry.subject) + '">' + actionLabel + '</button></td>'
                    + '</tr>';
            }).join('');
        }

        async function unbanSecuritySubject(subject) {
            try {
                const response = await fetch('/api/staff/security/unban', {
                    method: 'POST',
                    headers: { 'Content-Type': 'application/json' },
                    body: JSON.stringify({ subject })
                });
                if (!response.ok) throw new Error('Failed to unban');
                showToast('Cleared guard for ' + subject);
                fetchSecurityBans();
            } catch (err) {
                showToast(err.message || 'Unban failed', 'error');
            }
        }

        document.getElementById('security-bans-table')?.addEventListener('click', (event) => {
            const btn = event.target.closest('[data-unban-subject]');
            if (!btn) return;
            const subject = btn.getAttribute('data-unban-subject');
            if (subject) unbanSecuritySubject(subject);
        });

        // Initial load and auto-refresh every 5 seconds
        fetchData();
        fetchMcpLogs();
        fetchSecurityBans();
        setInterval(fetchData, 5000);
        setInterval(fetchMcpLogs, 5000);
        setInterval(fetchSecurityBans, 10000);

        // ============================================
        // Website Analytics
        // ============================================

        // Analytics chart instances
        let visitorsChart = null;
        let sourcesChart = null;
        let devicesChart = null;
        let browsersChart = null;
        let countriesChart = null;
        let npmChart = null;

        // Format time as "Xm" or "Xs"
        function formatTime(seconds) {
            if (!seconds || seconds === 0) return '-';
            if (seconds < 60) return seconds + 's';
            return Math.floor(seconds / 60) + 'm ' + (seconds % 60) + 's';
        }

        // Update analytics summary stats
        function updateAnalyticsStats(summary) {
            document.getElementById('analytics-visitors-24h').textContent = summary.visitors_24h.toLocaleString();
            document.getElementById('analytics-pageviews-24h').textContent = summary.pageviews_24h.toLocaleString();
            document.getElementById('analytics-avg-time').textContent = formatTime(summary.avg_time_on_page);
            document.getElementById('analytics-bounce-rate').textContent = summary.bounce_rate + '%';
            document.getElementById('analytics-scroll-depth').textContent = summary.avg_scroll_depth + '%';

            // Update section summary
            document.getElementById('sum-visitors-24h').textContent = summary.visitors_24h.toLocaleString();
            document.getElementById('sum-visitors-all').textContent = summary.visitors_all.toLocaleString();
            document.getElementById('sum-signups-all').textContent = summary.signups_all.toLocaleString();
        }

        // Update visitors chart (line)
        function updateVisitorsChart(data) {
            const ctx = document.getElementById('visitors-chart').getContext('2d');
            if (visitorsChart) {
                visitorsChart.data.labels = data.labels;
                visitorsChart.data.datasets[0].data = data.values;
                visitorsChart.update();
            } else {
                visitorsChart = new Chart(ctx, {
                    type: 'line',
                    data: {
                        labels: data.labels,
                        datasets: [{
                            label: 'Visitors',
                            data: data.values,
                            borderColor: '#58a6ff',
                            backgroundColor: 'rgba(88, 166, 255, 0.1)',
                            fill: true,
                            tension: 0.3
                        }]
                    },
                    options: {
                        responsive: true,
                        maintainAspectRatio: false,
                        plugins: { legend: { display: false } },
                        scales: {
                            x: { grid: { color: '#30363d' }, ticks: { color: '#8b949e' } },
                            y: { beginAtZero: true, grid: { color: '#30363d' }, ticks: { color: '#8b949e' } }
                        }
                    }
                });
            }
        }

        // Update referrer details table
        function updateReferrerTable(detail) {
            const tbody = document.getElementById('referrer-tbody');
            if (!tbody) return;

            const rows = [];
            for (const [category, domains] of Object.entries(detail)) {
                for (const { domain, visitors } of domains) {
                    rows.push({ category, domain: domain || '(direct)', visitors });
                }
            }

            // Sort by visitors descending
            rows.sort((a, b) => b.visitors - a.visitors);

            if (rows.length === 0) {
                tbody.innerHTML = '<tr><td colspan="3" style="text-align: center; color: #8b949e;">No data</td></tr>';
            } else {
                tbody.innerHTML = rows.map(r =>
                    '<tr><td>' + escapeHtml(r.category) + '</td><td>' + escapeHtml(r.domain) + '</td><td style="text-align: right;">' + escapeHtml(r.visitors) + '</td></tr>'
                ).join('');
            }

            const countEl = document.getElementById('referrer-count');
            if (countEl) countEl.textContent = rows.length + ' domains';
        }

        // Update traffic sources chart (doughnut)
        function updateSourcesChart(data) {
            const ctx = document.getElementById('sources-chart').getContext('2d');
            const colors = ['#58a6ff', '#a371f7', '#3fb950', '#d29922', '#f85149', '#8b949e'];
            if (sourcesChart) {
                sourcesChart.data.labels = data.labels;
                sourcesChart.data.datasets[0].data = data.values;
                sourcesChart.update();
            } else {
                sourcesChart = new Chart(ctx, {
                    type: 'doughnut',
                    data: {
                        labels: data.labels,
                        datasets: [{
                            data: data.values,
                            backgroundColor: colors,
                            borderWidth: 0
                        }]
                    },
                    options: {
                        responsive: true,
                        maintainAspectRatio: false,
                        plugins: {
                            legend: { position: 'right', labels: { color: '#8b949e', boxWidth: 12, padding: 8 } }
                        }
                    }
                });
            }
        }

        // Update devices chart (doughnut)
        function updateDevicesChart(data) {
            const ctx = document.getElementById('devices-chart').getContext('2d');
            const colors = ['#58a6ff', '#a371f7', '#3fb950'];
            if (devicesChart) {
                devicesChart.data.labels = data.labels;
                devicesChart.data.datasets[0].data = data.values;
                devicesChart.update();
            } else {
                devicesChart = new Chart(ctx, {
                    type: 'doughnut',
                    data: {
                        labels: data.labels,
                        datasets: [{ data: data.values, backgroundColor: colors, borderWidth: 0 }]
                    },
                    options: {
                        responsive: true,
                        maintainAspectRatio: false,
                        plugins: { legend: { position: 'bottom', labels: { color: '#8b949e', boxWidth: 10, padding: 6, font: { size: 10 } } } }
                    }
                });
            }
        }

        // Update browsers chart (doughnut)
        function updateBrowsersChart(data) {
            const ctx = document.getElementById('browsers-chart').getContext('2d');
            const colors = ['#58a6ff', '#a371f7', '#3fb950', '#d29922', '#f85149', '#8b949e'];
            if (browsersChart) {
                browsersChart.data.labels = data.labels;
                browsersChart.data.datasets[0].data = data.values;
                browsersChart.update();
            } else {
                browsersChart = new Chart(ctx, {
                    type: 'doughnut',
                    data: {
                        labels: data.labels,
                        datasets: [{ data: data.values, backgroundColor: colors, borderWidth: 0 }]
                    },
                    options: {
                        responsive: true,
                        maintainAspectRatio: false,
                        plugins: { legend: { position: 'bottom', labels: { color: '#8b949e', boxWidth: 10, padding: 6, font: { size: 10 } } } }
                    }
                });
            }
        }

        // Update countries chart (bar)
        function updateCountriesChart(data) {
            const ctx = document.getElementById('countries-chart').getContext('2d');
            if (countriesChart) {
                countriesChart.data.labels = data.labels;
                countriesChart.data.datasets[0].data = data.values;
                countriesChart.update();
            } else {
                countriesChart = new Chart(ctx, {
                    type: 'bar',
                    data: {
                        labels: data.labels,
                        datasets: [{
                            label: 'Visitors',
                            data: data.values,
                            backgroundColor: '#58a6ff',
                            borderRadius: 4
                        }]
                    },
                    options: {
                        responsive: true,
                        maintainAspectRatio: false,
                        indexAxis: 'y',
                        plugins: { legend: { display: false } },
                        scales: {
                            x: { beginAtZero: true, grid: { color: '#30363d' }, ticks: { color: '#8b949e' } },
                            y: { grid: { display: false }, ticks: { color: '#8b949e' } }
                        }
                    }
                });
            }
        }

        // Update NPM downloads chart (line)
        function updateNpmChart(data) {
            const ctx = document.getElementById('npm-chart').getContext('2d');
            if (npmChart) {
                npmChart.data.labels = data.labels;
                npmChart.data.datasets[0].data = data.values;
                npmChart.update();
            } else {
                npmChart = new Chart(ctx, {
                    type: 'line',
                    data: {
                        labels: data.labels,
                        datasets: [{
                            label: 'Downloads',
                            data: data.values,
                            borderColor: '#3fb950',
                            backgroundColor: 'rgba(63, 185, 80, 0.1)',
                            fill: true,
                            tension: 0.3
                        }]
                    },
                    options: {
                        responsive: true,
                        maintainAspectRatio: false,
                        plugins: { legend: { display: false } },
                        scales: {
                            x: { grid: { color: '#30363d' }, ticks: { color: '#8b949e' } },
                            y: { beginAtZero: true, grid: { color: '#30363d' }, ticks: { color: '#8b949e' } }
                        }
                    }
                });
            }
        }

        // Update conversion funnel
        function updateFunnel(funnel) {
            const visit = funnel.visit || 0;
            const install = funnel.install || 0;
            const session = funnel.session || 0;
            const subscriber = funnel.subscriber || 0;

            document.getElementById('funnel-visit-count').textContent = visit.toLocaleString();
            document.getElementById('funnel-install-count').textContent = install.toLocaleString();
            document.getElementById('funnel-session-count').textContent = session.toLocaleString();
            document.getElementById('funnel-subscriber-count').textContent = subscriber.toLocaleString();

            // Calculate and display rates
            if (visit > 0) {
                const installRate = Math.round((install / visit) * 100);
                document.getElementById('funnel-install-rate').textContent = installRate + '%';
                document.getElementById('funnel-install').style.width = Math.max(10, installRate) + '%';
            }
            if (install > 0) {
                const sessionRate = Math.round((session / install) * 100);
                document.getElementById('funnel-session-rate').textContent = sessionRate + '%';
                document.getElementById('funnel-session').style.width = Math.max(5, (session / visit) * 100) + '%';
            }
            if (session > 0) {
                const subRate = Math.round((subscriber / session) * 100);
                document.getElementById('funnel-subscriber-rate').textContent = subRate + '%';
                document.getElementById('funnel-subscriber').style.width = Math.max(3, (subscriber / visit) * 100) + '%';
            }
        }

        // Render email signups table
        function renderSignupsTable(signups) {
            const tbody = document.getElementById('signups-table');
            const countEl = document.getElementById('signups-count');
            countEl.textContent = signups.length + ' signup' + (signups.length !== 1 ? 's' : '');

            if (signups.length === 0) {
                tbody.innerHTML = '<tr><td colspan="5" class="text-muted" style="text-align: center; padding: 24px;">No email signups yet</td></tr>';
                return;
            }

            tbody.innerHTML = signups.map(s => {
                const source = s.utm_source || s.referrer_domain || 'Direct';
                const campaign = s.utm_campaign || '-';
                const promo = s.promo_code || '-';
                return \`
                    <tr>
                        <td>\${escapeHtml(s.email)}</td>
                        <td>\${escapeHtml(source)}</td>
                        <td>\${escapeHtml(campaign)}</td>
                        <td>\${escapeHtml(promo)}</td>
                        <td class="time-ago">\${escapeHtml(timeAgo(s.created_at))}</td>
                    </tr>
                \`;
            }).join('');
        }

        // Fetch and update analytics data
        async function fetchAnalytics() {
            try {
                const response = await fetch('/api/staff/analytics');
                if (!response.ok) throw new Error('Failed to fetch analytics');
                const data = await response.json();

                updateAnalyticsStats(data.summary);
                updateVisitorsChart(data.visitors_by_day);
                updateSourcesChart(data.traffic_sources);
                updateReferrerTable(data.traffic_sources_detail || {});
                updateDevicesChart(data.devices);
                updateBrowsersChart(data.browsers);
                updateCountriesChart(data.countries);
                updateNpmChart(data.npm_downloads);
                updateFunnel(data.funnel);
                renderSignupsTable(data.email_signups);

                document.getElementById('analytics-update').textContent =
                    'Updated ' + new Date().toLocaleTimeString();
            } catch (err) {
                console.error('Fetch analytics error:', err);
            }
        }

        // Initial load and auto-refresh every 30 seconds
        fetchAnalytics();
        setInterval(fetchAnalytics, 30000);

        // ============================================
        // Gift Management
        // ============================================

        // Fetch and render gifts
        async function fetchGifts() {
            try {
                const response = await fetch('/api/staff/gifts');
                if (!response.ok) throw new Error('Failed to fetch gifts');
                const data = await response.json();
                renderGiftsTable(data.gifts || []);
            } catch (err) {
                console.error('Fetch gifts error:', err);
            }
        }

        // Render gifts table
        function renderGiftsTable(gifts) {
            const tbody = document.getElementById('gifts-table');
            const countEl = document.getElementById('gifts-count');
            countEl.textContent = gifts.length + ' gift' + (gifts.length !== 1 ? 's' : '');

            // Update section summary
            const oneDayAgo = Math.floor(Date.now() / 1000) - 86400;
            const gifts24h = gifts.filter(g => g.created_at > oneDayAgo).length;
            const claimedAll = gifts.filter(g => g.status === 'claimed').length;
            document.getElementById('sum-gifts-24h').textContent = gifts24h.toString();
            document.getElementById('sum-gifts-all').textContent = gifts.length.toString();
            document.getElementById('sum-claimed-all').textContent = claimedAll.toString();

            if (gifts.length === 0) {
                tbody.innerHTML = '<tr><td colspan="9" class="empty-state"><span class="empty-icon">${iconGift}</span>No gifts created yet</td></tr>';
                return;
            }

            tbody.innerHTML = gifts.map(gift => {
                const statusClass = String(gift.status || '').replace(/[^a-zA-Z0-9_-]/g, '');
                const statusLabel = escapeHtml(String(gift.status || '').charAt(0).toUpperCase() + String(gift.status || '').slice(1));
                const safeEmail = escapeHtml(gift.recipient_email || '');
                const emailDisplay = gift.recipient_email
                    ? '<span class="email-truncate" title="' + safeEmail + '">' + safeEmail + '</span>'
                    : '<span class="text-muted">-</span>';

                return \`
                    <tr>
                        <td><span class="gift-code">\${escapeHtml(gift.id)}</span></td>
                        <td>\${emailDisplay}</td>
                        <td><span class="duration-badge">\${escapeHtml(gift.duration_type)}</span></td>
                        <td class="time-ago">\${escapeHtml(timeAgo(gift.created_at))}</td>
                        <td><span class="status-badge \${statusClass}">\${statusLabel}</span></td>
                        <td>\${escapeHtml(gift.session_count || '-')}</td>
                        <td>\${escapeHtml(gift.total_duration_formatted || '-')}</td>
                        <td>\${escapeHtml(gift.avg_duration_formatted || '-')}</td>
                        <td class="actions-cell">
                            <button class="btn btn-secondary btn-icon" data-copy-url="\${escapeHtml(gift.url)}" title="Copy URL">
                                <svg width="14" height="14" viewBox="0 0 16 16" fill="currentColor">
                                    <path d="M0 6.75C0 5.784.784 5 1.75 5h1.5a.75.75 0 010 1.5h-1.5a.25.25 0 00-.25.25v7.5c0 .138.112.25.25.25h7.5a.25.25 0 00.25-.25v-1.5a.75.75 0 011.5 0v1.5A1.75 1.75 0 019.25 16h-7.5A1.75 1.75 0 010 14.25v-7.5z"/>
                                    <path d="M5 1.75C5 .784 5.784 0 6.75 0h7.5C15.216 0 16 .784 16 1.75v7.5A1.75 1.75 0 0114.25 11h-7.5A1.75 1.75 0 015 9.25v-7.5zm1.75-.25a.25.25 0 00-.25.25v7.5c0 .138.112.25.25.25h7.5a.25.25 0 00.25-.25v-7.5a.25.25 0 00-.25-.25h-7.5z"/>
                                </svg>
                            </button>
                            \${gift.recipient_email && !gift.email_sent_at ? \`
                                <button class="btn btn-secondary btn-icon" data-send-gift="\${escapeHtml(gift.id)}" title="Send Email">
                                    <svg width="14" height="14" viewBox="0 0 16 16" fill="currentColor">
                                        <path d="M1.75 2h12.5c.966 0 1.75.784 1.75 1.75v8.5A1.75 1.75 0 0114.25 14H1.75A1.75 1.75 0 010 12.25v-8.5C0 2.784.784 2 1.75 2zM1.5 12.251c0 .138.112.25.25.25h12.5a.25.25 0 00.25-.25V5.809L8.38 9.397a.75.75 0 01-.76 0L1.5 5.809v6.442zm13-8.181v-.32a.25.25 0 00-.25-.25H1.75a.25.25 0 00-.25.25v.32L8 7.88l6.5-3.81z"/>
                                    </svg>
                                </button>
                            \` : ''}
                        </td>
                    </tr>
                \`;
            }).join('');
        }

        document.getElementById('gifts-table')?.addEventListener('click', (event) => {
            const copyBtn = event.target.closest('[data-copy-url]');
            if (copyBtn) {
                const url = copyBtn.getAttribute('data-copy-url');
                if (url) copyUrl(url);
                return;
            }
            const sendBtn = event.target.closest('[data-send-gift]');
            if (sendBtn) {
                const giftId = sendBtn.getAttribute('data-send-gift');
                if (giftId) sendEmail(giftId);
            }
        });

        // Create gift form handler
        document.getElementById('gift-form').addEventListener('submit', async (e) => {
            e.preventDefault();

            const btn = document.getElementById('create-gift-btn');
            btn.disabled = true;
            btn.innerHTML = '<svg width="16" height="16" viewBox="0 0 16 16" fill="currentColor" class="spin"><circle cx="8" cy="8" r="6" stroke="currentColor" stroke-width="2" fill="none" stroke-dasharray="30" stroke-linecap="round"/></svg> Creating...';

            const formData = new FormData(e.target);
            const data = {
                duration_type: formData.get('duration_type'),
                recipient_email: formData.get('recipient_email') || undefined
            };

            try {
                const response = await fetch('/api/staff/gifts', {
                    method: 'POST',
                    headers: { 'Content-Type': 'application/json' },
                    body: JSON.stringify(data)
                });

                if (!response.ok) {
                    const error = await response.json();
                    throw new Error(error.error || 'Failed to create gift');
                }

                const gift = await response.json();

                // Show result
                currentGiftId = gift.id;
                currentGiftEmail = data.recipient_email;

                document.getElementById('gift-url').textContent = gift.url;
                document.getElementById('gift-result').classList.add('visible');

                // Show send email button if email provided
                const sendBtn = document.getElementById('send-email-btn');
                sendBtn.style.display = data.recipient_email ? 'inline-flex' : 'none';

                // Clear form
                document.getElementById('email').value = '';

                // Refresh gifts table
                fetchGifts();

                showToast('Gift created successfully!');
            } catch (err) {
                showToast(err.message, 'error');
            } finally {
                btn.disabled = false;
                btn.innerHTML = '<svg width="16" height="16" viewBox="0 0 16 16" fill="currentColor"><path d="M8 4a.5.5 0 0 1 .5.5v3h3a.5.5 0 0 1 0 1h-3v3a.5.5 0 0 1-1 0v-3h-3a.5.5 0 0 1 0-1h3v-3A.5.5 0 0 1 8 4z"/></svg> Create Gift';
            }
        });

        // Copy gift URL from result panel
        function copyGiftUrl() {
            const url = document.getElementById('gift-url').textContent;
            copyUrl(url);
            document.getElementById('copy-success').classList.add('visible');
            setTimeout(() => {
                document.getElementById('copy-success').classList.remove('visible');
            }, 2000);
        }

        // Copy any URL
        function copyUrl(url) {
            navigator.clipboard.writeText(url).then(() => {
                showToast('URL copied to clipboard!');
            }).catch(() => {
                showToast('Failed to copy URL', 'error');
            });
        }

        // Send email for current gift
        async function sendGiftEmail() {
            if (!currentGiftId) return;
            await sendEmail(currentGiftId);
            document.getElementById('send-email-btn').style.display = 'none';
        }

        // Send email for a gift
        async function sendEmail(giftId) {
            try {
                const response = await fetch('/api/staff/gifts/' + giftId + '/send-email', {
                    method: 'POST'
                });

                if (!response.ok) {
                    const error = await response.json();
                    throw new Error(error.error || 'Failed to send email');
                }

                const result = await response.json();
                showToast('Email sent to ' + result.sent_to);
                fetchGifts();
            } catch (err) {
                showToast(err.message, 'error');
            }
        }

        // Initial gifts load and refresh
        fetchGifts();
        setInterval(fetchGifts, 5000);

        // ============================================
        // Session Analytics
        // ============================================

        // Percentile bar charts
        let saPromptsPctChart = null;
        let saToolsPctChart = null;
        let saTitlesPctChart = null;
        let saThinkingPerPromptChart = null;
        let saThinkingPctChart = null;
        let saPerPromptPctChart = null;
        let saDurationPctChart = null;
        let saInterPromptPctChart = null;
        // Percentile trend charts
        let saPromptsWeeklyChart = null;
        let saToolsWeeklyChart = null;
        let saTitlesWeeklyChart = null;
        let saThinkingPerPromptWeeklyChart = null;
        let saThinkingWeeklyChart = null;
        let saPerPromptWeeklyChart = null;
        let saDurationWeeklyChart = null;
        let saInterPromptWeeklyChart = null;
        // Other charts
        let saToolsChart = null;
        let saPlatformChart = null;
        let saModelChart = null;
        let saModeChart = null;
        let saReposChart = null;
        let saReposPerUserChart = null;
        let saToolsByUserChart = null;
        let saSessionsPerUserChart = null;
        let saCurrentRange = '30d';

        const saColors = ['#58a6ff', '#3fb950', '#d29922', '#f85149', '#a371f7', '#8b949e'];
        const saBaseOpts = {
            responsive: true,
            maintainAspectRatio: false,
            plugins: { legend: { display: false } },
            scales: {
                x: { grid: { color: '#30363d' }, ticks: { color: '#8b949e' } },
                y: { beginAtZero: true, grid: { color: '#30363d' }, ticks: { color: '#8b949e' } }
            }
        };
        const saHorizOpts = {
            ...saBaseOpts,
            indexAxis: 'y',
            scales: {
                x: { beginAtZero: true, grid: { color: '#30363d' }, ticks: { color: '#8b949e' } },
                y: { grid: { display: false }, ticks: { color: '#8b949e' } }
            }
        };
        const saDoughnutOpts = {
            responsive: true, maintainAspectRatio: false,
            plugins: { legend: { position: 'right', labels: { color: '#8b949e', boxWidth: 12, padding: 8 } } }
        };

        function saFormatSec(s) {
            if (!s || s === 0) return '-';
            if (s < 60) return s + 's';
            if (s < 3600) return Math.floor(s / 60) + 'm ' + (s % 60) + 's';
            return Math.floor(s / 3600) + 'h ' + Math.floor((s % 3600) / 60) + 'm';
        }

        function saUpdateOrCreate(existing, ctx, config) {
            if (existing) {
                existing.data = config.data;
                existing.update();
                return existing;
            }
            return new Chart(ctx, config);
        }

        function saPercentileColors() {
            return ['#58a6ff', '#58a6ff', '#d29922', '#f85149', '#f85149'];
        }

        const saPctTrendOpts = {
            responsive: true, maintainAspectRatio: false,
            interaction: { mode: 'index', intersect: false },
            plugins: {
                legend: { display: true, labels: { color: '#8b949e', boxWidth: 10, padding: 6, font: { size: 10 } } }
            },
            scales: {
                x: { grid: { color: '#30363d' }, ticks: { color: '#8b949e', maxRotation: 45 } },
                y: { beginAtZero: true, grid: { color: '#30363d' }, ticks: { color: '#8b949e' } }
            }
        };

        function saCreatePctTrend(existing, canvasId, pctData) {
            const ctx = document.getElementById(canvasId).getContext('2d');
            const config = {
                type: 'line',
                data: {
                    labels: pctData.labels,
                    datasets: [
                        { label: 'p50', data: pctData.p50, borderColor: '#3fb950', borderWidth: 2, tension: 0.3, pointRadius: 2, fill: false },
                        { label: 'p75', data: pctData.p75, borderColor: '#58a6ff', borderWidth: 1.5, tension: 0.3, pointRadius: 1, borderDash: [4, 2], fill: false },
                        { label: 'p90', data: pctData.p90, borderColor: '#d29922', borderWidth: 1.5, tension: 0.3, pointRadius: 1, borderDash: [4, 2], fill: false },
                        { label: 'p95', data: pctData.p95, borderColor: '#f85149', borderWidth: 1, tension: 0.3, pointRadius: 1, borderDash: [2, 2], fill: false },
                        { label: 'p99', data: pctData.p99, borderColor: '#a371f7', borderWidth: 1, tension: 0.3, pointRadius: 1, borderDash: [2, 2], fill: false },
                    ]
                },
                options: saPctTrendOpts
            };
            return saUpdateOrCreate(existing, ctx, config);
        }

        function updateSessionAnalytics(data) {
            // Overview stat cards
            const el = (id) => document.getElementById(id);
            el('sa-total-sessions').textContent = data.overview.total_sessions.toLocaleString();
            el('sa-active-users').textContent = data.overview.active_users.toLocaleString();
            el('sa-avg-session').textContent = saFormatSec(data.overview.avg_session_time);
            el('sa-avg-thinking').textContent = saFormatSec(data.overview.avg_thinking_time);

            // Section summary
            el('sum-sa-sessions').textContent = data.overview.total_sessions.toLocaleString();
            el('sum-sa-users').textContent = data.overview.active_users.toLocaleString();
            el('sum-sa-thinking').textContent = Math.round(data.overview.avg_thinking_time);

            // --- Percentile trend charts ---
            saPromptsWeeklyChart = saCreatePctTrend(saPromptsWeeklyChart, 'sa-prompts-weekly-chart', data.weekly_prompts_percentiles);
            saToolsWeeklyChart = saCreatePctTrend(saToolsWeeklyChart, 'sa-tools-weekly-chart', data.weekly_tools_percentiles);
            saTitlesWeeklyChart = saCreatePctTrend(saTitlesWeeklyChart, 'sa-titles-weekly-chart', data.weekly_titles_percentiles);
            saThinkingPerPromptWeeklyChart = saCreatePctTrend(saThinkingPerPromptWeeklyChart, 'sa-thinking-per-prompt-weekly-chart', data.weekly_thinking_per_prompt_percentiles);
            saThinkingWeeklyChart = saCreatePctTrend(saThinkingWeeklyChart, 'sa-thinking-weekly-chart', data.weekly_thinking_percentiles);
            saPerPromptWeeklyChart = saCreatePctTrend(saPerPromptWeeklyChart, 'sa-per-prompt-weekly-chart', data.weekly_per_prompt_thinking_percentiles);
            saDurationWeeklyChart = saCreatePctTrend(saDurationWeeklyChart, 'sa-duration-weekly-chart', data.weekly_duration_percentiles);
            saInterPromptWeeklyChart = saCreatePctTrend(saInterPromptWeeklyChart, 'sa-inter-prompt-weekly-chart', data.weekly_inter_prompt_gap_percentiles);

            // --- Titles per session percentiles (bar) ---
            const titlesPct = data.titles_per_session_percentiles;
            saTitlesPctChart = saUpdateOrCreate(saTitlesPctChart,
                el('sa-titles-pct-chart').getContext('2d'), {
                type: 'bar',
                data: {
                    labels: ['p50', 'p75', 'p90', 'p95', 'p99'],
                    datasets: [{
                        label: 'Titles',
                        data: [titlesPct.p50, titlesPct.p75, titlesPct.p90, titlesPct.p95, titlesPct.p99],
                        backgroundColor: saPercentileColors().map(c => c === '#58a6ff' ? '#d29922' : c),
                        borderRadius: 4
                    }]
                },
                options: saBaseOpts
            });

            // --- Prompts per session percentiles (bar) ---
            const pps = data.prompts_per_session_percentiles;
            saPromptsPctChart = saUpdateOrCreate(saPromptsPctChart,
                el('sa-prompts-pct-chart').getContext('2d'), {
                type: 'bar',
                data: {
                    labels: ['p50', 'p75', 'p90', 'p95', 'p99'],
                    datasets: [{
                        label: 'Prompts',
                        data: [pps.p50, pps.p75, pps.p90, pps.p95, pps.p99],
                        backgroundColor: saPercentileColors(),
                        borderRadius: 4
                    }]
                },
                options: saBaseOpts
            });

            // --- Tools per session percentiles (bar) ---
            const tps = data.tools_per_session_percentiles;
            saToolsPctChart = saUpdateOrCreate(saToolsPctChart,
                el('sa-tools-pct-chart').getContext('2d'), {
                type: 'bar',
                data: {
                    labels: ['p50', 'p75', 'p90', 'p95', 'p99'],
                    datasets: [{
                        label: 'Tool Calls',
                        data: [tps.p50, tps.p75, tps.p90, tps.p95, tps.p99],
                        backgroundColor: saPercentileColors().map(c => c === '#58a6ff' ? '#a371f7' : c),
                        borderRadius: 4
                    }]
                },
                options: saBaseOpts
            });

            // --- Thinking per prompt percentiles (bar) ---
            const tpp = data.thinking_per_prompt_percentiles;
            saThinkingPerPromptChart = saUpdateOrCreate(saThinkingPerPromptChart,
                el('sa-thinking-per-prompt-chart').getContext('2d'), {
                type: 'bar',
                data: {
                    labels: ['p50', 'p75', 'p90', 'p95', 'p99'],
                    datasets: [{
                        label: 'Thinking/Prompt (s)',
                        data: [tpp.p50, tpp.p75, tpp.p90, tpp.p95, tpp.p99],
                        backgroundColor: saPercentileColors().map(c => c === '#58a6ff' ? '#3fb950' : c),
                        borderRadius: 4
                    }]
                },
                options: saBaseOpts
            });

            // --- Thinking percentiles (bar) ---
            const tp = data.thinking_percentiles;
            saThinkingPctChart = saUpdateOrCreate(saThinkingPctChart,
                el('sa-thinking-pct-chart').getContext('2d'), {
                type: 'bar',
                data: {
                    labels: ['p50', 'p75', 'p90', 'p95', 'p99'],
                    datasets: [{
                        label: 'Thinking (s)',
                        data: [tp.p50, tp.p75, tp.p90, tp.p95, tp.p99],
                        backgroundColor: saPercentileColors(),
                        borderRadius: 4
                    }]
                },
                options: saBaseOpts
            });

            // --- Duration percentiles (bar) ---
            const dp = data.session_duration_percentiles;
            saDurationPctChart = saUpdateOrCreate(saDurationPctChart,
                el('sa-duration-pct-chart').getContext('2d'), {
                type: 'bar',
                data: {
                    labels: ['p50', 'p75', 'p90', 'p95', 'p99'],
                    datasets: [{
                        label: 'Duration (s)',
                        data: [dp.p50, dp.p75, dp.p90, dp.p95, dp.p99],
                        backgroundColor: saPercentileColors().map(c => c === '#58a6ff' ? '#3fb950' : c),
                        borderRadius: 4
                    }]
                },
                options: saBaseOpts
            });

            // --- Tool usage (horizontal bar) ---
            saToolsChart = saUpdateOrCreate(saToolsChart,
                el('sa-tools-chart').getContext('2d'), {
                type: 'bar',
                data: {
                    labels: data.tool_usage.labels,
                    datasets: [{
                        label: 'Uses',
                        data: data.tool_usage.values,
                        backgroundColor: '#a371f7',
                        borderRadius: 4
                    }]
                },
                options: saHorizOpts
            });

            // --- Platform usage (doughnut) ---
            saPlatformChart = saUpdateOrCreate(saPlatformChart,
                el('sa-platform-chart').getContext('2d'), {
                type: 'doughnut',
                data: {
                    labels: data.platform_usage.labels.map(p => p.charAt(0).toUpperCase() + p.slice(1)),
                    datasets: [{ data: data.platform_usage.values, backgroundColor: saColors, borderWidth: 0 }]
                },
                options: saDoughnutOpts
            });

            // --- Model usage (doughnut) ---
            saModelChart = saUpdateOrCreate(saModelChart,
                el('sa-model-chart').getContext('2d'), {
                type: 'doughnut',
                data: {
                    labels: data.model_usage.labels.map(m => m.replace('claude-', '').replace(/-\d{8}$/, '')),
                    datasets: [{ data: data.model_usage.values, backgroundColor: saColors, borderWidth: 0 }]
                },
                options: saDoughnutOpts
            });

            // --- Mode usage (doughnut) ---
            saModeChart = saUpdateOrCreate(saModeChart,
                el('sa-mode-chart').getContext('2d'), {
                type: 'doughnut',
                data: {
                    labels: data.mode_usage.labels,
                    datasets: [{ data: data.mode_usage.values, backgroundColor: saColors, borderWidth: 0 }]
                },
                options: saDoughnutOpts
            });

            // --- Top repos (horizontal bar) ---
            saReposChart = saUpdateOrCreate(saReposChart,
                el('sa-repos-chart').getContext('2d'), {
                type: 'bar',
                data: {
                    labels: data.top_repos.map(r => r.name),
                    datasets: [{
                        label: 'Sessions',
                        data: data.top_repos.map(r => r.count),
                        backgroundColor: '#58a6ff', borderRadius: 4
                    }]
                },
                options: saHorizOpts
            });

            // Repo long tail
            el('sa-repo-one').textContent = (data.repo_long_tail.one_session || 0).toLocaleString();
            el('sa-repo-mid').textContent = (data.repo_long_tail.two_to_five || 0).toLocaleString();
            el('sa-repo-many').textContent = (data.repo_long_tail.more_than_five || 0).toLocaleString();

            // --- Repos per user (bar) ---
            saReposPerUserChart = saUpdateOrCreate(saReposPerUserChart,
                el('sa-repos-per-user-chart').getContext('2d'), {
                type: 'bar',
                data: {
                    labels: data.repos_per_user.labels,
                    datasets: [{
                        label: 'Users',
                        data: data.repos_per_user.values,
                        backgroundColor: '#d29922', borderRadius: 4
                    }]
                },
                options: saBaseOpts
            });

            // --- Tools by user (stacked bar) ---
            const tbu = data.tools_by_user;
            const tbuDatasets = tbu.tools.map((tool, i) => ({
                label: tool,
                data: tbu.users.map(u => (tbu.data[u] || {})[tool] || 0),
                backgroundColor: saColors[i % saColors.length],
                borderRadius: 2
            }));
            saToolsByUserChart = saUpdateOrCreate(saToolsByUserChart,
                el('sa-tools-by-user-chart').getContext('2d'), {
                type: 'bar',
                data: { labels: tbu.users, datasets: tbuDatasets },
                options: {
                    responsive: true, maintainAspectRatio: false,
                    plugins: { legend: { display: true, labels: { color: '#8b949e', boxWidth: 10 } } },
                    scales: {
                        x: { stacked: true, grid: { color: '#30363d' }, ticks: { color: '#8b949e' } },
                        y: { stacked: true, beginAtZero: true, grid: { color: '#30363d' }, ticks: { color: '#8b949e' } }
                    }
                }
            });

            // --- Sessions per user (histogram) ---
            saSessionsPerUserChart = saUpdateOrCreate(saSessionsPerUserChart,
                el('sa-sessions-per-user-chart').getContext('2d'), {
                type: 'bar',
                data: {
                    labels: data.sessions_per_user.labels,
                    datasets: [{
                        label: 'Users',
                        data: data.sessions_per_user.values,
                        backgroundColor: '#3fb950', borderRadius: 4
                    }]
                },
                options: saBaseOpts
            });

            // --- Per-prompt thinking percentiles (bar) ---
            const pp = data.per_prompt_thinking_percentiles;
            saPerPromptPctChart = saUpdateOrCreate(saPerPromptPctChart,
                el('sa-per-prompt-pct-chart').getContext('2d'), {
                type: 'bar',
                data: {
                    labels: ['p50', 'p75', 'p90', 'p95', 'p99'],
                    datasets: [{
                        label: 'Per-Prompt Thinking (s)',
                        data: [pp.p50, pp.p75, pp.p90, pp.p95, pp.p99],
                        backgroundColor: saPercentileColors(),
                        borderRadius: 4
                    }]
                },
                options: saBaseOpts
            });

            // --- Inter-prompt gap percentiles (bar) ---
            const ig = data.inter_prompt_gap_percentiles;
            saInterPromptPctChart = saUpdateOrCreate(saInterPromptPctChart,
                el('sa-inter-prompt-pct-chart').getContext('2d'), {
                type: 'bar',
                data: {
                    labels: ['p50', 'p75', 'p90', 'p95', 'p99'],
                    datasets: [{
                        label: 'Inter-Prompt Gap (s)',
                        data: [ig.p50, ig.p75, ig.p90, ig.p95, ig.p99],
                        backgroundColor: saPercentileColors().map(c => c === '#58a6ff' ? '#a371f7' : c),
                        borderRadius: 4
                    }]
                },
                options: saBaseOpts
            });
        }

        async function fetchSessionAnalytics() {
            try {
                const response = await fetch('/api/staff/session-analytics?range=' + saCurrentRange);
                if (!response.ok) throw new Error('Failed to fetch');
                const data = await response.json();
                updateSessionAnalytics(data);
            } catch (err) {
                console.error('Session analytics error:', err);
            }
        }

        // Time range pill click handler
        document.querySelectorAll('.sa-range-pill').forEach(pill => {
            pill.addEventListener('click', function() {
                document.querySelectorAll('.sa-range-pill').forEach(p => p.classList.remove('active'));
                this.classList.add('active');
                saCurrentRange = this.dataset.range;
                // Destroy existing charts so they get recreated with new data
                [saPromptsPctChart, saToolsPctChart, saTitlesPctChart,
                 saThinkingPerPromptChart, saThinkingPctChart, saPerPromptPctChart,
                 saDurationPctChart, saInterPromptPctChart,
                 saPromptsWeeklyChart, saToolsWeeklyChart, saTitlesWeeklyChart,
                 saThinkingPerPromptWeeklyChart, saThinkingWeeklyChart, saPerPromptWeeklyChart,
                 saDurationWeeklyChart, saInterPromptWeeklyChart,
                 saToolsChart, saPlatformChart, saModelChart, saModeChart,
                 saReposChart, saReposPerUserChart, saToolsByUserChart, saSessionsPerUserChart
                ].forEach(c => { if (c) c.destroy(); });
                saPromptsPctChart = saToolsPctChart = saTitlesPctChart = null;
                saThinkingPerPromptChart = saThinkingPctChart = saPerPromptPctChart = null;
                saDurationPctChart = saInterPromptPctChart = null;
                saPromptsWeeklyChart = saToolsWeeklyChart = saTitlesWeeklyChart = null;
                saThinkingPerPromptWeeklyChart = saThinkingWeeklyChart = saPerPromptWeeklyChart = null;
                saDurationWeeklyChart = saInterPromptWeeklyChart = null;
                saToolsChart = saPlatformChart = saModelChart = saModeChart = null;
                saReposChart = saReposPerUserChart = saToolsByUserChart = saSessionsPerUserChart = null;
                fetchSessionAnalytics();
            });
        });

        // Initial load + auto-refresh every 60s
        fetchSessionAnalytics();
        setInterval(fetchSessionAnalytics, 60000);
`;
