#if DEBUG
using System.Runtime.InteropServices;
using RsController.Core;
using SDL;
using static SDL.SDL3;

namespace RsController.App;

/// <summary>A simulated Bluetooth pad for working on the UI without hardware (debug builds, --demo).</summary>
static unsafe class DemoController
{
    public static void Run(ControllerEngine engine) => new Thread(() =>
    {
        while (engine.Snapshot == EngineSnapshot.Empty && engine.Failure is null) Thread.Sleep(20);
        if (engine.Failure is not null) return;
        var desc = new SDL_VirtualJoystickDesc
        {
            version = (uint)sizeof(SDL_VirtualJoystickDesc), vendor_id = 0x7E57, product_id = 1,
            naxes = 4, nbuttons = 15, nhats = 1, name = (byte*)Marshal.StringToCoTaskMemUTF8("Demo Bluetooth Pad"),
        };
        var pad = SDL_OpenJoystick(SDL_AttachVirtualJoystick(&desc));
        for (double t = 0; ; t += 0.016)
        {
            SDL_SetJoystickVirtualAxis(pad, 0, (short)(Math.Cos(t) * 30000));
            SDL_SetJoystickVirtualAxis(pad, 1, (short)(Math.Sin(t) * 30000));
            SDL_SetJoystickVirtualButton(pad, 0, t % 2 < 1);
            SDL_SetJoystickVirtualButton(pad, 9, t % 3 < 1.5);
            SDL_SetJoystickVirtualHat(pad, 0, (byte)(t % 4 < 2 ? 1 : 2));
            Thread.Sleep(16);
        }
    }) { IsBackground = true }.Start();
}
#endif
