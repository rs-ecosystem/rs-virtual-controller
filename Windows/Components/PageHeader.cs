using Avalonia.Automation;
using Avalonia.Controls;
using Avalonia.Layout;

namespace RsVirtualController.Components;

/// <summary>The title of a page inside a gamepad, with the way back.</summary>
public sealed class PageHeader : UserControl
{
    readonly TextBlock _title = new() { Classes = { "title" } };
    readonly TextBlock _about = new() { Classes = { "sm", "muted" } };
    readonly Button _back = new()
    {
        Classes = { "ghost" }, Width = 36, Padding = new(0), VerticalAlignment = VerticalAlignment.Top,
        Content = new Icon { NameOfIcon = "arrow-left", Width = 20, Height = 20 },
    };

    public PageHeader()
    {
        var words = new StackPanel { Spacing = 2, Children = { _title, _about } };
        Grid.SetColumn(words, 1);
        Content = new Grid { ColumnDefinitions = new("Auto,*"), ColumnSpacing = 8, Margin = new(-8, 0, 0, 0), Children = { _back, words } };
    }

    public void Setup(string title, string back, Action goBack)
    {
        _title.Text = title;
        ToolTip.SetTip(_back, back);
        AutomationProperties.SetName(_back, back);
        _back.Click += (_, _) => goBack();
    }

    public void Show(string about) => _about.Text = about;
}
