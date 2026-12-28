using System.Collections.Concurrent;
using Avalonia.Threading;
using RsVirtualController.Ffi;
using RsVirtualController.Types;

namespace RsVirtualController;

/// <summary>
/// The Rust core as the shell sees it: send events, render <see cref="View"/>. Use from the UI thread.
/// </summary>
public sealed class Core : IDisposable
{
    readonly CoreFfi _ffi;
    /// <summary>Engine effects run one at a time and in order, because they can block.</summary>
    readonly BlockingCollection<(uint Id, byte[] Payload)> _engineWork = [];
    readonly Thread _engineThread;
    bool _disposed;

    public Core(string dataFolder)
    {
        _ffi = new CoreFfi(dataFolder);
        View = ViewModel.BincodeDeserialize(_ffi.View());
        _engineThread = new Thread(RunEngineWork) { IsBackground = true, Name = "Engine effects" };
        _engineThread.Start();
    }

    public ViewModel View { get; private set; }

    /// <summary>Raised after <see cref="View"/> has changed.</summary>
    public event Action? Changed;
    /// <summary>The core wants this text on the clipboard.</summary>
    public event Action<string>? CopyRequested;

    public void Send(Event e)
    {
        if (!_disposed) Process(_ffi.Update(e.BincodeSerialize()));
    }

    void Process(byte[] effects)
    {
        foreach (var request in Requests.BincodeDeserialize(effects).Value)
            switch (request.Effect)
            {
                case Effect.Render:
                    View = ViewModel.BincodeDeserialize(_ffi.View());
                    Changed?.Invoke();
                    break;
                case Effect.Engine engine:
                    _engineWork.Add((request.Id, [.. engine.Value.Payload]));
                    break;
                case Effect.Clipboard clipboard:
                    CopyRequested?.Invoke(clipboard.Value.Text);
                    Resolve(request.Id, []);
                    break;
            }
    }

    void RunEngineWork()
    {
        foreach (var (id, payload) in _engineWork.GetConsumingEnumerable())
        {
            var reply = new EngineReply { Payload = [.. _ffi.HandleEngine(payload)] }.BincodeSerialize();
            Dispatcher.UIThread.Post(() => Resolve(id, reply));
        }
    }

    void Resolve(uint id, byte[] output)
    {
        if (!_disposed) Process(_ffi.Resolve(id, output));
    }

    /// <summary>Gives every controller back to Windows before the app exits.</summary>
    public void Dispose()
    {
        if (_disposed) return;
        _disposed = true;
        _engineWork.CompleteAdding();
        _engineThread.Join(TimeSpan.FromSeconds(5));
        _ffi.Shutdown();
        _ffi.Dispose();
    }
}
