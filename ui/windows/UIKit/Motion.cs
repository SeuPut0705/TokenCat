using System.Windows.Media.Animation;

namespace TokenPet.UIKit;

internal static class Motion
{
    internal static void EnableHover()
    {
        EventManager.RegisterClassHandler(typeof(Button), MouseEnterEvent, new System.Windows.Input.MouseEventHandler(Hover));
        EventManager.RegisterClassHandler(typeof(Button), MouseLeaveEvent, new System.Windows.Input.MouseEventHandler(Hover));
    }

    static readonly RoutedEvent MouseEnterEvent = UIElement.MouseEnterEvent, MouseLeaveEvent = UIElement.MouseLeaveEvent;

    static void Hover(object sender, RoutedEventArgs e)
    {
        var button = (Button)sender;
        if (button.Template?.FindName("Highlight", button) is Border highlight)
            Fade(highlight, highlight.Opacity, button.IsMouseOver ? .12 : 0);
    }

    public static void Fade(UIElement target, double from = .6, double to = 1)
    {
        target.Opacity = to;
        if (!SystemParameters.ClientAreaAnimation || !target.IsVisible) return;
        target.BeginAnimation(UIElement.OpacityProperty, new DoubleAnimation(from, to, TimeSpan.FromMilliseconds(125))
        {
            FillBehavior = FillBehavior.Stop
        });
    }
}
