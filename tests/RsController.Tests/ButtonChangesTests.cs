using RsController.Core;

namespace RsController.Tests;

public class ButtonChangesTests
{
    // Axis 4 is an analog L2 that rests at the minimum and also reports button 6. Button 12 is a spare paddle.
    const string Base = "guid,Pad,a:b0,b:b1,x:b2,y:b3,leftshoulder:b4,rightshoulder:b5,lefttrigger:a4,righttrigger:b7," +
                        "back:b8,start:b9,dpup:h0.1,leftx:a0,lefty:a1~,misc1:b12,platform:Windows,";
    static readonly RawState Rest = new([0, 0, 0, 0, short.MinValue], new bool[14], [0]);
    static readonly Dictionary<string, string> None = [];

    static ControlCapture Pressed(int[]? buttons = null, (int, short)? axis = null, byte hat = 0)
    {
        var s = new RawState([.. Rest.Axes], new bool[14], [hat]);
        foreach (int b in buttons ?? []) s.Buttons[b] = true;
        if (axis is var (i, v)) s.Axes[i] = v;
        var capture = new ControlCapture(Rest);
        capture.Update(s);
        Assert.True(capture.Update(Rest));
        return capture;
    }

    static Dictionary<string, string> Assign(Dictionary<string, string> changes, string target, ControlCapture c, out string message) =>
        ButtonChanges.Assign(Base, changes, target, c, out message)!;

    static string[] Fields(Dictionary<string, string> changes) => ButtonChanges.Apply(Base, changes).Split(',');

    [Fact]
    public void No_changes_leave_the_layout_untouched() => Assert.Equal(Base, ButtonChanges.Apply(Base, None));

    [Fact]
    public void Used_control_is_swapped_and_one_reset_undoes_it()
    {
        var c = Assign(None, "a", Pressed([1]), out var message);
        Assert.Equal("A and B are swapped.", message);
        Assert.Equal(["A uses your B", "B uses your A"], ButtonChanges.List(Base, c).Select(x => $"{x.Label} uses {x.Uses}"));
        Assert.Contains("a:b1", Fields(c)); Assert.Contains("b:b0", Fields(c)); Assert.Contains("lefty:a1~", Fields(c));
        Assert.Empty(ButtonChanges.Reset(Base, c, "a"));
        Assert.Empty(ButtonChanges.Reset(Base, c, "b"));
    }

    [Fact]
    public void Swapping_twice_returns_to_the_start()
    {
        var c = Assign(None, "a", Pressed([1]), out _);
        Assert.Empty(Assign(c, "a", Pressed([0]), out _));
    }

    [Fact]
    public void Every_reset_order_of_a_longer_chain_ends_clean()
    {
        var c = Assign(Assign(None, "a", Pressed([1]), out _), "b", Pressed([2]), out _);
        Assert.Equal(3, c.Count);
        foreach (var order in new[] { "abx", "axb", "bax", "bxa", "xab", "xba" })
            Assert.Empty(order.Aggregate(c, (now, t) => ButtonChanges.Reset(Base, now, t.ToString())));
    }

    [Fact]
    public void Trigger_and_button_can_swap_without_losing_the_analog_axis()
    {
        var c = Assign(None, "a", Pressed([6], (4, 32767)), out _);
        Assert.Contains("a:a4", Fields(c)); Assert.Contains("lefttrigger:b0", Fields(c));
        Assert.Empty(ButtonChanges.Reset(Base, c, "lefttrigger"));
    }

    [Fact]
    public void Spare_control_is_taken_from_extras()
    {
        var c = Assign(None, "a", Pressed([12]), out var message);
        Assert.Equal("A now uses extra button 13.", message);
        Assert.Contains("a:b12", Fields(c)); Assert.DoesNotContain("misc1:b12", Fields(c));
        Assert.Single(c);
    }

    [Fact]
    public void Unset_button_takes_the_control_and_resetting_returns_it()
    {
        var c = Assign(None, "guide", Pressed([0]), out var message);
        Assert.Equal("Home now uses your A. A has no button any more.", message);
        Assert.DoesNotContain(Fields(c), f => f.StartsWith("a:"));
        Assert.Empty(ButtonChanges.Reset(Base, c, "guide"));
        Assert.Empty(ButtonChanges.Reset(Base, c, "a"));
    }

    [Fact]
    public void Sticks_are_refused()
    {
        Assert.Null(ButtonChanges.Assign(Base, None, "a", Pressed(axis: (0, 32767)), out var message));
        Assert.Contains("stick", message);
    }

    [Fact]
    public void Dpad_can_be_used_for_a_button()
    {
        var c = Assign(None, "x", Pressed(hat: 1), out _);
        Assert.Contains("x:h0.1", Fields(c)); Assert.Contains("dpup:b2", Fields(c));
    }

    [Fact]
    public void Two_buttons_pressed_together_change_only_one_pair()
    {
        var c = Assign(None, "y", Pressed([0, 1]), out _);
        Assert.Equal(["a", "y"], c.Keys.Order());
    }
}
