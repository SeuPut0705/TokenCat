using System.Windows.Input;
using System.Windows.Media.Imaging;

namespace TokenPet;

public partial class WidgetWindow : Window
{
    internal event Action? Clicked;
    internal event Action? Moved;
    Point? press;

    public WidgetWindow() => InitializeComponent();

    internal void Frame(BitmapSource source) => PetImage.Source = source;

    internal void Render(Snapshot snapshot, Metrics metrics)
    {
        Ai.Text = snapshot.ActiveSessionCount.ToString();
        AiLabel.Foreground = Palette.Brush(snapshot.WorkingSessionCount > 0 ? "Mint" : "Secondary");
        Ai.Foreground = Palette.Brush(snapshot.WorkingSessionCount > 0 ? "Mint" : "Primary");
        Cpu.Text = $"{metrics.CpuPercent}%";
        Ram.Text = $"{metrics.RamPercent}%";
        Disk.Text = $"{metrics.DiskPercent}%";
        Disk.Foreground = Palette.Brush(metrics.DiskPercent >= 90 ? "Amber" : "Primary");
        Avg.Text = Wire.Rate(snapshot.AggregateMeasuredTps);
    }

    void Press(object sender, MouseButtonEventArgs e)
    {
        press = e.GetPosition(this);
        CaptureMouse();
    }

    void Move(object sender, MouseEventArgs e)
    {
        if (press is not Point start || e.LeftButton != MouseButtonState.Pressed) return;
        var delta = e.GetPosition(this) - start;
        if (Math.Abs(delta.X) < SystemParameters.MinimumHorizontalDragDistance &&
            Math.Abs(delta.Y) < SystemParameters.MinimumVerticalDragDistance) return;
        press = null;
        ReleaseMouseCapture();
        if (Mouse.LeftButton == MouseButtonState.Pressed) DragMove();
        Moved?.Invoke();
    }

    void Release(object sender, MouseButtonEventArgs e)
    {
        ReleaseMouseCapture();
        if (press != null) Clicked?.Invoke();
        press = null;
    }
}
