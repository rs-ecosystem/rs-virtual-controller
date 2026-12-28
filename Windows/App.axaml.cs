using System.ComponentModel;
using System.Diagnostics;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.ApplicationLifetimes;
using Avalonia.Markup.Xaml;
using Avalonia.Media;
using Avalonia.Platform;
using Avalonia.Styling;
using Avalonia.Threading;
using RsVirtualController.Types;

namespace RsVirtualController;

public partial class App : Application
{
    Core? _core;
    MainWindow? _window;
    TrayIcon? _tray;
    bool _restarted;
    LanguageChoice? _fontFor;

    public override void Initialize() => AvaloniaXamlLoader.Load(this);

    public override void OnFrameworkInitializationCompleted()
    {
        if (ApplicationLifetime is IClassicDesktopStyleApplicationLifetime desktop)
        {
            _core = new Core(Program.DataFolder);
            _window = new MainWindow(_core);
            CreateTray(desktop);
            _core.Changed += ApplyAppearance;
            // Once by itself. If that did not help, the player decides, so it cannot go in circles.
            if (desktop.Args?.Contains(Program.Relaunched) != true)
                _core.Changed += () =>
                {
                    if (_restarted || !_core.View.Restart) return;
                    _restarted = true;
                    Restart();
                };
            _core.Changed += ApplyFont;
            ApplyAppearance();
            ApplyFont();
            // The window reads often while it is visible; this keeps the tray right while it is not.
            DispatcherTimer.Run(() => { if (!_window.IsVisible) _core.Send(new Event.Tick()); return true; }, TimeSpan.FromSeconds(1));

            // Also runs when Windows signs out or shuts down.
            desktop.Exit += (_, _) =>
            {
                _tray?.Dispose();
                _core.Dispose();
            };
            if (desktop.Args?.Contains("--minimized") != true) ShowWindow();
            Listen(Program.ShowRequest, ShowWindow);
            Listen(Program.QuitRequest, () => desktop.Shutdown());
            // A click in the Dock, or opening the app again, on macOS.
            if (this.TryGetFeature<IActivatableLifetime>() is { } activatable)
                activatable.Activated += (_, e) => { if (e.Kind == ActivationKind.Reopen) ShowWindow(); };
        }
        base.OnFrameworkInitializationCompleted();
    }

    /// <summary>Starts a new copy, which waits until this one has given the gamepads back.</summary>
    public void Restart()
    {
        if (ApplicationLifetime is not IClassicDesktopStyleApplicationLifetime desktop) return;
        if (Environment.ProcessPath is not { } program) return;
        var start = new ProcessStartInfo(program) { UseShellExecute = true };
        start.ArgumentList.Add(Program.Relaunched);
        if (!_window!.IsVisible) start.ArgumentList.Add("--minimized");
        try
        {
            Process.Start(start)?.Dispose();
        }
        catch (Win32Exception)
        {
            return; // this copy goes on, and its notice stays
        }
        desktop.Shutdown();
    }

    /// <summary>
    /// Adds a font for Chinese or Japanese to Geist. The two share characters that they write
    /// differently, so the system cannot choose by itself.
    /// </summary>
    void ApplyFont()
    {
        var language = _core!.View.Language;
        if (language == _fontFor) return;
        _fontFor = language;
        Resources["AppFont"] = new FontFamily("avares://RsVirtualController/Assets/Fonts#Geist" + language switch
        {
            LanguageChoice.Chinese => ", Microsoft YaHei UI, PingFang SC",
            LanguageChoice.Japanese => ", Yu Gothic UI, Meiryo UI, Hiragino Sans",
            _ => "",
        });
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
        var active = new NativeMenuItem { ToggleType = MenuItemToggleType.CheckBox };
        active.Click += (_, _) => _core!.Send(new Event.SetActive(!_core.View.Active));
        var open = new NativeMenuItem();
        open.Click += (_, _) => ShowWindow();
        var quit = new NativeMenuItem();
        quit.Click += (_, _) => desktop.Shutdown();
        _tray = new TrayIcon
        {
            Icon = new WindowIcon(AssetLoader.Open(new Uri(
                $"avares://RsVirtualController/Assets/{(OperatingSystem.IsMacOS() ? "menu-bar.png" : "icon.ico")}"))),
            Menu = new NativeMenu { Items = { active, open, new NativeMenuItemSeparator(), quit } },
            IsVisible = true,
        };
        // The menu bar gives it the right colour, and a click there opens the menu.
        if (OperatingSystem.IsMacOS())
        {
            MacOSProperties.SetIsTemplateIcon(_tray, true);
            TrayIcon.SetIcons(this, [_tray]); // only there it does not show without this
        }
        else _tray.Clicked += (_, _) => ShowWindow();

        void ShowState()
        {
            var view = _core!.View;
            if (active.Header != view.Labels.TrayActive)
                (active.Header, open.Header, quit.Header) = (view.Labels.TrayActive, view.Labels.TrayOpen, view.Labels.TrayQuit);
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

    static void Listen(EventWaitHandle? request, Action action)
    {
        if (request is null) return;
        new Thread(() =>
        {
            while (request.WaitOne()) Dispatcher.UIThread.Post(action);
        }) { IsBackground = true, Name = "Requests from other programs" }.Start();
    }
}
