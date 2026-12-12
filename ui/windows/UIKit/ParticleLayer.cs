using static TokenPet.UIKit.TokenPetTheme;

namespace TokenPet.UIKit;

// One drawing surface per window. The pet already owns the frame clock, visibility
// and Windows motion-setting subscriptions, including the fixed clock for previews.
public sealed class ParticleLayer : FrameworkElement
{
    PetStageCard stage = null!;
    MetricTile speed = null!;
    DashboardView? dashboard;
    MetricTile? ai;
    Mood mood;
    double? rate;
    double intensity, phase, start;

    internal void Attach(PetStageCard pet, MetricTile tile, DashboardView? view = null, MetricTile? ai = null)
    {
        stage = pet;
        speed = tile;
        dashboard = view;
        this.ai = ai;
        stage.FrameChanged += () =>
        {
            if (IsVisible && mood is (Mood.Working or Mood.Hyper)) InvalidateVisual();
        };
        IsVisibleChanged += (_, _) => InvalidateVisual();
    }

    internal static double Intensity(double? rate) =>
        .22 + .78 * Math.Sqrt(Math.Clamp((rate ?? 0) / 160, 0, 1));

    internal static double Activity(Mood mood, double? rate, bool animate) =>
        animate && mood is (Mood.Working or Mood.Hyper) ? Intensity(rate) : 0;

    double Phase(double now) => phase + (now - start) * (.24 + .62 * intensity);

    internal void Update(Snapshot snapshot)
    {
        mood = snapshot.CatMood;
        rate = snapshot.AggregateMeasuredTps;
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
        if (intensity == 0 || !speed.IsArrangeValid) return;
        double time = Phase(stage.Now);
        if (dashboard != null)
        {
            if (dashboard.Visibility != Visibility.Visible) return;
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
        else if (ai != null)
        {
            var pet = stage.TranslatePoint(new Point(stage.ActualWidth * .35, stage.ActualHeight * .62), this);
            var avg = speed.TranslatePoint(new Point(speed.ActualWidth * .78, 11), this);
            var count = ai.Scale.TranslatePoint(new Point(-2, ai.Scale.ActualHeight), this);
            Stream(dc, time, avg, pet, 5, 3 + (int)(intensity * 13));
            Burst(dc, time + .37, count, -35, 17, intensity);
        }
    }

    void Stream(DrawingContext dc, double time, Point from, Point to, double lane, int count)
    {
        for (int i = 0; i < count; i++)
        {
            double p = (time * (1 + i % 3 * .09) + i * .618034) % 1;
            double spread = (i * .389 + .17) % 1 - .5;
            double x = from.X + (to.X - from.X) * p * (.35 + .65 * p);
            double y = lane + (from.Y - lane) * Math.Pow(1 - p, 5) + (to.Y - lane) * Math.Pow(p, 10);
            y += spread * (ai == null ? 12 : 5) + Math.Sin(p * 9 + i);
            double streak = intensity >= .6 && i % 4 == 1 ? Math.Clamp((p - .27) * 5, 0, 1) : 0;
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
        var ink = Brush((index % 5) switch { 2 => "Gold", 1 or 4 => "Cyan", _ => "Mint" });
        double alpha = (.2 + power * .8) * Math.Min(1, Math.Min(p * 6, (1 - p) * 3));
        dc.PushOpacity(alpha);
        if (streak > 0)
        {
            dc.PushOpacity(.48);
            dc.DrawRectangle(ink, null, new Rect(x + 1, y, Math.Round(10 * power * streak), 1));
            dc.Pop();
        }
        if (index % 3 == 0)
        {
            dc.PushOpacity(.13);
            dc.DrawRectangle(ink, null, new Rect(x - 2, y - 2, 5, 5));
            dc.Pop();
            dc.DrawRectangle(ink, null, new Rect(x - 1, y, 3, 1));
            dc.DrawRectangle(ink, null, new Rect(x, y - 1, 1, 3));
        }
        else dc.DrawRectangle(ink, null, new Rect(x, y, 2, 2));
        dc.Pop();
    }
}
