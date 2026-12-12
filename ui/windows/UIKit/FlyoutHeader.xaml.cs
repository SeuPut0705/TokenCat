using System.Windows.Automation;

namespace TokenPet.UIKit;

public partial class FlyoutHeader : UserControl
{
    public FlyoutHeader() => InitializeComponent();

    internal void Configure(bool settings)
    {
        TitleLabel.Text = TokenPetI18n.Get(settings ? "settings" : "brand");
        NavIcon.Symbol = settings ? "back" : "settings";
        ThemeIcon.Symbol = TokenPetTheme.IsDark ? "light" : "dark";
        Navigate.ToolTip = TokenPetI18n.Get(NavIcon.Symbol);
        QuickTheme.ToolTip = TokenPetI18n.Get(ThemeIcon.Symbol);
        AutomationProperties.SetName(Navigate, (string)Navigate.ToolTip);
        AutomationProperties.SetName(QuickTheme, (string)QuickTheme.ToolTip);
    }
}
