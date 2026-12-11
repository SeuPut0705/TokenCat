using System.Diagnostics;
using System.Security;

namespace TokenCat;

/// Resolves non-secret provider path variables from the process, User and Machine environment so a GUI app launched at
/// login picks up variables configured after startup without restarting. Only an explicit allowlist of directory/path
/// variables is read from the User/Machine registry; API keys and tokens are never loaded.
public static class EnvironmentResolver
{
    public const double RefreshIntervalSeconds = 5;

    /// Non-secret directory, database, profile and executable-search variables used by TokenCat providers and LiveLimits.
    public static readonly IReadOnlySet<string> AllowlistedVariables = new HashSet<string>(StringComparer.OrdinalIgnoreCase)
    {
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
        "APPDATA", "LOCALAPPDATA", "PATH",
    };

    /// Shared live resolver for production use (tests pass an explicit environment delegate to stay isolated).
    public static LiveEnvironment Live { get; } = new();

    /// Default lookup delegate combining process overrides with refreshed User/Machine allowlisted values.
    public static string? Lookup(string key) => Live.Get(key);

    /// Forces the shared resolver to re-read User/Machine environment values on the next lookup.
    public static void Invalidate() => Live.Invalidate();

    /// Additional home directories configured via `TOKENCAT_EXTRA_HOMES` (semicolon or comma separated), excluding
    /// `primaryHome`. Each extra home is scanned for all standard client folders.
    public static IReadOnlyList<string> ExtraHomes(string primaryHome, Func<string, string?> env)
    {
        if (env("TOKENCAT_EXTRA_HOMES") is not { Length: > 0 } raw) return [];
        var primary = Path.TrimEndingDirectorySeparator(Path.GetFullPath(primaryHome));
        var seen = new HashSet<string>(LimitAccountReader.PathComparer) { primary };
        var result = new List<string>();
        foreach (var entry in raw.Split([';', ',', '\n', '\r'], StringSplitOptions.TrimEntries | StringSplitOptions.RemoveEmptyEntries))
        {
            if (TokenProvider.EnvPath(primary, _ => entry, "TOKENCAT_EXTRA_HOMES") is not { } full) continue;
            var trimmed = Path.TrimEndingDirectorySeparator(full);
            if (seen.Add(trimmed)) result.Add(trimmed);
        }
        return result;
    }

    /// Merges process environment with cached User/Machine values for `AllowlistedVariables` only.
    /// - Explicit CLI/launch process overrides win over User/Machine values.
    /// - If a User/Machine variable changes after launch (and the process either lacked it or only held the old startup
    ///   value), the updated User/Machine value takes effect automatically on the next refresh.
    public sealed class LiveEnvironment
    {
        readonly Func<string, string?> process;
        readonly Func<string, string?> user;
        readonly Func<string, string?> machine;
        readonly Func<string, string> expand;
        readonly Func<DateTimeOffset> clock;
        readonly double refreshInterval;
        readonly object gate = new();
        readonly Dictionary<string, string?> initialRegistry;
        Dictionary<string, string?> currentRegistry;
        DateTimeOffset refreshedAt;
        bool invalidated;

        public LiveEnvironment(
            Func<string, string?>? process = null,
            Func<string, string?>? user = null,
            Func<string, string?>? machine = null,
            Func<string, string>? expand = null,
            Func<DateTimeOffset>? clock = null,
            double refreshIntervalSeconds = RefreshIntervalSeconds)
        {
            this.process = process ?? (key => Environment.GetEnvironmentVariable(key, EnvironmentVariableTarget.Process));
            this.user = user ?? (OperatingSystem.IsWindows() ? key => SafeGet(key, EnvironmentVariableTarget.User) : _ => null);
            this.machine = machine ?? (OperatingSystem.IsWindows() ? key => SafeGet(key, EnvironmentVariableTarget.Machine) : _ => null);
            this.expand = expand ?? Environment.ExpandEnvironmentVariables;
            this.clock = clock ?? (() => DateTimeOffset.UtcNow);
            refreshInterval = refreshIntervalSeconds;
            refreshedAt = this.clock();
            initialRegistry = ReadRegistrySnapshot();
            currentRegistry = new Dictionary<string, string?>(initialRegistry, StringComparer.OrdinalIgnoreCase);
        }

        static string? SafeGet(string key, EnvironmentVariableTarget target)
        {
            try { return Environment.GetEnvironmentVariable(key, target); }
            catch (Exception error) when (error is SecurityException or UnauthorizedAccessException or IOException or PlatformNotSupportedException) { return null; }
        }

        public void Invalidate()
        {
            lock (gate) invalidated = true;
        }

        public string? Get(string key)
        {
            var proc = process(key);
            if (!AllowlistedVariables.Contains(key)) return proc;
            string? reg, initial;
            lock (gate)
            {
                var now = clock();
                if (invalidated || Math.Abs((now - refreshedAt).TotalSeconds) >= refreshInterval)
                {
                    currentRegistry = ReadRegistrySnapshot();
                    refreshedAt = now;
                    invalidated = false;
                }
                currentRegistry.TryGetValue(key, out reg);
                initialRegistry.TryGetValue(key, out initial);
            }
            // If User/Machine changed since startup and the process did not explicitly override it differently, adopt the update.
            if (!string.Equals(reg, initial, StringComparison.Ordinal)
                && (string.IsNullOrEmpty(proc) || string.Equals(proc, initial, StringComparison.Ordinal)))
                return reg;
            return !string.IsNullOrEmpty(proc) ? proc : reg;
        }

        Dictionary<string, string?> ReadRegistrySnapshot()
        {
            var map = new Dictionary<string, string?>(StringComparer.OrdinalIgnoreCase);
            foreach (var key in AllowlistedVariables)
            {
                var raw = user(key);
                if (string.IsNullOrEmpty(raw)) raw = machine(key);
                if (string.IsNullOrEmpty(raw)) { map[key] = null; continue; }
                try { map[key] = expand(raw); }
                catch (Exception) { map[key] = raw; }
            }
            return map;
        }
    }
}
