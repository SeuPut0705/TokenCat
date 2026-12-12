namespace TokenPet.UIKit;

public partial class MetricTile : UserControl
{
    public MetricTile() => InitializeComponent();

    public string Symbol { set => Icon.Symbol = value; }
    public string LabelKey { set => Label.SetResourceReference(TextBlock.TextProperty, "L." + value); }
    public bool Compact
    {
        set
        {
            if (!value) return;
            Scale.Height = 20;
            Scale.HorizontalAlignment = Heading.HorizontalAlignment = HorizontalAlignment.Center;
            Hint.Visibility = Visibility.Collapsed;
            Label.SetResourceReference(FontSizeProperty, "TypeTiny");
            Icon.Width = Icon.Height = 12;
            Number.FontSize = 15;
        }
    }

    internal void Set(string value, string? hint = null, string? accent = null)
    {
        Number.Text = value;
        Hint.Text = hint;
        Icon.Foreground = TokenPetTheme.Brush(accent ?? "Secondary");
        Number.Foreground = TokenPetTheme.Brush(accent ?? "Primary");
    }
}
