import Foundation

public enum ChatNotificationError: Error, LocalizedError {
    case invalidSettings
    case transport
    case rejected

    public var errorDescription: String? {
        switch self {
        case .invalidSettings: "请填写完整的 ChatBot HTTP(S) 地址和有效的数字用户 ID"
        case .transport: "通知发送失败，请检查网络与 ChatBot 地址"
        case .rejected: "ChatBot 未确认发送成功，请检查 Token 和用户 ID"
        }
    }
}

public enum SynologyChatClient {
    public static let testMessage = "🧪 Codex 通知测试成功"

    public static func request(config: QuotaNotificationConfig, text: String) throws -> URLRequest {
        guard let url = URL(string: config.botURL.trimmingCharacters(in: .whitespacesAndNewlines)),
              ["http", "https"].contains(url.scheme?.lowercased() ?? ""),
              url.host != nil, url.user == nil, url.password == nil,
              let components = URLComponents(url: url, resolvingAgainstBaseURL: false),
              components.queryItems?.contains(where: { $0.name == "api" && $0.value == "SYNO.Chat.External" }) == true,
              components.queryItems?.contains(where: { $0.name == "method" && $0.value == "chatbot" }) == true,
              components.queryItems?.contains(where: { $0.name == "token" && !($0.value ?? "").isEmpty }) == true,
              let userID = Int64(config.userID.trimmingCharacters(in: .whitespacesAndNewlines)),
              userID > 0 else { throw ChatNotificationError.invalidSettings }
        let payload = try JSONSerialization.data(withJSONObject: ["text": text, "user_ids": [userID]])
        let encoded = String(decoding: payload, as: UTF8.self).addingPercentEncoding(
            withAllowedCharacters: CharacterSet(charactersIn: "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~")
        )!
        var request = URLRequest(url: url, timeoutInterval: 15)
        request.httpMethod = "POST"
        request.setValue("application/x-www-form-urlencoded; charset=utf-8", forHTTPHeaderField: "Content-Type")
        request.httpBody = Data("payload=\(encoded)".utf8)
        return request
    }

    public static func send(config: QuotaNotificationConfig, text: String) async throws {
        let session = URLSession(configuration: .ephemeral, delegate: NoChatRedirect(), delegateQueue: nil)
        defer { session.finishTasksAndInvalidate() }
        try await send(config: config, text: text, session: session)
    }

    static func send(config: QuotaNotificationConfig, text: String, session: URLSession) async throws {
        let request = try request(config: config, text: text)
        let data: Data
        let response: URLResponse
        do {
            (data, response) = try await session.data(for: request)
        } catch {
            // 网络错误可能携带含 Token 的 URL，只向界面暴露固定文案。
            throw ChatNotificationError.transport
        }
        guard let http = response as? HTTPURLResponse, (200...299).contains(http.statusCode),
              let result = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              result["success"] as? Bool == true else {
            throw ChatNotificationError.rejected
        }
    }
}

private final class NoChatRedirect: NSObject, URLSessionTaskDelegate, Sendable {
    func urlSession(
        _ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
        newRequest request: URLRequest, completionHandler: @escaping @Sendable (URLRequest?) -> Void
    ) {
        completionHandler(nil)
    }
}
