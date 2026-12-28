# Contributing

Thank you for helping. Every size of help counts, and much of it needs no code.

## Without code

- **Try your controller** and [report how it does](https://github.com/rs-ecosystem/rs-virtual-controller/issues/new?template=controller.yml), good or bad. This is the most useful thing right now: every model behaves a little differently, and we can only try a few ourselves.
- **Check a translation.** The Chinese and Japanese texts have not been read by a native speaker. They are in `shared/src/i18n/zh.rs` and `ja.rs`, one line for each text.
- **Report a bug** with the text of **Settings › Copy report**. It has no serial number in it.

## With code

1. For anything bigger than a small fix, open an issue first, so nobody does work that does not fit.
2. Fork, make a branch, and keep a pull request to one subject.
3. Add a test. Most rules live in plain Rust, and the engine is tested against simulated gamepads, so you rarely need hardware.
4. Run `just test` and `just lint`, or the commands behind them in the `Justfile`.

Code, comments and documents are in English. Texts for players go into `shared/src/i18n`, in every language; if you do not speak one, say so in the pull request and we help.

Ideas that would help many people:

- Building on Windows. All scripts run on a Mac now, which keeps Windows developers out.
- A Mac version for Intel processors.
- Profiles for each game, and one input that presses several buttons.
- Keyboard and mouse as output.
- Linux.

By contributing you agree that your work is under the [MIT licence](LICENSE) of this project. Be kind to each other.

## Where things are

All of the logic lives in Rust using [Crux](https://github.com/redbadger/crux) 0.20, like the other Rs apps, with a thin shell on top:

| Folder | Contents |
|---|---|
| `shared/` | The Rust core: `app/` (Event → update → Model → view → ViewModel, plus the opaque `Engine` effect), `domain/` (pure rules: layouts, remapping, stick curves), `engine/` (the controller thread, SDL3 input, hiding, crash clean-up), `platform/` (Windows: ViGEmBus, HidHide, registry; macOS: OpenJoystickDriver, exclusive access), `handler.rs`, `ffi.rs` (the `CoreFfi` bridge exported via BoltFFI) and `bin/codegen.rs` (generates the C# types) |
| `helper/`, `windows-devices/` | The service that replugs controllers, and the Windows device code it shares with the core |
| `macos/` | The layer between SDL and IOKit that hides originals on a Mac, and the files of the app bundle |
| `Windows/` | The shell of both systems (C#, Avalonia). It renders the `ViewModel` and sends `Event`s |
| `installer/` | The Windows installer and uninstaller, with their texts in `languages.nsh` |
| `design/` | Design tokens (shadcn base-nova, neutral) and the app icon sources |

Most changes touch one of these:

| To change | Look at |
|---|---|
| What an input does, mapping, stick curves | `shared/src/domain/` |
| Reading, hiding and converting gamepads | `shared/src/engine/worker.rs` |
| Something about one system | `shared/src/platform/windows/` or `macos/` |
| What the window shows | `shared/src/app/view.rs`, then `Windows/*.axaml` |
| A text | `shared/src/i18n/` |

## Building

Works from an Apple silicon Mac; the Windows exe is cross-compiled. Xcode's command line tools are needed too. Needs the .NET 10 SDK and `brew install rustup llvm makensis` (`just` is optional: every recipe is one line).

```bash
scripts/setup.sh      # just setup    build tools (cargo-xwin, BoltFFI CLI) and SDL3, once
just test             # core and device tests, and the engine against simulated controllers
scripts/preview.sh    # just preview  the app on this Mac with a simulated controller
scripts/windows.sh    # just windows  the installer, dist/RsVirtualController-Setup-<version>.exe
scripts/macos.sh      # just macos    the Mac app, dist/RsVirtualController-<version>-macos-arm64.dmg
scripts/bump.sh patch # just bump     the next version: patch, minor, major or x.y.z
```

### Good to know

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
- `THIRD_PARTY_NOTICES.md` is made by `scripts/notices.py` from what cargo and NuGet really use. Both builds run it and ship the result as `Licences.txt`; commit the file if it changed. A dependency without a licence text stops the build.
- After a change to `Event`, `Effect` or `ViewModel`, run `scripts/generate.sh`. `Windows/generated/` is build output.
- `boltffi` in `Cargo.toml` and the installed `boltffi_cli` must be the same version; `facet` must match the one `crux_core` uses. This project uses BoltFFI 0.33 because C# needs it. Its CLI is in `.tools/`, so it does not replace the 0.29 the other Rs apps pin.
- Never convert a virtual controller: it would feed itself. `engine/identity.rs` has the rule and `platform/windows/devices.rs` how Windows tells them apart (children of ViGEmBus).
- `Event::Engine` is internal and must stay the **last** variant.
- Theme and icons: edit `design/tokens.json` or `Windows/tools/lucide-icons.txt`, then run `Windows/tools/gen_theme.py` or `gen_lucide.py`. App icon: `design/brand/generate_icons.py` (needs `rsvg-convert`).
- Settings are in `%AppData%\RsVirtualController`. The format is the one of version 0.1.
