# Rs Virtual Controller

**Make any gamepad work in any game, on Windows and macOS.** Rs Virtual Controller is a free, open source controller mapper: it turns a D-Input, PlayStation, no-name or old USB gamepad into a virtual **Xbox (XInput)** or **PlayStation (DualShock 4)** controller, with your own button mapping.

[![Tests](https://github.com/rs-ecosystem/rs-virtual-controller/actions/workflows/test.yml/badge.svg)](https://github.com/rs-ecosystem/rs-virtual-controller/actions/workflows/test.yml)
[![Release](https://img.shields.io/github/v/release/rs-ecosystem/rs-virtual-controller?include_prereleases)](https://github.com/rs-ecosystem/rs-virtual-controller/releases)
[![Licence: MIT](https://img.shields.io/badge/licence-MIT-blue)](LICENSE)

### [Download for Windows and macOS](https://github.com/rs-ecosystem/rs-virtual-controller/releases)

![Rs Virtual Controller showing a PS4 controller to games as an Xbox controller](docs/images/gamepad.png)

## What it does

- **D-Input to XInput**: games that only know Xbox controllers read your gamepad.
- **Xbox to PlayStation or D-Input**: the other way round, for games that want that.
- **Remap everything**: any button, trigger, stick direction or D-pad to any control. Press it, or pick it from a list.
- **No double input**: the original gamepad is hidden from games while its virtual controller is on.
- **Works with games that are already open.**
- **Per gamepad**: one can be converted while the others are left alone.
- **Test and calibrate**: buttons, sticks, triggers, gyro, touchpad, battery, vibration and report rate, and a fix for stick drift.
- **Tray or menu bar app** in English, Indonesian, Chinese and Japanese, with no account, ads or tracking.

| Customize | Test |
|---|---|
| ![Mapping each control of the virtual controller](docs/images/customize.png) | ![Testing sticks, gyro and touchpad of a gamepad](docs/images/test.png) |

## Is it for me?

| You have | You want |
|---|---|
| A gamepad that only works in D-Input mode, such as many over Bluetooth | New games to read it as an Xbox controller |
| A PS4 controller, or a gamepad that pretends to be one | Xbox buttons in games without PlayStation support |
| An old or no-name pad, or a PS2 controller on a USB adapter | To use it at all, with the buttons in the right place |
| An Xbox controller | An old game that only knows D-Input to read it |
| A Mac | Any of the above on macOS |

The computer has to detect the controller; one that it does not see at all needs its own driver first. The app has mostly been tried with a Rexus GX300, so [tell us how yours does](https://github.com/rs-ecosystem/rs-virtual-controller/issues/new?template=controller.yml).

**Contributions are welcome**, also without writing code: see [CONTRIBUTING.md](CONTRIBUTING.md).

## Set up (Windows 10/11, 64-bit)

1. Run `RsVirtualController-Setup-<version>.exe`. It needs no administrator rights and adds the app to the desktop and the Start menu. Windows may warn about an unknown publisher, because the installer is not signed: **More info › Run anyway**.
2. Connect a gamepad over Bluetooth, a USB cable or a dongle. It appears on the left, with its connection, its serial number if it has one, and its status.
3. Select it and turn on **Virtual controller**. Only gamepads you turn on are changed; games read all others directly. The choice is remembered for that gamepad.
4. The first time, the app asks for what is missing: **Install driver** for ViGEmBus, which provides the virtual controllers, and **Install HidHide**, which stops games from seeing the original as well. After HidHide the app starts itself again, because HidHide only recognises programs that were started after it. Restart the PC if its installer asks for that.
5. Press every button and compare it with the picture. Correct what is wrong under **Customize**; see [Mapping](#mapping).
6. Choose what games see under **Show as**: Xbox or PlayStation. Start with Xbox; most games want it.
7. Optional: **Settings › Start with Windows**. Off by default.

Close x360ce first, and remove any `xinput1_3.dll`, `xinput1_4.dll` or `xinput9_1_0.dll` it placed in a game's folder. Connect the controller before starting a game; some only look for controllers when they start.

## Set up (macOS 14 or later, Apple silicon)

1. Install the free app [OpenJoystickDriver](https://openjoystickdriver.net/download/), open it once and allow what it asks for. Apple only lets approved apps create virtual controllers; that one is, and Rs Virtual Controller uses it.
2. Open `RsVirtualController-<version>-macos-arm64.dmg` and drag the app to Applications. It is not notarized, so the first time macOS refuses to open it: go to **System Settings › Privacy & Security** and choose **Open Anyway**.
3. Continue like on Windows from step 2. No other driver, permission or restart is needed.

What is different from Windows:

- Hiding the original takes one step. Games get no input from it, also games that are already open, but it stays in the list of controllers that a game shows. In a game that only looks at the first controller, choose the other one, or start the game after turning on the virtual controller.
- Whatever happens to the app, the original works again at once and the virtual controller is gone.
- macOS has no player numbers, so none are shown.
- To remove the app, turn off **Settings › Open at login**, quit it, and move it to the Trash. Settings are in `~/Library/Application Support/RsVirtualController`.

## Update, replace, uninstall (Windows)

The installer looks at what is there and offers one thing. It closes a running Rs Virtual Controller by itself, and settings are always kept.

| Installed version | Button |
|---|---|
| None | **Install** |
| Older than the installer | **Update** |
| The same, or newer | **Replace** |

Before version 0.5 the app was called Rs Controller. Its installer entry, settings, shortcuts and start with Windows move to the new name by themselves; a shortcut that you pinned to the taskbar has to be pinned again. `RsController.exe` files from before there was an installer can be deleted.

To uninstall, use **Settings › Uninstall** in the app, or **Settings › Apps** in Windows. Both open the same uninstaller, which first asks what to remove. It puts Windows back as it was, in this order:

1. The app quits, which unplugs the virtual controllers and gives the real gamepads back.
2. What a crash may have left hidden is shown again, and Rs Virtual Controller leaves HidHide's application list. If that fails, for example because HidHide Configuration Client is open, it stops before removing anything.
3. The helper service is removed. Windows asks for permission.
4. The program, its shortcuts, start entries and temporary files go, and the settings unless you untick them.
5. ViGEmBus and HidHide stay unless you tick them, because other programs such as DS4Windows may use them. Ticking one opens its own uninstaller.

## Mapping

A known gamepad works at once. For any other the app guesses, and **Customize** lets you set each control of the virtual controller yourself:

- Click a control in the picture or the list, then press what should drive it: a button, a trigger, a stick or the D-pad. Or pick the input from the list behind the arrow, by its number.
- A dot lights up beside a control while it is used, so you see which button does what.
- Pushing a stick one way sets the opposite way too.
- An input drives one control. If it is taken, the two swap. A stick direction and a button do not swap; the one that loses its input is named, so you can set it again.
- Any control can be reset on its own, or all at once.

Each stick has its own sensitivity and can be inverted. Changes belong to the model of the gamepad.

## Test

**Test controller** shows what the gamepad sends: buttons, D-pad, sticks, triggers, and, where it has them, touchpad, motion sensors, battery and vibration, with the report rate and the raw input by number. **Details** on the page of the gamepad lists what it tells about itself.

The calibration there corrects a stick that drifts or does not reach its edge. It belongs to that one gamepad, and changing the mapping of a stick or trigger clears it.

A PlayStation controller on Bluetooth sends another kind of report once its sensors or motors are used, until it is switched off. While games read it directly, the app therefore asks before it turns the sensors on.

## Status of a gamepad

| Colour | Meaning |
|---|---|
| Green | Connected. Games read it directly |
| Blue | Running through a virtual controller |
| Yellow | Works, but something is off, such as a low battery or presses that count twice |
| Red | Does not work: Windows refuses to open it, or the virtual controller could not be made |

Yellow and red come with a **!** that explains what is wrong; the page of the gamepad offers a fix where there is one. An unplugged gamepad disappears from the list.

**Settings › Rs Virtual Controller** and **Turn on Rs Virtual Controller** in the tray menu stop all virtual controllers at once. **Quit**, signing out and shutting down do the same. The originals are visible again right away.

### Replugging (Windows)

Hiding a controller only stops games from opening it. A game that was already reading it goes on, and Windows numbers Xbox-style controllers in order of arrival, so a hidden original would stay player 1. Rs Virtual Controller solves both by disconnecting the original in software for a moment:

- **When it takes over**: games lose the original, the virtual controller goes in first, and the original comes back hidden behind it.
- **When you switch off or quit**: the virtual controller goes, and the original arrives again as if you had just plugged it in.

Windows only lets administrators do that, so the app offers to install a helper service once (**Allow**). The service, in `C:\Program Files\Rs Virtual Controller`, runs only for the moment it is needed and accepts nothing but real game controllers. **Settings › Automatic replugging** installs or removes it. Without it, unplug the controller and connect it again yourself.

There is a virtual controller only while a real one is connected, and for 5 seconds after a dropout. A game that looks for controllers only when it starts still has to be restarted.

## Crashes (Windows)

While a controller is hidden, a second copy of the app (another `RsVirtualController.exe`) watches the app. If the app crashes, that copy makes the controller visible again. If it is stopped too, as in a power cut, the clean-up runs once at the next sign-in. Conversion does not restart by itself.

| Symptom | Try |
|---|---|
| A gamepad disappears after installing HidHide (0.3.0) | Update. In 0.3.0, quit from the tray and start the app again |
| Each press counts twice | Install HidHide, restart the PC, and turn on **Settings › Hide the original gamepad**. Restart the game too if it was already running |
| An Xbox controller is player 2 | See [Replugging](#replugging-windows) |
| Character drifts | Raise **Stick deadzone** |
| Controller vibrates and you do not want it to | Turn off **Vibration** on its page |
| Controller still invisible after a crash | Sign out and in, or start Rs Virtual Controller again |
| Something else | **Settings › Copy report** and include the text |

ViGEmBus was archived by its author in 2023. The last version (1.22) still supports Windows 10/11 but gets no updates. Some online games' anti-cheat systems may object to virtual controllers.

## Licence

Rs Virtual Controller is open source under the [MIT licence](LICENSE).

## Credits

These are separate programs that players install themselves. Without them there would be no virtual controllers:

- [ViGEmBus](https://github.com/nefarius/ViGEmBus) and [HidHide](https://github.com/nefarius/HidHide) by Nefarius Software Solutions, on Windows
- [OpenJoystickDriver](https://openjoystickdriver.net) by XsyeTopz Enterprises, on macOS

Inside the app are, among others, [SDL](https://www.libsdl.org), the community's [SDL_GameControllerDB](https://github.com/mdqinc/SDL_GameControllerDB), [Avalonia](https://avaloniaui.net), [Crux](https://github.com/redbadger/crux), [BoltFFI](https://github.com/boltffi/boltffi), the [Geist](https://github.com/vercel/geist-font) font and [Lucide](https://lucide.dev) icons. [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) lists all of them with their licences. The app has the same list under **Settings › Licences and credits**.

This project is not affiliated with or endorsed by any of them, Microsoft, Sony or Apple. Xbox and PlayStation are trademarks of their owners.
