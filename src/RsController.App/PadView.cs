using Avalonia;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Media;
using RsController.Core;

namespace RsController.App;

/// <summary>
/// Draws an Xbox controller that lights up with exactly what games receive.
/// While choosing, its buttons can be clicked to pick one.
/// </summary>
public sealed class PadView : Control
{
    static readonly IBrush Body = Brush.Parse("#262B33");
    static readonly IBrush Idle = Brush.Parse("#3A414D");
    static readonly IBrush Lit = Brush.Parse("#5BD17A");
    static readonly IBrush Well = Brush.Parse("#1A1D23");
    static readonly IBrush Label = Brush.Parse("#C6CCD6");
    static readonly IBrush LabelLit = Brush.Parse("#10231A");
    static readonly Pen Outline = new(Brush.Parse("#3A414D"), 1.5);
    static readonly Geometry Shape = Geometry.Parse(
        "M 96,52 C 122,40 150,46 164,52 L 256,52 C 270,46 298,40 324,52 C 356,68 378,150 380,196 C 381,226 350,232 330,210 L 296,172 L 124,172 L 90,210 C 70,232 39,226 40,196 C 42,150 64,68 96,52 Z");

    const double DesignWidth = 420, DesignHeight = 236;

    static readonly Pen Hovered = new(Brush.Parse("#C6CCD6"), 1.5);
    static readonly Pen Chosen = new(Brush.Parse("#F2B84B"), 3);
    static readonly Pen Changed = new(Brush.Parse("#F2B84B"), 1.5);

    /// <summary>Where each button is, by the same names the layout uses.</summary>
    static readonly (string Target, Rect Area, bool Round)[] Buttons =
    [
        ("lefttrigger", new(92, 6, 72, 18), false), ("righttrigger", new(256, 6, 72, 18), false),
        ("leftshoulder", new(96, 32, 68, 15), false), ("rightshoulder", new(256, 32, 68, 15), false),
        ("a", Around(298, 119, 12), true), ("b", Around(322, 95, 12), true),
        ("x", Around(274, 95, 12), true), ("y", Around(298, 71, 12), true),
        ("guide", Around(210, 74, 11), true),
        ("back", new(171, 94, 32, 13), false), ("start", new(217, 94, 32, 13), false),
        ("leftstick", Around(122, 95, 25), true), ("rightstick", Around(252, 143, 25), true),
        ("dpup", new(161, 121, 14, 15), false), ("dpdown", new(161, 150, 14, 15), false),
        ("dpleft", new(146, 136, 15, 14), false), ("dpright", new(175, 136, 15, 14), false),
    ];

    static Rect Around(double x, double y, double radius) => new(x - radius, y - radius, radius * 2, radius * 2);

    XboxReport _report;
    bool _choosing;
    string? _hovered, _chosen;
    IReadOnlyList<ButtonChange> _changes = [];

    /// <summary>Raised with the name of the button that was clicked.</summary>
    public event Action<string>? ButtonPicked;

    public bool Choosing
    {
        get => _choosing;
        set { if (value == _choosing) return; _choosing = value; Hover(null); InvalidateVisual(); }
    }

    /// <summary>The button waiting for a press.</summary>
    public string? ChosenButton
    {
        get => _chosen;
        set { if (value == _chosen) return; _chosen = value; InvalidateVisual(); }
    }

    public IReadOnlyList<ButtonChange> Changes
    {
        get => _changes;
        set { if (ReferenceEquals(value, _changes)) return; _changes = value; InvalidateVisual(); }
    }

    public XboxReport Report
    {
        get => _report;
        set { if (value == _report) return; _report = value; InvalidateVisual(); }
    }

    protected override void OnPointerMoved(PointerEventArgs e)
    {
        base.OnPointerMoved(e);
        if (_choosing) Hover(ButtonAt(e.GetPosition(this)));
    }

    protected override void OnPointerExited(PointerEventArgs e)
    {
        base.OnPointerExited(e);
        Hover(null);
    }

    protected override void OnPointerPressed(PointerPressedEventArgs e)
    {
        base.OnPointerPressed(e);
        if (_choosing && ButtonAt(e.GetPosition(this)) is { } target) ButtonPicked?.Invoke(target);
    }

    string? ButtonAt(Point p)
    {
        p *= DesignWidth / Bounds.Width;
        foreach (var (target, area, _) in Buttons)
            if (area.Inflate(2).Contains(p)) return target;
        return null;
    }

    void Hover(string? target)
    {
        if (target == _hovered) return;
        _hovered = target;
        Cursor = target is null ? null : new Cursor(StandardCursorType.Hand);
        ToolTip.SetTip(this, target is null ? null : ButtonChanges.Label(target));
        InvalidateVisual();
    }

    protected override Size MeasureOverride(Size available)
    {
        double width = double.IsInfinity(available.Width) ? DesignWidth : Math.Min(available.Width, DesignWidth);
        return new Size(width, width * DesignHeight / DesignWidth);
    }

    public override void Render(DrawingContext g)
    {
        using var _ = g.PushTransform(Matrix.CreateScale(Bounds.Width / DesignWidth, Bounds.Width / DesignWidth));
        Trigger(g, 92, "LT", _report.LeftTrigger);
        Trigger(g, 256, "RT", _report.RightTrigger);
        g.DrawGeometry(Body, Outline, Shape);
        Pill(g, new Rect(96, 32, 68, 15), "LB", XboxButtons.LeftShoulder);
        Pill(g, new Rect(256, 32, 68, 15), "RB", XboxButtons.RightShoulder);

        Stick(g, new Point(122, 95), _report.LeftX, _report.LeftY, XboxButtons.LeftStick);
        Stick(g, new Point(252, 143), _report.RightX, _report.RightY, XboxButtons.RightStick);
        Dpad(g, new Point(168, 143));

        Face(g, new Point(298, 119), "A", XboxButtons.A);
        Face(g, new Point(322, 95), "B", XboxButtons.B);
        Face(g, new Point(274, 95), "X", XboxButtons.X);
        Face(g, new Point(298, 71), "Y", XboxButtons.Y);

        g.DrawEllipse(Fill(XboxButtons.Guide), null, new Point(210, 74), 11, 11);
        Pill(g, new Rect(171, 94, 32, 13), "Back", XboxButtons.Back);
        Pill(g, new Rect(217, 94, 32, 13), "Start", XboxButtons.Start);

        if (!_choosing) return;
        foreach (var (target, area, round) in Buttons)
        {
            var pen = target == _chosen ? Chosen : target == _hovered ? Hovered
                : _changes.Any(c => c.Target == target) ? Changed : null;
            if (pen is null) continue;
            var ring = area.Inflate(2);
            double corner = round ? ring.Width / 2 : 6;
            g.DrawRectangle(null, pen, ring, corner, corner);
        }
    }

    bool IsDown(XboxButtons b) => (_report.Buttons & b) != 0;
    IBrush Fill(XboxButtons b) => IsDown(b) ? Lit : Idle;

    void Trigger(DrawingContext g, double x, string label, byte value)
    {
        var track = new Rect(x, 6, 72, 18);
        g.DrawRectangle(Idle, null, track, 5, 5);
        if (value > 0) g.DrawRectangle(Lit, null, track.WithWidth(Math.Max(8, 72 * value / 255.0)), 5, 5);
        Text(g, label, track.Center, 10, value > 128);
    }

    void Pill(DrawingContext g, Rect r, string label, XboxButtons b)
    {
        g.DrawRectangle(Fill(b), null, r, 6, 6);
        Text(g, label, r.Center, 9, IsDown(b));
    }

    void Face(DrawingContext g, Point centre, string label, XboxButtons b)
    {
        g.DrawEllipse(Fill(b), null, centre, 12, 12);
        Text(g, label, centre, 12, IsDown(b));
    }

    void Stick(DrawingContext g, Point centre, short x, short y, XboxButtons click)
    {
        g.DrawEllipse(Well, Outline, centre, 25, 25);
        bool moved = x != 0 || y != 0;
        var knob = centre + new Point(x / 32767.0 * 13, -y / 32767.0 * 13);
        g.DrawEllipse(Fill(click), moved ? new Pen(Lit, 2) : null, knob, 14, 14);
    }

    void Dpad(DrawingContext g, Point c)
    {
        g.DrawRectangle(Idle, null, new Rect(c.X - 7, c.Y - 7, 14, 14));
        g.DrawRectangle(Fill(XboxButtons.Up), null, new Rect(c.X - 7, c.Y - 22, 14, 15), 3, 3);
        g.DrawRectangle(Fill(XboxButtons.Down), null, new Rect(c.X - 7, c.Y + 7, 14, 15), 3, 3);
        g.DrawRectangle(Fill(XboxButtons.Left), null, new Rect(c.X - 22, c.Y - 7, 15, 14), 3, 3);
        g.DrawRectangle(Fill(XboxButtons.Right), null, new Rect(c.X + 7, c.Y - 7, 15, 14), 3, 3);
    }

    static void Text(DrawingContext g, string text, Point centre, double size, bool lit)
    {
        var t = new FormattedText(text, System.Globalization.CultureInfo.InvariantCulture, FlowDirection.LeftToRight,
            new Typeface(FontFamily.Default, FontStyle.Normal, FontWeight.SemiBold), size, lit ? LabelLit : Label);
        g.DrawText(t, new Point(centre.X - t.Width / 2, centre.Y - t.Height / 2));
    }
}
