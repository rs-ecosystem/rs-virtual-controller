using Avalonia.Controls;
using RsVirtualController.Types;

namespace RsVirtualController.Components;

/// <summary>Notices below each other. What can be done about one goes straight to the core.</summary>
public sealed class NoticeList : StackPanel
{
    public NoticeList() => Spacing = 12;

    public Core? Core { get; set; }

    public void Show(IReadOnlyList<NoticeView> notices)
    {
        IsVisible = notices.Count > 0;
        while (Children.Count > notices.Count) Children.RemoveAt(Children.Count - 1);
        while (Children.Count < notices.Count)
        {
            var card = new NoticeCard();
            card.Acted += Act;
            Children.Add(card);
        }
        for (int i = 0; i < notices.Count; i++) ((NoticeCard)Children[i]).Show(notices[i]);
    }

    void Act(NoticeAction action)
    {
        if (action == NoticeAction.Restart) (Avalonia.Application.Current as App)?.Restart();
        Event? wish = action switch
        {
            NoticeAction.InstallVirtualPad => new Event.InstallVirtualPad(),
            NoticeAction.InstallHidHide => new Event.InstallHidHide(),
            NoticeAction.InstallHelper => new Event.SetHelper(true),
            NoticeAction.TurnOn => new Event.SetActive(true),
            _ => null,
        };
        if (wish is not null) Core?.Send(wish);
    }
}
