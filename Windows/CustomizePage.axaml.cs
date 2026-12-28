using Avalonia.Controls;
using RsVirtualController.Components;
using RsVirtualController.Types;

namespace RsVirtualController;

/// <summary>What drives each control of the virtual controller, and how the sticks react.</summary>
public partial class CustomizePage : UserControl
{
    readonly Core _core;
    readonly string _key;
    readonly Dictionary<string, MappingRowView> _rows = [];
    readonly StickGroup _left, _right;

    public CustomizePage(Core core, string key)
    {
        _core = core;
        _key = key;
        InitializeComponent();
        var l = core.View.Labels;
        Header.Setup(l.Customize, l.Back, () => core.Send(new Event.CloseCustomize(key)));
        Hint.Text = l.SensitivityHint;
        DoneButton.Content = l.Done;
        ResetAllButton.Content = l.ResetAll;
        DoneButton.Click += (_, _) => core.Send(new Event.CloseCustomize(key));
        ResetAllButton.Click += (_, _) => core.Send(new Event.ResetCustomize(key));
        Pad.ButtonPicked += target => core.Send(new Event.PickButton(key, target));
        _left = NewStick(Stick.Left, l);
        _right = NewStick(Stick.Right, l);
    }

    StickGroup NewStick(Stick stick, Labels l)
    {
        var group = new StickGroup(l);
        group.SensitivityChanged += v => _core.Send(new Event.SetSensitivity(_key, stick, v));
        group.InvertChanged += (axis, on) => _core.Send(new Event.SetInvert(_key, stick, axis, on));
        return group;
    }

    public void Show(GamepadView g, CustomizeView c)
    {
        Header.Show(g.Name);
        GuessText.Text = g.GuessNotice;
        GuessText.IsVisible = g.GuessNotice.Length > 0;
        Pad.Show(g.Pad, g.Output, c);
        if (_rows.Count == 0) Build(c.Groups);
        foreach (var row in c.Groups.SelectMany(x => x.Rows)) _rows[row.Target].Show(row, c.Inputs);
        _left.Show(c.Left);
        _right.Show(c.Right);
        ResetAllButton.IsEnabled = c.CanReset;
    }

    /// <summary>Buttons beside shoulders and D-pad, then a column for each stick.</summary>
    void Build(IReadOnlyList<MappingGroup> groups)
    {
        for (int i = 0; i < groups.Count; i++)
        {
            var rows = new StackPanel { Margin = new(0, 4) };
            foreach (var row in groups[i].Rows)
            {
                var view = new MappingRowView(_core.View.Labels);
                view.Picked += () => _core.Send(new Event.PickButton(_key, row.Target));
                view.ResetWanted += () => _core.Send(new Event.ResetButton(_key, row.Target));
                view.Chosen += binding => _core.Send(new Event.SetBinding(_key, row.Target, binding));
                _rows[row.Target] = view;
                rows.Children.Add(view);
            }
            (i is 0 or 3 ? LeftColumn : RightColumn).Children.Add(new StackPanel
            {
                Spacing = 8,
                Children =
                {
                    new TextBlock { Text = groups[i].Title, Classes = { "xs", "medium", "muted" } },
                    new Border { Classes = { "group" }, Child = rows },
                },
            });
        }
        LeftColumn.Children.Add(_left);
        RightColumn.Children.Add(_right);
    }
}
