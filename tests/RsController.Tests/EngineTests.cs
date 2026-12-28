using System.Runtime.InteropServices;
using RsController.Core;
using SDL;
using static SDL.SDL3;

namespace RsController.Tests;

/// <summary>Runs the real input pipeline against simulated controllers; only the Xbox driver is faked.</summary>
public sealed unsafe class EngineTests : IDisposable
{
    sealed class FakePad(FakeFactory owner) : IVirtualPad
    {
        public XboxReport Last;
        public bool Disposed;
        public int? Slot => null;
        public event Action<byte, byte>? Rumble;
        public void Shake(byte large, byte small) => Rumble?.Invoke(large, small);
        public void Submit(in XboxReport report)
        {
            if (owner.Broken) throw new VirtualPadException("broken", new Exception());
            Last = report;
        }
        public void Dispose() => Disposed = true;
    }

    sealed class FakeFactory : IVirtualPadFactory
    {
        public volatile bool Broken;
        public volatile bool Installed = true;
        public readonly List<FakePad> Pads = [];
        public bool TryConnect(out string? problem) { problem = Installed ? null : "missing"; return Installed; }
        public IVirtualPad Create() { var p = new FakePad(this); lock (Pads) Pads.Add(p); return p; }
        public volatile bool Disconnected;
        public void Dispose() => Disconnected = true;
    }

    sealed class FakeHidHide : IHidHideSession
    {
        public volatile bool Busy;
        public bool ApplicationListInverted => false;
        public bool Active { get; set; }
        public IReadOnlyList<string> AllowedApplications { get; set; } = [];
        public IReadOnlyList<string> HiddenDevices { get; set; } = [];
        public void Dispose() { }
    }

    sealed class SimulatedController : IDisposable
    {
        readonly SDL_JoystickID _id;
        readonly SDL_Joystick* _joystick;

        public SimulatedController(ushort product, int axes, int buttons, SDL_JoystickType type = SDL_JoystickType.SDL_JOYSTICK_TYPE_UNKNOWN)
        {
            var name = Marshal.StringToCoTaskMemUTF8("Simulated Pad");
            var desc = new SDL_VirtualJoystickDesc
            {
                version = (uint)sizeof(SDL_VirtualJoystickDesc), type = (ushort)type, vendor_id = 0x7E57, product_id = product,
                naxes = (ushort)axes, nbuttons = (ushort)buttons, nhats = 1, name = (byte*)name,
            };
            _id = SDL_AttachVirtualJoystick(&desc);
            Marshal.FreeCoTaskMem(name);
            Assert.True(_id != 0, SDL_GetError());
            _joystick = SDL_OpenJoystick(_id);
        }

        public void Button(int i, bool down) => SDL_SetJoystickVirtualButton(_joystick, i, down);
        public void Axis(int i, short v) => SDL_SetJoystickVirtualAxis(_joystick, i, v);
        public void Hat(byte v) => SDL_SetJoystickVirtualHat(_joystick, 0, v);
        public void Dispose() { SDL_CloseJoystick(_joystick); SDL_DetachVirtualJoystick(_id); }
    }

    readonly string _folder = Directory.CreateTempSubdirectory("rs-engine-").FullName;
    readonly FakeFactory _factory = new();
    readonly SettingsStore _store;
    ControllerEngine _engine;

    public EngineTests()
    {
        _store = new SettingsStore(Path.Combine(_folder, "settings.json"));
        _engine = StartEngine();
    }

    ControllerEngine StartEngine(DeviceHider? hider = null)
    {
        var engine = new ControllerEngine(_factory, hider, _store, TimeSpan.FromMilliseconds(700));
        engine.Start().Wait(TimeSpan.FromSeconds(10));
        return engine;
    }

    public void Dispose() { _engine.Dispose(); Directory.Delete(_folder, true); }

    ControllerSnapshot? Current => _engine.Snapshot.Controllers.FirstOrDefault(c => c.VendorId == 0x7E57);

    void Until(Func<bool> condition, string what)
    {
        var deadline = DateTime.UtcNow.AddSeconds(5);
        while (!condition())
        {
            Assert.True(DateTime.UtcNow < deadline, $"Timed out: {what}. Engine failure: {_engine.Failure}");
            Thread.Sleep(5);
        }
    }

    void UntilConverting() => Until(() => Current?.Status == ControllerStatus.Converting, "converting");

    [Fact]
    public void Unknown_pad_is_converted_automatically()
    {
        using var pad = new SimulatedController(1, axes: 4, buttons: 15);
        UntilConverting();
        Assert.Equal(LayoutSource.Guessed, Current!.Layout);
        var output = Assert.Single(_factory.Pads);

        pad.Button(0, true); pad.Hat(1); pad.Axis(1, -32768); pad.Axis(2, 32767); pad.Button(9, true);
        Until(() => output.Last == new XboxReport(XboxButtons.A | XboxButtons.Up, 0, 255, 0, 32767, 32767, 0), $"report, got {output.Last}");
        pad.Button(0, false); pad.Hat(0); pad.Axis(1, 0); pad.Axis(2, 0); pad.Button(9, false);
        Until(() => output.Last == default, "release");
    }

    [Fact]
    public void Dropout_keeps_the_virtual_pad_and_reconnects_to_it()
    {
        var pad = new SimulatedController(2, 4, 12);
        UntilConverting();
        pad.Button(1, true);
        Until(() => _factory.Pads[0].Last.Buttons == XboxButtons.A, "press");
        pad.Dispose();
        Until(() => Current is null, "removal");
        Until(() => _factory.Pads[0].Last == default, "buttons released on dropout");
        Assert.False(_factory.Pads[0].Disposed);

        using (new SimulatedController(2, 4, 12))
        {
            UntilConverting();
            Assert.Single(_factory.Pads);
            Assert.Equal(LayoutSource.Guessed, Current!.Layout);
        }
        Until(() => _factory.Pads[0].Disposed, "unplugged after the grace period");
    }

    [Fact]
    public void Switching_off_unplugs_and_is_remembered()
    {
        using var pad = new SimulatedController(3, 4, 12);
        UntilConverting();
        _engine.SetEnabled(Current!.Key, false);
        Until(() => Current!.Status == ControllerStatus.Off && _factory.Pads[0].Disposed, "off");
        Assert.False(_store.Load().Controllers.Values.Single().Enabled);
        _engine.SetEnabled(Current!.Key, true);
        UntilConverting();
    }

    [Fact]
    public void Main_switch_releases_everything_and_is_remembered()
    {
        using var pad = new SimulatedController(7, 4, 12);
        UntilConverting();
        _engine.StartWizard(Current!.Key);
        _engine.SetActive(false);
        Until(() => !_engine.Snapshot.Active && Current is { Status: ControllerStatus.Paused, Wizard: null }, "off");
        Assert.True(_factory.Pads[0].Disposed);
        Assert.True(_factory.Disconnected);

        pad.Button(1, true);
        Thread.Sleep(500); // longer than the settle time, so a leak would have created a pad
        Assert.Single(_factory.Pads);
        Assert.False(_store.Load().Active);

        _engine.Dispose();
        _engine = StartEngine();
        Until(() => !_engine.Snapshot.Active, "still off after a restart");
        Assert.Single(_factory.Pads);
    }

    [Fact]
    public void Main_switch_can_be_turned_back_on()
    {
        using var pad = new SimulatedController(8, 4, 12);
        for (int i = 0; i < 3; i++)
        {
            UntilConverting();
            Assert.Equal(i + 1, _factory.Pads.Count);
            pad.Button(1, true);
            Until(() => _factory.Pads[i].Last.Buttons == XboxButtons.A, "press");
            pad.Button(1, false);
            _engine.SetActive(false);
            Until(() => Current?.Status == ControllerStatus.Paused && _factory.Pads[i].Disposed, "off");
            _engine.SetActive(true);
        }
        UntilConverting();
        Assert.Equal(LayoutSource.Guessed, Current!.Layout);
    }

    [Fact]
    public void Switching_off_removes_a_pad_kept_for_a_dropout()
    {
        using (new SimulatedController(9, 4, 12)) UntilConverting();
        Until(() => Current is null, "removal");
        Assert.False(_factory.Pads[0].Disposed);
        _engine.SetActive(false);
        Until(() => !_engine.Snapshot.Active, "off");
        Assert.True(_factory.Pads[0].Disposed);
    }

    [Fact]
    public void Switching_off_keeps_trying_until_originals_are_visible_again()
    {
        _engine.Dispose();
        var driver = new FakeHidHide { HiddenDevices = ["PAD"], Active = true, Busy = true };
        var state = Path.Combine(_folder, "hidden.json");
        File.WriteAllText(state, """{"Hidden":["PAD"],"Activated":true}""");
        _engine = StartEngine(new DeviceHider(() => driver.Busy ? throw new IOException("busy") : driver, state, "app"));

        _engine.SetActive(false);
        Until(() => _engine.Snapshot is { Active: false, HideProblem: "busy" }, "problem shown");
        driver.Busy = false;
        Until(() => driver.HiddenDevices.Count == 0 && !driver.Active, "restored");
        Until(() => _engine.Snapshot.HideProblem is null, "problem cleared");
    }

    [Fact]
    public void Wizard_records_a_layout_that_takes_effect_and_persists()
    {
        using var pad = new SimulatedController(4, 4, 12);
        UntilConverting();
        _engine.StartWizard(Current!.Key);
        Until(() => Current!.Wizard?.Step == 1, "wizard");
        pad.Button(7, true); Thread.Sleep(60);
        Assert.Equal(default, _factory.Pads[0].Last); // games must not react while recording
        pad.Button(7, false);
        Until(() => Current!.Wizard?.Step == 2, "step 2");
        for (int i = 2; i <= MappingRecorder.Steps.Count; i++) _engine.SkipWizardStep(Current!.Key);
        Until(() => Current is { Wizard: null, Layout: LayoutSource.Custom }, "finished");

        pad.Button(7, true);
        Until(() => _factory.Pads[0].Last.Buttons == XboxButtons.A, "custom layout");
        pad.Button(7, false);
        Assert.Contains("a:b7", _store.Load().Controllers.Values.Single().Mapping);

        _engine.ResetLayout(Current!.Key);
        Until(() => Current!.Layout == LayoutSource.Guessed, "reset");
        pad.Button(1, true);
        Until(() => _factory.Pads[0].Last.Buttons == XboxButtons.A, "guessed layout again");
    }

    [Fact]
    public void Single_button_change_swaps_persists_and_resets()
    {
        using var pad = new SimulatedController(10, 4, 12); // classic order: b1 is A, b2 is B
        UntilConverting();
        _engine.StartChange(Current!.Key, "a");
        Until(() => Current!.Customize.WaitingFor == "a", "waiting");
        pad.Button(2, true); Thread.Sleep(60);
        Assert.Equal(default, _factory.Pads[0].Last); // games must not see the press that picks the control
        pad.Button(2, false);
        Until(() => Current!.Customize is { WaitingFor: null, Changes.Count: 2 }, "changed");
        Assert.Equal("A and B are swapped.", Current!.Customize.Message);
        Expect(pad, 2, XboxButtons.A);
        Expect(pad, 1, XboxButtons.B);

        _engine.Dispose();
        _factory.Pads.Clear();
        _engine = StartEngine();
        using var again = new SimulatedController(10, 4, 12);
        UntilConverting();
        Expect(again, 2, XboxButtons.A);
        Assert.Equal(LayoutSource.Guessed, Current!.Layout);

        _engine.ResetButton(Current!.Key, "a");
        Until(() => Current!.Customize.Changes.Count == 0, "reset");
        Expect(again, 1, XboxButtons.A);
        Expect(again, 2, XboxButtons.B);
    }

    [Fact]
    public void Moving_a_stick_does_not_change_a_button()
    {
        using var pad = new SimulatedController(11, 4, 12);
        UntilConverting();
        _engine.StartChange(Current!.Key, "a");
        Until(() => Current!.Customize.WaitingFor == "a", "waiting");
        pad.Axis(0, 32767); Thread.Sleep(60); pad.Axis(0, 0);
        Until(() => Current!.Customize.Message is not null, "message");
        Assert.Equal("a", Current!.Customize.WaitingFor);
        Assert.Empty(Current!.Customize.Changes);
        _engine.CancelChange(Current!.Key);
        Until(() => Current!.Customize.WaitingFor is null, "cancelled");
        Expect(pad, 1, XboxButtons.A);
    }

    [Fact]
    public void Stick_settings_reach_the_game_and_reset_together()
    {
        using var pad = new SimulatedController(12, 4, 12);
        UntilConverting();
        _engine.SetStick(Current!.Key, left: false, s => s with { InvertY = true });
        pad.Axis(3, 32767); pad.Axis(1, 32767);
        Until(() => _factory.Pads[0].Last is { RightY: 32767, LeftY: -32767 }, "only the right stick inverted");
        Assert.True(_store.Load().Controllers.Values.Single().RightStick.InvertY);
        _engine.ResetCustomizing(Current!.Key);
        Until(() => _factory.Pads[0].Last is { RightY: -32767, LeftY: -32767 }, "reset");
    }

    void Expect(SimulatedController pad, int button, XboxButtons expected)
    {
        pad.Button(button, true);
        Until(() => _factory.Pads[^1].Last.Buttons == expected, $"button {button} gives {expected}");
        pad.Button(button, false);
        Until(() => _factory.Pads[^1].Last.Buttons == 0, "release");
    }

    [Fact]
    public void Recovers_when_the_driver_appears_later_or_breaks()
    {
        _factory.Installed = false;
        using var pad = new SimulatedController(5, 4, 12);
        Until(() => Current?.Status == ControllerStatus.WaitingForDriver && _engine.Snapshot.DriverProblem == "missing", "waiting");
        _factory.Installed = true;
        UntilConverting();
        _factory.Broken = true;
        pad.Button(1, true);
        Until(() => _engine.Snapshot.DriverProblem == "broken", "failure noticed");
        Assert.True(_factory.Pads[0].Disposed);
        _factory.Broken = false;
        Until(() => _factory.Pads.Count > 1 && _factory.Pads[^1].Last.Buttons == XboxButtons.A, "recovered");
    }

    [Fact]
    public void Wheels_are_left_alone_until_switched_on()
    {
        using var wheel = new SimulatedController(6, 4, 12, SDL_JoystickType.SDL_JOYSTICK_TYPE_WHEEL);
        Until(() => Current?.Status == ControllerStatus.Off, "off by default");
        Assert.Empty(_factory.Pads);
        _engine.SetEnabled(Current!.Key, true);
        UntilConverting();
    }
}
