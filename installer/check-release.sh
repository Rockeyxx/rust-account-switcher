#!/bin/bash
# Stops a release that cannot become a good one, before the long build:
#
#   installer/check-release.sh v1.2.3
#
# The tag has to be the version in Cargo.toml, and both public keys for updates have to be there.
set -euo pipefail
cd "$(dirname "$0")/.."
stop() { echo "check-release.sh: $*" >&2; exit 1; }

[ $# -eq 1 ] || stop "usage: installer/check-release.sh <tag>"
# The first version in this file is the one of the workspace. installer.yml reads it the same way.
version=$(sed -n 's/^version[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' Cargo.toml | head -1)
[ "$1" = "v$version" ] || stop "the tag is $1, but Cargo.toml has version $version"

tests=$(cat crates/app/tests/update/*.pub)
first=
for file in crates/app/assets/update.pub crates/app/assets/update-spare.pub; do
  [ -f "$file" ] || stop "$file is missing, so nobody could install the next update"
  key=$(sed -n 2p "$file")
  # The program minisign makes only keys of the kind Ed25519. Such a key has 42 bytes and always begins with "Ed".
  [[ $key =~ ^RW[A-Za-z0-9+/]{54}$ ]] || stop "$file has no key in its second line"
  [[ $tests != *"$key"* ]] || stop "$file is a key of the tests"
  [ "$key" != "$first" ] || stop "both keys are the same"
  first=$key
done
echo "Version $version and both keys are there."
