namespace RsController.Core;

/// <summary>Button bits exactly as XInput defines them (XINPUT_GAMEPAD.wButtons).</summary>
[Flags]
public enum XboxButtons : ushort
{
    None = 0,
    Up = 0x0001, Down = 0x0002, Left = 0x0004, Right = 0x0008,
    Start = 0x0010, Back = 0x0020,
    LeftStick = 0x0040, RightStick = 0x0080,
    LeftShoulder = 0x0100, RightShoulder = 0x0200,
    Guide = 0x0400,
    A = 0x1000, B = 0x2000, X = 0x4000, Y = 0x8000,
}

/// <summary>One complete Xbox 360 controller state. Stick Y is positive when pushed up.</summary>
public readonly record struct XboxReport(
    XboxButtons Buttons,
    byte LeftTrigger, byte RightTrigger,
    short LeftX, short LeftY, short RightX, short RightY)
{
    /// <summary>
    /// Builds a report from SDL gamepad values, where stick Y is positive when pushed down
    /// and triggers run 0..32767.
    /// </summary>
    public static XboxReport FromSdl(
        XboxButtons buttons,
        short leftX, short leftY, short rightX, short rightY,
        short leftTrigger, short rightTrigger,
        double deadzone, StickSettings left, StickSettings right)
    {
        var (lx, ly) = Shape(leftX, InvertAxis(leftY), deadzone, left);
        var (rx, ry) = Shape(rightX, InvertAxis(rightY), deadzone, right);
        return new XboxReport(CancelOpposites(buttons), Trigger(leftTrigger), Trigger(rightTrigger), lx, ly, rx, ry);
    }

    static short InvertAxis(short v) => v == short.MinValue ? short.MaxValue : (short)-v;

    static byte Trigger(short v) => (byte)(Math.Max((short)0, v) >> 7);

    /// <summary>A real d-pad cannot press up and down together, and some games misbehave if it does.</summary>
    static XboxButtons CancelOpposites(XboxButtons b)
    {
        const XboxButtons vertical = XboxButtons.Up | XboxButtons.Down;
        const XboxButtons horizontal = XboxButtons.Left | XboxButtons.Right;
        if ((b & vertical) == vertical) b &= ~vertical;
        if ((b & horizontal) == horizontal) b &= ~horizontal;
        return b;
    }

    /// <summary>
    /// Radial deadzone, rescaled so movement starts from zero at its edge, followed by the sensitivity curve.
    /// Both act on the distance from the centre, so the direction never changes.
    /// </summary>
    static (short X, short Y) Shape(short x, short y, double deadzone, StickSettings stick)
    {
        if (stick.InvertX) x = InvertAxis(x);
        if (stick.InvertY) y = InvertAxis(y);
        double sensitivity = Math.Clamp(stick.Sensitivity, StickSettings.MinSensitivity, StickSettings.MaxSensitivity);
        if (deadzone <= 0 && sensitivity == 1) return (x, y);
        double dx = x / 32767.0, dy = y / 32767.0;
        double length = Math.Sqrt(dx * dx + dy * dy);
        if (length <= deadzone || length == 0) return (0, 0);
        // Past full deflection only the direction is kept, so diagonals of square-gate sticks survive.
        double scale = length >= 1 ? 1 : Math.Pow((length - deadzone) / (1 - deadzone), 1 / sensitivity) / length;
        return (ToShort(dx * scale), ToShort(dy * scale));
    }

    static short ToShort(double v) => (short)Math.Round(Math.Clamp(v, -1, 1) * 32767);
}
