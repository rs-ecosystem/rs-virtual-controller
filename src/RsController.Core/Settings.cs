using System.Text.Json;

namespace RsController.Core;

/// <summary>What the player chose for one controller model.</summary>
public sealed record ControllerSettings
{
    public string? Mapping { get; init; }
    /// <summary>Null means the app decides.</summary>
    public bool? Enabled { get; init; }
    public double Deadzone { get; init; } = 0.08;
    /// <summary>Single-button changes on top of the layout; see <see cref="ButtonChanges"/>.</summary>
    public Dictionary<string, string> Buttons { get; init; } = [];
    public StickSettings LeftStick { get; init; } = new();
    public StickSettings RightStick { get; init; } = new();
}

public sealed record StickSettings
{
    public const double MinSensitivity = 0.5, MaxSensitivity = 2;

    public bool InvertX { get; init; }
    public bool InvertY { get; init; }
    /// <summary>Above 1 reacts faster near the centre, below 1 is finer. A full push is always full.</summary>
    public double Sensitivity { get; init; } = 1;
}

public sealed record AppSettings
{
    /// <summary>The main switch. While false the app leaves every controller alone.</summary>
    public bool Active { get; init; } = true;
    public bool HideOriginal { get; init; } = true;
    public Dictionary<string, ControllerSettings> Controllers { get; init; } = [];
}

public sealed class SettingsStore(string path)
{
    static readonly JsonSerializerOptions Options = new() { WriteIndented = true };

    public static string DefaultFolder =>
        Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "RsController");

    public AppSettings Load()
    {
        if (!File.Exists(path)) return new AppSettings();
        try
        {
            var loaded = JsonSerializer.Deserialize<AppSettings>(File.ReadAllText(path));
            return loaded is { Controllers: not null } ? loaded : new AppSettings();
        }
        catch (JsonException)
        {
            // Keep the unreadable file so recorded layouts can still be recovered by hand.
            File.Copy(path, path + ".broken", overwrite: true);
            return new AppSettings();
        }
    }

    public void Save(AppSettings settings) => AtomicFile.Write(path, JsonSerializer.Serialize(settings, Options));
}

static class AtomicFile
{
    /// <summary>Writes through a temporary file so a power cut cannot leave a half-written one.</summary>
    public static void Write(string path, string text)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(Path.GetFullPath(path))!);
        var temp = path + ".tmp";
        File.WriteAllText(temp, text);
        File.Move(temp, path, overwrite: true);
    }
}
