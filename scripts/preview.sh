#!/bin/sh
# Runs the app on this Mac with a simulated controller.
. "$(dirname "$0")/env.sh"
scripts/generate.sh
cargo build -q -p shared
RS_VIRTUAL_CONTROLLER_DEMO=1 dotnet run --project Windows
