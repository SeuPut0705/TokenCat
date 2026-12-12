using System.Globalization;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace TokenPet;

internal static class Wire
{
    static readonly JsonSerializerOptions Options = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.SnakeCaseLower,
        Converters = { new JsonStringEnumConverter(JsonNamingPolicy.SnakeCaseLower) }
    };

    public static T Read<T>(string json) => JsonSerializer.Deserialize<T>(json, Options)
        ?? throw new JsonException(typeof(T).Name);
    public static string Write<T>(T value) => JsonSerializer.Serialize(value, Options);

    public static string Short(double n) => n switch
    {
        >= 1e9 => (n / 1e9).ToString("0.#", CultureInfo.InvariantCulture) + "B",
        >= 1e6 => (n / 1e6).ToString("0.#", CultureInfo.InvariantCulture) + "M",
        >= 1e4 => (n / 1e3).ToString("0.#", CultureInfo.InvariantCulture) + "K",
        _ => n.ToString("#,0.#", CultureInfo.InvariantCulture)
    };

    public static string Rate(double? tps) => tps is double rate ? Short(rate) + "/s" : "—";
}

internal enum Mood { Sleeping, Idle, Working, Hyper, Waiting, Alert }
internal enum Pet { Snow, Cheese, Tuxedo, Calico, Shiba, Fox }
internal enum Theme { System, Light, Dark }

internal record Metrics(int CpuPercent, int RamPercent, int DiskPercent);
internal record UpdateInfo(bool UpdateAvailable, string? LatestVersion);
internal record Speed(bool Measured, double? OutputTps);
internal record Session(JsonElement Provider, string State, string Label, string? Model, Speed? Speed)
{
    public string Key => Provider.ValueKind == JsonValueKind.String ? Provider.GetString()! : "custom";
    public string Name => Key switch
    {
        "claude_code" => "Claude Code", "codex" => "Codex", "antigravity" => "Antigravity",
        "momo" => "Momo", "lm_studio" => "LM Studio", "open_code" => "OpenCode",
        "generic_llm" => Text.Get("Unknown"), "custom" => Provider.GetProperty("custom").GetString()!,
        "omp" => "omp", _ => CultureInfo.InvariantCulture.TextInfo.ToTitleCase(Key.Replace('_', ' '))
    };
    public string Rate => Wire.Rate(Speed is { Measured: true } ? Speed.OutputTps : null);
}

internal record Snapshot(Mood CatMood, Session[] Sessions, int ActiveSessionCount,
    int WorkingSessionCount, ulong TotalTokensToday, double? TotalCostUsdToday,
    double? AggregateMeasuredTps, UpdateInfo? Update);

internal sealed record Preferences(Theme Theme = Theme.System, Pet Pet = Pet.Snow,
    bool ShowWidget = true, int? X = null, int? Y = null)
{
    static string FilePath => Path.Combine(Native.DirectoryPath, "windows.json");

    internal static Preferences Load()
    {
        try { return Wire.Read<Preferences>(File.ReadAllText(FilePath)); }
        catch (Exception e) when (e is IOException or JsonException or UnauthorizedAccessException)
        { return new(); }
    }

    internal void Save()
    {
        Directory.CreateDirectory(Native.DirectoryPath);
        var temporary = FilePath + ".tmp";
        File.WriteAllText(temporary, Wire.Write(this));
        File.Move(temporary, FilePath, true);
    }
}
