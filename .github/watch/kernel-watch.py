#!/usr/bin/env python3
"""The daily watch over the kernel set (lot K-04, docs/kernels.md).

    kernel-watch.py check [--write] [--summary FILE] [--moved FILE]
                          compare distro/kernels/set with Arch's current repositories; with
                          --write, move each line Arch has a newer version of, that every package
                          of the line has and that the Arch Linux Archive already keeps
    kernel-watch.py --self-test
                          the checks of this script, offline

A line moves only when all its packages are at the same version in Arch (`linux` and
`linux-headers`; `nvidia-utils`, its OpenCL and 32-bit libraries and `nvidia-open-dkms`), with no
epoch (the CI's artifacts refuse a colon in a file's name), newer than ours by pacman's rules, and
when the archive, where `distro/kernels/build.sh` downloads them from, has every file and its
signature. Otherwise the line stays and the summary says why. Nothing else is changed: the pull
request of `kernel-watch.yml` carries the new set, and the CI builds and boots it.

Run with `python3 -I`; standard library only. The addresses can be `file://`, for the tests.
"""

import argparse
import contextlib
import importlib.util
import io
import os
import pathlib
import sys
import tempfile
import urllib.error
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parents[2]
SET = "distro/kernels/set"

# pacman's version comparison and the reading of a repository database, as the weekly watch over
# Arch does them (arch-watch.py, beside this file).
_spec = importlib.util.spec_from_file_location("arch_watch", pathlib.Path(__file__).with_name("arch-watch.py"))
arch_watch = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(arch_watch)
vercmp = arch_watch.vercmp

MIRROR = os.environ.get("MIRROR_URL", "https://geo.mirror.pkgbuild.com")
PACKAGES = os.environ.get("ARCHIVE_PACKAGES_URL", "https://archive.archlinux.org/packages")

# Each line of the set and the packages of Arch that must be at its version: those build.sh
# downloads for it.
LINES = {
    "linux": ("linux", "linux-headers"),
    "linux_lts": ("linux-lts", "linux-lts-headers"),
    "nvidia": ("nvidia-utils", "opencl-nvidia", "lib32-nvidia-utils", "lib32-opencl-nvidia",
               "nvidia-open-dkms"),
    "broadcom_wl": ("broadcom-wl-dkms",),
}


def read_set(text):
    """The set's lines, name to version; comments and blank lines aside."""
    pinned = {}
    for line in text.splitlines():
        if not line or line.startswith("#"):
            continue
        name, _, version = line.partition("=")
        if name not in LINES or not version:
            raise RuntimeError(f"{SET}: unexpected line {line!r}")
        pinned[name] = version
    missing = set(LINES) - set(pinned)
    if missing:
        raise RuntimeError(f"{SET}: no line for {', '.join(sorted(missing))}")
    return pinned


def write_set(text, moved):
    """The set's text with the moved lines changed, its comments kept."""
    out = []
    for line in text.splitlines():
        name, _, _ = line.partition("=")
        if not line.startswith("#") and name in moved:
            line = f"{name}={moved[name]}"
        out.append(line)
    return "\n".join(out) + "\n"


def in_archive(name, version):
    """Whether the archive keeps the package and its signature."""
    for suffix in ("", ".sig"):
        url = f"{PACKAGES}/{name[0]}/{name}/{name}-{version}-x86_64.pkg.tar.zst{suffix}"
        request = urllib.request.Request(url, method="HEAD",
                                         headers={"User-Agent": arch_watch.USER_AGENT})
        try:
            with urllib.request.urlopen(request, timeout=60):
                pass
        except (urllib.error.URLError, OSError):
            return False
    return True


def decide(pinned, current, archived):
    """For each line: (version to move to or None, why it stays)."""
    decisions = {}
    for line, names in LINES.items():
        versions = {name: current.get(name, {}).get("version") for name in names}
        absent = [name for name, version in versions.items() if not version]
        if absent:
            decisions[line] = (None, f"not in Arch: {', '.join(absent)}")
            continue
        candidate = versions[names[0]]
        if len(set(versions.values())) > 1:
            listed = ", ".join(f"{name} {version}" for name, version in versions.items())
            decisions[line] = (None, f"Arch's packages differ ({listed}): wait for them")
            continue
        if vercmp(candidate, pinned[line]) <= 0:
            decisions[line] = (None, "up to date")
            continue
        if ":" in candidate:
            decisions[line] = (None, f"{candidate} has an epoch, which the set cannot carry")
            continue
        late = [name for name in names if not archived(name, candidate)]
        if late:
            decisions[line] = (None, f"{candidate} not in the archive yet: {', '.join(late)}")
            continue
        decisions[line] = (candidate, "")
    return decisions


def summary(pinned, current, decisions):
    rows = ["| Line | Ours | Arch | |", "| --- | --- | --- | --- |"]
    for line, names in LINES.items():
        arch = current.get(names[0], {}).get("version", "none")
        target, why = decisions[line]
        rows.append(f"| `{line}` | {pinned[line]} | {arch} | "
                    f"{'moves to ' + target if target else why} |")
    return "\n".join(rows) + "\n"


def check(root, write, summary_path, moved_path, current=None, archived=in_archive):
    path = root / SET
    text = path.read_text()
    pinned = read_set(text)
    if current is None:
        current = arch_watch.databases(MIRROR)
    decisions = decide(pinned, current, archived)
    moved = {line: target for line, (target, _) in decisions.items() if target}
    report = summary(pinned, current, decisions)
    print(report)
    if write and moved:
        path.write_text(write_set(text, moved))
    if summary_path:
        pathlib.Path(summary_path).write_text(report)
    if moved_path:
        # The title of the pull request: what moves, in the set's order.
        pathlib.Path(moved_path).write_text(
            ", ".join(f"{line.replace('_', '-')} {target}" for line, target in moved.items()) + "\n"
            if moved else "")
    return 0


# --- The self-test. ---


def self_test():
    failures = []

    def expect(what, got, wanted):
        if got != wanted:
            failures.append(f"{what}: {got!r}, expected {wanted!r}")

    text = ("# The kernel set\nlinux=7.3.6.arch1-1\nlinux_lts=6.18.65-1\n"
            "nvidia=620.73.04-1\nbroadcom_wl=6.30.223.271-50\n")
    pinned = read_set(text)
    expect("read", pinned["linux"], "7.3.6.arch1-1")
    for bad in ("linux=7.3\n", text + "kernel=1-1\n"):
        try:
            read_set(bad)
            failures.append(f"read_set accepted {bad!r}")
        except RuntimeError:
            pass

    def arch(**versions):
        return {name.replace("_", "-"): {"version": version} for name, version in versions.items()}

    def nvidia(version):
        return {name: {"version": version} for name in LINES["nvidia"]}

    everything = {**arch(linux="7.4.arch1-1", linux_headers="7.4.arch1-1",
                         linux_lts="6.18.68-1", linux_lts_headers="6.18.68-1",
                         broadcom_wl_dkms="6.30.223.271-50"),
                  **nvidia("620.85.02-1")}
    always = lambda name, version: True  # noqa: E731
    decisions = decide(pinned, everything, always)
    expect("a new major kernel", decisions["linux"], ("7.4.arch1-1", ""))
    expect("the lts", decisions["linux_lts"], ("6.18.68-1", ""))
    expect("nvidia", decisions["nvidia"], ("620.85.02-1", ""))
    expect("broadcom, same", decisions["broadcom_wl"], (None, "up to date"))

    # Arch half-way through an update: the headers behind the kernel.
    half = dict(everything, **arch(linux_headers="7.3.8.arch1-1"))
    target, why = decide(pinned, half, always)["linux"]
    expect("headers behind", target, None)
    if "differ" not in why:
        failures.append(f"headers behind: {why!r}")
    # nvidia-open-dkms behind nvidia-utils.
    target, _ = decide(pinned, dict(everything, **arch(nvidia_open_dkms="620.73.04-1")),
                       always)["nvidia"]
    expect("dkms behind", target, None)
    # Older in Arch than ours (a rebuild pulled back): never moves back.
    expect("older", decide(pinned, dict(everything, **arch(linux="7.3.5.arch1-1",
                                                           linux_headers="7.3.5.arch1-1")),
                           always)["linux"], (None, "up to date"))
    # An epoch.
    target, why = decide(pinned, dict(everything, **arch(linux="1:7.4.arch1-1",
                                                         linux_headers="1:7.4.arch1-1")),
                         always)["linux"]
    expect("epoch", target, None)
    # Not archived yet.
    late = lambda name, version: name != "linux-headers"  # noqa: E731
    target, why = decide(pinned, everything, late)["linux"]
    expect("not archived", target, None)
    if "linux-headers" not in why:
        failures.append(f"not archived: {why!r}")
    # A package gone from Arch.
    gone = {k: v for k, v in everything.items() if k != "broadcom-wl-dkms"}
    target, why = decide(pinned, gone, always)["broadcom_wl"]
    expect("gone", target, None)

    written = write_set(text, {"linux": "7.4.arch1-1", "nvidia": "620.85.02-1"})
    expect("written", written, text.replace("7.3.6.arch1-1", "7.4.arch1-1")
           .replace("620.73.04-1", "620.85.02-1"))
    expect("comments kept", written.splitlines()[0], "# The kernel set")

    # The whole check: a fake mirror and archive by file://.
    with tempfile.TemporaryDirectory() as temp:
        temp = pathlib.Path(temp)
        (temp / SET).parent.mkdir(parents=True)
        (temp / SET).write_text(text)
        data = arch_watch._database({name: (p["version"], [], []) for name, p in half.items()})
        for repository in arch_watch.REPOSITORIES:
            folder = temp / "mirror" / repository / "os/x86_64"
            folder.mkdir(parents=True)
            (folder / f"{repository}.db").write_bytes(data if repository == "extra"
                                                      else arch_watch._database({}))
        for name, package in half.items():
            if name == "lib32-opencl-nvidia":
                continue
            folder = temp / "archive" / name[0] / name
            folder.mkdir(parents=True, exist_ok=True)
            for suffix in ("", ".sig"):
                (folder / f"{name}-{package['version']}-x86_64.pkg.tar.zst{suffix}").write_text("")
        global MIRROR, PACKAGES
        saved = MIRROR, PACKAGES
        MIRROR, PACKAGES = f"file://{temp}/mirror", f"file://{temp}/archive"
        try:
            with contextlib.redirect_stdout(io.StringIO()):
                check(temp, True, temp / "summary.md", temp / "moved")
        finally:
            MIRROR, PACKAGES = saved
        moved = read_set((temp / SET).read_text())
        expect("check: lts moved", moved["linux_lts"], "6.18.68-1")
        expect("check: linux kept, its headers behind", moved["linux"], "7.3.6.arch1-1")
        expect("check: nvidia kept, a file not archived", moved["nvidia"], "620.73.04-1")
        expect("check: moved", (temp / "moved").read_text(), "linux-lts 6.18.68-1\n")
        report = (temp / "summary.md").read_text()
        for wanted in ["| `linux_lts` | 6.18.65-1 | 6.18.68-1 | moves to 6.18.68-1 |",
                       "not in the archive yet: lib32-opencl-nvidia"]:
            if wanted not in report:
                failures.append(f"summary lacks {wanted!r}")
        # Nothing to move: the set and the title are left empty.
        (temp / SET).write_text(text)
        with contextlib.redirect_stdout(io.StringIO()):
            check(temp, True, None, temp / "moved", current={}, archived=always)
        expect("nothing moved", (temp / SET).read_text(), text)
        expect("nothing moved, no title", (temp / "moved").read_text(), "")

    for failure in failures:
        print(f"FAIL {failure}", file=sys.stderr)
    print(f"kernel-watch self-test: {'failed' if failures else 'ok'}")
    return 1 if failures else 0


def main():
    if sys.argv[1:] == ["--self-test"]:
        return self_test()
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = parser.add_subparsers(dest="command", required=True)
    checking = sub.add_parser("check")
    checking.add_argument("--write", action="store_true", help=f"move the lines of {SET}")
    checking.add_argument("--summary", help="where to write the comparison, in Markdown")
    checking.add_argument("--moved", help="where to write what moves, empty when nothing does")
    args = parser.parse_args()
    return check(ROOT, args.write, args.summary, args.moved)


if __name__ == "__main__":
    sys.exit(main())
