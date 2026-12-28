#!/bin/sh
# Writes the licence of this app and everyone else's into one file, which is shipped with the app.
# Usage: scripts/licences.sh <file>
. "$(dirname "$0")/env.sh"
scripts/notices.py
{ cat LICENSE; echo; cat THIRD_PARTY_NOTICES.md; } >"$1"
