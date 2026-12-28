using System.ComponentModel;
using System.Diagnostics;
using System.Runtime.Versioning;
using Microsoft.Win32;

namespace RsController.App;

[SupportedOSPlatform("windows")]
static class WindowsSetup
{
    const string RunKey = @"Software\Microsoft\Windows\CurrentVersion\Run";
    const string RunValue = "RsController";

    public sealed record Driver(string WingetId, string DownloadPage);

    public static readonly Driver VirtualPad = new("ViGEm.ViGEmBus", "https://github.com/nefarius/ViGEmBus/releases/tag/v1.22.0");
    public static readonly Driver HidHide = new("Nefarius.HidHide", "https://github.com/nefarius/HidHide/releases/latest");

    /// <summary>
    /// Installs through winget in a visible window, which verifies the download and lets the user
    /// read and accept the terms. Falls back to the official download page.
    /// </summary>
    public static void Install(Driver driver)
    {
        var winget = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
            @"Microsoft\WindowsApps\winget.exe");
        if (File.Exists(winget))
        {
            try
            {
                Process.Start(new ProcessStartInfo("cmd.exe", $"/k winget install --exact --id {driver.WingetId} --source winget") { UseShellExecute = true });
                return;
            }
            catch (Win32Exception) { }
        }
        Process.Start(new ProcessStartInfo(driver.DownloadPage) { UseShellExecute = true });
    }

    public static bool StartsWithWindows
    {
        get
        {
            using var key = Registry.CurrentUser.OpenSubKey(RunKey);
            return key?.GetValue(RunValue) as string == RunCommand;
        }
        set
        {
            using var key = Registry.CurrentUser.CreateSubKey(RunKey);
            if (value) key.SetValue(RunValue, RunCommand);
            else key.DeleteValue(RunValue, throwOnMissingValue: false);
        }
    }

    static string RunCommand => $"\"{Environment.ProcessPath}\" --minimized";
}
