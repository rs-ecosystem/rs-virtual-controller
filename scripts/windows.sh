#!/bin/sh
# Builds the installer for 64-bit Windows, dist/RsVirtualController-Setup-<version>.exe, from macOS.
. "$(dirname "$0")/env.sh"
scripts/generate.sh
export XWIN_ARCH=x86_64
target=x86_64-pc-windows-msvc
# The helper service goes inside the core, which installs it when the player agrees.
cargo xwin build -q -p rs-virtual-controller-helper --release --target $target
RS_HELPER_EXE="$PWD/target/$target/release/rs-virtual-controller-helper.exe"
export RS_HELPER_EXE
cargo xwin build -q -p shared --lib --release --target $target
app=target/$target/app
rm -rf "$app"
dotnet publish Windows -c Release -r win-x64 --self-contained --nologo -v q -o "$app" \
  -p:PublishSingleFile=true -p:IncludeNativeLibrariesForSelfExtract=true \
  -p:EnableCompressionInSingleFile=true -p:DebugType=none
version=$(scripts/version.sh)
licences=$PWD/target/$target/Licences.txt
scripts/licences.sh "$licences"
# Notepad on Windows shows it right with this mark and these line ends.
printf '\357\273\277' | cat - "$licences" | sed 's/$/\r/' >"$licences.windows"
mkdir -p dist
# makensis crashes on macOS without a UTF-8 locale.
LC_ALL=en_US.UTF-8 makensis -V2 -INPUTCHARSET UTF8 "-DVERSION=$version" "-DAPP=$PWD/$app/RsVirtualController.exe" \
  "-DLICENCES=$licences.windows" \
  "-DOUTPUT=$PWD/dist/RsVirtualController-Setup-$version.exe" installer/installer.nsi
ls -lh "dist/RsVirtualController-Setup-$version.exe"
