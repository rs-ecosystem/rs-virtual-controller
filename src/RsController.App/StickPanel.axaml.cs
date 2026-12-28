using Avalonia.Automation;
using Avalonia.Controls;
using RsController.Core;

namespace RsController.App;

/// <summary>Sensitivity and direction of one stick.</summary>
public partial class StickPanel : UserControl
{
    bool _updating;

    public StickPanel()
    {
        InitializeComponent();
        Sensitivity.Minimum = StickSettings.MinSensitivity * 100;
        Sensitivity.Maximum = StickSettings.MaxSensitivity * 100;
        Sensitivity.ValueChanged += (_, e) =>
        {
            double percent = Math.Round(e.NewValue / 5) * 5;
            SensitivityText.Text = $"{percent:0}%";
            Change(s => s with { Sensitivity = percent / 100 });
        };
        InvertX.IsCheckedChanged += (_, _) => { bool on = InvertX.IsChecked == true; Change(s => s with { InvertX = on }); };
        InvertY.IsCheckedChanged += (_, _) => { bool on = InvertY.IsChecked == true; Change(s => s with { InvertY = on }); };
    }

    /// <summary>Raised with the edit to make to this stick's settings.</summary>
    public event Action<Func<StickSettings, StickSettings>>? Changed;

    public string? Title
    {
        get => TitleText.Text;
        set
        {
            TitleText.Text = value;
            AutomationProperties.SetName(Sensitivity, $"{value} sensitivity");
            AutomationProperties.SetName(InvertX, $"{value}: invert left and right");
            AutomationProperties.SetName(InvertY, $"{value}: invert up and down");
        }
    }

    public void Show(StickSettings s)
    {
        _updating = true;
        if (!Sensitivity.IsPointerOver) Sensitivity.Value = s.Sensitivity * 100;
        SensitivityText.Text = $"{Math.Round(Sensitivity.Value / 5) * 5:0}%";
        InvertX.IsChecked = s.InvertX;
        InvertY.IsChecked = s.InvertY;
        _updating = false;
    }

    void Change(Func<StickSettings, StickSettings> change)
    {
        if (!_updating) Changed?.Invoke(change);
    }
}
