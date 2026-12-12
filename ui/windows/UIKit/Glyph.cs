namespace TokenPet.UIKit;

public sealed class Glyph : Control
{
    static readonly Dictionary<string, string> Paths = new()
    {
        ["ai"] = "M2,10 Q9,9 10,2 Q11,9 18,10 Q11,11 10,18 Q9,11 2,10 Z M16,2 V6 M14,4 H18",
        ["cpu"] = "M4,4 H16 V16 H4 Z M7,7 H13 V13 H7 Z M7,2 V4 M13,2 V4 M7,16 V18 M13,16 V18 M2,7 H4 M2,13 H4 M16,7 H18 M16,13 H18",
        ["ram"] = "M2,5 H18 V14 H2 Z M5,8 V11 M10,8 V11 M15,8 V11 M5,14 V16 M10,14 V16 M15,14 V16",
        ["disk"] = "M2,11 L5,4 H15 L18,11 V16 H2 Z M2,11 H18 M14,13.5 H15",
        ["speed"] = "M2,15 A8,8 0 1 1 18,15 M10,13 L15,7 M4,15 H16",
        ["tokens"] = "M2,6 L10,2 L18,6 L10,10 Z M2,10 L10,14 L18,10 M2,14 L10,18 L18,14",
        ["language"] = "M2,10 A8,8 0 1 0 18,10 A8,8 0 1 0 2,10 M2,10 H18 M10,2 Q3,10 10,18 Q17,10 10,2",
        ["light"] = "M6,10 A4,4 0 1 0 14,10 A4,4 0 1 0 6,10 M10,1 V3 M10,17 V19 M1,10 H3 M17,10 H19 M3,3 L5,5 M15,15 L17,17 M3,17 L5,15 M15,5 L17,3",
        ["dark"] = "M9,2 A8,8 0 1 0 18,11 Q7,13 9,2 Z",
        ["theme"] = "M2,10 A8,8 0 1 0 18,10 A8,8 0 1 0 2,10 M10,2 V18 M13,6 V14 M15.5,9 V11",
        ["settings"] = "M8,2 H12 L13,4 L16,4 L18,8 L16,10 L18,12 L16,16 H13 L12,18 H8 L7,16 H4 L2,12 L4,10 L2,8 L4,4 H7 Z M7,10 A3,3 0 1 0 13,10 A3,3 0 1 0 7,10",
        ["back"] = "M9,3 L2,10 L9,17 M3,10 H18",
        ["pet"] = "M4,15 Q10,3 16,15 Q17,19 10,17 Q3,19 4,15 M3,7 V9 M7,3 V6 M13,3 V6 M17,7 V9",
        ["update"] = "M10,2 V13 M5,8 L10,13 L15,8 M3,14 V17 H17 V14",
        ["sessions"] = "M2,11 H5 L8,3 L12,17 L15,9 H18",
        ["claude_code"] = "M10,1 L10,19 M1,10 L19,10 M2,5 L18,15 M5,2 L15,18 M2,15 L18,5 M5,18 L15,2",
        ["codex"] = "M2,5 L7,10 L2,15 M10,15 H18",
        ["antigravity"] = "M2,15 Q6,14 10,3 Q14,14 18,15 M8,16 L10,12 L12,16",
        ["momo"] = "M2,16 V5 Q2,2 5,5 L10,12 L15,5 Q18,2 18,5 V16"
    };
    static readonly Dictionary<string, Geometry> Shapes = new();

    public static readonly DependencyProperty SymbolProperty = DependencyProperty.Register(nameof(Symbol),
        typeof(string), typeof(Glyph), new FrameworkPropertyMetadata("ai", FrameworkPropertyMetadataOptions.AffectsRender));
    public string Symbol { get => (string)GetValue(SymbolProperty); set => SetValue(SymbolProperty, value); }

    protected override void OnRender(DrawingContext drawing)
    {
        if (!Shapes.TryGetValue(Symbol, out var shape))
        {
            shape = Geometry.Parse(Paths[Symbol]);
            shape.Freeze();
            Shapes.Add(Symbol, shape);
        }
        var pen = new Pen(Foreground, 1.85) { StartLineCap = PenLineCap.Round,
            EndLineCap = PenLineCap.Round, LineJoin = PenLineJoin.Round };
        drawing.PushTransform(new ScaleTransform(ActualWidth / 20, ActualHeight / 20));
        drawing.DrawGeometry(null, pen, shape);
        drawing.Pop();
    }
}
