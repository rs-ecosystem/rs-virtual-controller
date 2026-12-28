using Avalonia.Controls;
using Avalonia.Layout;
using Avalonia.Markup.Xaml.MarkupExtensions;
using Avalonia.Metadata;
using RsVirtualController.Types;

namespace RsVirtualController.Components;

/// <summary>A titled card.</summary>
public sealed class Section : UserControl
{
    readonly TextBlock _title = new() { Classes = { "sm", "medium" } };
    readonly ContentControl _body = new() { HorizontalContentAlignment = HorizontalAlignment.Stretch };

    public Section() => Content = new Border
    {
        Classes = { "card" }, Padding = new(16),
        Child = new StackPanel { Spacing = 12, Children = { _title, _body } },
    };

    public string? Title { get => _title.Text; set => _title.Text = value; }

    [Content]
    public object? Body { get => _body.Content; set => _body.Content = value; }
}

/// <summary>A button of the gamepad, which lights up while it is held.</summary>
public sealed class Key : Border
{
    readonly TextBlock _label = new()
    {
        Classes = { "xs", "medium" }, TextWrapping = Avalonia.Media.TextWrapping.NoWrap,
        HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center,
    };

    /// <summary>Styled as the border it is.</summary>
    protected override Type StyleKeyOverride => typeof(Border);

    public Key()
    {
        Classes.Add("key");
        Child = _label;
    }

    public void Show(TestButton b)
    {
        _label.Text = b.Label;
        Classes.Set("down", b.Down);
    }

    /// <summary>Shows one key for each button in the panel.</summary>
    public static void ShowAll(Panel panel, IReadOnlyList<TestButton> buttons)
    {
        while (panel.Children.Count > buttons.Count) panel.Children.RemoveAt(panel.Children.Count - 1);
        while (panel.Children.Count < buttons.Count) panel.Children.Add(new Key());
        for (int i = 0; i < buttons.Count; i++) ((Key)panel.Children[i]).Show(buttons[i]);
    }
}

/// <summary>One stick: where it is, in numbers, and its press.</summary>
public sealed class StickTestView : UserControl
{
    readonly TextBlock _title = new() { Classes = { "xs", "medium", "muted" }, HorizontalAlignment = HorizontalAlignment.Center };
    readonly StickDial _dial = new() { HorizontalAlignment = HorizontalAlignment.Center };
    readonly TextBlock _numbers = new() { Classes = { "xs" }, HorizontalAlignment = HorizontalAlignment.Center };
    readonly Key _press = new() { HorizontalAlignment = HorizontalAlignment.Center, MinWidth = 72 };

    public StickTestView() => Content = new StackPanel { Spacing = 8, Children = { _title, _dial, _numbers, _press } };

    public string? Title { set => _title.Text = value; }

    public void Show(StickTest s)
    {
        _dial.Show(s.Spot);
        _numbers.Text = s.Text;
        _press.Show(s.Press);
    }
}

/// <summary>Values as bars with numbers.</summary>
public sealed class AxisList : StackPanel
{
    public AxisList() => Spacing = 10;

    public bool FromMiddle { get; set; }

    public void Show(IReadOnlyList<TestAxis> axes)
    {
        while (Children.Count > axes.Count) Children.RemoveAt(Children.Count - 1);
        while (Children.Count < axes.Count)
        {
            var bar = new LevelBar { FromMiddle = FromMiddle };
            var number = new TextBlock { Classes = { "xs", "muted" }, TextAlignment = Avalonia.Media.TextAlignment.Right };
            Grid.SetColumn(bar, 1);
            Grid.SetColumn(number, 2);
            Children.Add(new Grid
            {
                ColumnDefinitions = new("64,*,48"), ColumnSpacing = 8,
                Children = { new TextBlock { Classes = { "xs" } }, bar, number },
            });
        }
        for (int i = 0; i < axes.Count; i++)
        {
            var row = ((Grid)Children[i]).Children;
            ((TextBlock)row[0]).Text = axes[i].Label;
            ((LevelBar)row[1]).Show(axes[i].Value);
            ((TextBlock)row[2]).Text = axes[i].Text;
        }
    }
}

/// <summary>A motion sensor: its three axes in numbers and over time.</summary>
public sealed class SensorView : UserControl
{
    readonly TextBlock _title = new() { Classes = { "xs", "medium", "muted" } };
    readonly TextBlock[] _numbers = [.. SensorGraph.Colours.Select(colour => new TextBlock
    {
        Classes = { "xs" }, TextWrapping = Avalonia.Media.TextWrapping.NoWrap,
        [!TextBlock.ForegroundProperty] = new DynamicResourceExtension(colour),
    })];
    readonly SensorGraph _graph = new();

    public SensorView()
    {
        var numbers = new Grid { ColumnDefinitions = new("*,*,*") };
        for (int i = 0; i < _numbers.Length; i++)
        {
            Grid.SetColumn(_numbers[i], i);
            numbers.Children.Add(_numbers[i]);
        }
        Content = new StackPanel { Spacing = 6, Children = { _title, numbers, _graph } };
    }

    public string? Title { set => _title.Text = value; }

    public void Show(IReadOnlyList<TestAxis> axes)
    {
        IsVisible = axes.Count > 0;
        if (axes.Count == 0) return;
        for (int i = 0; i < _numbers.Length; i++) _numbers[i].Text = $"{axes[i].Label} {axes[i].Text}";
        _graph.Add(axes);
    }
}
