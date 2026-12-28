using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.ApplicationLifetimes;
using Avalonia.Markup.Xaml;
using Avalonia.Platform;
using Avalonia.Threading;
using RsController.Core;

namespace RsController.App;

public partial class App : Application
{
    ControllerEngine? _engine;
    MainWindow? _window;
    TrayIcon? _tray;

    public override void Initialize() => AvaloniaXamlLoader.Load(this);

    public override void OnFrameworkInitializationCompleted()
    {
        if (ApplicationLifetime is IClassicDesktopStyleApplicationLifetime desktop)
        {
            _engine = CreateEngine();
            _window = new MainWindow(_engine);
            CreateTray(desktop);

            desktop.Exit += (_, _) =>
            {
                _tray?.Dispose();
                _engine.Dispose();
            };

            // A failure is kept in engine.Failure, which the window shows.
            _ = _engine.Start().ContinueWith(t => _ = t.Exception, TaskScheduler.Default);
#if DEBUG
            if (desktop.Args?.Contains("--demo") == true) DemoController.Run(_engine);
#endif
            if (desktop.Args?.Contains("--minimized") != true) ShowWindow();
            ListenForSecondLaunch();
        }
        base.OnFrameworkInitializationCompleted();
    }

    static ControllerEngine CreateEngine()
    {
        var store = new SettingsStore(Path.Combine(SettingsStore.DefaultFolder, "settings.json"));
        if (!OperatingSystem.IsWindows()) return new ControllerEngine(new PreviewPadFactory(), null, store);

        return new ControllerEngine(new ViGEmPadFactory(), CrashGuard.CreateHider(CrashGuard.Protect), store);
    }

    void CreateTray(IClassicDesktopStyleApplicationLifetime desktop)
    {
        var open = new NativeMenuItem("Open RS Controller");
        open.Click += (_, _) => ShowWindow();
        var active = new NativeMenuItem("Convert controllers") { ToggleType = MenuItemToggleType.CheckBox };
        active.Click += (_, _) => _engine!.SetActive(!_engine.Active);
        var quit = new NativeMenuItem("Quit");
        quit.Click += (_, _) => desktop.Shutdown();
        _tray = new TrayIcon
        {
            Icon = new WindowIcon(AssetLoader.Open(new Uri("avares://RsController/Assets/icon.ico"))),
            Menu = new NativeMenu { Items = { active, open, new NativeMenuItemSeparator(), quit } },
            IsVisible = true,
        };
        _tray.Clicked += (_, _) => ShowWindow();

        void ShowState()
        {
            active.IsChecked = _engine!.Active;
            _tray.ToolTipText = _engine.Active ? "RS Controller: on" : "RS Controller: off";
        }
        ShowState();
        _engine!.ActiveChanged += () => Dispatcher.UIThread.Post(ShowState);
    }

    void ShowWindow()
    {
        _window!.Show();
        if (_window.WindowState == WindowState.Minimized) _window.WindowState = WindowState.Normal;
        _window.Activate();
    }

    void ListenForSecondLaunch()
    {
        if (Program.ShowRequest is not { } request) return;
        new Thread(() =>
        {
            while (request.WaitOne()) Dispatcher.UIThread.Post(ShowWindow);
        }) { IsBackground = true, Name = "Second launch" }.Start();
    }
}
