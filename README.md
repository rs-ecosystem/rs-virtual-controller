# Rs Virtual Controller

A gate between any controller and your games: connect whatever you have, customize it, and choose what games see it as. Games can get an Xbox controller, or a PlayStation controller that also works as D-Input.

| You have | Games can see |
|---|---|
| A D-Input controller, a no-name pad, or an old one on a USB adapter | An Xbox controller, so new games read it |
| An Xbox controller | A PlayStation controller, for games that want D-Input or PlayStation buttons |
| Any of them | The same kind, with your own buttons, stick settings and vibration |

It runs on Windows 10/11 and on Macs with Apple silicon. The computer has to detect the controller; one that it does not see at all needs its own driver first.

All of the logic lives in Rust using [Crux](https://github.com/redbadger/crux) 0.20, like the other Rs apps, with a thin shell on top:

| Folder | Contents |
|---|---|
| `shared/` | The Rust core: `app/` (Event → update → Model → view → ViewModel, plus the opaque `Engine` effect), `domain/` (pure rules: layouts, remapping, stick curves), `engine/` (the controller thread, SDL3 input, hiding, crash clean-up), `platform/` (Windows: ViGEmBus, HidHide, registry; macOS: OpenJoystickDriver, exclusive access), `handler.rs`, `ffi.rs` (the `CoreFfi` bridge exported via BoltFFI) and `bin/codegen.rs` (generates the C# types) |
| `helper/`, `windows-devices/` | The service that replugs controllers, and the Windows device code it shares with the core |
| `macos/` | The layer between SDL and IOKit that hides originals on a Mac, and the files of the app bundle |
| `Windows/` | The shell of both systems (C#, Avalonia). It renders the `ViewModel` and sends `Event`s |
| `installer/` | The Windows installer and uninstaller, with their texts in `languages.nsh` |
| `design/` | Design tokens (shadcn base-nova, neutral) and the app icon sources |

Version 0.1, written entirely in C#, is archived on the [`legacy-csharp`](https://github.com/rs-ecosystem/rs-virtual-controller/tree/legacy-csharp) branch.

The app speaks English, Indonesian, Simplified Chinese and Japanese. It starts in the language picked in the installer; **Settings › Language** changes it at once.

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

## Development

Works from an Apple silicon Mac; the Windows exe is cross-compiled. Xcode's command line tools are needed too. Needs the .NET 10 SDK and `brew install rustup llvm makensis` (`just` is optional: every recipe is one line).

```bash
scripts/setup.sh      # just setup    build tools (cargo-xwin, BoltFFI CLI) and SDL3, once
just test             # core and device tests, and the engine against simulated controllers
scripts/preview.sh    # just preview  the app on this Mac with a simulated controller
scripts/windows.sh    # just windows  the installer, dist/RsVirtualController-Setup-<version>.exe
scripts/macos.sh      # just macos    the Mac app, dist/RsVirtualController-<version>-macos-arm64.dmg
scripts/bump.sh patch # just bump     the next version: patch, minor, major or x.y.z
```

- The scripts use rustup's `cargo`; Homebrew's `rust` formula has no Windows target.
- The version is in `Cargo.toml` and nowhere else; the app, the helper, the installer and the Mac bundle read it from there. The installer compares it, so raise it for every release.
- All platforms share that version and one release. Raise it once with `scripts/bump.sh`, build with `scripts/windows.sh` and `scripts/macos.sh` from the same commit, and attach both files to the tag `v<version>`, also if only one platform changed.
- Every text is in `shared/src/i18n`, one file for each language, and a language that misses one does not compile. The shell gets its words with the view (`Labels`). `domain/` and `engine/` have no texts: they report what happened (`Problem`, `Note`), and `app/` puts it into words.
- `HidHide` learns the name of a process when it starts (`PsSetLoadImageNotifyRoutine`), and denies hidden devices to a process it has no name for, even if its path is on the list. So the engine hides nothing if HidHide was not there when it started, asks the shell to start the app again, and checks every second that hidden originals still open (`check_access` in `engine/worker.rs`).
- Up to version 0.4 the app was called Rs Controller. Only the installer, the helper and `engine/hider.rs` still know that name, to take over or remove what it left. The lock and events that find a running copy keep their old names, so an old version and this one never run together.
- On macOS `platform/macos/ojd.rs` runs `ojd virtual feed`, a command of OpenJoystickDriver that creates a virtual controller for as long as it gets input. Its Xbox and DualShock 4 profiles are the ones that both Apple's GameController framework and SDL read.
- On macOS an original is hidden by opening it exclusively. SDL would be cut off as well, so `macos/hid.c` sits between SDL and IOKit and makes SDL's own handle the exclusive one. `scripts/setup.sh` builds it and points SDL to it; run that again after a change.
- The whole way on a Mac, with OpenJoystickDriver running: `cargo test -p shared --test macos -- --ignored`.
- For a Mac app that opens without a warning, set `RS_SIGN_IDENTITY` to a Developer ID certificate and notarize the disk image.
- The installer is `installer/installer.nsi` (NSIS). It asks the app to quit through the event `RsController.SingleInstance.Quit` and never kills it, because that could leave a gamepad hidden.
- After a change to `Event`, `Effect` or `ViewModel`, run `scripts/generate.sh`. `Windows/generated/` is build output.
- `boltffi` in `Cargo.toml` and the installed `boltffi_cli` must be the same version; `facet` must match the one `crux_core` uses. This project uses BoltFFI 0.33 because C# needs it. Its CLI is in `.tools/`, so it does not replace the 0.29 the other Rs apps pin.
- Never convert a virtual controller: it would feed itself. `engine/identity.rs` has the rule and `platform/windows/devices.rs` how Windows tells them apart (children of ViGEmBus).
- `Event::Engine` is internal and must stay the **last** variant.
- Theme and icons: edit `design/tokens.json` or `Windows/tools/lucide-icons.txt`, then run `Windows/tools/gen_theme.py` or `gen_lucide.py`. App icon: `design/brand/generate_icons.py` (needs `rsvg-convert`).
- Settings are in `%AppData%\RsVirtualController`. The format is the one of version 0.1.

`shared/assets/gamecontrollerdb.txt` comes from [SDL_GameControllerDB](https://github.com/mdqinc/SDL_GameControllerDB) (zlib licence). Geist is under the OFL, Lucide under the ISC licence.
