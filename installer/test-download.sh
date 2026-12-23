#!/bin/bash
# Puts the download for the final tests together:
#
#   installer/test-download.sh <folder with the built programs> <new folder>
#
# The first folder has demo/raswitcher.exe, normal/raswitcher.exe and two installers. The one with the
# higher version gets a signature, as `sign.sh` makes it for a release. Its key is made here and belongs
# to this one download. The secret half stays in a temporary folder and is deleted at the end.
#
# Needs: minisign.
set -euo pipefail
stop() { echo "test-download.sh: $*" >&2; exit 1; }

[ $# -eq 2 ] || stop "usage: installer/test-download.sh <folder with the built programs> <new folder>"
[ ! -e "$2" ] || stop "$2 is there already"
parts=$(realpath "$1")
mkdir -p "$2/files"
download=$(realpath "$2")
cd "$(dirname "$0")"

mapfile -t setups < <(find "$parts" -maxdepth 1 -name 'RASwitcher-*-setup.exe' -printf '%f\n' | sort -V)
[ "${#setups[@]}" -eq 2 ] || stop "there have to be two installers, and not ${#setups[@]}"
name=${setups[1]}
version=${name#RASwitcher-}
version=${version%-setup.exe}

cp test.ps1 test.cmd TESTS.md "$download/"
cp -r "$parts/demo" "$parts/normal" "${setups[@]/#/$parts/}" "$download/files/"

secret=$(mktemp -d)
trap 'rm -rf "$secret"' EXIT
key=(-W -p "$download/files/test.pub" -s "$secret/test.key")
# The app knows only Ed25519. Version 2 of minisign makes such a key with -E, and older ones know no other.
minisign -G -E "${key[@]}" &>/dev/null || minisign -G "${key[@]}" >/dev/null
[[ $(sed -n 2p "$download/files/test.pub") == RW* ]] || stop "the key is not an Ed25519 key"
minisign -S -H -s "$secret/test.key" -m "$download/files/$name" -x "$download/files/$name.minisig" \
  -c "signature of $name" -t "version:$version file:$name" >/dev/null
minisign -V -H -Q -p "$download/files/test.pub" -m "$download/files/$name" -x "$download/files/$name.minisig" >/dev/null
# The second line of the key file is the secret itself.
! grep -r -q -F "$(sed -n 2p "$secret/test.key")" "$download" || stop "the secret key is in the download"
find "$download" -type f -printf '%P %s bytes\n' | sort
