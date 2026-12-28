#!/bin/sh
# Sets the version of everything: core, app, helper and installer.
# Usage: scripts/bump.sh patch|minor|major|<x.y.z>
. "$(dirname "$0")/env.sh"
old=$(scripts/version.sh)
major=${old%%.*}
patch=${old##*.}
minor=${old#*.}
minor=${minor%.*}
case "${1:-}" in
  patch) new=$major.$minor.$((patch + 1)) ;;
  minor) new=$major.$((minor + 1)).0 ;;
  major) new=$((major + 1)).0.0 ;;
  *) new=${1:-} ;;
esac
# Windows and the installer compare three plain numbers.
if ! printf '%s\n' "$new" | grep -Eqx '(0|[1-9][0-9]*)(\.(0|[1-9][0-9]*)){2}'; then
  echo "usage: scripts/bump.sh patch|minor|major|<x.y.z>   (now $old)" >&2
  exit 1
fi
for file in Cargo.toml shared/boltffi.toml; do
  sed "s/^version = \"$old\"\$/version = \"$new\"/" "$file" >"$file.new"
  mv "$file.new" "$file"
done
cargo update -q --workspace --offline # the lock file has it too
echo "$old -> $new"
