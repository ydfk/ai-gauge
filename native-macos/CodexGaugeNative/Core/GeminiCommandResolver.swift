import Foundation

public enum GeminiCommandResolver {
    public static func resolve(_ configuredCommand: String) -> URL? {
        let command = configuredCommand.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !command.isEmpty else { return nil }

        if command != "agy" {
            let expanded = NSString(string: command).expandingTildeInPath
            let url = URL(fileURLWithPath: expanded)
            return FileManager.default.isExecutableFile(atPath: url.path) ? url : nil
        }

        return candidates().first {
            FileManager.default.isExecutableFile(atPath: $0.path)
        }
    }

    private static func candidates() -> [URL] {
        let home = FileManager.default.homeDirectoryForCurrentUser.path
        var paths = [
            "\(home)/.gemini/bin/agy",
            "\(home)/.local/bin/agy",
            "/opt/homebrew/bin/agy",
            "/usr/local/bin/agy",
            "/Applications/Antigravity.app/Contents/Resources/app/bin/agy",
        ]

        let pathDirectories = ProcessInfo.processInfo.environment["PATH"]?
            .split(separator: ":")
            .map(String.init) ?? []
        paths.append(contentsOf: pathDirectories.map { "\($0)/agy" })

        var seen = Set<String>()
        return paths
            .filter { seen.insert($0).inserted }
            .map { URL(fileURLWithPath: $0) }
    }
}
