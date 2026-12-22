#!/bin/bash
# Makes port/work, the copy of TcNo that has only the functions of keep.txt. See port/README.md.
#
#   cut.sh [--if-old]     with --if-old only if a file in port/ has changed since the last time
set -euo pipefail
port=$(cd "$(dirname "$0")" && pwd)
tcno=$(dirname "$(git -C "$port" rev-parse --path-format=absolute --git-common-dir)")/reference/tcno
[ -e "$tcno/go.mod" ] || { echo "cut.sh: $tcno is missing. port/README.md tells how to clone it." >&2; exit 1; }

if [ "${1:-}" = --if-old ] && [ -e "$port/work/go.mod" ] &&
  [ -z "$(find "$port"/{cut,doors,stubs,keep.txt,stubs.txt,tests.txt} -newer "$port/work/go.mod" -print -quit)" ]; then
  exit 0
fi
rm -rf "$port/work"
go run -C "$port/cut" . "$tcno" "$port" "$port/work"
# rust-anything builds a program of its own around TcNo. It needs the go.mod files of more libraries
# than TcNo does, and the sandbox has no internet to get them.
(cd "$port/work" && go mod graph >/dev/null)
