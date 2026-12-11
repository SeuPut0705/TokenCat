using System.ComponentModel;
using System.Diagnostics;
using System.Security;
using System.Text;

namespace TokenCat;

/// Discovers user homes inside currently running Windows Subsystem for Linux (WSL) distributions without ever waking a
/// stopped distribution.
/// - Runs `wsl.exe --list --running --quiet` (hidden, 2 s timeout, cached for 15 s) only on Windows when `wsl.exe` exists.
/// - Lists `\\wsl.localhost\<distro>\home\*` (falling back to `\\wsl$\<distro>`) plus `\root` when it holds agent folders.
/// - Tracks the active distro set in memory so `IsAccessible(path)` returns false in O(1) once a distro stops, preventing
///   TokenTracker from probing a stopped distro's UNC path (which would boot the VM).
public sealed class WslDiscovery
{
    public const double RefreshIntervalSeconds = 15;
    static readonly TimeSpan CommandTimeout = TimeSpan.FromSeconds(2);
    static readonly string[] RootMarkers =
    [
        ".codex", ".claude", ".config", ".local", ".gemini", ".qwen", ".copilot",
        ".cline", ".omp", ".pi", ".factory", ".cursor", ".grok", ".hermes",
        ".openclaw", ".clawdbot", ".moltbot", ".kimi-code", ".kimi", ".trae", ".openclaude", ".qoder",
    ];

    readonly Func<IReadOnlyList<string>> listRunningDistros;
    readonly Func<string, string?> resolveDistroRoot;
    readonly Func<DateTimeOffset> clock;
    readonly double refreshInterval;
    readonly object gate = new();
    HashSet<string> activeDistros = new(StringComparer.OrdinalIgnoreCase);
    IReadOnlyList<string> cachedHomes = [];
    DateTimeOffset? refreshedAt;

    public WslDiscovery(
        Func<IReadOnlyList<string>>? listRunningDistros = null,
        Func<string, string?>? resolveDistroRoot = null,
        Func<DateTimeOffset>? clock = null,
        double refreshIntervalSeconds = RefreshIntervalSeconds)
    {
        this.listRunningDistros = listRunningDistros ?? DefaultRunningDistros;
        this.resolveDistroRoot = resolveDistroRoot ?? DefaultDistroRoot;
        this.clock = clock ?? (() => DateTimeOffset.UtcNow);
        refreshInterval = refreshIntervalSeconds;
    }

    /// Returns user home folders for all currently running WSL distros (cached for `RefreshIntervalSeconds`).
    public IReadOnlyList<string> Homes(bool forceRefresh = false)
    {
        lock (gate)
        {
            var now = clock();
            if (!forceRefresh && refreshedAt is { } at && Math.Abs((now - at).TotalSeconds) < refreshInterval)
                return cachedHomes;
            refreshedAt = now;
        }
        var distros = listRunningDistros();
        var active = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        var homes = new List<string>();
        var seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        foreach (var distro in distros)
        {
            if (!IsValidDistroName(distro)) continue;
            active.Add(distro);
            if (resolveDistroRoot(distro) is not { } root) continue;
            foreach (var home in UserHomesInRoot(root))
                if (seen.Add(home)) homes.Add(home);
        }
        lock (gate)
        {
            activeDistros = active;
            cachedHomes = homes;
            return cachedHomes;
        }
    }

    /// O(1) guard: returns true for non-WSL paths, or for WSL paths whose distro is currently in the running set.
    /// Never touches the filesystem, so a stopped distro is never woken.
    public bool IsAccessible(string path)
    {
        if (!TryExtractDistro(path, out var distro)) return true;
        lock (gate) return activeDistros.Contains(distro);
    }

    /// Extracts the distro name from `\\wsl.localhost\<distro>\...`, `//wsl.localhost/<distro>/...`, `\\wsl$\<distro>\...`
    /// or `//wsl$/<distro>/...`.
    public static bool TryExtractDistro(string path, out string distro)
    {
        distro = "";
        if (string.IsNullOrEmpty(path)) return false;
        var normalized = path.Replace('\\', '/');
        string rest;
        if (normalized.StartsWith("//wsl.localhost/", StringComparison.OrdinalIgnoreCase)) rest = normalized[16..];
        else if (normalized.StartsWith("//wsl$/", StringComparison.OrdinalIgnoreCase)) rest = normalized[7..];
        else return false;
        var slash = rest.IndexOf('/');
        var name = slash < 0 ? rest : rest[..slash];
        if (!IsValidDistroName(name)) return false;
        distro = name;
        return true;
    }

    /// Extracts the WSL distro name from a reading ID (`<source>://wsl.localhost/<distro>/...` or `<source>://wsl$/<distro>/...`).
    public static string? DistroFromReadingId(string readingId)
    {
        var colon = readingId.IndexOf(':');
        if (colon < 0 || colon + 1 >= readingId.Length) return null;
        return TryExtractDistro(readingId[(colon + 1)..], out var distro) ? distro : null;
    }

    /// Maps a POSIX path inside `distro` to a Windows File Explorer path: `/mnt/<drive>/...` becomes `<DRIVE>:\...`,
    /// everything else becomes `\\wsl.localhost\<distro>\...`.
    public static string? ExplorerPath(string distro, string posixPath)
    {
        if (!IsValidDistroName(distro) || string.IsNullOrEmpty(posixPath) || !posixPath.StartsWith('/')) return null;
        if (posixPath.Length >= 7 && posixPath.StartsWith("/mnt/", StringComparison.Ordinal)
            && char.IsAsciiLetter(posixPath[5]) && posixPath[6] == '/')
        {
            var drive = char.ToUpperInvariant(posixPath[5]);
            return $"{drive}:\\" + posixPath[7..].Replace('/', '\\');
        }
        if (posixPath.Length == 6 && posixPath.StartsWith("/mnt/", StringComparison.Ordinal) && char.IsAsciiLetter(posixPath[5]))
            return $"{char.ToUpperInvariant(posixPath[5])}:\\";
        var trimmed = posixPath.TrimStart('/').Replace('/', '\\');
        return trimmed.Length == 0 ? $@"\\wsl.localhost\{distro}" : $@"\\wsl.localhost\{distro}\{trimmed}";
    }

    public static bool IsValidDistroName(string name) =>
        name.Length is > 0 and <= 128 && name != "." && name != ".."
        && name.All(c => !char.IsControl(c) && c is not ('/' or '\\' or ':' or '*' or '?' or '"' or '<' or '>' or '|' or '&' or '^' or '%'));

    /// Parses raw stdout bytes of `wsl.exe --list --running --quiet` (UTF-16LE by default on Windows, or UTF-8 with WSL_UTF8=1).
    public static IReadOnlyList<string> ParseDistroList(byte[] bytes)
    {
        if (bytes.Length == 0) return [];
        string text;
        var hasUtf16Bom = bytes.Length >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE;
        var looksUtf16Le = !hasUtf16Bom && bytes.Length >= 2 && bytes.Length % 2 == 0
            && Enumerable.Range(0, Math.Min(bytes.Length / 2, 32)).Any(i => bytes[i * 2 + 1] == 0);
        if (hasUtf16Bom) text = Encoding.Unicode.GetString(bytes, 2, bytes.Length - 2);
        else if (looksUtf16Le) text = Encoding.Unicode.GetString(bytes);
        else text = Encoding.UTF8.GetString(bytes.Length >= 3 && bytes[0] == 0xEF && bytes[1] == 0xBB && bytes[2] == 0xBF ? bytes[3..] : bytes);
        var distros = new List<string>();
        var seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        foreach (var line in text.Replace('\0', '\n').Split(['\r', '\n'], StringSplitOptions.RemoveEmptyEntries))
        {
            var name = line.Trim().TrimStart('\uFEFF');
            if (IsValidDistroName(name) && seen.Add(name)) distros.Add(name);
        }
        return distros;
    }

    /// Lists `/home/*` (excluding `lost+found`) plus `/root` (only if it contains an agent config folder) inside a mounted distro root.
    public static IReadOnlyList<string> UserHomesInRoot(string distroRoot)
    {
        var homes = new List<string>();
        var homeParent = Path.Combine(distroRoot, "home");
        try
        {
            if (Directory.Exists(homeParent))
            {
                foreach (var dir in Directory.GetDirectories(homeParent).Order(StringComparer.Ordinal))
                {
                    var name = Path.GetFileName(dir);
                    if (!string.Equals(name, "lost+found", StringComparison.OrdinalIgnoreCase))
                        homes.Add(dir);
                }
            }
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or SecurityException) { }
        var rootHome = Path.Combine(distroRoot, "root");
        try
        {
            if (Directory.Exists(rootHome) && RootMarkers.Any(marker => Directory.Exists(Path.Combine(rootHome, marker))))
                homes.Add(rootHome);
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or SecurityException) { }
        return homes;
    }

    static string? DefaultDistroRoot(string distro)
    {
        foreach (var prefix in new[] { @"\\wsl.localhost\", @"\\wsl$\" })
        {
            var candidate = prefix + distro;
            try { if (Directory.Exists(candidate)) return candidate; }
            catch (Exception error) when (error is IOException or UnauthorizedAccessException or SecurityException) { }
        }
        return null;
    }

    static IReadOnlyList<string> DefaultRunningDistros()
    {
        if (!OperatingSystem.IsWindows()) return [];
        var wsl = Path.Combine(Environment.SystemDirectory, "wsl.exe");
        if (!File.Exists(wsl)) return [];
        try
        {
            using var process = new Process
            {
                StartInfo = new ProcessStartInfo(wsl, "--list --running --quiet")
                {
                    UseShellExecute = false,
                    CreateNoWindow = true,
                    RedirectStandardOutput = true,
                    RedirectStandardError = true,
                    WorkingDirectory = Environment.SystemDirectory,
                },
            };
            if (!process.Start()) return [];
            using var buffer = new MemoryStream();
            var readTask = process.StandardOutput.BaseStream.CopyToAsync(buffer);
            var drainErr = process.StandardError.ReadToEndAsync();
            if (!process.WaitForExit((int)CommandTimeout.TotalMilliseconds))
            {
                try { process.Kill(entireProcessTree: true); } catch (Exception) { }
                return [];
            }
            Task.WaitAll([readTask, drainErr], TimeSpan.FromMilliseconds(500));
            return process.ExitCode == 0 ? ParseDistroList(buffer.ToArray()) : [];
        }
        catch (Exception error) when (error is Win32Exception or IOException or InvalidOperationException or UnauthorizedAccessException)
        {
            return [];
        }
    }
}
