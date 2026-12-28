using Avalonia.Controls;
using Avalonia.Input.Platform;
using Avalonia.Threading;
using RsController.Components;
using RsController.Types;

namespace RsController;

public partial class MainWindow : Window
{
    readonly Core _core;
    readonly Dictionary<string, ControllerCard> _cards = [];

    public MainWindow(Core core)
    {
        _core = core;
        InitializeComponent();

        ControllersTab.Click += (_, _) => core.Send(new Event.SelectTab(Tab.Controllers));
        SettingsTab.Click += (_, _) => core.Send(new Event.SelectTab(Tab.Settings));
        ActiveSwitch.Click += (_, _) => core.Send(new Event.SetActive(ActiveSwitch.IsChecked == true));
        HideOriginal.Changed += on => core.Send(new Event.SetHideOriginal(on));
        Autostart.Changed += on => core.Send(new Event.SetAutostart(on));
        CopyReport.Click += (_, _) => core.Send(new Event.CopyReport());
        foreach (var (button, appearance) in Themes()) button.Click += (_, _) => core.Send(new Event.SetAppearance(appearance));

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

    void Render()
    {
        if (!IsVisible) return;
        var v = _core.View;
        ControllersTab.IsChecked = ControllersPage.IsVisible = v.Tab == Tab.Controllers;
        SettingsTab.IsChecked = SettingsPage.IsVisible = v.Tab == Tab.Settings;
        if (v.Tab == Tab.Settings) RenderSettings(v);
        else RenderControllers(v);
    }

    void RenderSettings(ViewModel v)
    {
        ControllerSettings.IsVisible = Autostart.IsVisible = AutostartSeparator.IsVisible = v.ShowWindowsOptions;
        HideOriginal.Show(v.HideOriginal);
        Autostart.Show(v.Autostart);
        foreach (var (button, appearance) in Themes()) button.IsChecked = v.Appearance == appearance;
        CopyReport.Content = v.CopyReportLabel;
        VersionText.Text = v.Version;
    }

    void RenderControllers(ViewModel v)
    {
        PageTitle.Text = v.Title;
        PageSubtitle.Text = v.Subtitle;
        PageSubtitle.IsVisible = v.Subtitle.Length > 0;
        ActiveSwitch.IsChecked = v.Active;

        while (Notices.Children.Count > v.Notices.Count) Notices.Children.RemoveAt(Notices.Children.Count - 1);
        while (Notices.Children.Count < v.Notices.Count)
        {
            var card = new NoticeCard();
            card.Acted += action => _core.Send(action == NoticeAction.InstallHidHide ? new Event.InstallHidHide() : new Event.InstallVirtualPad());
            Notices.Children.Add(card);
        }
        for (int i = 0; i < v.Notices.Count; i++) ((NoticeCard)Notices.Children[i]).Show(v.Notices[i]);

        EmptyState.IsVisible = v.EmptyTitle.Length > 0;
        EmptyTitle.Text = v.EmptyTitle;
        EmptyText.Text = v.EmptyText;

        foreach (var gone in _cards.Keys.Except(v.Controllers.Select(c => c.Key)).ToList())
        {
            Cards.Children.Remove(_cards[gone]);
            _cards.Remove(gone);
        }
        foreach (var c in v.Controllers)
        {
            if (!_cards.TryGetValue(c.Key, out var card))
            {
                _cards[c.Key] = card = new ControllerCard(_core, c.Key);
                Cards.Children.Add(card);
            }
            card.Show(c);
        }
    }
}
