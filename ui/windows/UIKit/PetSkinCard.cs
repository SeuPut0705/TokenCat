using System.Windows.Automation;

namespace TokenPet.UIKit;

public sealed class PetSkinCard : Button
{
    internal PetSkinCard(Pet pet)
    {
        var stack = new StackPanel();
        stack.Children.Add(new Image { Source = PetSpriteKit.Get(pet, Mood.Idle, 0), Width = 56, Height = 38.5 });
        var label = new TextBlock { HorizontalAlignment = HorizontalAlignment.Center };
        label.SetResourceReference(TextBlock.TextProperty, "Pet." + pet);
        stack.Children.Add(label);
        Content = stack;
        SetResourceReference(StyleProperty, "Choice");
        SetResourceReference(ToolTipProperty, "Description." + pet);
        SetResourceReference(AutomationProperties.NameProperty, "Pet." + pet);
    }
}
