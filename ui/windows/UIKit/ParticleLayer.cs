using static TokenPet.UIKit.TokenPetTheme;

namespace TokenPet.UIKit;

// One drawing surface per window. The pet already owns the frame clock, visibility
// and Windows motion-setting subscriptions, including the fixed clock for previews.
public sealed class ParticleLayer : FrameworkElement
{
    PetStageCard stage = null!;
    MetricTile speed = null!;
    DashboardView? dashboard;
    PillContainer? widget;
    Mood mood;
    double? rate;
    double intensity, phase, start;
    double volume, cpu, ram, heatPhase, heatStart;

    internal void Attach(PetStageCard pet, MetricTile tile, DashboardView? view = null, PillContainer? widget = null)
    {
        stage = pet;
        speed = tile;
        dashboard = view;
        this.widget = widget;
        stage.FrameChanged += () =>
        {
            if (IsVisible && (volume + cpu + ram > 0 || mood is Mood.Working or Mood.Hyper)) InvalidateVisual();
        };
        IsVisibleChanged += (_, _) => InvalidateVisual();
    }

    internal static double Intensity(double? rate) =>
        .22 + .78 * Math.Sqrt(Math.Clamp((rate ?? 0) / 160, 0, 1));

    internal static double Activity(Mood mood, double? rate, bool animate) =>
        animate && mood is (Mood.Working or Mood.Hyper) ? Intensity(rate) : 0;

    double Phase(double now) => phase + (now - start) * (.24 + .62 * intensity);

    internal static double Volume(ulong tokens) => Math.Min(1, Math.Log10(1 + tokens / 10000d) / 3);
    internal static double Load(int percent) => Math.Clamp(percent / 100d, 0, 1);

    double HeatPhase(double now) => heatPhase + (now - heatStart) * (.35 + cpu * 1.25);

    internal void Update(Snapshot snapshot, Metrics? metrics = null)
    {
        mood = snapshot.CatMood;
        rate = snapshot.AggregateMeasuredTps;
        if (dashboard != null) volume = Volume(snapshot.TotalTokensToday);
        if (metrics != null)
        {
            double now = stage.Now;
            heatPhase = HeatPhase(now);
            heatStart = now;
            cpu = Load(metrics.CpuPercent);
            ram = Load(metrics.RamPercent);
        }
        SetActivity();
        InvalidateVisual();
    }

    void SetActivity()
    {
        double next = Activity(mood, rate, SystemParameters.ClientAreaAnimation);
        if (next != intensity)
        {
            // Integrate the previous velocity up to this frame to avoid jumps on new samples.
            double now = stage.Now;
            phase = intensity == 0 ? 0 : Phase(now);
            start = now;
            intensity = next;
        }
    }

    protected override void OnRender(DrawingContext dc)
    {
        // A system animation change can redraw the stage before the next snapshot.
        SetActivity();
        if (!SystemParameters.ClientAreaAnimation || !speed.IsArrangeValid) return;
        double now = stage.Now;
        double time = Phase(now);
        if (dashboard != null)
        {
            if (dashboard.Visibility != Visibility.Visible) return;
            if (volume > 0) DrawTokens(dc, dashboard.Today, now);
            if (intensity == 0) return;
            var value = speed.Scale.TranslatePoint(new Point(0, speed.Scale.ActualHeight / 2), this);
            var tile = speed.TranslatePoint(new Point(), this);
            var pet = stage.TranslatePoint(new Point(stage.ActualWidth * .72, stage.ActualHeight), this);
            // Climb along the left edge of the number, then skim the gap below the header.
            var origin = new Point(value.X - 6, value.Y + 4);
            if (origin.X < tile.X + 3) origin = new Point(tile.X + 8, tile.Y + 4);
            Stream(dc, time, origin, pet, tile.Y - 8, 3 + (int)(intensity * 16));
            var right = new Point(value.X + speed.Scale.ActualWidth + 5, value.Y + 4);
            double space = tile.X + speed.ActualWidth - right.X - 4;
            if (space > 6) Burst(dc, time, right, space, 15, intensity);
            DrawSessions(dc, dashboard, time);
        }
        else if (widget != null)
        {
            if (cpu > 0) DrawLoad(dc, widget.Cpu, HeatPhase(now), cpu, heat: true);
            if (ram > 0) DrawLoad(dc, widget.Ram, now * .38, ram, heat: false);
            if (intensity == 0) return;
            var pet = stage.TranslatePoint(new Point(stage.ActualWidth * .35, stage.ActualHeight * .62), this);
            var avg = speed.TranslatePoint(new Point(speed.ActualWidth * .78, 11), this);
            var count = widget.Ai.Scale.TranslatePoint(new Point(-2, widget.Ai.Scale.ActualHeight), this);
            Stream(dc, time, avg, pet, 5, 3 + (int)(intensity * 13));
            Burst(dc, time + .37, count, -35, 17, intensity);
        }
    }

    // Keep the stars between the heading and the cost, in the gutters beside the value.
    void DrawTokens(DrawingContext dc, MetricTile tile, double now)
    {
        var origin = tile.TranslatePoint(new Point(), this);
        var number = tile.Scale.TranslatePoint(new Point(), this);
        int count = 1 + (int)(volume * 12);
        for (int i = 0; i < count; i++)
        {
            bool left = i % 3 == 1;
            double edge = left ? origin.X : number.X + tile.Scale.ActualWidth;
            double width = (left ? number.X : origin.X + tile.ActualWidth) - edge;
            if (width < 10) continue;
            double p = (now * (.36 + .06 * (i % 3)) + i * .618034) % 1;
            double x = edge + 5 + (width - 10) * ((i * .414 + .24) % 1) + Math.Sin(p * 5 + i);
            double y = number.Y + tile.Scale.ActualHeight - 1 - p * (tile.Scale.ActualHeight - 2);
            double glint = .86 + .14 * Math.Cos(12 * p + i);
            dc.PushOpacity((.25 + .75 * volume) * Math.Min(1, 1.5 * Math.Sin(p * Math.PI)) * glint);
            var ink = Brush(i % 2 == 0 ? "TokenGold" : "TokenAmber");
            x = Math.Round(x);
            y = Math.Round(y);
            if (i % 3 == 0) Ring(dc, ink, x, y);
            else if (i % 3 == 1 || glint > .85) Cross(dc, ink, x, y);
            else dc.DrawRectangle(ink, null, new Rect(x, y, 2, 2));
            dc.Pop();
        }
    }

    void DrawLoad(DrawingContext dc, MetricTile tile, double time, double load, bool heat)
    {
        var origin = tile.TranslatePoint(new Point(), this);
        var layout = tile.Layout.TranslatePoint(new Point(), this);
        int count = 1 + (int)(load * 9);
        for (int i = 0; i < count; i++)
        {
            bool left = i % 2 == 0;
            double edge = left ? origin.X : layout.X + tile.Layout.ActualWidth;
            double width = (left ? layout.X : origin.X + tile.ActualWidth) - edge;
            if (width < 5) continue;
            double p = (time + i * .618034 + (heat ? 0 : .27)) % 1;
            double sway = Math.Sin(p * (heat ? 10 : 5) + i * 2);
            double x = Math.Round(edge + width / 2 + sway * Math.Min(2, (width - 5) / 2));
            double y = Math.Round(origin.Y + tile.ActualHeight - 4 - p * (tile.ActualHeight - 13));
            dc.PushOpacity((.12 + .79 * load) * Math.Min(1, 1.3 * Math.Sin(p * Math.PI)));
            if (heat)
            {
                var ink = Brush(i % 3 == 0 ? "CpuCoral" : "CpuOrange");
                if (i % 3 == 1) Cross(dc, ink, x, y);
                else dc.DrawRectangle(ink, null, new Rect(x, y, 1, 1 + Math.Round(load * 2)));
            }
            else
            {
                var ink = Brush(i % 3 == 0 ? "RamIndigo" : "RamViolet");
                if (i % 3 == 0) Ring(dc, ink, x, y);
                else dc.DrawRectangle(ink, null, new Rect(x, y, 2, 2));
            }
            dc.Pop();
        }
    }

    static void Ring(DrawingContext dc, Brush ink, double x, double y)
    {
        dc.DrawRectangle(ink, null, new Rect(x - 2, y - 1, 1, 2));
        dc.DrawRectangle(ink, null, new Rect(x + 1, y - 1, 1, 2));
        dc.DrawRectangle(ink, null, new Rect(x - 1, y - 2, 2, 1));
        dc.DrawRectangle(ink, null, new Rect(x - 1, y + 1, 2, 1));
    }

    static void Cross(DrawingContext dc, Brush ink, double x, double y)
    {
        dc.PushOpacity(.13);
        dc.DrawRectangle(ink, null, new Rect(x - 2, y - 2, 5, 5));
        dc.Pop();
        dc.DrawRectangle(ink, null, new Rect(x - 1, y, 3, 1));
        dc.DrawRectangle(ink, null, new Rect(x, y - 1, 1, 3));
    }

    void Stream(DrawingContext dc, double time, Point from, Point to, double lane, int count)
    {
        for (int i = 0; i < count; i++)
        {
            double p = (time * (1 + i % 3 * .09) + i * .618034) % 1;
            double spread = (i * .389 + .17) % 1 - .5;
            double x = from.X + (to.X - from.X) * p * (.35 + .65 * p);
            double y = lane + (from.Y - lane) * Math.Pow(1 - p, 5) + (to.Y - lane) * Math.Pow(p, 10);
            y += spread * (widget == null ? 12 : 5) + Math.Sin(p * 9 + i);
            double streak = intensity >= .6 && i % 3 == 1 ? Math.Clamp((p - .27) * 5, 0, 1) : 0;
            Draw(dc, x, y, i, p, intensity, streak);
        }
    }

    void DrawSessions(DrawingContext dc, DashboardView view, double time)
    {
        var items = view.Sessions;
        var scroll = view.Viewport;
        var containers = items.ItemContainerGenerator;
        if (containers.ContainerFromIndex(0) is not FrameworkElement { ActualHeight: > 0 } first) return;
        // Uniform row height. Visit only the visible presenters, including partial rows.
        int start = (int)(scroll.VerticalOffset / first.ActualHeight);
        int end = Math.Min(items.Items.Count, (int)Math.Ceiling((scroll.VerticalOffset + scroll.ActualHeight) / first.ActualHeight));
        dc.PushClip(new RectangleGeometry(new Rect(scroll.TranslatePoint(new Point(), this), scroll.RenderSize)));
        for (int i = start; i < end; i++)
        {
            if (items.Items[i] is not SessionRow.Item { SparkIntensity: double power } ||
                containers.ContainerFromIndex(i) is not ContentPresenter host || VisualTreeHelper.GetChildrenCount(host) == 0 ||
                VisualTreeHelper.GetChild(host, 0) is not SessionRow row) continue;
            var rate = row.RateLabel.TranslatePoint(new Point(-4, row.RateLabel.ActualHeight / 2), this);
            var status = row.Status.TranslatePoint(new Point(row.Status.ActualWidth + 4, 0), this);
            if (status.X + 6 < rate.X)
                Burst(dc, time + i * .39, rate, Math.Max(-37, status.X - rate.X), 15, power);
            else
                Burst(dc, time + i * .39, new Point(rate.X + 9, rate.Y - 11), -24, 6, power);
        }
        dc.Pop();
    }

    static void Burst(DrawingContext dc, double time, Point from, double dx, double rise, double power)
    {
        int count = 2 + (int)(power * 6);
        for (int i = 0; i < count; i++)
        {
            double p = (time * 1.46 + i * .618034) % 1;
            double x = from.X + dx * p * (.6 + i * .28 % .4);
            double y = from.Y - rise * p * (.45 + i * .42 % .55) + 2 * Math.Sin(p * 6 + i);
            Draw(dc, x, y, i, p, power);
        }
    }

    static void Draw(DrawingContext dc, double x, double y, int index, double p, double power, double streak = 0)
    {
        x = Math.Round(x);
        y = Math.Round(y);
        var ink = Brush(index % 2 == 0 ? "SpeedEmerald" : "SpeedCyan");
        double alpha = (.2 + power * .8) * Math.Min(1, Math.Min(p * 6, (1 - p) * 3));
        dc.PushOpacity(alpha);
        if (streak > 0)
        {
            dc.PushOpacity(.48);
            dc.DrawRectangle(ink, null, new Rect(x + 1, y, Math.Round(10 * power * streak), 1));
            dc.Pop();
        }
        if (index % 3 == 0) Cross(dc, ink, x, y);
        else dc.DrawRectangle(ink, null, new Rect(x, y, 2, 2));
        dc.Pop();
    }
}
