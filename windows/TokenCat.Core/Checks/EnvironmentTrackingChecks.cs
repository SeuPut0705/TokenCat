using System.Globalization;
using System.Text;
using System.Text.Json.Nodes;

namespace TokenCat;

/// Regression checks for environment-independent tracking:
/// - EnvironmentResolver allowlist, live registry updates, process override priority, TOKENCAT_EXTRA_HOMES.
/// - Dynamic root refresh (new omp profile, new VS Code editor, AgentUsageHistoryReader refresh).
/// - Custom HERMES_HOME / OPENCODE_DB / KILO_DB (~ expansion + tracker environment), multi-root CODEX_HOME, default fallbacks.
/// - Folders containing dots in Claude / Gemini / Qwen subagents.
/// - Windows case-insensitive root deduplication & NoteChanged matching, NTFS creation-time tunneling identity, self-healing LogWatcher.
/// - WSL discovery (UTF-16LE/UTF-8 parsing, running-distro home scan, stopped-distro safety guard, ResumeCommand, ExplorerPath, LogFilePath).
public static class EnvironmentTrackingChecks
{
    static readonly DateTimeOffset Start = DateTimeOffset.Parse("2026-10-04T04:00:00Z", CultureInfo.InvariantCulture);
    static readonly DateTimeOffset Now = Start.AddSeconds(10);
    static string Iso(double seconds) => Start.AddSeconds(seconds).UtcDateTime.ToString("yyyy-MM-dd'T'HH:mm:ss'Z'", CultureInfo.InvariantCulture);
    static long Ms(double seconds) => Start.AddSeconds(seconds).ToUnixTimeMilliseconds();
    static JsonNode N(string json) => JsonNode.Parse(json)!;

    static void WriteLines(string path, params JsonNode[] records)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        File.WriteAllText(path, string.Concat(records.Select(r => r.ToJsonString() + "\n")));
    }

    static void WriteCodex(string path, string session) => WriteLines(path,
        new JsonObject { ["type"] = "session_meta", ["timestamp"] = Iso(0), ["payload"] = new JsonObject { ["id"] = session, ["cwd"] = "/tmp/Proj" } },
        new JsonObject { ["type"] = "turn_context", ["timestamp"] = Iso(0), ["payload"] = N("""{"model":"gpt-env"}""") },
        new JsonObject { ["type"] = "event_msg", ["timestamp"] = Iso(1), ["payload"] = N("""{"type":"task_started","turn_id":"t1"}""") },
        new JsonObject { ["type"] = "event_msg", ["timestamp"] = Iso(2),
                         ["payload"] = N("""{"type":"token_count","info":{"total_token_usage":{"output_tokens":15},"last_token_usage":{"output_tokens":15}}}""") });

    static void WriteClaude(string path, string session, string cwd = "/tmp/Proj") => WriteLines(path,
        new JsonObject { ["type"] = "user", ["uuid"] = session + "-u", ["timestamp"] = Iso(1), ["sessionId"] = session, ["cwd"] = cwd,
                         ["origin"] = N("""{"kind":"human"}"""), ["message"] = N("""{"role":"user","content":"PRIVATE"}""") },
        new JsonObject { ["type"] = "assistant", ["uuid"] = session + "-a", ["timestamp"] = Iso(2), ["sessionId"] = session, ["cwd"] = cwd,
                         ["message"] = new JsonObject { ["id"] = session + "-m", ["model"] = "claude-env", ["usage"] = N("""{"output_tokens":20}"""),
                             ["content"] = new JsonArray { new JsonObject { ["type"] = "tool_use", ["id"] = session + "-t", ["name"] = "Bash" } } } });

    public static void Run(Action<bool, string> check)
    {
        var root = Path.Combine(Path.GetTempPath(), "tokencat-env-tracking-" + Guid.NewGuid().ToString("N"));
        try
        {
            EnvironmentResolverChecks(root, check);
            DynamicRootsAndProviders(root, check);
            DotFoldersAndCaseAndNtfsIdentity(root, check);
            SelfHealingWatcher(root, check);
            WslDiscoveryChecks(root, check);
        }
        catch (Exception error)
        {
            check(false, $"Environment tracking checks threw {error.GetType().Name}: {error.Message}");
        }
        finally
        {
            try { Directory.Delete(root, true); } catch (Exception) { }
        }
    }

    static void EnvironmentResolverChecks(string root, Action<bool, string> check)
    {
        var clock = Start;
        var proc = new Dictionary<string, string?> { ["CODEX_HOME"] = @"C:\startup-codex", ["CLAUDE_CONFIG_DIR"] = @"C:\cli-override" };
        var user = new Dictionary<string, string?> { ["CODEX_HOME"] = @"C:\startup-codex", ["CLAUDE_CONFIG_DIR"] = @"C:\user-claude", ["ANTHROPIC_API_KEY"] = "PRIVATE_SECRET" };
        var machine = new Dictionary<string, string?> { ["GROK_HOME"] = @"C:\machine-grok", ["OPENAI_API_KEY"] = "PRIVATE_SECRET_2" };
        var live = new EnvironmentResolver.LiveEnvironment(
            process: k => proc.GetValueOrDefault(k),
            user: k => user.GetValueOrDefault(k),
            machine: k => machine.GetValueOrDefault(k),
            expand: v => v,
            clock: () => clock,
            refreshIntervalSeconds: 5);
        check(live.Get("CODEX_HOME") == @"C:\startup-codex"
              && live.Get("CLAUDE_CONFIG_DIR") == @"C:\cli-override"
              && live.Get("GROK_HOME") == @"C:\machine-grok"
              && live.Get("ANTHROPIC_API_KEY") is null
              && live.Get("OPENAI_API_KEY") is null,
              "EnvironmentResolver: allowlist, process override or User/Machine fallback failed, or leaked a secret key");
        // User updates CODEX_HOME and CLAUDE_CONFIG_DIR after startup: inherited CODEX_HOME updates, explicit CLI override stays.
        user["CODEX_HOME"] = @"C:\updated-codex";
        user["CLAUDE_CONFIG_DIR"] = @"C:\updated-claude";
        user["COPILOT_HOME"] = @"C:\new-copilot";
        clock = Start.AddSeconds(6);
        check(live.Get("CODEX_HOME") == @"C:\updated-codex"
              && live.Get("CLAUDE_CONFIG_DIR") == @"C:\cli-override"
              && live.Get("COPILOT_HOME") == @"C:\new-copilot",
              "EnvironmentResolver: post-launch User env update was not picked up, or overwrote an explicit process override");
        // Invalidate forces immediate reload without waiting for the interval.
        user["COPILOT_HOME"] = @"C:\instant-copilot";
        live.Invalidate();
        check(live.Get("COPILOT_HOME") == @"C:\instant-copilot",
              "EnvironmentResolver: Invalidate() did not refresh User/Machine values immediately");

        // TOKENCAT_EXTRA_HOMES splits, expands ~ and excludes primary home.
        var primary = Path.Combine(root, "primary-home");
        var extraA = Path.Combine(root, "extra-a");
        var extraB = Path.Combine(primary, "sub-home");
        var extras = EnvironmentResolver.ExtraHomes(primary, k => k == "TOKENCAT_EXTRA_HOMES" ? $"{extraA}; ~/sub-home, {primary}" : null);
        check(extras.Count == 2 && extras.Contains(Path.GetFullPath(extraA), LimitAccountReader.PathComparer)
              && extras.Contains(Path.GetFullPath(extraB), LimitAccountReader.PathComparer),
              "EnvironmentResolver: TOKENCAT_EXTRA_HOMES did not parse, expand ~ and deduplicate extra homes");
    }

    static void DynamicRootsAndProviders(string root, Action<bool, string> check)
    {
        var home = Path.Combine(root, "dynamic-home");
        var appData = Path.Combine(home, "AppData", "Roaming");
        var extraHome = Path.Combine(root, "extra-home");
        var customHermes = Path.Combine(root, "my-custom-hermes-dir");
        var customKiloDir = Path.Combine(home, "kilo-store");
        var customKiloDb = Path.Combine(customKiloDir, "custom-kilo.db");
        var codexA = Path.Combine(root, "codex-a");
        var codexB = Path.Combine(root, "codex-b");
        Directory.CreateDirectory(home);
        Directory.CreateDirectory(appData);
        Directory.CreateDirectory(customHermes);
        Directory.CreateDirectory(customKiloDir);

        var env = new Dictionary<string, string>
        {
            ["APPDATA"] = appData,
            ["CODEX_HOME"] = $"{codexA}, {codexB}",
            ["HERMES_HOME"] = customHermes,
            ["KILO_DB"] = "~/kilo-store/custom-kilo.db",
            ["TOKENCAT_EXTRA_HOMES"] = extraHome,
        };
        var tracker = new TokenTracker(home, () => Now, discoveryIntervalSeconds: 3_600, environment: k => env.GetValueOrDefault(k));
        var usageReader = new AgentUsageHistoryReader(home, k => env.GetValueOrDefault(k), tracker.AccountReader, tracker.CurrentExtraHomes);

        // Create a new omp profile and a new VS Code editor AFTER tracker construction.
        var lateOmpLog = Path.Combine(home, ".omp", "profiles", "late-prof", "agent", "sessions", "--tmp-p--", "2026-10-04T04-00-00-000Z_late-omp.jsonl");
        WriteLines(lateOmpLog,
            new JsonObject { ["type"] = "session", ["version"] = 3, ["id"] = "late-omp", ["timestamp"] = Iso(0), ["cwd"] = "/tmp/LateOmp" },
            new JsonObject { ["type"] = "message", ["id"] = "u1", ["timestamp"] = Iso(1), ["message"] = new JsonObject { ["role"] = "user", ["content"] = "PRIVATE", ["timestamp"] = Ms(1) } },
            new JsonObject { ["type"] = "message", ["id"] = "a1", ["timestamp"] = Iso(2), ["message"] = new JsonObject
            {
                ["role"] = "assistant", ["model"] = "omp-m", ["provider"] = "fixture", ["stopReason"] = "toolUse", ["timestamp"] = Ms(2),
                ["usage"] = N("""{"input":10,"output":25}"""),
                ["content"] = new JsonArray { new JsonObject { ["type"] = "toolCall", ["id"] = "c1", ["name"] = "bash" } },
            } });
        // Also populate late profile's agent.db to verify AgentUsageHistoryReader picks up new profiles dynamically.
        var lateAgentDb = Path.Combine(home, ".omp", "profiles", "late-prof", "agent", "agent.db");
        using (var db = OpenCodeDatabase.Open(lateAgentDb, create: true))
        {
            db?.Execute("CREATE TABLE usage_history (provider TEXT, account_key TEXT, account_id TEXT, limit_id TEXT, window_label TEXT, used_fraction REAL, recorded_at INTEGER, resets_at INTEGER, email TEXT)");
            db?.Query("INSERT INTO usage_history VALUES ('anthropic', 'k1', 'acc-late', 'anthropic:5h', '5 Hour', 0.33, ?, ?, 'late@example.com')",
                [Ms(2), Ms(3_600)], _ => { });
        }

        // New VS Code editor installed after startup.
        var lateEditorTask = Path.Combine(appData, "LateEditor", "User", "globalStorage", "saoudrizwan.claude-dev", "tasks", "late-cline", "ui_messages.json");
        Directory.CreateDirectory(Path.GetDirectoryName(lateEditorTask)!);
        File.WriteAllText(lateEditorTask, new JsonArray
        {
            new JsonObject { ["ts"] = Ms(1), ["type"] = "say", ["say"] = "text", ["text"] = "PRIVATE" },
            new JsonObject { ["ts"] = Ms(2), ["type"] = "say", ["say"] = "api_req_started", ["text"] = """{"tokensIn":5,"tokensOut":18}""" },
        }.ToJsonString());

        // Custom KILO_DB (~ expanded, non-standard filename) with one active session.
        using (var kiloDb = OpenCodeDatabase.Open(customKiloDb, create: true))
        {
            kiloDb?.Execute("CREATE TABLE session (id TEXT PRIMARY KEY, parent_id TEXT, directory TEXT NOT NULL, title TEXT NOT NULL, agent TEXT, model TEXT, time_updated INTEGER NOT NULL, time_archived INTEGER)");
            kiloDb?.Execute("CREATE TABLE message (id TEXT PRIMARY KEY, session_id TEXT NOT NULL, time_created INTEGER NOT NULL, time_updated INTEGER NOT NULL, data TEXT NOT NULL)");
            kiloDb?.Execute("CREATE TABLE part (id TEXT PRIMARY KEY, message_id TEXT NOT NULL, session_id TEXT NOT NULL, time_created INTEGER NOT NULL, time_updated INTEGER NOT NULL, data TEXT NOT NULL)");
            kiloDb?.Query("INSERT INTO session VALUES ('kilo-1', NULL, '/tmp/KiloProj', 'Kilo test', 'build', NULL, ?, NULL)", [Ms(2)], _ => { });
            kiloDb?.Query("INSERT INTO message VALUES ('m1', 'kilo-1', ?, ?, ?)", [Ms(1), Ms(1), """{"role":"user","time":{"created":1}}"""], _ => { });
            kiloDb?.Query("INSERT INTO message VALUES ('m2', 'kilo-1', ?, ?, ?)",
                [Ms(2), Ms(2), $$$"""{"role":"assistant","parentID":"m1","modelID":"kilo-m","providerID":"p","time":{"created":{{{Ms(2)}}}},"tokens":{"input":10,"output":30,"reasoning":0}}""" ], _ => { });
        }

        // Multi-root CODEX_HOME (comma-separated) + TOKENCAT_EXTRA_HOMES + Windows ~/.hermes & ~/.local/share/goose fallbacks.
        WriteCodex(Path.Combine(codexA, "sessions", "2026", "10", "04", "a.jsonl"), "codex-a");
        WriteCodex(Path.Combine(codexB, "sessions", "2026", "10", "04", "b.jsonl"), "codex-b");
        WriteClaude(Path.Combine(extraHome, ".claude", "projects", "p", "extra.jsonl"), "claude-extra");
        var hermesDb = Path.Combine(customHermes, "state.db");
        var hermesProfileDb = Path.Combine(customHermes, "profiles", "work", "state.db");
        var dotHermesDb = Path.Combine(home, ".hermes", "state.db");
        var xdgGooseDir = Path.Combine(home, ".local", "share", "goose", "sessions");
        Directory.CreateDirectory(xdgGooseDir);
        var xdgGooseDb = Path.Combine(xdgGooseDir, "sessions.db");

        tracker.RefreshRoots();
        check(tracker.IsLog(lateOmpLog) && tracker.WakesSampling(lateOmpLog)
              && tracker.IsLog(lateEditorTask)
              && tracker.IsLog(hermesDb) && tracker.IsLog(hermesProfileDb) && tracker.IsLog(dotHermesDb)
              && tracker.IsLog(xdgGooseDb)
              && tracker.IsLog(customKiloDb) && tracker.WakesSampling(customKiloDb + "-wal"),
              "Dynamic root refresh: newly created omp profile, VS Code editor, custom HERMES_HOME, ~/.hermes, XDG Goose or ~-expanded KILO_DB was not recognized");

        tracker.Rediscover();
        var rows = tracker.Sample();
        check(rows.Any(r => r.SessionID == "late-omp" && r.Active)
              && rows.Any(r => r.SessionID == "late-cline" && r.Active)
              && rows.Any(r => r.SessionID == "codex-a" && r.Active)
              && rows.Any(r => r.SessionID == "codex-b" && r.Active)
              && rows.Any(r => r.SessionID == "claude-extra" && r.Active)
              && rows.Any(r => r.SessionID == "kilo-1" && r.ClientTitle == "Kilo Code"),
              "Dynamic discovery: late profile/editor, multi-CODEX_HOME, TOKENCAT_EXTRA_HOMES or custom KILO_DB session was missing or mislabelled");

        var limits = usageReader.Read(forceRefreshRoots: true);
        check(limits.Claude.Values.Any(u => u.FiveHour?.UsedPercent is > 32 and < 34),
              "AgentUsageHistoryReader did not pick up an omp profile agent.db created after construction");
    }

    static void DotFoldersAndCaseAndNtfsIdentity(string root, Action<bool, string> check)
    {
        var home = Path.Combine(root, "edge-home");
        // Folders containing dots in Claude subagent path.
        var dottedSub = Path.Combine(home, ".claude", "projects", "my.project", "sess.v1", "subagents", "nested.v2", "agent-dot.jsonl");
        WriteClaude(dottedSub, "claude-dot");
        // Folders containing dots in Gemini / Qwen subagents.
        var gemSub = Path.Combine(home, ".gemini", "tmp", "my.repo", "chats", "parent.1", "sub.jsonl");
        WriteLines(gemSub,
            new JsonObject { ["sessionId"] = "gem-dot", ["projectHash"] = "h", ["startTime"] = Iso(0), ["kind"] = "subagent" },
            new JsonObject { ["id"] = "m1", ["type"] = "user", ["timestamp"] = Iso(1), ["content"] = "PRIVATE" },
            new JsonObject { ["id"] = "m2", ["type"] = "gemini", ["timestamp"] = Iso(2), ["model"] = "gemini-dot",
                             ["tokens"] = N("""{"input":10,"output":12,"cached":0,"total":22}"""),
                             ["toolCalls"] = new JsonArray { new JsonObject { ["id"] = "t1", ["name"] = "run_shell_command", ["status"] = "executing" } } });
        var qwenSub = Path.Combine(home, ".qwen", "projects", "my.repo", "subagents", "sess.1", "agent-qdot.jsonl");
        WriteLines(qwenSub,
            new JsonObject { ["uuid"] = "q1", ["sessionId"] = "sess.1", ["type"] = "user", ["isSidechain"] = true, ["timestamp"] = Iso(1),
                             ["message"] = N("""{"role":"user","parts":[{"text":"PRIVATE"}]}""") },
            new JsonObject { ["uuid"] = "q2", ["sessionId"] = "sess.1", ["type"] = "assistant", ["isSidechain"] = true, ["timestamp"] = Iso(2),
                             ["model"] = "qwen-dot",
                             ["usageMetadata"] = N("""{"promptTokenCount":10,"candidatesTokenCount":14,"totalTokenCount":24}"""),
                             ["message"] = N("""{"role":"model","parts":[{"functionCall":{"id":"c1","name":"run_shell_command"}}]}""") });

        // Windows case-insensitive CODEX_HOME duplicate deduplication.
        var codexLog = Path.Combine(home, ".codex", "sessions", "2026", "10", "04", "case.jsonl");
        WriteCodex(codexLog, "case-codex");
        var upperCodex = Path.Combine(home, ".codex").ToUpperInvariant();
        var tracker = new TokenTracker(home, () => Now, discoveryIntervalSeconds: 3_600,
            environment: k => k == "CODEX_HOME" ? upperCodex : null);
        var rows = tracker.Sample();
        check(rows.Any(r => r.Source == TokenSource.Claude && r.SessionID == "claude-dot")
              && rows.Any(r => r.Source == TokenSource.Gemini && r.IsSubagent && r.ParentSessionID == "parent.1")
              && rows.Any(r => r.Source == TokenSource.Qwen && r.IsSubagent && r.ParentSessionID == "sess.1" && r.AgentID == "qdot"),
              "Dot-folder discovery: subagent logs inside folders containing '.' were skipped");
        check(rows.Count(r => r.SessionID == "case-codex") == 1,
              "Case-insensitive roots: mixed-case CODEX_HOME duplicated a Codex session");
        if (OperatingSystem.IsWindows())
        {
            var beforeCount = tracker.TrackedCount;
            tracker.NoteChanged([codexLog.ToUpperInvariant()]);
            check(tracker.TrackedCount == beforeCount && tracker.Sample().Count(r => r.SessionID == "case-codex") == 1,
                  "Windows case-insensitive NoteChanged duplicated a tracked log");
        }

        // NTFS file tunneling simulation: replace a file with a brand-new file that has the EXACT same CreationTimeUtc
        // and larger size; FileIdentity (GetFileInformationByHandle) must still detect replacement and reset the parser!
        var tunnelHome = Path.Combine(root, "tunnel-home");
        var tunnelFile = Path.Combine(tunnelHome, ".codex", "sessions", "2026", "10", "04", "tunnel.jsonl");
        var tempReplacement = Path.Combine(root, "tunnel-replacement.jsonl");
        WriteCodex(tunnelFile, "session-old");
        var originalCreation = File.GetCreationTimeUtc(tunnelFile);
        var tunnelTracker = new TokenTracker(tunnelHome, () => Now, discoveryIntervalSeconds: 3_600, environment: _ => null);
        var firstTunnel = tunnelTracker.Sample().FirstOrDefault();
        // Create a completely separate file (new NTFS file index), bigger than the old one, then preserve CreationTimeUtc.
        WriteLines(tempReplacement,
            new JsonObject { ["type"] = "session_meta", ["timestamp"] = Iso(0), ["payload"] = new JsonObject { ["id"] = "session-new", ["cwd"] = "/tmp/NewProj" } },
            new JsonObject { ["type"] = "turn_context", ["timestamp"] = Iso(0), ["payload"] = N("""{"model":"gpt-new-replaced"}""") },
            new JsonObject { ["type"] = "event_msg", ["timestamp"] = Iso(1), ["payload"] = N("""{"type":"task_started","turn_id":"t-new"}""") },
            new JsonObject { ["type"] = "event_msg", ["timestamp"] = Iso(3),
                             ["payload"] = N("""{"type":"token_count","info":{"total_token_usage":{"output_tokens":99},"last_token_usage":{"output_tokens":99}}}""") });
        File.Delete(tunnelFile);
        File.Move(tempReplacement, tunnelFile);
        File.SetCreationTimeUtc(tunnelFile, originalCreation);
        File.SetLastWriteTimeUtc(tunnelFile, Now.AddSeconds(2).UtcDateTime);
        var afterTunnel = tunnelTracker.Sample().FirstOrDefault();
        check(firstTunnel?.SessionID == "session-old"
              && afterTunnel?.SessionID == "session-new" && afterTunnel?.Model == "gpt-new-replaced" && afterTunnel?.CurrentTurnOutputTokens == 99,
              "NTFS tunneling: replacing a log with preserved CreationTimeUtc and larger size did not reset the cursor");

        // Same tunneling check for LogLineTail directly.
        var tailFile = Path.Combine(root, "tail-tunnel.jsonl");
        var tailReplacement = Path.Combine(root, "tail-tunnel-new.jsonl");
        File.WriteAllText(tailFile, "{\"v\":1}\n");
        var tailCreation = File.GetCreationTimeUtc(tailFile);
        var tail = new LogLineTail(tailFile);
        var seen = new List<string>();
        var resets = 0;
        tail.Read(1024, () => resets++, line => seen.Add(Encoding.UTF8.GetString(line)));
        File.WriteAllText(tailReplacement, "{\"v\":2,\"extra\":\"longer-replacement-line\"}\n");
        File.Delete(tailFile);
        File.Move(tailReplacement, tailFile);
        File.SetCreationTimeUtc(tailFile, tailCreation);
        File.SetLastWriteTimeUtc(tailFile, DateTime.UtcNow.AddSeconds(2));
        tail.Read(1024, () => resets++, line => seen.Add(Encoding.UTF8.GetString(line)));
        check(resets == 1 && seen.Count == 2 && seen[1].Contains("\"v\":2", StringComparison.Ordinal),
              "LogLineTail NTFS tunneling: replacing a log with preserved CreationTimeUtc and larger size did not trigger reset");
    }

    static void SelfHealingWatcher(string root, Action<bool, string> check)
    {
        var dirA = Path.Combine(root, "watch-a");
        var dirB = Path.Combine(root, "watch-b");
        Directory.CreateDirectory(dirA);
        using var watcher = new LogWatcher(_ => { });
        check(watcher.Start([dirA]) && !watcher.NeedsRestart && !watcher.NeedsRestartFor([dirA]),
              "Self-healing LogWatcher: freshly started watcher reported needing restart");
        Directory.CreateDirectory(dirB);
        check(watcher.NeedsRestartFor([dirA, dirB]),
              "Self-healing LogWatcher: adding a new directory did not mark watcher for restart");
        check(watcher.Start([dirA, dirB]) && !watcher.NeedsRestartFor([dirA, dirB]),
              "Self-healing LogWatcher: restarted watcher still reported needing restart");
        // Delete and recreate dirA with a distinct creation time.
        Directory.Delete(dirA, true);
        Directory.CreateDirectory(dirA);
        Directory.SetCreationTimeUtc(dirA, DateTime.UtcNow.AddMinutes(5));
        check(watcher.NeedsRestartFor([dirA, dirB]),
              "Self-healing LogWatcher: deleting and recreating a watched directory did not mark watcher for restart");
    }

    static void WslDiscoveryChecks(string root, Action<bool, string> check)
    {
        // UTF-16LE (default wsl.exe output), UTF-16LE with BOM, and UTF-8 parsing + invalid name rejection.
        var utf16 = Encoding.Unicode.GetBytes("Ubuntu\r\nDebian\r\n../bad\r\n\r\n");
        var utf16Bom = new byte[] { 0xFF, 0xFE }.Concat(Encoding.Unicode.GetBytes("Ubuntu-24.04\r\n")).ToArray();
        var utf8 = Encoding.UTF8.GetBytes("Arch\nUbuntu\n");
        check(WslDiscovery.ParseDistroList(utf16).SequenceEqual(["Ubuntu", "Debian"])
              && WslDiscovery.ParseDistroList(utf16Bom).SequenceEqual(["Ubuntu-24.04"])
              && WslDiscovery.ParseDistroList(utf8).SequenceEqual(["Arch", "Ubuntu"]),
              "WslDiscovery: failed to parse UTF-16LE or UTF-8 distro lists or accepted an unsafe distro name");

        // Simulated running distro root with /home/dev, /home/lost+found, and /root with .claude.
        var distroRoot = Path.Combine(root, "wsl-ubuntu");
        var devHome = Path.Combine(distroRoot, "home", "dev");
        var rootHome = Path.Combine(distroRoot, "root");
        Directory.CreateDirectory(Path.Combine(distroRoot, "home", "lost+found"));
        WriteClaude(Path.Combine(devHome, ".claude", "projects", "-home-dev-app", "wsl-s1.jsonl"), "wsl-s1", "/home/dev/app");
        WriteCodex(Path.Combine(rootHome, ".codex", "sessions", "2026", "10", "04", "root.jsonl"), "wsl-root");

        var running = true;
        var clock = Start;
        var wsl = new WslDiscovery(
            listRunningDistros: () => running ? ["Ubuntu"] : [],
            resolveDistroRoot: d => d == "Ubuntu" ? distroRoot : null,
            clock: () => clock,
            refreshIntervalSeconds: 15);
        var homes = wsl.Homes();
        check(homes.Count == 2 && homes.Contains(devHome) && homes.Contains(rootHome)
              && !homes.Any(h => h.EndsWith("lost+found", StringComparison.OrdinalIgnoreCase)),
              "WslDiscovery: UserHomesInRoot did not list /home/* and /root or included lost+found");

        // Running distro is accessible; stopped distro is rejected without touching the filesystem.
        var wslUncPath = @"\\wsl.localhost\Ubuntu\home\dev\.claude\projects\-home-dev-app\wsl-s1.jsonl";
        var otherUncPath = @"\\wsl.localhost\Fedora\home\dev\.claude\projects\p\s.jsonl";
        check(wsl.IsAccessible(wslUncPath) && !wsl.IsAccessible(otherUncPath) && wsl.IsAccessible(Path.Combine(root, "local.jsonl")),
              "WslDiscovery: IsAccessible did not guard stopped or unknown WSL distros");

        var localHome = Path.Combine(root, "win-home");
        Directory.CreateDirectory(localHome);
        var tracker = new TokenTracker(localHome, () => Now, discoveryIntervalSeconds: 0, environment: _ => null,
            extraHomes: () => wsl.Homes(), pathAccessible: wsl.IsAccessible);
        var wslRows = tracker.Sample();
        check(wslRows.Any(r => r.SessionID == "wsl-s1" && r.Active) && wslRows.Any(r => r.SessionID == "wsl-root" && r.Active),
              "WslDiscovery: TokenTracker did not track sessions inside running WSL distro homes");

        // Stopping the distro removes it from activeDistros after refresh.
        running = false;
        clock = Start.AddSeconds(20);
        check(wsl.Homes().Count == 0 && !wsl.IsAccessible(wslUncPath),
              "WslDiscovery: stopped distro remained accessible after refresh");

        // WSL SessionPresentation: ResumeCommand, ExplorerPath, LogFilePath.
        var wslReading = new TokenReading(TokenSource.Claude, "claude://wsl.localhost/Ubuntu/home/dev/.claude/projects/-home-dev-app/wsl-s1.jsonl")
        {
            SessionID = "wsl-s1",
            ProjectPath = "/home/dev/app",
            Active = true,
            LastActivity = Now,
        };
        var mntReading = wslReading with { ProjectPath = "/mnt/c/work/repo" };
        check(SessionPresentation.ResumeCommand(wslReading) == "wsl -d Ubuntu --cd '/home/dev/app' -- claude --resume wsl-s1"
              && WslDiscovery.ExplorerPath("Ubuntu", "/home/dev/app") == @"\\wsl.localhost\Ubuntu\home\dev\app"
              && WslDiscovery.ExplorerPath("Ubuntu", "/mnt/c/work/repo") == @"C:\work\repo"
              && SessionPresentation.LogFilePath(wslReading, localHome) == @"\\wsl.localhost\Ubuntu\home\dev\.claude\projects\-home-dev-app\wsl-s1.jsonl"
              && SessionPresentation.RowActions(mntReading, localHome).Any(a => a.Reveal == @"C:\work\repo")
              && SessionPresentation.RowActions(wslReading, localHome).Any(a => a.Reveal == @"\\wsl.localhost\Ubuntu\home\dev\app"),
              "WSL SessionPresentation: resume command, Explorer path mapping or log file path was wrong");
    }
}
