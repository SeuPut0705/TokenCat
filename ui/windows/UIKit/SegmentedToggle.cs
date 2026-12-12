using System.Windows.Automation;
using System.Windows.Controls.Primitives;

namespace TokenPet.UIKit;

public sealed class SegmentedToggle : Border
{
    readonly UniformGrid choices = new() { Rows = 1 };
    internal event Action<int>? Changed;

    public SegmentedToggle()
    {
        Child = choices;
        SetResourceReference(BackgroundProperty, "Tile");
        SetResourceReference(CornerRadiusProperty, "RadiusButton");
        Height = 32;
        Width = 216;
        HorizontalAlignment = HorizontalAlignment.Right;
    }

    internal void Populate(params string[] keys)
    {
        choices.Columns = keys.Length;
        foreach (string key in keys)
        {
            var button = new Button();
            button.SetResourceReference(StyleProperty, "Choice");
            button.SetResourceReference(ContentControl.ContentProperty, "L." + key);
            button.Click += (_, _) => Changed?.Invoke(choices.Children.IndexOf(button));
            choices.Children.Add(button);
        }
    }

    internal void Select(int index) => Select(choices, index);

    internal static void Select(Panel panel, int index)
    {
        for (int i = 0; i < panel.Children.Count; i++)
        {
            var button = (Button)panel.Children[i];
            button.Tag = index == i ? "selected" : null;
            AutomationProperties.SetItemStatus(button, TokenPetI18n.Get(index == i ? "on" : "off"));
        }
    }
}
