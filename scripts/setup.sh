#!/bin/sh
# Once per computer: the build tools and SDL3. Needs rustup, the .NET 10 SDK and LLVM (brew install rustup llvm makensis).
. "$(dirname "$0")/env.sh"
rustup toolchain install stable --profile minimal --component clippy,rustfmt,llvm-tools --target x86_64-pc-windows-msvc
command -v cargo-xwin >/dev/null || cargo install cargo-xwin --locked
# The CLI and the crate must be the exact same version.
version=$(sed -n 's/^boltffi = "=\(.*\)"/\1/p' Cargo.toml)
[ "$(boltffi --version 2>/dev/null)" = "boltffi $version" ] || cargo install boltffi_cli --version "$version" --locked --root .tools

# SDL3 comes from the NuGet package the first version used, so its behaviour stays the one tested on Windows.
sdl=2026.1217.0
temp=$(mktemp -d)
trap 'rm -rf "$temp"' EXIT
curl -sfL "https://api.nuget.org/v3-flatcontainer/ppy.sdl3-cs/$sdl/ppy.sdl3-cs.$sdl.nupkg" -o "$temp/sdl.zip"
unzip -q "$temp/sdl.zip" 'runtimes/*' -d "$temp"
mkdir -p shared/native/osx-arm64 shared/native/win-x64
# Named after its install name, which is what the core links to.
cp "$temp/runtimes/osx-arm64/native/libSDL3.dylib" shared/native/osx-arm64/libSDL3.0.dylib
ln -sf libSDL3.0.dylib shared/native/osx-arm64/libSDL3.dylib
cp "$temp/runtimes/win-x64/native/SDL3.dll" shared/native/win-x64/
# An import library, so the linker can use the DLL.
llvm=$(brew --prefix llvm)/bin
(echo "LIBRARY SDL3.dll"; echo EXPORTS; "$llvm/llvm-readobj" --coff-exports shared/native/win-x64/SDL3.dll | awk '/Name: SDL_/{print "  "$2}') > "$temp/SDL3.def"
"$llvm/llvm-dlltool" -m i386:x86-64 -d "$temp/SDL3.def" -l shared/native/win-x64/SDL3.lib
echo "Ready."
