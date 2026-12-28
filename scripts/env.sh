# Sourced by the other scripts: the pinned tools of this project.
set -eu
cd "${RS_ROOT:-$(dirname "$0")/..}"
# rustup's cargo knows the Windows target; Homebrew's `rust` formula does not.
[ -d /opt/homebrew/opt/rustup/bin ] && PATH="/opt/homebrew/opt/rustup/bin:$PATH"
PATH="$PWD/.tools/bin:$HOME/.cargo/bin:$PATH"
export PATH
