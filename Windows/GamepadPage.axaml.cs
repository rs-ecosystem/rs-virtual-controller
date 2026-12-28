using Avalonia.Automation;
using Avalonia.Controls;
using RsVirtualController.Types;

namespace RsVirtualController;

/// <summary>Everything about the selected gamepad.</summary>
public partial class GamepadPage : UserControl
{
    string _shownDetails = "";

    public GamepadPage(Core core, string key)
    {
        InitializeComponent();
        var l = core.View.Labels;
        ActivateTitle.Text = l.VirtualController;
        AutomationProperties.SetName(ActivateSwitch, l.VirtualController);
        OutputTitle.Text = l.ShowAs;
        Deadzone.Title = l.Deadzone;
        Vibration.Title = l.Vibration;
        Vibration.Detail = l.VibrationDetail;
        CustomizeButton.Content = l.Customize;
        TestButton.Content = l.Test;
        DetailsTitle.Text = l.Details;

        Notices.Core = core;
        ActivateSwitch.Click += (_, _) => core.Send(new Event.Activate(key, ActivateSwitch.IsChecked == true));
        Deadzone.Changed += v => core.Send(new Event.SetDeadzone(key, v));
        Vibration.Changed += on => core.Send(new Event.SetVibration(key, on));
        // Each page has its own pair, so two gamepads can be set differently.
        OutputXbox.GroupName = OutputPlayStation.GroupName = $"output {key}";
        OutputXbox.Click += (_, _) => core.Send(new Event.SetOutput(key, OutputChoice.Xbox));
        OutputPlayStation.Click += (_, _) => core.Send(new Event.SetOutput(key, OutputChoice.PlayStation));
        CustomizeButton.Click += (_, _) => core.Send(new Event.OpenCustomize(key));
        TestButton.Click += (_, _) => core.Send(new Event.OpenTest(key));
    }

    public void Show(GamepadView c)
    {
        NameText.Text = c.Name;
        PlayerText.Text = c.Player;
        PlayerBadge.IsVisible = c.Player.Length > 0;
        AboutText.Text = c.About;
        AboutText.IsVisible = c.About.Length > 0;
        Notices.Show(c.Notices);
        ActivateSwitch.IsChecked = c.Activated;
        ActivateSwitch.IsEnabled = c.CanActivate;
        ActivationText.Text = c.Activation;
        OutputPart.IsVisible = c.CanActivate;
        OutputDetail.Text = c.OutputDetail;
        OutputXbox.IsChecked = c.Output == OutputChoice.Xbox;
        OutputPlayStation.IsChecked = c.Output == OutputChoice.PlayStation;

        Body.IsVisible = c.Mode != DetailMode.Compact;
        Pad.Show(c.Pad, c.Output, null);
        GuessText.Text = c.GuessNotice;
        GuessText.IsVisible = c.GuessNotice.Length > 0;
        Deadzone.Show(c.DeadzonePercent);
        Vibration.Show(c.Vibration);
        ShowDetails(c.Details);
    }

    void ShowDetails(IReadOnlyList<DetailRow> rows)
    {
        DetailsPart.IsVisible = rows.Count > 0;
        // Rebuilt only when it differs, so a value stays selected for copying.
        var shown = string.Join('\n', rows.Select(r => r.Label + r.Value));
        if (shown == _shownDetails) return;
        _shownDetails = shown;
        Details.Children.Clear();
        foreach (var row in rows)
        {
            if (Details.Children.Count > 0) Details.Children.Add(new Border { Classes = { "separator" } });
            var value = new SelectableTextBlock { Text = row.Value, Classes = { "sm", "muted" }, TextAlignment = Avalonia.Media.TextAlignment.Right };
            Grid.SetColumn(value, 1);
            Details.Children.Add(new Grid
            {
                ColumnDefinitions = new("Auto,*"), ColumnSpacing = 16, Margin = new(14, 10),
                Children = { new TextBlock { Text = row.Label, Classes = { "sm" } }, value },
            });
        }
    }
}
