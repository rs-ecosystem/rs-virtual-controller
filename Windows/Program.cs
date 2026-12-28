using System.Runtime.InteropServices;
using Avalonia;
using RsVirtualController.Ffi;

namespace RsVirtualController;

static class Program
{
    /// <summary>Settings and state, shared by every copy of the program.</summary>
    public static readonly string DataFolder =
        Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "RsVirtualController");

    /// <summary>Given to a copy that replaces the one that started it. The core knows it too.</summary>
    public const string Relaunched = "--relaunched";

    // These names are as old as the app and nobody sees them. An older version knows them too, so
    // the two never run at the same time.

    /// <summary>Signalled by a second launch to bring the running window forward.</summary>
    public static EventWaitHandle? ShowRequest { get; private set; }

    /// <summary>Signalled by the installer, which cannot replace a running program.</summary>
    public static EventWaitHandle? QuitRequest { get; private set; }

    [STAThread]
    public static int Main(string[] args)
    {
        // The core links to SDL3 by name, and Windows only finds it here if it is already loaded.
        NativeLibrary.TryLoad(OperatingSystem.IsWindows() ? "SDL3" : "libSDL3.0", typeof(Program).Assembly, null, out _);

        if (OperatingSystem.IsWindows())
            ShowRequest = new EventWaitHandle(false, EventResetMode.AutoReset, "RsController.SingleInstance.Show");
        // Also runs the crash clean-up, which is this same program started with special arguments.
        if (!Shared.Begin(args, DataFolder))
        {
            if (!Shared.IsMaintenance(args)) ShowRequest?.Set();
            return 0;
        }
        // Only the copy that runs has it, so the installer can tell that somebody listens.
        if (OperatingSystem.IsWindows())
            QuitRequest = new EventWaitHandle(false, EventResetMode.AutoReset, "RsController.SingleInstance.Quit");
        return BuildAvaloniaApp().StartWithClassicDesktopLifetime(args, Avalonia.Controls.ShutdownMode.OnExplicitShutdown);
    }

    public static AppBuilder BuildAvaloniaApp() => AppBuilder.Configure<App>().UsePlatformDetect();
}
