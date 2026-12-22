#!/bin/bash
# Runs TcNo's tests in the cut copy, for Linux and for Windows at the same time.
#
#   test-cut.sh [Go packages...]     such as ./internal/steam. Without one, all of them
set -euo pipefail
port=$(cd "$(dirname "$0")" && pwd)
work=${RASWITCHER_WORK:-$("$port/work-folder.sh")}
[ $# -gt 0 ] || set -- ./...
"$port/cut.sh" --if-old

run() {
  local system=$1 folder=$work/test-cut/$1
  shift
  rm -rf "$folder" && mkdir -p "$folder" && cp -r "$port/work/." "$folder"
  GOOS=$system CGO_ENABLED=0 "$port/sandbox.sh" "$work" go -C "/work/test-cut/$system" test -v "$@" >"$folder.log" 2>&1 || true
  # `--- PASS` stands before every test and subtest that has passed.
  echo "$system: $(grep -c -- '--- PASS' "$folder.log") passed, $(grep -c -- '--- FAIL' "$folder.log") failed, log: $folder.log"
  grep -E -- '--- FAIL|^FAIL.*\[|^panic' "$folder.log" || true
}
run linux "$@" &
run windows "$@" &
wait
