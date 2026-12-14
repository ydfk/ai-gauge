import Foundation

public enum AgyCLIError: Error {
    case commandNotFound
    case notLoggedIn
    case requestFailed
}

public enum AgyCLIClient {
    public static func fetchSnapshot(command: String) throws -> ProviderSnapshot {
        guard let executable = GeminiCommandResolver.resolve(command) else {
            throw AgyCLIError.commandNotFound
        }

        let process = Process()
        let stdoutPipe = Pipe()
        let stderrPipe = Pipe()
        process.executableURL = executable
        process.arguments = ["usage", "--json"]
        process.standardInput = FileHandle.nullDevice
        process.standardOutput = stdoutPipe
        process.standardError = stderrPipe

        let done = DispatchSemaphore(value: 0)
        process.terminationHandler = { _ in done.signal() }

        do {
            try process.run()
        } catch {
            throw AgyCLIError.commandNotFound
        }

        if done.wait(timeout: .now() + 8) == .timedOut {
            process.terminate()
            throw AgyCLIError.requestFailed
        }

        let stdoutData = stdoutPipe.fileHandleForReading.readDataToEndOfFile()
        let stderrData = stderrPipe.fileHandleForReading.readDataToEndOfFile()
        let stdoutText = String(data: stdoutData, encoding: .utf8) ?? ""
        let stderrText = String(data: stderrData, encoding: .utf8) ?? ""

        if let json = extractJSON(from: stdoutText) {
            let snapshot = GeminiUsageParser.parseQuotaSummary(json, source: .agyCLI)
            if snapshot.hasCompleteUsage {
                return snapshot
            }
        }

        if indicatesNotLoggedIn(stdoutText + "\n" + stderrText) {
            throw AgyCLIError.notLoggedIn
        }

        throw AgyCLIError.requestFailed
    }

    private static func extractJSON(from text: String) -> JSONValue? {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return nil }
        if let value = try? JSONDecoder().decode(JSONValue.self, from: Data(trimmed.utf8)) {
            return value
        }
        guard let start = trimmed.firstIndex(of: "{") else { return nil }
        let sliced = String(trimmed[start...])
        return try? JSONDecoder().decode(JSONValue.self, from: Data(sliced.utf8))
    }

    private static func indicatesNotLoggedIn(_ text: String) -> Bool {
        let lower = text.lowercased()
        return ["not logged in", "not signed in", "sign in", "unauthenticated", "login", "api key"]
            .contains { lower.contains($0) }
    }
}
