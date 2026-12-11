namespace TokenCat;

/// Wakes token sampling as soon as Codex/Claude logs change. Only paths are delivered; TokenTracker still reads the
/// files. A wake-up hint only (rule 8): on NTFS an open writer's appends may not raise events until the cache flushes,
/// so the 1 s sample with a fresh size query stays the source of truth. `overflowed` reports lost events (a full buffer)
/// or a watcher error (deleted/recreated folder): no path then names what changed, so the caller rescans every client and
/// restarts the watchers on the next folder check (`NeedsRestart`).
public sealed class LogWatcher(Action<string[]> changed, Action? overflowed = null) : IDisposable
{
    readonly Lock gate = new();
    List<FileSystemWatcher> watchers = [];
    Dictionary<string, long> watchedStamps = new(LimitAccountReader.PathComparer);
    volatile bool unhealthy;

    /// True after a watcher raised `Error` (buffer overflow, folder deleted/replaced, handle broken) until the next `Start`.
    public bool NeedsRestart => unhealthy;

    /// Whether the current set of existing directories differs from what this watcher started on (added, removed or
    /// deleted-and-recreated with a new creation time), or an error marked the watcher unhealthy.
    public bool NeedsRestartFor(IEnumerable<string> directories)
    {
        if (unhealthy) return true;
        var current = DirectoryStamps(directories);
        lock (gate)
        {
            if (current.Count != watchedStamps.Count) return true;
            foreach (var (path, stamp) in current)
                if (!watchedStamps.TryGetValue(path, out var seen) || seen != stamp) return true;
            return false;
        }
    }

    static Dictionary<string, long> DirectoryStamps(IEnumerable<string> directories)
    {
        var result = new Dictionary<string, long>(LimitAccountReader.PathComparer);
        foreach (var directory in directories)
        {
            string full;
            try { full = Path.TrimEndingDirectorySeparator(Path.GetFullPath(directory)); }
            catch (Exception) { continue; }
            if (result.ContainsKey(full)) continue;
            try
            {
                var info = new DirectoryInfo(full);
                if (info.Exists) result[full] = info.CreationTimeUtc.Ticks;
            }
            catch (Exception) { }
        }
        return result;
    }

    /// Watches the existing directories with their subfolders; returns false when none could be watched.
    public bool Start(IEnumerable<string> directories)
    {
        Stop();
        var stamps = DirectoryStamps(directories);
        lock (gate)
        {
            unhealthy = false;
            watchedStamps = stamps;
            foreach (var directory in stamps.Keys)
            {
                var watcher = new FileSystemWatcher(directory)
                {
                    IncludeSubdirectories = true,
                    InternalBufferSize = 65_536,
                    NotifyFilter = NotifyFilters.FileName | NotifyFilters.DirectoryName | NotifyFilters.LastWrite | NotifyFilters.Size,
                };
                watcher.Changed += (_, change) => Deliver(watcher, change.FullPath);
                watcher.Created += (_, change) => Deliver(watcher, change.FullPath);
                watcher.Renamed += (_, change) => Deliver(watcher, change.FullPath);
                watcher.Error += (_, _) => Overflowed(watcher);
                try
                {
                    watcher.EnableRaisingEvents = true;
                    watchers.Add(watcher);
                }
                catch (Exception error) when (error is IOException or ArgumentException or UnauthorizedAccessException or PlatformNotSupportedException)
                {
                    watcher.Dispose();
                }
            }
            return watchers.Count > 0;
        }
    }

    void Deliver(FileSystemWatcher source, string path)
    {
        lock (gate)
            if (watchers.Contains(source)) changed([path]);
    }

    void Overflowed(FileSystemWatcher source)
    {
        lock (gate)
            if (watchers.Contains(source))
            {
                unhealthy = true;
                overflowed?.Invoke();
            }
    }

    /// Waits for an in-flight callback, so the handler never runs after this returns.
    public void Stop()
    {
        List<FileSystemWatcher> stopped;
        lock (gate)
        {
            stopped = watchers;
            watchers = [];
            watchedStamps = new(LimitAccountReader.PathComparer);
            unhealthy = false;
        }
        foreach (var watcher in stopped) watcher.Dispose();
    }

    public void Dispose() => Stop();
}
