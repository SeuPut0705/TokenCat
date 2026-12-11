using System.IO;
using System.ComponentModel;
using System.Diagnostics;
using System.Windows;
using System.Windows.Threading;
using Microsoft.Win32;
using static TokenCat.Lang;
using Color = System.Windows.Media.Color;
using Drawing = System.Drawing;
using Forms = System.Windows.Forms;

namespace TokenCat;

/// App.swift's AppDelegate for Windows: the tray icon and its menu, the flyout, "Open as window", Settings, notifications,
/// the character and the automatic telemetry connection. Everything here runs on the WPF dispatcher.
sealed class Shell
{
    public const string OnboardingSeenKey = "onboardingSeen";

    readonly Application app;
    readonly Dispatcher dispatcher = Dispatcher.CurrentDispatcher;
    readonly Preferences preferences = new(SettingsStore.Shared);
    readonly TelemetryCollector collector = new();
    readonly WindowsSystemSampler sampler = new();
    readonly LiveMonitor monitor;
    readonly Updater updater = new();
    readonly Forms.ContextMenuStrip trayMenu = new();
    readonly TrayIcon tray;
    readonly RunnerAnimator animator;
    readonly DispatcherTimer frameTimer = new(DispatcherPriority.Render), replanTimer = new();
    readonly AttentionTracker attention = new();
    readonly Flyout flyout;
    bool highContrast = Theme.HighContrast, materials = Theme.Materials;
    (Color, Color, Color, Color, Color, Color, Color, Color) highContrastPalette = SystemPalette();
    readonly Widget widget = new();
    readonly DashboardActions actions;
    readonly List<string> playedContent = [];
    DashboardWindow? window;
    SettingsWindow? settings;
    RunnerDirector director;
    RunnerActivity activity = new() { Known = false };
    Dictionary<string, AttentionSignal> latestSignals = [];
    MonitorState? state, pending;
    int publishQueued;
    UpdateState update = new();
    string? setupNote;
    TelemetrySetupFailure? setupFailure;
    IReadOnlyList<TelemetrySetupNote> connectNotes = [];
    bool? claudeBridged;
    bool setupInFlight, locked, suspended, displayOff, quitting;
    IntPtr displayWatch;
    DateTimeOffset? quietSince;
    string? balloonGroup;
    /// A `Stopwatch` timestamp: the wall clock set back must not swallow tray clicks for that long.
    long hiddenAt;
    Drawing.Point anchor;
    bool anchorBelow;

    public Shell(Application app)
    {
        this.app = app;
        actions = new DashboardActions(() => OpenSettings(), Quit, ShowAbout, OpenTaskManager, OpenWindow,
            () => OpenSettings(SettingsPage.Telemetry), HandleUpdate, () => monitor!.Refresh(), () =>
            {
                SettingsStore.Shared.Set(OnboardingSeenKey, true);
                RefreshViews();
            });
        animator = new RunnerAnimator(RunnerManifest.Parse(Sprites.Resource("runner-v2.json")), () => DateTimeOffset.UtcNow);
        tray = new TrayIcon(trayMenu);
        flyout = new Flyout(actions);
        var wsl = new WslDiscovery();
        var limits = new LiveLimits(AppPaths.Home, Updater.CurrentVersion, env: EnvironmentResolver.Lookup);
        monitor = new LiveMonitor(new MonitorOptions(AppPaths.Home, AppPaths.Support, sampler.Sample, collector,
            ReadLimits: limits.Read, ForgetLimits: limits.Forget, Environment: EnvironmentResolver.Lookup, Wsl: wsl));
    }

    MonitorState Current => state ?? monitor.Current;

    public void Start()
    {
        tray.OnLeftClick(TrayClicked);
        // The second press of a double-click hid the flyout the first one opened: show it again, without the click guard.
        tray.OnLeftDoubleClick(() => dispatcher.BeginInvoke(DispatcherPriority.Background, () =>
        {
            if (window is { IsVisible: true }) Front(window);
            else if (!flyout.IsVisible) ShowFlyout(Forms.Cursor.Position);
        }));
        tray.OnBalloonClick(() => OpenDashboard(balloonGroup));
        widget.Clicked += WidgetClicked;
        widget.MenuRequested += () =>
        {
            Native.Foreground(widget);
            trayMenu.Show(Forms.Cursor.Position);
        };
        widget.Dropped += bounds => WidgetPlacement.Save(SettingsStore.Shared, DisplayKey, bounds);
        widget.Zoomed += notches => Zoom(preferences, notches);
        // Built at open, like the mac quick menu. WinForms pre-cancels opening an empty strip, so un-cancel it once filled.
        trayMenu.Opening += (_, e) => { HideFlyout(); Menus.Fill(trayMenu, BuildTrayMenu); e.Cancel = false; };
        flyout.Deactivated += (_, _) => { if (!Menus.IsOpen) HideFlyout(); };
        flyout.KeyDown += (_, e) => { if (e.Key == System.Windows.Input.Key.Escape) HideFlyout(); };
        // Alt+F4 hides it like Esc: a closed window can't be shown again. app.Shutdown closes it regardless.
        flyout.Closing += (_, e) => { e.Cancel = true; dispatcher.BeginInvoke(HideFlyout); };
        flyout.SizeChanged += (_, _) => { if (flyout.IsVisible) Native.Place(flyout, anchor, onto: false, below: anchorBelow); };
        flyout.DraggedOut += Detach;
        Menus.Closed += () => { if (flyout.IsVisible) flyout.Activate(); };
        // The frame timer follows the animator's own arming only, so a publish with an unchanged plan never restarts it.
        animator.Scheduled = ArmFrame;
        frameTimer.Tick += (_, _) => { frameTimer.Stop(); animator.Advance(); RenderTray(); };
        replanTimer.Tick += (_, _) => { replanTimer.Stop(); PlanRunner(); };

        monitor.Updated += next =>
        {
            Volatile.Write(ref pending, next);
            if (Interlocked.Exchange(ref publishQueued, 1) == 0)
                dispatcher.BeginInvoke(() => { Volatile.Write(ref publishQueued, 0); if (Volatile.Read(ref pending) is { } latest) Publish(latest); });
        };
        updater.StateChanged += next => dispatcher.BeginInvoke(() => { update = next; RefreshViews(); });
        updater.Discovered += release => dispatcher.BeginInvoke(() => UpdateDiscovered(release));
        updater.Shutdown = () => dispatcher.BeginInvoke(Quit);
        preferences.PropertyChanged += (_, _) => dispatcher.BeginInvoke(() =>
        {
            RenderTray(); // a new character draws the same pose and frame
            UpdateWidget();
            PlanRunner();
            updater.SetAutomatic(preferences.AutoCheckUpdates);
            SyncLimits();
            RefreshViews();
        });
        SystemEvents.UserPreferenceChanged += OnPreferenceChanged;
        SystemEvents.DisplaySettingsChanged += OnDisplayChanged;
        SystemEvents.SessionSwitch += OnSessionSwitch;
        SystemEvents.PowerModeChanged += OnPowerModeChanged;
        SystemEvents.TimeChanged += OnTimeChanged;

        tray.Visible = true;
        RenderTray();
        collector.Start(() => dispatcher.BeginInvoke(ConnectTelemetryAutomatically));
        monitor.Start();
        displayWatch = Native.WatchDisplay(on => dispatcher.BeginInvoke(() => { displayOff = !on; SyncLimits(); }));
        SyncLimits();
        updater.Start(preferences.AutoCheckUpdates);
        Publish(monitor.Current);

        // The first-run hint belongs in the welcome card, not an unsolicited notification (all alerts default off).
        if (ShouldOpenFirstRun(SettingsStore.Shared)) OpenAtCorner();
    }

    internal static bool ShouldOpenFirstRun(SettingsStore store)
    {
        const string key = "trayTipShown"; // Preserve the one-time gate for upgraded installations too.
        if (store.Get<bool?>(key) == true) return false;
        store.Set(key, true);
        return store.Get<bool?>(OnboardingSeenKey) != true;
    }

    /// A second launch (payload-free hand-off) opens the dashboard at the primary work area's corner on the taskbar's side
    /// (Windows 10 allows it on any edge); Place clamps it into the work area.
    public void OpenAtCorner()
    {
        if (window is { IsVisible: true }) { Front(window); return; }
        var screen = Forms.Screen.PrimaryScreen!;
        ShowFlyout(Corner(screen.WorkingArea, screen.Bounds));
    }

    /// The work area's corner nearest the taskbar: the edge where it is inset from the screen, else bottom-right.
    internal static Drawing.Point Corner(Drawing.Rectangle area, Drawing.Rectangle bounds) =>
        new(area.Left > bounds.Left ? area.Left : area.Right, area.Top > bounds.Top ? area.Top : area.Bottom);

    static (Color, Color, Color, Color, Color, Color, Color, Color) SystemPalette() =>
        (SystemColors.WindowColor, SystemColors.WindowTextColor, SystemColors.ControlColor, SystemColors.GrayTextColor,
            SystemColors.HighlightColor, SystemColors.HighlightTextColor, SystemColors.HotTrackColor, SystemColors.ControlDarkColor);

    void OnPreferenceChanged(object? sender, UserPreferenceChangedEventArgs e) => dispatcher.BeginInvoke(() =>
    {
        EnvironmentResolver.Invalidate();
        var dark = !Theme.AppsUseLightTheme();
        var palette = SystemPalette();
        if (dark != Theme.Dark || highContrast != Theme.HighContrast || materials != Theme.Materials || Theme.HighContrast && palette != highContrastPalette)
        {
            Theme.Dark = dark;
            highContrast = Theme.HighContrast;
            materials = Theme.Materials;
            highContrastPalette = palette;
            // WinForms menus read the mode once per call; Theme.Dark is already set, so the re-entrant change skips this.
            Forms.Application.SetColorMode(Forms.SystemColorMode.System);
            flyout.Rebuild(actions);
            widget.Restyle();
            window?.Rebuild(actions);
            settings?.Rebuild();
            RefreshViews();
        }
        tray.Resize(); // the dot outline follows the taskbar tone
        PlanRunner(); // animation effects may have been turned off
    });

    /// .NET caches the local time zone: a new one would otherwise show 오늘/어제 and times in the old zone until restart.
    void OnTimeChanged(object? sender, EventArgs e) => TimeZoneInfo.ClearCachedData();

    /// A new monitor set brings back the widget position saved for it, or keeps the widget on a screen that remains.
    void OnDisplayChanged(object? sender, EventArgs e) => dispatcher.BeginInvoke(() =>
    {
        tray.Resize();
        RenderTray();
        if (!quitting && widget.IsVisible) widget.Present(WidgetPlacement.Saved(SettingsStore.Shared, DisplayKey) ?? Native.Bounds(widget));
    });

    void OnSessionSwitch(object? sender, SessionSwitchEventArgs e) => dispatcher.BeginInvoke(() =>
    {
        if (e.Reason == SessionSwitchReason.SessionLock) locked = true;
        else if (e.Reason == SessionSwitchReason.SessionUnlock) locked = false;
        PlanRunner();
    });

    void OnPowerModeChanged(object? sender, PowerModeChangedEventArgs e) => dispatcher.BeginInvoke(() =>
    {
        if (e.Mode == PowerModes.Suspend) suspended = true;
        else if (e.Mode == PowerModes.Resume) { suspended = false; updater.SystemDidWake(); }
        SyncLimits();
        PlanRunner();
    });

    /// Runs once per monitor publish: the tooltip, the character's state, notifications and the visible views.
    void Publish(MonitorState next)
    {
        if (quitting) return;
        state = next;
        // Before the first sample the snapshot says "no battery" by default.
        if (next.HasSample) preferences.HasBattery = next.System.BatteryPresent;
        var groups = next.Groups;
        var now = DateTimeOffset.UtcNow;
        activity = new RunnerActivity(groups, next.HasSample ? next.System.CpuPercent : null, now) { Known = next.TokensSampledAt is not null };
        if (activity.Known) director.Observe(activity, now);
        quietSince = director.QuietSince(activity);
        PlanRunner();
        // The baseline is the first real token sample, so sessions already waiting at launch are not announced.
        if (next.TokensSampledAt is not null) HandleAttention(groups);
        var counts = next.Sessions.Counts;
        var tooltip = StatusBarContent.Tooltip(next.System, counts, new StatusAISummary(groups, counts), next.HasSample, next.TokensSampledAt is not null);
        tray.Tooltip = tooltip;
        Ui.Help(widget, tooltip);
        UpdateWidget();
        RefreshViews();
    }

    DashboardInput Input() => new(Current, update, preferences.DismissedUpdateVersion, quietSince, setupNote, setupFailure, connectNotes, claudeBridged,
        SettingsStore.Shared.Get<bool?>(OnboardingSeenKey) == true, SettingsStore.Shared.Get<bool?>(TelemetrySetup.OptOutKey) == true);

    SettingsInput SettingsInput() => new(Input(), collector.LastBatchAt, LoginItem.Status, animator.Current.Pose, setupInFlight);

    /// Only what is on screen re-renders (the mac releases a closed popover's views).
    void RefreshViews()
    {
        if (quitting) return;
        if (flyout.IsVisible) flyout.Dashboard.Show(Input());
        if (window is { IsVisible: true }) window.Dashboard.Show(Input());
        if (settings is { IsVisible: true }) settings.Refresh(SettingsInput());
    }

    /// A panel behind other windows doesn't count, so its notifications still arrive.
    bool DashboardVisible => flyout.IsVisible || window is { IsVisible: true, IsActive: true };

    /// Live usage limits poll while the setting is on and the PC is awake with a screen on; every minute while the flyout or an
    /// unminimized dashboard/settings window shows them. The same visibility enables adaptive local polling.
    void SyncLimits()
    {
        if (quitting) return;
        var visible = flyout.IsVisible || window is { IsVisible: true, WindowState: not WindowState.Minimized }
            || settings is { IsVisible: true, WindowState: not WindowState.Minimized };
        monitor.SetDashboardVisible(visible);
        monitor.WatchLimits(preferences.LiveUsageLimits && !suspended && !displayOff, visible);
    }

    // MARK: Character

    StateDot Dot => Current.Groups.Any(group => group.State == SessionDisplayState.Input) ? StateDot.Attention
        : Current.Groups.Any(group => group.State == SessionDisplayState.Retrying) ? StateDot.Warning : StateDot.None;

    void PlanRunner()
    {
        var plan = director.Plan(preferences.AnimationSource, activity, DateTimeOffset.UtcNow, reduceMotion: !SystemParameters.ClientAreaAnimation);
        animator.Paused = locked || suspended;
        animator.Apply(plan);
        replanTimer.Stop();
        if (plan.Until is { } until)
        {
            replanTimer.Interval = TimeSpan.FromMilliseconds(Math.Max(50, (until - DateTimeOffset.UtcNow).TotalMilliseconds));
            replanTimer.Start();
        }
        RenderTray();
    }

    /// Nothing animates while the session is locked or the PC sleeps (§4.1): `Paused` disarms it (null).
    void ArmFrame(TimeSpan? delay)
    {
        frameTimer.Stop();
        if (delay is not { } next) return;
        frameTimer.Interval = next < TimeSpan.FromMilliseconds(15) ? TimeSpan.FromMilliseconds(15) : next;
        frameTimer.Start();
    }

    void RenderTray()
    {
        if (quitting) return;
        var (pose, frame, fx) = animator.Current;
        tray.Render(preferences.Character, pose, frame, fx, Dot);
        if (widget.IsVisible) widget.View.UpdateRunner(preferences.Character, pose, frame, fx);
    }

    // MARK: Widget

    static string DisplayKey => WidgetPlacement.DisplayKey(Forms.Screen.AllScreens.Select(screen => screen.Bounds));

    /// Shown while "화면에 위젯 표시" is on and no full-screen app is in front, checked on every publish (about once a second).
    void UpdateWidget()
    {
        if (quitting) return;
        if (!preferences.ShowWidget || Native.FullScreenForeground())
        {
            widget.Hide();
            return;
        }
        widget.View.Update(StatusBarContent.Metrics(Current, preferences.Layout, preferences.ShownItems), preferences.Layout, preferences.ShowRunner,
            preferences.WidgetScale);
        var (pose, frame, fx) = animator.Current;
        widget.View.UpdateRunner(preferences.Character, pose, frame, fx);
        if (!widget.IsVisible) widget.Present(WidgetPlacement.Saved(SettingsStore.Shared, DisplayKey));
    }

    /// The widget never takes the focus, so a click on it doesn't deactivate (hide) an open flyout: it toggles it here.
    void WidgetClicked()
    {
        if (flyout.IsVisible) { HideFlyout(); return; }
        if (Stopwatch.GetElapsedTime(hiddenAt) < TimeSpan.FromMilliseconds(300)) return;
        if (window is { IsVisible: true }) { Front(window); return; }
        var bounds = Native.Bounds(widget);
        var (at, below) = WidgetPlacement.FlyoutAnchor(bounds, Forms.Screen.FromRectangle(bounds).WorkingArea, Native.Pixels(widget, 6));
        ShowFlyout(at, below);
    }

    /// Ctrl + mouse wheel over the widget: one size per notch, up for bigger.
    internal static void Zoom(Preferences preferences, int notches) => preferences.WidgetScale = Preferences.Step(preferences.WidgetScale, notches);

    /// "위젯 크기": every size with the current one checked (the tray and widget menu, and Settings › 위젯).
    internal static void SizeMenu(MenuBuilder menu, Preferences preferences)
    {
        foreach (var scale in Preferences.WidgetScales)
            menu.Add($"{scale}%", () => preferences.WidgetScale = scale, check: preferences.WidgetScale == scale);
    }

    // MARK: Notifications

    void HandleAttention(IReadOnlyList<SessionGroup> groups)
    {
        var signals = AttentionSignal.Make(groups);
        latestSignals = signals.GroupBy(signal => signal.Id).ToDictionary(group => group.Key, group => group.First());
        // The baseline always advances, so turning a toggle on later never replays old transitions.
        foreach (var attentionEvent in attention.Update(signals))
        {
            switch (attentionEvent)
            {
                case { Kind: AttentionKind.Input }:
                    if (preferences.NotifyInput && !DashboardVisible) Balloon(attentionEvent);
                    break;
                case { Kind: AttentionKind.Finished } finished:
                    // A Stop hook can continue the turn right after a soft close; act only if it stayed closed.
                    After(TimeSpan.FromSeconds(3), () =>
                    {
                        if (latestSignals.GetValueOrDefault(finished.Signal.Id)?.Live == true) return;
                        TurnEnded(finished.Signal);
                        if (preferences.NotifyTurnComplete && !DashboardVisible) Balloon(finished);
                    });
                    break;
            }
        }
    }

    /// A confirmed turn end plays the character's `content` once per signal and event time, whatever the toggles (K-5).
    void TurnEnded(AttentionSignal signal)
    {
        if (signal.ContentKey is not { } key || playedContent.Contains(key)) return;
        playedContent.Add(key);
        if (playedContent.Count > 64) playedContent.RemoveRange(0, playedContent.Count - 64);
        if (preferences.AnimationSource != RunnerMotion.Activity) return;
        if (animator.PlayContent()) RenderTray();
    }

    void Balloon(AttentionEvent attentionEvent)
    {
        if (quitting) return;
        balloonGroup = attentionEvent.Signal.Id;
        tray.Balloon(attentionEvent.Title, string.Join("\n", new[] { attentionEvent.Subtitle, attentionEvent.Body }.Where(text => !string.IsNullOrEmpty(text))));
    }

    /// "새 버전 알림": silent, once per version, not while the dashboard or Settings already shows it.
    void UpdateDiscovered(UpdateRelease release)
    {
        if (quitting || !preferences.NotifyUpdate || DashboardVisible || settings is { IsActive: true } || release.Version == preferences.DismissedUpdateVersion) return;
        balloonGroup = null;
        tray.Balloon(Loc($"새 버전 {release.Version}", $"New version {release.Version}"),
            Loc("TokenCat 상세 화면이나 설정에서 업데이트할 수 있습니다", "Update from the TokenCat dashboard or Settings"));
    }

    // MARK: Flyout, window, Settings

    void TrayClicked()
    {
        // Clicking the icon while the flyout is open first deactivates (hides) it; that same click must not reopen it.
        if (Stopwatch.GetElapsedTime(hiddenAt) < TimeSpan.FromMilliseconds(300)) return;
        if (window is { IsVisible: true }) { Front(window); return; }
        ShowFlyout(Forms.Cursor.Position);
    }

    void ShowFlyout(Drawing.Point at, bool below = false)
    {
        anchor = at;
        anchorBelow = below;
        updater.DashboardOpened();
        flyout.Dashboard.Show(Input());
        flyout.MaxHeight = Math.Max(300, Native.WorkingHeight(flyout, at) - 24);
        flyout.Show();
        flyout.Activate();
        Native.Place(flyout, at, below: below);
        flyout.Dashboard.Opened();
        SyncLimits();
    }

    void HideFlyout()
    {
        if (!flyout.IsVisible) return;
        flyout.Hide();
        hiddenAt = Stopwatch.GetTimestamp();
        SyncLimits();
        // "…로 업데이트했습니다" shows for one showing of the dashboard.
        updater.ClearUpdatedNote();
    }

    /// `focus` (a top-level group id from a notification or the menu) is selected once the dashboard shows it.
    void OpenDashboard(string? focus = null)
    {
        Dashboard target;
        if (window is { IsVisible: true }) { Front(window); target = window.Dashboard; }
        else
        {
            if (!flyout.IsVisible) OpenAtCorner();
            target = flyout.Dashboard;
        }
        if (focus is not null) target.Focus(focus);
    }

    void OpenWindow() => OpenWindow(null);

    /// `place` positions the window before it shows.
    void OpenWindow(Action<DashboardWindow>? place)
    {
        HideFlyout();
        if (window is null)
        {
            window = new DashboardWindow(actions, SettingsStore.Shared);
            window.Closed += (_, _) => { window = null; updater.ClearUpdatedNote(); SyncLimits(); };
            window.StateChanged += (_, _) => SyncLimits();
        }
        place?.Invoke(window);
        updater.DashboardOpened();
        window.Dashboard.Show(Input());
        window.Show();
        Front(window);
        window.Dashboard.Opened();
        SyncLimits();
    }

    /// Dragging the flyout (§4.2; the mac popover detaches): the same dashboard goes on as the window, with the grabbed point under
    /// the pointer and the selected group still selected, and the system move loop carries it until the button is released.
    void Detach(Drawing.Point cursor, Drawing.Point grab)
    {
        var group = flyout.Dashboard.SelectedGroup;
        OpenWindow(target => target.Follow(cursor, grab));
        if (window is null) return;
        if (group is not null) window.Dashboard.Focus(group);
        if (System.Windows.Input.Mouse.LeftButton == System.Windows.Input.MouseButtonState.Pressed) window.DragMove();
    }

    void OpenSettings(SettingsPage? page = null)
    {
        HideFlyout();
        if (settings is null)
        {
            settings = new SettingsWindow(new SettingsActions(preferences, monitor.RetryTelemetryNow,
                HandleUpdate, ReshowOnboarding, on =>
                {
                    LoginItem.Set(on);
                    RefreshViews();
                }, SetTelemetryConnected), SettingsInput());
            settings.Closed += (_, _) => { settings = null; SyncLimits(); };
            settings.StateChanged += (_, _) => SyncLimits();
        }
        if (page is { } chosen) settings.Select(chosen);
        settings.Refresh(SettingsInput());
        settings.Show();
        Front(settings);
        SyncLimits();
    }

    /// Activate alone doesn't restore a minimized window: it would stay on the taskbar while the click shows nothing.
    static void Front(Window target)
    {
        if (target.WindowState == WindowState.Minimized) target.WindowState = WindowState.Normal;
        target.Activate();
    }

    void ShowAbout() => OpenSettings(SettingsPage.About);

    void OpenTaskManager() => Open("taskmgr.exe");

    /// "처음 안내 다시 보기": the first-run card shows again in the dashboard.
    void ReshowOnboarding()
    {
        SettingsStore.Shared.Set(OnboardingSeenKey, false);
        OpenDashboard();
    }

    // MARK: Menu and updates

    /// Live summary first (M-5), then the controls. Built at open and not refreshed while the menu stays open.
    void BuildTrayMenu(MenuBuilder menu)
    {
        var current = Current;
        var summary = QuickMenuSummary.Make(current.Groups, current.Sessions.Counts, current.TokensSampledAt is not null, current.Now);
        menu.Add(summary.Headline, null, enabled: false);
        foreach (var row in summary.Rows) menu.Add(row.Title, () => OpenDashboard(row.Id), image: MenuBuilder.Square(Theme.GlyphColor(row.Kind)));
        if (summary.More > 0) menu.Add(QuickMenuSummary.MoreTitle(summary.More), () => OpenDashboard());
        menu.Separator();
        menu.Add(Loc("열기", "Open"), () => OpenDashboard());
        menu.Add(Loc("창으로 열기", "Open as Window"), OpenWindow);
        menu.Add(preferences.ShowWidget ? Loc("위젯 숨기기", "Hide Widget") : Loc("위젯 표시", "Show Widget"), () => preferences.ShowWidget = !preferences.ShowWidget);
        if (preferences.ShowWidget) SizeMenu(menu.Sub(Loc("위젯 크기", "Widget Size")), preferences);
        menu.Separator();
        var layouts = menu.Sub(Loc("표시 방식", "Layout"));
        foreach (var layout in Enum.GetValues<StatusBarLayout>())
            layouts.Add(layout.Title, () => preferences.Layout = layout, check: preferences.Layout == layout);
        var characters = menu.Sub(Loc("캐릭터", "Character"));
        foreach (var character in Enum.GetValues<RunnerCharacter>())
            characters.Add(character.Title, () => preferences.Character = character, check: preferences.Character == character);
        // Mac "메뉴 막대에 표시"; the tray icon always shows the character.
        characters.Separator();
        characters.Add(Loc("위젯에 표시", "Show in Widget"), () => preferences.SetShowRunner(!preferences.ShowRunner),
            enabled: !preferences.ShowRunner || preferences.CanHideRunner, check: preferences.ShowRunner);
        var motions = menu.Sub(Loc("움직임 기준", "Motion Source"));
        foreach (var motion in Enum.GetValues<RunnerMotion>())
            motions.Add(motion.Title, () => preferences.AnimationSource = motion, check: preferences.AnimationSource == motion);
        menu.Separator();
        if (update.QuickMenuTitle is { } title) menu.Add(title, QuickMenuUpdateAction);
        menu.Add(Loc("설정…", "Settings…"), () => OpenSettings());
        menu.Add(Loc("작업 관리자", "Task Manager"), OpenTaskManager);
        menu.Add(Loc("TokenCat 정보", "About TokenCat"), ShowAbout);
        menu.Separator();
        menu.Add(Loc("TokenCat 종료", "Quit TokenCat"), Quit);
    }

    /// An install opens the dashboard to show the progress; after a failure that blocks the install, the release page.
    void QuickMenuUpdateAction()
    {
        switch (update.QuickMenuCommand)
        {
            case UpdateCommand.Install:
                updater.Install();
                OpenDashboard();
                break;
            case { } command:
                HandleUpdate(command);
                break;
        }
    }

    /// Install is only ever started here, from a button or menu item.
    void HandleUpdate(UpdateCommand command)
    {
        switch (command)
        {
            case UpdateCommand.Check: updater.CheckNow(); break;
            case UpdateCommand.Install: updater.Install(); break;
            case UpdateCommand.OpenReleasePage: Open((update.Available?.Page ?? UpdateClient.Releases).AbsoluteUri); break;
            case UpdateCommand.Dismiss:
                if (update.Notice(preferences.DismissedUpdateVersion) is not { } notice) return;
                if (notice.Kind == UpdateNoticeKind.Updated) updater.ClearUpdatedNote();
                else if (notice.Kind is UpdateNoticeKind.Available or UpdateNoticeKind.Failed)
                {
                    updater.ClearFailure();
                    if (notice.Version.Length > 0) preferences.DismissedUpdateVersion = notice.Version;
                }
                RefreshViews();
                break;
        }
    }

    // MARK: Telemetry

    void ConnectTelemetryAutomatically()
    {
        if (setupInFlight) return;
        // A disconnect (Settings or `--disconnect-telemetry`) opted out; only a connect opts back in.
        if (SettingsStore.Shared.Get<bool?>(TelemetrySetup.OptOutKey) == true) { claudeBridged = false; RefreshViews(); return; }
        if (collector.State is not (TelemetryCollectorState.Waiting or TelemetryCollectorState.Receiving))
        {
            setupNote = Loc("수집기가 실행되지 않아 연결할 수 없습니다.", "Can't connect because the collector isn't running.");
            setupFailure = new TelemetrySetupFailure.Unavailable();
            RefreshViews();
            return;
        }
        setupInFlight = true;
        Task.Run(() =>
        {
            TelemetrySetupResult? result = null;
            string? message = null;
            TelemetrySetupFailure? failure = null;
            try { result = new TelemetrySetup(AppPaths.Home, AppPaths.Support, EnvironmentResolver.Lookup).Connect(); }
            catch (Exception error)
            {
                message = OnboardingOutcome.NotePrefix + error.Message;
                failure = (error as TelemetrySetupError)?.Failure ?? new TelemetrySetupFailure.WriteFailed(true);
            }
            dispatcher.BeginInvoke(() =>
            {
                setupInFlight = false;
                setupNote = message;
                setupFailure = failure;
                // The status line notes are shown on the Telemetry page and decide the first-run card's sentence.
                connectNotes = result?.Notes ?? [];
                claudeBridged = result?.Bridged;
                // Running clients keep their old config; remember to say so until each one reports.
                monitor.NoteTelemetryConnected(result?.RestartRequired ?? []);
                RefreshViews();
            });
        });
    }

    /// Settings › 실측's 연결 해제 / 다시 연결, the app's `--disconnect-telemetry` / `--connect-telemetry`: the opt-out flag first, then
    /// the setup off the UI thread; the result lands where the automatic connection's does, a failure in the setup note. The
    /// button stays disabled while `setupInFlight`.
    void SetTelemetryConnected(bool connect)
    {
        if (setupInFlight) return;
        SettingsStore.Shared.Set(TelemetrySetup.OptOutKey, !connect);
        // A failed write is silent in the store; an unsaved opt-out would let the next launch reconnect.
        if (SettingsStore.Shared.Get<bool?>(TelemetrySetup.OptOutKey) != !connect)
        {
            setupNote = OnboardingOutcome.NotePrefix + Loc("TokenCat 설정 파일을 저장하지 못해 아무것도 바꾸지 않았습니다.", "Couldn't save TokenCat's settings file, so nothing was changed.");
            setupFailure = new TelemetrySetupFailure.WriteFailed(true);
            RefreshViews();
            return;
        }
        if (connect)
        {
            ConnectTelemetryAutomatically();
            RefreshViews();
            return;
        }
        setupInFlight = true;
        RefreshViews();
        Task.Run(() =>
        {
            string? message = null;
            TelemetrySetupFailure? failure = null;
            try { new TelemetrySetup(AppPaths.Home, AppPaths.Support, EnvironmentResolver.Lookup).Disconnect(); }
            catch (Exception error)
            {
                message = OnboardingOutcome.NotePrefix + error.Message;
                failure = (error as TelemetrySetupError)?.Failure ?? new TelemetrySetupFailure.WriteFailed(true);
            }
            dispatcher.BeginInvoke(() =>
            {
                setupInFlight = false;
                setupNote = message;
                setupFailure = failure;
                connectNotes = [];
                claudeBridged = false;
                RefreshViews();
            });
        });
    }

    /// A quit during "설치 중…" waits for that step (a few seconds, at most 60 s) so TokenCat.exe is never left renamed
    /// mid-swap: exiting kills the install's worker thread (mac `applicationShouldTerminate`).
    public void Quit()
    {
        if (!quitting && !updater.DeferQuit(Exit)) Exit();
    }

    void Exit()
    {
        if (quitting) return;
        // Work already queued on the dispatcher (a publish, a delayed turn end) must not touch the disposed tray.
        quitting = true;
        frameTimer.Stop();
        replanTimer.Stop();
        SystemEvents.UserPreferenceChanged -= OnPreferenceChanged;
        SystemEvents.DisplaySettingsChanged -= OnDisplayChanged;
        SystemEvents.SessionSwitch -= OnSessionSwitch;
        SystemEvents.PowerModeChanged -= OnPowerModeChanged;
        SystemEvents.TimeChanged -= OnTimeChanged;
        Native.UnwatchDisplay(displayWatch);
        animator.Stop();
        updater.Stop();
        monitor.Stop();
        collector.Stop();
        tray.Dispose();
        trayMenu.Dispose();
        settings?.Close();
        window?.Close();
        app.Shutdown(); // closes the flyout and the widget too (they refuse any other close)
    }

    // MARK: Helpers

    /// A one-shot timer on the UI thread.
    public static void After(TimeSpan delay, Action action)
    {
        var timer = new DispatcherTimer { Interval = delay };
        timer.Tick += (_, _) => { timer.Stop(); action(); };
        timer.Start();
    }

    public static void Open(string target, string? arguments = null)
    {
        try { Process.Start(new ProcessStartInfo(target, arguments ?? "") { UseShellExecute = true })?.Dispose(); }
        catch (Exception error) when (error is Win32Exception or InvalidOperationException) { }
    }

    /// Shows `path` selected in File Explorer; never opens the file.
    public static void Reveal(string path)
    {
        if (File.Exists(path) || Directory.Exists(path)) Open("explorer.exe", $"/select,\"{path}\"");
        else if (Path.GetDirectoryName(path) is { } parent && Directory.Exists(parent)) Open("explorer.exe", $"\"{parent}\"");
    }

    public static void Copy(string text)
    {
        // The clipboard can be held briefly by another app.
        for (var attempt = 0; attempt < 3; attempt++)
        {
            try { Clipboard.SetText(text); return; }
            catch (System.Runtime.InteropServices.COMException) { Thread.Sleep(50); }
        }
    }
}
