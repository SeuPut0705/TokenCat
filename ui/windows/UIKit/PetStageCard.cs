using System.Diagnostics;
using System.Windows.Automation;
using System.Windows.Input;
using System.Windows.Threading;
using static TokenPet.UIKit.TokenPetTheme;

namespace TokenPet.UIKit;

// Animation is a view of measured throughput and concurrency. It never produces a rate.
internal readonly record struct Pace(Mood Pose, int Count, double Travel, int Streaks, double Fps)
{
    public static Pace For(Mood mood, double? tps, int working)
    {
        double rate = tps ?? 0;
        if (mood is Mood.Working or Mood.Hyper)
        {
            double effort = Math.Clamp(rate / 160 + working * .1, 0, 1.5);
            if (mood == Mood.Hyper || rate >= 100 || working >= 3)
                return new(Mood.Hyper, 14 + (int)(effort * 6), 1.25 + effort * .55, 5 + (int)(effort * 3), 14 + effort * 3);
            if (rate >= 40)
                return new(mood, 7 + (int)(effort * 6), .8 + effort * .45, 2 + (int)(effort * 3), 10 + effort * 4);
            return new(mood, 2 + Math.Min(working, 2) + (int)(rate / 12), .42 + effort, 0, 7 + effort * 5);
        }
        return mood switch
        {
            Mood.Sleeping => new(mood, 4, .23, 0, 2),
            Mood.Alert => new(mood, 0, 0, 0, 6),
            Mood.Waiting => new(mood, 0, 0, 0, 4),
            _ => new(mood, 0, 0, 0, 3)
        };
    }
}

public sealed class PetStageCard : FrameworkElement
{
    readonly DispatcherTimer quiet = new(DispatcherPriority.Background) { Interval = TimeSpan.FromMilliseconds(125) };
    readonly List<double> taps = new(6);
    readonly Stopwatch clock = Stopwatch.StartNew();
    Pet pet;
    Pace pace = Pace.For(Mood.Sleeping, null, 0);
    bool rendering;
    double lastDraw, lastStroke, distance, phaseStart, phase, stride;
    Point? pointer;
    internal double? PreviewTime { get; set; }
    internal double Now => PreviewTime ?? clock.Elapsed.TotalSeconds;
    internal event Action? FrameChanged;

    public PetStageCard()
    {
        Focusable = true;
        Cursor = Cursors.Hand;
        ClipToBounds = true;
        RenderOptions.SetBitmapScalingMode(this, BitmapScalingMode.NearestNeighbor);
        quiet.Tick += (_, _) => Refresh();
        IsVisibleChanged += (_, _) => Schedule();
        Loaded += (_, _) => { SystemParameters.StaticPropertyChanged += MotionChanged; Schedule(); };
        Unloaded += (_, _) => { SystemParameters.StaticPropertyChanged -= MotionChanged; Stop(); };
    }

    void MotionChanged(object? sender, System.ComponentModel.PropertyChangedEventArgs args)
    {
        if (args.PropertyName == nameof(SystemParameters.ClientAreaAnimation)) Schedule();
    }

    internal void Show(Pet skin, Snapshot snapshot)
    {
        var next = Pace.For(snapshot.CatMood, snapshot.AggregateMeasuredTps, snapshot.WorkingSessionCount);
        bool changed = next != pace;
        // Keep the position continuous across changes in measured speed.
        if (changed)
        {
            double now = Now;
            phase += (now - phaseStart) * pace.Travel;
            stride += (now - phaseStart) * pace.Fps;
            phaseStart = now;
            pace = next;
            Schedule();
        }
        pet = skin;
        AutomationProperties.SetName(this, TokenPetI18n.Format("petAction", PetSpriteKit.Name(pet)));
        InvalidateVisual();
    }

    void Stop()
    {
        if (rendering) CompositionTarget.Rendering -= RenderFrame;
        rendering = false;
        quiet.Stop();
    }

    void Schedule()
    {
        Stop();
        InvalidateVisual();
        FrameChanged?.Invoke();
        if (!IsVisible || !IsLoaded) return;
        if (!SystemParameters.ClientAreaAnimation)
        {
            if (taps.Count > 0) quiet.Start();
            return;
        }
        if (pace.Pose is Mood.Working or Mood.Hyper || taps.Count > 0)
        {
            CompositionTarget.Rendering += RenderFrame;
            rendering = true;
        }
        else quiet.Start();
    }

    void RenderFrame(object? sender, EventArgs e)
    {
        if (Now - lastDraw >= 1.0 / 60 - .001) Refresh();
    }

    void Refresh()
    {
        lastDraw = Now;
        if (taps.RemoveAll(t => lastDraw - t >= .85) > 0 && taps.Count == 0) Schedule();
        InvalidateVisual();
        FrameChanged?.Invoke();
    }

    internal void React()
    {
        double now = Now;
        if (taps.Count == 6) taps.RemoveAt(0);
        taps.Add(now);
        lastStroke = now;
        distance = 0;
        Schedule();
    }

    protected override void OnMouseLeftButtonDown(MouseButtonEventArgs e)
    {
        Focus();
        React();
        e.Handled = true;
    }

    protected override void OnKeyDown(KeyEventArgs e)
    {
        if (e.Key is Key.Space or Key.Enter) { React(); e.Handled = true; }
    }

    protected override void OnMouseLeave(MouseEventArgs e) { pointer = null; distance = 0; }

    protected override void OnMouseMove(MouseEventArgs e)
    {
        var p = e.GetPosition(this);
        if (pointer is Point previous) distance += (p - previous).Length;
        pointer = p;
        if (distance > ActualWidth * .8 && Now - lastStroke > .22) React();
    }

    protected override void OnRender(DrawingContext dc)
    {
        var w = ActualWidth;
        var h = ActualHeight;
        if (w <= 0 || h <= 0) return;
        dc.DrawRectangle(Brushes.Transparent, null, new Rect(RenderSize));
        bool animate = SystemParameters.ClientAreaAnimation;
        double time = Now;
        double age = taps.Count > 0 ? time - taps[^1] : 1;
        bool happy = age < .7;
        bool small = w < 70;
        double width = Math.Min(w * .81, h * 1.30);
        double height = width * PetSpriteKit.Height / PetSpriteKit.Width;
        double x = Math.Round((w - width) * .62);
        double y = Math.Round((h - height) * .67);
        double jump = 0;
        if (animate && happy)
        {
            foreach (double tap in taps)
            {
                double elapsed = time - tap;
                double u = Math.Min(1, elapsed / .4);
                double lift = 4 * u * (1 - u) * Math.Min(y, 5 + taps.Count);
                if (elapsed > .4) lift = 2 * Math.Sin((elapsed - .4) * Math.PI / .22);
                jump = Math.Max(jump, lift);
            }
        }
        if (!small)
            dc.DrawEllipse(Brush("Line"), null, new Point(w * .54, y + height), width * .34 - jump, 2);
        if (animate && !happy) Trail(dc, phase + (time - phaseStart) * pace.Travel, w, h);

        double step = happy ? age * 12 : stride + (time - phaseStart) * pace.Fps;
        int frame = animate ? (int)(step % PetSpriteKit.Frames) : 0;
        dc.DrawImage(PetSpriteKit.Get(pet, happy ? Mood.Happy : pace.Pose, frame),
            new Rect(x, y - Math.Round(jump), Math.Round(width), Math.Round(height)));

        if (taps.Count == 0) return;
        if (!animate)
        {
            Heart(dc, w * .78, 2, 1.5);
            return;
        }
        for (int i = 0; i < taps.Count; i++)
        {
            double progress = (time - taps[i]) / .85;
            if (progress is < 0 or >= 1) continue;
            double cx = w * (i % 2 == 0 ? .9 - progress * .04 : .37 - progress * .15);
            double cy = h * (.27 - progress * .34);
            dc.PushOpacity(Math.Clamp((1 - progress) * 3, 0, 1));
            Heart(dc, cx, cy, small ? 1 : 2);
            for (int j = 0; j < 6; j++)
            {
                double angle = j * Math.PI / 3 + i;
                double radius = 3 + progress * w * .47;
                Spark(dc, cx + Math.Cos(angle) * radius, cy + Math.Sin(angle) * radius,
                    1, Brush(j % 2 == 0 ? "Gold" : "Heart"));
            }
            dc.Pop();
        }
    }

    void Trail(DrawingContext dc, double speed, double width, double height)
    {
        bool turbo = pace.Pose == Mood.Hyper;
        bool rest = pace.Pose == Mood.Sleeping;
        for (int i = 0; i < pace.Streaks; i++)
        {
            double progress = (speed * (1 + .18 * (i % 3)) + i * .61) % 1;
            double y = (.24 + (i * .137) % .58) * height;
            double length = (turbo ? .34 : .21) * width * (1 - progress);
            dc.PushOpacity(.84 * (1 - progress));
            dc.DrawRectangle(Brush(i % 2 == 0 ? "Cyan" : turbo ? "Violet" : "Mint"), null,
                new Rect(Math.Round(width * (.19 - progress * .26)), Math.Round(y), length, 1));
            dc.Pop();
        }
        for (int i = 0; i < pace.Count; i++)
        {
            double p = (speed + i * .618) % 1;
            double seed = (i * .391 + .12) % 1;
            bool dust = !rest && pace.Streaks == 0;
            double x = width * (rest ? seed : (dust ? .59 : .98) * (1 - p));
            double y = height * (rest ? .12 + seed * .18 : dust ? .91 - p * seed * .27 :
                i % 2 == 0 ? .06 + seed * .31 : .89 - seed * .29 * p);
            var tone = rest ? "Sky" : turbo ? (i % 3) switch { 0 => "Gold", 1 => "Cyan", _ => "Violet" }
                : i % 2 == 0 ? "Mint" : "Cyan";
            dc.PushOpacity(Math.Sin(p * Math.PI) * (dust || rest ? .63 : .95));
            if (i % 3 == 0 || rest) Spark(dc, x, y, i % 2 == 0 ? 1.4 : 1, Brush(tone));
            else dc.DrawRectangle(Brush(tone), null, new Rect(Math.Round(x), Math.Round(y), 2, 2));
            dc.Pop();
        }
    }

    static void Spark(DrawingContext dc, double x, double y, double size, Brush brush)
    {
        dc.DrawRectangle(brush, null, new Rect(Math.Round(x - size), Math.Round(y), 3 * size, size));
        dc.DrawRectangle(brush, null, new Rect(Math.Round(x), Math.Round(y - size), size, size * 3));
    }

    static void Heart(DrawingContext dc, double x, double y, double scale)
    {
        void Pixels(int dx, int dy, int count) => dc.DrawRectangle(Brush("Heart"), null,
            new Rect(Math.Round(x + dx * scale), Math.Round(y + dy * scale), count * scale, scale));
        Pixels(-2, 0, 2);
        Pixels(1, 0, 2);
        Pixels(-3, 1, 7);
        Pixels(-3, 2, 7);
        Pixels(-2, 3, 5);
        Pixels(-1, 4, 3);
        Pixels(0, 5, 1);
    }
}
