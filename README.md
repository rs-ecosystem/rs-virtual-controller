# Rs Controller

Makes D-Input controllers work as Xbox (X-Input) controllers in every Windows game, automatically. Made for pads like the Rexus GX300, which is X-Input over USB but D-Input over Bluetooth.

All of the logic lives in Rust using [Crux](https://github.com/redbadger/crux) 0.20, like the other Rs apps, with a thin shell on top:

| Folder | Contents |
|---|---|
| `shared/` | The Rust core: `app/` (Event → update → Model → view → ViewModel, plus the opaque `Engine` effect), `domain/` (pure rules: layouts, remapping, stick curves), `engine/` (the controller thread, SDL3 input, hiding, crash clean-up), `platform/` (ViGEmBus, HidHide, registry; a preview on macOS), `handler.rs`, `ffi.rs` (the `CoreFfi` bridge exported via BoltFFI) and `bin/codegen.rs` (generates the C# types) |
| `Windows/` | The Windows shell (C#, Avalonia). It renders the `ViewModel` and sends `Event`s |
| `design/` | Design tokens (shadcn base-nova, neutral) and the app icon sources |

Version 0.1, written entirely in C#, is archived on the [`legacy-csharp`](https://github.com/rs-ecosystem/rs-controller/tree/legacy-csharp) branch.

The interface is in Indonesian; this document gives each label with its English meaning.

## Set up (Windows 10/11, 64-bit)

1. Copy `RsController.exe` to a permanent folder, such as `C:\Tools\RsController`, and run it.
2. Choose **Pasang driver** (Install driver). This installs ViGEmBus, which provides the virtual Xbox controller.
3. Choose **Pasang HidHide** (Install HidHide) when the app suggests it, then restart the PC. It stops games from seeing both the original controller and the virtual one.
4. Connect the controller over Bluetooth and compare every button with the picture.
   - One or two wrong: **Sesuaikan** (Customize), click the button on the picture, then press the one to use. If it is already in use, the two swap.
   - Most wrong: **Atur semua tombol** (Set up all buttons).
5. Optional: **Pengaturan › Buka saat Windows menyala** (Settings › Start with Windows). Off by default.

Close x360ce first, and remove any `xinput1_3.dll`, `xinput1_4.dll` or `xinput9_1_0.dll` it placed in a game's folder. Connect the controller before starting a game; some only look for controllers when they start.

## On, off and crashes

The switch at the top of the window, or **Ubah kontroler jadi Xbox** (Convert controllers to Xbox) in the tray menu:

- **On**: D-Input controllers become Xbox controllers for every game. USB (X-Input) mode is left alone.
- **Off**: the virtual controller is removed and the original is visible again. **Keluar** (Quit), signing out and shutting down do the same.

While a controller is hidden, a small helper (a second `RsController.exe`) watches the app. If the app crashes, the helper makes the controller visible again. If the helper is stopped too, as in a power cut, the clean-up runs once at the next sign-in. Conversion does not restart by itself.

| Symptom | Try |
|---|---|
| Each press counts twice | Install HidHide, restart the PC, turn on **Pengaturan › Sembunyikan kontroler asli dari game** (Settings › Hide the original controller from games) |
| Character drifts | Raise **Deadzone stik** (Stick deadzone) |
| Controller vibrates and you do not want it to | Turn off **Getaran** (Vibration) on its card |
| Controller still invisible after a crash | Sign out and in, or start Rs Controller again |
| Something else | **Pengaturan › Salin laporan** (Settings › Copy report) and include the text |

ViGEmBus was archived by its author in 2023. The last version (1.22) still supports Windows 10/11 but gets no updates. Some online games' anti-cheat systems may object to virtual controllers.

## Development

Works from an Apple silicon Mac; the Windows exe is cross-compiled. Needs the .NET 10 SDK and `brew install rustup llvm` (`just` is optional: every recipe is one line).

```bash
scripts/setup.sh      # just setup    build tools (cargo-xwin, BoltFFI CLI) and SDL3, once
just test             # core tests, and the engine against simulated controllers
scripts/preview.sh    # just preview  the app on this Mac with a simulated controller
scripts/windows.sh    # just windows  dist/RsController.exe
```

- The scripts use rustup's `cargo`; Homebrew's `rust` formula has no Windows target.
- After a change to `Event`, `Effect` or `ViewModel`, run `scripts/generate.sh`. `Windows/generated/` is build output.
- `boltffi` in `Cargo.toml` and the installed `boltffi_cli` must be the same version; `facet` must match the one `crux_core` uses. This project uses BoltFFI 0.33 because C# needs it. Its CLI is in `.tools/`, so it does not replace the 0.29 the other Rs apps pin.
- `Event::Engine` is internal and must stay the **last** variant.
- Theme and icons: edit `design/tokens.json` or `Windows/tools/lucide-icons.txt`, then run `Windows/tools/gen_theme.py` or `gen_lucide.py`. App icon: `design/brand/generate_icons.py` (needs `rsvg-convert`).
- Settings are in `%AppData%\RsController`. The format is the one of version 0.1.

`shared/assets/gamecontrollerdb.txt` comes from [SDL_GameControllerDB](https://github.com/mdqinc/SDL_GameControllerDB) (zlib licence). Geist is under the OFL, Lucide under the ISC licence.
