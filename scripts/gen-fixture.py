#!/usr/bin/env python3
"""Generate fake directory trees for testing and benchmarking disklet.

Subcommands:
  demo  <dir>               fake home folder with real bytes (about 390 MB),
                            plus a sibling <dir>-outside/ tree that the
                            demo's symlink points at.
  bench <dir> [--files N]   N empty files spread over a 2,000-leaf tree.

Safety: refuses (exit 2) unless <dir> (and <dir>-outside for demo) does not
exist or is an empty directory. Never deletes anything.
Deterministic: random.Random(42). The wall clock is only the reference "now"
for file ages.
"""

import argparse
import os
import random
import shutil
import sys
import time

SEED = 42
DAY = 86400
BLOCK_SIZE = 1 << 20
PROGRESS_EVERY = 50_000
OUTSIDE_TEXT = "this file lives outside the scan root"


def die(msg):
    print(f"gen-fixture: error: {msg}", file=sys.stderr)
    sys.exit(2)


def check_target(path):
    """Exit 2 unless path is missing or an empty directory."""
    if os.path.lexists(path):
        if not os.path.isdir(path):
            die(f"{path} exists and is not a directory")
        if os.listdir(path):
            die(f"{path} exists and is not empty; refusing to write into it")


class Gen:
    def __init__(self):
        self.now = time.time()
        self.rng = random.Random(SEED)
        # One block, generated once, reused for all binary content.
        self.block = self.rng.randbytes(BLOCK_SIZE)
        self.counter = 0  # per-file counter written into the first 8 bytes
        self.files_written = 0

    def _set_age(self, path, age_days):
        if age_days is not None:
            t = self.now - age_days * DAY
            os.utime(path, (t, t))

    def make_file(self, path, size_bytes, age_days=None):
        """Write size_bytes of real data; the first 8 bytes are a unique counter."""
        os.makedirs(os.path.dirname(path), exist_ok=True)
        self.counter += 1
        header = self.counter.to_bytes(8, "little")
        body = self.block[8:]
        remaining = size_bytes
        with open(path, "wb") as f:
            head = header[:remaining]
            f.write(head)
            remaining -= len(head)
            while remaining > 0:
                chunk = body[:remaining]
                f.write(chunk)
                remaining -= len(chunk)
        self._set_age(path, age_days)
        self.files_written += 1

    def write_text(self, path, text, age_days=None):
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="utf-8") as f:
            f.write(text)
        self._set_age(path, age_days)
        self.files_written += 1

    def copy_file(self, src, dst, age_days=None):
        os.makedirs(os.path.dirname(dst), exist_ok=True)
        shutil.copyfile(src, dst)
        self._set_age(dst, age_days)
        self.files_written += 1

    def touch(self, path):
        open(path, "wb").close()
        self.files_written += 1
        if self.files_written % PROGRESS_EVERY == 0:
            print(f"bench: {self.files_written} files written", file=sys.stderr, flush=True)

    def size(self, lo, hi):
        return self.rng.randint(lo, hi)


def build_demo(g, root, outside):
    def j(*parts):
        return os.path.join(root, *parts)

    # Outside tree first, so the symlink target exists.
    assets = os.path.join(outside, "assets")
    g.write_text(os.path.join(assets, "do-not-delete.txt"), OUTSIDE_TEXT)

    # Developer/webshop
    g.write_text(j("Developer", "webshop", "package.json"),
                 '{\n  "name": "webshop",\n  "version": "1.0.0"\n}\n')
    g.write_text(j("Developer", "webshop", "src", "index.js"),
                 "console.log('webshop');\n")
    nm = j("Developer", "webshop", "node_modules")
    for i in range(40):
        for k in range(25):
            g.make_file(os.path.join(nm, f"pkg-{i:02d}", f"file-{k:02d}.js"),
                        g.size(20_000, 80_000))
    g.make_file(os.path.join(nm, ".pnpm", "big-dep", "index.js"), 12_000_000)
    g.make_file(j("Developer", "webshop", ".next", "cache", "data.pack"), 18_000_000)
    g.make_file(j("Developer", "webshop", "dist", "bundle.js"), 6_000_000)
    try:
        os.symlink(os.path.abspath(assets), j("Developer", "webshop", "shared-assets"))
    except OSError:
        pass  # symlinks unsupported here: skip quietly

    # Developer/rust-playground
    g.write_text(j("Developer", "rust-playground", "Cargo.toml"),
                 '[package]\nname = "rust-playground"\nversion = "0.1.0"\n')
    g.write_text(j("Developer", "rust-playground", "src", "main.rs"),
                 'fn main() {\n    println!("hello");\n}\n')
    for i in range(30):
        g.make_file(j("Developer", "rust-playground", "target", "debug",
                      f"artifact-{i:02d}.rlib"), g.size(500_000, 2_000_000))
    for i in range(60):
        g.make_file(j("Developer", "rust-playground", "target", "debug", "deps",
                      f"dep-{i:02d}.rlib"), g.size(100_000, 400_000))

    # Developer/ios-app
    g.write_text(j("Developer", "ios-app", "Podfile"), "platform :ios, '17.0'\n")
    g.write_text(j("Developer", "ios-app", "App.xcodeproj", "project.pbxproj"),
                 "// !$*UTF8*$!\n{\n}\n")
    for i in range(20):
        g.make_file(j("Developer", "ios-app", "DerivedData", "Build",
                      f"product-{i:02d}.o"), g.size(1_000_000, 3_000_000))
    for i in range(15):
        g.make_file(j("Developer", "ios-app", "Pods", f"pod-{i:02d}.m"),
                    g.size(300_000, 900_000))

    # Developer/ml-experiments
    g.write_text(j("Developer", "ml-experiments", "pyproject.toml"),
                 '[project]\nname = "ml-experiments"\nversion = "0.1.0"\n')
    for i in range(80):
        g.make_file(j("Developer", "ml-experiments", ".venv", "lib",
                      f"module-{i:02d}.bin"), g.size(50_000, 300_000))
    g.make_file(j("Developer", "ml-experiments", "data", "train.parquet"), 11_000_000)
    for i in range(5):
        g.make_file(j("Developer", "ml-experiments", "__pycache__",
                      f"mod-{i}.cpython-312.pyc"), 30_000)

    # Developer/notes-site
    g.write_text(j("Developer", "notes-site", "package.json"),
                 '{\n  "name": "notes-site",\n  "version": "0.0.1"\n}\n')
    for i in range(10):
        for k in range(10):
            g.make_file(j("Developer", "notes-site", "node_modules",
                          f"pkg-{i:02d}", f"file-{k:02d}.js"),
                        g.size(10_000, 40_000))

    # Developer/scratch: a "target" folder with NO Cargo.toml beside it
    g.make_file(j("Developer", "scratch", "target", "junk.bin"), 2_000_000)

    # Library
    for i in range(30):
        g.make_file(j("Library", "Caches", "com.spotify.client",
                      f"cache-{i:02d}.dat"), g.size(300_000, 1_000_000))
    for i in range(8):
        g.make_file(j("Library", "Caches", "Homebrew", "downloads",
                      f"bottle-{i}.tar.gz"), g.size(1_000_000, 3_000_000))
    for i in range(12):
        g.make_file(j("Library", "Caches", "com.apple.dt.Xcode",
                      f"index-{i:02d}.dat"), g.size(500_000, 1_500_000))
    g.make_file(j("Library", "Application Support", "Notes", "notes.db"), 4_000_000)
    g.write_text(j("Library", "Preferences", "com.example.app.plist"),
                 '<?xml version="1.0" encoding="UTF-8"?>\n<plist version="1.0"><dict/></plist>\n')

    # Downloads
    g.make_file(j("Downloads", "Xcode_15.4.xip"), 20_000_000, age_days=570)
    g.make_file(j("Downloads", "ubuntu-24.04-desktop-amd64.iso"), 14_000_000, age_days=330)
    g.make_file(j("Downloads", "Figma-export-final-v3.zip"), 9_000_000, age_days=210)
    g.make_file(j("Downloads", "invoice-2026-11.pdf"), 200_000, age_days=20)
    g.make_file(j("Downloads", "photos-backup.zip"), 7_000_000, age_days=400)

    # Movies
    g.make_file(j("Movies", "Screen Recording 2025-10-02 keynote.mov"), 18_000_000, age_days=420)
    g.make_file(j("Movies", "raw-footage-2024-11.mp4"), 12_000_000, age_days=750)
    g.make_file(j("Movies", "wedding-4k-master.mov"), 8_000_000, age_days=1100)

    # Documents: two byte-identical copies of the Downloads photos backup
    src = j("Downloads", "photos-backup.zip")
    g.copy_file(src, j("Documents", "Archive", "photos-backup.zip"), age_days=400)
    g.copy_file(src, j("Documents", "Archive", "old", "photos-backup-copy.zip"), age_days=400)
    g.make_file(j("Documents", "thesis", "thesis.pdf"), 3_000_000)
    g.make_file(j("Documents", "taxes-2025.pdf"), 600_000)

    # Pictures, Music, Desktop
    for i in range(1, 13):
        g.make_file(j("Pictures", "2025", f"IMG_{i:04d}.jpg"), g.size(1_000_000, 2_500_000))
    g.make_file(j("Music", "Logic", "album-bounce.wav"), 8_000_000)
    g.write_text(j("Desktop", "todo.txt"), "- renew domain\n- back up photos\n")


def build_bench(g, root, n_files):
    tops = [os.path.join(root, f"d{a:02d}") for a in range(20)]
    mids = [os.path.join(t, f"s{b:02d}") for t in tops for b in range(10)]
    leaves = [os.path.join(m, f"t{c:02d}") for m in mids for c in range(10)]
    for leaf in leaves:
        os.makedirs(leaf, exist_ok=True)

    # 5 empty files in every intermediate (non-leaf) folder.
    for folder in tops + mids:
        for k in range(5):
            g.touch(os.path.join(folder, f"m{k:02d}.txt"))

    # N empty files spread evenly over the leaves.
    n_leaves = len(leaves)
    for i in range(n_files):
        g.touch(os.path.join(leaves[i * n_leaves // n_files], f"f{i:06d}"))


def tally(trees):
    files = dirs = size = 0
    for tree in trees:
        for dirpath, dirnames, filenames in os.walk(tree):
            for name in dirnames:
                if not os.path.islink(os.path.join(dirpath, name)):
                    dirs += 1
            for name in filenames:
                p = os.path.join(dirpath, name)
                if os.path.islink(p):
                    continue
                files += 1
                size += os.path.getsize(p)
    return files, dirs, size


def main(argv=None):
    ap = argparse.ArgumentParser(description="Generate disklet test/bench fixture trees.")
    sub = ap.add_subparsers(dest="cmd", required=True)

    p_demo = sub.add_parser("demo", help="fake home folder (about 390 MB)")
    p_demo.add_argument("dir", help="target directory (must be missing or empty)")

    p_bench = sub.add_parser("bench", help="many empty files, almost no disk space")
    p_bench.add_argument("dir", help="target directory (must be missing or empty)")
    p_bench.add_argument("--files", type=int, default=300_000,
                         help="number of empty files (default 300000)")

    args = ap.parse_args(argv)
    root = os.path.abspath(args.dir)
    g = Gen()

    if args.cmd == "demo":
        outside = root + "-outside"
        check_target(root)
        check_target(outside)
        os.makedirs(root, exist_ok=True)
        os.makedirs(outside, exist_ok=True)
        build_demo(g, root, outside)
        # render-demo.py only deletes inside a folder carrying this marker.
        open(os.path.join(root, ".disklet-demo-fixture"), "w").close()
        trees = [root, outside]
    else:
        if args.files < 0:
            die("--files must be >= 0")
        check_target(root)
        os.makedirs(root, exist_ok=True)
        build_bench(g, root, args.files)
        trees = [root]

    files, dirs, size = tally(trees)
    print(f"summary: {files} files, {dirs} directories, {size} apparent bytes "
          f"({size / 1e6:.1f} MB) under {' and '.join(trees)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
