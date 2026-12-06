#!/usr/bin/env python3
"""Restore source times before Cargo starts, including the xtask launcher itself.

This stdlib-only entry point cannot use cargo xtask: that would build with checkout times first.
Only clean, tracked files are changed. Cached Cargo fingerprints of changed packages are removed
because a child commit may predate the parent's CI build (mtime alone can hide that change).
"""
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys


def git(root, *args):
    # Same isolation as atlas_testkit::git: inherited hook GIT_* must never redirect a command.
    env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
    return subprocess.check_output(["git", "-C", str(root), *args], env=env)


def restore(root):
    root = Path(root).resolve()
    if git(root, "rev-parse", "--is-shallow-repository").strip() != b"false":
        raise RuntimeError("source mtimes need full history: checkout fetch-depth: 0")
    if git(root, "status", "--porcelain", "--untracked-files=no").strip():
        raise RuntimeError("source mtimes require a clean tracked checkout")
    files = [os.fsdecode(p) for p in git(root, "ls-files", "-z").split(b"\0") if p]
    packages = {}
    for name in files:
        if Path(name).name == "Cargo.toml":
            # Workspace manifests use a literal package name. Refuse an unsupported shape.
            text = (root / name).read_text()
            if "[package]" in text:
                section = text.split("[package]", 1)[1].split("\n[", 1)[0]
                match = re.search(r'^name\s*=\s*"([^"\n]+)"', section, re.M)
                if not match:
                    raise RuntimeError(f"no literal package name in {name}")
                packages[str(Path(name).parent)] = match[1]
    state_path = root / "target/debug/ci-source-state.json"
    previous = json.loads(state_path.read_text()) if state_path.exists() else None
    commit = git(root, "rev-parse", "HEAD").decode().strip()
    fingerprint = root / "target/debug/.fingerprint"
    invalidated = set()
    if previous:
        changed = [os.fsdecode(p) for p in git(
            root, "diff", "--name-only", "--no-renames", "-z", previous["commit"], commit
        ).split(b"\0") if p]
        for path in changed:
            owners = set()
            for directory, package in (previous["packages"] | packages).items():
                if directory == "." or path.startswith(directory + "/"):
                    owners.add(package)
            # External include_bytes!/build-script inputs may be outside a package directory.
            invalidated.update(owners or packages.values())
        for directory in fingerprint.glob("*"):
            if any(directory.name.startswith(package + "-") for package in invalidated):
                shutil.rmtree(directory)
    elif fingerprint.exists():
        # An old cache without source provenance must not conceal a changed file.
        shutil.rmtree(fingerprint)
        invalidated.add("all (cache has no source provenance)")
    for name in files:
        path = root / name
        seconds = int(git(root, "--literal-pathspecs", "log", "-1", "--format=%ct", "--", name).strip())
        os.utime(path, ns=(seconds * 1_000_000_000, seconds * 1_000_000_000), follow_symlinks=False)
    state_path.parent.mkdir(parents=True, exist_ok=True)
    state_path.write_text(json.dumps({"commit": commit, "packages": packages}) + "\n")
    print(f"source mtimes: {len(files)} tracked files at last-commit times; invalidated: "
          + (", ".join(sorted(invalidated)) or "none"), flush=True)


if __name__ == "__main__":
    restore(sys.argv[1] if len(sys.argv) > 1 else Path(__file__).resolve().parent.parent)
