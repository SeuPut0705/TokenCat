namespace TokenPet.UIKit;

public partial class UpdateBanner : UserControl
{
    public UpdateBanner() => InitializeComponent();
    internal event Action<bool>? Requested;

    internal void Render(UpdateInfo? info, bool busy, string? notice, bool settings)
    {
        var available = info?.UpdateAvailable == true;
        var title = available ? TokenPetI18n.Format("available", TokenPetI18n.Format("version", info!.LatestVersion?.TrimStart('v') ?? ""))
            : TokenPetI18n.Get(info == null ? "checkHint" : "current");
        Visibility = settings || available ? Visibility.Visible : Visibility.Collapsed;
        Check.Visibility = settings ? Visibility.Visible : Visibility.Collapsed;
        Install.Visibility = available ? Visibility.Visible : Visibility.Collapsed;
        Install.IsEnabled = Check.IsEnabled = !busy;
        Status.Text = notice == null ? title : TokenPetI18n.Get(notice);
        Status.ToolTip = Status.Text;
        Status.Foreground = TokenPetTheme.Brush(notice == "failed" ? "Coral" : available ? "Indigo" : "Secondary");
        Frame.Background = TokenPetTheme.Brush(available ? "UpdateSurface" : "Tile");
    }

    void Apply(object sender, RoutedEventArgs e) => Requested?.Invoke(true);
    void CheckNow(object sender, RoutedEventArgs e) => Requested?.Invoke(false);
}
