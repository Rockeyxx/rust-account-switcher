#!/bin/bash
# Prints the work folder of this checkout. Each branch has its own, because Wine and the recordings
# write into it. It is outside the repository and on the disk, because /tmp is often in RAM.
set -euo pipefail
branch=$(git -C "$(dirname "$0")" branch --show-current)
echo "${XDG_CACHE_HOME:-$HOME/.cache}/raswitcher-port/${branch:-no-branch}"
