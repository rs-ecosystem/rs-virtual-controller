using RsController.Core;

namespace RsController.Tests;

public class XboxReportTests
{
    static XboxReport Convert(XboxButtons b = 0, short lx = 0, short ly = 0, short lt = 0, short rt = 0, double deadzone = 0, StickSettings? left = null) =>
        XboxReport.FromSdl(b, lx, ly, 0, 0, lt, rt, deadzone, left ?? new(), new());

    [Theory]
    [InlineData(-32768, 32767)] // fully up; plain negation would overflow
    [InlineData(32767, -32767)]
    [InlineData(0, 0)]
    public void Stick_up_becomes_positive(short sdl, short expected) => Assert.Equal(expected, Convert(ly: sdl).LeftY);

    [Fact]
    public void Triggers_cover_the_full_byte_range()
    {
        var r = Convert(lt: 32767, rt: 0);
        Assert.Equal((255, 0), (r.LeftTrigger, r.RightTrigger));
        Assert.Equal(0, Convert(lt: -5).LeftTrigger);
    }

    [Fact]
    public void Opposite_dpad_directions_cancel_out() =>
        Assert.Equal(XboxButtons.Left | XboxButtons.A,
            Convert(XboxButtons.Up | XboxButtons.Down | XboxButtons.Left | XboxButtons.A).Buttons);

    [Fact]
    public void Deadzone_removes_drift_but_keeps_full_deflection()
    {
        Assert.Equal(0, Convert(lx: 2000, deadzone: 0.1).LeftX);
        Assert.InRange(Convert(lx: 3600, deadzone: 0.1).LeftX, 1, 1000);
        Assert.Equal(32767, Convert(lx: 32767, deadzone: 0.1).LeftX);
        var corner = Convert(lx: 32767, ly: 32767, deadzone: 0.1);
        Assert.Equal((32767, -32767), (corner.LeftX, corner.LeftY));
    }

    [Fact]
    public void Stick_can_be_inverted_per_direction()
    {
        var r = Convert(lx: short.MinValue, ly: 1000, left: new() { InvertX = true, InvertY = true });
        Assert.Equal((32767, 1000), (r.LeftX, r.LeftY));
        Assert.Equal(-1000, Convert(ly: 1000, left: new() { InvertX = true }).LeftY);
    }

    [Theory]
    [InlineData(0.5, 8192)]  // a half push gives a quarter
    [InlineData(1, 16384)]
    [InlineData(2, 23170)]   // and about 71%
    public void Sensitivity_bends_the_middle_but_not_the_ends(double sensitivity, int half)
    {
        StickSettings s = new() { Sensitivity = sensitivity };
        Assert.InRange(Convert(lx: 16384, left: s).LeftX, half - 2, half + 2);
        Assert.Equal(0, Convert(left: s).LeftX);
        Assert.Equal(32767, Convert(lx: 32767, left: s).LeftX);
    }

    [Theory]
    [InlineData(0.0)]
    [InlineData(-3.0)]
    [InlineData(1000.0)]
    public void Damaged_sensitivity_still_gives_a_working_stick(double sensitivity) =>
        Assert.InRange(Convert(lx: 16384, left: new() { Sensitivity = sensitivity }).LeftX, 8000, 24000);
}

public class FallbackMappingTests
{
    static string[] Create(short[] rest, int buttons) =>
        FallbackMapping.Create("guid", "A, B", rest, buttons, 1, "Windows").Split(',');

    [Fact]
    public void Pads_with_many_buttons_use_the_android_order()
    {
        var m = Create([0, 0, 0, 0], 15);
        Assert.Contains("a:b0", m); Assert.Contains("x:b3", m); Assert.Contains("rightshoulder:b7", m);
        Assert.Contains("righttrigger:b9", m); Assert.Contains("start:b11", m); Assert.Contains("rightstick:b14", m);
    }

    [Fact]
    public void Pads_with_few_buttons_use_the_classic_order()
    {
        var m = Create([0, 0, 0, 0], 12);
        Assert.Contains("a:b1", m); Assert.Contains("x:b0", m); Assert.Contains("lefttrigger:b6", m); Assert.Contains("start:b9", m);
    }

    const short Min = short.MinValue;

    [Theory]
    [InlineData(new short[] { 0, 0, 0, 0 }, 2, 3)]
    [InlineData(new short[] { 0, 0, Min, 0, 0, Min }, 3, 4)]
    [InlineData(new short[] { 0, 0, 0, Min, Min, 0 }, 2, 5)]
    [InlineData(new short[] { 0, 0, 0, 0, 0 }, 3, 4)]
    public void Right_stick_is_found_from_resting_positions(short[] rest, int x, int y)
    {
        var m = Create(rest, 13);
        Assert.Contains($"rightx:a{x}", m); Assert.Contains($"righty:a{y}", m);
    }

    [Fact]
    public void Name_cannot_break_the_format() => Assert.Equal("A  B", Create([0, 0], 8)[1]);
}

public class MappingRecorderTests
{
    static readonly RawState Rest = new([0, 0, short.MinValue, 0], new bool[12], [0]);

    static RawState With(int? button = null, (int, short)? axis = null, byte hat = 0)
    {
        var s = new RawState([.. Rest.Axes], new bool[12], [hat]);
        if (button is int b) s.Buttons[b] = true;
        if (axis is var (i, v)) s.Axes[i] = v;
        return s;
    }

    static void Press(MappingRecorder r, RawState s) { r.Update(s); r.Update(Rest); }

    static MappingRecorder At(string target)
    {
        var r = new MappingRecorder(Rest);
        while (r.CurrentStep!.Target != target) r.Skip();
        return r;
    }

    [Fact]
    public void Capture_happens_on_release()
    {
        var r = new MappingRecorder(Rest);
        r.Update(With(button: 3));
        Assert.Equal(0, r.StepIndex);
        r.Update(Rest);
        Assert.Equal("b3", r.Bindings["a"]);
    }

    [Fact]
    public void Same_button_cannot_be_used_twice()
    {
        var r = new MappingRecorder(Rest);
        Press(r, With(button: 3)); Press(r, With(button: 3));
        Assert.Equal(1, r.StepIndex);
        Assert.NotNull(r.Message);
    }

    [Fact]
    public void Trigger_prefers_analog_axis_over_its_button()
    {
        var r = At("lefttrigger");
        Press(r, With(button: 6, axis: (2, short.MaxValue)));
        Assert.Equal("a2", r.Bindings["lefttrigger"]);
    }

    [Fact]
    public void Shared_trigger_axis_is_split_into_halves()
    {
        var r = At("lefttrigger");
        Press(r, With(axis: (3, 32767))); Press(r, With(axis: (3, -32768)));
        Assert.Equal(("+a3", "-a3"), (r.Bindings["lefttrigger"], r.Bindings["righttrigger"]));
    }

    [Fact]
    public void Reversed_stick_is_inverted()
    {
        var r = At("lefty");
        Press(r, With(axis: (1, -32768)));
        Assert.Equal("a1~", r.Bindings["lefty"]);
    }

    [Fact]
    public void Stick_step_rejects_buttons()
    {
        var r = At("leftx");
        Press(r, With(button: 1));
        Assert.Empty(r.Bindings);
        Assert.NotNull(r.Message);
    }

    [Fact]
    public void Dpad_hat_is_recorded()
    {
        var r = At("dpdown");
        Press(r, With(hat: 4));
        Assert.Equal("h0.4", r.Bindings["dpdown"]);
        Assert.Equal("g,Pad,dpdown:h0.4,platform:Windows,", r.BuildMapping("g", "Pad", "Windows"));
    }

    [Fact]
    public void Small_drift_is_ignored()
    {
        var r = new MappingRecorder(Rest);
        Press(r, With(axis: (0, 6000)));
        Assert.Null(r.Message);
        Assert.Equal(0, r.StepIndex);
    }
}

public class DevicePathTests
{
    [Fact]
    public void Bluetooth_path_keeps_its_inner_guid() => Assert.Equal(
        @"HID\{00001124-0000-1000-8000-00805F9B34FB}_VID&00021949_PID&0402\8&2F3C1B9&0&0000",
        DevicePath.ToInstanceId(@"\\?\HID#{00001124-0000-1000-8000-00805f9b34fb}_VID&00021949_PID&0402#8&2f3c1b9&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}"));

    [Theory]
    [InlineData(null)]
    [InlineData("XInput#0")]
    [InlineData(@"\\?\HID#VID_1")]
    public void Unusable_paths_are_rejected(string? path) => Assert.Null(DevicePath.ToInstanceId(path));

    [Theory]
    [InlineData("XInput#2", true, 2)]
    [InlineData(@"\\?\HID#VID_045E&PID_028E&IG_00#7&1#{x}", true, null)]
    [InlineData(@"\\?\HID#VID_0079&PID_0006#7&1#{x}", false, null)]
    [InlineData(null, false, null)]
    public void XInput_devices_are_recognised(string? path, bool xinput, int? slot)
    {
        Assert.Equal(xinput, DevicePath.IsXInput(path));
        Assert.Equal(slot, DevicePath.XInputSlot(path));
    }
}
