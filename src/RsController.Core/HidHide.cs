using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Runtime.Versioning;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization;
using Microsoft.Win32.SafeHandles;

namespace RsController.Core;

/// <summary>The parts of HidHide's configuration this app reads and writes.</summary>
public interface IHidHideSession : IDisposable
{
    /// <summary>When true, HidHide's application list blocks the listed apps instead of allowing them.</summary>
    bool ApplicationListInverted { get; }
    bool Active { get; set; }
    IReadOnlyList<string> AllowedApplications { get; set; }
    IReadOnlyList<string> HiddenDevices { get; set; }
}

/// <summary>
/// Hides physical controllers from other programs so games see only the virtual Xbox controller.
/// Everything it changes is written to a state file first, so a crash can be undone afterwards.
/// </summary>
/// <param name="hidingChanged">Called with true before anything is hidden, and with false once nothing is left to undo.</param>
public sealed class DeviceHider(Func<IHidHideSession?> open, string statePath, string? appImagePath, Action<bool>? hidingChanged = null)
{
    sealed record State(List<string> Hidden, bool Activated)
    {
        [JsonIgnore] public bool IsEmpty => Hidden.Count == 0 && !Activated;
    }

    State _state = Load(statePath);

    /// <summary>The last problem talking to HidHide, or null.</summary>
    public string? LastError { get; private set; }

    /// <summary>Lets this app keep seeing controllers after they are hidden. Must run before any are opened.</summary>
    public bool AllowThisApp() => Run(Allow);

    void Allow(IHidHideSession session)
    {
        if (appImagePath is null) throw new IOException("This program's own path could not be read, so hiding is off.");
        var apps = session.AllowedApplications;
        bool listed = apps.Contains(appImagePath, StringComparer.OrdinalIgnoreCase);
        if (session.ApplicationListInverted)
        {
            if (listed) session.AllowedApplications = Without(apps, [appImagePath]);
        }
        else if (!listed)
        {
            session.AllowedApplications = [.. apps, appImagePath];
        }
    }

    public bool Hide(string instanceId) => Run(session =>
    {
        // Hiding a controller this app may not open itself would cut the player off completely.
        Allow(session);
        var hidden = session.HiddenDevices;
        // An entry the user added themselves is left alone and never removed by this app.
        bool add = !hidden.Contains(instanceId, StringComparer.OrdinalIgnoreCase), activate = !session.Active;
        var next = new State(add ? [.. _state.Hidden, instanceId] : _state.Hidden, _state.Activated || activate);
        if (!next.IsEmpty) hidingChanged?.Invoke(true);
        if (add || activate) Save(next);
        if (add) session.HiddenDevices = [.. hidden, instanceId];
        if (activate) session.Active = true;
    });

    public bool Unhide(string instanceId)
    {
        if (!_state.Hidden.Contains(instanceId, StringComparer.OrdinalIgnoreCase)) return true;
        return Run(session =>
        {
            session.HiddenDevices = Without(session.HiddenDevices, [instanceId]);
            Save(_state with { Hidden = Without(_state.Hidden, [instanceId]) });
        });
    }

    /// <summary>Undoes every change made by this app, including ones left behind by a crash.</summary>
    public bool RestoreAll()
    {
        if (_state.IsEmpty) return true;
        return Run(session =>
        {
            if (_state.Hidden.Count > 0) session.HiddenDevices = Without(session.HiddenDevices, _state.Hidden);
            if (_state.Activated) session.Active = false;
            Save(new State([], false));
        });
    }

    bool Run(Action<IHidHideSession> action)
    {
        try
        {
            using var session = open();
            if (session is null) return false;
            action(session);
            LastError = null;
            return true;
        }
        catch (Exception e) when (e is Win32Exception or IOException or UnauthorizedAccessException)
        {
            LastError = e.Message;
            return false;
        }
    }

    static List<string> Without(IEnumerable<string> list, IReadOnlyCollection<string> remove) =>
        list.Where(x => !remove.Contains(x, StringComparer.OrdinalIgnoreCase)).ToList();

    static State Load(string path)
    {
        try
        {
            if (File.Exists(path) && JsonSerializer.Deserialize<State>(File.ReadAllText(path)) is { Hidden: not null } s) return s;
        }
        catch (Exception e) when (e is JsonException or IOException) { }
        return new State([], false);
    }

    void Save(State state)
    {
        AtomicFile.Write(statePath, JsonSerializer.Serialize(state));
        _state = state;
        if (state.IsEmpty) hidingChanged?.Invoke(false);
    }
}

/// <summary>Talks to the HidHide driver through its documented control device.</summary>
[SupportedOSPlatform("windows")]
public sealed unsafe partial class HidHideSession : IHidHideSession
{
    const uint GetApps = 2048, SetApps = 2049, GetDevices = 2050, SetDevices = 2051,
               GetActive = 2052, SetActive = 2053, GetInverse = 2054;
    const int ErrorFileNotFound = 2, ErrorPathNotFound = 3, ErrorAccessDenied = 5;

    readonly SafeFileHandle _handle;

    HidHideSession(SafeFileHandle handle) => _handle = handle;

    /// <summary>Returns null when HidHide is not installed.</summary>
    public static IHidHideSession? Open()
    {
        const uint genericRead = 0x80000000, shareAll = 7, openExisting = 3, attributeNormal = 0x80;
        // Only one program may hold the control device, so wait briefly if another is using it.
        for (int attempt = 0; ; attempt++)
        {
            var handle = CreateFileW(@"\\.\HidHide", genericRead, shareAll, 0, openExisting, attributeNormal, 0);
            if (!handle.IsInvalid) return new HidHideSession(handle);
            int error = Marshal.GetLastPInvokeError();
            handle.Dispose();
            if (error is ErrorFileNotFound or ErrorPathNotFound) return null;
            if (error != ErrorAccessDenied || attempt >= 4)
                throw new Win32Exception(error, error == ErrorAccessDenied
                    ? "HidHide is being used by another program. Close the HidHide Configuration Client."
                    : $"Could not open HidHide (error {error}).");
            Thread.Sleep(50);
        }
    }

    public static bool IsInstalled()
    {
        try { using var s = Open(); return s is not null; }
        catch (Win32Exception) { return true; }
    }

    /// <summary>This program's path in the \Device\HarddiskVolumeN form that HidHide compares against.</summary>
    public static string? CurrentImagePath()
    {
        const uint nativeName = 1;
        var buffer = new char[32768];
        uint size = (uint)buffer.Length;
        fixed (char* p = buffer)
            return QueryFullProcessImageNameW(-1, nativeName, p, ref size) ? new string(p, 0, (int)size) : null;
    }

    public bool ApplicationListInverted => ReadFlag(GetInverse);
    public bool Active { get => ReadFlag(GetActive); set => Control(SetActive, [value ? (byte)1 : (byte)0], null); }
    public IReadOnlyList<string> AllowedApplications { get => ReadList(GetApps); set => WriteList(SetApps, value); }
    public IReadOnlyList<string> HiddenDevices { get => ReadList(GetDevices); set => WriteList(SetDevices, value); }

    bool ReadFlag(uint function)
    {
        var buffer = new byte[1];
        Control(function, null, buffer);
        return buffer[0] != 0;
    }

    IReadOnlyList<string> ReadList(uint function)
    {
        // The first call asks for the size. HidHide's own client treats the answer as characters, not bytes.
        uint characters = Control(function, null, null);
        var buffer = new byte[Math.Max(characters, 2) * 2];
        Control(function, null, buffer);
        return MultiString.Decode(buffer);
    }

    void WriteList(uint function, IReadOnlyList<string> list) => Control(function, MultiString.Encode(list), null);

    uint Control(uint function, byte[]? input, byte[]? output)
    {
        // CTL_CODE(32769, function, METHOD_BUFFERED, FILE_READ_DATA)
        uint code = (32769u << 16) | (1u << 14) | (function << 2);
        if (!DeviceIoControl(_handle, code, input, (uint)(input?.Length ?? 0), output, (uint)(output?.Length ?? 0), out uint returned, 0))
        {
            int error = Marshal.GetLastPInvokeError();
            throw new Win32Exception(error, $"HidHide request {function} failed (error {error}).");
        }
        return returned;
    }

    public void Dispose() => _handle.Dispose();

    [LibraryImport("kernel32.dll", SetLastError = true, StringMarshalling = StringMarshalling.Utf16)]
    private static partial SafeFileHandle CreateFileW(string name, uint access, uint share, nint security, uint disposition, uint flags, nint template);

    [LibraryImport("kernel32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool DeviceIoControl(SafeFileHandle device, uint code, byte[]? input, uint inputSize, byte[]? output, uint outputSize, out uint returned, nint overlapped);

    [LibraryImport("kernel32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool QueryFullProcessImageNameW(nint process, uint flags, char* name, ref uint size);
}

/// <summary>Windows' MULTI_SZ format: null-terminated strings followed by one more null.</summary>
public static class MultiString
{
    public static byte[] Encode(IEnumerable<string> items) =>
        Encoding.Unicode.GetBytes(string.Concat(items.Select(i => i + "\0")) + "\0");

    public static IReadOnlyList<string> Decode(byte[] bytes) =>
        Encoding.Unicode.GetString(bytes).Split('\0').TakeWhile(s => s.Length > 0).ToList();
}
