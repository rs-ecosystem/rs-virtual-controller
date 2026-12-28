using Avalonia.Automation;
using Avalonia.Controls;
using Avalonia.Platform.Storage;
using RsVirtualController.Types;

namespace RsVirtualController;

/// <summary>The licence of this app, and whose work it is made with.</summary>
public partial class LicencesPage : UserControl
{
    /// <summary>All licence texts, which the installer and the Mac app put here.</summary>
    static readonly FileInfo Texts = new(Path.Combine(Path.GetDirectoryName(Environment.ProcessPath) ?? "",
        OperatingSystem.IsMacOS() ? "../Resources/Licences.txt" : "Licences.txt"));

    public LicencesPage(Core core, CreditsView credits)
    {
        InitializeComponent();
        var l = core.View.Labels;
        Header.Setup(l.Licences, l.Back, () => core.Send(new Event.SelectTab(Tab.Settings)));
        OwnText.Text = l.LicenceOwn;
        TextsButton.Content = l.LicenceTexts;
        SourceButton.Content = l.SourceCode;
        IncludedTitle.Text = l.CreditsIncluded;
        SeparateTitle.Text = l.CreditsSeparate;
        TrademarksText.Text = l.Trademarks;
        SourceButton.Click += (_, _) => Open(credits.Source);
        TextsButton.Click += async (_, _) =>
        {
            if (!Texts.Exists || TopLevel.GetTopLevel(this) is not { } top || !await top.Launcher.LaunchFileInfoAsync(Texts))
                Open(credits.Notices);
        };
        Fill(Included, credits.Included);
        Fill(Separate, credits.Separate);

        void Fill(StackPanel list, IEnumerable<Credit> all)
        {
            foreach (var credit in all)
            {
                if (list.Children.Count > 0) list.Children.Add(new Border { Classes = { "separator" } });
                var licence = new TextBlock { Text = credit.Licence, Classes = { "sm", "muted" }, VerticalAlignment = Avalonia.Layout.VerticalAlignment.Center };
                var open = new Button { Content = l.Open, Classes = { "ghost", "sm" } };
                AutomationProperties.SetName(open, $"{l.Open}: {credit.Name}");
                ToolTip.SetTip(open, credit.Address);
                open.Click += (_, _) => Open(credit.Address);
                Grid.SetColumn(licence, 1);
                Grid.SetColumn(open, 2);
                list.Children.Add(new Grid
                {
                    ColumnDefinitions = new("*,Auto,Auto"), ColumnSpacing = 12, Margin = new(14, 6, 8, 6),
                    Children = { new TextBlock { Text = credit.Name, Classes = { "sm" }, VerticalAlignment = Avalonia.Layout.VerticalAlignment.Center }, licence, open },
                });
            }
        }
    }

    void Open(string address) => TopLevel.GetTopLevel(this)?.Launcher.LaunchUriAsync(new Uri(address));
}
