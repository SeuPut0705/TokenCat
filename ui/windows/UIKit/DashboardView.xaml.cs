using System.Globalization;

namespace TokenPet.UIKit;

public partial class DashboardView : UserControl
{
    public DashboardView() => InitializeComponent();

    internal void Render(Pet pet, Snapshot snapshot)
    {
        Active.Set(snapshot.ActiveSessionCount.ToString(),
            TokenPetI18n.Format("workingCount", snapshot.WorkingSessionCount), "Mint");
        Today.Set(Wire.Short(snapshot.TotalTokensToday), snapshot.TotalCostUsdToday is double cost
            ? TokenPetI18n.Format("cost", "$" + cost.ToString("N2", CultureInfo.InvariantCulture))
            : TokenPetI18n.Get("missing"));
        Today.ToolTip = snapshot.TotalTokensToday.ToString("N0");
        Speed.Set(snapshot.AggregateMeasuredTps is double tps ? Wire.Short(tps) : TokenPetI18n.Get("missing"),
            TokenPetI18n.Get(snapshot.AggregateMeasuredTps == null ? "noRate" : "unit"));

        var rows = snapshot.Sessions.Where(s => s.State != "done").Select(SessionRow.From).ToArray();
        if (Sessions.ItemsSource is not SessionRow.Item[] old || !old.SequenceEqual(rows)) Sessions.ItemsSource = rows;
        Count.Text = rows.Length.ToString();
        EmptyState.Visibility = rows.Length == 0 ? Visibility.Visible : Visibility.Collapsed;
        RestingPet.Source = PetSpriteKit.Get(pet, Mood.Sleeping, 0);
    }
}
