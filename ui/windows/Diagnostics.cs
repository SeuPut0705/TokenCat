using System.Windows.Media.Imaging;

namespace TokenPet;

internal static class Diagnostics
{
    const string Fixture = """
        {
          "cat_mood":"working", "active_session_count":5, "working_session_count":3,
          "total_tokens_today":1248360, "total_cost_usd_today":6.42, "aggregate_measured_tps":84,
          "update":{"update_available":true,"latest_version":"2.1.0"},
          "sessions":[
            {"provider":"claude_code","state":"working","label":"TokenPet","model":"Claude Sonnet 4.5","speed":{"measured":true,"output_tps":48}},
            {"provider":"codex","state":"working","label":"Windows","model":"GPT-5.2 Codex","speed":{"measured":true,"output_tps":36}},
            {"provider":"antigravity","state":"thinking","label":"Studio","model":"Gemini 3 Pro","speed":{}},
            {"provider":"momo","state":"waiting","label":"TokenPet","speed":{}},
            {"provider":"generic_llm","state":"idle","label":"api.openai.com","speed":{}}
          ]
        }
        """;

    internal static int SelfTest()
    {
        int status = Native.tokencat_run_self_test(out var report);
        Console.WriteLine(Native.Take(report));
        if (status != 0) return 1;

        var resources = new ResourceDictionary();
        foreach (var theme in Enum.GetValues<Theme>()) Palette.Set(theme, resources);
        foreach (bool english in new[] { false, true })
        {
            Text.Set(english, resources);
            foreach (var pet in Enum.GetValues<Pet>()) _ = Text.Get(pet.ToString());
        }
        int tested = 0;
        foreach (var pet in Enum.GetValues<Pet>())
        foreach (var mood in Enum.GetValues<Mood>())
        for (int frame = 0; frame < Sprites.Frames; frame++)
        {
            var bitmap = Sprites.Get(pet, mood, frame);
            var pixels = new uint[Sprites.Width * Sprites.Height];
            bitmap.CopyPixels(pixels, Sprites.Width * 4, 0);
            if (!bitmap.IsFrozen || pixels.Count(pixel => pixel != 0) < 140)
                throw new InvalidDataException($"{pet} {mood} {frame}");
            tested++;
        }
        var sample = Wire.Read<Snapshot>(Fixture);
        if (sample.Sessions[0].Name != "Claude Code" || sample.Sessions[2].Rate != "—" ||
            sample.AggregateMeasuredTps != 84 || Wire.Rate(null) != "—" || Wire.Rate(0) != "0/s" ||
            sample.Update?.UpdateAvailable != true || !new Preferences().ShowWidget)
            throw new InvalidDataException("Snapshot or preferences");
        Console.WriteLine($"PASS TokenPet {Native.Version} | 3 themes | KO/EN | 6 pets | {tested} frames | snapshot/metrics formatting");
        return 0;
    }

    internal static void Render(string output)
    {
        Directory.CreateDirectory(output);
        var snapshot = Wire.Read<Snapshot>(Fixture);
        var preferences = new Preferences(Theme.Dark, Pet.Cheese);
        var image = Sprites.Get(preferences.Pet, snapshot.CatMood, 0);
        var widget = new WidgetWindow();
        widget.Render(snapshot, new Metrics(8, 43, 72));
        widget.Frame(image);
        var flyout = new FlyoutWindow();
        flyout.Configure(preferences, true, Native.Version);
        flyout.Frame(image);
        flyout.Render(snapshot);

        Save(widget, "widget-dark.png");
        Save(flyout, "flyout-dark.png");
        flyout.Page(true);
        Save(flyout, "settings-dark.png");

        // Use the same XAML tree, without ever showing a Window or starting collectors.
        void Save(Window window, string file)
        {
            var root = (FrameworkElement)window.Content;
            var size = new Size(window.Width, window.Height);
            root.Measure(size);
            root.Arrange(new Rect(size));
            root.UpdateLayout();
            var target = new RenderTargetBitmap((int)size.Width * 2, (int)size.Height * 2, 192, 192, PixelFormats.Pbgra32);
            target.Render(root);
            var encoder = new PngBitmapEncoder();
            encoder.Frames.Add(BitmapFrame.Create(target));
            using var stream = File.Create(Path.Combine(output, file));
            encoder.Save(stream);
            Console.WriteLine($"{file} {target.PixelWidth}x{target.PixelHeight}");
        }
    }
}
