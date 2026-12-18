#!/usr/bin/env python3
"""Sets doqup's version for a release, commits it and tags the commit.

    scripts/set_release_version.py [-y] VERSION

VERSION is a semantic version such as 0.1.3. This shows the recent releases
and, once you confirm (or straight away with -y), writes VERSION into
Cargo.toml and Cargo.lock, the only places it is set: the program reads it
from Cargo when built. It then commits the two files as "version bump to
VERSION" and tags the commit vVERSION. Pushing the tag starts the release
workflow (.github/workflows/release.yml), which publishes the release once
CI passes on every platform.
"""

import re
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FILES = ["Cargo.toml", "Cargo.lock"]
SEMVER = re.compile(
    r"^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)"
    r"(?:-((?:0|[1-9]\d*|\d*[A-Za-z-][0-9A-Za-z-]*)(?:\.(?:0|[1-9]\d*|\d*[A-Za-z-][0-9A-Za-z-]*))*))?"
    r"(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?$"
)
RECENT = 10


def fail(message):
    sys.exit(f"set_release_version: {message}")


def git(*args, check=True):
    result = subprocess.run(["git", *args], cwd=ROOT, capture_output=True, text=True)
    if check and result.returncode != 0:
        fail(f"git {' '.join(args)} failed:\n{result.stderr.strip()}")
    return result.stdout.strip()


def precedence(version):
    """A sort key that orders versions as semantic versioning does."""
    m = SEMVER.match(version)
    if not m:
        return None
    core = tuple(int(n) for n in m.groups()[:3])
    if m.group(4) is None:
        # A release comes after its prereleases.
        return core, (1,)
    ids = tuple((0, int(p), "") if p.isdigit() else (1, 0, p) for p in m.group(4).split("."))
    return core, (0, ids)


def cargo_version(text):
    """The version in Cargo.toml's [package] section."""
    m = re.search(r'^\[package\][^\[]*?^version\s*=\s*"([^"]*)"', text, re.M | re.S)
    if not m:
        fail("no version in the [package] section of Cargo.toml")
    return m.group(1)


def set_cargo_toml(text, version):
    return re.sub(
        r'(^\[package\][^\[]*?^version\s*=\s*")[^"]*(")', rf"\g<1>{version}\g<2>", text, count=1, flags=re.M | re.S
    )


def set_cargo_lock(text, version):
    new, n = re.subn(
        r'(^\[\[package\]\]\nname = "doqup"\nversion = ")[^"]*(")', rf"\g<1>{version}\g<2>", text, count=1, flags=re.M
    )
    if n != 1:
        fail('no entry for doqup in Cargo.lock; run "cargo build" first')
    return new


def show_releases():
    tags = git("tag", "--list", "v*", "--sort=-v:refname", "--format=%(refname:short)").splitlines()
    tags = [t for t in tags if precedence(t[1:])]
    if not tags:
        print("No releases tagged yet.")
        return None
    print("Recent releases:")
    for tag in tags[:RECENT]:
        date, subject = git("log", "-1", "--date=short", "--format=%ad%x00%s", tag).split("\0", 1)
        print(f"  {tag:<12} {date}  {subject}")
    if len(tags) > RECENT:
        print(f"  ... and {len(tags) - RECENT} older")
    return max(tags, key=lambda t: precedence(t[1:]))


def main(argv):
    args = [a for a in argv if a not in ("-y", "--yes")]
    assume_yes = len(args) != len(argv)
    if len(args) != 1 or args[0] in ("-h", "--help"):
        print(__doc__.strip())
        sys.exit(0 if args and args[0] in ("-h", "--help") else 2)
    version = args[0].removeprefix("v")
    if not precedence(version):
        fail(f"{args[0]} is not a semantic version, such as 0.1.3")
    tag = f"v{version}"

    toml_path, lock_path = ROOT / "Cargo.toml", ROOT / "Cargo.lock"
    toml, lock = toml_path.read_text(), lock_path.read_text()
    current = cargo_version(toml)

    print(f"Branch {git('branch', '--show-current') or '(detached)'}, at {git('log', '-1', '--format=%h %s')}")
    latest = show_releases()
    print(f"\nCargo.toml has version {current}.")

    if git("tag", "--list", tag):
        fail(f"the tag {tag} already exists")
    if latest and precedence(version) <= precedence(latest[1:]):
        fail(f"{version} is not newer than the latest release, {latest}")
    if git("status", "--porcelain", "--", *FILES):
        fail(f"{' and '.join(FILES)} have uncommitted changes; commit or undo them first")

    plan = f"set the version to {version}, commit it" if version != current else "commit nothing (already set)"
    if not assume_yes:
        answer = input(f"\nWill {plan} and tag the commit {tag}. Go ahead? [y/N] ")
        if answer.strip().lower() not in ("y", "yes"):
            print("Nothing changed.")
            return

    if version != current:
        toml_path.write_text(set_cargo_toml(toml, version))
        lock_path.write_text(set_cargo_lock(lock, version))
        if cargo_version(toml_path.read_text()) != version:
            fail("Cargo.toml was not updated as expected")
        # Cargo agrees the two files match, if it is here to ask.
        if shutil.which("cargo"):
            check = subprocess.run(
                ["cargo", "metadata", "--locked", "--offline", "--no-deps", "--format-version", "1"],
                cwd=ROOT,
                capture_output=True,
                text=True,
            )
            if check.returncode != 0:
                toml_path.write_text(toml)
                lock_path.write_text(lock)
                fail(f"cargo does not accept the change, so it was undone:\n{check.stderr.strip()}")
        git("add", "--", *FILES)
        git("commit", "-m", f"version bump to {version}", "--", *FILES)
        print(f"\nCommitted {git('log', '-1', '--format=%h %s')}")
    git("tag", "-a", tag, "-m", f"doqup {tag}")
    print(f"Tagged it {tag}.")
    print("\nTo release it, push the commit and the tag:")
    print("    git push")
    print("    git push --tags")


if __name__ == "__main__":
    main(sys.argv[1:])
