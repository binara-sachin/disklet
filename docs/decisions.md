# Decisions

Notable decisions made during development, newest last.

## Language and stack: Rust

Chosen for scan speed, fearless parallelism and single static binary distribution. The TUI will use ratatui with crossterm, which is cross-platform including Windows.

## Licence: MIT (provisional)

MIT is the simplest permissive licence. It is to be confirmed with the project owner.

## CI builds on Windows too

Windows is not a supported target yet. Building and testing there keeps us from writing code that rules it out.

## TUI direction: A, Columns

Chosen by the project owner on 2026-12-31 after seeing all three directions rendered. It replaces the recommendation of B in [design/directions.md](design/directions.md). These changes to A came out of the rendered review:

- Row names use the default colour. Only the `▸` is cyan, so yellow marks stand out.
- The middle column has a three-cell size bar next to the size.
- The View column has a Marked row with its count and total. It opens like a category and lists every marked item, wherever it was marked.
- Views are numbered, and `1` to `7` jump to them at every terminal size.
- While the user types `delete` to confirm a permanent delete, only the word, `enter` and `esc` work. Dry run cannot be switched by accident.

The revised screens, layout rules and key bindings are in [design/columns.md](design/columns.md). Rendered versions are on the [design canvas](https://claude.ai/artifact/FLZkvjZAoxr92LeHTKfrdM), which is private to the owner.

## Defaults taken at the design checkpoint

The owner chose the direction and said to continue; the questions left unanswered use the defaults proposed at the checkpoint.

- The name stays Disklet. An npm library and a small Windows utility share the name; neither is a CLI or a Homebrew formula.
- The licence stays MIT.
- Duplicates are in v0.1, hashed on demand.
- v0.1 ships GitHub release binaries only. Nothing is published to crates.io or Homebrew.
- Benchmarks use a generated tree. The owner's home folder is not scanned for published numbers.

## Architecture: one writer, batches over a channel

Worker threads walk directories on a dedicated rayon pool and send one batch per directory over an unbounded channel. The UI thread owns the tree and applies batches between frames, within a time budget. There are no locks around the tree, so drawing never waits on the scan.

## Sizes are disk usage, in decimal units

Sizes are allocated blocks (`st_blocks * 512`) on Unix, as `du` reports, and file length elsewhere. Hard-linked files are counted once. Display uses decimal units (1 GB = 1000 MB), as Finder does.

## The scan stays on one filesystem

By default a directory on a different device from the scan root is listed but not walked. This avoids double counting through macOS firmlinks and wandering into network mounts. `--cross-filesystems` turns it off.

## Symlinks are never followed

The scanner reports a symlink as its own small entry and never descends through it. Deletion removes the link, never its target, and refuses any item whose real parent folder is outside the scan root.

## Categories are rule-based

Build artifacts are matched by folder name plus, for ambiguous names such as `target`, `dist` and `build`, a marker file next to them (`Cargo.toml`, `package.json`). Caches are known locations under the home folder. Nothing inside a matched folder is classified again, and large files inside one are not listed separately.

## Protected paths come in two kinds

Some paths are protected as a whole subtree (`/System`, `~/.ssh`). Others are protected only themselves (`~/Documents`, `/tmp`), so their contents can still be removed. Any ancestor of the home folder or the scan root is protected. The check runs when a row is drawn and again, against the real filesystem, immediately before removal.

## Trash uses NSFileManager on macOS

The `trash` crate defaults to scripting Finder, which needs an automation permission prompt and is slow. Disklet uses the NSFileManager method instead. Items land in the Trash but may not offer Finder's "Put Back", so the copy says "can be recovered from there".

## The default scan target is the home folder

`disklet` with no argument scans the home folder, because the tool is a cleaner first and a `du` replacement second. A path argument scans that folder.

## The real-Trash test is opt-in

One test moves a fixture file to the real system Trash. It runs only when `DISKLET_TEST_REAL_TRASH=1`, which CI sets, so running the tests locally never adds to a developer's Trash.

## The middle column scrolls and shows every row

The mockups fold small rows into a "47 more" line and group dotfiles as "14 hidden items". The app lists every row and scrolls. Only the preview column, which cannot be scrolled, ends with an "N more" line.

## Copies in a duplicate group are labelled by folder

The group row already shows the file name, so each copy shows the folder it is in. Showing the name
again made copies impossible to tell apart. It is added only when two copies share a folder.

## Ctrl-C quits even while items are being removed

Other keys are ignored during removal. Ctrl-C is kept as an emergency stop, which can leave a removal partly done.

## Large folders are deleted in parts

A permanent delete of a large folder was one call, so the progress box could not move until it ended. A folder with more than 1,000 files is now deleted one subfolder at a time, going by the scanned tree, and then as a whole for what is left.

Each subfolder gets its own check first. It is stricter than the one for items: nothing between the item and the subfolder may have become a link, and folders other users can write to are refused even with `--allow-shared-folders`. When either happens, the rest goes in one call as before, because that call does not follow links inside the item. The item is checked again before that last call. A folder whose files all sit directly in it still shows no percentage.

## Hidden `--render-once` and `--keys` flags

They run the real app without a terminal, replay keys, and print one frame as text. The end-to-end tests and the README screenshots use them. They go through the same safety checks as the interactive app.

## Fixtures never imitate credential files

On 2026-12-31 endpoint security software stopped a session, most likely because a generated demo tree contained fake keychain and SSH key files. Fixtures and tests no longer create anything with such names. The protection rules for those paths are tested on path strings only.

## Benchmarks report a tool that beats Disklet

`dua` scans the benchmark tree about twice as fast. The README shows that number next to Disklet's. Measuring the scanner alone showed the time is in the per-file `lstat` calls, not in building the tree, so the fix is a bulk attribute reader, which is left for after v0.1.

## Folders with unknown contents cannot be marked

An independent review found that a mount point (not walked by default) and an unreadable folder both looked like small finished folders, so the review dialog could promise "0 B, 0 files" for something far larger. Such a folder, and any folder containing one, can no longer be marked. As a backstop, the final check refuses a directory on a different device from its parent.

## Scripted runs are dry runs

`--render-once` with `--keys` runs as a locked dry run unless `DISKLET_ALLOW_SCRIPTED_REMOVAL=1` is set. Only the end-to-end tests set it. Without this, the flag could remove files with nobody looking at the review.

## `build` beside `package.json` is not a build artifact

In Electron and older webpack projects `build/` holds source resources. `build` now needs a Gradle or CMake file next to it. The `~/.m2/repository` rule was dropped because locally installed Maven artifacts cannot be downloaded again.

## Review rounds after v0.1.0

Independent UI/UX, code and security reviews ran twice after v0.1.0, each followed by fixes. The choices below came out of them.

## Items in folders other users can write to are refused

Between the final check and the removal, another user who can rename a folder on the path could swap it for a link to somewhere else. Rather than add a dependency for descriptor-based removal, and because the Trash has no such API at all, Disklet refuses the item when any folder from `/` down to its parent is owned by, or writable by, someone other than the user, root or a trusted group. Drives without permissions (FAT, exFAT, WSL mounts) trip the rule, so `--allow-shared-folders` turns it off.

## On Linux the Trash is only used on the home volume

The `trash` crate uses a `.Trash-<uid>` folder at the top of other volumes and trusts whatever it finds there, which another user can plant. Items on a volume other than the one holding the home Trash are refused for Trash and can be deleted permanently.

## Every user's home gets the home rules

`sudo` changes `HOME`, and a scan of `/Users` or `/home` reaches other people's folders. The standard-folder and credential rules apply to every folder directly under `/Users`, `/home` and `C:\Users`.

## Scripted removal exists only in debug builds

Release binaries always run `--render-once` as a dry run, whatever the environment says.

## A rescan drops marks on duplicates

A rescan invalidates the duplicate groups, and the checks that stop the last copy being removed depend
on them. Marked copies are unmarked and the user is told. A full rescan puts the other marks back when
it finishes; see "`r` rescans everything, `R` one folder" below.

## Release builds abort on panic

A panic on a worker thread would otherwise leave the interface drawing on a restored terminal. The terminal is restored first, then the process ends.

## The three-column layout still starts at 100 columns

A reviewer suggested 110 because names are tighter at 100 than at 99. The chosen design says 100, so it stays.

## Not done: pinning actions by commit, build provenance, a faster allocator for musl builds

Left for later; none affects what the program does to files.

## Interface improvements after v0.1.1

The owner approved these on the design canvas. The screens are in
[design/columns.md](design/columns.md).

## Two pages: Clean up and Disks

Disk usage moved out of the View column to a page of its own, which has room for what fills the disk and
for the other disks. It is shown nowhere else.

## The window takes 90% of the terminal

A heavy border and a margin set Disklet apart from the shell around it. The window never goes below
100 x 30 while the terminal has that much, because the three columns need the room; a smaller terminal
is filled.

## The View column is a plain list

Number, name and size, and a grey row for the current view. The owner turned down versions with bars,
counts, hints and extra spacing.

## `r` rescans everything, `R` one folder

`r` used to read only the folder under the cursor. It now reads the whole tree again and puts the marks back when it finishes, except on
duplicates and on items that are gone. `R` does what `r` did, and drops the marks inside the folder.

## Disks are read on threads of their own

Asking a disk for its space can hang for minutes when it is a network share that is gone. Listing what is
mounted cannot, so the list comes from the system's mount table and each disk is then asked on its own
thread. The list waits 2 seconds. A disk that has not answered is listed without sizes, and is not asked
again until it does answer, so that a dead share cannot collect threads.

Used space is everything in use on the disk. On macOS that is more than `df` shows for `/`, because `df`
counts each APFS volume alone; size and free space are the same. Hidden system volumes, kernel and memory
filesystems, and read-only images such as snaps are left out, unless the scan is on one of them.
