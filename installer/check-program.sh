#!/bin/bash
# Looks into a finished raswitcher.exe for what users must not get:
#
#   installer/check-program.sh target/release/raswitcher.exe
#   installer/check-program.sh --release target/release/raswitcher.exe
#
# With --release, both real keys for updates have to be in the program.
set -euo pipefail
stop() { echo "check-program.sh: $*" >&2; exit 1; }
# Whether this text is in the program. An error of grep must not count as "no".
has() {
  local found=0
  grep -a -q -F "${@:2}" -- "$1" "$program" || found=$?
  [ "$found" -le 1 ] || stop "the program cannot be searched"
  return "$found"
}

release=
if [ "${1:-}" = --release ]; then
  release=yes
  shift
fi
{ [ $# -eq 1 ] && [ -f "$1" ] && [ -r "$1" ]; } || stop "usage: installer/check-program.sh [--release] <raswitcher.exe>"
program=$(realpath "$1")
cd "$(dirname "$0")/.."

! has vcruntime -i || stop "it needs a Visual C++ package from Microsoft"
# RASWITCHER_UPDATE_KEY would let anybody on the PC choose whose updates count.
! has RASWITCHER_ || stop "it reads variables that are only for tests"
for file in crates/app/tests/update/*.pub; do
  ! has "$(sed -n 2p "$file")" || stop "it accepts updates with a key of the tests, $file"
done
if [ "$release" ]; then
  # `Source::of_this_build` in crates/app/src/update.rs puts them there.
  for file in crates/app/assets/update.pub crates/app/assets/update-spare.pub; do
    key=$(sed -n 2p "$file")
    { [ "$key" ] && has "$key"; } || stop "the key of $file is not in the program"
  done
fi
echo "raswitcher.exe has nothing that users must not get."
