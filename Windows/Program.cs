using System.Runtime.InteropServices;
using Avalonia;
using RsController.Ffi;

namespace RsController;

static class Program
{
    /// <summary>Settings and state, shared by every copy of the program.</summary>
    public static readonly string DataFolder =
        Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "RsController");

    /// <summary>Signalled by a second launch to bring the running window forward.</summary>
    public static EventWaitHandle? ShowRequest { get; private set; }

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
        return BuildAvaloniaApp().StartWithClassicDesktopLifetime(args, Avalonia.Controls.ShutdownMode.OnExplicitShutdown);
    }

    public static AppBuilder BuildAvaloniaApp() => AppBuilder.Configure<App>().UsePlatformDetect();
}
