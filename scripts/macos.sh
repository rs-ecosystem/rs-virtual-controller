#!/bin/sh
# Builds dist/RsVirtualController-<version>-macos-arm64.dmg, for Macs with Apple silicon.
#
# It is signed ad hoc unless RS_SIGN_IDENTITY names a "Developer ID Application" certificate. Only
# with one, and notarized, does macOS open a downloaded copy without asking.
. "$(dirname "$0")/env.sh"
scripts/generate.sh
version=$(scripts/version.sh)
# Without the folders of whoever builds it.
RUSTFLAGS="--remap-path-prefix=$HOME=~" cargo build -q -p shared --lib --release
files=target/macos/files
app="target/macos/Rs Virtual Controller.app"
rm -rf target/macos
dotnet publish Windows -c Release -r osx-arm64 --self-contained --nologo -v q -o $files \
  -p:PublishSingleFile=true -p:DebugType=none
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
# The program, and the libraries that it loads from beside it.
cp $files/RsVirtualController $files/*.dylib "$app/Contents/MacOS/"
# Beside it is enough; the other place only exists where it was built.
install_name_tool -delete_rpath "$PWD/shared/native/osx-arm64" "$app/Contents/MacOS/libshared.dylib"
cp macos/icon.icns "$app/Contents/Resources/"
scripts/licences.sh "$app/Contents/Resources/Licences.txt"
sed "s/@VERSION@/$version/" macos/Info.plist >"$app/Contents/Info.plist"

identity=${RS_SIGN_IDENTITY:--}
options=
[ "$identity" = - ] || options="--options runtime --timestamp"
# shellcheck disable=SC2086 # several options
for library in "$app"/Contents/MacOS/*.dylib; do
  codesign --force $options --sign "$identity" "$library"
done
# .NET compiles its code while it runs, which the hardened runtime only allows when asked.
# shellcheck disable=SC2086
codesign --force $options --entitlements macos/entitlements.plist --sign "$identity" "$app"
codesign --verify --deep --strict "$app"

dmg=dist/RsVirtualController-$version-macos-arm64.dmg
mkdir -p dist target/macos/disk
cp -R "$app" target/macos/disk/
ln -s /Applications target/macos/disk/Applications
rm -f "$dmg"
hdiutil create -quiet -volname "Rs Virtual Controller" -srcfolder target/macos/disk -format ULMO "$dmg"
ls -lh "$dmg"
