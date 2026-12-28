#!/bin/sh
# Builds dist/RsController.exe for 64-bit Windows, from macOS.
. "$(dirname "$0")/env.sh"
scripts/generate.sh
XWIN_ARCH=x86_64 cargo xwin build -q -p shared --lib --release --target x86_64-pc-windows-msvc
dotnet publish Windows -c Release -r win-x64 --self-contained --nologo -v q -o dist \
  -p:PublishSingleFile=true -p:IncludeNativeLibrariesForSelfExtract=true \
  -p:EnableCompressionInSingleFile=true -p:DebugType=none
# Debug symbols of bundled libraries; about 100 MB and not needed to run.
rm -f dist/*.pdb
ls -lh dist/RsController.exe
