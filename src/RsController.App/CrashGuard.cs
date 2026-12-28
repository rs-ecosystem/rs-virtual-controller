using System.ComponentModel;
using System.Diagnostics;
using System.Runtime.Versioning;
using System.Security;
using Microsoft.Win32;
using RsController.Core;

namespace RsController.App;

/// <summary>
/// Makes hidden controllers visible again when the app cannot do it itself. While something is hidden:
/// a second copy of this program waits for the app to die and then cleans up, and a one-time sign-in
/// entry covers a power cut, when that copy dies too.
/// </summary>
[SupportedOSPlatform("windows")]
static class CrashGuard
{
    const string RunOnceKey = @"Software\Microsoft\Windows\CurrentVersion\RunOnce";
    const string RunOnceValue = "RsControllerRestore";
    const string GuardArgument = "--guard", RestoreArgument = "--restore";

    static Process? _guard;

    /// <summary>Why protection is incomplete, or null. Conversion still works without it.</summary>
    public static string? Problem { get; private set; }

    public static DeviceHider CreateHider(Action<bool> hidingChanged) => new(HidHideSession.Open,
        Path.Combine(SettingsStore.DefaultFolder, "hidden-devices.json"), HidHideSession.CurrentImagePath(), hidingChanged);

    /// <summary>Called by the app just before it hides something and after everything is visible again.</summary>
    public static void Protect(bool hiding)
    {
        Problem = null;
        Try(() => SetRestoreAtSignIn(hiding));
        Try(() =>
        {
            if (!hiding) StopGuard();
            else if (_guard is null or { HasExited: true }) _guard = StartGuard();
        });
    }

    /// <summary>Runs the clean-up instead of the app if that is what the arguments ask for.</summary>
    public static bool TryRun(string[] args, SingleInstance instance)
    {
        if (args is [GuardArgument, var id] && int.TryParse(id, out int processId)) WaitForExit(processId);
        else if (args is not [RestoreArgument]) return false;

        bool restored = instance.RestoreAfterCrash(() => CreateHider(hiding => Try(() => SetRestoreAtSignIn(hiding))),
            TimeSpan.FromMinutes(2), TimeSpan.FromSeconds(1));
        // Windows removes the entry before running it, so an unfinished clean-up has to ask again.
        if (!restored) Try(() => SetRestoreAtSignIn(true));
        return true;
    }

    static Process? StartGuard() => Process.Start(new ProcessStartInfo(Environment.ProcessPath!)
    {
        ArgumentList = { GuardArgument, Environment.ProcessId.ToString() },
        UseShellExecute = false,
        CreateNoWindow = true,
    });

    static void StopGuard()
    {
        if (_guard is { HasExited: false }) _guard.Kill();
        _guard?.Dispose();
        _guard = null;
    }

    static void WaitForExit(int processId)
    {
        try
        {
            using var app = Process.GetProcessById(processId);
            app.WaitForExit();
        }
        catch (ArgumentException) { } // already gone
    }

    static void SetRestoreAtSignIn(bool wanted)
    {
        using var key = Registry.CurrentUser.CreateSubKey(RunOnceKey);
        if (wanted) key.SetValue(RunOnceValue, $"\"{Environment.ProcessPath}\" {RestoreArgument}");
        else key.DeleteValue(RunOnceValue, throwOnMissingValue: false);
    }

    static void Try(Action action)
    {
        try { action(); }
        catch (Exception e) when (e is Win32Exception or IOException or UnauthorizedAccessException or SecurityException or InvalidOperationException)
        {
            Problem = e.Message;
        }
    }
}
