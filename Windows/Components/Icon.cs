using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Documents;
using Avalonia.Media;

namespace RsVirtualController.Components;

/// <summary>A Lucide icon by name (see tools/lucide-icons.txt), drawn in the text colour around it.</summary>
public sealed class Icon : Control
{
    public static readonly StyledProperty<string?> NameOfIconProperty = AvaloniaProperty.Register<Icon, string?>(nameof(NameOfIcon));
    public static readonly StyledProperty<IBrush?> ForegroundProperty = TextElement.ForegroundProperty.AddOwner<Icon>();

    static Icon() => AffectsRender<Icon>(NameOfIconProperty, ForegroundProperty);

    public Icon() => Width = Height = 16;

    public string? NameOfIcon { get => GetValue(NameOfIconProperty); set => SetValue(NameOfIconProperty, value); }
    public IBrush? Foreground { get => GetValue(ForegroundProperty); set => SetValue(ForegroundProperty, value); }

    public override void Render(DrawingContext g)
    {
        if (NameOfIcon is null || !this.TryFindResource($"icon-{NameOfIcon}", out var found) || found is not Geometry shape) return;
        using var _ = g.PushTransform(Matrix.CreateScale(Bounds.Width / 24, Bounds.Height / 24));
        g.DrawGeometry(null, new Pen(Foreground, 2, lineCap: PenLineCap.Round, lineJoin: PenLineJoin.Round), shape);
    }
}
