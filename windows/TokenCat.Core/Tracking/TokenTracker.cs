using System.Buffers;
using System.Globalization;
using System.Security;

namespace TokenCat;

/// Passive, bounded log reader. It never changes any client's configuration or saves transcripts.
/// Which clients and logs it reads comes from the provider registry (`TokenProvider.All`).
/// Not thread-safe, like the Swift original: one caller runs NoteChanged and Sample.
public sealed class TokenTracker
{
    public const double RecentOutputWindow = 600;
    /// Readers kept past the discovery caps by `IsRecent`, most recently active first.
    public const int RetentionLimit = 256;
    readonly string home;
    readonly Func<string, string?> environment;
    readonly IReadOnlyList<TokenProvider> providers;
    readonly Func<DateTimeOffset> clock;
    readonly Func<IReadOnlyList<string>>? extraHomesProvider;
    readonly Func<string, bool>? pathAccessible;
    public LimitAccountReader AccountReader { get; }
    readonly int initialTailBytes;
    readonly double discoveryInterval;
    DateTimeOffset? lastDiscovery;
    /// A tracked log: its reader, its row id ("<source>:<path relative to home>") and the clone client whose root holds it.
    /// Both are fixed by the path, so they are computed when the reader opens, not on every sample.
    sealed record Tracked(TokenSource Source, ITokenLogReader Reader, string Id, string? Client);
    Dictionary<string, Tracked> files = new(LimitAccountReader.PathComparer);
    readonly record struct LogAccountKey(string Id, string? SessionID);
    /// `Path`: the log the row came from; a pin is dropped when discovery drops that log's reader.
    sealed record PinnedLogAccount(LimitAccount Account, DateTimeOffset? LimitsNotBefore, string Path);
    readonly Dictionary<LogAccountKey, PinnedLogAccount> pinnedLogAccounts = [];
    readonly List<CodexThreadNames> refreshedIndexes = [];
    /// Every log the last discovery listed, inside the caps or not: a write to one the caps left out opens its reader
    /// directly (it is now the newest), instead of rerunning discovery on each file event.
    HashSet<string> known = new(LimitAccountReader.PathComparer);
    /// Immutable snapshot of provider/clone root prefixes and OpenCode DB overrides, rebuilt dynamically on root refresh
    /// and swapped atomically so `LogWatcher` threads read it lock-free.
    sealed record RootSnapshot(
        (string[] Prefixes, TokenSource Source, TokenLogFormat Format)[] LogRoots,
        (string[] Prefixes, string Name)[] ClientRoots,
        IReadOnlyList<(string Path, OpenCodeApp App)> OpenCodeOverrides,
        IReadOnlyList<string> ExtraHomes);
    volatile RootSnapshot snapshot = new([], [], [], []);

    public TokenTracker(string home, Func<DateTimeOffset>? now = null, int initialTailBytes = 1_048_576, double discoveryIntervalSeconds = 60,
        Func<string, string?>? environment = null, IReadOnlyList<TokenProvider>? providers = null,
        Func<IReadOnlyList<string>>? extraHomes = null, Func<string, bool>? pathAccessible = null)
    {
        this.home = Path.TrimEndingDirectorySeparator(Path.GetFullPath(home));
        this.environment = environment ?? EnvironmentResolver.Lookup;
        this.providers = providers ?? TokenProvider.All;
        extraHomesProvider = extraHomes;
        this.pathAccessible = pathAccessible;
        AccountReader = new LimitAccountReader(this.home, this.environment, CurrentExtraHomes);
        clock = now ?? (() => DateTimeOffset.UtcNow);
        this.initialTailBytes = Math.Max(128, initialTailBytes);
        discoveryInterval = discoveryIntervalSeconds;
        RefreshRoots();
    }

    internal IReadOnlyList<string> CurrentExtraHomes()
    {
        var seen = new HashSet<string>(LimitAccountReader.PathComparer) { home };
        var result = new List<string>();
        void Add(IEnumerable<string> items)
        {
            foreach (var item in items)
            {
                if (string.IsNullOrWhiteSpace(item)) continue;
                string normalized;
                try { normalized = Path.TrimEndingDirectorySeparator(Path.GetFullPath(item)); }
                catch (Exception) { continue; }
                if (seen.Add(normalized)) result.Add(normalized);
            }
        }
        Add(EnvironmentResolver.ExtraHomes(home, environment));
        if (extraHomesProvider is not null) Add(extraHomesProvider());
        return result;
    }

    /// Recomputes watched provider prefixes, clone prefixes and env-derived DB overrides so newly created profiles,
    /// editors, symlinks, environment changes and running WSL distros take effect immediately without restart.
    public void RefreshRoots()
    {
        var extras = CurrentExtraHomes();
        var realHome = LimitAccountReader.RealPath(home);
        string[] Prefixes(Func<string, Func<string, string?>, IReadOnlyList<string>> roots, bool includeExtras = true)
        {
            var all = roots(home, environment).Concat(roots(realHome, environment));
            if (includeExtras)
                foreach (var extra in extras) all = all.Concat(roots(extra, _ => null));
            return [.. all.SelectMany(LimitAccountReader.Prefixes).Distinct(LimitAccountReader.PathComparer)];
        }
        var logRoots = providers.Where(provider => provider.Format is not null).Select(provider => (
            provider.AllRoots(home, environment, extras).Concat(provider.AllRoots(realHome, environment))
                .SelectMany(LimitAccountReader.Prefixes).Distinct(LimitAccountReader.PathComparer).ToArray(),
            provider.Source, provider.Format!)).ToArray();
        var read = providers.Where(provider => provider.Format is not null).Select(provider => provider.Source).ToHashSet();
        var clientRoots = TokenClientRoots.All.Where(clone => read.Contains(clone.Source))
            .Select(clone => (Prefixes(clone.Roots), clone.ClientName)).ToArray();
        var overrides = OpenCodeApp.OverridesFor(home, environment);
        snapshot = new(logRoots, clientRoots, overrides, extras);
    }

    /// Candidate roots of every client with a parser, for `LogWatcher`; the watcher and the folder check keep the existing ones.
    public IReadOnlyList<string> WatchedDirectories
    {
        get
        {
            var extras = CurrentExtraHomes();
            var seen = new HashSet<string>(LimitAccountReader.PathComparer);
            return [.. providers.Where(provider => provider.Format is not null)
                .SelectMany(provider => provider.AllRoots(home, environment, extras)).Where(seen.Add)];
        }
    }

    /// Clients whose data folder exists, read or not. Touches only the file system, never tracker state.
    public IReadOnlySet<TokenSource> DetectedSources()
    {
        var extras = CurrentExtraHomes();
        return providers.Where(provider => provider.ExistingRoots(home, environment, extras).Count > 0)
            .Select(provider => provider.Source).ToHashSet();
    }

    /// Whether a changed path is a log some client's format would list: under one of that client's roots (Windows paths are
    /// matched with `/`, case-insensitively) and accepted by its `IsLog`. A Claude workflow journal is then never a Codex log.
    /// Uses only the latest immutable snapshot, so any thread may ask.
    public bool IsLog(string path) => LogRoot(path, snapshot) is not null;

    /// Whether a file event should wake a sample: a log, or the `-wal` journal of a database log (OpenCode writes its changes
    /// there until a checkpoint). Other files under the watched roots wait for the 1 s tick. Any thread may ask.
    public bool WakesSampling(string path) =>
        IsLog(path) || (path.EndsWith("-wal", StringComparison.OrdinalIgnoreCase) && IsLog(path[..^4]));

    static (string[] Prefixes, TokenSource Source, TokenLogFormat Format)? LogRoot(string path, RootSnapshot snap)
    {
        var normalized = path.Replace('\\', '/');
        foreach (var root in snap.LogRoots)
        {
            if (!root.Prefixes.Any(prefix => normalized.StartsWith(prefix, StringComparison.OrdinalIgnoreCase))) continue;
            var matches = root.Source == TokenSource.Hermes ? HermesLog.IsDatabase(path, root.Prefixes)
                : root.Source == TokenSource.OpenCode ? OpenCodeLog.IsDatabase(path, snap.OpenCodeOverrides)
                : root.Format.IsLog(path);
            if (matches) return root;
        }
        return null;
    }

    /// File-system events name changed paths. A log discovery has not seen triggers discovery on the next sample; one it listed
    /// but the caps left out is opened now, so the periodic rescan only catches what events missed.
    public void NoteChanged(IEnumerable<string> paths)
    {
        var snap = snapshot;
        foreach (var raw in paths)
        {
            var path = NormalizePath(raw);
            if (files.ContainsKey(path) || LogRoot(path, snap) is not { } root) continue;
            if (known.Contains(path)) files[path] = Track(path, root.Source, root.Format, snap);
            else lastDiscovery = null;
        }
    }

    static string NormalizePath(string path)
    {
        try { return Path.GetFullPath(path); }
        catch (Exception) { return path; }
    }

    /// Runs discovery on the next sample: a client folder appeared, and logs written before it was watched raised no event.
    public void Rediscover() => lastDiscovery = null;

    /// Logs with an open reader.
    public int TrackedCount => files.Count;
    /// Account pins held for rows of tracked logs (C4a's bound).
    internal int PinnedAccountCount => pinnedLogAccounts.Count;

    Tracked Track(string path, TokenSource source, TokenLogFormat format, RootSnapshot snap)
    {
        var comparison = OperatingSystem.IsWindows() ? StringComparison.OrdinalIgnoreCase : StringComparison.Ordinal;
        var relative = path.Length > home.Length + 1 && path.StartsWith(home, comparison) && path[home.Length] is '/' or '\\'
            ? path[(home.Length + 1)..] : path;
        var normalized = path.Replace('\\', '/');
        var client = snap.ClientRoots.FirstOrDefault(root => root.Prefixes.Any(prefix => normalized.StartsWith(prefix, StringComparison.OrdinalIgnoreCase))).Name;
        var reader = source == TokenSource.OpenCode
            ? new OpenCodeLog(path, OpenCodeApp.Of(path, snap.OpenCodeOverrides)?.Client)
            : format.Open(path);
        return new Tracked(source, reader, $"{source.Id}:{relative.Replace('\\', '/')}", client);
    }

    public List<TokenReading> Sample()
    {
        var now = clock();
        if (lastDiscovery is not { } last || (now - last).TotalSeconds >= discoveryInterval)
        {
            Discover(now);
            lastDiscovery = now;
        }
        AccountReader.Refresh(now);
        // Every Codex reader of one Codex home shares its thread-name index: one stat of it per sample, not one per rollout.
        // An index that throws keeps its previous names, like a reader that throws below.
        refreshedIndexes.Clear();
        foreach (var file in files.Values)
            if (file.Reader is TokenFileCursor { ThreadNames: { } index } && !refreshedIndexes.Contains(index))
            {
                refreshedIndexes.Add(index);
                try { index.Refresh(); }
                catch (Exception) { }
            }
        // One reader that throws (a corrupt or hostile log) keeps its previous state and rows; the others still report.
        // Skip paths whose backing environment stopped (for example a stopped WSL distro) without probing them.
        foreach (var (path, file) in files)
        {
            if (pathAccessible is not null && !pathAccessible(path)) continue;
            try { file.Reader.Read(initialTailBytes, now); }
            catch (Exception) { }
        }
        var readings = new List<TokenReading>(files.Count);
        foreach (var (path, file) in files)
        {
            List<TokenReading> rows;
            try { rows = [.. file.Reader.Readings(file.Id, now)]; }
            catch (Exception) { continue; }
            var client = file.Client;
            foreach (var original in rows)
            {
                var row = client is null ? original : original with { ClientName = original.ClientName ?? client, RateLimit = null };
                LimitAccount? account = null, limitAccount = null;
                if (row.Source == TokenSource.Omp)
                {
                    account = AccountReader.Account(path, row.Source, row.Model, row.CredentialPins, row.CredentialIDs);
                    limitAccount = account;
                }
                else if (row.Source is TokenSource.Claude or TokenSource.Codex)
                {
                    var key = new LogAccountKey(row.Id, row.SessionID);
                    if (!pinnedLogAccounts.TryGetValue(key, out var pinned)
                        && AccountReader.ObservedAccount(row.Source, path) is { Account: { } observedAccount } root
                        && (root.SwitchedAt is not { } switchedAt || (row.LastActivity ?? DateTimeOffset.MinValue) >= switchedAt))
                    {
                        pinned = new PinnedLogAccount(observedAccount, root.SwitchedAt, path);
                        pinnedLogAccounts[key] = pinned;
                    }
                    account = pinned?.Account;
                    if (row.RateLimit is { } limit && pinned is not null
                        && (pinned.LimitsNotBefore is not { } cutoff || limit.RecordedAt >= cutoff))
                        limitAccount = pinned.Account;
                }
                // Most rows carry neither an account nor a limit: no copy for them.
                readings.Add(ReferenceEquals(row.LimitAccount, account) && row.RateLimit is null
                    ? row
                    : row with { LimitAccount = account, RateLimit = row.RateLimit is { } rateLimit ? rateLimit with { Account = limitAccount } : null });
            }
        }
        readings.Sort((a, b) =>
            a.Active != b.Active ? (a.Active ? -1 : 1)
            : a.LastActivity != b.LastActivity ? (b.LastActivity ?? DateTimeOffset.MinValue).CompareTo(a.LastActivity ?? DateTimeOffset.MinValue)
            : string.CompareOrdinal(a.Id, b.Id));
        return readings;
    }

    void Discover(DateTimeOffset now)
    {
        RefreshRoots();
        var snap = snapshot;
        var discovery = new TokenDiscovery(now, snap.OpenCodeOverrides);
        var retained = new HashSet<string>(LimitAccountReader.PathComparer);
        foreach (var provider in providers)
        {
            if (provider.Format is not { } format) continue;
            var roots = provider.ExistingRoots(home, environment, snap.ExtraHomes);
            if (roots.Count == 0) continue;
            foreach (var rawPath in format.Files(roots, discovery))
            {
                var path = NormalizePath(rawPath);
                retained.Add(path);
                if (!files.ContainsKey(path)) files[path] = Track(path, provider.Source, format, snap);
            }
        }
        known = discovery.Known;
        // A quiet session in a turn, or logged within the hour, is not evicted by a burst of newer subagent logs; re-adding it
        // later would restart from a bounded tail. Only these count against their own limit, open turns and the most recently
        // active first, so listing more clients never crowds them out.
        var kept = files
            .Where(pair => !retained.Contains(pair.Key)
                && (pathAccessible is null || pathAccessible(pair.Key))
                && pair.Value.Reader.IsRecent(now) && File.Exists(pair.Key))
            .Select(pair =>
            {
                List<TokenReading> rows;
                try { rows = [.. pair.Value.Reader.Readings(pair.Key, now)]; }
                catch (Exception) { rows = []; }
                return (Path: pair.Key, Active: rows.Any(row => row.Active), Last: rows.Max(row => row.LastActivity) ?? DateTimeOffset.MinValue);
            })
            .OrderByDescending(candidate => candidate.Active).ThenByDescending(candidate => candidate.Last)
            .ThenBy(candidate => candidate.Path, StringComparer.Ordinal)
            .Take(RetentionLimit);
        foreach (var candidate in kept) retained.Add(candidate.Path);
        files = files.Where(pair => retained.Contains(pair.Key)).ToDictionary(LimitAccountReader.PathComparer);
        // A dropped reader's rows are gone; so are their account pins (identity stays memory-only and bounded by the files).
        foreach (var (key, pin) in pinnedLogAccounts.ToArray())
            if (!files.ContainsKey(pin.Path)) pinnedLogAccounts.Remove(key);
    }
}

public sealed partial record TokenLogFormat
{
    public static readonly TokenLogFormat Codex = new(CodexFiles, path => path.EndsWith(".jsonl", StringComparison.Ordinal),
        path => new TokenFileCursor(path, TokenSource.Codex));

    public static readonly TokenLogFormat Claude = new(ClaudeFiles, path =>
    {
        // Workflow journals and other side files under subagents/ are never tracked, nor set-aside transcripts.
        // Windows paths are matched with `/`.
        var normalized = path.Replace('\\', '/');
        var name = normalized[(normalized.LastIndexOf('/') + 1)..];
        return path.EndsWith(".jsonl", StringComparison.Ordinal) && !name.Contains(".orphaned-", StringComparison.Ordinal)
            && (!normalized.Contains("/subagents/", StringComparison.Ordinal) || name.StartsWith("agent-", StringComparison.Ordinal));
    }, path => new TokenFileCursor(path, TokenSource.Claude));

    static bool IsJsonl(FileSystemInfo entry) => Path.GetExtension(entry.Name) == ".jsonl";
    static IOrderedEnumerable<FileSystemInfo> Descending(IEnumerable<FileSystemInfo> entries) =>
        entries.OrderByDescending(entry => entry.Name, StringComparer.Ordinal);

    static List<string> CodexFiles(IReadOnlyList<string> roots, TokenDiscovery discovery)
    {
        // A resumed conversation stays in its original UTC date directory. Select by file
        // modification time across date directories, without reading transcript bodies here.
        var found = new List<FileSystemInfo>();
        foreach (var root in roots)
        {
            var years = TokenDiscovery.Children(root)
                .Where(entry => long.TryParse(entry.Name, NumberStyles.AllowLeadingSign, CultureInfo.InvariantCulture, out _));
            foreach (var year in Descending(years))
                foreach (var month in Descending(TokenDiscovery.Children(year.FullName)))
                    foreach (var day in Descending(TokenDiscovery.Children(month.FullName)))
                        found.AddRange(TokenDiscovery.Children(day.FullName).Where(IsJsonl));
        }
        return discovery.Recent(found);
    }

    static List<string> ClaudeFiles(IReadOnlyList<string> roots, TokenDiscovery discovery)
    {
        var main = new List<FileSystemInfo>();
        var subagents = new List<FileSystemInfo>();
        foreach (var entry in roots.SelectMany(TokenDiscovery.Children))
        {
            // Qoder's SharedClientCache keeps transcripts directly in its root, without project folders.
            if (IsJsonl(entry)) { main.Add(entry); continue; }
            var entries = TokenDiscovery.Children(entry.FullName);
            main.AddRange(entries.Where(IsJsonl));
            foreach (var session in entries.OfType<DirectoryInfo>())
                subagents.AddRange(ClaudeSubagentFiles(Path.Combine(session.FullName, "subagents"), 2));
        }
        // `<session>.orphaned-<time>-<suffix>.jsonl` is a transcript Claude Code set aside; it is no session.
        main.RemoveAll(entry => entry.Name.Contains(".orphaned-", StringComparison.Ordinal));
        // Workflow agents create many files; they get their own cap so main sessions stay visible.
        return [.. discovery.Recent(main), .. discovery.Recent(subagents, discovery.Now.UtcDateTime.AddHours(-1))];
    }

    static List<FileSystemInfo> ClaudeSubagentFiles(string directory, int remainingDepth)
    {
        var entries = TokenDiscovery.Children(directory);
        var found = entries.Where(entry => IsJsonl(entry) && entry.Name.StartsWith("agent-", StringComparison.Ordinal)).ToList();
        if (remainingDepth > 0)
            foreach (var child in entries.OfType<DirectoryInfo>()) found.AddRange(ClaudeSubagentFiles(child.FullName, remainingDepth - 1));
        return found;
    }
}

sealed class TokenFileCursor(string path, TokenSource source) : ITokenLogReader
{
    public string Path { get; } = path;
    public TokenLogParser Parser { get; private set; } = NewParser(path, source);
    /// Claude subagent type from `<log>.meta.json`; only `agentType` is kept.
    public string? SidecarRole { get; private set; }
    /// Codex: the thread-name index of this rollout's Codex home; the tracker refreshes it once a sample, before the reads.
    public CodexThreadNames? ThreadNames { get; } = source == TokenSource.Codex ? CodexThreadNames.ForRollout(path) : null;
    long offset;
    long creationTicks;
    long lastWriteTicks;
    FileIdentity? fileIdentity;
    bool initialized;
    readonly LogLineAssembler lines = new();
    const int MaximumLineBytes = LogLineAssembler.MaximumLineBytes;
    const FileShare Sharing = FileShare.ReadWrite | FileShare.Delete; // rule 8: never block the writer's appends or renames

    /// The sidecar may be written after the log, so it is retried while the log grows.
    /// Its other keys (task description, worktree path) are never kept.
    void ReadSidecar()
    {
        if (SidecarRole is not null || Parser.Source != TokenSource.Claude || !Parser.IsSubagent) return;
        var sidecar = System.IO.Path.ChangeExtension(Path, ".meta.json");
        try
        {
            if (new FileInfo(sidecar) is not { Exists: true, Length: <= 16_384 }) return;
            using var stream = new FileStream(sidecar, FileMode.Open, FileAccess.Read, Sharing);
            var data = new byte[stream.Length];
            stream.ReadExactly(data);
            SidecarRole = TokenLogParser.Label(TokenLogParser.Record(data)?.Field("agentType"));
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException) { }
    }

    /// Codex names each rollout after its own thread; a forked log also carries the parent's
    /// session_meta, so the filename decides which one is this log's identity.
    static TokenLogParser NewParser(string path, TokenSource source)
    {
        var name = System.IO.Path.GetFileNameWithoutExtension(path);
        var suffix = name.Length > 36 ? name[^36..] : name;
        var ownSession = source == TokenSource.Codex && Guid.TryParseExact(suffix, "D", out _) ? suffix.ToLowerInvariant() : null;
        return new TokenLogParser(source, source == TokenSource.Claude && path.Replace('\\', '/').Contains("/subagents/", StringComparison.Ordinal),
            ownSession);
    }

    public bool IsRecent(DateTimeOffset now) => Parser.IsRecent(now);

    /// One row once the log showed activity, none before.
    public IEnumerable<TokenReading> Readings(string id, DateTimeOffset now)
    {
        var parser = Parser;
        if (parser.LastActivity is null) return [];
        var completion = parser.Completion;
        var tool = parser.RunningTool;
        return [new TokenReading(parser.Source, id)
        {
            SessionID = parser.SessionID,
            ParentSessionID = parser.ParentSessionID,
            AgentID = parser.AgentID,
            Project = parser.Project,
            Title = ThreadNames is { } names ? names.Name(parser.SessionID) : parser.Title,
            ProjectPath = parser.ProjectPath,
            IsSubagent = parser.IsSubagent,
            AgentRole = SidecarRole ?? parser.AgentRole,
            Effort = parser.Effort,
            LastTurnDurationSeconds = parser.LastTurnDuration,
            ToolName = tool?.Name,
            ToolCategory = tool is { } running ? running.Name is { } name ? TokenLogParser.Category(name) : ToolCategory.Other : null,
            Retry = parser.Retry,
            RateLimit = parser.RateLimit,
            Context = parser.Context,
            Model = parser.Model ?? completion?.Model,
            LastActivity = parser.LastActivity,
            LastLogAt = parser.LastLogAt,
            MeasurementAt = completion?.FinishedAt ?? parser.LastActivity,
            Active = parser.IsActive(now),
            ActivityState = parser.ActivityState(now),
            CurrentTurnStartedAt = parser.CurrentTurnStartedAt,
            CurrentTurnOutputTokens = parser.CurrentTurnOutputTokens,
            LastOutputAt = parser.LastOutputAt,
            LastOutputDelta = parser.LastOutputDelta,
            RequestIDs = parser.RequestIDsSnapshot,
            RecentOutputs = [.. parser.RecentOutputs.Where(e => (now - e.At).TotalSeconds is >= -5 and <= TokenTracker.RecentOutputWindow)],
            SampledAt = now,
            // Output of the last fully observed completed turn; its duration is a separate field.
            LastOutputTokens = completion?.Output,
        }];
    }

    public void Read(int tailLimit, DateTimeOffset now)
    {
        // A future record (one bad timestamp, or the clock set back) must not keep later records filtered or a live turn stale.
        Parser.Clamp(now.AddSeconds(5));
        // A fresh attribute query every tick, never enumeration data: NTFS updates a directory entry's size lazily while
        // a writer keeps the file open (rule 8). True NTFS file identity (`FileIdentity`) defeats creation-time tunneling.
        var info = new FileInfo(Path);
        if (!info.Exists) return;
        var size = info.Length;
        var currentCreation = info.CreationTimeUtc.Ticks;
        var currentWrite = info.LastWriteTimeUtc.Ticks;
        if (initialized && (creationTicks != currentCreation || size < offset))
            ResetCursor();
        // Unchanged logs are polled every tick; avoid reopening them when size, write time and creation time all match.
        if (initialized && size == offset && lastWriteTicks == currentWrite) return;
        ReadSidecar();
        try
        {
            using var handle = new FileStream(Path, FileMode.Open, FileAccess.Read, Sharing, bufferSize: 0);
            var currentIdentity = FileIdentity.FromHandle(handle.SafeFileHandle, currentCreation);
            if (initialized && fileIdentity is { } knownIdentity && knownIdentity != currentIdentity)
                ResetCursor();
            if (!initialized)
            {
                // Recover identity metadata missed by a tail. This bounded header never replays
                // token counts, lifecycle events, models or conversation content into parser state.
                if (size > tailLimit)
                {
                    var header = new byte[65_536];
                    var read = LogLineTail.ReadAt(handle, 0, header);
                    var start = 0;
                    while (start < read && header.AsSpan(start, read - start).IndexOf((byte)10) is var length and >= 0)
                    {
                        Parser.ConsumeMetadata(header.AsSpan(start, length));
                        start += length + 1;
                    }
                }
                if (Parser.Source == TokenSource.Codex && size > tailLimit) RestoreCodexMetadata(handle, size);
                offset = size > tailLimit ? size - tailLimit : 0;
                var dropFirst = offset > 0;
                // An open Claude turn that began before the tail is read from its human input,
                // so the whole turn's output is counted rather than reported as unknown.
                if (Parser.Source == TokenSource.Claude && offset > 0 && ClaudeTurnStart(handle, size) is { } turnStart && turnStart < offset)
                {
                    offset = turnStart;
                    dropFirst = false;
                }
                lines.Restart(dropFirst);
                creationTicks = currentCreation;
                fileIdentity = currentIdentity;
                initialized = true;
            }
            lastWriteTicks = currentWrite;
            // An oversized tool result still names the call it completes near its start.
            if (size > offset) LogLineTail.ReadForward(handle, ref offset, size, tailLimit, lines, Parser.Consume, Parser.ConsumeOversizedPrefix);
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException) { }
    }

    void ResetCursor()
    {
        offset = 0;
        initialized = false;
        fileIdentity = null;
        lines.Restart(dropFirst: false);
        Parser = NewParser(Path, Parser.Source);
    }

    /// Bytes held for an unfinished line (LogLineAssembler's bound).
    internal (long Length, long Capacity) PendingLine => lines.Pending;

    /// Finds the newest human input of a still-open turn within the last 16 MB.
    /// A completion marker found first means the latest turn is closed and the tail suffices.
    long? ClaudeTurnStart(FileStream handle, long size)
    {
        long? found = null;
        try
        {
            ScanLinesBackward(handle, size, size > 16_777_216 ? size - 16_777_216 : 0, (line, lineOffset) =>
            {
                switch (Parser.ClaudeTurnBoundary(line))
                {
                    case TokenLogParser.TurnBoundary.Start: found = lineOffset; return true;
                    case TokenLogParser.TurnBoundary.End: return true;
                    default: return false;
                }
            });
        }
        catch (IOException) { }
        return found;
    }

    /// A line found by `ScanLinesBackward` and its file offset; true stops the scan. The span is valid only during the call.
    internal delegate bool BackwardLine(ReadOnlySpan<byte> line, long offset);

    /// Visits complete lines newest first. Lines over `MaximumLineBytes` (the forward limit; a prompt with a pasted image
    /// runs past 64 KB) and an unterminated last record are skipped. Reads 64 KB chunks into one pooled buffer; a line inside
    /// a chunk is visited in place, and only a line spanning chunks is assembled (backwards, at the end of a second buffer).
    internal static void ScanLinesBackward(FileStream handle, long size, long lowerBound, BackwardLine visit)
    {
        var chunk = ArrayPool<byte>.Shared.Rent(65_536);
        byte[]? carry = null;
        var carried = 0; // bytes of a line spanning chunks, held at the end of `carry`
        var dropping = true;
        try
        {
            var end = size;
            while (end > lowerBound)
            {
                var start = Math.Max(lowerBound, end > 65_536 ? end - 65_536 : 0);
                var length = LogLineTail.ReadAt(handle, start, chunk.AsSpan(0, (int)(end - start)));
                if (length == 0) return;
                var cursor = length;
                while (cursor > 0)
                {
                    var newline = chunk.AsSpan(0, cursor).LastIndexOf((byte)10);
                    var lineStart = newline + 1;
                    var piece = chunk.AsSpan(lineStart, cursor - lineStart);
                    if (!dropping && newline >= 0 && carried == 0)
                    {
                        // The whole line is in this chunk.
                        if (piece.Length <= MaximumLineBytes && piece.Length > 0 && visit(piece, start + lineStart)) return;
                        cursor = newline;
                        continue;
                    }
                    if (!dropping)
                    {
                        if (carried + piece.Length <= MaximumLineBytes)
                        {
                            carry ??= ArrayPool<byte>.Shared.Rent(MaximumLineBytes);
                            piece.CopyTo(carry.AsSpan(carry.Length - carried - piece.Length));
                            carried += piece.Length;
                        }
                        else
                        {
                            carried = 0;
                            dropping = true;
                        }
                    }
                    if (newline < 0) break;
                    if (!dropping && carried > 0 && visit(carry.AsSpan(carry!.Length - carried), start + lineStart)) return;
                    carried = 0;
                    dropping = false;
                    cursor = newline;
                }
                end = start;
            }
            if (end == 0 && !dropping && carried > 0) visit(carry.AsSpan(carry!.Length - carried), 0);
        }
        finally
        {
            ArrayPool<byte>.Shared.Return(chunk);
            if (carry is not null) ArrayPool<byte>.Shared.Return(carry);
        }
    }

    void RestoreCodexMetadata(FileStream handle, long size)
    {
        CodexMetadataCheckpoint? lifecycle = null, opener = null, latestUsage = null;
        var contexts = new List<CodexMetadataCheckpoint>();
        CodexMetadataCheckpoint? MatchingContext() =>
            lifecycle is { } current ? contexts.FirstOrDefault(context => context.TurnID is null || context.TurnID == current.TurnID) : null;
        bool MetadataReady() => lifecycle is not null && opener is { } found && (found.IsInherited || MatchingContext() is not null);
        void Inspect(ReadOnlySpan<byte> line)
        {
            if (Parser.CodexMetadataCheckpointOf(line) is not { } checkpoint) return;
            if (checkpoint.TurnOutputTokens is not null)
            {
                // Scanning backwards: the first usage record is the newest one.
                if (latestUsage is null && lifecycle is null) latestUsage = checkpoint;
                return;
            }
            if (checkpoint.OpensTurn is { } opens)
            {
                if (lifecycle is null)
                {
                    lifecycle = checkpoint;
                    if (opens) opener = checkpoint;
                }
                else if (opener is null && opens && checkpoint.TurnID == lifecycle.TurnID) opener = checkpoint;
            }
            else if (contexts.Count < 16) contexts.Add(checkpoint);
        }
        try
        {
            // A not-yet-terminated last record cannot supply metadata; the scanner skips it.
            ScanLinesBackward(handle, size, size > 16_777_216 ? size - 16_777_216 : 0, (line, _) =>
            {
                Inspect(line);
                return MetadataReady();
            });
            Parser.RestoreCodexMetadata(MatchingContext(), lifecycle, opener, latestUsage);
        }
        catch (IOException) { }
    }
}
