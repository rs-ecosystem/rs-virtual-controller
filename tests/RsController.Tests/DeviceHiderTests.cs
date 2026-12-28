using RsController.Core;

namespace RsController.Tests;

public sealed class DeviceHiderTests : IDisposable
{
    sealed class FakeSession : IHidHideSession
    {
        public bool FailWrites;
        List<string> _hidden = [];
        public bool ApplicationListInverted { get; set; }
        public bool Active { get; set; }
        public IReadOnlyList<string> AllowedApplications { get; set; } = [];
        public IReadOnlyList<string> HiddenDevices
        {
            get => _hidden;
            set { if (FailWrites) throw new IOException("busy"); _hidden = [.. value]; }
        }
        public void Dispose() { }
    }

    const string App = @"\Device\HarddiskVolume3\RsController.exe", Pad = @"HID\PAD\1", Other = @"HID\USERS-OWN\1";
    readonly string _state = Path.Combine(Path.GetTempPath(), $"rs-hider-{Guid.NewGuid():N}.json");
    readonly FakeSession _driver = new();

    DeviceHider Create() => new(() => _driver, _state, App);
    public void Dispose() => File.Delete(_state);

    [Fact]
    public void Hiding_allows_this_app_first_and_turns_the_driver_on()
    {
        Assert.True(Create().Hide(Pad));
        Assert.Equal([App], _driver.AllowedApplications);
        Assert.Equal([Pad], _driver.HiddenDevices);
        Assert.True(_driver.Active);
    }

    [Fact]
    public void Restore_removes_only_our_own_changes()
    {
        _driver.HiddenDevices = [Other];
        var hider = Create();
        hider.Hide(Pad); hider.Hide(Other);
        hider.RestoreAll();
        Assert.Equal([Other], _driver.HiddenDevices);
        Assert.False(_driver.Active);
    }

    [Fact]
    public void Driver_stays_on_if_the_user_had_it_on()
    {
        _driver.Active = true;
        var hider = Create();
        hider.Hide(Pad); hider.RestoreAll();
        Assert.True(_driver.Active);
    }

    [Fact]
    public void A_crash_is_cleaned_up_by_the_next_run()
    {
        Create().Hide(Pad);
        Create().RestoreAll();
        Assert.Empty(_driver.HiddenDevices);
        Assert.False(_driver.Active);
    }

    [Fact]
    public void Crash_protection_is_on_exactly_while_something_is_hidden()
    {
        var calls = new List<string>();
        var hider = new DeviceHider(() => _driver, _state, App, hiding => calls.Add($"{hiding}, hidden {_driver.HiddenDevices.Count}"));
        hider.RestoreAll();
        Assert.Empty(calls);
        hider.Hide(Pad);
        Assert.Equal(["True, hidden 0"], calls); // before, so a crash in between is covered
        hider.RestoreAll();
        Assert.Equal(["True, hidden 0", "False, hidden 0"], calls);
    }

    [Fact]
    public void Crash_protection_returns_for_a_controller_left_hidden_earlier()
    {
        Create().Hide(Pad);
        bool? hiding = null;
        new DeviceHider(() => _driver, _state, App, h => hiding = h).Hide(Pad);
        Assert.True(hiding);
    }

    [Fact]
    public void Inverted_list_must_not_contain_this_app()
    {
        _driver.ApplicationListInverted = true;
        _driver.AllowedApplications = [App];
        Create().Hide(Pad);
        Assert.Empty(_driver.AllowedApplications);
    }

    [Fact]
    public void Failure_is_reported_and_missing_driver_is_not_an_error()
    {
        _driver.FailWrites = true;
        var hider = Create();
        Assert.False(hider.Hide(Pad));
        Assert.Equal("busy", hider.LastError);
        var missing = new DeviceHider(() => null, _state + "x", App);
        Assert.False(missing.Hide(Pad));
        Assert.Null(missing.LastError);
    }

    [Fact]
    public void Multi_string_round_trips()
    {
        Assert.Equal(["ab", "c"], MultiString.Decode(MultiString.Encode(["ab", "c"])));
        Assert.Equal(2, MultiString.Encode([]).Length);
        Assert.Empty(MultiString.Decode(MultiString.Encode([])));
    }
}
