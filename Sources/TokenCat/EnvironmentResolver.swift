import Foundation
import Darwin

/// Resolves non-secret provider path variables from the user's shell configuration so a GUI app launched from Finder or as
/// a Login Item picks up overrides like `CODEX_HOME`, `CLAUDE_CONFIG_DIR` and `PATH` without pulling API keys or tokens
/// into memory. Only an explicit allowlist of directory/path variables is ever retained.
enum EnvironmentResolver {
    /// Non-secret directory, database, profile and executable-search variables used by TokenCat providers and LiveLimits.
    static let allowlistedVariables: Set<String> = [
        "CODEX_HOME", "CLAUDE_CONFIG_DIR", "XDG_CONFIG_HOME", "XDG_DATA_HOME",
        "GEMINI_CLI_HOME", "QWEN_RUNTIME_DIR", "QWEN_HOME", "COPILOT_HOME", "AMP_DATA_DIR",
        "CLINE_DIR", "CLINE_DATA_DIR", "CLINE_SESSION_DATA_DIR",
        "PI_CODING_AGENT_DIR", "PI_CONFIG_DIR", "PI_CODING_AGENT_SESSION_DIR",
        "FACTORY_HOME_OVERRIDE", "CURSOR_CONFIG_DIR", "GROK_HOME", "HERMES_HOME",
        "OPENCLAW_STATE_DIR", "OPENCLAW_HOME", "OPENCLAW_PROFILE",
        "GOOSE_PATH_ROOT", "KIMI_CODE_HOME", "KIMI_SHARE_DIR",
        "OPENCODE_DB", "KILO_DB", "MIMOCODE_DB", "MIMOCODE_HOME",
        "TRAEX_SESSIONS_DIR", "OPENCLAUDE_CONFIG_DIR",
        "TOKENCAT_EXTRA_HOMES",
        "PATH",
    ]

    private static let maximumRcBytes = 262_144
    private static let maximumShellOutputBytes = 524_288
    private static let allowedShellPrefixes = ["/bin/", "/usr/bin/", "/usr/local/bin/", "/opt/homebrew/bin/"]

    /// Shared merged environment: process environment immediately augmented with static shell-file exports, and optionally
    /// upgraded asynchronously with the login shell's allowlisted values.
    private static let lock = NSLock()
    private static var cached: [String: String]?

    static func current(home: URL = FileManager.default.homeDirectoryForCurrentUser,
                        processEnv: [String: String] = ProcessInfo.processInfo.environment) -> [String: String] {
        lock.lock()
        if let cached { lock.unlock(); return cached }
        lock.unlock()
        let initial = merged(processEnv: processEnv, home: home, shellEnv: nil)
        lock.lock()
        if cached == nil { cached = initial }
        let result = cached ?? initial
        lock.unlock()
        return result
    }

    /// Probes the user's non-interactive login shell once off the main thread (strictly allowlisted keys, 2 s cap) and
    /// delivers the merged environment if any allowlisted key changed.
    static func refreshFromLoginShellAsync(home: URL = FileManager.default.homeDirectoryForCurrentUser,
                                           processEnv: [String: String] = ProcessInfo.processInfo.environment,
                                           completion: @escaping ([String: String]) -> Void) {
        DispatchQueue.global(qos: .utility).async {
            let probed = probeLoginShell(home: home, processEnv: processEnv)
            guard !probed.isEmpty else { return }
            let next = merged(processEnv: processEnv, home: home, shellEnv: probed)
            lock.lock()
            let changed = cached != next
            cached = next
            lock.unlock()
            if changed { completion(next) }
        }
    }

    /// Priority: explicit non-empty `processEnv` > static shell rc files > login shell probe (allowlisted keys only).
    static func merged(processEnv: [String: String], home: URL, shellEnv: [String: String]?) -> [String: String] {
        var result = processEnv
        let rc = extractFromShellFiles(home: home)
        let probed = shellEnv ?? [:]
        for key in allowlistedVariables {
            if let existing = result[key], !existing.isEmpty {
                // PATH in a macOS GUI app is minimal (/usr/bin:/bin:/usr/sbin:/sbin); append extra shell dirs behind it.
                if key == "PATH", let extra = probed["PATH"] ?? rc["PATH"], !extra.isEmpty {
                    let currentParts = existing.split(separator: ":").map(String.init)
                    var seen = Set(currentParts)
                    let appended = extra.split(separator: ":").map(String.init).filter { !$0.isEmpty && seen.insert($0).inserted }
                    if !appended.isEmpty { result[key] = (currentParts + appended).joined(separator: ":") }
                }
                continue
            }
            if let value = rc[key], !value.isEmpty { result[key] = value }
            else if let value = probed[key], !value.isEmpty { result[key] = value }
        }
        return result
    }

    /// Additional home directories from `TOKENCAT_EXTRA_HOMES` (semicolon or comma separated), excluding `primaryHome`.
    static func extraHomes(primaryHome: URL, environment: [String: String]) -> [URL] {
        guard let raw = environment["TOKENCAT_EXTRA_HOMES"], !raw.isEmpty else { return [] }
        let primary = primaryHome.standardizedFileURL.path
        var seen: Set<String> = [primary]
        var result: [URL] = []
        let separators = CharacterSet(charactersIn: ";,\n\r")
        for token in raw.components(separatedBy: separators) {
            let trimmed = token.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !trimmed.isEmpty, let url = expandPath(trimmed, home: primaryHome) else { continue }
            let path = url.standardizedFileURL.path
            if seen.insert(path).inserted { result.append(url.standardizedFileURL) }
        }
        return result
    }

    /// Pure, read-only parser for static exports in shell config files (`export KEY=VALUE`, `set -gx KEY VALUE`).
    /// Never executes shell code and ignores dynamic command substitutions (`$(...)`, backticks) and non-allowlisted keys.
    static func extractFromShellFiles(home: URL) -> [String: String] {
        let candidates = [
            home.appendingPathComponent(".zshenv"),
            home.appendingPathComponent(".zprofile"),
            home.appendingPathComponent(".zshrc"),
            home.appendingPathComponent(".bash_profile"),
            home.appendingPathComponent(".bashrc"),
            home.appendingPathComponent(".profile"),
            home.appendingPathComponent(".config/fish/config.fish"),
        ]
        var values: [String: String] = [:]
        for file in candidates {
            guard let attrs = try? FileManager.default.attributesOfItem(atPath: file.path),
                  let size = attrs[.size] as? NSNumber, size.intValue > 0, size.intValue <= maximumRcBytes,
                  let data = try? Data(contentsOf: file),
                  let text = String(data: data, encoding: .utf8) else { continue }
            let isFish = file.lastPathComponent == "config.fish"
            for (key, value) in parseShellText(text, home: home, isFish: isFish) {
                values[key] = value
            }
        }
        return values
    }

    /// Parses static allowlisted assignments from shell config text. Exposed internally for checks.
    static func parseShellText(_ text: String, home: URL, isFish: Bool = false) -> [String: String] {
        var values: [String: String] = [:]
        for rawLine in text.split(whereSeparator: \.isNewline) {
            let line = rawLine.trimmingCharacters(in: .whitespaces)
            guard !line.isEmpty, !line.hasPrefix("#") else { continue }
            if isFish {
                guard let (key, val) = parseFishSet(line, home: home), allowlistedVariables.contains(key) else { continue }
                values[key] = val
            } else {
                guard let (key, val) = parsePosixAssignment(line, home: home), allowlistedVariables.contains(key) else { continue }
                values[key] = val
            }
        }
        return values
    }

    private static func parsePosixAssignment(_ line: String, home: URL) -> (String, String)? {
        var body = line
        if body.hasPrefix("export ") {
            body = String(body.dropFirst(7)).trimmingCharacters(in: .whitespaces)
        }
        guard let eq = body.firstIndex(of: "=") else { return nil }
        let key = String(body[..<eq]).trimmingCharacters(in: .whitespaces)
        guard !key.isEmpty, key.allSatisfy({ $0.isLetter || $0.isNumber || $0 == "_" }) else { return nil }
        var raw = String(body[body.index(after: eq)...]).trimmingCharacters(in: .whitespaces)
        // Strip trailing inline comment for unquoted values.
        raw = stripUnquotedComment(raw)
        guard let value = unquoteAndExpand(raw, home: home) else { return nil }
        return (key, value)
    }

    private static func parseFishSet(_ line: String, home: URL) -> (String, String)? {
        guard line.hasPrefix("set ") else { return nil }
        let tokens = line.split(whereSeparator: \.isWhitespace).map(String.init)
        var index = 1
        var exported = false
        while index < tokens.count, tokens[index].hasPrefix("-") {
            if tokens[index].contains("x") { exported = true }
            index += 1
        }
        guard exported, index + 1 < tokens.count else { return nil }
        let key = tokens[index]
        guard allowlistedVariables.contains(key) else { return nil }
        let raw = stripUnquotedComment(tokens[(index + 1)...].joined(separator: " "))
        guard let value = unquoteAndExpand(raw, home: home) else { return nil }
        return (key, value)
    }

    private static func stripUnquotedComment(_ raw: String) -> String {
        var inSingle = false, inDouble = false
        var index = raw.startIndex
        while index < raw.endIndex {
            let ch = raw[index]
            if ch == "'" && !inDouble { inSingle.toggle() }
            else if ch == "\"" && !inSingle { inDouble.toggle() }
            else if ch == "#" && !inSingle && !inDouble {
                if index == raw.startIndex || raw[raw.index(before: index)].isWhitespace {
                    return String(raw[..<index]).trimmingCharacters(in: .whitespaces)
                }
            }
            index = raw.index(after: index)
        }
        return raw.trimmingCharacters(in: .whitespaces)
    }

    private static func unquoteAndExpand(_ raw: String, home: URL) -> String? {
        guard !raw.isEmpty else { return nil }
        let singleQuoted = raw.count >= 2 && raw.first == "'" && raw.last == "'"
        let doubleQuoted = raw.count >= 2 && raw.first == "\"" && raw.last == "\""
        var value = (singleQuoted || doubleQuoted) ? String(raw.dropFirst().dropLast()) : raw
        // Reject dynamic shell expressions; keep only static strings and simple $HOME / ~ expansion.
        if !singleQuoted, value.contains("$(") || value.contains("`") { return nil }
        let homePath = home.path
        if !singleQuoted {
            value = value.replacingOccurrences(of: "${HOME}", with: homePath)
            value = value.replacingOccurrences(of: "$HOME", with: homePath)
            // Skip unknown variable expansions (except $PATH in PATH itself).
            if value.contains("$") { return nil }
        }
        if value == "~" { value = homePath }
        else if value.hasPrefix("~/") { value = homePath + String(value.dropFirst()) }
        return value.isEmpty ? nil : value
    }

    private static func expandPath(_ value: String, home: URL) -> URL? {
        if value == "~" { return home }
        if value.hasPrefix("~/") { return home.appendingPathComponent(String(value.dropFirst(2))) }
        if value.hasPrefix("/") { return URL(fileURLWithPath: value) }
        return nil
    }

    /// Runs `<login-shell> -lc '/usr/bin/env'` with stdin/stderr closed and a strict timeout, retaining ONLY allowlisted keys.
    static func probeLoginShell(home: URL, processEnv: [String: String], timeout: TimeInterval = 2.0) -> [String: String] {
        let candidate = processEnv["SHELL"] ?? "/bin/zsh"
        let shell = allowedShellPrefixes.contains(where: candidate.hasPrefix) && FileManager.default.isExecutableFile(atPath: candidate)
            ? candidate : "/bin/zsh"
        guard FileManager.default.isExecutableFile(atPath: shell) else { return [:] }
        let process = Process(), output = Pipe()
        process.executableURL = URL(fileURLWithPath: shell)
        process.arguments = ["-lc", "/usr/bin/env"]
        process.currentDirectoryURL = home
        process.standardInput = FileHandle.nullDevice
        process.standardOutput = output
        process.standardError = FileHandle.nullDevice
        do { try process.run() } catch { return [:] }
        var collected = Data()
        let lock = NSLock(), done = DispatchSemaphore(value: 0)
        var finished = false
        output.fileHandleForReading.readabilityHandler = { handle in
            let chunk = handle.availableData
            lock.lock()
            defer { lock.unlock() }
            guard !finished else { return }
            if chunk.isEmpty || collected.count + chunk.count > maximumShellOutputBytes {
                if !chunk.isEmpty {
                    let room = max(0, maximumShellOutputBytes - collected.count)
                    collected.append(chunk.prefix(room))
                }
                finished = true
                handle.readabilityHandler = nil
                done.signal()
                return
            }
            collected.append(chunk)
        }
        let timedOut = done.wait(timeout: .now() + timeout) == .timedOut
        lock.lock()
        finished = true
        output.fileHandleForReading.readabilityHandler = nil
        let raw = collected
        lock.unlock()
        if process.isRunning {
            process.terminate()
            let deadline = Date().addingTimeInterval(0.5)
            while process.isRunning && Date() < deadline { usleep(10_000) }
            if process.isRunning { kill(process.processIdentifier, SIGKILL) }
        }
        process.waitUntilExit()
        guard !timedOut else { return [:] }
        return filterEnvOutput(raw)
    }

    static func filterEnvOutput(_ data: Data) -> [String: String] {
        var result: [String: String] = [:]
        let separator: UInt8 = data.contains(0) ? 0 : 10
        for entry in data.split(separator: separator) {
            guard let text = String(data: entry, encoding: .utf8), let eq = text.firstIndex(of: "=") else { continue }
            let key = String(text[..<eq])
            guard allowlistedVariables.contains(key) else { continue }
            let value = String(text[text.index(after: eq)...]).trimmingCharacters(in: .newlines)
            if !value.isEmpty { result[key] = value }
        }
        return result
    }
}
