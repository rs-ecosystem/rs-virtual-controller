using Avalonia.Automation;
using Avalonia.Controls;
using Avalonia.Controls.Shapes;
using Avalonia.Layout;
using Avalonia.Markup.Xaml.MarkupExtensions;
using RsController.Types;

namespace RsController;

/// <summary>One connected controller.</summary>
public partial class ControllerCard : UserControl
{
    readonly Core _core;
    readonly string _key;
    string _shownChanges = "";

    public ControllerCard(Core core, string key)
    {
        _core = core;
        _key = key;
        InitializeComponent();

        ConvertSwitch.Click += (_, _) => core.Send(new Event.SetConvert(key, ConvertSwitch.IsChecked == true));
        Deadzone.Changed += v => core.Send(new Event.SetDeadzone(key, v));
        Vibration.Changed += on => core.Send(new Event.SetVibration(key, on));
        CustomizeButton.Click += (_, _) => core.Send(new Event.OpenCustomize(key));
        DoneButton.Click += (_, _) => core.Send(new Event.CloseCustomize(key));
        WizardButton.Click += (_, _) => core.Send(new Event.StartWizard(key));
        SkipButton.Click += (_, _) => core.Send(new Event.SkipWizardStep(key));
        CancelWizardButton.Click += (_, _) => core.Send(new Event.CancelWizard(key));
        AutomaticButton.Click += (_, _) => core.Send(new Event.UseAutomaticLayout(key));
        Pad.ButtonPicked += target => core.Send(new Event.PickButton(key, target));
        CancelPickButton.Click += (_, _) => core.Send(new Event.CancelPick(key));
        ResetAllButton.Click += (_, _) => core.Send(new Event.ResetCustomize(key));
        foreach (var (group, stick) in new[] { (LeftStick, Stick.Left), (RightStick, Stick.Right) })
        {
            group.SensitivityChanged += v => core.Send(new Event.SetSensitivity(key, stick, v));
            group.InvertChanged += (axis, on) => core.Send(new Event.SetInvert(key, stick, axis, on));
        }
    }

    public void Show(ControllerView c)
    {
        NameText.Text = c.Name;
        PlayerText.Text = c.Player;
        PlayerBadge.IsVisible = c.Player.Length > 0;
        StatusText.Text = c.Status;
        StatusDot[!Shape.FillProperty] = new DynamicResourceExtension(c.Tone switch
        {
            Tone.Success => "Success", Tone.Warning => "Warning", Tone.Error => "Destructive", _ => "MutedForeground",
        });
        ConvertSwitch.IsVisible = c.ShowConvertSwitch;
        ConvertSwitch.IsChecked = c.Convert;

        Pad.IsVisible = c.Mode is CardMode.Live or CardMode.Customize;
        Pad.Show(c.Pad, c.Customize);
        LivePanel.IsVisible = c.Mode == CardMode.Live;
        GuessText.Text = c.GuessNotice;
        GuessText.IsVisible = c.GuessNotice.Length > 0;
        Deadzone.Show(c.DeadzonePercent);
        Vibration.Show(c.Vibration);
        AutomaticButton.IsVisible = c.CanUseAutomaticLayout;

        WizardPanel.IsVisible = c.Mode == CardMode.Wizard;
        if (c.Wizard is { } w)
        {
            WizardStep.Text = w.Step;
            WizardPrompt.Text = w.Prompt;
            WizardMessage.Text = w.Message;
            WizardMessage.IsVisible = w.Message.Length > 0;
            WizardProgress.Width = ((Border)WizardProgress.Parent!).Bounds.Width * w.DoneSteps / Math.Max(1, w.TotalSteps);
        }

        CustomizePanel.IsVisible = c.Mode == CardMode.Customize;
        if (c.Customize is { } custom) ShowCustomize(custom);
    }

    void ShowCustomize(CustomizeView c)
    {
        PickPrompt.Text = c.Prompt;
        PickMessage.Text = c.Message;
        PickMessage.IsVisible = c.Message.Length > 0;
        CancelPickButton.IsVisible = c.WaitingFor.Length > 0;
        LeftStick.Show(c.Left);
        RightStick.Show(c.Right);
        ResetAllButton.IsEnabled = c.CanReset;
        ChangesGroup.IsVisible = c.Changes.Count > 0;

        // Rebuilt only when it differs, so a Reset button is not replaced while it is being clicked.
        var changes = string.Join('\n', c.Changes.Select(x => x.Target + x.Text));
        if (changes == _shownChanges) return;
        _shownChanges = changes;
        ChangeRows.Children.Clear();
        foreach (var change in c.Changes)
        {
            if (ChangeRows.Children.Count > 0) ChangeRows.Children.Add(new Border { Classes = { "separator" } });
            var reset = new Button { Content = "Reset", Classes = { "outline", "sm" }, VerticalAlignment = VerticalAlignment.Center };
            AutomationProperties.SetName(reset, $"Reset: {change.Text}");
            reset.Click += (_, _) => _core.Send(new Event.ResetButton(_key, change.Target));
            Grid.SetColumn(reset, 1);
            ChangeRows.Children.Add(new Grid
            {
                ColumnDefinitions = new("*,Auto"),
                Margin = new(14, 8),
                Children = { new TextBlock { Text = change.Text, Classes = { "sm" }, VerticalAlignment = VerticalAlignment.Center }, reset },
            });
        }
    }
}
