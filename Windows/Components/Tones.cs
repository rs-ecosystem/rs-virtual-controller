using Avalonia.Markup.Xaml.MarkupExtensions;
using RsVirtualController.Types;

namespace RsVirtualController.Components;

/// <summary>The colour and the icon of each tone.</summary>
static class Tones
{
    public static DynamicResourceExtension Brush(Tone tone) => new(tone switch
    {
        Tone.Success => "Success",
        Tone.Info => "Info",
        Tone.Warning => "Caution",
        Tone.Error => "Destructive",
        _ => "MutedForeground",
    });

    public static string Icon(Tone tone) => tone switch
    {
        Tone.Success => "circle-check",
        Tone.Warning => "triangle-alert",
        Tone.Error => "circle-alert",
        _ => "info",
    };
}
