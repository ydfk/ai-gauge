import Foundation

public enum GeminiOAuthError: Error {
    case notFound
    case notLoggedIn
    case invalidAuth
    case requestFailed

    public var snapshotStatus: SnapshotStatus {
        switch self {
        case .notFound: .notInstalled
        case .notLoggedIn: .notLoggedIn
        case .invalidAuth: .invalidAuth
        case .requestFailed: .requestFailed
        }
    }
}

public actor GeminiOAuthClient {
    private static let quotaSummaryURL = URL(
        string: "https://cloudcode-pa.googleapis.com/v1internal:retrieveUserQuotaSummary"
    )!
    private static let loadCodeAssistURL = URL(
        string: "https://cloudcode-pa.googleapis.com/v1internal:loadCodeAssist"
    )!

    public init() {}

    public func fetchSnapshot() async throws -> ProviderSnapshot {
        let creds = try readValidCredentials()

        var request = URLRequest(url: Self.quotaSummaryURL)
        request.httpMethod = "POST"
        request.timeoutInterval = 8
        request.setValue("Bearer \(creds.accessToken)", forHTTPHeaderField: "Authorization")
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.httpBody = Data("{}".utf8)

        let (data, response) = try await URLSession.shared.data(for: request)
        guard let http = response as? HTTPURLResponse else {
            throw GeminiOAuthError.requestFailed
        }
        if http.statusCode == 401 || http.statusCode == 403 {
            throw GeminiOAuthError.invalidAuth
        }
        guard (200 ..< 300).contains(http.statusCode) else {
            throw GeminiOAuthError.requestFailed
        }

        let value = try JSONDecoder().decode(JSONValue.self, from: data)
        var snapshot = GeminiUsageParser.parseQuotaSummary(value, source: .oauthAPI)
        if snapshot.planType == nil, let tier = await fetchPlanTierWithToken(creds.accessToken) {
            snapshot = ProviderSnapshot(
                provider: snapshot.provider,
                source: snapshot.source,
                status: snapshot.status,
                planType: tier,
                primaryWindow: snapshot.primaryWindow,
                primaryWindowUnlimited: snapshot.primaryWindowUnlimited,
                secondaryWindow: snapshot.secondaryWindow,
                credits: snapshot.credits,
                extraSectionTitle: snapshot.extraSectionTitle,
                extraItems: snapshot.extraItems,
                rateLimitReachedType: snapshot.rateLimitReachedType,
                updatedAt: snapshot.updatedAt
            )
        }
        return snapshot
    }

    public func fetchPlanTier() async -> String? {
        guard let creds = try? readValidCredentials() else { return nil }
        return await fetchPlanTierWithToken(creds.accessToken)
    }

    public static func parsePlanTier(_ value: JSONValue) -> String? {
        let root = value.unwrappedResult
        for key in ["paidTier", "paid_tier", "currentTier", "current_tier"] {
            if let tier = root[key] {
                for field in ["name", "id", "tierId", "displayName"] {
                    if let formatted = PlanFormatter.format(tier[field]?.stringValue) {
                        return formatted
                    }
                }
            }
        }
        for field in ["tier", "planType", "plan_type", "subscriptionTier"] {
            if let formatted = PlanFormatter.format(root[field]?.stringValue) {
                return formatted
            }
        }
        return nil
    }

    private func fetchPlanTierWithToken(_ accessToken: String) async -> String? {
        var request = URLRequest(url: Self.loadCodeAssistURL)
        request.httpMethod = "POST"
        request.timeoutInterval = 5
        request.setValue("Bearer \(accessToken)", forHTTPHeaderField: "Authorization")
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.httpBody = Data(
            #"{"metadata":{"ideType":"IDE_UNSPECIFIED","platform":"PLATFORM_UNSPECIFIED","pluginType":"GEMINI"}}"#.utf8
        )

        guard let (data, response) = try? await URLSession.shared.data(for: request),
              let http = response as? HTTPURLResponse,
              (200 ..< 300).contains(http.statusCode),
              let value = try? JSONDecoder().decode(JSONValue.self, from: data) else {
            return nil
        }
        return Self.parsePlanTier(value)
    }

    private func readValidCredentials() throws -> (accessToken: String, expirySeconds: Int64?) {
        let creds = try readCredentials()
        if let expiry = creds.expirySeconds, expiry <= Int64(Date().timeIntervalSince1970) {
            throw GeminiOAuthError.invalidAuth
        }
        return creds
    }

    private func readCredentials() throws -> (accessToken: String, expirySeconds: Int64?) {
        let path = credentialsURL()
        guard FileManager.default.fileExists(atPath: path.path) else {
            throw GeminiOAuthError.notFound
        }
        guard let data = try? Data(contentsOf: path),
              let json = try? JSONDecoder().decode(JSONValue.self, from: data) else {
            throw GeminiOAuthError.notLoggedIn
        }
        let token = (json["access_token"]?.stringValue ?? json["accessToken"]?.stringValue)?
            .trimmingCharacters(in: .whitespacesAndNewlines)
        guard let token, !token.isEmpty else {
            throw GeminiOAuthError.notLoggedIn
        }

        let rawExpiry = json["expiry_date"]?.int64Value ?? json["expiryDate"]?.int64Value
        let expiry = rawExpiry.map { $0 > 10_000_000_000 ? $0 / 1_000 : $0 }
        return (token, expiry)
    }

    private func credentialsURL() -> URL {
        if let customHome = ProcessInfo.processInfo.environment["GEMINI_CLI_HOME"]?
            .trimmingCharacters(in: .whitespacesAndNewlines),
           !customHome.isEmpty {
            return URL(fileURLWithPath: NSString(string: customHome).expandingTildeInPath)
                .appendingPathComponent("oauth_creds.json")
        }
        return FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent(".gemini/oauth_creds.json")
    }
}
