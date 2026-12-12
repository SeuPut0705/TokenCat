using System.Threading;

namespace TokenPet;

internal static class Program
{
    [STAThread]
    static int Main(string[] args)
    {
        bool test = args.Contains("--self-test"), previews = args.Contains("--render-previews");
        try
        {
            Native.Load();
            if (test) return Diagnostics.SelfTest();
            if (!previews) Native.Startup(args);
            using var mutex = new Mutex(true, @"Local\TokenCat.Windows", out bool first);
            if (!first && !previews) return 0;
            var app = new Application { ShutdownMode = ShutdownMode.OnExplicitShutdown };
            Palette.Set(Theme.Dark, app.Resources);
            Text.Set(false, app.Resources);
            app.Resources.MergedDictionaries.Add(new ResourceDictionary
            {
                Source = new Uri("/TokenCat;component/Controls.xaml", UriKind.Relative)
            });
            if (previews)
            {
                var index = Array.IndexOf(args, "--render-previews");
                Diagnostics.Render(args.ElementAtOrDefault(index + 1) ?? "previews");
                return 0;
            }

            using var desktop = new Desktop(app);
            return app.Run();
        }
        catch (Exception error)
        {
            if (test || previews) Console.Error.WriteLine($"FAIL {error}");
            else MessageBox.Show(error.Message, "TokenPet", MessageBoxButton.OK, MessageBoxImage.Error);
            return 1;
        }
    }
}
