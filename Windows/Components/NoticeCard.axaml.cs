using Avalonia.Controls;
using RsController.Types;

namespace RsController.Components;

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
        Sign.NameOfIcon = n.Tone switch { Tone.Warning => "triangle-alert", Tone.Error => "circle-alert", Tone.Success => "circle-check", _ => "info" };
        Sign[!Icon.ForegroundProperty] = new Avalonia.Markup.Xaml.MarkupExtensions.DynamicResourceExtension(
            n.Tone == Tone.Error ? "Destructive" : "MutedForeground");
    }
}
