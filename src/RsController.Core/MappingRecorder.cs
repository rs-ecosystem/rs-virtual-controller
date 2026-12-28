namespace RsController.Core;

/// <summary>Raw controller state, before any mapping.</summary>
public sealed record RawState(short[] Axes, bool[] Buttons, byte[] Hats);

/// <param name="Label">Short name shown to the player.</param>
public sealed record MappingStep(string Target, string Label, string Prompt, StepKind Kind);

public enum StepKind { Button, Trigger, StickPositive }

/// <summary>
/// Records a layout by asking the player to press each control in turn.
/// </summary>
public sealed class MappingRecorder
{
    public static readonly IReadOnlyList<MappingStep> Steps =
    [
        new("a", "A", "Press the A button (bottom)", StepKind.Button),
        new("b", "B", "Press the B button (right)", StepKind.Button),
        new("x", "X", "Press the X button (left)", StepKind.Button),
        new("y", "Y", "Press the Y button (top)", StepKind.Button),
        new("leftshoulder", "LB", "Press LB / L1", StepKind.Button),
        new("rightshoulder", "RB", "Press RB / R1", StepKind.Button),
        new("lefttrigger", "LT", "Pull LT / L2 all the way, then release", StepKind.Trigger),
        new("righttrigger", "RT", "Pull RT / R2 all the way, then release", StepKind.Trigger),
        new("back", "Back", "Press Back / Select", StepKind.Button),
        new("start", "Start", "Press Start", StepKind.Button),
        new("guide", "Home", "Press the Home button, or skip", StepKind.Button),
        new("leftstick", "Left stick click", "Click the left stick in (L3)", StepKind.Button),
        new("rightstick", "Right stick click", "Click the right stick in (R3)", StepKind.Button),
        new("dpup", "D-pad up", "Press D-pad up", StepKind.Button),
        new("dpdown", "D-pad down", "Press D-pad down", StepKind.Button),
        new("dpleft", "D-pad left", "Press D-pad left", StepKind.Button),
        new("dpright", "D-pad right", "Press D-pad right", StepKind.Button),
        new("leftx", "Left stick", "Push the left stick right, then let go", StepKind.StickPositive),
        new("lefty", "Left stick", "Push the left stick down, then let go", StepKind.StickPositive),
        new("rightx", "Right stick", "Push the right stick right, then let go", StepKind.StickPositive),
        new("righty", "Right stick", "Push the right stick down, then let go", StepKind.StickPositive),
    ];

    readonly ControlCapture _capture;
    readonly Dictionary<string, string> _bindings = [];

    public MappingRecorder(RawState rest) => _capture = new(rest);

    public int StepIndex { get; private set; }
    public bool IsComplete => StepIndex >= Steps.Count;
    public MappingStep? CurrentStep => IsComplete ? null : Steps[StepIndex];
    public string? Message { get; private set; }
    public IReadOnlyDictionary<string, string> Bindings => _bindings;

    public void Skip()
    {
        if (IsComplete) return;
        Message = null;
        _capture.Clear();
        StepIndex++;
    }

    public void Update(RawState state)
    {
        if (IsComplete || !_capture.Update(state)) return;

        var step = Steps[StepIndex];
        var binding = step.Kind == StepKind.StickPositive ? _capture.Stick : _capture.Bindings(step.Kind).FirstOrDefault();
        _capture.Clear();

        if (binding is null)
        {
            Message = step.Kind == StepKind.StickPositive
                ? "That was not a stick movement. Try again."
                : "Nothing usable was detected. Try again.";
            return;
        }

        var usedBy = _bindings.FirstOrDefault(b => b.Value.Trim('~') == binding.Trim('~')).Key;
        if (usedBy is not null)
        {
            var earlier = Steps.First(s => s.Target == usedBy).Prompt;
            Message = $"You already used that control for \"{earlier}\". Press a different one, or skip.";
            return;
        }

        _bindings[step.Target] = binding;
        Message = null;
        StepIndex++;
    }

    public string BuildMapping(string guid, string name, string platform) =>
        $"{guid},{FallbackMapping.SafeName(name)}," +
        string.Concat(_bindings.Select(b => $"{b.Key}:{b.Value},")) +
        $"platform:{platform},";
}
