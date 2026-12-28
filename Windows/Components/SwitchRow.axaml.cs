using Avalonia.Automation;
using Avalonia.Controls;

namespace RsVirtualController.Components;

/// <summary>A titled switch in a grouped list. The core decides what it shows.</summary>
public partial class SwitchRow : UserControl
{
    public SwitchRow()
    {
        InitializeComponent();
        Toggle.Click += (_, _) => Changed?.Invoke(Toggle.IsChecked == true);
    }

    /// <summary>The player wants this value.</summary>
    public event Action<bool>? Changed;

    public string? Title
    {
        get => TitleText.Text;
        set { TitleText.Text = value; AutomationProperties.SetName(Toggle, value ?? ""); }
    }

    public string? Detail
    {
        get => DetailText.Text;
        set { DetailText.Text = value; DetailText.IsVisible = !string.IsNullOrEmpty(value); }
    }

    public void Show(bool on) => Toggle.IsChecked = on;
}
