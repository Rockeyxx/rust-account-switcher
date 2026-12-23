#!/bin/bash
# Runs a command without the home folder and without the internet.
#
#   sandbox.sh <work folder> <command> [arguments...]
#   sandbox.sh --cargo <program.exe> [arguments...]
#
# TcNo's code deletes and replaces login files of real launchers, and rust-anything calls it with
# made-up inputs. Wine changes the file types of the desktop and links its folders to the real
# Desktop and Documents. In here, neither can reach the real ones.
#
# Inside, /repo is the repository (read only), /work is the work folder and the only place where
# files stay, and /home/test is an empty home folder. The user is called test and the PC sandbox, so
# that recordings never contain a real name. Windows programs start through Wine by
# themselves. Libraries have to be downloaded before, with `go mod download` and `cargo fetch`.
#
# The second form is Cargo's runner for x86_64-pc-windows-gnu, see .cargo/config.toml. The program
# starts in /repo/<folder of the package>, and its build folder is /target (read only).
# RASWITCHER_WORK names the work folder. Without it, port/work-folder.sh does.
#
# The first run in a work folder sets up Wine there, which takes about 30 seconds.
# After that, what a program changes in Wine's own folders stays in RAM and is gone at the end. Wine
# would otherwise write 4 MB of settings to the disk for each program. RASWITCHER_KEEP_WINE=1 keeps
# the changes, for example to install a Windows tool there.
# Needs: bubblewrap, wine, go. Uses rust-anything, Cargo's downloads and rustup if they are there.
set -euo pipefail

[ $# -ge 2 ] || { sed -n '2,6p' "$0" >&2; exit 2; }
for tool in bwrap wine go git; do
  command -v "$tool" >/dev/null || { echo "sandbox.sh: $tool is missing, nothing was started" >&2; exit 3; }
done
here=$(cd "$(dirname "$0")" && pwd)
repo=$(git -C "$here" rev-parse --show-toplevel)

target=()
start_in=/work
if [ "$1" = --cargo ]; then
  program=$(realpath "$2")
  shift 2
  # All of the build folder, because a test may start other programs from it.
  triple=x86_64-pc-windows-gnu
  case $program in
    */$triple/*) folder=${program%%/"$triple"/*}/$triple ;;
    *) folder=$(dirname "$program") ;;
  esac
  target=(--ro-bind "$folder" /target)
  # The app's own program, for the test that runs it. Cargo names the place of exactly this build.
  if [ -n "${CARGO_BIN_EXE_raswitcher:-}" ]; then
    target+=(--ro-bind "$CARGO_BIN_EXE_raswitcher" /app/raswitcher.exe
      --setenv CARGO_BIN_EXE_raswitcher 'Z:\app\raswitcher.exe')
  fi
  case $PWD/ in "$repo"/*) start_in=/repo${PWD#"$repo"} ;; esac
  set -- "${RASWITCHER_WORK:-$("$here/work-folder.sh")}" wine "/target${program#"$folder"}" "$@"
fi

mkdir -p "$1/cache/go" "$1/cache/home" "$1/cache/cargo" "$1/wine"
work=$(cd "$1" && pwd)
shift

args=(
  --ro-bind /usr /usr --symlink usr/lib /lib --symlink usr/lib64 /lib64
  --symlink usr/bin /bin --symlink usr/bin /sbin
  --ro-bind /etc /etc --proc /proc --dev /dev --tmpfs /tmp --tmpfs /run --tmpfs /home
  --ro-bind "$repo" /repo --bind "$work" /work
  --dir /home/test --bind "$work/cache/home" /home/test/.cache
  --ro-bind "$(go env GOMODCACHE)" /gomod
  --clearenv --setenv HOME /home/test --setenv USER test --setenv LANG C.UTF-8
  --setenv GOMODCACHE /gomod --setenv GOCACHE /work/cache/go --setenv GOPROXY off
  --setenv GOFLAGS -buildvcs=false
  --setenv CARGO_HOME /work/cache/cargo --setenv CARGO_NET_OFFLINE true
  --setenv WINEPREFIX /work/wine --setenv WINEDEBUG -all
  --setenv WINEDLLOVERRIDES "winemenubuilder.exe=d;mscoree=;mshtml="
)
path=/usr/bin

# Settings from outside that a caller may change, such as GOOS=windows.
for name in GOOS GOARCH CGO_ENABLED CARGO_BUILD_TARGET RUST_BACKTRACE; do
  [ -z "${!name:-}" ] || args+=(--setenv "$name" "${!name}")
done

tool=$(command -v rust-anything || echo "$HOME/.cargo/bin/rust-anything")
if [ -x "$tool" ]; then
  args+=(--ro-bind "$tool" /opt/bin/rust-anything)
  path=/opt/bin:$path
fi
registry=${CARGO_HOME:-$HOME/.cargo}/registry
if [ -d "$registry" ]; then
  mkdir -p "$work/cache/cargo/registry"
  args+=(--ro-bind "$registry" /work/cache/cargo/registry)
fi
version=$(sed -n 's/^channel = "\(.*\)"/\1/p' "$repo/rust-toolchain.toml")
toolchain=${RUSTUP_HOME:-$HOME/.rustup}/toolchains/$version-x86_64-unknown-linux-gnu
if [ -d "$toolchain" ]; then
  args+=(--ro-bind "$toolchain" /opt/rust)
  path=/opt/rust/bin:$path
fi

inside() {
  bwrap "${args[@]}" --ro-bind-data 9 /etc/passwd --setenv PATH "$path" \
    --unshare-net --unshare-pid --unshare-ipc --unshare-uts --hostname sandbox \
    --die-with-parent --new-session "$@" \
    9< <(printf 'root:x:0:0::/root:/bin/bash\ntest:x:%s:%s::/home/test:/bin/bash\n' "$(id -u)" "$(id -g)")
}

# Several commands may start at the same time in a new work folder. Only one sets up Wine. There is no
# screen, so Wine keeps its windows in memory.
if [ ! -e "$work/wine/ready-2" ]; then
  (
    flock 8
    if [ ! -e "$work/wine/ready-2" ]; then
      echo "sandbox.sh: setting up Wine in a new work folder, about 30 seconds" >&2
      inside --chdir /work bash -c 'wineboot -i 2>/dev/null
        wine reg add "HKCU\Software\Wine\Drivers" /v Graphics /d null /f >/dev/null 2>&1
        wineserver -w; test -s /work/wine/system.reg'
      touch "$work/wine/ready-2"
    fi
  ) 8>"$work/wine.lock"
fi

layer=()
[ -n "${RASWITCHER_KEEP_WINE:-}" ] || layer=(--overlay-src "$work/wine" --tmp-overlay /work/wine)

inside "${layer[@]}" "${target[@]}" --chdir "$start_in" "$@"
