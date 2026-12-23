#!/bin/bash
# Tests sign.sh, check-release.sh and check-program.sh:
#
#   installer/scripts-test.sh
#
# Everything happens in a temporary folder, with a repository, keys and a GitHub that are made up. The
# stand-in for gh only reads and writes files there, so nothing reaches the real GitHub.
# Needs: git, jq, minisign.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
for tool in git jq minisign; do
  command -v "$tool" >/dev/null || { echo "scripts-test.sh: $tool is missing" >&2; exit 2; }
done
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
tests=0 failed=0
name=RASwitcher-1.2.3-setup.exe

mkdir "$root/bin" "$root/keys"
for key in main spare stranger test; do
  minisign -G -W -p "$root/keys/$key.pub" -s "$root/keys/$key.key" >/dev/null
done
cat >"$root/bin/gh" <<'GH'
#!/bin/bash
set -euo pipefail
echo "$*" >>"$HUB/calls"
[ ! -e "$HUB/fails" ] || ! grep -q -F -f "$HUB/fails" <<<"$*" || exit 1
case "$1 $2" in
  "api repos/Rockeyxx/rust-account-switcher/releases?per_page=100") file=releases ;;
  "api repos/Rockeyxx/rust-account-switcher/releases/7/assets") file=assets ;;
  "api repos/Rockeyxx/rust-account-switcher/actions/workflows/release.yml/runs?event=push&head_sha="*)
    jq "{workflow_runs: [.workflow_runs[] | select(.head_sha == \"${2##*=}\")]}" "$HUB/runs" >"$HUB/of_commit"
    file=of_commit ;;
  "api repos/Rockeyxx/rust-account-switcher/releases/assets/9") exec cat "$HUB/installer" ;;
  "run view") [ "$3" = 5 ] && exec cat "$HUB/log" ;;
  "release upload") [ "$3" = v1.2.3 ] && exec cp "$4" "$HUB/uploaded/" ;;
esac
[ "$3" = --jq ]
exec jq -r "$4" "$HUB/$file"
GH
chmod +x "$root/bin/gh"
export PATH=$root/bin:$PATH GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_SYSTEM=/dev/null
export GIT_AUTHOR_NAME=test GIT_AUTHOR_EMAIL=test@example.com
export GIT_COMMITTER_NAME=test GIT_COMMITTER_EMAIL=test@example.com

printed() { echo "build / installer	Build installer	2026-12-23T10:00:00.0000000Z Installer SHA-256: $1"; }

# A new repository with the tag v1.2.3, and the draft that the workflow has made of it.
fresh() {
  rm -rf "$root/repo" "$root/hub"
  export HUB=$root/hub
  mkdir -p "$root/repo/installer" "$root/repo/crates/app/assets" "$root/repo/crates/app/tests/update" "$HUB/uploaded"
  cd "$root/repo"
  cp "$here"/{sign,check-release,check-program}.sh installer/
  cp "$root/keys/main.pub" crates/app/assets/update.pub
  cp "$root/keys/spare.pub" crates/app/assets/update-spare.pub
  cp "$root/keys/test.pub" crates/app/tests/update/main.pub
  printf '[workspace.package]\nversion = "1.2.3"\n\n[workspace.dependencies]\nversion = "9.9.9"\n' >Cargo.toml
  git init -q
  git add -A
  git commit -q -m one
  git tag v1.2.3
  echo "the installer of 1.2.3" >"$HUB/installer"
  echo '[{"id": 7, "tag_name": "v1.2.3", "draft": true}, {"id": 6, "tag_name": "v1.2.2", "draft": false}]' >"$HUB/releases"
  echo "[{\"id\": 9, \"name\": \"$name\"}]" >"$HUB/assets"
  runs v1.2.3 success
  {
    # GitHub also shows the command itself in the log.
    # shellcheck disable=SC2016
    printf 'build / installer\tBuild installer\t2026-12-23T10:00:00.0000000Z \e[36;1mWrite-Host "Installer SHA-256: $hash"\e[0m\n'
    printed "$(sha256sum "$HUB/installer" | cut -d' ' -f1)"
  } >"$HUB/log"
}
runs() {
  echo "{\"workflow_runs\": [{\"id\": 5, \"head_branch\": \"$1\", \"conclusion\": \"$2\", \"head_sha\": \"$(git rev-parse HEAD)\"}]}" >"$HUB/runs"
}

# check <what> <expected text> <exit code> <command...>
check() {
  local what=$1 text=$2 code=$3 got=0 said
  shift 3
  said=$("$@" 2>&1 </dev/null) || got=$?
  tests=$((tests + 1))
  if [ "$got" != "$code" ] || [[ $said != *"$text"* ]]; then
    failed=$((failed + 1))
    printf 'FAILED: %s (exit %s)\n%s\n\n' "$what" "$got" "$said"
  fi
  # Nothing of a secret key may ever be printed.
  for key in "$root"/keys/*.key; do
    [[ $said != *"$(sed -n 2p "$key")"* ]] || { failed=$((failed + 1)); echo "FAILED: $what prints a key"; }
  done
}
signs() {
  check "$1" "The signature is in the draft" 0 installer/sign.sh v1.2.3 "$root/keys/$2.key"
  if ! minisign -V -H -q -p "$root/keys/$2.pub" -m "$HUB/installer" -x "$HUB/uploaded/$name.minisig" ||
    ! grep -q -x "trusted comment: version:1.2.3 file:$name" "$HUB/uploaded/$name.minisig"; then
    failed=$((failed + 1))
    echo "FAILED: $1, the uploaded signature is wrong"
  fi
}
refuses() {
  local key=${3:-main}
  check "$1" "$2" 1 installer/sign.sh v1.2.3 "$root/keys/$key.key"
  [ -z "$(ls -A "$HUB/uploaded")" ] || { failed=$((failed + 1)); echo "FAILED: $1, but it was uploaded"; }
}

# sign.sh

fresh; signs "the first key" main
fresh; signs "the spare key" spare
[ "$(grep -c "^release " "$HUB/calls")" = 1 ] || { failed=$((failed + 1)); echo "FAILED: more than one change on GitHub"; }

fresh; refuses "another key" "not one of the two in version 1.2.3" stranger
fresh; echo x >>"$HUB/installer"; refuses "a changed installer" "not the one of the build"
fresh; echo '[{"id": 7, "tag_name": "v1.2.3", "draft": false}]' >"$HUB/releases"
refuses "a published release" "is not a draft"
fresh; echo '[]' >"$HUB/releases"; refuses "no release" "there are 0 releases"
fresh; jq '. + [.[0] | .id = 8]' "$HUB/releases" >"$HUB/new"; mv "$HUB/new" "$HUB/releases"
refuses "two drafts" "there are 2 releases"
fresh; echo '[]' >"$HUB/assets"; refuses "no installer" "the draft has no $name"
fresh; echo "[{\"id\": 9, \"name\": \"$name\"}, {\"id\": 10, \"name\": \"$name.minisig\"}]" >"$HUB/assets"
refuses "a signature that is there" "has a signature already"
fresh; runs v1.2.3 failure; refuses "a failed build" "there are 0 finished builds"
fresh; runs main success; refuses "a build of something else" "there are 0 finished builds"
fresh; git commit -q --allow-empty -m two; git tag -f v1.2.3 >/dev/null
refuses "a build of another commit" "there are 0 finished builds"
fresh; : >"$HUB/log"; refuses "a log without a number" "does not name one SHA-256"
fresh; printed "$(printf '0%.0s' {1..64})" >>"$HUB/log"; refuses "a log with two numbers" "does not name one SHA-256"
while IFS='|' read -r call text; do
  fresh; echo "$call" >"$HUB/fails"; refuses "GitHub fails at $call" "$text"
done <<'CALLS'
releases?per_page|GitHub does not list the releases
releases/7/assets|GitHub does not list the files of the draft
release.yml/runs|GitHub does not list the builds
run view|the log of the build cannot be read
releases/assets/9|the installer cannot be downloaded
release upload|GitHub did not confirm the signature
CALLS
fresh; git tag -d v1.2.3 >/dev/null; refuses "no tag on this PC" "this PC has no tag"
fresh; git rm -q crates/app/assets/update-spare.pub; git commit -q -m two; git tag -f v1.2.3 >/dev/null
refuses "a version without the spare key" "has no key update-spare.pub"
# The keys of the tag count, and not what lies in the folder.
fresh; cp "$root/keys/stranger.pub" crates/app/assets/update.pub
refuses "a changed public key" "not one of the two in version 1.2.3" stranger

# minisign with something in between: a line of bash that runs before it, with its arguments in "$@".
real=$(command -v minisign)
with() {
  printf '#!/bin/bash\n%s\nexec %q "$@"\n' "$1" "$real" >"$root/bin/minisign"
  chmod +x "$root/bin/minisign"
  hash -r
}
# shellcheck disable=SC2016
{
  # Somebody publishes the release while the owner types the password.
  fresh; with '[ "$1" != -S ] || sed -i s/true/false/ "$HUB/releases"'
  refuses "a draft that is published meanwhile" "is not a draft"
  fresh; with '[ "$1" != -S ] || exit 1'; refuses "a wrong password" "minisign has not signed it"
  fresh; with '[ "$1" != -S ] || set -- "$@" -l'; refuses "the old kind of signature" "not one of the two"
  fresh; with '[ "$1" != -S ] || set -- "$@" -t version:1.2.4'
  refuses "a signature for another version" "the signature is for something else"
}
rm "$root/bin/minisign"; hash -r

fresh; cp "$root/keys/main.key" secret.key
check "a key in the repository" "the key is inside the repository" 1 installer/sign.sh v1.2.3 secret.key
check "a key that is missing" "there is no file with the key" 1 installer/sign.sh v1.2.3 "$root/none"
for tag in 1.2.3 v1.2 v01.2.3 v1.2.3-beta 'v1.2.3"' "" --help; do
  check "the tag '$tag'" "is not a tag like v1.2.3" 1 installer/sign.sh "$tag" "$root/keys/main.key"
done
check "no arguments" "usage" 1 installer/sign.sh
[ ! -e "$HUB/calls" ] || { failed=$((failed + 1)); echo "FAILED: gh was called for nothing"; }

# check-release.sh

release() { check "$1" "$2" "$3" installer/check-release.sh "${4:-v1.2.3}"; }
fresh; release "a good release" "both keys are there" 0
check "no tag" "usage" 1 installer/check-release.sh
release "another version" "but Cargo.toml has version 1.2.3" 1 v1.2.4
printf 'version="9.9.9"\n' | cat - Cargo.toml >new; mv new Cargo.toml
release "another version before it" "but Cargo.toml has version 9.9.9" 1
fresh; release "no v" "but Cargo.toml has version 1.2.3" 1 1.2.3
rm crates/app/assets/update-spare.pub; release "no spare key" "update-spare.pub is missing" 1
cp crates/app/assets/update.pub crates/app/assets/update-spare.pub; release "the same key twice" "both keys are the same" 1
cp "$root/keys/test.pub" crates/app/assets/update-spare.pub; release "a key of the tests" "is a key of the tests" 1
echo "untrusted comment: x" >crates/app/assets/update-spare.pub; release "an empty key" "has no key in its second line" 1

# check-program.sh

program() { check "$1" "$2" "$3" installer/check-program.sh "${@:4}" "$root/raswitcher.exe"; }
of() { sed -n 2p "$root/keys/$1.pub"; }
fresh
printf 'MZ\0%s\0%s\0' "$(of main)" "$(of spare)" >"$root/raswitcher.exe"
program "a program with both keys" "nothing that users must not get" 0 --release
printf 'MZ\0%s\0' "$(of main)" >"$root/raswitcher.exe"
program "a program without the spare key" "update-spare.pub is not in the program" 1 --release
printf 'MZ\0' >"$root/raswitcher.exe"
program "a program without keys" "update.pub is not in the program" 1 --release
program "a program without keys that is no release" "nothing that users must not get" 0
printf 'MZ\0RASWITCHER_UPDATE_KEY\0' >"$root/raswitcher.exe"; program "variables for tests" "variables that are only for tests" 1
printf 'MZ\0VCRUNTIME140.dll\0' >"$root/raswitcher.exe"; program "Visual C++" "needs a Visual C++ package" 1
printf 'MZ\0%s\0' "$(of test)" >"$root/raswitcher.exe"; program "the key of the tests" "with a key of the tests" 1
printf '#!/bin/bash\nexit 2\n' >"$root/bin/grep"; chmod +x "$root/bin/grep"; hash -r
program "a program that cannot be searched" "the program cannot be searched" 1
rm "$root/bin/grep" "$root/raswitcher.exe"; hash -r
program "no program" "usage" 1

echo "$tests checks, $failed failed"
[ "$failed" = 0 ]
