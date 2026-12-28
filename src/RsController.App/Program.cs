using Avalonia;
using RsController.Core;

namespace RsController.App;

static class Program
{
    const string Name = "RsController";

    /// <summary>Signalled by a second launch to bring the running window forward.</summary>
    public static EventWaitHandle? ShowRequest { get; private set; }

    [STAThread]
    public static int Main(string[] args)
    {
        var instance = new SingleInstance(Name);
        if (OperatingSystem.IsWindows() && CrashGuard.TryRun(args, instance)) return 0;

        using var running = instance.TryStart();
        if (OperatingSystem.IsWindows())
        {
            ShowRequest = new EventWaitHandle(false, EventResetMode.AutoReset, Name + ".SingleInstance.Show");
            if (running is null) ShowRequest.Set();
        }
        if (running is null) return 0;
        return BuildAvaloniaApp().StartWithClassicDesktopLifetime(args, Avalonia.Controls.ShutdownMode.OnExplicitShutdown);
    }

    public static AppBuilder BuildAvaloniaApp() => AppBuilder.Configure<App>().UsePlatformDetect();
}
