using System.ComponentModel;
using Nefarius.ViGEm.Client;
using Nefarius.ViGEm.Client.Exceptions;
using Nefarius.ViGEm.Client.Targets;

namespace RsController.Core;

/// <summary>One virtual Xbox 360 controller that every program on the PC can see.</summary>
public interface IVirtualPad : IDisposable
{
    /// <summary>XInput player slot 0..3, or null until Windows assigns one.</summary>
    int? Slot { get; }
    void Submit(in XboxReport report);
    /// <summary>Raised on a driver thread with the large and small motor strength.</summary>
    event Action<byte, byte>? Rumble;
}

/// <summary>Creates virtual controllers. Swap this out if ViGEmBus is ever replaced.</summary>
public interface IVirtualPadFactory : IDisposable
{
    /// <summary>Connects to the driver. Returns false with a reason when it is missing or broken.</summary>
    bool TryConnect(out string? problem);
    IVirtualPad Create();
}

public sealed class VirtualPadException(string message, Exception inner) : Exception(message, inner);

public sealed class ViGEmPadFactory : IVirtualPadFactory
{
    ViGEmClient? _client;

    public bool TryConnect(out string? problem)
    {
        problem = null;
        if (_client is not null) return true;
        try
        {
            _client = new ViGEmClient();
            return true;
        }
        catch (VigemBusNotFoundException) { problem = "The virtual Xbox controller driver (ViGEmBus) is not installed."; }
        catch (VigemBusVersionMismatchException) { problem = "The installed ViGEmBus driver is too old. Install version 1.22."; }
        catch (VigemBusAccessFailedException) { problem = "ViGEmBus is installed but did not respond. Restart the PC."; }
        catch (Exception e) when (e is DllNotFoundException or Win32Exception or VigemAllocFailedException) { problem = $"ViGEmBus could not be loaded: {e.Message}"; }
        return false;
    }

    public IVirtualPad Create()
    {
        if (_client is null) throw new InvalidOperationException("Not connected.");
        return Guard(() => new Pad(_client.CreateXbox360Controller()));
    }

    /// <summary>Drops the driver connection so the next TryConnect starts fresh.</summary>
    public void Dispose()
    {
        _client?.Dispose();
        _client = null;
    }

    /// <summary>The library reports driver failures through many unrelated exception types.</summary>
    static T Guard<T>(Func<T> action)
    {
        try { return action(); }
        catch (Exception e) when (e is Win32Exception || e.GetType().Namespace == typeof(VigemBusNotFoundException).Namespace)
        {
            throw new VirtualPadException($"The virtual controller stopped working: {e.Message}", e);
        }
    }

    sealed class Pad : IVirtualPad
    {
        readonly IXbox360Controller _controller;
        int _slot = -1;

        public Pad(IXbox360Controller controller)
        {
            _controller = controller;
            _controller.AutoSubmitReport = false;
            _controller.FeedbackReceived += (_, e) =>
            {
                Volatile.Write(ref _slot, e.LedNumber);
                Rumble?.Invoke(e.LargeMotor, e.SmallMotor);
            };
            _controller.Connect();
        }

        public int? Slot => Volatile.Read(ref _slot) is >= 0 and < 4 and var slot ? slot : null;
        public event Action<byte, byte>? Rumble;

        public void Submit(in XboxReport report)
        {
            _controller.SetButtonsFull((ushort)report.Buttons);
            _controller.LeftTrigger = report.LeftTrigger;
            _controller.RightTrigger = report.RightTrigger;
            _controller.LeftThumbX = report.LeftX;
            _controller.LeftThumbY = report.LeftY;
            _controller.RightThumbX = report.RightX;
            _controller.RightThumbY = report.RightY;
            Guard<object?>(() => { _controller.SubmitReport(); return null; });
        }

        public void Dispose()
        {
            // Disconnecting fails if the driver was removed meanwhile, and then there is nothing left to undo.
            try { _controller.Disconnect(); }
            catch (Exception e) when (e is Win32Exception || e.GetType().Namespace == typeof(VigemBusNotFoundException).Namespace) { }
        }
    }
}

/// <summary>Accepts reports without sending them anywhere, so the app can be tried where the driver does not exist.</summary>
public sealed class PreviewPadFactory : IVirtualPadFactory
{
    public bool TryConnect(out string? problem) { problem = null; return true; }
    public IVirtualPad Create() => new Pad();
    public void Dispose() { }

    sealed class Pad : IVirtualPad
    {
        public int? Slot => null;
        public event Action<byte, byte>? Rumble { add { } remove { } }
        public void Submit(in XboxReport report) { }
        public void Dispose() { }
    }
}
