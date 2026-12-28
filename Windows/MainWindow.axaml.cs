using Avalonia.Controls;
using Avalonia.Input.Platform;
using Avalonia.Threading;
using RsVirtualController.Components;
using RsVirtualController.Types;

namespace RsVirtualController;

public partial class MainWindow : Window
{
    readonly Core _core;
    readonly Dictionary<string, GamepadItem> _gamepads = [];
    LanguageChoice? _shownLanguage;
    /// <summary>What <see cref="Page"/> shows, so it is only replaced by something else.</summary>
    (string Key, DetailMode Page)? _shownPage;
    string _pickingFor = "";

    public MainWindow(Core core)
    {
        _core = core;
        InitializeComponent();

        Notices.Core = core;
        SettingsTab.Click += (_, _) => core.Send(new Event.SelectTab(Tab.Settings));
        Active.Changed += on => core.Send(new Event.SetActive(on));
        HideOriginal.Changed += on => core.Send(new Event.SetHideOriginal(on));
        Helper.Changed += on => core.Send(new Event.SetHelper(on));
        Autostart.Changed += on => core.Send(new Event.SetAutostart(on));
        OpenLicences.Click += (_, _) => core.Send(new Event.SelectTab(Tab.Licences));
        Uninstall.Click += (_, _) => core.Send(new Event.Uninstall());
        CopyReport.Click += (_, _) => core.Send(new Event.CopyReport());
        foreach (var (button, appearance) in Themes()) button.Click += (_, _) => core.Send(new Event.SetAppearance(appearance));

        foreach (var (button, language) in Languages()) button.Click += (_, _) => core.Send(new Event.SetLanguage(language));
        CancelPick.Click += (_, _) => core.Send(new Event.CancelPick(_pickingFor));

        core.CopyRequested += async text =>
        {
            if (Clipboard is { } clipboard) await clipboard.SetTextAsync(text);
            DispatcherTimer.RunOnce(() => core.Send(new Event.CopiedShown()), TimeSpan.FromSeconds(2));
        };
        core.Changed += Render;

        var tick = new DispatcherTimer(TimeSpan.FromMilliseconds(33), DispatcherPriority.Background, (_, _) => core.Send(new Event.Tick()));
        tick.Stop();
        // Closing the window keeps the converter running; Quit is in the tray menu.
        Closing += (_, e) =>
        {
            if (e.CloseReason != WindowCloseReason.WindowClosing) return;
            e.Cancel = true;
            Hide();
        };
        PropertyChanged += (_, e) =>
        {
            if (e.Property != IsVisibleProperty) return;
            tick.IsEnabled = IsVisible;
            if (IsVisible) Render();
            else core.Send(new Event.WindowHidden());
        };
    }

    (RadioButton, Appearance)[] Themes() =>
        [(ThemeSystem, Appearance.System), (ThemeLight, Appearance.Light), (ThemeDark, Appearance.Dark)];

    (RadioButton, LanguageChoice)[] Languages() =>
        [(English, LanguageChoice.English), (Indonesian, LanguageChoice.Indonesian), (Chinese, LanguageChoice.Chinese), (Japanese, LanguageChoice.Japanese)];

    void Render()
    {
        if (!IsVisible) return;
        var v = _core.View;
        if (_shownLanguage != v.Language)
        {
            _shownLanguage = v.Language;
            ShowLabels(v.Labels);
            // Pages take their words when they are made.
            _shownPage = null;
            Licences.Content = null;
        }
        RenderSidebar(v);
        ControllersPage.IsVisible = v.Tab == Tab.Controllers;
        SettingsPage.IsVisible = v.Tab == Tab.Settings;
        Licences.IsVisible = v.Tab == Tab.Licences;
        if (v.Credits is null) Licences.Content = null;
        else Licences.Content ??= new LicencesPage(_core, v.Credits) { MaxWidth = 640 };
        if (v.Tab == Tab.Settings) RenderSettings(v);
        else if (v.Tab == Tab.Controllers) RenderGamepad(v);
    }

    void ShowLabels(Labels l)
    {
        NoGamepads.Text = l.NoGamepads;
        SettingsTabText.Text = SettingsTitle.Text = l.Settings;
        CancelPick.Content = l.Cancel;
        VirtualTitle.Text = l.VirtualController;
        Active.Detail = l.MainSwitchDetail;
        (HideOriginal.Title, HideOriginal.Detail) = (l.HideOriginal, l.HideOriginalDetail);
        (Helper.Title, Helper.Detail) = (l.Replugging, l.RepluggingDetail);
        AppTitle.Text = l.App;
        (Autostart.Title, Autostart.Detail) = (l.Autostart, l.AutostartDetail);
        LanguageTitle.Text = l.Language;
        ThemeTitle.Text = l.Theme;
        (ThemeSystem.Content, ThemeLight.Content, ThemeDark.Content) = (l.ThemeSystem, l.ThemeLight, l.ThemeDark);
        HelpTitle.Text = l.Help;
        (UninstallTitle.Text, UninstallDetail.Text, Uninstall.Content) = (l.UninstallTitle, l.UninstallDetail, l.Uninstall);
        (LicencesTitle.Text, LicencesDetail.Text, OpenLicences.Content) = (l.Licences, l.LicencesDetail, l.Open);
        (ReportTitle.Text, ReportDetail.Text) = (l.Report, l.ReportDetail);
    }

    void RenderSidebar(ViewModel v)
    {
        SettingsTab.IsChecked = v.Tab != Tab.Controllers;
        GamepadsLabel.Text = v.GamepadsTitle;
        NoGamepads.IsVisible = v.Gamepads.Count == 0;
        foreach (var gone in _gamepads.Keys.Except(v.Gamepads.Select(g => g.Key)).ToList())
        {
            Gamepads.Children.Remove(_gamepads[gone]);
            _gamepads.Remove(gone);
        }
        for (int i = 0; i < v.Gamepads.Count; i++)
        {
            var g = v.Gamepads[i];
            if (!_gamepads.TryGetValue(g.Key, out var item))
            {
                _gamepads[g.Key] = item = new GamepadItem();
                item.Selected += () => _core.Send(new Event.SelectGamepad(g.Key));
                Gamepads.Children.Insert(Math.Min(i, Gamepads.Children.Count), item);
            }
            // The settings are open instead of a gamepad.
            if (v.Tab != Tab.Controllers) g.Selected = false;
            item.Show(g, v.Labels);
        }
    }

    void RenderSettings(ViewModel v)
    {
        Helper.IsVisible = HelperSeparator.IsVisible = v.ShowWindowsOptions;
        Active.Show(v.Active);
        HideOriginal.Show(v.HideOriginal);
        Helper.Show(v.HelperReady);
        Autostart.Show(v.Autostart);
        foreach (var (button, appearance) in Themes()) button.IsChecked = v.Appearance == appearance;
        foreach (var (button, language) in Languages()) button.IsChecked = v.Language == language;
        CopyReport.Content = v.CopyReportLabel;
        UninstallGroup.IsVisible = v.CanUninstall;
        VersionText.Text = v.Version;
    }

    void RenderGamepad(ViewModel v)
    {
        Notices.Show(v.Notices);
        EmptyState.IsVisible = v.EmptyTitle.Length > 0;
        EmptyTitle.Text = v.EmptyTitle;
        EmptyText.Text = v.EmptyText;
        ShowPickBar(v.Gamepad);
        if (v.Gamepad is not { } g)
        {
            Page.Content = null;
            _shownPage = null;
            return;
        }
        // The test appears once the gamepad has answered; until then the page before it stays.
        var mode = g.Customize is not null ? DetailMode.Customize : g.Test is not null ? DetailMode.Test : DetailMode.Live;
        // Each gamepad has pages of its own, so a drag or a click never lands on another one.
        if (_shownPage != (g.Key, mode))
        {
            _shownPage = (g.Key, mode);
            Page.Content = mode switch
            {
                DetailMode.Customize => new CustomizePage(_core, g.Key),
                DetailMode.Test => new TestPage(_core, g.Key),
                _ => new GamepadPage(_core, g.Key),
            };
            Scroller.ScrollToHome();
        }
        switch (Page.Content)
        {
            case CustomizePage page: page.Show(g, g.Customize!); break;
            case TestPage page: page.Show(g, g.Test!); break;
            case GamepadPage page: page.Show(g); break;
        }
    }

    void ShowPickBar(GamepadView? g)
    {
        PickBar.IsVisible = g?.Customize is not null;
        if (g?.Customize is not { } c) return;
        _pickingFor = g.Key;
        PickPrompt.Text = c.Prompt;
        PickMessage.Text = c.Message;
        PickMessage.IsVisible = c.Message.Length > 0;
        CancelPick.IsVisible = c.WaitingFor.Length > 0;
    }
}
