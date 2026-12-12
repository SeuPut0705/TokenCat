using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Threading.Tasks;
using System.Windows.Media.Imaging;
using System.Windows.Threading;
using Microsoft.Win32;
using Drawing = System.Drawing;
using Forms = System.Windows.Forms;

namespace TokenPet;

internal sealed class Desktop : IDisposable
{
    readonly Application app;
    readonly Forms.NotifyIcon tray = new();
    readonly Forms.ContextMenuStrip menu = new();
    readonly Forms.ToolStripMenuItem open = new(), visibility = new(), exit = new();
    readonly DispatcherTimer sample = new(DispatcherPriority.Background) { Interval = TimeSpan.FromSeconds(1) };
    readonly WidgetWindow widget = new();
    readonly FlyoutWindow flyout = new();
    Preferences preferences = Preferences.Load();
    Core core;
    Snapshot snapshot;
    bool automatic, restarting, closing;
    Task? operation;
    Drawing.Point? lastTray;
    Drawing.Icon? icon;

    public Desktop(Application app)
    {
        this.app = app;
        core = new Core(app.Dispatcher, Receive);
        snapshot = core.Snapshot;
        var config = core.Config;
        automatic = config["auto_check_updates"]!.GetValue<bool>();
        TokenPetI18n.Set(config["language"]!.GetValue<string>() == "en", app.Resources);

        menu.Items.AddRange([open, visibility, new Forms.ToolStripSeparator(), exit]);
        open.Click += (_, _) => ToggleFlyout(lastTray);
        visibility.Click += (_, _) =>
        {
            Save(preferences with { ShowWidget = !preferences.ShowWidget });
            ShowWidget();
        };
        exit.Click += (_, _) => app.Shutdown();
        tray.ContextMenuStrip = menu;
        tray.MouseDown += (_, _) => lastTray = Forms.Cursor.Position;
        tray.MouseClick += (_, e) =>
        {
            if (e.Button == Forms.MouseButtons.Left) ToggleFlyout(Forms.Cursor.Position);
        };
        widget.Clicked += () => ToggleFlyout(lastTray);
        widget.Moved += () =>
        {
            var position = Placement.Position(widget);
            Save(preferences with { X = position.X, Y = position.Y });
        };
        widget.Closing += KeepResident;
        flyout.Closing += KeepResident;
        flyout.ThemeChanged += theme => Save(preferences with { Theme = theme });
        flyout.PetChanged += pet => Save(preferences with { Pet = pet });
        flyout.LanguageChanged += ChangeLanguage;
        flyout.AutoChanged += ChangeAutomatic;
        flyout.UpdateRequested += Update;
        sample.Tick += (_, _) => { if (!restarting) widget.Render(snapshot, core.Metrics); };
        SystemEvents.UserPreferenceChanged += UserPreferenceChanged;
        SystemEvents.DisplaySettingsChanged += DisplaysChanged;
        Configure();
        // Warm the hidden flyout once. All subsequent opens reuse its HWND and visual tree.
        new System.Windows.Interop.WindowInteropHelper(flyout).EnsureHandle();
        flyout.UpdateLayout();
        ShowWidget();
        tray.Visible = true;
    }

    void KeepResident(object? sender, CancelEventArgs e)
    {
        if (closing || app.Dispatcher.HasShutdownStarted) return;
        e.Cancel = true;
        ((Window)sender!).Hide();
        if (sender == widget)
        {
            Save(preferences with { ShowWidget = false });
            ShowWidget();
        }
    }

    void ShowWidget()
    {
        if (preferences.ShowWidget)
        {
            Drawing.Point? saved = preferences is { X: int x, Y: int y } ? new(x, y) : null;
            Placement.Move(widget, saved);
            widget.Show();
            sample.Start();
        }
        else
        {
            widget.Hide();
            sample.Stop();
        }
    }

    void ToggleFlyout(Drawing.Point? trayPoint)
    {
        if (flyout.IsVisible) { flyout.Hide(); return; }
        // Clicking the tray or widget can deactivate the flyout before MouseUp.
        if (flyout.DismissedAt != 0 && Environment.TickCount64 - flyout.DismissedAt < 220) return;
        flyout.Page(false);
        var area = Forms.Screen.PrimaryScreen!.WorkingArea;
        Placement.Move(flyout, tray: trayPoint ?? new Drawing.Point(area.Right - 1, area.Bottom - 1));
        flyout.Show();
        flyout.Activate();
    }

    void Receive(Snapshot value)
    {
        if (closing || restarting) return;
        snapshot = value;
        widget.Render(value, core.Metrics);
        flyout.Render(value);
    }

    void Configure()
    {
        TokenPetTheme.Set(preferences.Theme, app.Resources);
        open.Text = TokenPetI18n.Get("open");
        visibility.Text = TokenPetI18n.Get("showWidget");
        visibility.Checked = preferences.ShowWidget;
        exit.Text = TokenPetI18n.Get("exit");
        tray.Text = TokenPetI18n.Get("tray");
        var oldIcon = icon;
        tray.Icon = icon = TrayIcon(preferences.Pet);
        oldIcon?.Dispose();
        widget.Pet = preferences.Pet;
        flyout.Configure(preferences, automatic, Native.Version);
        Receive(snapshot);
    }

    void Save(Preferences next)
    {
        try
        {
            var refresh = next.Theme != preferences.Theme || next.Pet != preferences.Pet;
            next.Save();
            preferences = next;
            visibility.Checked = next.ShowWidget;
            if (refresh) Configure();
        }
        catch (Exception e) { ShowError(e); }
    }

    void ChangeLanguage(bool english)
    {
        if (restarting || english == TokenPetI18n.English) return;
        try
        {
            core.Save("language", english ? "en" : "ko");
            TokenPetI18n.Set(english, app.Resources);
            Configure();
        }
        catch (Exception e) { ShowError(e); }
    }

    async void ChangeAutomatic()
    {
        if (operation != null) return;
        try
        {
            core.Save("auto_check_updates", !automatic);
            automatic = !automatic;
            Configure();
            restarting = true;
            flyout.Operation(snapshot.Update, true);
            // Collector options are read once by tokencat_start.
            operation = Task.Run(() =>
            {
                core.Dispose();
                core = new Core(app.Dispatcher, Receive);
            });
            await operation;
            restarting = false;
            Receive(core.Snapshot);
        }
        catch (Exception e)
        {
            ShowError(e);
            if (restarting) app.Shutdown(1);
        }
        finally
        {
            operation = null;
            flyout.Operation(snapshot.Update, false);
        }
    }

    async void Update(bool apply)
    {
        if (operation != null) return;
        flyout.Operation(snapshot.Update, true, apply ? "applying" : "checking");
        try
        {
            if (apply)
            {
                operation = Task.Run(core.Apply);
                await operation;
                app.Shutdown();
            }
            else
            {
                var check = Task.Run(core.Check);
                operation = check;
                var info = await check;
                snapshot = snapshot with { Update = info };
                flyout.Operation(info, false);
            }
        }
        catch (Exception e)
        {
            flyout.Operation(snapshot.Update, false, "failed");
            tray.ShowBalloonTip(5000, TokenPetI18n.Get("failed"), e.Message, Forms.ToolTipIcon.Error);
        }
        finally { operation = null; }
    }

    void ShowError(Exception e) =>
        MessageBox.Show(TokenPetI18n.Get("saveFailed") + "\n" + e.Message, TokenPetI18n.Get("brand"), MessageBoxButton.OK, MessageBoxImage.Error);

    void UserPreferenceChanged(object sender, UserPreferenceChangedEventArgs e) =>
        app.Dispatcher.InvokeAsync(() => { if (!closing && preferences.Theme == Theme.System) Configure(); });
    void DisplaysChanged(object? sender, EventArgs e) =>
        app.Dispatcher.InvokeAsync(() => { if (!closing) ShowWidget(); });

    [DllImport("user32.dll")]
    static extern bool DestroyIcon(nint icon);

    static Drawing.Icon TrayIcon(Pet pet)
    {
        var image = PetSpriteKit.Get(pet, Mood.Idle, 0);
        var head = new CroppedBitmap(image, new Int32Rect(13, 2, 16, 16));
        var encoder = new PngBitmapEncoder();
        encoder.Frames.Add(BitmapFrame.Create(head));
        using var stream = new MemoryStream();
        encoder.Save(stream);
        stream.Position = 0;
        using var bitmap = new Drawing.Bitmap(stream);
        var handle = bitmap.GetHicon();
        try { return (Drawing.Icon)Drawing.Icon.FromHandle(handle).Clone(); }
        finally { DestroyIcon(handle); }
    }

    public void Dispose()
    {
        closing = true;
        SystemEvents.UserPreferenceChanged -= UserPreferenceChanged;
        SystemEvents.DisplaySettingsChanged -= DisplaysChanged;
        sample.Stop();
        tray.Dispose();
        menu.Dispose();
        icon?.Dispose();
        // Shutdown must drain every FFI call, including a user-initiated check on exit.
        try { operation?.GetAwaiter().GetResult(); }
        catch (Exception e) { System.Diagnostics.Debug.WriteLine(e); }
        core.Dispose();
    }
}
