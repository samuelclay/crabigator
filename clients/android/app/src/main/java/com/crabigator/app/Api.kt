package com.crabigator.app

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import okhttp3.*
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.RequestBody.Companion.asRequestBody
import org.json.JSONArray
import org.json.JSONObject
import java.security.KeyStore
import java.util.UUID
import java.util.concurrent.TimeUnit
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/** Credentials are encrypted with a non-exportable Android Keystore key. */
class Credentials(context: Context) {
    companion object { private val lock = Any() }
    private val prefs = context.getSharedPreferences("connection", Context.MODE_PRIVATE)
    val mobileId: String = synchronized(lock) {
        prefs.getString("mobile_id", null) ?: UUID.randomUUID().toString().also { prefs.edit().putString("mobile_id", it).apply() }
    }
    val origin: String get() = prefs.getString("origin", "https://drinkcrabigator.com")!!
    private fun key(): SecretKey = synchronized(lock) {
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (store.getKey("crabigator", null) as? SecretKey) ?: KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").apply {
            init(KeyGenParameterSpec.Builder("crabigator", KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT).setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).build())
        }.generateKey()
    }
    val token: String
        get() = runCatching {
            val saved = prefs.getString("token", null) ?: return ""
            val bytes = Base64.decode(saved, Base64.NO_WRAP)
            Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, bytes.take(12).toByteArray())) }.doFinal(bytes.drop(12).toByteArray()).toString(Charsets.UTF_8)
        }.getOrDefault("")
    fun saveConnection(origin: String, token: String) = synchronized(lock) {
        val cipher = Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.ENCRYPT_MODE, key()) }
        val encrypted = Base64.encodeToString(cipher.iv + cipher.doFinal(token.toByteArray()), Base64.NO_WRAP)
        prefs.edit().putString("origin", origin.trimEnd('/')).putString("token", encrypted).apply()
    }
    val desktopName: String get() = prefs.getString("desktop_name", "") ?: ""
    fun saveDesktopName(name: String) = synchronized(lock) {
        val clean = name.trim()
        prefs.edit().apply {
            if (clean.isEmpty()) remove("desktop_name") else putString("desktop_name", clean)
        }.apply()
    }
    fun connection(): Pair<String, String> = synchronized(lock) { origin to token }
    fun clear() { prefs.edit().remove("token").remove("desktop_name").apply() }
}

internal data class FormattedPairingInput(val text: String, val extractedFromUrl: Boolean)

private fun formatShortPairingCode(text: String): String? {
    val clean = text.filter { it.isLetterOrDigit() }.uppercase()
    return if (clean.length == 9) clean.chunked(3).joinToString("-") else null
}

internal fun extractPairingTokenFromUrl(raw: String): String? {
    val trimmed = raw.trim()
    val hasQueryMarker = "://" in trimmed ||
        listOf("?setup=", "&setup=", "?code=", "&code=", "?t=", "&t=").any { trimmed.contains(it, ignoreCase = true) }
    if (!hasQueryMarker) return null
    val candidate = if ("://" in trimmed) trimmed else "https://example.invalid/" + trimmed.trimStart('/')
    val query = runCatching { java.net.URI(candidate).rawQuery }.getOrNull().orEmpty()
    if (query.isEmpty()) return null
    val params = query.split('&').mapNotNull { part ->
        val eq = part.indexOf('=')
        if (eq <= 0) null
        else {
            val key = part.substring(0, eq).lowercase(java.util.Locale.US)
            val value = runCatching { java.net.URLDecoder.decode(part.substring(eq + 1), "UTF-8") }
                .getOrDefault(part.substring(eq + 1)).trim()
            key to value
        }
    }
    for (name in listOf("code", "setup", "t")) {
        val value = params.firstOrNull { it.first == name }?.second?.takeIf { it.isNotEmpty() } ?: continue
        return if (name == "t") value else formatShortPairingCode(value) ?: value
    }
    return null
}

internal fun formatPairingInput(raw: String): FormattedPairingInput {
    val trimmed = raw.trim()
    extractPairingTokenFromUrl(trimmed)?.let { return FormattedPairingInput(it, extractedFromUrl = true) }
    formatShortPairingCode(trimmed)?.let { return FormattedPairingInput(it, extractedFromUrl = false) }
    val clean = trimmed.filter { it.isLetterOrDigit() }
    if (clean.length > 9) return FormattedPairingInput(trimmed, extractedFromUrl = false)
    return FormattedPairingInput(clean.uppercase(java.util.Locale.US).chunked(3).joinToString("-"), extractedFromUrl = false)
}

internal fun normalizePairingCode(raw: String): String {
    val trimmed = raw.trim()
    extractPairingTokenFromUrl(trimmed)?.let { return it }
    return formatShortPairingCode(trimmed) ?: trimmed
}

internal fun pairingRequest(
    origin: String,
    code: String,
    mobileId: String,
    deviceName: String,
    existingOrigin: String = "",
    existingToken: String = "",
): Request {
    val uri = java.net.URI(origin)
    require(uri.scheme == "https" && uri.host != null && uri.userInfo == null && uri.rawQuery == null
        && uri.rawFragment == null && uri.path.orEmpty() in listOf("", "/")) { "Use an HTTPS server address." }
    val normalized = normalizePairingCode(code)
    val body = JSONObject().put("pairing_token", normalized).put("mobile_id", mobileId).put("mobile_name", deviceName)
    val targetOrigin = origin.trimEnd('/')
    val builder = Request.Builder().url("$targetOrigin/api/pairing/claim")
        .post(body.toString().toRequestBody("application/json".toMediaType()))
    // Pairing must never send an existing server's bearer token to a different host,
    // but sending it to the same host proves ownership when merging another desktop into the group.
    if (existingToken.isNotBlank() && existingOrigin.trimEnd('/') == targetOrigin) {
        builder.header("Authorization", "Bearer $existingToken")
    }
    return builder.build()
}

class Api(val credentials: Credentials) {
    // Terminal actions must not be replayed automatically after an ambiguous failure.
    val client = OkHttpClient.Builder().connectTimeout(15, TimeUnit.SECONDS).readTimeout(25, TimeUnit.SECONDS)
        .pingInterval(20, TimeUnit.SECONDS).retryOnConnectionFailure(false).followRedirects(false).build()
    fun request(path: String): Request.Builder {
        val (origin, token) = credentials.connection()
        return Request.Builder().url(origin + path).header("Authorization", "Bearer $token")
    }
    // Whisper can take longer than the usual read timeout on a two-minute recording.
    private val uploads by lazy { client.newBuilder().readTimeout(120, TimeUnit.SECONDS).writeTimeout(60, TimeUnit.SECONDS).build() }
    private suspend fun execute(request: Request, client: OkHttpClient = this.client): JSONObject = suspendCancellableCoroutine { continuation ->
        val call = client.newCall(request)
        continuation.invokeOnCancellation { call.cancel() }
        call.enqueue(object : Callback {
            override fun onFailure(call: Call, e: java.io.IOException) {
                if (continuation.isActive) continuation.resumeWithException(e)
            }
            override fun onResponse(call: Call, response: Response) {
                val result = runCatching { response.use {
                    val json = runCatching { JSONObject(it.body?.string().orEmpty()) }.getOrNull()
                    if (!it.isSuccessful) throw ApiException(it.code, json?.optString("error")
                        ?.takeIf { message -> message.isNotBlank() } ?: "Request failed (${it.code})")
                    json ?: throw java.io.IOException("The server returned an unreadable response.")
                } }
                if (continuation.isActive) result.fold(continuation::resume, continuation::resumeWithException)
            }
        })
    }
    suspend fun call(path: String, body: JSONObject? = null): JSONObject = execute(request(path)
        .apply { if (body != null) post(body.toString().toRequestBody("application/json".toMediaType())) }.build())
    suspend fun pair(code: String, origin: String = credentials.origin) {
        val (savedOrigin, savedToken) = credentials.connection()
        val result = execute(pairingRequest(origin.trim(), code, credentials.mobileId, android.os.Build.MODEL, savedOrigin, savedToken))
        val token = result.getString("mobile_token")
        require(token.isNotBlank()) { "The server did not return a pairing credential." }
        credentials.saveConnection(origin.trim(), token)
        credentials.saveDesktopName(result.text("desktop_name"))
    }
    /** The server saves the transcript to the account's history before it answers. */
    suspend fun transcribe(file: java.io.File, sessionId: String, title: String, seconds: Double): String = execute(request("/api/transcribe").post(
        MultipartBody.Builder().setType(MultipartBody.FORM)
            .addFormDataPart("client", "android").addFormDataPart("session_id", sessionId).addFormDataPart("session_title", title)
            .addFormDataPart("recorded_seconds", String.format(java.util.Locale.US, "%.1f", seconds))
            .addFormDataPart("file", "recording.m4a", file.asRequestBody("audio/mp4".toMediaType()))
            .build()).build(), uploads).text("text").trim()
    suspend fun voiceTranscripts(sessionId: String?, before: Long?): JSONObject = call("/api/transcripts" + listOfNotNull(
        sessionId?.let { "session_id=" + java.net.URLEncoder.encode(it, "UTF-8") }, before?.let { "before=$it" })
        .joinToString("&").let { if (it.isEmpty()) "" else "?$it" })
    suspend fun deleteVoiceTranscript(id: String) { execute(request("/api/transcripts/$id").delete().build()) }
    suspend fun snapshot(id: String) = call("/api/mobile/sessions/$id")
    suspend fun action(id: String, route: String, body: JSONObject, revision: Long? = null): JSONObject {
        val payload = JSONObject(body.toString())
        if (revision != null) payload.put("expected_prompt_revision", revision)
        else payload.remove("expected_prompt_revision")
        return call("/api/sessions/$id/$route", payload)
    }
}
class ApiException(val status: Int, message: String) : Exception(message)
fun JSONArray.objects(): List<JSONObject> = (0 until length()).mapNotNull { optJSONObject(it) }
fun JSONObject.array(key: String): List<JSONObject> = optJSONArray(key)?.objects().orEmpty()
fun JSONObject.text(key: String, fallback: String = ""): String = if (isNull(key)) fallback else optString(key, fallback)

/** A session's flow scene and dials, from a "flow" event or `/api/prs/board`. */
data class SessionFlow(
    val scene: String,
    val seed: Int,
    val hue: Double? = null,
    val level: Double = 1.0,
    val waiting: Boolean = false,
    val night: Boolean = false,
    val tint: String = "normal",
    val boost: Double = 0.0,
) {
    companion object {
        fun parse(j: JSONObject): SessionFlow? {
            val name = j.text("scene")
            if (name.isBlank()) return null
            val hue = if (j.has("hue") && !j.isNull("hue")) j.optDouble("hue").takeIf { it.isFinite() } else null
            return SessionFlow(
                scene = name,
                seed = j.optLong("seed").toInt(),
                hue = hue,
                level = j.optDouble("level", 1.0).takeIf { it.isFinite() } ?: 1.0,
                waiting = j.optBoolean("waiting"),
                night = j.optBoolean("night"),
                tint = j.text("tint", "normal"),
                boost = j.optDouble("boost", 0.0).takeIf { it.isFinite() } ?: 0.0,
            )
        }
    }
}

/** A session's 3-10 word priority topline, generated by the Worker. */
data class SessionTopline(
    val text: String,
    val kind: String = "done",
    val needsYou: Boolean = false,
    val handled: Boolean = false,
    val done: Boolean = false,
    val updatedAt: Long = 0,
) {
    companion object {
        fun parse(j: JSONObject): SessionTopline? {
            val value = j.text("text").trim()
            if (value.isEmpty()) return null
            return SessionTopline(
                text = value,
                kind = j.text("kind", "done"),
                needsYou = j.optBoolean("needs_you"),
                handled = j.optBoolean("handled"),
                done = j.optBoolean("done"),
                updatedAt = j.optLong("updated_at"),
            )
        }
    }
}

data class Session(val id: String, val title: String, val repo: String, val machine: String, val state: String, val active: Boolean, val glyph: String, val color: String, val recap: String, val platform: String, val branch: String, val background: String, val stats: SessionStats = SessionStats(), val cwd: String = "", val recapAt: Long = 0,
    /** Files not committed in the session's working tree, and the lines added and removed across them. */
    val uncommitted: Int = 0, val additions: Int = 0, val deletions: Int = 0,
    val flow: SessionFlow? = null, val deviceId: String = "", val projectFolder: String = cwd,
    val topline: SessionTopline? = null) {
    val shortId get() = id.take(8)
    fun matches(query: String) = "$shortId $title $repo $branch $machine".contains(query, ignoreCase = true)
    val computerKey get() = deviceId.ifEmpty { machineGroup }
    val waitingOnTasks get() = active && state == "waiting_on_tasks"
    val isWorking get() = (active && state == "thinking") || waitingOnTasks
    val statusLabel get() = when {
        !active -> "Ended"
        waitingOnTasks -> "Waiting on tasks"
        state == "thinking" -> "Working"
        else -> state.replaceFirstChar { it.uppercase() }
    }
    val attention get() = active && (state == "question" || state == "permission")
    val projectKey: String get() = repo.trim().ifEmpty { cwd.trimEnd('/', '\\').substringAfterLast('/').substringAfterLast('\\') }
    companion object {
        fun parse(j: JSONObject) = Session(j.text("session_id", j.text("id")), j.text("title").ifBlank { j.text("dir_name", "Session") }, listOf(j.text("repo_owner"), j.text("repo_name")).filter { it.isNotBlank() }.joinToString("/"), j.text("device_name"), j.text("state", "ready"), j.optBoolean("active", true), j.optJSONObject("session_mark")?.text("glyph", "◈") ?: "◈", j.optJSONObject("session_mark")?.text("fg_hex", "#FFAA77") ?: "#FFAA77", recapHeadline(j.optJSONObject("recap")?.text("headline").orEmpty()), j.text("platform"), j.text("branch"), j.optJSONObject("session_mark")?.text("bg_hex", "#352B25") ?: "#352B25", SessionStats.parse(j), j.text("cwd"), (j.optJSONObject("recap")?.optLong("generated_at") ?: 0) / 1000,
            j.optInt("uncommitted").coerceAtLeast(0), j.optInt("additions").coerceAtLeast(0), j.optInt("deletions").coerceAtLeast(0),
            j.optJSONObject("flow")?.let(SessionFlow::parse), j.text("device_id"), j.text("project_folder", j.text("cwd")),
            j.optJSONObject("topline")?.let(SessionTopline::parse))
    }
}
data class PullRequest(val key: String, val title: String, val repo: String, val number: Int, val state: String, val checks: String, val url: String, val sessions: List<Session>, val watched: Boolean = false,
    val branch: String = "", val additions: Int? = null, val deletions: Int? = null,
    val mergeable: String = "", val mergeState: String = "", val draft: Boolean = false,
    val primary: Boolean = false, val review: String = "", val checksFailed: Int = 0, val checksPending: Int = 0,
    val lastMentionedAt: Long = 0, val updatedAt: Long = 0, val closedAt: Long = 0,
    val unresolvedComments: Int = 0, val reviewDismissed: Boolean = false,
    val primaryBySession: Map<String, Boolean> = emptyMap(),
) {
    val projectKey: String get() = repo.trim().trim('/')
    /** Merged and closed pull requests live in each session's Pull requests drawer, not on the PR board. */
    val isOpenForBoard: Boolean get() = state.uppercase().let { it != "MERGED" && it != "CLOSED" }
    fun visibleOnBoard(sessionId: String) = isOpenForBoard
    companion object {
        fun parse(j: JSONObject): PullRequest {
            val p = j.optJSONObject("pr") ?: j
            val repo = "${j.text("owner")}/${j.text("repo")}"
            return PullRequest("$repo#${j.optInt("number")}", p.text("title", "Pull request"), repo, j.optInt("number"), p.text("state", "OPEN"), when { p.optInt("checks_failed") > 0 -> "✗${p.optInt("checks_failed")} CI"; p.optInt("checks_pending") > 0 -> "●${p.optInt("checks_pending")} CI"; p.optInt("checks_total") > 0 -> "✓ CI"; else -> "" }, p.text("url"), (j.array("sessions") + j.array("touching")).map(Session::parse).distinctBy { it.id }, p.optBoolean("watched"),
                p.text("branch"), if (p.isNull("additions")) null else p.optInt("additions"), if (p.isNull("deletions")) null else p.optInt("deletions"),
                p.text("mergeable"), p.text("merge_state_status"), p.optBoolean("is_draft"), p.optBoolean("primary"), p.text("review_decision"),
                p.optInt("checks_failed"), p.optInt("checks_pending"), p.optLong("last_mentioned_at") / 1000, (p.optLong("updated_at") / 1000).takeIf { it > 0 } ?: if (p.optBoolean("watched")) j.optLong("updated_at") else 0, p.optLong("closed_at") / 1000, p.optInt("unresolved_comments").coerceAtLeast(0), p.optBoolean("review_dismissed"),
                (j.array("sessions") + j.array("touching")).filter { it.has("pr_primary") }.associate { it.text("session_id") to it.optBoolean("pr_primary") })
        }
    }
}

internal object BoardActions {
    fun watchTarget(text: String): JSONObject? {
        val match = Regex("""^(?:https://github\.com/([A-Za-z0-9_.-]+)/([A-Za-z0-9_.-]+)/pull/(\d+)(?:[/?#].*)?|([A-Za-z0-9_.-]+)/([A-Za-z0-9_.-]+)#(\d+))$""").matchEntire(text.trim()) ?: return null
        val offset = if (match.groupValues[1].isEmpty()) 4 else 1
        val owner = match.groupValues[offset]
        val repo = match.groupValues[offset + 1]
        val number = match.groupValues[offset + 2].toIntOrNull()?.takeIf { it > 0 } ?: return null
        return JSONObject().put("owner", owner).put("repo", repo).put("number", number).put("url", "https://github.com/$owner/$repo/pull/$number")
    }
}

// Suppress placeholders cached by desktops before empty turns were skipped.
internal fun recapHeadline(headline: String): String = headline.trim().takeUnless {
    it == "The agent completed the turn without captured transcript output." ||
    it == "The agent completed the turn. The recap response could not be parsed, so check the live output for details."
}.orEmpty()
