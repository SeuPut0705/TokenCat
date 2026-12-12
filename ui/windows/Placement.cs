using System.Drawing;
using System.Runtime.InteropServices;
using System.Windows.Interop;
using System.Windows.Forms;
using Point = System.Drawing.Point;

namespace TokenPet;

// Save desktop pixels, not WPF device-independent units. Screen.WorkingArea
// accounts for the taskbar, negative monitor origins and disconnected displays.
internal static class Placement
{
    [StructLayout(LayoutKind.Sequential)]
    struct Rect { internal int Left, Top, Right, Bottom; }

    [DllImport("user32.dll")]
    static extern bool GetWindowRect(nint window, out Rect rect);
    [DllImport("user32.dll")]
    static extern bool SetWindowPos(nint window, nint after, int x, int y, int width, int height, uint flags);
    [DllImport("shcore.dll")]
    static extern int GetDpiForMonitor(nint monitor, int kind, out uint x, out uint y);
    [DllImport("user32.dll")]
    static extern nint MonitorFromPoint(Point point, uint flags);

    public static Point Position(Window window)
    {
        GetWindowRect(new WindowInteropHelper(window).Handle, out var rect);
        return new Point(rect.Left, rect.Top);
    }

    public static void Move(Window window, Point? saved = null, Point? tray = null)
    {
        var location = saved ?? tray ?? Screen.PrimaryScreen!.WorkingArea.Location;
        var screen = Screen.FromPoint(location);
        var area = screen.WorkingArea;
        GetDpiForMonitor(MonitorFromPoint(location, 2), 0, out var dpi, out _);
        int Pixels(double dips) => (int)Math.Round(dips * (dpi > 0 ? dpi : 96) / 96);
        int w = Pixels(window.Width), h = Pixels(window.Height);
        int x = saved?.X ?? (tray?.X - w / 2) ?? area.Right - w - Pixels(8);
        int y = saved?.Y ?? area.Bottom - h - (tray != null ? 0 : Pixels(8));
        if (tray is Point icon)
        {
            if (icon.Y < area.Top) y = area.Top;
            else if (icon.X < area.Left || icon.X >= area.Right) y = icon.Y - h / 2;
        }
        x = Math.Clamp(x, area.Left, Math.Max(area.Left, area.Right - w));
        y = Math.Clamp(y, area.Top, Math.Max(area.Top, area.Bottom - h));
        const int noActivateOrReorder = 0x0010 | 0x0004;
        SetWindowPos(new WindowInteropHelper(window).EnsureHandle(), 0, x, y, w, h, noActivateOrReorder);
    }
}
