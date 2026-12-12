using System.Windows.Media.Animation;
using static TokenPet.UIKit.TokenPetTheme;

namespace TokenPet.UIKit;

public partial class SessionRow : UserControl
{
    public SessionRow()
    {
        InitializeComponent();
        IsVisibleChanged += (_, _) => Animate();
        DataContextChanged += (_, _) => Animate();
        Loaded += (_, _) => SystemParameters.StaticPropertyChanged += OnMotionChanged;
        Unloaded += (_, _) => SystemParameters.StaticPropertyChanged -= OnMotionChanged;
    }

    void OnMotionChanged(object? sender, System.ComponentModel.PropertyChangedEventArgs args) => Animate();

    void Animate()
    {
        bool enabled = IsVisible && DataContext is Item { Busy: true } && SystemParameters.ClientAreaAnimation;
        Pulse.BeginAnimation(OpacityProperty, enabled ? new DoubleAnimation(.08, .4, TimeSpan.FromSeconds(.75))
        {
            AutoReverse = true, RepeatBehavior = RepeatBehavior.Forever
        } : null);
    }

    internal record Item(string Name, string Detail, string State, Brush Dot, bool Busy,
        string Rate, Brush RateColor, Brush Background, string Icon, double? SparkIntensity);

    internal static Item From(Session session)
    {
        var dot = session.State switch
        {
            "working" => "Mint", "thinking" => "Sky", "waiting" => "Amber",
            "error" => "Coral", _ => "Secondary"
        };
        var detail = string.IsNullOrEmpty(session.Model) ? session.Label : session.Model;
        var color = session.Key switch
        {
            "claude_code" => "Claude", "codex" => "Codex", "antigravity" => "Antigravity",
            "momo" => "Momo", _ => "Neutral"
        };
        return new(session.Name, detail, TokenPetI18n.Get(session.State), Brush(dot),
            session.State is "working" or "thinking", session.Rate,
            Brush(session.Speed is { Measured: true } ? "Primary" : "Secondary"), Brush(color),
            color == "Neutral" ? "ai" : session.Key,
            session.State == "working" ? ParticleLayer.Intensity(session.Speed is { Measured: true } s ? s.OutputTps : null) : null);
    }
}
