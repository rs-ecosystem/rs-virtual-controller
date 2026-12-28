using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Documents;
using Avalonia.Media;

namespace RsVirtualController.Components;

/// <summary>The "RS" mark of the Rs apps, in the text colour around it.</summary>
public sealed class BrandMark : Control
{
    static readonly StyledProperty<IBrush?> ForegroundProperty = TextElement.ForegroundProperty.AddOwner<BrandMark>();
    static BrandMark() => AffectsRender<BrandMark>(ForegroundProperty);

    public override void Render(DrawingContext g)
    {
        if (!this.TryFindResource("BrandMark", out var found) || found is not Geometry mark) return;
        var box = mark.Bounds;
        double scale = Math.Min(Bounds.Width / box.Width, Bounds.Height / box.Height);
        using var _ = g.PushTransform(Matrix.CreateTranslation(-box.Center.X, -box.Center.Y) * Matrix.CreateScale(scale, scale)
            * Matrix.CreateTranslation(Bounds.Width / 2, Bounds.Height / 2));
        g.DrawGeometry(GetValue(ForegroundProperty), null, mark);
    }
}
