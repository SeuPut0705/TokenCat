namespace TokenPet.UIKit;

public partial class PillContainer : UserControl
{
    public PillContainer()
    {
        InitializeComponent();
        Particles.Attach(Stage, Avg, widget: this);
    }

    void ClipContent(object sender, SizeChangedEventArgs e)
    {
        var radius = e.NewSize.Height / 2;
        ((Grid)sender).Clip = new RectangleGeometry(new Rect(e.NewSize), radius, radius);
    }

    internal void Render(Pet pet, Snapshot snapshot, Metrics metrics)
    {
        Stage.Show(pet, snapshot);
        Particles.Update(snapshot, metrics);
        Ai.Set(snapshot.ActiveSessionCount.ToString(), accent: snapshot.WorkingSessionCount > 0 ? "Mint" : null);
        Cpu.Set($"{metrics.CpuPercent}%");
        Ram.Set($"{metrics.RamPercent}%");
        Disk.Set($"{metrics.DiskPercent}%", accent: metrics.DiskPercent >= 90 ? "Amber" : null);
        Avg.Set(Wire.Rate(snapshot.AggregateMeasuredTps));
    }
}
