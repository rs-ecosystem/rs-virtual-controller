namespace RsController.Core;

/// <summary>
/// Best-guess layout for controllers that are missing from the community database.
/// The rules follow what most D-Input entries in that database look like.
/// </summary>
public static class FallbackMapping
{
    /// <summary>Android-style pads expose the unused C and Z buttons, so they report at least this many.</summary>
    const int AndroidStyleButtonCount = 13;

    /// <param name="restingAxes">Axis values while nobody touches the controller.</param>
    public static string Create(string guid, string name, IReadOnlyList<short> restingAxes, int buttons, int hats, string platform)
    {
        bool androidStyle = buttons >= AndroidStyleButtonCount;
        var map = new List<string> { guid, SafeName(name) };

        // Android order: A B C X Y Z L1 R1 L2 R2 Select Start Mode L3 R3.
        // Classic D-Input order: X A B Y L1 R1 L2 R2 Select Start L3 R3 Mode.
        string[] targets = androidStyle
            ? ["a", "b", "", "x", "y", "", "leftshoulder", "rightshoulder", "lefttrigger", "righttrigger", "back", "start", "guide", "leftstick", "rightstick"]
            : ["x", "a", "b", "y", "leftshoulder", "rightshoulder", "lefttrigger", "righttrigger", "back", "start", "leftstick", "rightstick", "guide"];

        for (int i = 0; i < targets.Length && i < buttons; i++)
            if (targets[i].Length > 0)
                map.Add($"{targets[i]}:b{i}");

        if (hats > 0)
            map.AddRange(["dpup:h0.1", "dpright:h0.2", "dpdown:h0.4", "dpleft:h0.8"]);

        if (restingAxes.Count >= 2)
            map.AddRange(["leftx:a0", "lefty:a1"]);

        if (FindRightStick(restingAxes) is var (x, y))
            map.AddRange([$"rightx:a{x}", $"righty:a{y}"]);

        map.Add($"platform:{platform}");
        return string.Join(',', map) + ",";
    }

    /// <summary>
    /// Sticks rest in the middle while analog triggers rest at the minimum,
    /// which tells them apart even when the axis order differs between brands.
    /// </summary>
    static (int X, int Y)? FindRightStick(IReadOnlyList<short> resting)
    {
        if (resting.Count < 4) return null;
        var centred = Enumerable.Range(2, resting.Count - 2).Where(i => Math.Abs((int)resting[i]) < 16000).ToList();
        // Five centred axes means axis 2 is a combined trigger axis, which also rests in the middle.
        if (resting.Count == 5 && centred.Count == 3) return (3, 4);
        return centred.Count >= 2 ? (centred[0], centred[1]) : (2, 3);
    }

    /// <summary>Commas separate fields in a mapping string, so they cannot appear in the name.</summary>
    public static string SafeName(string name)
    {
        var clean = name.Replace(',', ' ').Trim();
        return clean.Length == 0 ? "Controller" : clean;
    }
}
