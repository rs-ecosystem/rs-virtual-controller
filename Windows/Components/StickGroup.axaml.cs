using Avalonia.Controls;
using RsController.Types;

namespace RsController.Components;

/// <summary>Sensitivity and direction of one stick.</summary>
public partial class StickGroup : UserControl
{
    public StickGroup()
    {
        InitializeComponent();
        Sensitivity.Changed += v => SensitivityChanged?.Invoke(v);
        InvertVertical.Changed += on => InvertChanged?.Invoke(StickAxis.Vertical, on);
        InvertHorizontal.Changed += on => InvertChanged?.Invoke(StickAxis.Horizontal, on);
    }

    public event Action<uint>? SensitivityChanged;
    public event Action<StickAxis, bool>? InvertChanged;

    public string? Title { get => TitleText.Text; set => TitleText.Text = value; }

    public void Show(StickView v)
    {
        Sensitivity.Show(v.SensitivityPercent);
        InvertVertical.Show(v.InvertVertical);
        InvertHorizontal.Show(v.InvertHorizontal);
    }
}
