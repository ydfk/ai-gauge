import Foundation

actor UsageService {
    private let authClient = AuthJSONClient()
    private let geminiOAuthClient = GeminiOAuthClient()

    func refresh(provider: ProviderId, config: AppConfig) async -> ProviderSnapshot {
        switch provider {
        case .codex:
            return await refreshCodex(config: config.codex)
        case .antigravity:
            return await refreshAntigravity(config: config.antigravity)
        }
    }

    func refresh(config: AppConfig) async -> CodexUsageSnapshot {
        await refreshCodex(config: config.codex)
    }

    private func refreshCodex(config: CodexProviderConfig) async -> ProviderSnapshot {
        switch config.preferredSource {
        case .appServer:
            if let appServerSnapshot = await readAppServer(command: config.command),
               appServerSnapshot.hasCompleteUsage {
                return appServerSnapshot
            }
            return await readCodexAuthFallback()
        case .api:
            do {
                let snapshot = try await authClient.fetchSnapshot()
                if snapshot.hasCompleteUsage {
                    return snapshot
                }
            } catch let error as AuthJSONError {
                if let appServerSnapshot = await readAppServer(command: config.command),
                   appServerSnapshot.hasCompleteUsage {
                    return appServerSnapshot
                }
                return .empty(provider: .codex, source: .authJSON, status: error.snapshotStatus)
            } catch {
                return .empty(provider: .codex, source: .authJSON, status: .requestFailed)
            }

            return await readAppServer(command: config.command)
                ?? .empty(provider: .codex, source: .authJSON, status: .requestFailed)
        }
    }

    private func refreshAntigravity(config: GeminiProviderConfig) async -> ProviderSnapshot {
        var snapshot: ProviderSnapshot
        switch config.preferredSource {
        case .cli:
            do {
                let cliSnapshot = try AgyCLIClient.fetchSnapshot(command: config.command)
                if cliSnapshot.hasCompleteUsage {
                    snapshot = cliSnapshot
                } else {
                    snapshot = await readGeminiOAuthFallback(cliStatus: .requestFailed)
                }
            } catch let error as AgyCLIError {
                let cliStatus: SnapshotStatus = switch error {
                case .commandNotFound: .notInstalled
                case .notLoggedIn: .notLoggedIn
                case .requestFailed: .requestFailed
                }
                snapshot = await readGeminiOAuthFallback(cliStatus: cliStatus)
            } catch {
                snapshot = await readGeminiOAuthFallback(cliStatus: .requestFailed)
            }
        case .api:
            do {
                let apiSnapshot = try await geminiOAuthClient.fetchSnapshot()
                if apiSnapshot.hasCompleteUsage {
                    snapshot = apiSnapshot
                } else {
                    snapshot = fallbackGeminiCLI(command: config.command, apiStatus: .requestFailed)
                }
            } catch let error as GeminiOAuthError {
                snapshot = fallbackGeminiCLI(command: config.command, apiStatus: error.snapshotStatus)
            } catch {
                snapshot = fallbackGeminiCLI(command: config.command, apiStatus: .requestFailed)
            }
        }

        if snapshot.hasCompleteUsage, snapshot.planType == nil,
           let tier = await geminiOAuthClient.fetchPlanTier() {
            snapshot = ProviderSnapshot(
                provider: .antigravity,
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

    private func readGeminiOAuthFallback(cliStatus: SnapshotStatus) async -> ProviderSnapshot {
        do {
            let snapshot = try await geminiOAuthClient.fetchSnapshot()
            return snapshot
        } catch let error as GeminiOAuthError {
            if case .notFound = error {
                return .empty(provider: .antigravity, source: .agyCLI, status: cliStatus)
            }
            return .empty(provider: .antigravity, source: .oauthAPI, status: error.snapshotStatus)
        } catch {
            return .empty(provider: .antigravity, source: .oauthAPI, status: .requestFailed)
        }
    }

    private func fallbackGeminiCLI(command: String, apiStatus: SnapshotStatus) -> ProviderSnapshot {
        do {
            return try AgyCLIClient.fetchSnapshot(command: command)
        } catch AgyCLIError.commandNotFound {
            return .empty(provider: .antigravity, source: .oauthAPI, status: apiStatus)
        } catch AgyCLIError.notLoggedIn {
            return .empty(provider: .antigravity, source: .agyCLI, status: .notLoggedIn)
        } catch {
            return .empty(provider: .antigravity, source: .agyCLI, status: .requestFailed)
        }
    }

    private func readCodexAuthFallback() async -> CodexUsageSnapshot {
        do {
            return try await authClient.fetchSnapshot()
        } catch let error as AuthJSONError {
            return .empty(provider: .codex, source: .authJSON, status: error.snapshotStatus)
        } catch {
            return .empty(provider: .codex, source: .authJSON, status: .requestFailed)
        }
    }

    private func readAppServer(command: String) async -> CodexUsageSnapshot? {
        do {
            let client = try AppServerClient(command: command)
            try client.initialize()
            let account = try? client.request("account/read")
            let rateLimits = try client.request("account/rateLimits/read")
            let embeddedCredits = rateLimits.unwrappedResult["rateLimitResetCredits"]
                .flatMap(UsageParser.parseResetCredits)
            let credits: UsageCredits?
            if let embeddedCredits {
                credits = embeddedCredits
            } else {
                credits = await authClient.fetchCredits()
            }
            return UsageParser.parseAppServer(
                account: account,
                rateLimits: rateLimits,
                credits: credits
            )
        } catch {
            return nil
        }
    }
}
