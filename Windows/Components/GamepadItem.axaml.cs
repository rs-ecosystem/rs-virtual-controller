using Avalonia.Automation;
using Avalonia.Controls;
using Avalonia.Controls.Shapes;
using RsVirtualController.Types;

namespace RsVirtualController.Components;

/// <summary>One connected gamepad in the sidebar.</summary>
public partial class GamepadItem : UserControl
{
    string _shownTrouble = "";

    public GamepadItem()
    {
        InitializeComponent();
        Select.Click += (_, _) => Selected?.Invoke();
    }

    public event Action? Selected;

    public void Show(GamepadRow g, Labels labels)
    {
        AutomationProperties.SetName(TroubleButton, labels.ShowProblem);
        Select.IsChecked = g.Selected;
        NameText.Text = g.Name;
        ConnectionText.Text = g.Connection;
        ConnectionText.IsVisible = g.Connection.Length > 0;
        SerialText.Text = g.Serial;
        SerialText.IsVisible = g.Serial.Length > 0;
        ToolTip.SetTip(SerialText, g.Serial);
        StatusText.Text = g.Status;
        Dot[!Shape.FillProperty] = Tones.Brush(g.Tone);
        StatusText[!TextBlock.ForegroundProperty] = Tones.Brush(g.Tone);

        TroubleButton.IsVisible = g.Trouble.Count > 0;
        if (g.Trouble.Count > 0)
        {
            TroubleIcon.NameOfIcon = Tones.Icon(g.Trouble[0].Tone);
            TroubleIcon[!Icon.ForegroundProperty] = Tones.Brush(g.Trouble[0].Tone);
        }
        // Rebuilt only when it differs, so an open explanation stays still.
        var trouble = string.Join('\n', g.Trouble.Select(t => t.Title + t.Text));
        if (trouble == _shownTrouble) return;
        _shownTrouble = trouble;
        TroubleList.Children.Clear();
        foreach (var t in g.Trouble)
        {
            var sign = new Icon { NameOfIcon = Tones.Icon(t.Tone), Margin = new(0, 2, 10, 0), VerticalAlignment = Avalonia.Layout.VerticalAlignment.Top };
            sign[!Icon.ForegroundProperty] = Tones.Brush(t.Tone);
            var words = new StackPanel
            {
                Spacing = 2,
                Children =
                {
                    new TextBlock { Text = t.Title, Classes = { "sm", "medium" } },
                    new TextBlock { Text = t.Text, Classes = { "xs", "muted" } },
                },
            };
            Grid.SetColumn(words, 1);
            TroubleList.Children.Add(new Grid { ColumnDefinitions = new("Auto,*"), Children = { sign, words } });
        }
    }
}
