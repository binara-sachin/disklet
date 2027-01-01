# Disklet

**Find what is filling your disk and remove it safely, without leaving the terminal.**

Disklet scans a folder in parallel, shows where the space went, points out what is usually safe to reclaim (build output, caches, old downloads, duplicates, large files), and removes only what you mark, after you review the list. By default it moves things to the Trash.

```text
 disklet  ~                                                     1,402 files  408 MB  scanned in 0.0s
 Build artifacts ▸ ios-app/DerivedData                                       9 items  sorted by size
┌─ View ───────────────────┬─ Build artifacts ──────────────────┬─ DerivedData ────────────────────┐
│1 Folders          408 MB │[x] websh…/node_modules   64 MB ███▸│ [ ] Build                 37 MB ▸│
│                          │[x] rust-playgr…/target   54 MB ██▌▸│                                  │
│  Reclaimable             │[ ] ios-app/DerivedData   37 MB █▊ ▸│                                  │
│2 Large files      121 MB │[x] webshop/.next         18 MB ▉  ▸│                                  │
│3 Caches            50 MB │[ ] ml-experimen…/.venv   15 MB ▋  ▸│                                  │
│4 Build artifacts  204 MB │[ ] ios-app/Pods           8 MB ▍  ▸│                                  │
│5 Old downloads     50 MB │[ ] webshop/dist           6 MB ▎  ▸│                                  │
│6 Duplicates           -- │[ ] notes…/node_modules    3 MB ▏  ▸│                                  │
│                          │[ ] ml-exp…/__pycache__  164 kB    ▸│                                  │
│  To review               │                                    │                                  │
│7 Marked  3        136 MB │                                    │ ──────────────────────────────── │
│                          │                                    │ ~/Developer/ios-app/DerivedData  │
│  Disk                    │                                    │ 20 files  last used today        │
│  ███████████████████░░░░ │                                    │ Build artifact (xcode)           │
│  412.6 of 494.4 GB used  │                                    │                                  │
└──────────────────────────┴────────────────────────────────────┴──────────────────────────────────┘
 Marked 3 items   136 MB will be freed                             x review & delete   u unmark all

 ↑↓/jk move  ←→/hl out/in  1-7 view  space mark  x review & delete  / filter  s sort  ? help  q quit
```

*Real output on the demo tree from `scripts/gen-fixture.py`, shortened by a few rows; the disk gauge is illustrative.*

Status: v0.1. macOS is the main target and Linux is supported. It builds and passes its tests on Windows, but Windows is not a supported platform yet.

## Why Disklet

- **Fast.** Directories are walked on all cores. On a 300,000-file tree it finishes in about a quarter of the time `du` takes ([benchmarks](#benchmarks)).
- **Never blocks.** Results stream in while the scan runs. You can browse and mark before it finishes.
- **Knows what is reclaimable.** `node_modules`, `target`, `DerivedData`, `.venv`, package caches, downloads you have not touched in six months, identical copies of the same file.
- **Hard to hurt yourself with.** Trash by default, a review before anything happens, a dry-run mode, and a list of paths it refuses to touch ([safety](#safety)).

## Install

**Prebuilt binaries** for macOS (Apple silicon and Intel) and Linux (x86_64 and arm64) are attached to each [release](https://github.com/binara-sachin/disklet/releases). Unpack the archive and put `disklet` somewhere on your `PATH`:

```bash
tar -xzf disklet-v0.1.0-aarch64-apple-darwin.tar.gz
sudo mv disklet-v0.1.0-aarch64-apple-darwin/disklet /usr/local/bin/
```

**With Cargo** (Rust 1.80 or newer):

```bash
cargo install --git https://github.com/binara-sachin/disklet
```

**From source:**

```bash
git clone https://github.com/binara-sachin/disklet
cd disklet
cargo build --release
./target/release/disklet
```

## Usage

```bash
disklet                  # scan your home folder
disklet ~/Developer      # scan one folder
disklet --dry-run        # start with dry run on: nothing can be removed
disklet --summary ~/src  # print totals and exit, no interface
```

| Option | Meaning |
|---|---|
| `[PATH]` | Folder to scan. Defaults to your home folder. |
| `--dry-run` | Start with dry run on. Toggle it in the app with `n`. |
| `--summary` | Scan, print a plain-text summary, and exit. |
| `--top <N>` | Rows in the summary. Default 10. |
| `--large-file-min <SIZE>` | What counts as a large file. Default `100MB`. |
| `--old-download-days <DAYS>` | Age at which a download counts as old. Default 180. |
| `--threads <N>` | Scanner threads. Default: one per core. |
| `--cross-filesystems` | Walk into other mounted filesystems. Off by default. |

### The screen

The left column lists seven views. The middle column is where you are. The right column previews the row under the cursor: the contents of a folder, or details of a file.

1. **Folders**: the tree, largest first.
2. **Large files**: single files over the threshold.
3. **Caches**: known cache folders, such as `~/Library/Caches`, `~/.cache`, and the npm, Cargo, Gradle and Go module caches.
4. **Build artifacts**: `node_modules`, `target`, `DerivedData`, `.venv`, `.next`, `dist`, `Pods` and similar. Ambiguous names such as `target`, `dist` and `build` count only next to a matching project file (`Cargo.toml`, `package.json`).
5. **Old downloads**: items in your Downloads folder untouched for six months.
6. **Duplicates**: files with identical content, compared after the scan when you first open the view. Disklet never picks which copy to remove.
7. **Marked**: everything you have marked, wherever you marked it.

### Keys

| Key | Action |
|---|---|
| `↑` `↓` / `k` `j` | Move |
| `→` / `l` / `enter` | Open the folder |
| `←` / `h` | Back to the parent |
| `g` / `G` | First / last row |
| `1` to `7`, `tab` | Switch view |
| `space` | Mark or unmark |
| `x` | Review marked items and remove them |
| `u` | Unmark everything |
| `/` | Filter the column by name |
| `s` | Sort by size, name or last used |
| `o` | Reveal in the file manager |
| `r` | Rescan the folder under the cursor |
| `n` | Dry run on or off |
| `?` | Help |
| `q` | Quit |

In the review dialog: `enter` moves the items to the Trash, `D` switches to permanent delete (you then type `delete`), `esc` cancels.

## Safety

Removing files is the dangerous part, so these rules are enforced in code and covered by tests.

- **Trash by default.** Items go to the system Trash and can be recovered from there. Disklet never empties the Trash. The space is released when you empty it.
- **Permanent delete is a separate, deliberate step.** Press `D` in the review and type `delete`. While you type, every other key is ignored.
- **Nothing is removed without a review.** The dialog lists each item with its size and file count, and the total that will be freed.
- **Dry run.** With `--dry-run` or `n`, a `DRY RUN` badge is always on screen and confirming produces a report. The code that removes files is not reached.
- **Symlinks are never followed.** The scanner lists a link as a link. Removing a link removes the link, never its target. An item whose real parent folder lies outside the scan root is refused.
- **Unknown contents cannot be marked.** A folder on another filesystem, or one Disklet could not read, cannot be marked, and neither can a folder that contains one.
- **Protected paths cannot be marked.** System folders (`/System`, `/usr`, `/bin`, `/etc`, `/Library`, `C:\Windows`), your home folder and its standard folders (`Documents`, `Desktop`, `Downloads`, and so on; their contents can still be removed), credential stores (`~/.ssh`, `~/.gnupg`, keychains), cloud-synced folders (iCloud Drive, `~/Library/CloudStorage`), the scan root, and anything above your home folder.
- **Checked twice.** Every item is checked when it is drawn and again, against the real filesystem, immediately before it is removed.
- **A folder still being scanned cannot be confirmed**, so the total you approve is final.

Disklet has no network access, no telemetry and no configuration file.

## Benchmarks

A generated tree of 301,100 empty files in 2,220 folders (`scripts/gen-fixture.py bench`), warm cache, best and median of 7 runs. Apple M4 Pro (12 cores), macOS 27.3, APFS.

| Tool | Best | Median |
|---|---|---|
| `du -sk` | 1873 ms | 1885 ms |
| `find -type f` (lists names only, no sizes) | 452 ms | 484 ms |
| `disklet --summary` | 459 ms | 515 ms |
| `disklet --summary --threads 8` | 348 ms | 432 ms |
| `disklet --summary --threads 1` | 1100 ms | 1373 ms |

Disklet reads the size of every file, as `du` does, and its total matched `du -sk` exactly on the trees it was checked against. This is one machine and a synthetic tree of empty files, so it measures directory traversal, not a real home folder. Other disk-usage tools have not been measured yet; see [known gaps](#known-gaps).

Reproduce:

```bash
python3 scripts/gen-fixture.py bench /tmp/disklet-bench --files 300000
time du -sk /tmp/disklet-bench
time ./target/release/disklet --summary /tmp/disklet-bench
```

## How it compares

| | Disklet | `ncdu` | `dua` | `dust` | macOS Storage settings |
|---|---|---|---|---|---|
| Interactive | yes | yes | yes | no | yes |
| Parallel scan | yes | optional | yes | yes | n/a |
| Browse while scanning | yes | no | yes | n/a | partly |
| Reclaimable categories | yes | no | no | no | yes |
| Duplicate detection | yes | no | no | no | no |
| Moves to Trash | yes (default) | no | yes | n/a | yes |
| Dry run | yes | no | no | n/a | no |
| Protected paths | yes | no | no | n/a | partly |

This table reflects our reading of each tool's documentation and may be out of date; corrections are welcome. If you only want to see sizes, `dust` and `dua` are excellent. If you only want to clear `node_modules` or `target`, `npkill` and `kondo` do exactly that. Disklet is for reviewing everything reclaimable in one place.

## Known gaps

- **Not yet benchmarked against `dua`, `dust`, `gdu` or `ncdu`.**
- **Memory.** The whole tree is held in memory, roughly 120 bytes plus the name per file. A home folder with several million files uses a few hundred megabytes.
- **Sizes of cloud-only files** (iCloud, Dropbox placeholders) are reported as the space they occupy locally, which is close to zero.
- **"Recover from the Trash" on macOS** works by dragging the item back. Finder's "Put Back" may not be offered, because Disklet does not script Finder.
- **Files in use** are not detected. A running app's cache or a live disk image can be marked like anything else.
- **No configuration file.** Category rules are built in.
- **Windows** builds and passes tests but has not been used for real work.
- **Hard links.** A file with several hard links is counted once, at whichever link the scanner reaches first, and removing one link is reported as freeing its full size even though the space is only released when the last link goes.
- **Build-artifact rules are heuristics.** `dist` next to a `package.json` is treated as build output even if your project commits it. Check the preview before marking.

## Contributing

Issues and pull requests are welcome.

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
```

- The code is split so that everything except terminal I/O is testable without a terminal: `scan` (parallel walker), `model` (the tree), `classify` (category rules), `dupes`, `safety` and `delete`, `app` (state machine) and `ui` (rendering). See [docs/decisions.md](docs/decisions.md) for why things are the way they are, and [docs/design/columns.md](docs/design/columns.md) for the screen design.
- **Never test removal on real files.** Tests build their fixtures in a temporary folder. `python3 scripts/gen-fixture.py demo <dir>` creates a fake home folder to try the app on: `disklet <dir> --home <dir> --large-file-min 5MB`.
- Fixtures must not contain files named like credentials (`.ssh`, keychains). Security software may react to them, and the protection rules for those paths are tested on path strings alone.
- One test moves a file to the real Trash. It runs only when `DISKLET_TEST_REAL_TRASH=1`, which CI sets.
- `disklet <dir> --render-once 100x30 --keys "4 space x"` prints one frame as text after replaying keys. It runs as a dry run unless `DISKLET_ALLOW_SCRIPTED_REMOVAL=1` is set. It is handy for checking a layout change and is what the end-to-end tests use.
- A new build-artifact or cache rule goes in `src/classify.rs` with a test. Prefer rules that need a marker file over rules that match a bare name.

## Licence

MIT. See [LICENSE](LICENSE).
