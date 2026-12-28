using System.Collections.Concurrent;
using System.Diagnostics;
using System.Reflection;
using SDL;
using static SDL.SDL3;

namespace RsController.Core;

public enum LayoutSource
{
    /// <summary>From the community database.</summary>
    Known,
    /// <summary>Recorded by the player.</summary>
    Custom,
    /// <summary>Guessed from the shape of the device; worth checking.</summary>
    Guessed,
}

public enum ControllerStatus
{
    Preparing, Converting, AlreadyXInput, WaitingForDriver,
    /// <summary>Switched off for this controller only.</summary>
    Off,
    /// <summary>The main switch is off.</summary>
    Paused,
}

public sealed record WizardSnapshot(int Step, int StepCount, string Prompt, string? Message);

/// <param name="WaitingFor">The Xbox button that takes the next control pressed, or null.</param>
public sealed record CustomizeSnapshot(string? WaitingFor, string? Message, IReadOnlyList<ButtonChange> Changes, StickSettings Left, StickSettings Right);

public sealed record ControllerSnapshot(
    string Key, string Name, ushort VendorId, ushort ProductId,
    ControllerStatus Status, LayoutSource Layout, int? PlayerNumber,
    bool HiddenFromGames, double Deadzone, XboxReport Report, WizardSnapshot? Wizard, CustomizeSnapshot Customize,
    int Axes, int Buttons, int Hats, string? Path, string? Mapping);

/// <param name="HideProblem">Why the original controller could not be hidden, or shown again.</param>
public sealed record EngineSnapshot(IReadOnlyList<ControllerSnapshot> Controllers, bool Active, string? DriverProblem, string? HideProblem)
{
    public static readonly EngineSnapshot Empty = new([], true, null, null);
}

/// <summary>
/// Watches for controllers and mirrors each non-XInput one to a virtual Xbox controller.
/// All device work happens on one background thread; the public members are safe from any thread.
/// </summary>
public sealed unsafe class ControllerEngine : IDisposable
{
    /// <summary>Resting axis values are only trustworthy once the controller has sent a few reports.</summary>
    static readonly TimeSpan SettleTime = TimeSpan.FromMilliseconds(300);
    static readonly TimeSpan DriverRetry = TimeSpan.FromSeconds(3);
    static readonly TimeSpan DeviceRetry = TimeSpan.FromSeconds(2);
    /// <summary>Games receive nothing while a button is being changed, so that must not last if the player walks away.</summary>
    static readonly TimeSpan ChangePatience = TimeSpan.FromSeconds(10);
    static readonly TimeSpan PublishInterval = TimeSpan.FromMilliseconds(15);
    static readonly TimeSpan RumbleRefresh = TimeSpan.FromSeconds(1);

    readonly IVirtualPadFactory _pads;
    readonly DeviceHider? _hider;
    readonly SettingsStore _store;
    readonly TimeSpan _reconnectGrace;
    readonly ConcurrentQueue<Action> _commands = new();
    readonly Dictionary<SDL_JoystickID, Device> _devices = [];
    readonly Dictionary<string, (IVirtualPad Pad, TimeSpan Expires)> _parked = [];
    /// <summary>What SDL knew about each model before this app changed anything; empty if nothing.</summary>
    readonly Dictionary<string, string> _builtInMappings = [];
    readonly Stopwatch _clock = Stopwatch.StartNew();
    readonly Thread _thread;
    readonly TaskCompletionSource _started = new(TaskCreationOptions.RunContinuationsAsynchronously);

    volatile bool _stopping;
    volatile EngineSnapshot _snapshot = EngineSnapshot.Empty;
    AppSettings _settings;
    string? _driverProblem;
    bool _driverReady;
    TimeSpan _nextDriverAttempt, _nextPublish, _nextRestore;
    bool _restoreFailed;
    string _platform = "";

    /// <param name="hider">Null where hiding the original controller is not supported.</param>
    /// <param name="reconnectGrace">How long the virtual controller stays plugged in after a dropout.</param>
    public ControllerEngine(IVirtualPadFactory pads, DeviceHider? hider, SettingsStore store, TimeSpan? reconnectGrace = null)
    {
        _pads = pads;
        _hider = hider;
        _store = store;
        _reconnectGrace = reconnectGrace ?? TimeSpan.FromSeconds(30);
        _settings = store.Load();
        _thread = new Thread(Run) { Name = "Controllers", IsBackground = true, Priority = ThreadPriority.AboveNormal };
    }

    public EngineSnapshot Snapshot => _snapshot;
    public bool HideOriginal => _settings.HideOriginal;
    public bool Active => _settings.Active;

    /// <summary>Raised on the engine thread when the main switch changes.</summary>
    public event Action? ActiveChanged;

    /// <summary>Set if the engine thread died; the app should show it rather than look idle.</summary>
    public Exception? Failure { get; private set; }

    /// <summary>Completes once controllers are being watched.</summary>
    public Task Start()
    {
        _thread.Start();
        return _started.Task;
    }

    /// <summary>The main switch. Off removes every virtual controller and gives the originals back to Windows.</summary>
    public void SetActive(bool active) => _commands.Enqueue(() =>
    {
        if (active == _settings.Active) return;
        SaveSettings(_settings with { Active = active });
        if (!active) ReleaseEverything();
        ActiveChanged?.Invoke();
    });

    public void SetEnabled(string key, bool enabled) => ForDevice(key, d =>
    {
        UpdateSettings(d, s => s with { Enabled = enabled });
        if (!enabled) StopConverting(d);
    });

    public void SetDeadzone(string key, double deadzone) => ForDevice(key, d =>
        UpdateSettings(d, s => s with { Deadzone = Math.Clamp(deadzone, 0, 0.5) }));

    public void SetHideOriginal(bool hide) => _commands.Enqueue(() =>
    {
        SaveSettings(_settings with { HideOriginal = hide });
        _nextRestore = default;
    });

    public void SetStick(string key, bool left, Func<StickSettings, StickSettings> change) => ForDevice(key, d =>
        UpdateSettings(d, s => left ? s with { LeftStick = change(s.LeftStick) } : s with { RightStick = change(s.RightStick) }));

    /// <summary>The next control pressed becomes this Xbox button. Games receive nothing until then.</summary>
    public void StartChange(string key, string target) => ForDevice(key, d =>
    {
        if (!ButtonChanges.IsButton(target) || d.Wizard is not null) return;
        d.Change = (target, new ControlCapture(d.ReadRaw()), _clock.Elapsed + ChangePatience);
        d.ChangeMessage = null;
    });

    public void CancelChange(string key) => ForDevice(key, d => { d.Change = null; d.ChangeMessage = null; });

    public void ResetButton(string key, string target) => ForDevice(key, d =>
    {
        if (ButtonChanges.IsButton(target)) SetChanges(d, ButtonChanges.Reset(d.BaseMapping, SettingsFor(d).Buttons, target), null);
    });

    /// <summary>Undoes every button change and stick setting, but keeps a recorded layout.</summary>
    public void ResetCustomizing(string key) => ForDevice(key, d =>
    {
        UpdateSettings(d, s => s with { LeftStick = new(), RightStick = new() });
        SetChanges(d, [], null);
    });

    public void StartWizard(string key) => ForDevice(key, d => { d.Change = null; d.Wizard = new MappingRecorder(d.ReadRaw()); });
    public void SkipWizardStep(string key) => ForDevice(key, d => { d.Wizard?.Skip(); FinishWizardIfComplete(d); });
    public void CancelWizard(string key) => ForDevice(key, d => d.Wizard = null);

    /// <summary>Forgets a recorded layout and goes back to the automatic one.</summary>
    public void ResetLayout(string key) => ForDevice(key, d =>
    {
        UpdateSettings(d, s => s with { Mapping = null, Buttons = [] });
        d.Wizard = null;
        d.Change = null;
        d.ChangeMessage = null;
        ApplyLayout(d);
    });

    public void Dispose()
    {
        _stopping = true;
        if (_thread.IsAlive && Thread.CurrentThread != _thread) _thread.Join(TimeSpan.FromSeconds(5));
    }

    void ForDevice(string key, Action<Device> action) => _commands.Enqueue(() =>
    {
        if (_devices.Values.FirstOrDefault(d => d.Key == key) is { Gamepad: not null } device) action(device);
    });

    void Run()
    {
        try
        {
            // Undo anything a crash left hidden, and keep our own access, before opening any controller.
            _hider?.RestoreAll();
            _hider?.AllowThisApp();
            StartSdl();
            _started.TrySetResult();
            while (!_stopping) Tick();
        }
        catch (Exception e)
        {
            Failure = e;
            _started.TrySetException(e);
        }
        finally
        {
            foreach (var d in _devices.Values) { d.Virtual?.Dispose(); d.Close(); }
            foreach (var p in _parked.Values) p.Pad.Dispose();
            _hider?.RestoreAll();
            _pads.Dispose();
            SDL_Quit();
        }
    }

    void StartSdl()
    {
        // Games are in the foreground while this app works, so background input is essential.
        Hint("SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS", "1");
        Hint("SDL_JOYSTICK_THREAD", "1");
        // These backends hide the device path, which is needed to tell XInput devices apart and to hide originals.
        Hint("SDL_JOYSTICK_WGI", "0");
        Hint("SDL_JOYSTICK_GAMEINPUT", "0");
        Hint("SDL_JOYSTICK_RAWINPUT", "0");
        Hint("SDL_NO_SIGNAL_HANDLERS", "1");

        SDL_SetMainReady();
        if (!SDL_Init(SDL_InitFlags.SDL_INIT_GAMEPAD))
            throw new InvalidOperationException($"Could not start controller input: {SDL_GetError()}");
        _platform = SDL_GetPlatform() ?? "";
        LoadDatabase();
    }

    static void Hint(string name, string value) => SDL_SetHint(name, value);

    void LoadDatabase()
    {
        using var stream = Assembly.GetExecutingAssembly().GetManifestResourceStream("gamecontrollerdb.txt")!;
        using var reader = new StreamReader(stream);
        while (reader.ReadLine() is { } line)
            if (!line.StartsWith('#') && line.Contains($"platform:{_platform},"))
                SDL_AddGamepadMapping(line);
    }

    void Tick()
    {
        // Sleeps until something happens; the timeout keeps timers and commands moving.
        SDL_Event e;
        if (SDL_WaitEventTimeout(&e, 10))
        {
            do
            {
                if (e.Type == SDL_EventType.SDL_EVENT_JOYSTICK_ADDED) Add(e.jdevice.which);
                else if (e.Type == SDL_EventType.SDL_EVENT_JOYSTICK_REMOVED) Remove(e.jdevice.which);
            } while (SDL_PollEvent(&e));
        }

        while (_commands.TryDequeue(out var command)) command();

        if (_settings.Active)
            foreach (var d in _devices.Values) Process(d);
        RestoreIfNeeded();
        ExpireParked();
        Publish();
    }

    void Add(SDL_JoystickID id)
    {
        if (_devices.ContainsKey(id)) return;
        var path = SDL_GetJoystickPathForID(id);
        var device = new Device
        {
            Id = id,
            Name = SDL_GetJoystickNameForID(id) ?? "Controller",
            Guid = GuidOf(id),
            Path = path,
            VendorId = SDL_GetJoystickVendorForID(id),
            ProductId = SDL_GetJoystickProductForID(id),
            IsXInput = DevicePath.IsXInput(path),
        };

        _devices[id] = device;
    }

    /// <summary>Opening can fail while another program holds the controller, so it is tried again later.</summary>
    bool TryOpen(Device d)
    {
        if (d.Joystick is not null) return true;
        if (_clock.Elapsed < d.NextAttempt) return false;
        d.NextAttempt = _clock.Elapsed + DeviceRetry;
        d.Joystick = SDL_OpenJoystick(d.Id);
        if (d.Joystick is null) return false;
        d.Axes = SDL_GetNumJoystickAxes(d.Joystick);
        d.Buttons = SDL_GetNumJoystickButtons(d.Joystick);
        d.Hats = SDL_GetNumJoystickHats(d.Joystick);
        d.Type = SDL_GetJoystickTypeForID(d.Id);
        d.OpenedAt = _clock.Elapsed;
        return true;
    }

    static string GuidOf(SDL_JoystickID id)
    {
        var buffer = stackalloc byte[33];
        SDL_GUIDToString(SDL_GetJoystickGUIDForID(id), buffer, 33);
        return new string((sbyte*)buffer);
    }

    void Remove(SDL_JoystickID id)
    {
        if (!_devices.Remove(id, out var d)) return;
        if (d.Virtual is { } pad)
        {
            // Bluetooth drops out often. Keeping the virtual pad plugged in stops games from losing the player.
            if (TrySubmit(d, default))
            {
                pad.Rumble -= d.OnRumble;
                if (_parked.Remove(d.Key, out var old)) old.Pad.Dispose();
                _parked[d.Key] = (pad, _clock.Elapsed + _reconnectGrace);
            }
        }
        d.Close();
    }

    void ExpireParked()
    {
        foreach (var (key, parked) in _parked.ToArray())
            if (_clock.Elapsed >= parked.Expires)
            {
                _parked.Remove(key);
                parked.Pad.Dispose();
            }
    }

    ControllerSettings SettingsFor(Device d) => _settings.Controllers.GetValueOrDefault(d.Guid) ?? new ControllerSettings();

    void UpdateSettings(Device d, Func<ControllerSettings, ControllerSettings> change) =>
        SaveSettings(_settings with
        {
            Controllers = new(_settings.Controllers) { [d.Guid] = change(SettingsFor(d)) },
        });

    void SaveSettings(AppSettings settings)
    {
        _settings = settings;
        try { _store.Save(settings); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { Trace.WriteLine($"Settings not saved: {e.Message}"); }
    }

    bool IsEnabled(Device d) => SettingsFor(d).Enabled ?? LooksLikeGamepad(d);

    /// <summary>Wheels, flight sticks, vJoy and odd HID devices should not turn into Xbox pads uninvited.</summary>
    static bool LooksLikeGamepad(Device d)
    {
        if ((d.VendorId, d.ProductId) == (0x1234, 0xBEAD)) return false; // vJoy
        if (d.Layout == LayoutSource.Known) return true;
        return d.Type is SDL_JoystickType.SDL_JOYSTICK_TYPE_UNKNOWN or SDL_JoystickType.SDL_JOYSTICK_TYPE_GAMEPAD
               && d.Axes >= 2 && d.Buttons >= 8;
    }

    void Process(Device d)
    {
        if (d.IsXInput || !TryOpen(d)) return;
        if (d.Gamepad is null)
        {
            if (_clock.Elapsed - d.OpenedAt < SettleTime) return;
            ApplyLayout(d);
            if (d.Gamepad is null) return;
        }

        if (d.Wizard is { } wizard)
        {
            wizard.Update(d.ReadRaw());
            FinishWizardIfComplete(d);
            d.Report = default;
        }
        else if (d.Change is not null)
        {
            UpdateChange(d);
            d.Report = default;
        }
        else
        {
            d.Report = d.ReadReport(SettingsFor(d));
        }

        if (!IsEnabled(d)) return;
        if (d.Virtual is null && !TryStartConverting(d)) return;
        if (d.Report != d.Sent) TrySubmit(d, d.Report);
        HideIfNeeded(d);
        RefreshRumble(d);
    }

    void UpdateChange(Device d)
    {
        var (target, capture, until) = d.Change!.Value;
        if (!capture.Update(d.ReadRaw()))
        {
            if (_clock.Elapsed < until) return;
            d.Change = null;
            d.ChangeMessage = $"Nothing was pressed, so {ButtonChanges.Label(target)} was not changed.";
            return;
        }
        var changes = ButtonChanges.Assign(d.BaseMapping, SettingsFor(d).Buttons, target, capture, out var message);
        if (changes is not null) SetChanges(d, changes, message);
        else
        {
            capture.Clear();
            d.Change = (target, capture, _clock.Elapsed + ChangePatience);
            d.ChangeMessage = message;
        }
    }

    void SetChanges(Device d, Dictionary<string, string> changes, string? message)
    {
        d.Change = null;
        d.ChangeMessage = message;
        UpdateSettings(d, s => s with { Buttons = changes });
        ApplyLayout(d);
    }

    void ApplyLayout(Device d)
    {
        var custom = SettingsFor(d).Mapping;
        // SDL keeps the last mapping per model, so a guess must not come back later looking like a known layout.
        if (!_builtInMappings.TryGetValue(d.Guid, out var builtIn))
            _builtInMappings[d.Guid] = builtIn = SDL_IsGamepad(d.Id) ? SDL_GetGamepadMappingForID(d.Id) ?? "" : "";

        string mapping;
        if (custom is not null) (mapping, d.Layout) = (custom, LayoutSource.Custom);
        else if (builtIn.Length > 0) (mapping, d.Layout) = (builtIn, LayoutSource.Known);
        else (mapping, d.Layout) = (FallbackMapping.Create(d.Guid, d.Name, d.ReadRaw().Axes, d.Buttons, d.Hats, _platform), LayoutSource.Guessed);

        d.BaseMapping = mapping;
        var changes = SettingsFor(d).Buttons;
        d.Changes = ButtonChanges.List(mapping, changes);
        mapping = ButtonChanges.Apply(mapping, changes);
        SDL_SetGamepadMapping(d.Id, mapping);
        d.Mapping = mapping;
        if (d.Gamepad is null) d.Gamepad = SDL_OpenGamepad(d.Id);
    }

    void FinishWizardIfComplete(Device d)
    {
        if (d.Wizard is not { IsComplete: true } wizard) return;
        d.Wizard = null;
        if (wizard.Bindings.Count == 0) return;
        UpdateSettings(d, s => s with { Mapping = wizard.BuildMapping(d.Guid, d.Name, _platform), Buttons = [] });
        d.ChangeMessage = null;
        ApplyLayout(d);
    }

    bool TryStartConverting(Device d)
    {
        if (!EnsureDriver()) return false;
        if (_parked.Remove(d.Key, out var parked)) d.Virtual = parked.Pad;
        else
        {
            try { d.Virtual = _pads.Create(); }
            catch (VirtualPadException e) { DriverFailed(e.Message); return false; }
        }
        d.Virtual.Rumble += d.OnRumble;
        d.Sent = null;
        return true;
    }

    void StopConverting(Device d)
    {
        if (d.Virtual is not { } pad) return;
        pad.Rumble -= d.OnRumble;
        pad.Dispose();
        d.Virtual = null;
        Unhide(d);
    }

    void ReleaseEverything()
    {
        foreach (var d in _devices.Values)
        {
            StopConverting(d);
            if (d.ActiveRumble != 0) SDL_RumbleGamepad(d.Gamepad, 0, 0, 0);
            d.RequestedRumble = d.ActiveRumble = 0;
            d.Wizard = null;
            d.Change = null;
            d.ChangeMessage = null;
            d.Report = default;
            d.NextAttempt = d.NextHideAttempt = default;
            d.Close();
        }
        DisconnectDriver();
        _driverProblem = null;
        _nextDriverAttempt = _nextRestore = default;
    }

    bool EnsureDriver()
    {
        if (_driverReady) return true;
        if (_clock.Elapsed < _nextDriverAttempt) return false;
        _nextDriverAttempt = _clock.Elapsed + DriverRetry;
        _driverReady = _pads.TryConnect(out _driverProblem);
        return _driverReady;
    }

    void DriverFailed(string message)
    {
        // Every virtual pad shares the driver connection, so all of them have to be recreated.
        foreach (var d in _devices.Values) StopConverting(d);
        DisconnectDriver();
        _driverProblem = message;
        _nextDriverAttempt = _clock.Elapsed + DriverRetry;
    }

    void DisconnectDriver()
    {
        foreach (var p in _parked.Values) p.Pad.Dispose();
        _parked.Clear();
        _pads.Dispose();
        _driverReady = false;
    }

    bool TrySubmit(Device d, in XboxReport report)
    {
        try
        {
            d.Virtual!.Submit(report);
            d.Sent = report;
            return true;
        }
        catch (VirtualPadException e)
        {
            StopConverting(d);
            DriverFailed(e.Message);
            return false;
        }
    }

    void HideIfNeeded(Device d)
    {
        if (_hider is null || !_settings.HideOriginal || d.Virtual is null || d.Hidden || _clock.Elapsed < d.NextHideAttempt) return;
        d.NextHideAttempt = _clock.Elapsed + DeviceRetry;
        d.Hidden = DevicePath.ToInstanceId(d.Path) is { } id && _hider.Hide(id);
    }

    /// <summary>Keeps trying while nothing should be hidden, since another program can be holding HidHide.</summary>
    void RestoreIfNeeded()
    {
        if (_settings is { Active: true, HideOriginal: true }) { _restoreFailed = false; return; }
        if (_hider is null || _clock.Elapsed < _nextRestore) return;
        _nextRestore = _clock.Elapsed + DeviceRetry;
        _restoreFailed = !_hider.RestoreAll();
        if (!_restoreFailed)
            foreach (var d in _devices.Values) d.Hidden = false;
    }

    void Unhide(Device d)
    {
        if (!d.Hidden || DevicePath.ToInstanceId(d.Path) is not { } id) return;
        if (_hider!.Unhide(id)) d.Hidden = false;
    }

    /// <summary>XInput rumble lasts until changed but SDL's is timed, so it is renewed while active.</summary>
    void RefreshRumble(Device d)
    {
        int wanted = d.RequestedRumble;
        if (wanted == d.ActiveRumble && (wanted == 0 || _clock.Elapsed < d.RumbleRenewAt)) return;
        d.ActiveRumble = wanted;
        d.RumbleRenewAt = _clock.Elapsed + RumbleRefresh;
        ushort large = (ushort)((wanted >> 8) * 257), small = (ushort)((wanted & 0xFF) * 257);
        SDL_RumbleGamepad(d.Gamepad, large, small, 2000);
    }

    void Publish()
    {
        if (_clock.Elapsed < _nextPublish) return;
        _nextPublish = _clock.Elapsed + PublishInterval;

        var ownSlots = _devices.Values.Select(d => d.Virtual).Concat(_parked.Values.Select(p => p.Pad))
            .Where(p => p is not null).Select(p => p!.Slot).ToList();

        var list = new List<ControllerSnapshot>();
        foreach (var d in _devices.Values)
        {
            // Our own virtual pads show up as XInput devices too. Until every slot is known, list none of them.
            if (d.IsXInput && ownSlots.Count > 0 &&
                (ownSlots.Contains(null) || DevicePath.XInputSlot(d.Path) is not { } slot || ownSlots.Contains(slot))) continue;

            var status = d.IsXInput ? ControllerStatus.AlreadyXInput
                : !_settings.Active ? ControllerStatus.Paused
                : d.Gamepad is null ? ControllerStatus.Preparing
                : !IsEnabled(d) ? ControllerStatus.Off
                : d.Virtual is null ? ControllerStatus.WaitingForDriver
                : ControllerStatus.Converting;
            int? player = (d.IsXInput ? DevicePath.XInputSlot(d.Path) : d.Virtual?.Slot) + 1;
            var wizard = d.Wizard is { CurrentStep: { } step } w
                ? new WizardSnapshot(w.StepIndex + 1, MappingRecorder.Steps.Count, step.Prompt, w.Message) : null;

            var settings = SettingsFor(d);
            var customize = new CustomizeSnapshot(d.Change?.Target, d.ChangeMessage, d.Changes, settings.LeftStick, settings.RightStick);

            list.Add(new ControllerSnapshot(d.Key, d.Name, d.VendorId, d.ProductId, status, d.Layout, player,
                d.Hidden, settings.Deadzone, d.Report, wizard, customize, d.Axes, d.Buttons, d.Hats, d.Path, d.Mapping));
        }
        bool hiding = _settings is { Active: true, HideOriginal: true };
        _snapshot = new EngineSnapshot(list, _settings.Active, _driverProblem, hiding || _restoreFailed ? _hider?.LastError : null);
    }

    sealed class Device
    {
        public required SDL_JoystickID Id;
        public required string Name, Guid;
        public required string? Path;
        public ushort VendorId, ProductId;
        public bool IsXInput, Hidden;
        public TimeSpan OpenedAt, NextAttempt, NextHideAttempt, RumbleRenewAt;
        public SDL_JoystickType Type;
        public int Axes, Buttons, Hats;
        public SDL_Joystick* Joystick;
        public SDL_Gamepad* Gamepad;
        public LayoutSource Layout;
        public string? Mapping;
        /// <summary>The layout before single-button changes.</summary>
        public string BaseMapping = "";
        public IReadOnlyList<ButtonChange> Changes = [];
        public (string Target, ControlCapture Capture, TimeSpan Until)? Change;
        public string? ChangeMessage;
        public IVirtualPad? Virtual;
        public MappingRecorder? Wizard;
        public XboxReport Report;
        public XboxReport? Sent;
        public volatile int RequestedRumble;
        public int ActiveRumble;

        /// <summary>Stable across reconnects, and different for two controllers of the same model.</summary>
        public string Key => $"{Guid}|{Path}";

        public void OnRumble(byte large, byte small) => RequestedRumble = (large << 8) | small;

        public RawState ReadRaw()
        {
            var state = new RawState(new short[Axes], new bool[Buttons], new byte[Hats]);
            for (int i = 0; i < Axes; i++) state.Axes[i] = SDL_GetJoystickAxis(Joystick, i);
            for (int i = 0; i < Buttons; i++) state.Buttons[i] = SDL_GetJoystickButton(Joystick, i);
            for (int i = 0; i < Hats; i++) state.Hats[i] = SDL_GetJoystickHat(Joystick, i);
            return state;
        }

        static readonly (SDL_GamepadButton From, XboxButtons To)[] ButtonMap =
        [
            (SDL_GamepadButton.SDL_GAMEPAD_BUTTON_SOUTH, XboxButtons.A),
            (SDL_GamepadButton.SDL_GAMEPAD_BUTTON_EAST, XboxButtons.B),
            (SDL_GamepadButton.SDL_GAMEPAD_BUTTON_WEST, XboxButtons.X),
            (SDL_GamepadButton.SDL_GAMEPAD_BUTTON_NORTH, XboxButtons.Y),
            (SDL_GamepadButton.SDL_GAMEPAD_BUTTON_BACK, XboxButtons.Back),
            (SDL_GamepadButton.SDL_GAMEPAD_BUTTON_GUIDE, XboxButtons.Guide),
            (SDL_GamepadButton.SDL_GAMEPAD_BUTTON_START, XboxButtons.Start),
            (SDL_GamepadButton.SDL_GAMEPAD_BUTTON_LEFT_STICK, XboxButtons.LeftStick),
            (SDL_GamepadButton.SDL_GAMEPAD_BUTTON_RIGHT_STICK, XboxButtons.RightStick),
            (SDL_GamepadButton.SDL_GAMEPAD_BUTTON_LEFT_SHOULDER, XboxButtons.LeftShoulder),
            (SDL_GamepadButton.SDL_GAMEPAD_BUTTON_RIGHT_SHOULDER, XboxButtons.RightShoulder),
            (SDL_GamepadButton.SDL_GAMEPAD_BUTTON_DPAD_UP, XboxButtons.Up),
            (SDL_GamepadButton.SDL_GAMEPAD_BUTTON_DPAD_DOWN, XboxButtons.Down),
            (SDL_GamepadButton.SDL_GAMEPAD_BUTTON_DPAD_LEFT, XboxButtons.Left),
            (SDL_GamepadButton.SDL_GAMEPAD_BUTTON_DPAD_RIGHT, XboxButtons.Right),
        ];

        public XboxReport ReadReport(ControllerSettings settings)
        {
            var buttons = XboxButtons.None;
            foreach (var (from, to) in ButtonMap)
                if (SDL_GetGamepadButton(Gamepad, from)) buttons |= to;
            return XboxReport.FromSdl(buttons,
                SDL_GetGamepadAxis(Gamepad, SDL_GamepadAxis.SDL_GAMEPAD_AXIS_LEFTX),
                SDL_GetGamepadAxis(Gamepad, SDL_GamepadAxis.SDL_GAMEPAD_AXIS_LEFTY),
                SDL_GetGamepadAxis(Gamepad, SDL_GamepadAxis.SDL_GAMEPAD_AXIS_RIGHTX),
                SDL_GetGamepadAxis(Gamepad, SDL_GamepadAxis.SDL_GAMEPAD_AXIS_RIGHTY),
                SDL_GetGamepadAxis(Gamepad, SDL_GamepadAxis.SDL_GAMEPAD_AXIS_LEFT_TRIGGER),
                SDL_GetGamepadAxis(Gamepad, SDL_GamepadAxis.SDL_GAMEPAD_AXIS_RIGHT_TRIGGER),
                settings.Deadzone, settings.LeftStick, settings.RightStick);
        }

        public void Close()
        {
            if (Gamepad is not null) SDL_CloseGamepad(Gamepad);
            if (Joystick is not null) SDL_CloseJoystick(Joystick);
            Gamepad = null;
            Joystick = null;
        }
    }
}
