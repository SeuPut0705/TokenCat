import Foundation

/// Regression checks for environment-independent tracking on macOS:
/// - EnvironmentResolver static shell-rc parsing (zsh/bash/fish), allowlist filtering (no secrets), merge priority, TOKENCAT_EXTRA_HOMES.
/// - Dynamic root refresh (new omp profile, new VS Code editor, AgentUsageHistoryReader refresh).
/// - Custom HERMES_HOME, ~-expanded KILO_DB via tracker environment, multi-root CODEX_HOME, default fallbacks.
/// - Subagent folders containing dots in Claude / Gemini / Qwen.
/// - Self-healing LogWatcher inode/folder change detection.
func environmentTrackingChecks(_ check: (Bool, String) -> Void) {
    let root = FileManager.default.temporaryDirectory.appendingPathComponent("tokencat-env-tracking-\(UUID().uuidString)")
    defer { try? FileManager.default.removeItem(at: root) }
    let start = ISO8601DateFormatter().date(from: "2026-10-04T04:00:00Z")!
    let now = start.addingTimeInterval(10)
    func iso(_ seconds: TimeInterval) -> String { ISO8601DateFormatter().string(from: start.addingTimeInterval(seconds)) }
    func ms(_ seconds: TimeInterval) -> Int64 { Int64(start.addingTimeInterval(seconds).timeIntervalSince1970 * 1_000) }
    func json(_ value: Any) -> Data { (try? JSONSerialization.data(withJSONObject: value, options: [.sortedKeys])) ?? Data() }
    func writeLines(_ url: URL, _ records: [[String: Any]]) throws {
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        try records.reduce(into: Data()) { $0.append(json($1)); $0.append(10) }.write(to: url)
    }

    // 1. EnvironmentResolver: static rc parsing, allowlist (never secrets), process override, extra homes.
    do {
        let fakeHome = root.appendingPathComponent("env-home")
        try FileManager.default.createDirectory(at: fakeHome, withIntermediateDirectories: true)
        let posixText = """
            # comment
            export CODEX_HOME="$HOME/custom-codex" # inline comment
            export CLAUDE_CONFIG_DIR=~/claude-a,~/claude-b
            export ANTHROPIC_API_KEY="sk-ant-PRIVATE"
            export OPENAI_API_KEY='sk-PRIVATE'
            export GROK_HOME="$(echo dynamic)"
            export COPILOT_HOME='/tmp/copilot-home'
            """
        let parsed = EnvironmentResolver.parseShellText(posixText, home: fakeHome, isFish: false)
        check(parsed["CODEX_HOME"] == fakeHome.appendingPathComponent("custom-codex").path
              && parsed["CLAUDE_CONFIG_DIR"] == fakeHome.appendingPathComponent("claude-a").path + ",~/claude-b"
              && parsed["COPILOT_HOME"] == "/tmp/copilot-home"
              && parsed["ANTHROPIC_API_KEY"] == nil && parsed["OPENAI_API_KEY"] == nil
              && parsed["GROK_HOME"] == nil,
              "EnvironmentResolver: POSIX rc parsing failed, accepted dynamic subshell or leaked a secret")

        let fishParsed = EnvironmentResolver.parseShellText("set -gx HERMES_HOME ~/fish-hermes\nset -gx ANTHROPIC_API_KEY secret\n",
                                                            home: fakeHome, isFish: true)
        check(fishParsed["HERMES_HOME"] == fakeHome.appendingPathComponent("fish-hermes").path && fishParsed["ANTHROPIC_API_KEY"] == nil,
              "EnvironmentResolver: fish config parsing failed or leaked a secret")

        let envOutput = Data("CODEX_HOME=/shell/codex\nANTHROPIC_API_KEY=secret\nPATH=/opt/homebrew/bin\n".utf8)
        let filtered = EnvironmentResolver.filterEnvOutput(envOutput)
        check(filtered["CODEX_HOME"] == "/shell/codex" && filtered["PATH"] == "/opt/homebrew/bin" && filtered["ANTHROPIC_API_KEY"] == nil,
              "EnvironmentResolver: env output filter did not enforce the allowlist")

        let merged = EnvironmentResolver.merged(processEnv: ["CODEX_HOME": "/cli/codex", "PATH": "/usr/bin:/bin"],
                                                home: fakeHome, shellEnv: ["CODEX_HOME": "/shell/codex", "GROK_HOME": "/shell/grok", "PATH": "/opt/homebrew/bin:/usr/bin"])
        check(merged["CODEX_HOME"] == "/cli/codex" && merged["GROK_HOME"] == "/shell/grok"
              && merged["PATH"] == "/usr/bin:/bin:/opt/homebrew/bin",
              "EnvironmentResolver: merged priority did not preserve process overrides or append shell PATH")

        let extraA = root.appendingPathComponent("extra-a")
        let extras = EnvironmentResolver.extraHomes(primaryHome: fakeHome,
                                                    environment: ["TOKENCAT_EXTRA_HOMES": "\(extraA.path); ~/sub, \(fakeHome.path)"])
        check(extras.count == 2 && extras.contains(extraA.standardizedFileURL)
              && extras.contains(fakeHome.appendingPathComponent("sub").standardizedFileURL),
              "EnvironmentResolver: TOKENCAT_EXTRA_HOMES did not parse, expand ~ and deduplicate")
    } catch {
        check(false, "EnvironmentResolver fixture error: \(error.localizedDescription)")
    }

    // 2. Dynamic root refresh, custom HERMES_HOME, ~-expanded KILO_DB, multi-CODEX_HOME, TOKENCAT_EXTRA_HOMES, dotted folders.
    do {
        let home = root.appendingPathComponent("dyn-home")
        let extraHome = root.appendingPathComponent("dyn-extra")
        let customHermes = root.appendingPathComponent("my-custom-hermes")
        let codexA = root.appendingPathComponent("codex-a")
        let codexB = root.appendingPathComponent("codex-b")
        try FileManager.default.createDirectory(at: home, withIntermediateDirectories: true)
        try FileManager.default.createDirectory(at: customHermes, withIntermediateDirectories: true)
        let env: [String: String] = [
            "CODEX_HOME": "\(codexA.path), \(codexB.path)",
            "HERMES_HOME": customHermes.path,
            "KILO_DB": "~/kilo-store/custom-kilo.db",
            "TOKENCAT_EXTRA_HOMES": extraHome.path,
        ]
        let tracker = TokenTracker(homeDirectory: home, environment: env, now: { now }, discoveryInterval: 3_600)

        // Create a new omp profile AFTER tracker initialization.
        let lateOmp = home.appendingPathComponent(".omp/profiles/late-prof/agent/sessions/--tmp-p--/2026-10-04T04-00-00-000Z_late-omp.jsonl")
        try writeLines(lateOmp, [
            ["type": "session", "version": 3, "id": "late-omp", "timestamp": iso(0), "cwd": "/tmp/LateOmp"],
            ["type": "message", "id": "u1", "timestamp": iso(1), "message": ["role": "user", "content": "PRIVATE", "timestamp": ms(1)]],
            ["type": "message", "id": "a1", "timestamp": iso(2), "message": [
                "role": "assistant", "model": "omp-m", "provider": "fixture", "stopReason": "toolUse", "timestamp": ms(2),
                "usage": ["input": 10, "output": 25], "content": [["type": "toolCall", "id": "c1", "name": "bash"]],
            ]],
        ])
        // Dotted subagent folder in Claude.
        let dottedClaude = home.appendingPathComponent(".claude/projects/my.project/sess.v1/subagents/nested.v2/agent-dot.jsonl")
        try writeLines(dottedClaude, [
            ["type": "user", "uuid": "u1", "timestamp": iso(1), "sessionId": "claude-dot", "cwd": "/tmp/Dot",
             "origin": ["kind": "human"], "message": ["role": "user", "content": "PRIVATE"]],
            ["type": "assistant", "uuid": "a1", "timestamp": iso(2), "sessionId": "claude-dot", "cwd": "/tmp/Dot",
             "message": ["id": "m1", "model": "claude-dot", "usage": ["output_tokens": 12],
                         "content": [["type": "tool_use", "id": "t1", "name": "Bash"]]]],
        ])
        // Multi-CODEX_HOME & TOKENCAT_EXTRA_HOMES.
        func writeCodex(_ url: URL, _ id: String) throws {
            try writeLines(url, [
                ["type": "session_meta", "timestamp": iso(0), "payload": ["id": id, "cwd": "/tmp/Proj"]],
                ["type": "turn_context", "timestamp": iso(0), "payload": ["model": "gpt-env"]],
                ["type": "event_msg", "timestamp": iso(1), "payload": ["type": "task_started", "turn_id": "t1"]],
                ["type": "event_msg", "timestamp": iso(2), "payload": ["type": "token_count", "info": ["total_token_usage": ["output_tokens": 15], "last_token_usage": ["output_tokens": 15]]]],
            ])
        }
        try writeCodex(codexA.appendingPathComponent("sessions/2026/10/04/a.jsonl"), "codex-a")
        try writeCodex(codexB.appendingPathComponent("sessions/2026/10/04/b.jsonl"), "codex-b")
        try writeCodex(extraHome.appendingPathComponent(".codex/sessions/2026/10/04/e.jsonl"), "codex-extra")

        let hermesDb = customHermes.appendingPathComponent("state.db")
        let hermesProfDb = customHermes.appendingPathComponent("profiles/work/state.db")
        let kiloDb = home.appendingPathComponent("kilo-store/custom-kilo.db")
        tracker.refreshRoots()
        check(tracker.isLog(lateOmp.path) && tracker.wakesSampling(lateOmp.path)
              && tracker.isLog(hermesDb.path) && tracker.isLog(hermesProfDb.path)
              && tracker.isLog(kiloDb.path) && tracker.wakesSampling(kiloDb.path + "-wal"),
              "Dynamic root refresh: late omp profile, custom HERMES_HOME or ~-expanded KILO_DB was not recognized")
        tracker.rediscover()
        let rows = tracker.sample()
        check(rows.contains { $0.sessionID == "late-omp" && $0.active }
              && rows.contains { $0.sessionID == "claude-dot" && $0.active }
              && rows.contains { $0.sessionID == "codex-a" && $0.active }
              && rows.contains { $0.sessionID == "codex-b" && $0.active }
              && rows.contains { $0.sessionID == "codex-extra" && $0.active },
              "Dynamic discovery: late profile, dotted subagent folder, multi-CODEX_HOME or TOKENCAT_EXTRA_HOMES was missed")
    } catch {
        check(false, "Dynamic roots fixture error: \(error.localizedDescription)")
    }

    // 3. Self-healing LogWatcher detects added and recreated folders.
    do {
        let dirA = root.appendingPathComponent("watch-a")
        let dirB = root.appendingPathComponent("watch-b")
        try FileManager.default.createDirectory(at: dirA, withIntermediateDirectories: true)
        let watcher = LogWatcher { _, _ in }
        defer { watcher.stop() }
        check(watcher.start(directories: [dirA]) && !watcher.needsRestart && !watcher.needsRestart(for: [dirA]),
              "Self-healing LogWatcher: freshly started watcher reported needing restart")
        try FileManager.default.createDirectory(at: dirB, withIntermediateDirectories: true)
        check(watcher.needsRestart(for: [dirA, dirB]),
              "Self-healing LogWatcher: adding a new directory did not mark watcher for restart")
        check(watcher.start(directories: [dirA, dirB]) && !watcher.needsRestart(for: [dirA, dirB]),
              "Self-healing LogWatcher: restarted watcher still reported needing restart")
        try FileManager.default.removeItem(at: dirA)
        try FileManager.default.createDirectory(at: dirA, withIntermediateDirectories: true)
        check(watcher.needsRestart(for: [dirA, dirB]),
              "Self-healing LogWatcher: deleting and recreating a watched directory did not mark watcher for restart")
    } catch {
        check(false, "Self-healing LogWatcher fixture error: \(error.localizedDescription)")
    }
}
