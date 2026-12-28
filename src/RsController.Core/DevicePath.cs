namespace RsController.Core;

public static class DevicePath
{
    /// <summary>
    /// True for devices Windows already exposes through XInput: SDL's own XInput slots,
    /// and HID paths carrying Microsoft's documented "IG_" marker.
    /// </summary>
    public static bool IsXInput(string? path) =>
        path is not null &&
        (path.StartsWith("XInput#", StringComparison.OrdinalIgnoreCase) ||
         path.Contains("IG_", StringComparison.OrdinalIgnoreCase));

    public static int? XInputSlot(string? path) =>
        path is not null && path.StartsWith("XInput#", StringComparison.OrdinalIgnoreCase) &&
        int.TryParse(path.AsSpan(7), out int slot) ? slot : null;

    /// <summary>
    /// Turns a HID interface path (\\?\HID#VID_..#7&amp;..#{class-guid}) into the device instance ID
    /// (HID\VID_..\7&amp;..) that HidHide expects. Bluetooth paths also contain a GUID in the middle,
    /// so only the last one is removed.
    /// </summary>
    public static string? ToInstanceId(string? path)
    {
        if (path is null || !path.StartsWith(@"\\?\HID#", StringComparison.OrdinalIgnoreCase)) return null;
        int end = path.LastIndexOf("#{", StringComparison.Ordinal);
        if (end <= 4) return null;
        var id = path[4..end].Replace('#', '\\');
        return id.Count(c => c == '\\') == 2 ? id.ToUpperInvariant() : null;
    }
}
