package com.crabigator.app

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.update
import okhttp3.*
import org.json.JSONObject

enum class RosterStatus { Loading, Ready, Failed }
data class SessionLaunch(val computer: String = "", val computerName: String = "", val path: String = "", val platform: String = "codex", val busy: Boolean = false, val message: String = "", val failed: Boolean = false)
enum class ToplineUndoKind { Handled, Done, RestoredFromDone }
data class ToplineUndo(
    val sessionId: String,
    val text: String,
    val kind: ToplineUndoKind = ToplineUndoKind.Handled,
) {
    val message: String get() = when (kind) {
        ToplineUndoKind.Handled -> "Marked as handled"
        ToplineUndoKind.Done -> "Moved to Done"
        ToplineUndoKind.RestoredFromDone -> "Moved back to Active"
    }
}

internal fun applyToplineHandledToList(sessions: List<Session>, sessionId: String, handled: Boolean): List<Session> =
    sessions.map { s ->
        if (s.id != sessionId || s.attention) s
        else s.topline?.let { tl ->
            s.copy(topline = tl.copy(needsYou = !handled, handled = handled, kind = if (handled) "done" else "ask"))
        } ?: s
    }

internal fun applyToplineDoneToList(
    sessions: List<Session>,
    sessionId: String,
    done: Boolean,
    now: Long = System.currentTimeMillis() / 1000L,
): List<Session> =
    sessions.map { s ->
        if (s.id != sessionId) s
        else if (done && (s.attention || s.state == "thinking")) s
        else {
            val tl = s.topline
            if (tl != null) {
                s.copy(topline = tl.copy(
                    done = done,
                    needsYou = if (done) false else tl.needsYou,
                    kind = if (done) "done" else tl.kind,
                ))
            } else if (done) {
                s.copy(topline = SessionTopline(
                    text = toplineDisplayText(s),
                    kind = "done",
                    needsYou = false,
                    handled = false,
                    done = true,
                    updatedAt = now,
                ))
            } else s
        }
    }

data class AppState(val paired: Boolean = false, val sessions: List<Session> = emptyList(), val prs: List<PullRequest> = emptyList(), val loading: Boolean = false, val rosterStatus: RosterStatus = RosterStatus.Loading, val error: String? = null, val selected: Session? = null, val screen: String = "", val history: String = "", val historyLoaded: Boolean = false, val screenLoaded: Boolean = false, val details: Map<String, JSONObject> = emptyMap(), val prompt: JSONObject? = null, val revision: Long? = null, val suggestion: String? = null, val connected: Boolean = false, val desktopStatusKnown: Boolean = false, val sending: Boolean = false, val pageDirection: Int = 1, val navigationId: Long = 0)

internal fun applySessionEvent(s: AppState, event: JSONObject): AppState = when (event.text("type")) {
    "screen" -> s.copy(screen = event.text("content"), screenLoaded = true)
    "scrollback_history" -> s.copy(history = event.text("content").takeLast(250000), historyLoaded = true)
    "scrollback" -> s.copy(history = (s.history + event.text("diff")).takeLast(250000), historyLoaded = true)
    "desktop_status" -> {
        val connected = event.optBoolean("connected")
        s.copy(
            connected = connected,
            desktopStatusKnown = true,
            prompt = if (connected) s.prompt else null,
            suggestion = if (connected) s.suggestion else null,
        )
    }
    // The snapshot filters consumed revisions; socket replays do not.
    "prompt" -> s.copy(revision = null)
    "state" -> {
        val nextState = event.text("state")
        s.copy(
            selected = s.selected?.copy(state = nextState),
            revision = null,
            prompt = if (nextState in listOf("question", "permission")) s.prompt else null,
            suggestion = if (nextState in listOf("ready", "complete")) s.suggestion else null,
        )
    }
    "stats" -> s.copy(
        details = s.details + ("stats" to event),
        suggestion = event.text("suggestion").trim().ifEmpty { null },
    )
    "git", "changes", "recap", "recap_history", "prs", "commit_history", "flow", "title_history", "topline_history" -> s.copy(details = s.details + (event.text("type") to event))
    else -> s
}
class SessionModel(app: Application) : AndroidViewModel(app) {
    val sessionLaunch = MutableStateFlow(SessionLaunch())
    fun startSession(source: Session, path: String, platform: String, request: suspend (String, JSONObject) -> Unit) {
        if (sessionLaunch.value.busy) return
        sessionLaunch.value = SessionLaunch(computer = source.computerKey, computerName = source.machineGroup, path = path, platform = platform, busy = true)
        viewModelScope.launch {
            try {
                request("/api/sessions/${source.id}/spawn", JSONObject().put("cwd", path).put("platform", platform))
                sessionLaunch.value = sessionLaunch.value.copy(busy = false, message = "Requested $platform in $path on ${source.machineGroup}. Waiting for it to connect.")
            } catch (e: Exception) {
                sessionLaunch.value = sessionLaunch.value.copy(busy = false, message = "$platform in $path on ${source.machineGroup}: ${e.message.orEmpty()} Check the desktop before trying again.", failed = true)
                if (e is CancellationException) throw e
            }
        }
    }

    private val preferenceStore = PreferenceStore(app)
    val preferences = MutableStateFlow(preferenceStore.load())
    private val navigationStore = NavigationStore(app)
    val navigation = MutableStateFlow(navigationStore.load())
    fun navigate(update: (NavigationState) -> NavigationState) { navigation.update(update); navigationStore.save(navigation.value) }
    fun style(update: (UiPreferences) -> UiPreferences) { preferences.update(update); preferenceStore.save(preferences.value) }
    val credentials = Credentials(app)
    val api = Api(credentials)
    val state = MutableStateFlow(AppState(paired = credentials.token.isNotEmpty()))
    val toplineUndo = MutableStateFlow<ToplineUndo?>(null)
    val drafts = MutableStateFlow<Map<String, String>>(emptyMap())
    private var undoJob: Job? = null
    fun setToplineHandled(session: Session, handled: Boolean) {
        if (handled && session.attention) return
        state.update { s ->
            s.copy(
                sessions = applyToplineHandledToList(s.sessions, session.id, handled),
                prs = s.prs.map { pr -> pr.copy(sessions = applyToplineHandledToList(pr.sessions, session.id, handled)) },
            )
        }
        if (handled) {
            showToplineUndo(session.id, toplineDisplayText(session), ToplineUndoKind.Handled)
        } else if (toplineUndo.value?.sessionId == session.id) {
            dismissToplineUndo()
        }
        viewModelScope.launch {
            try {
                api.call("/api/sessions/${session.id}/topline/handled", JSONObject().put("handled", handled))
            } catch (e: Exception) {
                if (e is CancellationException) throw e
                if (toplineUndo.value?.sessionId == session.id) dismissToplineUndo()
                failure(e)
                refresh()
            }
        }
    }
    fun setToplineDone(session: Session, done: Boolean, showUndo: Boolean = true) {
        if (done && (session.attention || session.state == "thinking")) return
        state.update { s ->
            s.copy(
                sessions = applyToplineDoneToList(s.sessions, session.id, done),
                prs = s.prs.map { pr -> pr.copy(sessions = applyToplineDoneToList(pr.sessions, session.id, done)) },
            )
        }
        if (showUndo) {
            showToplineUndo(
                session.id,
                toplineDisplayText(session),
                if (done) ToplineUndoKind.Done else ToplineUndoKind.RestoredFromDone,
            )
        } else if (toplineUndo.value?.sessionId == session.id) {
            dismissToplineUndo()
        }
        viewModelScope.launch {
            try {
                api.call("/api/sessions/${session.id}/topline/done", JSONObject().put("done", done))
            } catch (e: Exception) {
                if (e is CancellationException) throw e
                if (toplineUndo.value?.sessionId == session.id) dismissToplineUndo()
                failure(e)
                refresh()
            }
        }
    }
    fun undoToplineAction() {
        val undo = toplineUndo.value ?: return
        dismissToplineUndo()
        val session = state.value.sessions.find { it.id == undo.sessionId }
        when (undo.kind) {
            ToplineUndoKind.Handled -> {
                if (session != null) {
                    setToplineHandled(session, handled = false)
                } else {
                    viewModelScope.launch {
                        runCatching { api.call("/api/sessions/${undo.sessionId}/topline/handled", JSONObject().put("handled", false)) }
                        refresh()
                    }
                }
            }
            ToplineUndoKind.Done, ToplineUndoKind.RestoredFromDone -> {
                val revertDone = undo.kind == ToplineUndoKind.RestoredFromDone
                if (session != null) {
                    setToplineDone(session, done = revertDone, showUndo = false)
                } else {
                    viewModelScope.launch {
                        runCatching { api.call("/api/sessions/${undo.sessionId}/topline/done", JSONObject().put("done", revertDone)) }
                        refresh()
                    }
                }
            }
        }
    }
    private fun showToplineUndo(sessionId: String, text: String, kind: ToplineUndoKind) {
        undoJob?.cancel()
        toplineUndo.value = ToplineUndo(sessionId, text, kind)
        undoJob = viewModelScope.launch {
            delay(5500)
            if (toplineUndo.value?.sessionId == sessionId) toplineUndo.value = null
        }
    }
    fun dismissToplineUndo() {
        undoJob?.cancel(); undoJob = null
        toplineUndo.value = null
    }
    private var inputReported = false
    private fun reportInteraction(id: String) {
        if (!foreground || !state.value.paired) return
        viewModelScope.launch {
            try { api.call("/api/sessions/$id/viewer-active?interaction=1", JSONObject()) }
            catch (e: Exception) { if (e is CancellationException) throw e }
        }
    }
    fun setDraft(id: String, text: String) {
        if (!inputReported && state.value.selected?.id == id && drafts.value[id].orEmpty() != text) {
            inputReported = true
            reportInteraction(id)
        }
        drafts.update { if (text.isEmpty()) it - id else it + (id to text) }
    }
    fun clearSuggestion(expected: String? = null) {
        state.update { s -> if (expected == null || s.suggestion == expected) s.copy(suggestion = null) else s }
    }
    private var socket: WebSocket? = null
    private var listSocket: WebSocket? = null
    private var polling: Job? = null
    private var heartbeat: Job? = null
    private var reconnect: Job? = null
    private var listReconnect: Job? = null
    private var foreground = false
    private var pairing = false
    private var rosterEpoch = 0L
    private var selectionEpoch = 0L
    private var connectionEpoch = 0L
    private var listEpoch = 0L
    private var snapshotRequest = 0L
    private var restoreSelection = true
    fun start() {
        foreground = true
        if (!state.value.paired || polling?.isActive == true) return
        polling = viewModelScope.launch { while (isActive) { refresh(); delay(12000) } }
        state.value.selected?.let { connect(it.id) }
        connectSessionListStream()
        Notifications.register(getApplication(), api)
        Notifications.reconcile(getApplication())
    }
    private fun disconnectListStream() {
        listEpoch++
        listReconnect?.cancel(); listReconnect = null
        listSocket?.cancel(); listSocket = null
    }
    private fun connectSessionListStream() {
        disconnectListStream()
        if (!foreground || !state.value.paired) return
        val epoch = listEpoch
        listSocket = api.client.newWebSocket(api.request("/api/sessions/stream").build(), object : WebSocketListener() {
            override fun onMessage(webSocket: WebSocket, text: String) {
                viewModelScope.launch {
                    if (listSocket !== webSocket || listEpoch != epoch) return@launch
                    runCatching { JSONObject(text) }.onSuccess { event ->
                        val eventType = event.optString("type")
                        if (eventType == "topline_handled" || eventType == "topline_done") {
                            refresh()
                            return@onSuccess
                        }
                        if (eventType == "updated") {
                            val sess = event.optJSONObject("session")
                            val id = sess?.optString("id").orEmpty()
                            val nextState = sess?.optString("state").orEmpty()
                            if (id.isNotEmpty() && nextState in listOf("thinking", "question", "permission")
                                && state.value.sessions.any { it.id == id && it.topline?.done == true }
                            ) {
                                state.update { s ->
                                    s.copy(
                                        sessions = applyToplineDoneToList(s.sessions, id, done = false),
                                        prs = s.prs.map { pr -> pr.copy(sessions = applyToplineDoneToList(pr.sessions, id, done = false)) },
                                    )
                                }
                                refresh()
                            }
                        }
                        when (val action = notificationStreamAction(event)) {
                            NotificationStreamAction.ReconcileAll -> Notifications.reconcile(getApplication())
                            is NotificationStreamAction.RemoveResolved -> Notifications.removeResolved(getApplication(), action.id, action.revision)
                            is NotificationStreamAction.Remove -> Notifications.cancel(getApplication(), action.id)
                            is NotificationStreamAction.Reconcile -> Notifications.reconcile(getApplication(), action.id)
                            null -> Unit
                        }
                    }
                }
            }
            override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) { viewModelScope.launch { retryListStream(webSocket, epoch) } }
            override fun onClosed(webSocket: WebSocket, code: Int, reason: String) { viewModelScope.launch { retryListStream(webSocket, epoch) } }
        })
    }
    private fun retryListStream(ws: WebSocket, epoch: Long) {
        if (listSocket !== ws || listEpoch != epoch || !foreground || !state.value.paired) return
        listReconnect?.cancel()
        listReconnect = viewModelScope.launch {
            delay(3000)
            if (listEpoch == epoch && foreground && state.value.paired) connectSessionListStream()
        }
    }
    private fun disconnect() {
        connectionEpoch++; snapshotRequest++
        heartbeat?.cancel(); reconnect?.cancel(); socket?.cancel(); socket = null
        state.update { it.copy(connected = false, desktopStatusKnown = false, revision = null) }
    }
    fun stop() { foreground = false; rosterEpoch++; polling?.cancel(); polling = null; disconnect(); disconnectListStream() }
    fun pair(code: String, origin: String) = viewModelScope.launch {
        if (pairing) return@launch
        pairing = true
        state.update { it.copy(loading = true, error = null) }
        try {
            api.pair(code, origin)
            val resume = foreground
            selectionEpoch++
            stop()
            restoreSelection = false
            navigate { it.copy(selectedId = null) }
            state.value = AppState(paired = true)
            drafts.value = emptyMap()
            if (resume) start()
        } catch (e: Exception) { failure(e) }
        finally { pairing = false; state.update { it.copy(loading = false) } }
    }
    fun retryRoster() = viewModelScope.launch {
        if (foreground && state.value.paired) refresh()
    }
    fun refreshTopline() = viewModelScope.launch {
        if (foreground && state.value.paired) refresh()
    }
    suspend fun refresh() {
        val epoch = rosterEpoch
        state.update { if (it.rosterStatus == RosterStatus.Ready) it else it.copy(rosterStatus = RosterStatus.Loading, error = null) }
        try {
            val path = if (navigation.value.topline) "/api/prs/board?topline=1" else "/api/prs/board"
            val data = api.call(path)
            if (epoch != rosterEpoch) return
            val prs = data.array("prs").map(PullRequest::parse)
            val sessions = (data.array("sessions").map(Session::parse) + prs.flatMap { it.sessions }).distinctBy { it.id }
            state.update { it.copy(prs = prs, sessions = sessions, rosterStatus = RosterStatus.Ready, error = null) }
            Notifications.reconcileFromBoard(getApplication(), sessions)
            if (restoreSelection) {
                restoreSelection = false
                navigation.value.selectedId?.let { id ->
                    val session = sessions.find { it.id == id }
                    if (session != null) select(session, restoring = true)
                    else navigate { it.copy(selectedId = null, expanded = true) }
                }
            }
        } catch (e: Exception) {
            if (e is CancellationException) throw e
            if (epoch != rosterEpoch) return
            state.update { it.copy(rosterStatus = if (it.rosterStatus == RosterStatus.Ready) RosterStatus.Ready else RosterStatus.Failed,
                error = e.message ?: "Could not connect. Try again.") }
        }
    }
    fun select(session: Session, direction: Int = 1, restoring: Boolean = false) {
        restoreSelection = false
        if (!restoring) reportInteraction(session.id)
        inputReported = false
        if (!restoring) navigate { it.copy(selectedId = session.id, expanded = false) }
        if (state.value.selected?.id == session.id) {
            state.update { it.copy(navigationId = it.navigationId + 1) }
            return
        }
        selectionEpoch++
        state.update { it.copy(selected = session, navigationId = it.navigationId + 1, pageDirection = direction, screen = "", history = "", historyLoaded = false, screenLoaded = false, details = emptyMap(), prompt = null, revision = null, suggestion = null, connected = false, sending = false, error = null) }
        if (foreground) connect(session.id)
    }
    fun open(id: String) = viewModelScope.launch {
        if (!state.value.paired) return@launch
        navigate { it.copy(conductor = false) }
        restoreSelection = false
        val epoch = selectionEpoch
        refresh()
        if (epoch != selectionEpoch || !foreground) return@launch
        state.value.sessions.find { it.id == id }?.let { select(it) }
    }
    fun close() {
        restoreSelection = false
        navigate { it.copy(selectedId = null, expanded = true) }
        selectionEpoch++; disconnect()
        state.update { it.copy(selected = null, prompt = null, suggestion = null, screen = "", history = "", sending = false) }
    }
    private fun connect(id: String) {
        disconnect()
        val epoch = connectionEpoch
        heartbeat = viewModelScope.launch {
            while (isActive && foreground && state.value.selected?.id == id) {
                try { api.call("/api/sessions/$id/viewer-active", JSONObject()) }
                catch (e: Exception) { if (e is CancellationException) throw e }
                delay(5000)
            }
        }
        socket = api.client.newWebSocket(api.request("/api/sessions/$id/events").build(), object : WebSocketListener() {
            override fun onOpen(webSocket: WebSocket, response: Response) { viewModelScope.launch {
                if (socket === webSocket && connectionEpoch == epoch) state.update { it.copy(error = null) }
            } }
            override fun onMessage(webSocket: WebSocket, text: String) { viewModelScope.launch {
                if (socket !== webSocket || connectionEpoch != epoch || state.value.selected?.id != id) return@launch
                runCatching { JSONObject(text) }.onSuccess { event ->
                    if (event.text("type") == "state" && event.text("state") == "complete") inputReported = false
                    state.update { s -> applySessionEvent(s, event) }
                    if (event.text("type") in listOf("prompt", "state", "desktop_status")) { refreshPrompt(id); Notifications.reconcile(getApplication(), id) }
                }
            } }
            override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) { viewModelScope.launch { retry(webSocket, id) } }
            override fun onClosed(webSocket: WebSocket, code: Int, reason: String) { viewModelScope.launch { retry(webSocket, id) } }
        })
        viewModelScope.launch { refreshPrompt(id) }
    }
    fun reconnectSession() {
        if (foreground) state.value.selected?.let { connect(it.id) }
    }
    private fun retry(ws: WebSocket, id: String) {
        if (socket !== ws || !foreground || state.value.selected?.id != id) return
        state.update { it.copy(connected = false, desktopStatusKnown = false) }
        reconnect?.cancel()
        reconnect = viewModelScope.launch { delay(3000); if (foreground && state.value.selected?.id == id) connect(id) }
    }
    private suspend fun refreshPrompt(id: String) {
        if (state.value.selected?.id != id) return
        val requestId = ++snapshotRequest
        val epoch = connectionEpoch
        try { val snap = api.snapshot(id); if (state.value.selected?.id == id && requestId == snapshotRequest && connectionEpoch == epoch) state.update {
            it.copy(prompt = if (snap.optBoolean("desktop_connected")) snap.optJSONObject("prompt") else null, revision = snap.optLong("prompt_revision"), connected = snap.optBoolean("desktop_connected"), desktopStatusKnown = true)
        } }
        catch (e: Exception) { if (e is CancellationException) throw e /* Older servers still stream their prompt over WebSocket. */ }
    }
    fun send(route: String, body: JSONObject, guarded: Boolean = false, expectedRevision: Long? = null, onSent: () -> Unit = {}) = viewModelScope.launch {
        val s = state.value
        val id = s.selected?.id ?: return@launch
        val epoch = selectionEpoch
        if (s.sending || !s.connected) return@launch
        if (guarded && (expectedRevision == null || expectedRevision != s.revision)) {
            failure(Exception("This question changed. Please review it again."))
            refreshPrompt(id)
            return@launch
        }
        snapshotRequest++
        state.update { it.copy(sending = true, error = null) }
        try {
            api.action(id, route, body, if (guarded) expectedRevision else null)
            onSent()
            if (guarded) Notifications.answered(getApplication(), id, api)
            if (selectionEpoch == epoch) refreshPrompt(id)
        } catch (e: Exception) {
            if (e is CancellationException) throw e
            if (selectionEpoch == epoch) {
                if (e is ApiException && e.status == 409) refreshPrompt(id)
                failure(e)
            }
        } finally {
            if (selectionEpoch == epoch) state.update { it.copy(sending = false) }
        }
    }
    fun unpair() = viewModelScope.launch {
        try {
            api.call("/api/account/logout", JSONObject())
            stop(); credentials.clear()
            restoreSelection = false
            navigate { it.copy(selectedId = null) }
            androidx.core.app.NotificationManagerCompat.from(getApplication()).cancelAll()
            state.value = AppState()
            drafts.value = emptyMap()
        } catch (e: Exception) { failure(e) }
    }
    fun dismissError() { state.update { it.copy(error = null) } }
    private fun failure(e: Exception) { if (e is CancellationException) throw e; state.update { it.copy(error = e.message ?: "Could not connect. Try again.") } }
    override fun onCleared() { stop() }
}
