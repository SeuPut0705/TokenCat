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
        foreach (var theme in Enum.GetValues<Theme>())
        {
            TokenPetTheme.Set(theme, resources);
            foreach (string key in new[] { "SpeedEmerald", "SpeedCyan", "TokenGold", "TokenAmber",
                                          "CpuOrange", "CpuCoral", "RamViolet", "RamIndigo" })
                _ = TokenPetTheme.Brush(key);
        }
        foreach (bool english in new[] { false, true })
        {
            TokenPetI18n.Set(english, resources);
            foreach (var pet in Enum.GetValues<Pet>())
                if (string.IsNullOrWhiteSpace(PetSpriteKit.Name(pet)) || string.IsNullOrWhiteSpace(PetSpriteKit.Description(pet)))
                    throw new InvalidDataException(pet.ToString());
        }
        int tested = 0;
        foreach (var pet in Enum.GetValues<Pet>())
        foreach (var mood in Enum.GetValues<Mood>())
        for (int frame = 0; frame < PetSpriteKit.Frames; frame++)
        {
            var bitmap = PetSpriteKit.Get(pet, mood, frame);
            var pixels = new uint[PetSpriteKit.Width * PetSpriteKit.Height];
            bitmap.CopyPixels(pixels, PetSpriteKit.Width * 4, 0);
            if (!bitmap.IsFrozen || pixels.Count(pixel => pixel != 0) < 140)
                throw new InvalidDataException($"{pet} {mood} {frame}");
            tested++;
        }
        var sample = Wire.Read<Snapshot>(Fixture);
        if (sample.Sessions[0].Name != "Claude Code" || sample.Sessions[2].Rate != "—" ||
            sample.AggregateMeasuredTps != 84 || Wire.Rate(null) != "—" || Wire.Rate(0) != "0/s" ||
            sample.Update?.UpdateAvailable != true || !new Preferences().ShowWidget)
            throw new InvalidDataException("Snapshot or preferences");
        var low = Pace.For(Mood.Working, null, 1);
        var medium = Pace.For(Mood.Working, 40, 1);
        var turbo = Pace.For(Mood.Working, 100, 1);
        if (low.Streaks != 0 || medium.Streaks == 0 || medium.Pose != Mood.Working ||
            turbo.Pose != Mood.Hyper || Pace.For(Mood.Working, null, 3).Pose != Mood.Hyper ||
            low.Fps >= medium.Fps || medium.Fps >= turbo.Fps || low.Travel >= medium.Travel ||
            medium.Travel >= turbo.Travel || low.Count >= medium.Count || medium.Count >= turbo.Count)
            throw new InvalidDataException("Pet speed bands");
        double gentle = ParticleLayer.Activity(Mood.Working, null, true);
        double normal = ParticleLayer.Activity(Mood.Working, 84, true);
        var rows = sample.Sessions.Select(SessionRow.From).ToArray();
        if (ParticleLayer.Activity(Mood.Idle, 84, true) != 0 || ParticleLayer.Activity(Mood.Sleeping, 84, true) != 0 ||
            ParticleLayer.Activity(Mood.Hyper, 160, false) != 0 || gentle <= 0 || gentle >= normal ||
            normal >= ParticleLayer.Activity(Mood.Hyper, 160, true) ||
            rows[0].SparkIntensity != ParticleLayer.Intensity(48) || rows[1].SparkIntensity != ParticleLayer.Intensity(36) ||
            rows.Skip(2).Any(row => row.SparkIntensity != null) ||
            SessionRow.From(sample.Sessions[0] with { Speed = new Speed(false, 48) }).SparkIntensity != gentle)
            throw new InvalidDataException("Particle sources");
        if (ParticleLayer.Volume(0) != 0 || ParticleLayer.Volume(100_000) >= ParticleLayer.Volume(1_000_000) ||
            ParticleLayer.Volume(1_000_000) >= ParticleLayer.Volume(10_000_000) || ParticleLayer.Volume(ulong.MaxValue) != 1 ||
            ParticleLayer.Load(-1) != 0 || ParticleLayer.Load(20) >= ParticleLayer.Load(60) ||
            ParticleLayer.Load(60) >= ParticleLayer.Load(85) || ParticleLayer.Load(101) != 1)
            throw new InvalidDataException("Metric particle intensity");
        Console.WriteLine($"PASS TokenPet {Native.Version} | 3 themes | KO/EN | 6 pets | {tested} frames | speed, tokens, CPU, RAM and session particles");
        return 0;
    }

    internal static void Render(string output)
    {
        Directory.CreateDirectory(output);
        var snapshot = Wire.Read<Snapshot>(Fixture);
        var preferences = new Preferences(Theme.Dark, Pet.Cheese);
        var widget = new WidgetWindow { Pet = preferences.Pet };
        widget.Pill.Stage.PreviewTime = 0;
        widget.Render(snapshot, new Metrics(86, 78, 72));
        widget.Pill.Stage.PreviewTime = .16;
        var flyout = new FlyoutWindow();
        flyout.Configure(preferences, true, Native.Version);
        flyout.Header.Stage.PreviewTime = 0;
        flyout.Render(snapshot);
        flyout.Header.Stage.PreviewTime = .16;

        Save(widget, "widget-dark.png", widget.Pill.Particles);
        Save(flyout, "flyout-dark.png", flyout.Particles);
        flyout.Page(true);
        Save(flyout, "settings-dark.png");
        SaveMotion();

        void SaveMotion()
        {
            var strip = new StackPanel { Orientation = Orientation.Horizontal, Background = TokenPetTheme.Brush("Surface") };
            foreach (var (mood, rate, working, taps) in new (Mood, double?, int, int)[]
            {
                (Mood.Sleeping, null, 0, 0), (Mood.Working, null, 1, 0),
                (Mood.Working, 62, 2, 0), (Mood.Hyper, 135, 3, 0),
                (Mood.Sleeping, null, 0, 2)
            })
            {
                var stage = new PetStageCard { Width = 98, Height = 64, PreviewTime = 0 };
                stage.Show(preferences.Pet, snapshot with { CatMood = mood, AggregateMeasuredTps = rate, WorkingSessionCount = working });
                for (int i = 0; i < taps; i++)
                {
                    stage.PreviewTime = .17 * i;
                    stage.React();
                }
                stage.PreviewTime = .35;
                var tile = new StackPanel();
                tile.Children.Add(stage);
                tile.Children.Add(new TextBlock
                {
                    Text = taps > 0 ? TokenPetI18n.Get("happy") :
                        working == 0 ? TokenPetI18n.Get("sleeping") : Wire.Rate(rate),
                    Foreground = TokenPetTheme.Brush("Secondary"),
                    HorizontalAlignment = HorizontalAlignment.Center
                });
                strip.Children.Add(tile);
            }
            Encode(strip, new Size(490, 91), "motion-dark.png");
        }

        // Use the same XAML tree, without ever showing a Window or starting collectors.
        void Save(Window window, string file, ParticleLayer? particles = null) =>
            Encode((FrameworkElement)window.Content, new Size(window.Width, window.Height), file, particles);

        void Encode(FrameworkElement root, Size size, string file, ParticleLayer? particles = null)
        {
            root.Measure(size);
            root.Arrange(new Rect(size));
            root.UpdateLayout();
            // Capture the final positions after data templates and text bindings settle.
            if (particles != null)
            {
                particles.InvalidateVisual();
                root.UpdateLayout();
            }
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
