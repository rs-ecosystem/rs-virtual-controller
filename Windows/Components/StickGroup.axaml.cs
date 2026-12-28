using Avalonia.Controls;
using RsVirtualController.Types;

namespace RsVirtualController.Components;

/// <summary>Sensitivity and direction of one stick.</summary>
public partial class StickGroup : UserControl
{
    public StickGroup(Labels labels)
    {
        InitializeComponent();
        Sensitivity.Title = labels.Sensitivity;
        InvertVertical.Title = labels.InvertVertical;
        InvertHorizontal.Title = labels.InvertHorizontal;
        Sensitivity.Changed += v => SensitivityChanged?.Invoke(v);
        InvertVertical.Changed += on => InvertChanged?.Invoke(StickAxis.Vertical, on);
        InvertHorizontal.Changed += on => InvertChanged?.Invoke(StickAxis.Horizontal, on);
    }

    public event Action<uint>? SensitivityChanged;
    public event Action<StickAxis, bool>? InvertChanged;

    public void Show(StickView v)
    {
        Sensitivity.Show(v.SensitivityPercent);
        InvertVertical.Show(v.InvertVertical);
        InvertHorizontal.Show(v.InvertHorizontal);
    }
}
