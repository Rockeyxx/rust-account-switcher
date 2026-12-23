#!/bin/bash
# Signs the installer of a draft release. The owner runs this on their own PC:
#
#   installer/sign.sh v1.2.3 ~/keys/raswitcher.key
#
# Needs: git, minisign, and gh with the owner's login. minisign asks for the password of the key.
#
# Before it signs, the installer in the draft has to be the one that the workflow Release has built
# from this PC's own tag. After that, the signature has to fit one of the two public keys of that
# version. Only then is it uploaded. The key is read by minisign alone, and nothing else leaves this
# PC. The release stays a draft, and the owner publishes it on GitHub.
set -euo pipefail

repo=Rockeyxx/rust-account-switcher
stop() { echo "sign.sh: $*" >&2; echo "sign.sh: no signature was uploaded" >&2; exit 1; }
lines() { awk 'NF { n++ } END { print n + 0 }' <<<"$1"; }

[ $# -eq 2 ] || stop "usage: installer/sign.sh <tag> <file with the secret key>"
[[ $1 =~ ^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]] || stop "$1 is not a tag like v1.2.3"
for tool in gh git minisign sha256sum; do
  command -v "$tool" >/dev/null || stop "$tool is missing"
done
tag=$1
[ -f "$2" ] || stop "there is no file with the key at this place"
key=$(realpath "$2")
version=${tag#v}
name=RASwitcher-$version-setup.exe
comment="version:$version file:$name"

cd "$(dirname "$0")/.."
case $key in
  "$(git rev-parse --show-toplevel)"/*) stop "the key is inside the repository, where git could take it along" ;;
esac
commit=$(git rev-parse --verify --quiet "refs/tags/$tag^{commit}") || stop "this PC has no tag $tag"

umask 077
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
for file in update update-spare; do
  git show "$commit:crates/app/assets/$file.pub" >"$work/$file.pub" 2>/dev/null ||
    stop "version $version has no key $file.pub"
done

# The one draft of this tag, as "id<tab>true".
draft() {
  local found
  found=$(gh api "repos/$repo/releases?per_page=100" \
    --jq ".[] | select(.tag_name == \"$tag\") | [.id, .draft] | @tsv" --paginate) || stop "GitHub does not list the releases"
  [ "$(lines "$found")" -eq 1 ] || stop "there are $(lines "$found") releases for $tag, and it has to be one"
  [ "${found#*$'\t'}" = true ] || stop "the release $tag is not a draft"
  echo "${found%$'\t'*}"
}
# The number of the installer in this draft. A signature must not be there yet.
asset() {
  local files found
  files=$(gh api "repos/$repo/releases/$1/assets" --jq '.[] | [.id, .name] | @tsv') ||
    stop "GitHub does not list the files of the draft"
  named() { awk -F'\t' -v name="$1" '$2 == name { print $1 }' <<<"$files"; }
  [ -z "$(named "$name.minisig")" ] || stop "the draft has a signature already"
  found=$(named "$name")
  [ "$(lines "$found")" -eq 1 ] || stop "the draft has no $name"
  echo "$found"
}
release=$(draft)
installer=$(asset "$release")

# What the build has printed. It has to be the build of the same commit that this PC knows.
runs=$(gh api "repos/$repo/actions/workflows/release.yml/runs?event=push&head_sha=$commit" \
  --jq ".workflow_runs[] | select(.head_branch == \"$tag\" and .conclusion == \"success\") | .id") ||
  stop "GitHub does not list the builds"
[ "$(lines "$runs")" -eq 1 ] || stop "there are $(lines "$runs") finished builds of $tag from the commit on this PC, and it has to be one"
gh run view "$runs" --repo "$repo" --log >"$work/log" || stop "the log of the build cannot be read"
printed=$(sed -n 's/^.* Installer SHA-256: \([0-9a-f]\{64\}\)\r\{0,1\}$/\1/p' "$work/log" | sort -u)
[ "$(lines "$printed")" -eq 1 ] || stop "the log of the build does not name one SHA-256"

gh api "repos/$repo/releases/assets/$installer" -H "Accept: application/octet-stream" >"$work/$name" ||
  stop "the installer cannot be downloaded"
actual=$(sha256sum "$work/$name" | cut -d' ' -f1)
[ "$actual" = "$printed" ] || stop "the installer is not the one of the build
  built:      $printed
  downloaded: $actual"

echo "$name"
echo "  commit:  $commit"
echo "  SHA-256: $actual"
minisign -S -s "$key" -m "$work/$name" -x "$work/$name.minisig" \
  -c "signature of $name" -t "$comment" || stop "minisign has not signed it"

# With the public keys of the program and not with that of the secret key, which could be a wrong one.
signer=
for file in update update-spare; do
  if signed=$(minisign -V -H -Q -p "$work/$file.pub" -m "$work/$name" -x "$work/$name.minisig" 2>/dev/null); then
    [ "$signed" = "$comment" ] || stop "the signature is for something else"
    signer=$file
  fi
done
[ "$signer" ] || stop "this key is not one of the two in version $version"
echo "Signed with the key that belongs to $signer.pub."

# Typing the password can take a while.
[ "$(draft)" = "$release" ] && [ "$(asset "$release")" = "$installer" ] || stop "the draft has changed meanwhile"
gh release upload "$tag" "$work/$name.minisig" --repo "$repo" || {
  echo "sign.sh: GitHub did not confirm the signature. Look whether it is in the draft." >&2
  exit 1
}
echo "The signature is in the draft. Look at the release on GitHub and publish it there."
