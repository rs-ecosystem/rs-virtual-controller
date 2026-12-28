using Avalonia.Automation;
using Avalonia.Controls;
using Avalonia.Controls.Shapes;
using Avalonia.Layout;
using Avalonia.Markup.Xaml.MarkupExtensions;
using RsVirtualController.Types;

namespace RsVirtualController.Components;

/// <summary>One control of the virtual controller, and the input that drives it.</summary>
public partial class MappingRowView : UserControl
{
    readonly Labels _labels;
    IReadOnlyList<InputChoice> _inputs = [];

    public MappingRowView(Labels labels)
    {
        _labels = labels;
        InitializeComponent();
        PickButton.Click += (_, _) => Picked?.Invoke();
        ResetButton.Click += (_, _) => ResetWanted?.Invoke();
        ListButton.Click += (_, _) => ShowInputs();
        ToolTip.SetTip(ResetButton, labels.Reset);
        ToolTip.SetTip(ListButton, labels.ChooseInput);
    }

    /// <summary>The player wants to press the input.</summary>
    public event Action? Picked;
    public event Action? ResetWanted;
    /// <summary>The player chose an input from the list; empty for none.</summary>
    public event Action<string>? Chosen;

    public void Show(MappingRow row, IReadOnlyList<InputChoice> inputs)
    {
        _inputs = inputs;
        NameText.Text = row.Name;
        InputText.Text = row.Input;
        // Not removed, so the column stays aligned.
        ResetButton.Opacity = row.Changed ? 1 : 0;
        ResetButton.IsHitTestVisible = ResetButton.Focusable = row.Changed;
        PickButton.Classes.Set("outline", !row.Waiting);
        Dot[!Shape.FillProperty] = new DynamicResourceExtension(row.Active ? "Success" : "Border");
        InputText[!TextBlock.ForegroundProperty] = new DynamicResourceExtension(
            row.Waiting ? "PrimaryForeground" : row.HasInput ? "Foreground" : "MutedForeground");
        AutomationProperties.SetName(PickButton, $"{row.FullName}: {row.Input}");
        AutomationProperties.SetName(ResetButton, $"{_labels.Reset}: {row.FullName}");
        AutomationProperties.SetName(ListButton, $"{_labels.ChooseInput}: {row.FullName}");
    }

    void ShowInputs()
    {
        var list = new StackPanel { Width = 200 };
        var flyout = new Flyout
        {
            Placement = PlacementMode.BottomEdgeAlignedRight,
            FlyoutPresenterClasses = { "popover", "list" },
            Content = new ScrollViewer { MaxHeight = 300, Content = list },
        };
        foreach (var input in _inputs.Prepend(new InputChoice { Binding = "", Label = _labels.NotSet }))
        {
            var item = new Button
            {
                Content = new TextBlock { Text = input.Label, Classes = { "sm" } },
                Classes = { "ghost", "sm" },
                HorizontalAlignment = HorizontalAlignment.Stretch,
                HorizontalContentAlignment = HorizontalAlignment.Left,
            };
            item.Click += (_, _) => { flyout.Hide(); Chosen?.Invoke(input.Binding); };
            list.Children.Add(item);
        }
        flyout.ShowAt(ListButton);
    }
}
