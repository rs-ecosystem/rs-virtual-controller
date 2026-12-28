namespace RsController.Core;

/// <summary>
/// Keeps two copies from converting the same controller, and keeps crash clean-up from undoing
/// the work of a copy that has just been started. Both decisions are made under one short lock.
/// </summary>
public sealed class SingleInstance(string name)
{
    static readonly TimeSpan LockPatience = TimeSpan.FromSeconds(10);

    /// <summary>
    /// Returns the ownership to hold for as long as the app runs, or null if another copy is running.
    /// Must be called and disposed on the same thread. Windows releases it if the process dies.
    /// </summary>
    public IDisposable? TryStart()
    {
        // Waits for a clean-up in progress, so this copy starts from a clean state.
        using var gate = Take(name + ".Restore", LockPatience);
        return Take(name + ".SingleInstance", TimeSpan.Zero);
    }

    /// <summary>
    /// Undoes what a dead copy left hidden, retrying while HidHide is busy.
    /// Does nothing if the app is running, because it cleans up by itself when it starts.
    /// </summary>
    /// <returns>False if something is still hidden.</returns>
    public bool RestoreAfterCrash(Func<DeviceHider> createHider, TimeSpan patience, TimeSpan retryEvery)
    {
        var deadline = DateTime.UtcNow + patience;
        while (true)
        {
            using (var gate = Take(name + ".Restore", LockPatience))
            {
                if (gate is not null)
                {
                    using var stopped = Take(name + ".SingleInstance", TimeSpan.Zero);
                    if (stopped is null) return true;
                    // Created here so it reads what the dead copy last wrote. No error means HidHide is gone.
                    var hider = createHider();
                    if (hider.RestoreAll() || hider.LastError is null) return true;
                }
            }
            if (DateTime.UtcNow >= deadline) return false;
            Thread.Sleep(retryEvery);
        }
    }

    static Ownership? Take(string mutexName, TimeSpan patience)
    {
        var mutex = new Mutex(false, mutexName);
        bool taken;
        try { taken = mutex.WaitOne(patience); }
        catch (AbandonedMutexException) { taken = true; } // the previous owner died
        if (taken) return new Ownership(mutex);
        mutex.Dispose();
        return null;
    }

    sealed class Ownership(Mutex mutex) : IDisposable
    {
        public void Dispose() { mutex.ReleaseMutex(); mutex.Dispose(); }
    }
}
