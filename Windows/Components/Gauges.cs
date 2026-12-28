using System.Collections.Generic;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Media;
using RsVirtualController.Types;

namespace RsVirtualController.Components;

/// <summary>Something drawn in the colours of the theme.</summary>
public abstract class Gauge : Control
{
    protected Gauge() => ActualThemeVariantChanged += (_, _) => InvalidateVisual();

    protected IBrush Token(string name) =>
        this.TryFindResource(name, ActualThemeVariant, out var b) && b is IBrush brush ? brush : Brushes.Gray;
}

/// <summary>Where a stick is.</summary>
public sealed class StickDial : Gauge
{
    Spot _spot = new();

    public StickDial() => Width = Height = 112;

    public void Show(Spot spot)
    {
        _spot = spot;
        InvalidateVisual();
    }

    public override void Render(DrawingContext g)
    {
        var centre = new Rect(Bounds.Size).Center;
        double radius = Bounds.Width / 2 - 1;
        var line = new Pen(Token("Input"));
        g.DrawEllipse(Token("Muted"), line, centre, radius, radius);
        g.DrawLine(line, centre - new Point(radius - 10, 0), centre + new Point(radius - 10, 0));
        g.DrawLine(line, centre - new Point(0, radius - 10), centre + new Point(0, radius - 10));
        var at = centre + new Point(_spot.X, _spot.Y) * ((radius - 7) / 1000);
        g.DrawEllipse(Token(_spot.X * _spot.X + _spot.Y * _spot.Y > 10000 ? "Info" : "Primary"), null, at, 7, 7);
    }
}

/// <summary>The fingers on a touchpad.</summary>
public sealed class TouchSurface : Gauge
{
    IReadOnlyList<Spot> _contacts = [];

    public TouchSurface() => Height = 132;

    public void Show(IReadOnlyList<Spot> contacts)
    {
        _contacts = contacts;
        InvalidateVisual();
    }

    public override void Render(DrawingContext g)
    {
        var area = new Rect(Bounds.Size).Deflate(0.5);
        g.DrawRectangle(Token("Muted"), new Pen(Token("Input")), area, 10, 10);
        var inside = area.Deflate(12);
        foreach (var c in _contacts)
            g.DrawEllipse(Token("Info"), null, inside.TopLeft + new Point(inside.Width * c.X / 1000, inside.Height * c.Y / 1000), 9, 9);
    }
}

/// <summary>How full something is. With <see cref="FromMiddle"/> it goes both ways.</summary>
public sealed class LevelBar : Gauge
{
    int _value;
    string _colour = "Primary";

    public LevelBar() => (Height, VerticalAlignment) = (6, Avalonia.Layout.VerticalAlignment.Center);

    public bool FromMiddle { get; init; }

    public void Show(int value, string colour = "Primary")
    {
        (_value, _colour) = (value, colour);
        InvalidateVisual();
    }

    public override void Render(DrawingContext g)
    {
        double width = Bounds.Width, height = Bounds.Height;
        g.DrawRectangle(Token("Muted"), null, new Rect(Bounds.Size), 3, 3);
        double part = Math.Clamp(_value / 1000.0, -1, 1);
        var bar = FromMiddle
            ? new Rect(width / 2 + Math.Min(0, part) * width / 2, 0, Math.Abs(part) * width / 2, height)
            : new Rect(0, 0, Math.Max(0, part) * width, height);
        if (bar.Width > 0.5) g.DrawRectangle(Token(_colour), null, bar, 3, 3);
    }
}

/// <summary>The last few seconds of a sensor's three axes.</summary>
public sealed class SensorGraph : Gauge
{
    /// <summary>The colours of X, Y and Z, also for the numbers above the graph.</summary>
    public static readonly string[] Colours = ["Destructive", "Success", "Info"];

    const int Length = 150;
    readonly Queue<int[]> _history = [];

    public SensorGraph() => Height = 72;

    public void Add(IReadOnlyList<TestAxis> axes)
    {
        _history.Enqueue([.. axes.Select(a => a.Value)]);
        while (_history.Count > Length) _history.Dequeue();
        InvalidateVisual();
    }

    public override void Render(DrawingContext g)
    {
        var area = new Rect(Bounds.Size);
        g.DrawRectangle(Token("Muted"), null, area, 8, 8);
        using var _ = g.PushClip(new RoundedRect(area, 8));
        var points = _history.ToArray();
        for (int axis = 0; axis < Colours.Length; axis++)
        {
            var line = new StreamGeometry();
            using (var draw = line.Open())
                for (int i = 0; i < points.Length; i++)
                {
                    if (axis >= points[i].Length) continue;
                    var p = new Point(area.Width * i / (Length - 1), area.Height / 2 * (1 - points[i][axis] / 1080.0));
                    if (i == 0) draw.BeginFigure(p, false);
                    else draw.LineTo(p);
                }
            if (points.Length > 1) g.DrawGeometry(null, new Pen(Token(Colours[axis]), 1.5), line);
        }
    }
}

/// <summary>Which way the gamepad points, seen from a little above.</summary>
public sealed class TiltPicture : Gauge
{
    double _pitch, _roll, _yaw;

    public TiltPicture() => (Width, Height) = (132, 104);

    public void Show(int pitch, int roll, int yaw)
    {
        (_pitch, _roll, _yaw) = (Matrix.ToRadians(pitch), Matrix.ToRadians(roll), Matrix.ToRadians(yaw));
        InvalidateVisual();
    }

    public override void Render(DrawingContext g)
    {
        g.DrawRectangle(Token("Muted"), null, new Rect(Bounds.Size), 10, 10);
        // The outline is flat, so two of its directions say where every point of it goes.
        var right = Turned(1, 0, 0);
        var near = Turned(0, 0, 1);
        const double scale = 0.24;
        using var _ = g.PushTransform(
            Matrix.CreateTranslation(-210, -137)
            * new Matrix(right.X * scale, right.Y * scale, near.X * scale, near.Y * scale, 0, 0)
            * Matrix.CreateTranslation(Bounds.Width / 2, Bounds.Height / 2));
        g.DrawGeometry(Token("Primary"), null, PadPicture.Shape);
        IBrush hole = Token("Muted");
        g.DrawEllipse(hole, null, new(122, 95), 20, 20);
        g.DrawEllipse(hole, null, new(252, 143), 20, 20);
        foreach (var (x, y) in new[] { (298, 119), (322, 95), (274, 95), (298, 71) }) g.DrawEllipse(hole, null, new(x, y), 9, 9);
    }

    /// <summary>Roll, then pitch, then yaw, as the core has them; then where that is on the screen.</summary>
    Point Turned(double x, double y, double z)
    {
        (x, y) = (x * Math.Cos(_roll) - y * Math.Sin(_roll), x * Math.Sin(_roll) + y * Math.Cos(_roll));
        (y, z) = (y * Math.Cos(_pitch) - z * Math.Sin(_pitch), y * Math.Sin(_pitch) + z * Math.Cos(_pitch));
        (x, z) = (x * Math.Cos(_yaw) + z * Math.Sin(_yaw), z * Math.Cos(_yaw) - x * Math.Sin(_yaw));
        return new(x, z * 0.8 - y * 0.6);
    }
}
