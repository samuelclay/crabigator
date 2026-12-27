import Foundation
import Security

struct APIError: LocalizedError {
    var status: Int
    var message: String
    var errorDescription: String? { message }
}

/// App and notification extension use the same device-only Keychain access group.
final class Credentials {
    static let shared = Credentials()
    static let defaults = UserDefaults(suiteName: "group.com.newsblur.crabigator") ?? .standard
    private let lock = NSRecursiveLock()
    private var query: [String: Any] {
        var q: [String: Any] = [kSecClass as String: kSecClassGenericPassword, kSecAttrService as String: "com.newsblur.crabigator", kSecAttrAccount as String: "connection"]
        #if targetEnvironment(macCatalyst)
        q[kSecUseDataProtectionKeychain as String] = true
        #endif
        if let group = Bundle.main.object(forInfoDictionaryKey: "SharedKeychainGroup") as? String, !group.contains("$(") { q[kSecAttrAccessGroup as String] = group }
        return q
    }
    func connection() -> (origin: String, token: String) {
        lock.lock(); defer { lock.unlock() }
        var q = query; q[kSecReturnData as String] = true
        var result: CFTypeRef?
        guard SecItemCopyMatching(q as CFDictionary, &result) == errSecSuccess,
              let data = result as? Data, let json = try? JSONSerialization.jsonObject(with: data) as? JSON else { return ("https://drinkcrabigator.com", "") }
        return (json.text("origin", "https://drinkcrabigator.com"), json.text("token"))
    }
    var mobileID: String {
        lock.lock(); defer { lock.unlock() }
        if let value = Self.defaults.string(forKey: "mobileID") { return value }
        let value = UUID().uuidString; Self.defaults.set(value, forKey: "mobileID"); return value
    }
    func save(origin: String, token: String) throws {
        lock.lock(); defer { lock.unlock() }
        let data = try JSONSerialization.data(withJSONObject: ["origin": origin, "token": token])
        let attributes: [String: Any] = [kSecValueData as String: data, kSecAttrAccessible as String: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly]
        let status = SecItemUpdate(query as CFDictionary, attributes as CFDictionary)
        if status == errSecItemNotFound {
            let result = SecItemAdd(query.merging(attributes) { _, new in new } as CFDictionary, nil)
            guard result == errSecSuccess else { throw APIError(status: Int(result), message: "Could not save the pairing credential.") }; return
        }
        guard status == errSecSuccess else { throw APIError(status: Int(status), message: "Could not save the pairing credential.") }
    }
    var desktopName: String {
        lock.lock(); defer { lock.unlock() }
        return Self.defaults.string(forKey: "pairedDesktopName") ?? ""
    }
    func saveDesktopName(_ name: String) {
        lock.lock(); defer { lock.unlock() }
        let clean = name.trimmingCharacters(in: .whitespacesAndNewlines)
        if clean.isEmpty { Self.defaults.removeObject(forKey: "pairedDesktopName") }
        else { Self.defaults.set(clean, forKey: "pairedDesktopName") }
    }
    func clear() { lock.lock(); defer { lock.unlock() }; SecItemDelete(query as CFDictionary); Self.defaults.removeObject(forKey: "pairedDesktopName") }
}

final class API: NSObject, URLSessionTaskDelegate {
    static let shared = API()
    let credentials = Credentials.shared
    lazy var session: URLSession = {
        let config = URLSessionConfiguration.ephemeral
        config.timeoutIntervalForRequest = 25
        config.timeoutIntervalForResource = 35
        config.urlCache = nil
        config.httpCookieStorage = nil
        return URLSession(configuration: config, delegate: self, delegateQueue: nil)
    }()
    func urlSession(_ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse, newRequest request: URLRequest, completionHandler: @escaping (URLRequest?) -> Void) { completionHandler(nil) }
    static func origin(_ text: String) throws -> String {
        let value = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let u = URLComponents(string: value), u.scheme == "https", u.host != nil, u.user == nil, u.password == nil, u.query == nil, u.fragment == nil, ["", "/"].contains(u.path) else { throw APIError(status: 400, message: "Use an HTTPS server address.") }
        return value.hasSuffix("/") ? String(value.dropLast()) : value
    }
    static func pairingToken(from url: URL) -> String? {
        guard let components = URLComponents(url: url, resolvingAgainstBaseURL: false),
              let items = components.queryItems else { return nil }
        for name in ["code", "setup", "t"] {
            if let value = items.first(where: { $0.name.caseInsensitiveCompare(name) == .orderedSame })?.value?
                .trimmingCharacters(in: .whitespacesAndNewlines),
               !value.isEmpty {
                return name == "t" ? value : formatShortCode(value) ?? value
            }
        }
        return nil
    }
    private static func formatShortCode(_ text: String) -> String? {
        let code = text.filter { $0.isLetter || $0.isNumber }.uppercased()
        guard code.count == 9 else { return nil }
        let chars = Array(code)
        return stride(from: 0, to: 9, by: 3).map { String(chars[$0..<$0 + 3]) }.joined(separator: "-")
    }
    /// Formats typed characters into `ABC-DEF-GHI` and extracts `code`, `setup`, or `t` from pasted URLs.
    static func formatPairingInput(_ text: String) -> (text: String, extractedFromURL: Bool) {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        if let extracted = extractURLToken(from: trimmed) {
            return (extracted, true)
        }
        if let formatted = formatShortCode(trimmed) {
            return (formatted, false)
        }
        let clean = trimmed.filter { $0.isLetter || $0.isNumber }
        // Preserve longer raw pairing tokens (`?t=...`) verbatim.
        if clean.count > 9 { return (trimmed, false) }
        let upper = Array(clean.uppercased())
        let dashed = stride(from: 0, to: upper.count, by: 3).map { String(upper[$0..<min($0 + 3, upper.count)]) }.joined(separator: "-")
        return (dashed, false)
    }
    private static func extractURLToken(from text: String) -> String? {
        guard text.contains("://") || text.contains("?setup=") || text.contains("?code=") || text.contains("&setup=") || text.contains("&code=") || text.contains("?t=") || text.contains("&t=") else {
            return nil
        }
        let candidate = text.contains("://") ? text : "https://example.invalid/" + text.drop(while: { $0 == "/" })
        guard let url = URL(string: candidate) else { return nil }
        return pairingToken(from: url)
    }
    static func pairingCode(_ text: String) -> String {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        if let extracted = extractURLToken(from: trimmed) { return extracted }
        return formatShortCode(trimmed) ?? trimmed
    }
    func request(_ path: String, body: JSON? = nil) throws -> URLRequest {
        let connection = credentials.connection()
        guard let url = URL(string: connection.origin + path) else { throw APIError(status: 400, message: "Invalid server address.") }
        var request = URLRequest(url: url)
        request.setValue("Bearer " + connection.token, forHTTPHeaderField: "Authorization")
        if let body { request.httpMethod = "POST"; request.httpBody = try JSONSerialization.data(withJSONObject: body); request.setValue("application/json", forHTTPHeaderField: "Content-Type") }
        return request
    }
    func execute(_ request: URLRequest, with session: URLSession? = nil) async throws -> JSON {
        // Mutating requests are issued once. An ambiguous failure must never replay terminal input.
        let (data, response) = try await (session ?? self.session).data(for: request)
        let json = (try? JSONSerialization.jsonObject(with: data)) as? JSON
        let code = (response as? HTTPURLResponse)?.statusCode ?? 0
        guard (200..<300).contains(code) else { throw APIError(status: code, message: json?.text("error", "Request failed (\(code)).") ?? "Request failed (\(code)).") }
        guard let json else { throw APIError(status: code, message: "The server returned an unreadable response.") }
        return json
    }
    func call(_ path: String, body: JSON? = nil) async throws -> JSON { try await execute(request(path, body: body)) }
    static func pairingRequest(code: String, origin: String, mobileID: String, name: String, existingOrigin: String = "", existingToken: String = "") throws -> URLRequest {
        let targetOrigin = try Self.origin(origin)
        var request = URLRequest(url: URL(string: targetOrigin + "/api/pairing/claim")!)
        request.httpMethod = "POST"; request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        // Send the existing credential only to the same server so group merges prove ownership without leaking tokens across hosts.
        let savedOrigin = existingOrigin.hasSuffix("/") ? String(existingOrigin.dropLast()) : existingOrigin
        if !existingToken.isEmpty && savedOrigin == targetOrigin {
            request.setValue("Bearer " + existingToken, forHTTPHeaderField: "Authorization")
        }
        request.httpBody = try JSONSerialization.data(withJSONObject: ["pairing_token": Self.pairingCode(code), "mobile_id": mobileID, "mobile_name": name])
        return request
    }
    func pair(_ code: String, origin: String, name: String) async throws {
        let targetOrigin = try Self.origin(origin)
        let existing = credentials.connection()
        let request = try Self.pairingRequest(code: code, origin: targetOrigin, mobileID: credentials.mobileID, name: name, existingOrigin: existing.origin, existingToken: existing.token)
        let result = try await execute(request), token = result.text("mobile_token")
        guard !token.isEmpty else { throw APIError(status: 400, message: "The server did not return a pairing credential.") }
        try credentials.save(origin: targetOrigin, token: token)
        credentials.saveDesktopName(result.text("desktop_name"))
    }
    func snapshot(_ id: String) async throws -> JSON { try await call("/api/mobile/sessions/\(id)") }
    func terminalSnapshot(_ id: String) async throws -> JSON {
        var request = try request("/api/mobile/sessions/\(id)?terminal=1")
        request.timeoutInterval = 8
        return try await execute(request)
    }
    func action(_ id: String, _ action: TerminalAction, revision: Int? = nil) async throws {
        var body = action.body; body.removeValue(forKey: "expected_prompt_revision")
        if let revision { body["expected_prompt_revision"] = revision }
        _ = try await call("/api/sessions/\(id)/\(action.route)", body: body)
    }
    /// Whisper can take longer than the usual limits on a two-minute recording.
    private lazy var uploads: URLSession = {
        // A copy of the usual session's settings, so only the timeouts differ.
        let config = session.configuration
        config.timeoutIntervalForRequest = 120; config.timeoutIntervalForResource = 180
        return URLSession(configuration: config, delegate: self, delegateQueue: nil)
    }()
    /// The server saves the transcript to the account's history before it answers.
    func transcribe(_ file: URL, sessionID: String, title: String, seconds: Double) async throws -> String {
        let boundary = UUID().uuidString
        var request = try request("/api/transcribe")
        request.httpMethod = "POST"; request.setValue("multipart/form-data; boundary=\(boundary)", forHTTPHeaderField: "Content-Type")
        var data = Data()
        let fields = ["client": "ios", "session_id": sessionID, "session_title": title, "recorded_seconds": String(format: "%.1f", seconds)]
        for (name, value) in fields where !value.isEmpty {
            data.append(Data("--\(boundary)\r\nContent-Disposition: form-data; name=\"\(name)\"\r\n\r\n\(value)\r\n".utf8))
        }
        data.append(Data("--\(boundary)\r\nContent-Disposition: form-data; name=\"file\"; filename=\"recording.m4a\"\r\nContent-Type: audio/mp4\r\n\r\n".utf8))
        data.append(try Data(contentsOf: file)); data.append(Data("\r\n--\(boundary)--\r\n".utf8)); request.httpBody = data
        return try await execute(request, with: uploads).text("text").trimmingCharacters(in: .whitespacesAndNewlines)
    }
    func voiceTranscripts(sessionID: String?, before: Int?) async throws -> JSON {
        var items: [URLQueryItem] = []
        if let sessionID { items.append(URLQueryItem(name: "session_id", value: sessionID)) }
        if let before { items.append(URLQueryItem(name: "before", value: String(before))) }
        var path = URLComponents(); path.path = "/api/transcripts"; path.queryItems = items.isEmpty ? nil : items
        return try await call(path.string ?? "/api/transcripts")
    }
    func deleteVoiceTranscript(_ id: String) async throws {
        var request = try request("/api/transcripts/\(id)"); request.httpMethod = "DELETE"
        _ = try await execute(request)
    }
}
