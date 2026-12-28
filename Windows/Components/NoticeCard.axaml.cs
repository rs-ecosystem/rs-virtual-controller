using Avalonia.Controls;
using RsVirtualController.Types;

namespace RsVirtualController.Components;

/// <summary>Something the player should know, with at most one thing to do about it.</summary>
public partial class NoticeCard : UserControl
{
    NoticeAction _action;

    public NoticeCard()
    {
        InitializeComponent();
        ActionButton.Click += (_, _) => Acted?.Invoke(_action);
    }

    public event Action<NoticeAction>? Acted;

    public void Show(NoticeView n)
    {
        _action = n.Action;
        TitleText.Text = n.Title;
        BodyText.Text = n.Text;
        ActionButton.Content = n.ActionLabel;
        ActionButton.IsVisible = n.Action != NoticeAction.None;
        Sign.NameOfIcon = Tones.Icon(n.Tone);
        Sign[!Icon.ForegroundProperty] = Tones.Brush(n.Tone);
    }
}
