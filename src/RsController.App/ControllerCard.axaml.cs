using Avalonia.Controls;
using Avalonia.Media;
using RsController.Core;

namespace RsController.App;

public partial class ControllerCard : UserControl
{
    readonly ControllerEngine _engine;
    readonly string _key;
    bool _updating, _customizing;
    IReadOnlyList<ButtonChange> _shownChanges = [];

    public ControllerCard(ControllerEngine engine, string key)
    {
        _engine = engine;
        _key = key;
        InitializeComponent();

        EnabledSwitch.IsCheckedChanged += (_, _) => { if (!_updating) _engine.SetEnabled(_key, EnabledSwitch.IsChecked == true); };
        DeadzoneSlider.ValueChanged += (_, e) =>
        {
            DeadzoneText.Text = $"{e.NewValue:0}%";
            if (!_updating) _engine.SetDeadzone(_key, Math.Round(e.NewValue) / 100);
        };
        WizardButton.Click += (_, _) => _engine.StartWizard(_key);
        ResetButton.Click += (_, _) => _engine.ResetLayout(_key);
        SkipButton.Click += (_, _) => _engine.SkipWizardStep(_key);
        CancelButton.Click += (_, _) => _engine.CancelWizard(_key);

        CustomizeButton.Click += (_, _) => _customizing = true;
        DoneButton.Click += (_, _) => { _customizing = false; CancelChange(); };
        CancelChangeButton.Click += (_, _) => CancelChange();
        ResetCustomizingButton.Click += (_, _) => _engine.ResetCustomizing(_key);
        Pad.ButtonPicked += target => _engine.StartChange(_key, target);
        LeftStick.Changed += change => _engine.SetStick(_key, left: true, change);
        RightStick.Changed += change => _engine.SetStick(_key, left: false, change);

        // A space or Enter keypress must not skip steps while the player is holding the controller.
        foreach (var b in new[] { SkipButton, CancelButton, CancelChangeButton }) b.Focusable = false;
    }

    /// <summary>Stops waiting for a press, so one made later in a game does not change the layout.</summary>
    public void CancelChange() => _engine.CancelChange(_key);

    public void Update(ControllerSnapshot c)
    {
        bool on = c.Status is ControllerStatus.Converting or ControllerStatus.WaitingForDriver;

        NameText.Text = c.Name;
        (StatusText.Text, var dot) = c.Status switch
        {
            ControllerStatus.AlreadyXInput => ($"Already X-Input{Player(c)}. Nothing to convert.", "Good"),
            ControllerStatus.Converting => ($"D-Input, sent to games as an Xbox controller{Player(c)}", "Good"),
            ControllerStatus.WaitingForDriver => ("Waiting for the virtual controller driver", "Warn"),
            ControllerStatus.Off => ("Not converted", "Muted"),
            ControllerStatus.Paused => ("D-Input, used directly by Windows and games", "Muted"),
            _ => ("Reading controller…", "Muted"),
        };
        if (this.TryFindResource(dot, out var brush)) StatusDot.Fill = brush as IBrush;

        bool readable = c.Status is not (ControllerStatus.AlreadyXInput or ControllerStatus.Preparing or ControllerStatus.Paused);
        EnabledSwitch.IsVisible = readable;
        bool wizard = c.Wizard is not null;
        WizardPanel.IsVisible = wizard;
        Live.IsVisible = readable && !wizard;
        GuessNotice.IsVisible = Live.IsVisible && on && c.Layout == LayoutSource.Guessed;
        ResetButton.IsVisible = c.Layout == LayoutSource.Custom;
        Pad.Report = c.Report;
        UpdateCustomize(c.Customize);

        _updating = true;
        EnabledSwitch.IsChecked = on;
        if (!DeadzoneSlider.IsPointerOver) DeadzoneSlider.Value = c.Deadzone * 100;
        _updating = false;

        if (c.Wizard is { } w)
        {
            WizardStep.Text = $"Step {w.Step} of {w.StepCount}";
            WizardPrompt.Text = w.Prompt;
            WizardMessage.Text = w.Message;
            WizardMessage.IsVisible = w.Message is not null;
            WizardProgress.Maximum = w.StepCount;
            WizardProgress.Value = w.Step - 1;
        }
    }

    void UpdateCustomize(CustomizeSnapshot c)
    {
        Tuning.IsVisible = !_customizing;
        CustomizePanel.IsVisible = Pad.Choosing = _customizing;
        if (!_customizing) return;

        Pad.ChosenButton = c.WaitingFor;
        Pad.Changes = c.Changes;
        ChangePrompt.Text = c.WaitingFor is { } target
            ? $"Press the button you want to use for {ButtonChanges.Label(target)}"
            : "Click a button on the picture to change it";
        ChangeMessage.Text = c.Message;
        ChangeMessage.IsVisible = c.Message is not null;
        CancelChangeButton.IsVisible = c.WaitingFor is not null;
        LeftStick.Show(c.Left);
        RightStick.Show(c.Right);
        ResetCustomizingButton.IsEnabled = c.Changes.Count > 0 || c.Left != new StickSettings() || c.Right != new StickSettings();

        if (ReferenceEquals(c.Changes, _shownChanges)) return;
        _shownChanges = c.Changes;
        ChangeList.Children.Clear();
        foreach (var change in c.Changes)
        {
            var reset = new Button { Content = "Reset" };
            Avalonia.Automation.AutomationProperties.SetName(reset, $"Reset {change.Label}");
            reset.Click += (_, _) => _engine.ResetButton(_key, change.Target);
            Grid.SetColumn(reset, 1);
            ChangeList.Children.Add(new Grid
            {
                ColumnDefinitions = new("*,Auto"),
                Children =
                {
                    new TextBlock { Text = $"{change.Label} uses {change.Uses}", VerticalAlignment = Avalonia.Layout.VerticalAlignment.Center },
                    reset,
                },
            });
        }
    }

    static string Player(ControllerSnapshot c) => c.PlayerNumber is int n ? $", player {n}" : "";
}
