using System.Windows.Input;

namespace TokenPet;

public partial class WidgetWindow : Window
{
    internal event Action? Clicked;
    internal event Action? Moved;
    Point? press;

    public WidgetWindow() => InitializeComponent();

    internal Pet Pet { get; set; }
    internal void Render(Snapshot snapshot, Metrics metrics) => Pill.Render(Pet, snapshot, metrics);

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
        if (press != null)
        {
            Pill.Stage.React();
            Clicked?.Invoke();
        }
        press = null;
    }
}
