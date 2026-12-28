using Avalonia.Automation;
using Avalonia.Controls;

namespace RsVirtualController.Components;

/// <summary>A titled percentage slider in a grouped list.</summary>
public partial class ValueSlider : UserControl
{
    bool _showing;
    uint _value;

    public ValueSlider()
    {
        InitializeComponent();
        Slider.ValueChanged += (_, e) =>
        {
            uint value = (uint)(Math.Round(e.NewValue / Step) * Step);
            if (_showing || value == _value) return;
            _value = value;
            ValueText.Text = $"{value}%";
            Changed?.Invoke(value);
        };
    }

    public event Action<uint>? Changed;

    public string? Title
    {
        get => TitleText.Text;
        set { TitleText.Text = value; AutomationProperties.SetName(Slider, value ?? ""); }
    }
    public double Minimum { get => Slider.Minimum; set => Slider.Minimum = value; }
    public double Maximum { get => Slider.Maximum; set => Slider.Maximum = value; }
    public uint Step { get; set { field = value; Slider.SmallChange = value; Slider.LargeChange = value * 5; } } = 1;

    public void Show(uint value)
    {
        _showing = true;
        _value = value;
        // While it is dragged the thumb may sit between steps; do not pull it away.
        if (Math.Abs(Slider.Value - value) > Step / 2.0) Slider.Value = value;
        ValueText.Text = $"{value}%";
        _showing = false;
    }
}
