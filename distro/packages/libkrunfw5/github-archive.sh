#!/usr/bin/env bash
# makepkg's download agent for libkrunfw5's sources (lot L-40, PKGBUILD's DLAGENTS): GitHub's
# archive of a tag by curl and, when GitHub keeps answering 429 to the CI's machines (the kernel's
# archive is made on demand and throttled), the same archive made from a shallow clone of the
# tag. `git archive | gzip -n` gives the bytes GitHub serves: makepkg checks them against the
# PKGBUILD's sha256sums either way.
#
# github-archive.sh OUT URL
set -euo pipefail
out=$1 url=$2

if curl -qgb "" -fL --retry 4 --retry-delay 20 --retry-all-errors -o "$out" "$url"; then
    exit 0
fi
re='^https://github\.com/([^/]+)/([^/]+)/archive/refs/tags/(.+)\.tar\.gz$'
if [[ ! $url =~ $re ]]; then
    exit 1
fi
owner=${BASH_REMATCH[1]} repo=${BASH_REMATCH[2]} tag=${BASH_REMATCH[3]}
printf 'github-archive: %s refused, %s cloned at %s instead\n' "$url" "$repo" "$tag" >&2
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
for try in 1 2 3; do
    if git clone --quiet --bare --depth 1 --branch "$tag" \
        "https://github.com/$owner/$repo.git" "$work/repo.git"; then
        break
    fi
    rm -rf "$work/repo.git"
    if [[ $try == 3 ]]; then
        exit 1
    fi
    sleep 60
done
# GitHub's prefix: the repository, then the tag without its « v ».
git -C "$work/repo.git" archive --format=tar --prefix="$repo-${tag#v}/" "$tag" | gzip -cn >"$out"
