using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.ApplicationLifetimes;
using Avalonia.Markup.Xaml;
using Avalonia.Platform;
using Avalonia.Styling;
using Avalonia.Threading;
using RsController.Types;

namespace RsController;

public partial class App : Application
{
    Core? _core;
    MainWindow? _window;
    TrayIcon? _tray;

    public override void Initialize() => AvaloniaXamlLoader.Load(this);

    public override void OnFrameworkInitializationCompleted()
    {
        if (ApplicationLifetime is IClassicDesktopStyleApplicationLifetime desktop)
        {
            _core = new Core(Program.DataFolder);
            _window = new MainWindow(_core);
            CreateTray(desktop);
            _core.Changed += ApplyAppearance;
            ApplyAppearance();
            // The window reads often while it is visible; this keeps the tray right while it is not.
            DispatcherTimer.Run(() => { if (!_window.IsVisible) _core.Send(new Event.Tick()); return true; }, TimeSpan.FromSeconds(1));

            // Also runs when Windows signs out or shuts down.
            desktop.Exit += (_, _) =>
            {
                _tray?.Dispose();
                _core.Dispose();
            };
            if (desktop.Args?.Contains("--minimized") != true) ShowWindow();
            ListenForSecondLaunch();
        }
        base.OnFrameworkInitializationCompleted();
    }

    void ApplyAppearance() => ApplyAppearance(_core!.View.Appearance);

    public static void ApplyAppearance(Appearance appearance) => Current!.RequestedThemeVariant = appearance switch
    {
        Appearance.Light => ThemeVariant.Light,
        Appearance.Dark => ThemeVariant.Dark,
        _ => ThemeVariant.Default,
    };

    void CreateTray(IClassicDesktopStyleApplicationLifetime desktop)
    {
        var active = new NativeMenuItem("Ubah kontroler jadi Xbox") { ToggleType = MenuItemToggleType.CheckBox };
        active.Click += (_, _) => _core!.Send(new Event.SetActive(!_core.View.Active));
        var open = new NativeMenuItem("Buka Rs Controller");
        open.Click += (_, _) => ShowWindow();
        var quit = new NativeMenuItem("Keluar");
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
            var view = _core!.View;
            if (active.IsChecked != view.Active) active.IsChecked = view.Active;
            if (_tray.ToolTipText != view.TrayText) _tray.ToolTipText = view.TrayText;
        }
        ShowState();
        _core!.Changed += ShowState;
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
