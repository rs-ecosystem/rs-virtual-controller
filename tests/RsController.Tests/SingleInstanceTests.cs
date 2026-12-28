using RsController.Core;

namespace RsController.Tests;

public sealed class SingleInstanceTests : IDisposable
{
    sealed class FakeHidHide : IHidHideSession
    {
        public bool ApplicationListInverted => false;
        public bool Active { get; set; }
        public IReadOnlyList<string> AllowedApplications { get; set; } = [];
        public IReadOnlyList<string> HiddenDevices { get; set; } = [];
        public void Dispose() { }
    }

    static readonly TimeSpan Retry = TimeSpan.FromMilliseconds(20);
    readonly string _state = Path.Combine(Path.GetTempPath(), $"rs-instance-{Guid.NewGuid():N}.json");
    readonly SingleInstance _instance = new($"RsTest-{Guid.NewGuid():N}");
    readonly FakeHidHide _driver = new();
    int _busyFor;

    public SingleInstanceTests() => Create().Hide("PAD");
    public void Dispose() => File.Delete(_state);

    DeviceHider Create() => new(() => _busyFor-- > 0 ? throw new IOException("busy") : _driver, _state, "app");
    bool Restore(int patienceMs) => _instance.RestoreAfterCrash(Create, TimeSpan.FromMilliseconds(patienceMs), Retry);

    /// <summary>Ownership belongs to a thread, so "another process" is played by another thread.</summary>
    static T Elsewhere<T>(Func<T> action)
    {
        T result = default!;
        var t = new Thread(() => result = action());
        t.Start(); t.Join();
        return result;
    }

    [Fact]
    public void Only_one_copy_runs()
    {
        using (var first = _instance.TryStart())
        {
            Assert.NotNull(first);
            Assert.True(Elsewhere(() => _instance.TryStart() is null));
        }
        using var next = _instance.TryStart();
        Assert.NotNull(next);
    }

    [Fact]
    public void A_dead_copy_does_not_block_a_new_one()
    {
        Assert.True(Elsewhere(() => _instance.TryStart() is not null)); // thread ends without releasing
        using var next = _instance.TryStart();
        Assert.NotNull(next);
    }

    [Fact]
    public void Clean_up_leaves_a_running_copy_alone()
    {
        using var running = _instance.TryStart();
        Assert.True(Elsewhere(() => Restore(0)));
        Assert.Equal(["PAD"], _driver.HiddenDevices);
    }

    [Fact]
    public void Clean_up_retries_while_the_driver_is_busy()
    {
        _busyFor = 3;
        Assert.True(Restore(5000));
        Assert.Empty(_driver.HiddenDevices);
        Assert.False(_driver.Active);
    }

    [Fact]
    public void Clean_up_reports_when_it_gives_up()
    {
        _busyFor = int.MaxValue;
        Assert.False(Restore(60));
        Assert.Equal(["PAD"], _driver.HiddenDevices);
    }
}
