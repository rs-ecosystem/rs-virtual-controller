#!/bin/sh
# Once per computer: the build tools and SDL3. Needs rustup, the .NET 10 SDK and LLVM (brew install rustup llvm makensis).
. "$(dirname "$0")/env.sh"
# With --sdl it only gets SDL3 for this Mac, which is enough to run the tests.
only=${1:-}
if [ "$only" != --sdl ]; then
  rustup toolchain install stable --profile minimal --component clippy,rustfmt,llvm-tools --target x86_64-pc-windows-msvc
  command -v cargo-xwin >/dev/null || cargo install cargo-xwin --locked
  # The CLI and the crate must be the exact same version.
  version=$(sed -n 's/^boltffi = "=\(.*\)"/\1/p' Cargo.toml)
  [ "$(boltffi --version 2>/dev/null)" = "boltffi $version" ] || cargo install boltffi_cli --version "$version" --locked --root .tools
fi

# SDL3 comes from the NuGet package the first version used, so its behaviour stays the one tested on Windows.
sdl=2026.1217.0
temp=$(mktemp -d)
trap 'rm -rf "$temp"' EXIT
curl -sfL "https://api.nuget.org/v3-flatcontainer/ppy.sdl3-cs/$sdl/ppy.sdl3-cs.$sdl.nupkg" -o "$temp/sdl.zip"
unzip -q "$temp/sdl.zip" 'runtimes/*' -d "$temp"
mkdir -p shared/native/osx-arm64 shared/native/win-x64
# Named after its install name, which is what the core links to.
mac=shared/native/osx-arm64
cp "$temp/runtimes/osx-arm64/native/libSDL3.dylib" $mac/libSDL3.0.dylib
ln -sf libSDL3.0.dylib $mac/libSDL3.dylib
# On macOS SDL goes through macos/hid.c, which passes everything else on to IOKit.
xcrun clang -dynamiclib -O2 -Wall -Werror -mmacosx-version-min=13.0 macos/hid.c -o $mac/libRsHid.dylib \
  -install_name @rpath/libRsHid.dylib -framework CoreFoundation -Wl,-reexport_framework,IOKit
install_name_tool -change /System/Library/Frameworks/IOKit.framework/Versions/A/IOKit \
  @rpath/libRsHid.dylib -add_rpath @loader_path $mac/libSDL3.0.dylib
codesign --force --sign - $mac/libSDL3.0.dylib
if [ "$only" = --sdl ]; then
  echo "Ready for the tests."
  exit
fi
cp "$temp/runtimes/win-x64/native/SDL3.dll" shared/native/win-x64/
# An import library, so the linker can use the DLL.
llvm=$(brew --prefix llvm)/bin
(echo "LIBRARY SDL3.dll"; echo EXPORTS; "$llvm/llvm-readobj" --coff-exports shared/native/win-x64/SDL3.dll | awk '/Name: SDL_/{print "  "$2}') > "$temp/SDL3.def"
"$llvm/llvm-dlltool" -m i386:x86-64 -d "$temp/SDL3.def" -l shared/native/win-x64/SDL3.lib
echo "Ready."
