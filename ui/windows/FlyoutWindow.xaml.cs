using System.Windows.Input;

namespace TokenPet;

public partial class FlyoutWindow : Window
{
    internal event Action<Theme>? ThemeChanged;
    internal event Action<bool>? LanguageChanged;
    internal event Action<Pet>? PetChanged;
    internal event Action? AutoChanged;
    internal event Action<bool>? UpdateRequested;
    internal long DismissedAt { get; private set; }
    string? notice;
    bool busy;
    Pet pet;

    public FlyoutWindow()
    {
        InitializeComponent();
        Particles.Attach(Header.Stage, Dashboard.Speed, Dashboard);
        Header.Navigate.Click += (_, _) => Page(SettingsPage.Visibility != Visibility.Visible);
        Header.QuickLanguage.Click += (_, _) => LanguageChanged?.Invoke(!TokenPetI18n.English);
        Header.QuickTheme.Click += (_, _) => ThemeChanged?.Invoke(TokenPetTheme.IsDark ? Theme.Light : Theme.Dark);
        SettingsPage.Themes.Changed += choice => ThemeChanged?.Invoke((Theme)choice);
        SettingsPage.Languages.Changed += choice => LanguageChanged?.Invoke(choice == 1);
        SettingsPage.PetSelected += skin => PetChanged?.Invoke(skin);
        SettingsPage.Auto.Click += (_, _) => AutoChanged?.Invoke();
        Dashboard.Banner.Requested += apply => UpdateRequested?.Invoke(apply);
        SettingsPage.Banner.Requested += apply => UpdateRequested?.Invoke(apply);
        Page(false);
    }

    internal void Page(bool settings)
    {
        Dashboard.Visibility = settings ? Visibility.Collapsed : Visibility.Visible;
        SettingsPage.Visibility = settings ? Visibility.Visible : Visibility.Collapsed;
        Header.Configure(settings);
        Motion.Fade(settings ? SettingsPage : Dashboard);
    }

    internal void Configure(Preferences preferences, bool auto, string version)
    {
        pet = preferences.Pet;
        Header.Configure(SettingsPage.Visibility == Visibility.Visible);
        SettingsPage.Configure(preferences, auto, version);
    }

    internal void Render(Snapshot snapshot)
    {
        Header.Stage.Show(pet, snapshot);
        Dashboard.Render(pet, snapshot);
        Particles.Update(snapshot);
        Operation(snapshot.Update, busy, notice);
    }

    internal void Operation(UpdateInfo? info, bool running, string? status = null)
    {
        busy = running;
        notice = status;
        SettingsPage.Auto.IsEnabled = !busy;
        Dashboard.Banner.Render(info, busy, notice, false);
        SettingsPage.Banner.Render(info, busy, notice, true);
    }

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
}
