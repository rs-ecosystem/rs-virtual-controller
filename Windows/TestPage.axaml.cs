using Avalonia.Controls;
using Avalonia.Markup.Xaml.MarkupExtensions;
using RsVirtualController.Components;
using RsVirtualController.Types;

namespace RsVirtualController;

/// <summary>Everything the gamepad sends. The core leaves out what it does not have.</summary>
public partial class TestPage : UserControl
{
    public TestPage(Core core, string key)
    {
        InitializeComponent();
        var l = core.View.Labels;
        Header.Setup(l.Test, l.Back, () => core.Send(new Event.CloseTest(key)));
        ButtonsSection.Title = l.Buttons;
        ExtrasTitle.Text = l.AdditionalButtons;
        DpadSection.Title = l.Dpad;
        SticksSection.Title = l.Sticks;
        LeftStick.Title = l.LeftStick;
        RightStick.Title = l.RightStick;
        TriggersSection.Title = l.Triggers;
        TouchpadSection.Title = l.Touchpad;
        MotionSection.Title = l.Motion;
        SensorsButton.Content = l.TurnOnSensors;
        RecentreButton.Content = l.Recentre;
        Gyroscope.Title = l.Gyroscope;
        Accelerometer.Title = l.Accelerometer;
        VibrationSection.Title = l.Vibration;
        LightButton.Content = l.VibrateLight;
        StrongButton.Content = l.VibrateStrong;
        BatterySection.Title = l.Battery;
        RateSection.Title = l.ReportRate;
        CalibrationSection.Title = l.Calibration;
        CalibrationText.Text = l.CalibrationText;
        RawSection.Title = l.RawInput;
        RawHint.Text = l.RawHint;
        ResetCalibrationButton.Content = l.Reset;
        foreach (var (button, label, what) in new[]
        {
            (RestButton, l.MeasureRest, MeasureChoice.Rest), (CircleButton, l.MeasureCircle, MeasureChoice.Circle),
            (TriggersButton, l.MeasureTriggers, MeasureChoice.Triggers), (GyroButton, l.MeasureGyro, MeasureChoice.Gyro),
        })
        {
            button.Content = label;
            button.Click += (_, _) => core.Send(new Event.Measure(key, what));
        }
        ResetCalibrationButton.Click += (_, _) => core.Send(new Event.ResetCalibration(key));
        SensorsButton.Click += (_, _) => core.Send(new Event.SetSensors(key, true));
        RecentreButton.Click += (_, _) => core.Send(new Event.Recentre(key));
        LightButton.Click += (_, _) => core.Send(new Event.Vibrate(key, false));
        StrongButton.Click += (_, _) => core.Send(new Event.Vibrate(key, true));

        // Up, down, left and right, as the core lists them.
        foreach (var (column, row) in new[] { (1, 0), (1, 2), (0, 1), (2, 1) })
        {
            var arrow = new Key { Padding = new(0), MinWidth = 36, Height = 36 };
            Grid.SetColumn(arrow, column);
            Grid.SetRow(arrow, row);
            Dpad.Children.Add(arrow);
        }
    }

    public void Show(GamepadView g, TestView t)
    {
        Header.Show(g.About.Length > 0 ? $"{g.Name} · {g.About}" : g.Name);
        NoteCard.IsVisible = t.SensorsNote.Length > 0;
        NoteText.Text = t.SensorsNote;

        Key.ShowAll(Buttons, t.Buttons);
        ExtrasPart.IsVisible = t.Extras.Count > 0;
        Key.ShowAll(Extras, t.Extras);
        DpadSection.IsVisible = t.Dpad.Count == 4;
        if (t.Dpad.Count == 4)
            for (int i = 0; i < 4; i++)
                ((Key)Dpad.Children[i]).Show(new TestButton { Label = "↑↓←→"[i].ToString(), Down = t.Dpad[i].Down });
        LeftStick.Show(t.Left);
        RightStick.Show(t.Right);
        Triggers.Show(t.Triggers);

        TouchpadSection.IsVisible = t.Touchpads.Count > 0;
        while (Touchpads.Children.Count < t.Touchpads.Count * 2)
        {
            Touchpads.Children.Add(new TouchSurface());
            Touchpads.Children.Add(new TextBlock { Classes = { "xs", "muted" } });
        }
        for (int i = 0; i < t.Touchpads.Count; i++)
        {
            ((TouchSurface)Touchpads.Children[i * 2]).Show(t.Touchpads[i].Contacts);
            ((TextBlock)Touchpads.Children[i * 2 + 1]).Text = t.Touchpads[i].Text;
        }

        MotionSection.IsVisible = GyroButton.IsVisible = t.Motion is not null;
        if (t.Motion is { } m)
        {
            SensorsButton.IsVisible = !m.On;
            MotionPart.IsVisible = m.On;
            Tilt.Show(m.Pitch, m.Roll, m.Yaw);
            OrientationText.Text = m.Orientation;
            Gyroscope.Show(m.Gyroscope);
            Accelerometer.Show(m.Accelerometer);
            GyroButton.IsVisible = m.Gyroscope.Count > 0;
        }
        VibrationSection.IsVisible = t.CanVibrate;

        BatterySection.IsVisible = t.Battery is not null;
        if (t.Battery is { } b)
        {
            BatteryBar.Show((int)b.Percent * 10, b.Percent <= 15 ? "Destructive" : "Success");
            BatteryText.Text = b.Text;
            BatteryState.Text = b.State;
        }
        RateText.Text = t.Rate;

        RestButton.IsEnabled = CircleButton.IsEnabled = TriggersButton.IsEnabled = GyroButton.IsEnabled = !t.Measuring;
        ResetCalibrationButton.IsVisible = t.CanResetCalibration && !t.Measuring;
        CalibrationState.Text = t.Calibration;
        CalibrationState.IsVisible = t.Calibration.Length > 0;
        CalibrationState[!TextBlock.ForegroundProperty] = new DynamicResourceExtension(t.CalibrationFailed ? "Destructive" : "Foreground");

        Key.ShowAll(RawButtons, t.RawButtons);
        RawAxes.Show(t.RawAxes);
    }
}
