using System.Text;
using Avalonia.Controls;
using Avalonia.Input.Platform;
using Avalonia.Threading;
using RsController.Core;

namespace RsController.App;

public partial class MainWindow : Window
{
    readonly ControllerEngine _engine;
    readonly Dictionary<string, ControllerCard> _cards = [];
    readonly DispatcherTimer _refresh;
    DateTime _nextHidHideCheck;
    bool _hidHideInstalled, _showingActive;

    public MainWindow(ControllerEngine engine)
    {
        _engine = engine;
        InitializeComponent();

        ShowActive();
        ActiveSwitch.IsCheckedChanged += (_, _) => { if (!_showingActive) _engine.SetActive(ActiveSwitch.IsChecked == true); };
        engine.ActiveChanged += () => Dispatcher.UIThread.Post(ShowActive);

        HideOriginal.IsChecked = engine.HideOriginal;
        HideOriginal.IsCheckedChanged += (_, _) => _engine.SetHideOriginal(HideOriginal.IsChecked == true);
        CopyReport.Click += async (_, _) =>
        {
            if (Clipboard is null) return;
            await Clipboard.SetTextAsync(BuildReport());
            CopyReport.Content = "Copied";
            DispatcherTimer.RunOnce(() => CopyReport.Content = "Copy report", TimeSpan.FromSeconds(2));
        };

        if (OperatingSystem.IsWindows())
        {
            Autostart.IsChecked = WindowsSetup.StartsWithWindows;
            Autostart.IsCheckedChanged += (_, _) =>
            {
                if (OperatingSystem.IsWindows()) WindowsSetup.StartsWithWindows = Autostart.IsChecked == true;
            };
            InstallDriver.Click += (_, _) => { if (OperatingSystem.IsWindows()) WindowsSetup.Install(WindowsSetup.VirtualPad); };
            InstallHidHide.Click += (_, _) => { if (OperatingSystem.IsWindows()) WindowsSetup.Install(WindowsSetup.HidHide); };
        }
        else
        {
            Autostart.IsVisible = HideOriginal.IsVisible = false;
        }

        _refresh = new DispatcherTimer(TimeSpan.FromMilliseconds(33), DispatcherPriority.Background, (_, _) => Refresh());

        // Closing the window keeps the converter running; Quit is in the tray menu.
        Closing += (_, e) =>
        {
            if (e.CloseReason != WindowCloseReason.WindowClosing) return;
            e.Cancel = true;
            Hide();
        };
        Opened += (_, _) => { Refresh(); _refresh.Start(); };
        PropertyChanged += (_, e) =>
        {
            if (e.Property != IsVisibleProperty) return;
            _refresh.IsEnabled = IsVisible;
            if (!IsVisible) foreach (var card in _cards.Values) card.CancelChange();
        };
    }

    /// <summary>The tray menu can change it too.</summary>
    void ShowActive()
    {
        _showingActive = true;
        ActiveSwitch.IsChecked = _engine.Active;
        _showingActive = false;
    }

    void Refresh()
    {
        var s = _engine.Snapshot;
        int converting = s.Controllers.Count(c => c.Status == ControllerStatus.Converting);
        Headline.Text = _engine.Failure is not null ? "Controller input stopped"
            : !s.Active ? "Off"
            : converting switch
            {
                0 => "No controller is being converted",
                1 => "1 controller converted to Xbox",
                _ => $"{converting} controllers converted to Xbox",
            };

        OffText.IsVisible = !s.Active && s.HideProblem is null && _engine.Failure is null;
        EmptyText.Text = s.Active
            ? "Pair it over Bluetooth or plug in the cable. D-Input controllers are converted to Xbox automatically."
            : "Nothing is converted until you switch RS Controller on.";

        DriverText.Text = s.DriverProblem;
        DriverNotice.IsVisible = s.DriverProblem is not null;

        RefreshHideNotice(s, converting);

        PlainText.Text = _engine.Failure is { } failure
            ? $"Restart RS Controller. If it happens again, use Copy report. ({failure.Message})"
            : OperatingSystem.IsWindows() ? null
            : "Preview only: conversion needs Windows. Input is shown here but not sent to games.";
        PlainNotice.IsVisible = PlainText.Text is not null;

        EmptyState.IsVisible = s.Controllers.Count == 0;
        foreach (var gone in _cards.Keys.Except(s.Controllers.Select(c => c.Key)).ToList())
        {
            Cards.Children.Remove(_cards[gone]);
            _cards.Remove(gone);
        }
        foreach (var c in s.Controllers)
        {
            if (!_cards.TryGetValue(c.Key, out var card))
            {
                _cards[c.Key] = card = new ControllerCard(_engine, c.Key);
                Cards.Children.Add(card);
            }
            card.Update(c);
        }
    }

    void RefreshHideNotice(EngineSnapshot s, int converting)
    {
        if (OperatingSystem.IsWindows() && DateTime.UtcNow >= _nextHidHideCheck)
        {
            _nextHidHideCheck = DateTime.UtcNow.AddSeconds(5);
            _hidHideInstalled = HidHideSession.IsInstalled();
        }
        if (s.HideProblem is not null && (!s.Active || HideOriginal.IsChecked != true))
        {
            HideText.Text = $"The original controller is still hidden. Trying again every few seconds. {s.HideProblem}";
            InstallHidHide.IsVisible = false;
            HideNotice.IsVisible = true;
            return;
        }
        bool relevant = OperatingSystem.IsWindows() && converting > 0 && HideOriginal.IsChecked == true;
        HideText.Text = !_hidHideInstalled
            ? "Games may react twice to each press, because they still see the original controller too. HidHide fixes this. Restart the PC after installing it."
            : $"The original controller could not be hidden: {s.HideProblem}";
        InstallHidHide.IsVisible = !_hidHideInstalled;
        HideNotice.IsVisible = relevant && (!_hidHideInstalled || s.HideProblem is not null);
    }

    string BuildReport()
    {
        var s = _engine.Snapshot;
        var b = new StringBuilder();
        b.AppendLine($"RS Controller {typeof(App).Assembly.GetName().Version} on {Environment.OSVersion}");
        b.AppendLine($"Main switch: {(s.Active ? "on" : "off")}");
        b.AppendLine($"Virtual controller driver: {s.DriverProblem ?? "no problem reported"}");
        b.AppendLine($"HidHide: {(_hidHideInstalled ? "installed" : "not installed")}, {s.HideProblem ?? "no problem reported"}");
        if (OperatingSystem.IsWindows()) b.AppendLine($"Crash protection: {CrashGuard.Problem ?? "no problem reported"}");
        if (_engine.Failure is { } f) b.AppendLine($"Failure: {f}");
        foreach (var c in s.Controllers)
        {
            b.AppendLine();
            b.AppendLine($"{c.Name} [{c.VendorId:X4}:{c.ProductId:X4}] {c.Status}, layout {c.Layout}, hidden {c.HiddenFromGames}");
            b.AppendLine($"  {c.Axes} axes, {c.Buttons} buttons, {c.Hats} hats");
            b.AppendLine($"  Path: {c.Path}");
            b.AppendLine($"  Mapping: {c.Mapping}");
        }
        return b.ToString();
    }
}
