#!/usr/bin/env bash
# Every migration of distro/update/migrations has a number of its own (lot Q-299): sherlockos-migrate
# refuses two with one number, and the image build fails on it. Two lots merged the same day each
# took 0016; this test, in `just test-update` and the `scripts` job of the CI, says so on the pull
# request instead of after the merge.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
dir="$here/../migrations"
duplicates="$(find "$dir" -maxdepth 1 -type f -name '[0-9][0-9][0-9][0-9]-*' -printf '%f\n' |
    cut -d- -f1 | sort | uniq -d)"
if [[ -n "$duplicates" ]]; then
    echo "test-migration-numbers: two migrations share a number: $duplicates" >&2
    exit 1
fi
echo "test-migration-numbers: every migration has its own number"
