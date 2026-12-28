namespace RsController.Core;

/// <summary>One changed button, described for the player.</summary>
public sealed record ButtonChange(string Target, string Label, string Uses);

/// <summary>
/// Single-button changes on top of a base layout, stored as Xbox button -> binding ("" for none).
/// Picking a control that is already in use swaps the two, so no button is lost by accident.
/// </summary>
public static class ButtonChanges
{
    static readonly IReadOnlyList<MappingStep> Buttons =
        MappingRecorder.Steps.Where(s => s.Kind != StepKind.StickPositive).ToList();

    public static bool IsButton(string target) => Buttons.Any(b => b.Target == target);
    public static string Label(string target) => Buttons.First(b => b.Target == target).Label;

    /// <summary>The mapping string to give SDL.</summary>
    public static string Apply(string baseMapping, IReadOnlyDictionary<string, string> changes)
    {
        if (changes.Count == 0) return baseMapping;
        var parts = baseMapping.Split(',', StringSplitOptions.RemoveEmptyEntries);
        var kept = Fields(baseMapping).Where(f => !changes.ContainsKey(f.Key)
            // Paddles and other extras have no Xbox equivalent, so they give way to a control the player picked.
            && (IsButton(f.Key) || !changes.Values.Any(v => Overlaps(v, f.Value))));
        var added = changes.Where(c => c.Value.Length > 0).Select(c => (c.Key, c.Value));
        return string.Join(',', [parts[0], parts[1], .. added.Concat(kept).Select(f => $"{f.Key}:{f.Value}")]) + ",";
    }

    /// <summary>Makes a button use the captured control. Returns null, with the reason, if that is not possible.</summary>
    public static Dictionary<string, string>? Assign(string baseMapping, IReadOnlyDictionary<string, string> changes,
        string target, ControlCapture capture, out string message)
    {
        var original = Effective(baseMapping, None);
        var now = Effective(baseMapping, changes);
        var sticks = Fields(baseMapping).Where(f => IsStick(f.Key)).Select(f => f.Value).ToList();
        var kind = Buttons.First(b => b.Target == target).Kind;

        var captured = capture.Bindings(kind);
        var usable = captured.Where(c => !sticks.Any(s => Overlaps(s, c))).ToList();
        if (usable.Count == 0)
        {
            message = captured.Count == 0 ? "Nothing usable was detected. Try again." : "That moves a stick. Press a button or trigger instead.";
            return null;
        }

        // A control can be readable in two ways. The one already in the layout keeps swaps reversible.
        var chosen = kind == StepKind.Trigger ? usable[0]
            : usable.FirstOrDefault(c => now.Values.Any(v => Overlaps(v, c))) ?? usable[0];
        var sameControl = capture.IsOneControl ? usable : [chosen];
        var others = now.Where(n => n.Key != target && sameControl.Any(c => Overlaps(c, n.Value))).Select(n => n.Key).ToList();

        var old = now[target];
        now[target] = chosen;
        for (int i = 0; i < others.Count; i++) now[others[i]] = i == 0 ? old : "";

        message = others.Count == 0 ? $"{Label(target)} now uses {Describe(chosen, original)}."
            : old.Length > 0 ? $"{Label(target)} and {Label(others[0])} are swapped."
            : $"{Label(target)} now uses {Describe(chosen, original)}. {Label(others[0])} has no button any more.";
        return Difference(original, now);
    }

    /// <summary>Gives one button its base control back, swapping with whichever button has it now.</summary>
    public static Dictionary<string, string> Reset(string baseMapping, IReadOnlyDictionary<string, string> changes, string target)
    {
        var original = Effective(baseMapping, None);
        var now = Effective(baseMapping, changes);
        var released = now[target];
        now[target] = original[target];
        foreach (var other in now.Keys.Where(k => k != target && Overlaps(now[k], original[target])).ToList())
        {
            now[other] = released;
            released = "";
        }
        // Nobody took the released control, so hand it back to the button that lost it.
        if (released.Length > 0 && !now.Values.Any(v => Overlaps(v, released))
            && original.FirstOrDefault(o => Overlaps(o.Value, released)).Key is { } owner && now[owner].Length == 0)
            now[owner] = released;
        return Difference(original, now);
    }

    public static IReadOnlyList<ButtonChange> List(string baseMapping, IReadOnlyDictionary<string, string> changes)
    {
        var original = Effective(baseMapping, None);
        return Buttons.Where(b => changes.ContainsKey(b.Target))
            .Select(b => new ButtonChange(b.Target, b.Label, Describe(changes[b.Target], original))).ToList();
    }

    static readonly Dictionary<string, string> None = [];

    static string Describe(string binding, Dictionary<string, string> original)
    {
        if (binding.Length == 0) return "no button";
        if (original.FirstOrDefault(o => Overlaps(o.Value, binding)).Key is { } owner) return $"your {Label(owner)}";
        return binding[0] == 'b' ? $"extra button {int.Parse(binding[1..]) + 1}" : "an extra control";
    }

    static Dictionary<string, string> Effective(string baseMapping, IReadOnlyDictionary<string, string> changes)
    {
        var fields = Fields(baseMapping).ToList();
        return Buttons.ToDictionary(b => b.Target,
            b => changes.GetValueOrDefault(b.Target) ?? fields.FirstOrDefault(f => f.Key == b.Target).Value ?? "");
    }

    static Dictionary<string, string> Difference(Dictionary<string, string> original, Dictionary<string, string> now) =>
        now.Where(n => n.Value != original[n.Key]).ToDictionary();

    /// <summary>The key:value fields after the GUID and name.</summary>
    static IEnumerable<(string Key, string Value)> Fields(string mapping) =>
        mapping.Split(',', StringSplitOptions.RemoveEmptyEntries).Skip(2)
            .Select(f => f.Split(':', 2)).Where(f => f.Length == 2).Select(f => (f[0], f[1]));

    static bool IsStick(string key) => key.TrimStart('+', '-') is "leftx" or "lefty" or "rightx" or "righty";

    /// <summary>True if both read the same control. The two halves of one axis are separate controls.</summary>
    static bool Overlaps(string a, string b)
    {
        (a, b) = (a.TrimEnd('~'), b.TrimEnd('~'));
        if (a.Length == 0 || b.Length == 0) return false;
        if (a == b) return true;
        bool aHalf = a[0] is '+' or '-', bHalf = b[0] is '+' or '-';
        return aHalf != bHalf && a.TrimStart('+', '-') == b.TrimStart('+', '-');
    }
}
