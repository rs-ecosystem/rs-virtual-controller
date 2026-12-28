namespace RsController.Core;

/// <summary>
/// Finds out which control the player pressed. The result is ready when the control is released,
/// so everything that moved during the press can be compared.
/// </summary>
public sealed class ControlCapture(RawState rest)
{
    const int PressThreshold = 20000;
    const int ReleaseThreshold = 10000;

    readonly HashSet<int> _buttons = [];
    readonly Dictionary<int, int> _axisPeaks = [];
    (int Hat, byte Direction)? _hat;
    bool _pressed;

    /// <summary>Returns true once, when a press has ended.</summary>
    public bool Update(RawState state)
    {
        bool active = false;
        for (int i = 0; i < state.Buttons.Length; i++)
            if (state.Buttons[i] && !rest.Buttons[i]) { _buttons.Add(i); active = true; }

        for (int i = 0; i < state.Hats.Length; i++)
            if (state.Hats[i] != rest.Hats[i])
            {
                // Rolling a thumb over the d-pad passes through diagonals; keep only clean directions.
                if (state.Hats[i] is 1 or 2 or 4 or 8) _hat ??= (i, state.Hats[i]);
                active = true;
            }

        for (int i = 0; i < state.Axes.Length; i++)
        {
            int offset = state.Axes[i] - rest.Axes[i];
            if (Math.Abs(offset) >= PressThreshold && Math.Abs(offset) > Math.Abs(_axisPeaks.GetValueOrDefault(i)))
                _axisPeaks[i] = offset;
            if (Math.Abs(offset) >= (_axisPeaks.ContainsKey(i) ? ReleaseThreshold : PressThreshold)) active = true;
        }

        if (active) { _pressed = true; return false; }
        if (!_pressed) return false;
        _pressed = false;
        return true;
    }

    /// <summary>Forgets the last press so another can be captured.</summary>
    public void Clear()
    {
        _buttons.Clear();
        _axisPeaks.Clear();
        _hat = null;
        _pressed = false;
    }

    /// <summary>False if several buttons were pressed together, so the results may not belong to one control.</summary>
    public bool IsOneControl => _buttons.Count <= 1;

    /// <summary>The stick axis that moved, as a binding that is positive in the direction pushed.</summary>
    public string? Stick => MainAxis is int axis ? $"a{axis}{(_axisPeaks[axis] < 0 ? "~" : "")}" : null;

    /// <summary>Every way to read the pressed control, best first.</summary>
    public IReadOnlyList<string> Bindings(StepKind kind)
    {
        var found = new List<string>();
        if (_buttons.Count > 0) found.Add($"b{_buttons.Min()}");
        if (_hat is var (hat, direction)) found.Add($"h{hat}.{direction}");
        // Many pads report L2/R2 as a button and an analog axis at once. The axis is the better trigger.
        if (MainAxis is int axis) found.Insert(kind == StepKind.Trigger ? 0 : found.Count, PressedAxis(axis));
        return found;
    }

    int? MainAxis => _axisPeaks.Count == 0 ? null : _axisPeaks.MaxBy(p => Math.Abs(p.Value)).Key;

    /// <summary>An axis that acts like a trigger or button: full range if it rests at one end, else half range.</summary>
    string PressedAxis(int axis)
    {
        bool forward = _axisPeaks[axis] > 0;
        bool restsAtEnd = Math.Abs((int)rest.Axes[axis]) > 16000;
        if (restsAtEnd) return forward ? $"a{axis}" : $"a{axis}~";
        return forward ? $"+a{axis}" : $"-a{axis}";
    }
}
