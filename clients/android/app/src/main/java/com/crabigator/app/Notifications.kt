package com.crabigator.app

import android.app.*
import android.content.*
import android.view.View
import android.widget.RemoteViews
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.app.RemoteInput
import androidx.work.*
import com.google.firebase.FirebaseApp
import com.google.firebase.messaging.FirebaseMessaging
import com.google.firebase.messaging.FirebaseMessagingService
import com.google.firebase.messaging.RemoteMessage
import kotlinx.coroutines.*
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import java.util.concurrent.ConcurrentHashMap
import org.json.JSONObject
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException

internal sealed class NotificationStreamAction {
    object ReconcileAll : NotificationStreamAction()
    data class RemoveResolved(val id: String, val revision: Long) : NotificationStreamAction()
    data class Remove(val id: String) : NotificationStreamAction()
    data class Reconcile(val id: String) : NotificationStreamAction()
}

internal fun notificationStreamAction(event: JSONObject): NotificationStreamAction? {
    val type = event.text("type")
    if (type == "connected") return NotificationStreamAction.ReconcileAll
    val session = event.optJSONObject("session") ?: return null
    val id = session.text("id")
    if (id.isEmpty()) return null
    return when (type) {
        "attention_cleared" -> {
            val revision = if (session.has("resolved_revision") && !session.isNull("resolved_revision")) {
                session.optLong("resolved_revision", -1L)
            } else -1L
            if (revision >= 0L) NotificationStreamAction.RemoveResolved(id, revision)
            else NotificationStreamAction.Reconcile(id)
        }
        "prompt_updated", "question" -> NotificationStreamAction.Reconcile(id)
        "deleted" -> NotificationStreamAction.Remove(id)
        "updated" -> {
            if (session.has("is_active") && !session.optBoolean("is_active", true)) {
                NotificationStreamAction.Remove(id)
            } else if (session.has("ended_at") && !session.isNull("ended_at")) {
                NotificationStreamAction.Remove(id)
            } else {
                val state = session.text("state")
                if (state.isEmpty()) null else NotificationStreamAction.Reconcile(id)
            }
        }
        else -> null
    }
}

internal fun shouldCancelResolvedNotification(shownRevision: Long?, resolvedRevision: Long): Boolean {
    if (resolvedRevision < 0L) return false
    return shownRevision == null || shownRevision < 0L || shownRevision <= resolvedRevision
}

class CrabigatorApplication : Application() {
    override fun onCreate() { super.onCreate(); Notifications.channel(this) }
}
object Notifications {
    const val CHANNEL = "questions"
    fun channel(context: Context) { context.getSystemService(NotificationManager::class.java).createNotificationChannel(NotificationChannel(CHANNEL, "Questions and permissions", NotificationManager.IMPORTANCE_HIGH).apply { description = "Answer your Crabigator sessions"; lockscreenVisibility = Notification.VISIBILITY_PRIVATE }) }
    private fun preferences(context: Context) = context.getSharedPreferences("notifications", Context.MODE_PRIVATE)
    fun soundEnabled(context: Context): Boolean = preferences(context).getBoolean("sound", false)
    fun questionSoundEnabled(context: Context): Boolean {
        val prefs = preferences(context)
        return prefs.getBoolean("questionSound", prefs.getBoolean("sound", true))
    }
    fun setQuestionSound(context: Context, enabled: Boolean) { preferences(context).edit().putBoolean("questionSound", enabled).apply() }
    fun setSoundEnabled(context: Context, enabled: Boolean) { preferences(context).edit().putBoolean("questionSound", questionSoundEnabled(context)).putBoolean("sound", enabled).apply() }
    private fun builder(context: Context, sound: Boolean = soundEnabled(context)) = NotificationCompat.Builder(context, CHANNEL).setSilent(!sound)

    fun register(context: Context, api: Api) {
        if (FirebaseApp.getApps(context).isEmpty() || api.credentials.token.isBlank()) return
        val request = OneTimeWorkRequestBuilder<PushRegistrationWorker>()
            .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build())
            .build()
        WorkManager.getInstance(context).enqueueUniqueWork("push-registration", ExistingWorkPolicy.KEEP, request)
    }
    fun status(context: Context): String = when {
        FirebaseApp.getApps(context).isEmpty() -> "Push not configured"
        !NotificationManagerCompat.from(context).areNotificationsEnabled() -> "Notifications off"
        context.getSystemService(NotificationManager::class.java).getNotificationChannel(CHANNEL)?.importance == NotificationManager.IMPORTANCE_NONE -> "Notifications off"
        else -> "Notifications on"
    }

    fun reconcile(context: Context, id: String? = null) {
        val request = OneTimeWorkRequestBuilder<NotificationWorker>().setInputData(workDataOf("session_id" to id)).setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build()).setExpedited(OutOfQuotaPolicy.RUN_AS_NON_EXPEDITED_WORK_REQUEST).build()
        WorkManager.getInstance(context).enqueueUniqueWork("notification-${id ?: "all"}", ExistingWorkPolicy.APPEND_OR_REPLACE, request)
    }
    private val locks = ConcurrentHashMap<String, Mutex>()
    suspend fun sync(context: Context, id: String, api: Api) = locks.getOrPut(id) { Mutex() }.withLock {
        syncLocked(context, id, api)
    }
    suspend fun answered(context: Context, id: String, api: Api) = locks.getOrPut(id) { Mutex() }.withLock {
        cancel(context, id)
        try { syncLocked(context, id, api) }
        catch (e: Exception) {
            if (e is CancellationException) throw e
            reconcile(context, id)
        }
    }
    private suspend fun syncLocked(context: Context, id: String, api: Api) {
        val snap = try { api.snapshot(id) } catch (e: ApiException) { if (e.status in listOf(401, 403, 404)) { cancel(context, id); return }; throw e }
        if (BuildConfig.DEBUG) android.util.Log.d("CrabigatorPush", "session=$id pending=${snap.optBoolean("attention_pending")} revision=${snap.optLong("prompt_revision")} structured=${snap.optJSONObject("prompt") != null}")
        if (!snap.optBoolean("attention_pending", snap.optJSONObject("prompt") != null) || !snap.optBoolean("desktop_connected")) { cancel(context, id); return }
        val prompt = snap.optJSONObject("prompt") ?: JSONObject().put("prompt_type", "text").put("state", snap.text("state"))
        show(context, id, snap.text("title", "Crabigator"), prompt, snap.optLong("prompt_revision"),
            snap.text("notification_id"), snap.text("state") == "question" || prompt.text("prompt_type") == "question")
    }
    fun cancel(context: Context, id: String) { NotificationManagerCompat.from(context).cancel(id, 1) }

    /** Synchronously clears a delivered notification when its revision is at or below
     * `resolvedRevision` (or has no revision, e.g. a fallback error banner). */
    fun removeResolved(context: Context, id: String, resolvedRevision: Long): Boolean {
        if (resolvedRevision < 0L) return false
        val active = context.getSystemService(NotificationManager::class.java).activeNotifications
            .firstOrNull { it.tag == id && it.id == 1 } ?: return false
        val shown = active.notification.extras?.takeIf { it.containsKey("revision") }?.getLong("revision", -1L)
        if (!shouldCancelResolvedNotification(shown, resolvedRevision)) return false
        cancel(context, id)
        return true
    }

    /** Reconciles active notifications against a freshly fetched board without extra
     * network requests for sessions that are clearly no longer waiting. */
    fun reconcileFromBoard(context: Context, sessions: List<Session>) {
        val activeTags = context.getSystemService(NotificationManager::class.java).activeNotifications
            .mapNotNull { it.tag }.distinct()
        if (activeTags.isEmpty()) return
        val byId = sessions.associateBy { it.id }
        for (tag in activeTags) {
            val session = byId[tag]
            if (session != null && !session.attention) cancel(context, tag)
            else reconcile(context, tag)
        }
    }
    @Suppress("MissingPermission")
    fun show(context: Context, id: String, title: String, prompt: JSONObject, revision: Long,
             notificationId: String = "", question: Boolean = prompt.text("prompt_type") == "question" || prompt.text("state") == "question") {
        val manager = NotificationManagerCompat.from(context)
        if (!manager.areNotificationsEnabled()) return
        val open = PendingIntent.getActivity(context, id.hashCode(), Intent(context, MainActivity::class.java).putExtra("session_id", id).setData(android.net.Uri.parse("crabigator://session/$id")), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        // Question tool input repeats the choices already offered as actions.
        val details = if (prompt.text("prompt_type") == "question") "" else PromptActions.details(prompt)
        val text = listOf(PromptActions.title(prompt), details.take(2000) + if (details.length > 2000) "…" else "").filter { it.isNotBlank() }.joinToString("\n")
        val active = context.getSystemService(NotificationManager::class.java).activeNotifications.firstOrNull { it.tag == id && it.id == 1 }
        val previous = active?.notification?.extras
        val sameRequest = notificationId.isEmpty() || previous?.getString("notification_id") == notificationId
        val formerlySilentPermission = previous?.getBoolean("silent_permission") == true
        val sound = if (question) questionSoundEnabled(context) else soundEnabled(context)
        val subText = PromptActions.pageCounter(prompt)?.let { if (" of " in it) "Question $it" else it }
        val builder = builder(context, sound).setSmallIcon(R.drawable.ic_notification).setContentTitle(title).setSubText(subText).setContentText(text).setStyle(NotificationCompat.BigTextStyle().bigText(text)).setContentIntent(open).setOnlyAlertOnce(sameRequest && !(question && formerlySilentPermission)).setAutoCancel(false).setAllowSystemGeneratedContextualActions(false).setCategory(NotificationCompat.CATEGORY_MESSAGE).setVisibility(NotificationCompat.VISIBILITY_PRIVATE).setTimeoutAfter(3600000).setExtras(android.os.Bundle().apply { putString("session_id", id); putLong("revision", revision); putString("notification_id", notificationId); putBoolean("silent_permission", !question && !sound) })
        fun pending(action: String, option: Int = -1, mutable: Boolean = false): PendingIntent {
            val intent = Intent(context, ReplyReceiver::class.java).setAction(action).setData(android.net.Uri.parse("crabigator://reply/$id/$revision/$option")).putExtra("session_id", id).putExtra("revision", revision).putExtra("option", option)
            return PendingIntent.getBroadcast(context, 0, intent, PendingIntent.FLAG_UPDATE_CURRENT or if (mutable) PendingIntent.FLAG_MUTABLE else PendingIntent.FLAG_IMMUTABLE)
        }
        val q = PromptActions.question(prompt)
        val freeText = (q != null && !prompt.has("review") && q.optBoolean("allows_other", true)) || (prompt.text("prompt_type") == "text" && prompt.text("state") == "question")
        val options = PromptActions.options(prompt)
        if (details.isBlank() && options.isNotEmpty()) {
            val multi = q?.optBoolean("multi_select") == true && !prompt.has("review")
            val checked = prompt.optJSONArray("checked")
            val card = RemoteViews(context.packageName, R.layout.notification_prompt)
            card.setTextViewText(R.id.notification_question, text)
            card.removeAllViews(R.id.notification_choices)
            options.take(4).forEachIndexed { index, option ->
                val selected = (0 until (checked?.length() ?: 0)).any { checked!!.optInt(it) == index + 1 }
                val label = (if (multi) if (selected) "☑ " else "☐ " else "") + option.text("label")
                val description = option.text("description")
                val row = RemoteViews(context.packageName, R.layout.notification_choice)
                row.setTextViewText(R.id.notification_choice_label, label)
                row.setTextViewText(R.id.notification_choice_description, description)
                row.setViewVisibility(R.id.notification_choice_description, if (description.isBlank()) View.GONE else View.VISIBLE)
                row.setContentDescription(R.id.notification_choice, listOf(label, description).filter { it.isNotBlank() }.joinToString(". "))
                row.setOnClickPendingIntent(R.id.notification_choice, pending("choose", index))
                card.addView(R.id.notification_choices, row)
            }
            card.setOnClickPendingIntent(R.id.notification_open, open)
            if (options.size > 4) card.setTextViewText(R.id.notification_open, "${options.size - 4} more choices · Open session")
            if (multi) {
                card.setViewVisibility(R.id.notification_submit, View.VISIBLE)
                card.setOnClickPendingIntent(R.id.notification_submit, pending("submit"))
            }
            builder.setStyle(NotificationCompat.DecoratedCustomViewStyle()).setCustomBigContentView(card)
        }
        // Permission requests retain the full command above their native actions.
        if (details.isNotBlank() && details.length <= 2000) options.take(if (freeText) 2 else 3).forEachIndexed { i, option ->
            builder.addAction(NotificationCompat.Action.Builder(0, option.text("label"), pending("choose", i)).setAuthenticationRequired(true).build())
        }
        if (freeText) builder.addAction(NotificationCompat.Action.Builder(0, "Reply", pending("reply", mutable = true)).addRemoteInput(RemoteInput.Builder("answer").setLabel("Your answer").build()).setAllowGeneratedReplies(false).setAuthenticationRequired(true).build())
        manager.notify(id, 1, builder.build())
    }
    @Suppress("MissingPermission")
    fun failed(context: Context, id: String, message: String = "Open the session to try again.") {
        val open = PendingIntent.getActivity(context, id.hashCode(), Intent(context, MainActivity::class.java).putExtra("session_id", id), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        NotificationManagerCompat.from(context).notify(id, 1, builder(context).setSmallIcon(R.drawable.ic_notification).setContentTitle("Answer was not sent").setContentText(message).setContentIntent(open).setAutoCancel(true).build())
    }
}
class PushService : FirebaseMessagingService() {
    override fun onMessageReceived(message: RemoteMessage) {
        if (BuildConfig.DEBUG) android.util.Log.d("CrabigatorPush", "FCM message received")
        val id = message.data["session_id"]?.takeIf { it.matches(Regex("[A-Za-z0-9-]{1,100}")) } ?: return
        val resolved = message.data["resolved_revision"]?.toLongOrNull()
        if (resolved != null && resolved >= 0L) {
            // Cancel immediately without waiting on WorkManager or a network round-trip.
            Notifications.removeResolved(this, id, resolved)
            val others = getSystemService(NotificationManager::class.java).activeNotifications
                .any { it.tag != null && it.tag != id }
            if (others) Notifications.reconcile(this)
            return
        }
        Notifications.reconcile(this, id)
    }
    override fun onNewToken(token: String) { Notifications.register(this, Api(Credentials(this))) }
    override fun onDeletedMessages() { Notifications.reconcile(this) }
}
class ReplyReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val id = intent.getStringExtra("session_id") ?: return
        // Custom RemoteViews clicks lack Action.setAuthenticationRequired.
        if (context.getSystemService(KeyguardManager::class.java).isDeviceLocked) {
            Notifications.failed(context, id, "Unlock your device and open the session to answer.")
            return
        }
        val text = RemoteInput.getResultsFromIntent(intent)?.getCharSequence("answer")?.toString()
        if (intent.action == "reply" && text.isNullOrBlank()) {
            Notifications.failed(context, id)
            return
        }
        val data = try {
            workDataOf("session_id" to id, "revision" to intent.getLongExtra("revision", -1), "option" to intent.getIntExtra("option", -1), "answer" to text, "submit" to (intent.action == "submit"))
        } catch (_: IllegalStateException) {
            Notifications.failed(context, id, "Reply is too long. Open the session to send it.")
            return
        }
        val request = OneTimeWorkRequestBuilder<ReplyWorker>().setInputData(data).setExpedited(OutOfQuotaPolicy.RUN_AS_NON_EXPEDITED_WORK_REQUEST).build()
        WorkManager.getInstance(context).enqueueUniqueWork("reply-$id-${intent.getLongExtra("revision", -1)}", ExistingWorkPolicy.KEEP, request)
    }
}
class PushRegistrationWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val api = Api(Credentials(applicationContext))
        if (api.credentials.token.isBlank() || FirebaseApp.getApps(applicationContext).isEmpty()) return Result.success()
        return try {
            val token = suspendCancellableCoroutine<String> { continuation ->
                FirebaseMessaging.getInstance().token
                    .addOnSuccessListener { if (continuation.isActive) continuation.resume(it) }
                    .addOnFailureListener { if (continuation.isActive) continuation.resumeWithException(it) }
            }
            api.call("/api/mobile/push", JSONObject().put("token", token).put("platform", "android"))
            Result.success()
        } catch (e: Exception) {
            if (e is CancellationException) throw e
            if (e is ApiException && e.status in listOf(401, 403)) Result.failure()
            else if (runAttemptCount < 5) Result.retry() else Result.failure()
        }
    }
}
class NotificationWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val api = Api(Credentials(applicationContext))
        if (api.credentials.token.isBlank()) return Result.success()
        return try {
            val id = inputData.getString("session_id")
            val ids = if (id != null) listOf(id) else {
                val board = api.call("/api/prs/board")
                val live = (board.array("sessions") + board.array("prs").flatMap { it.array("sessions") + it.array("touching") }).filter { it.text("state") in listOf("question", "permission") }.map { it.text("session_id") }
                val shown = applicationContext.getSystemService(NotificationManager::class.java).activeNotifications.mapNotNull { it.tag }
                (live + shown).distinct()
            }
            coroutineScope {
                ids.map { sessionId -> async { Notifications.sync(applicationContext, sessionId, api) } }.awaitAll()
            }
            Result.success()
        } catch (e: Exception) { if (e is CancellationException) throw e; if (runAttemptCount < 3) Result.retry() else Result.failure() }
    }
}
class ReplyWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val id = inputData.getString("session_id") ?: return Result.failure()
        val api = Api(Credentials(applicationContext))
        return try {
            val snap = api.snapshot(id)
            val revision = inputData.getLong("revision", -1)
            val prompt = snap.optJSONObject("prompt") ?: JSONObject().put("prompt_type", "text").put("state", snap.text("state"))
            if (!snap.optBoolean("attention_pending", snap.optJSONObject("prompt") != null) || snap.optLong("prompt_revision") != revision) { Notifications.sync(applicationContext, id, api); return Result.success() }
            val action = PromptActions.action(prompt, option = inputData.getInt("option", -1).takeIf { it >= 0 }, text = inputData.getString("answer"), submit = inputData.getBoolean("submit", false))
            api.action(id, action.route, action.body, revision)
            if (PromptActions.question(prompt)?.optBoolean("multi_select") == true && inputData.getInt("option", -1) >= 0) {
                Notifications.sync(applicationContext, id, api)
            } else Notifications.answered(applicationContext, id, api)
            Result.success()
        } catch (e: Exception) {
            if (e is CancellationException) throw e
            if (e is ApiException && e.status == 409) { Notifications.reconcile(applicationContext, id); Result.success() }
            else { Notifications.failed(applicationContext, id); Result.failure() }
        }
    }
}
