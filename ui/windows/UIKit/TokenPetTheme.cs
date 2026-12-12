global using TokenPet.UIKit;
global using System.Collections.Generic;
global using System.Windows.Controls;
using Microsoft.Win32;
using System.Text.Json;

namespace TokenPet.UIKit;

internal static class Kit
{
    public static T Load<T>(string name)
    {
        using var input = typeof(Kit).Assembly.GetManifestResourceStream("kit." + name + ".json")
            ?? throw new InvalidDataException(name);
        return JsonSerializer.Deserialize<T>(input, new JsonSerializerOptions { PropertyNamingPolicy = JsonNamingPolicy.CamelCase })
            ?? throw new InvalidDataException(name);
    }

    public static string Key(string name) => char.ToUpperInvariant(name[0]) + name[1..];
}

internal static class TokenPetTheme
{
    record Tokens(Dictionary<string,string> Dark, Dictionary<string,string> Light,
        Dictionary<string,double> Radius, Dictionary<string,double> Spacing, Dictionary<string,double> Typography);

    static readonly Tokens Data = Kit.Load<Tokens>("tokens");
    static readonly Dictionary<string, SolidColorBrush> Brushes = new();
    public static bool IsDark { get; private set; }
    public static SolidColorBrush Brush(string key) => Brushes[key];

    public static void Set(Theme theme, ResourceDictionary resources)
    {
        IsDark = theme == Theme.Dark || (theme == Theme.System &&
            Registry.GetValue(@"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
                "AppsUseLightTheme", 1) is 0);
        if (!Data.Dark.Keys.ToHashSet().SetEquals(Data.Light.Keys)) throw new InvalidDataException("tokens.json");
        foreach (var (key, value) in IsDark ? Data.Dark : Data.Light)
        {
            var color = (Color)ColorConverter.ConvertFromString(value);
            var brush = new SolidColorBrush(color);
            brush.Freeze();
            resources[Kit.Key(key)] = Brushes[Kit.Key(key)] = brush;
        }
        foreach (var (key, value) in Data.Radius) resources["Radius" + Kit.Key(key)] = new CornerRadius(value);
        foreach (var (key, value) in Data.Spacing) resources["Gap" + Kit.Key(key)] = new Thickness(value);
        foreach (var (key, value) in Data.Typography) resources["Type" + Kit.Key(key)] = value;
        resources["ShadowColor"] = Brush("Shadow").Color;
    }
}
