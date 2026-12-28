# Rs Virtual Controller: Rust core (Crux) + Windows shell (Avalonia)

export RS_ROOT := justfile_directory()

default: test

# install the build tools and SDL3 (once)
setup:
    scripts/setup.sh

# core unit tests, and the engine against simulated controllers
test:
    . scripts/env.sh && cargo test -p shared -p windows-devices

# lint the core for macOS and Windows
lint:
    . scripts/env.sh && cargo fmt --all --check && cargo clippy -p shared --all-targets
    . scripts/env.sh && XWIN_ARCH=x86_64 cargo xwin clippy -p shared --lib -p rs-virtual-controller-helper -p windows-devices --target x86_64-pc-windows-msvc

# C# bindings and types; after any change to Event, Effect or ViewModel
generate:
    scripts/generate.sh

# run on this Mac with a simulated controller
preview:
    scripts/preview.sh

# set the version everywhere: just bump patch|minor|major|<x.y.z>
bump version:
    scripts/bump.sh {{version}}

# the installer, dist/RsVirtualController-Setup-<version>.exe
windows:
    scripts/windows.sh

# the Mac app, dist/RsVirtualController-<version>-macos-arm64.dmg
macos:
    scripts/macos.sh

# THIRD_PARTY_NOTICES.md, after a change of dependencies; the builds do it too
notices:
    scripts/notices.py

# app icons from design/brand/rs-mark.svg
icons:
    python3 design/brand/generate_icons.py

# remove all build output
clean:
    cargo clean
    rm -rf Windows/bin Windows/obj Windows/generated
