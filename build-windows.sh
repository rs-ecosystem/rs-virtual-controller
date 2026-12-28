#!/bin/sh
# Builds dist/RsController.exe for 64-bit Windows. Works from macOS, Linux or Windows (Git Bash).
set -e
cd "$(dirname "$0")"
dotnet publish src/RsController.App -c Release -r win-x64 --self-contained \
  -p:PublishSingleFile=true -p:IncludeNativeLibrariesForSelfExtract=true \
  -p:EnableCompressionInSingleFile=true -p:DebugType=none -o dist --nologo
# Debug symbols of bundled libraries; about 100 MB and not needed to run.
rm -f dist/*.pdb
