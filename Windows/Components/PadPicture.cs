using Avalonia;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Media;
using RsVirtualController.Types;

namespace RsVirtualController.Components;

/// <summary>
/// Draws the controller that games see, which lights up with exactly what games receive.
/// While choosing, its buttons can be clicked to pick one.
/// </summary>
public sealed class PadPicture : Control
{
    /// <summary>One button: the core's name for it, where it is, its bit in the report and what is written on it.</summary>
    readonly record struct PadButton(string Target, Rect Area, uint Bit, string Label);

    static readonly PadButton[] Xbox =
    [
        new("lefttrigger", new(92, 3, 72, 14), 0, "LT"), new("righttrigger", new(256, 3, 72, 14), 0, "RT"),
        new("leftshoulder", new(96, 25, 68, 13), 0x0100, "LB"), new("rightshoulder", new(256, 25, 68, 13), 0x0200, "RB"),
        new("a", Around(298, 119, 12), 0x1000, "A"), new("b", Around(322, 95, 12), 0x2000, "B"),
        new("x", Around(274, 95, 12), 0x4000, "X"), new("y", Around(298, 71, 12), 0x8000, "Y"),
        new("guide", Around(210, 74, 11), 0x0400, ""),
        new("back", new(171, 94, 32, 13), 0x0020, "Back"), new("start", new(217, 94, 32, 13), 0x0010, "Start"),
        new("leftstick", Around(122, 95, 25), 0x0040, ""), new("rightstick", Around(252, 143, 25), 0x0080, ""),
        .. Dpad(168, 143),
    ];

    /// <summary>The d-pad and left stick trade places, and the labels are PlayStation's.</summary>
    static readonly PadButton[] PlayStation =
    [
        new("lefttrigger", new(92, 3, 72, 14), 0, "L2"), new("righttrigger", new(256, 3, 72, 14), 0, "R2"),
        new("leftshoulder", new(96, 25, 68, 13), 0x0100, "L1"), new("rightshoulder", new(256, 25, 68, 13), 0x0200, "R1"),
        new("a", Around(298, 119, 12), 0x1000, ""), new("b", Around(322, 95, 12), 0x2000, ""),
        new("x", Around(274, 95, 12), 0x4000, ""), new("y", Around(298, 71, 12), 0x8000, ""),
        new("guide", Around(210, 143, 11), 0x0400, "PS"),
        new("back", new(152, 62, 32, 13), 0x0020, "Share"), new("start", new(234, 62, 38, 13), 0x0010, "Options"),
        new("leftstick", Around(168, 143, 25), 0x0040, ""), new("rightstick", Around(252, 143, 25), 0x0080, ""),
        .. Dpad(122, 95),
    ];

    static PadButton[] Dpad(double x, double y) =>
    [
        new("dpup", new(x - 7, y - 22, 14, 15), 0x0001, ""), new("dpdown", new(x - 7, y + 7, 14, 15), 0x0002, ""),
        new("dpleft", new(x - 22, y - 7, 15, 14), 0x0004, ""), new("dpright", new(x + 7, y - 7, 15, 14), 0x0008, ""),
    ];

    /// <summary>The outline, on a canvas of 420 by 236.</summary>
    internal static readonly Geometry Shape = Geometry.Parse(
        "M 96,52 C 122,40 150,46 164,52 L 256,52 C 270,46 298,40 324,52 C 356,68 378,150 380,196 C 381,226 350,232 330,210 L 296,172 L 124,172 L 90,210 C 70,232 39,226 40,196 C 42,150 64,68 96,52 Z");

    const double DesignWidth = 420, DesignHeight = 236;

    PadView _pad = new();
    PadButton[] _buttons = Xbox;
    bool _choosing;
    string _waitingFor = "";
    string? _hovered;
    HashSet<string> _changed = [];
    Dictionary<string, string> _names = [];

    public PadPicture() => ActualThemeVariantChanged += (_, _) => InvalidateVisual();

    static Rect Around(double x, double y, double radius) => new(x - radius, y - radius, radius * 2, radius * 2);
    static bool IsRound(Rect r) => Math.Abs(r.Width - r.Height) < 0.1 && r.Width > 15;

    /// <summary>Raised with the name of the button that was clicked.</summary>
    public event Action<string>? ButtonPicked;

    /// <param name="customize">Set while the player can pick a button to change.</param>
    public void Show(PadView pad, OutputChoice output, CustomizeView? customize)
    {
        _pad = pad;
        _buttons = output == OutputChoice.PlayStation ? PlayStation : Xbox;
        _choosing = customize is not null;
        _waitingFor = customize?.WaitingFor ?? "";
        var rows = customize?.Groups.SelectMany(g => g.Rows).ToList() ?? [];
        _changed = [.. rows.Where(r => r.Changed).Select(r => r.Target)];
        _names = rows.ToDictionary(r => r.Target, r => r.FullName);
        if (!_choosing) Hover(null);
        InvalidateVisual();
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
        foreach (var b in _buttons)
            if (b.Area.Inflate(2).Contains(p)) return b.Target;
        return null;
    }

    void Hover(string? target)
    {
        if (target == _hovered) return;
        _hovered = target;
        Cursor = target is null ? null : new Cursor(StandardCursorType.Hand);
        ToolTip.SetTip(this, target is null ? null : _names.GetValueOrDefault(target));
        InvalidateVisual();
    }

    protected override Size MeasureOverride(Size available)
    {
        double width = double.IsInfinity(available.Width) ? DesignWidth : Math.Min(available.Width, DesignWidth);
        return new Size(width, width * DesignHeight / DesignWidth);
    }

    IBrush Token(string name) => this.TryFindResource(name, ActualThemeVariant, out var b) && b is IBrush brush ? brush : Brushes.Gray;

    public override void Render(DrawingContext g)
    {
        IBrush card = Token("Card"), body = Token("Muted"), line = Token("Input"), lit = Token("Primary"),
               text = Token("MutedForeground"), litText = Token("PrimaryForeground");
        var outline = new Pen(line, 1.5);
        // The whole picture takes the pointer, not only what is drawn.
        g.FillRectangle(Brushes.Transparent, new Rect(Bounds.Size));
        using var _ = g.PushTransform(Matrix.CreateScale(Bounds.Width / DesignWidth, Bounds.Width / DesignWidth));

        g.DrawGeometry(body, outline, Shape);
        var up = _buttons.First(b => b.Target == "dpup").Area;
        g.DrawRectangle(card, outline, new Rect(up.X, up.Bottom, 14, 14));
        foreach (var b in _buttons)
        {
            bool down = (_pad.Buttons & b.Bit) != 0;
            switch (b.Target)
            {
                case "leftstick": Stick(b.Area.Center, _pad.LeftX, _pad.LeftY, down); continue;
                case "rightstick": Stick(b.Area.Center, _pad.RightX, _pad.RightY, down); continue;
                case "lefttrigger" or "righttrigger":
                    uint value = b.Target == "lefttrigger" ? _pad.LeftTrigger : _pad.RightTrigger;
                    g.DrawRectangle(card, outline, b.Area, 6, 6);
                    if (value > 0) g.DrawRectangle(lit, null, b.Area.WithWidth(Math.Max(10, b.Area.Width * value / 255.0)), 6, 6);
                    Label(b.Label, b.Area.Center, 10, value > 128);
                    continue;
            }
            double corner = IsRound(b.Area) ? b.Area.Width / 2 : b.Target.StartsWith("dp") ? 3 : 6;
            g.DrawRectangle(down ? lit : card, outline, b.Area, corner, corner);
            Label(b.Label, b.Area.Center, b.Area.Width > 30 || b.Label.Length > 1 ? 9 : 12, down);
            if (_buttons == PlayStation) Symbol(b.Target, b.Area.Center, down);
        }

        if (!_choosing) return;
        foreach (var b in _buttons)
        {
            var pen = b.Target == _waitingFor ? new Pen(Token("Primary"), 3)
                : b.Target == _hovered ? new Pen(Token("Ring"), 2)
                : _changed.Contains(b.Target) ? new Pen(Token("Success"), 2) : null;
            if (pen is null) continue;
            // The bars at the top sit close together, so their rings are tighter.
            var ring = b.Area.Inflate(IsRound(b.Area) ? 3 : 2);
            double corner = IsRound(b.Area) ? ring.Width / 2 : 8;
            g.DrawRectangle(null, pen, ring, corner, corner);
        }

        void Stick(Point centre, int x, int y, bool down)
        {
            g.DrawEllipse(card, outline, centre, 25, 25);
            var knob = centre + new Point(x / 32767.0 * 13, -y / 32767.0 * 13);
            g.DrawEllipse(down ? lit : body, x != 0 || y != 0 ? new Pen(lit, 2) : outline, knob, 14, 14);
        }

        // Drawn rather than written: the font has no PlayStation symbols.
        void Symbol(string target, Point c, bool down)
        {
            var pen = new Pen(down ? litText : text, 1.6, lineCap: PenLineCap.Round, lineJoin: PenLineJoin.Round);
            const double r = 5;
            switch (target)
            {
                case "a":
                    g.DrawLine(pen, new(c.X - 4, c.Y - 4), new(c.X + 4, c.Y + 4));
                    g.DrawLine(pen, new(c.X + 4, c.Y - 4), new(c.X - 4, c.Y + 4));
                    break;
                case "b": g.DrawEllipse(null, pen, c, r, r); break;
                case "x": g.DrawRectangle(null, pen, new Rect(c.X - 4.2, c.Y - 4.2, 8.4, 8.4)); break;
                case "y":
                    g.DrawLine(pen, new(c.X, c.Y - 5), new(c.X + 5, c.Y + 3.4));
                    g.DrawLine(pen, new(c.X + 5, c.Y + 3.4), new(c.X - 5, c.Y + 3.4));
                    g.DrawLine(pen, new(c.X - 5, c.Y + 3.4), new(c.X, c.Y - 5));
                    break;
            }
        }

        void Label(string label, Point centre, double size, bool down)
        {
            if (label.Length == 0) return;
            var family = this.TryFindResource("AppFont", out var f) && f is FontFamily geist ? geist : FontFamily.Default;
            var t = new FormattedText(label, System.Globalization.CultureInfo.InvariantCulture, FlowDirection.LeftToRight,
                new Typeface(family, FontStyle.Normal, FontWeight.Medium), size, down ? litText : text);
            g.DrawText(t, new Point(centre.X - t.Width / 2, centre.Y - t.Height / 2));
        }
    }
}
