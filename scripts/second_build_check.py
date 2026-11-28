#!/usr/bin/env python3
"""Rebuild the release binary at a second checkout path on the same machine and require the same bytes (0.60.0, RB).

Run by `.github/workflows/release.yml` after a Linux target's first build and packaging, on the same runner image:

    python3 scripts/second_build_check.py <triple> dist/prikk-<triple>.build-info.txt

The first build is `target/<triple>/release/prikk` in the current directory (the checkout). This script exports `HEAD` to a fresh directory at another
path (`git archive`), builds it there with the same command and the `RUSTFLAGS` that `scripts/reproducible_rustflags.py` prints *for that directory*, and
compares the SHA-256 of the two `prikk` files. **Equal: it appends one line to the build-info file and exits 0. Different: it prints both hashes, appends
nothing and exits 1, which fails the release job.** The line is what the Release page's appendix reads, so the page can say a rebuild was made only for a
binary whose job made it.

What this proves, and no more: on this image, with this `rustc` and this C toolchain, the bytes do not depend on the checkout's path. It says nothing
about another machine's C toolchain (the C runtime objects the linker adds are part of the binary), and the page says so.
"""

import hashlib
import os
import subprocess
import sys
import tempfile


def sha256(path):
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for chunk in iter(lambda: handle.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def run(args, cwd, env=None):
    subprocess.run(args, cwd=cwd, env=env, check=True)


def second_build(root, triple, parent):
    """Export `HEAD` of `root` below `parent` and build it there; return the path of the built `prikk`."""
    checkout = os.path.join(parent, "second-checkout")
    os.mkdir(checkout)
    archive = subprocess.run(["git", "archive", "HEAD"], cwd=root, check=True, capture_output=True).stdout
    subprocess.run(["tar", "-x", "-C", checkout], input=archive, check=True)
    flags = subprocess.run(
        [sys.executable, "scripts/reproducible_rustflags.py"], cwd=checkout, check=True, capture_output=True, text=True
    ).stdout
    env = dict(os.environ, RUSTFLAGS=flags)
    env.pop("CARGO_TARGET_DIR", None)
    run(["cargo", "build", "-p", "prikk", "--release", "--target", triple, "--locked"], checkout, env)
    return os.path.join(checkout, "target", triple, "release", "prikk")


def main(argv):
    if len(argv) != 3:
        raise SystemExit("usage: second_build_check.py <triple> <build-info file>")
    triple, build_info = argv[1], argv[2]
    root = os.getcwd()
    first = os.path.join(root, "target", triple, "release", "prikk")
    first_hash = sha256(first)
    with tempfile.TemporaryDirectory(prefix="prikk-second-build-") as parent:
        second = second_build(root, triple, parent)
        second_hash = sha256(second)
    if first_hash != second_hash:
        print(f"second build DIFFERS for {triple}\n  first  {first_hash}  ({first})\n  second {second_hash}  (at {second})", file=sys.stderr)
        raise SystemExit(1)
    with open(build_info, "a", encoding="utf-8") as handle:
        handle.write(f"second-build: equal sha256={first_hash} (rebuilt at a second checkout path on this runner image)\n")
    print(f"second build equal for {triple}: {first_hash}")


if __name__ == "__main__":
    main(sys.argv)
