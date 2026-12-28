# Rs Controller 0.1 (C#, archived)

The first version of Rs Controller, written entirely in C#. It was replaced by the Rust version on
the [`main`](https://github.com/rs-ecosystem/rs-controller/tree/main) branch and is kept here for reference only.

| Path | Contents |
|---|---|
| `src/RsController.Core` | Controller input (SDL3), virtual pad (ViGEmBus), hiding (HidHide), layouts |
| `src/RsController.App` | Window and tray icon (Avalonia) |
| `tests/RsController.Tests` | Tests with simulated controllers |

```bash
dotnet test tests/RsController.Tests
./build-windows.sh    # dist/RsController.exe
```

`gamecontrollerdb.txt` comes from [SDL_GameControllerDB](https://github.com/mdqinc/SDL_GameControllerDB) (zlib licence).
