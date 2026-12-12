using System.Collections.Generic;
using System.Globalization;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media.Imaging;

namespace TokenPet;

public partial class FlyoutWindow : Window
{
    internal event Action<Theme>? ThemeChanged;
    internal event Action<bool>? LanguageChanged;
    internal event Action<Pet>? PetChanged;
    internal event Action? AutoChanged;
    internal event Action<bool>? UpdateRequested;
    internal long DismissedAt { get; private set; }
    Session[]? lastSessions;
    string? notice;
    bool busy;

    public FlyoutWindow()
    {
        InitializeComponent();
        foreach (var pet in Enum.GetValues<Pet>())
        {
            var content = new StackPanel();
            content.Children.Add(new Image { Source = Sprites.Get(pet, Mood.Idle, 0), Width = 64, Height = 44 });
            var label = new TextBlock { HorizontalAlignment = HorizontalAlignment.Center };
            label.SetResourceReference(TextBlock.TextProperty, pet.ToString());
            content.Children.Add(label);
            var button = new Button { Content = content, Style = (Style)FindResource("Choice"), Margin = new Thickness(3) };
            button.SetResourceReference(AutomationProperties.NameProperty, pet.ToString());
            button.Click += (_, _) => PetChanged?.Invoke(pet);
            PetPicker.Children.Add(button);
        }
        Page(false);
    }

    internal void Frame(BitmapSource source) => Stage.Source = source;

    internal void Page(bool settings)
    {
        Dashboard.Visibility = settings ? Visibility.Collapsed : Visibility.Visible;
        SettingsPage.Visibility = settings ? Visibility.Visible : Visibility.Collapsed;
        Navigation.Content = settings ? "\uE72B" : "\uE713";
        Navigation.ToolTip = Text.Get(settings ? "Back" : "Settings");
        AutomationProperties.SetName(Navigation, (string)Navigation.ToolTip);
        TitleLabel.Text = settings ? Text.Get("Settings") : "TokenPet";
    }

    internal void Configure(Preferences preferences, bool auto, string version)
    {
        static void Choose(Panel panel, int index)
        {
            for (int i = 0; i < panel.Children.Count; i++)
            {
                var button = (Button)panel.Children[i];
                button.Tag = index == i ? "selected" : null;
                AutomationProperties.SetItemStatus(button, index == i ? "✓" : "");
            }
        }

        QuickLanguage.Content = Text.English ? "EN" : "KO";
        QuickTheme.Content = Palette.IsDark ? "\uE706" : "\uE708";
        QuickTheme.ToolTip = Text.Get(Palette.IsDark ? "Light" : "Dark");
        AutomationProperties.SetName(QuickTheme, (string)QuickTheme.ToolTip);
        AutoTrack.Background = Palette.Brush(auto ? "Accent" : "Track");
        AutoThumb.Fill = Palette.Brush(auto ? "AccentInk" : "Thumb");
        AutoThumb.HorizontalAlignment = auto ? HorizontalAlignment.Right : HorizontalAlignment.Left;
        AutomationProperties.SetItemStatus(AutoButton, auto ? "On" : "Off");
        Choose(ThemePicker, (int)preferences.Theme);
        Choose(LanguagePicker, Text.English ? 1 : 0);
        Choose(PetPicker, (int)preferences.Pet);
        VersionLabel.Text = "v" + version;
        RestingPet.Source = Sprites.Get(preferences.Pet, Mood.Sleeping, 0);
        Page(SettingsPage.Visibility == Visibility.Visible);
        lastSessions = null;
    }

    internal void Render(Snapshot snapshot)
    {
        ActiveValue.Text = snapshot.ActiveSessionCount.ToString();
        BusyValue.Text = string.Format(Text.Get("WorkingCount"), snapshot.WorkingSessionCount);
        TodayValue.Text = Wire.Short(snapshot.TotalTokensToday);
        TodayValue.ToolTip = snapshot.TotalTokensToday.ToString("N0");
        CostValue.Text = snapshot.TotalCostUsdToday is double cost ?
            string.Format(Text.Get("Cost"), "$" + cost.ToString("N2", CultureInfo.InvariantCulture)) : "—";
        SpeedValue.Text = snapshot.AggregateMeasuredTps is double tps ? Wire.Short(tps) : "—";
        SpeedUnit.Text = Text.Get(snapshot.AggregateMeasuredTps == null ? "NoRate" : "Unit");
        if (lastSessions != snapshot.Sessions)
        {
            var sessions = snapshot.Sessions.Where(s => s.State != "done").Select(Row.From).ToArray();
            if (SessionsList.ItemsSource is not Row[] old || !old.SequenceEqual(sessions))
                SessionsList.ItemsSource = sessions;
            SessionCount.Text = sessions.Length.ToString();
            EmptyState.Visibility = sessions.Length == 0 ? Visibility.Visible : Visibility.Collapsed;
            lastSessions = snapshot.Sessions;
        }
        Updates(snapshot.Update);
    }

    internal void Operation(UpdateInfo? info, bool running, string? status = null)
    {
        busy = running;
        notice = status;
        Updates(info);
    }

    void Updates(UpdateInfo? info)
    {
        var available = info?.UpdateAvailable == true;
        var title = available ? string.Format(Text.Get("Available"), "v" + info!.LatestVersion?.TrimStart('v'))
            : info == null ? "TokenPet" : Text.Get("Current");
        var message = notice == null ? title : Text.Get(notice);
        SettingsInstall.Visibility = Banner.Visibility = available ? Visibility.Visible : Visibility.Collapsed;
        SettingsInstall.IsEnabled = BannerInstall.IsEnabled = CheckButton.IsEnabled = AutoButton.IsEnabled = !busy;
        BannerTitle.Text = UpdateStatus.Text = message;
        UpdateStatus.ToolTip = message;
    }

    void Navigate(object sender, RoutedEventArgs args) => Page(SettingsPage.Visibility != Visibility.Visible);
    void SelectTheme(object sender, RoutedEventArgs args) => ThemeChanged?.Invoke((Theme)ThemePicker.Children.IndexOf((Button)sender));
    void ToggleTheme(object sender, RoutedEventArgs args) => ThemeChanged?.Invoke(Palette.IsDark ? Theme.Light : Theme.Dark);
    void ToggleLanguage(object sender, RoutedEventArgs args) => LanguageChanged?.Invoke(!Text.English);
    void SelectLanguage(object sender, RoutedEventArgs args) => LanguageChanged?.Invoke(sender == LanguagePicker.Children[1]);
    void ToggleAuto(object sender, RoutedEventArgs args) => AutoChanged?.Invoke();
    void CheckNow(object sender, RoutedEventArgs args) => UpdateRequested?.Invoke(false);
    void Install(object sender, RoutedEventArgs args) => UpdateRequested?.Invoke(true);

    void Dismiss(object? sender, EventArgs args)
    {
        if (!IsVisible) return;
        DismissedAt = Environment.TickCount64;
        Hide();
    }

    void HandleKey(object sender, KeyEventArgs args)
    {
        if (args.Key != Key.Escape) return;
        if (SettingsPage.Visibility == Visibility.Visible) Page(false);
        else Hide();
        args.Handled = true;
    }

    sealed record Row(string Name, string Detail, string State, Brush Dot, string Rate,
        Brush RateColor, Brush Background, ImageSource Icon)
    {
        public static Row From(Session session)
        {
            var dot = session.State switch
            {
                "working" => "Mint", "thinking" => "Sky", "waiting" => "Amber",
                "error" => "Coral", _ => "Secondary"
            };
            var detail = string.IsNullOrEmpty(session.Model) ? session.Label : session.Model;
            var (background, icon) = Marks.GetValueOrDefault(session.Key, Marks["other"]);
            return new(session.Name, detail, Text.Get(session.State), Palette.Brush(dot), session.Rate,
                Palette.Brush(session.Rate == "—" ? "Secondary" : "Primary"), background, icon);
        }
    }

    // Vector badges stay legible at fractional screen scales.
    static (Brush, ImageSource) Mark(string color, string path)
    {
        var background = new SolidColorBrush((Color)ColorConverter.ConvertFromString(color));
        background.Freeze();
        var pen = new Pen(Brushes.White, 1.9) { StartLineCap = PenLineCap.Round,
            EndLineCap = PenLineCap.Round, LineJoin = PenLineJoin.Round };
        var icon = new DrawingImage(new GeometryDrawing(null, pen, Geometry.Parse(path)));
        icon.Freeze();
        return (background, icon);
    }

    static readonly Dictionary<string, (Brush, ImageSource)> Marks = new()
    {
        ["claude_code"] = Mark("#CE6C49", "M10,1 L10,19 M1,10 L19,10 M2,5 L18,15 M5,2 L15,18 M2,15 L18,5 M5,18 L15,2"),
        ["codex"] = Mark("#4173CA", "M2,5 L7,10 L2,15 M10,15 H18"),
        ["antigravity"] = Mark("#7960D9", "M2,15 Q6,14 10,3 Q14,14 18,15 M8,16 L10,12 L12,16"),
        ["momo"] = Mark("#BD528B", "M2,16 V5 Q2,2 5,5 L10,12 L15,5 Q18,2 18,5 V16"),
        ["other"] = Mark("#536073", "M1,10 Q9,9 10,1 Q11,9 19,10 Q11,11 10,19 Q9,11 1,10 Z")
    };
}
