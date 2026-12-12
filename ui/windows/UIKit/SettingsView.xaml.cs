using System.Windows.Automation;

namespace TokenPet.UIKit;

public partial class SettingsView : UserControl
{
    internal event Action<Pet>? PetSelected;

    public SettingsView()
    {
        InitializeComponent();
        Themes.Populate("system", "light", "dark");
        Languages.Populate("korean", "english");
        foreach (var pet in Enum.GetValues<Pet>())
        {
            var card = new PetSkinCard(pet);
            card.Click += (_, _) => PetSelected?.Invoke(pet);
            PetPicker.Children.Add(card);
        }
    }

    internal void Configure(Preferences preferences, bool auto, string version)
    {
        Themes.Select((int)preferences.Theme);
        Languages.Select(TokenPetI18n.English ? 1 : 0);
        SegmentedToggle.Select(PetPicker, (int)preferences.Pet);
        VersionLabel.Text = TokenPetI18n.Format("version", version);
        Track.Background = TokenPetTheme.Brush(auto ? "Accent" : "Track");
        Thumb.Fill = TokenPetTheme.Brush(auto ? "AccentInk" : "Thumb");
        Thumb.HorizontalAlignment = auto ? HorizontalAlignment.Right : HorizontalAlignment.Left;
        AutomationProperties.SetItemStatus(Auto, TokenPetI18n.Get(auto ? "on" : "off"));
    }
}
