# Columns: revised screens

The TUI direction chosen in [decisions.md](../decisions.md). These screens replace the direction A
mockups in [directions.md](directions.md); the shared rules there still apply. They were drawn on a
character grid and have not been tried in ratatui or a real terminal yet.

## Reading the screens

Each block is 100 x 30 cells, except A5, which is 80 x 24. Plain text cannot show the styles, so the
line above each block says where the cursor is.

| Element | Style | Fallback without colour |
|---|---|---|
| Cursor row | Reverse video, up to the size; the size bar and `▸` are not reversed | Reverse video |
| Active view | Reverse number, bold name | Bold |
| Focused column | Bold title, others dim | Bold |
| Row that can be opened | Cyan `▸`; the name keeps the default colour | `▸` |
| Marked row | Bold yellow, including the size bar | `[x]` |
| Protected row | Dim | ` - ` and the legend line |
| Dry run | Reverse yellow badge, top right of every screen | `DRY RUN` |
| Permanent delete | Red | Double border, `!!`, typed `delete` |
| Checks in the dialog | Green `ok` | `ok` |

## Layout rules

- **Columns at 100 wide:** View 26 cells, current level 36, preview 34, with one-cell borders.
- **Columns at 80 wide:** current level 41, preview 36. The views move to the line under the header.
- **Size bar:** 3 cells in eighth blocks, scaled to the largest row in the column. No bar when it
  would round to nothing.
- **Names:** shorten the project part and keep the leaf whole, as in `websh…/node_modules`.
- **Growing sizes:** `+` sits in its own cell after the size, so sizes stay aligned.
- **Marked view:** always listed as view 7. It shows `none` when nothing is marked.

## Screens

### A1. Scan in progress

Cursor on `Library`, middle column focused, view 1 active.

```text
 disklet  ~                                 scanning  1,912,440 files  227.0 GB  416k files/s  4.6s
 ~ ▸ Library                              reading ~/Library/Containers/com.docker.docker/Data/vms/0
┌─ View ───────────────────┬─ ~ ────────────────────────────────┬─ Library ────────────────────────┐
│1 Folders        227.0 GB+│[ ] Developer           71.8 GB ███▸│ [ ] Containers          22.7 GB+▸│
│                          │[ ] Library             58.4 GB+██▌▸│ [ ] Application Support 19.1 GB+▸│
│  Reclaimable             │[ ] Movies              48.3 GB ██ ▸│ [ ] Caches              12.9 GB+▸│
│2 Large files     44.1 GB+│[ ] Downloads           31.6 GB █▍ ▸│ [ ] Group Containers     3.1 GB ▸│
│3 Caches          12.9 GB+│[ ] Documents            9.7 GB+▍  ▸│ [ ] Mail                 612 MB+▸│
│4 Build artifacts 38.6 GB │[ ] Music                4.1 GB ▏  ▸│  -  Keychains             48 MB  │
│5 Old downloads   19.2 GB │[ ] Desktop              2.3 GB ▏  ▸│ [ ] Developer            queued ▸│
│6 Duplicates           -- │[ ] 14 hidden items      842 MB    ▸│     58 more              queued  │
│                          │[ ] Pictures             queued    ▸│                                  │
│  To review               │                                    │                                  │
│7 Marked             none │                                    │                                  │
│                          │                                    │                                  │
│                          │                                    │                                  │
│+ still growing           │                                    │                                  │
│-- waits for the scan     │                                    │                                  │
│                          │                                    │                                  │
│                          │                                    │                                  │
│                          │                                    │                                  │
│                          │                                    │                                  │
│                          │                                    │                                  │
│                          │                                    │                                  │
│                          │                                    │                                  │
│                          │                                    │  - protected: can't be marked    │
└──────────────────────────┴────────────────────────────────────┴──────────────────────────────────┘
 Nothing marked. Press space on any row, even while the scan is running.

 ↑↓/jk move  ←→/hl out/in  1-7 view  space mark  x review & delete  / filter  s sort  ? help  q quit
```

### A2. Results overview

Cursor on `Library`, middle column focused, view 1 active.

```text
 disklet  ~                                              2,304,118 files  286.4 GB  scanned in 5.5s
 ~ ▸ Library                                                                         sorted by size
┌─ View ───────────────────┬─ ~ ────────────────────────────────┬─ Library ────────────────────────┐
│1 Folders        286.4 GB │[ ] Library             96.2 GB ███▸│ [ ] Containers          31.4 GB ▸│
│                          │[ ] Developer           71.8 GB ██▎▸│ [ ] Caches              24.9 GB ▸│
│  Reclaimable             │[ ] Movies              48.3 GB █▌ ▸│ [ ] Application Support 24.8 GB ▸│
│2 Large files     61.7 GB │[ ] Downloads           31.6 GB █  ▸│ [ ] Developer            9.6 GB ▸│
│3 Caches          27.4 GB │[ ] Documents           18.9 GB ▋  ▸│ [ ] Group Containers     3.1 GB ▸│
│4 Build artifacts 38.9 GB │[ ] Pictures            12.4 GB ▍  ▸│ [ ] Mail                 1.3 GB ▸│
│5 Old downloads   19.2 GB │[ ] Music                4.1 GB ▏  ▸│ [ ] Logs                 412 MB ▸│
│6 Duplicates       8.6 GB │[ ] Desktop              2.3 GB ▏  ▸│ [ ] Safari               233 MB ▸│
│                          │[ ] 14 hidden items      842 MB    ▸│  -  Keychains             48 MB  │
│  To review               │                                    │  -  Preferences           31 MB  │
│7 Marked             none │                                    │     56 more              376 MB  │
│                          │                                    │                                  │
│                          │                                    │                                  │
│  Disk                    │                                    │                                  │
│  ███████████████████░░░░ │                                    │                                  │
│  412.6 of 494.4 GB used  │                                    │                                  │
│  81.8 GB free            │                                    │                                  │
│                          │                                    │                                  │
│                          │                                    │                                  │
│                          │                                    │                                  │
│                          │                                    │                                  │
│                          │                                    │                                  │
│                          │                                    │  - protected: can't be marked    │
└──────────────────────────┴────────────────────────────────────┴──────────────────────────────────┘
 Nothing marked. Press space on a row to mark it. Nothing is removed before you review the list.

 ↑↓/jk move  ←→/hl out/in  1-7 view  space mark  x review & delete  / filter  s sort  ? help  q quit
```

### A3. Drill-down with items marked

Cursor on `webshop/node_modules`, middle column focused, view 4 active. Marking a folder shows its contents as marked too: `[x]` in yellow, but not bold.

```text
 disklet  ~                                              2,304,118 files  286.4 GB  scanned in 5.5s
 Build artifacts ▸ webshop/node_modules                                    64 items  sorted by size
┌─ View ───────────────────┬─ Build artifacts ──────────────────┬─ node_modules ───────────────────┐
│1 Folders        286.4 GB │[x] ios-app/DerivedData 11.8 GB ███▸│ [x] .pnpm                4.9 GB ▸│
│                          │[x] websh…/node_modules  6.8 GB █▊ ▸│ [x] @next                612 MB ▸│
│  Reclaimable             │[x] rust-playgr…/target  6.4 GB █▋ ▸│ [x] @swc                 388 MB ▸│
│2 Large files     61.7 GB │[ ] ml-experimen…/.venv  4.9 GB █▎ ▸│ [x] typescript           231 MB ▸│
│3 Caches          27.4 GB │[ ] webshop/.next        3.1 GB ▊  ▸│ [x] esbuild              187 MB ▸│
│4 Build artifacts 38.9 GB │[ ] ios-app/Pods         2.7 GB ▋  ▸│ [x] 1,204 more           482 MB  │
│5 Old downloads   19.2 GB │[ ] webshop/dist         1.4 GB ▍  ▸│                                  │
│6 Duplicates       8.6 GB │[ ] notes…/node_modules  1.2 GB ▎  ▸│                                  │
│                          │[ ] infra/.terraform     212 MB    ▸│                                  │
│  To review               │[ ] scrat…/node_modules  148 MB    ▸│                                  │
│7 Marked  5       36.1 GB │[ ] notes-site/.astro     61 MB    ▸│                                  │
│                          │[ ] dotfi…/node_modules   54 MB    ▸│                                  │
│                          │[ ] ml-exp…/__pycache__   38 MB    ▸│                                  │
│  Disk                    │[ ] thesis/build          33 MB    ▸│                                  │
│  ███████████████████░░░░ │[ ] infra/.venv           29 MB    ▸│                                  │
│  412.6 of 494.4 GB used  │[ ] scratch/target        21 MB    ▸│                                  │
│  81.8 GB free            │[ ] webshop/.turbo         9 MB    ▸│                                  │
│                          │    47 more                7 MB     │ ──────────────────────────────── │
│                          │                                    │ ~/Developer/webshop/node_modules │
│                          │                                    │ 91,344 files  last used 5 wk ago │
│                          │                                    │ Build artifact (npm)             │
│                          │                                    │ Rebuild with: npm install        │
│                          │                                    │                                  │
└──────────────────────────┴────────────────────────────────────┴──────────────────────────────────┘
 Marked 5 items   36.1 GB will be freed                            x review & delete   u unmark all

 ↑↓/jk move  ←→/hl out/in  1-7 view  space mark  x review & delete  / filter  s sort  ? help  q quit
```

### A8. Marked view

Cursor on `Xcode_15.4.xip`, middle column focused, view 7 active. A file has no `▸`, so the right column describes it.

```text
 disklet  ~                                              2,304,118 files  286.4 GB  scanned in 5.5s
 Marked ▸ Xcode_15.4.xip                                                    5 items  sorted by size
┌─ View ───────────────────┬─ Marked ───────────────────────────┬─ Xcode_15.4.xip ─────────────────┐
│1 Folders        286.4 GB │[x] ios-app/DerivedData 11.8 GB ███▸│ ~/Downloads/Xcode_15.4.xip       │
│                          │[x] Xcode_15.4.xip       7.9 GB ██  │ 7.9 GB  1 file                   │
│  Reclaimable             │[x] websh…/node_modules  6.8 GB █▊ ▸│                                  │
│2 Large files     61.7 GB │[x] rust-playgr…/target  6.4 GB █▋ ▸│ Old download                     │
│3 Caches          27.4 GB │[x] com.spotify.client   3.2 GB ▉  ▸│ downloaded 19 mo ago,            │
│4 Build artifacts 38.9 GB │                                    │ never opened since               │
│5 Old downloads   19.2 GB │    space unmarks a row             │                                  │
│6 Duplicates       8.6 GB │    u unmarks everything            │                                  │
│                          │    x reviews the list              │                                  │
│  To review               │                                    │                                  │
│7 Marked  5       36.1 GB │                                    │                                  │
│                          │                                    │                                  │
│                          │                                    │                                  │
│  Disk                    │                                    │                                  │
│  ███████████████████░░░░ │                                    │                                  │
│  412.6 of 494.4 GB used  │                                    │                                  │
│  81.8 GB free            │                                    │                                  │
│                          │                                    │                                  │
│                          │                                    │                                  │
│                          │                                    │                                  │
│                          │                                    │                                  │
│                          │                                    │                                  │
│                          │                                    │                                  │
└──────────────────────────┴────────────────────────────────────┴──────────────────────────────────┘
 Marked 5 items   36.1 GB will be freed                            x review & delete   u unmark all

 ↑↓/jk move  ←→/hl out/in  1-7 view  space mark  x review & delete  / filter  s sort  ? help  q quit
```

### A4. Delete confirmation: Move to Trash

The screen behind the dialog is dim. The footer shows the dialog's keys.

```text
 disklet  ~                                              2,304,118 files  286.4 GB  scanned in 5.5s
 Build artifacts ▸ webshop/node_modules                                    64 items  sorted by size
┌─ View ───────────────────┬─ Build artifacts ──────────────────┬─ node_modules ───────────────────┐
│1 Folders        286.4 GB │[x] ios-app/DerivedData 11.8 GB ███▸│ [x] .pnpm                4.9 GB ▸│
│                          │[x] websh…/node_modules  6.8 GB █▊ ▸│ [x] @next                612 MB ▸│
│  Reclaima┌─ Move 5 items to Trash ────────────────────────────────────────────────────┐  388 MB ▸│
│2 Large fi│                                                                            │  231 MB ▸│
│3 Caches  │   11.8 GB   ~/Developer/ios-app/DerivedData                  48,210 files  │  187 MB ▸│
│4 Build ar│    7.9 GB   ~/Downloads/Xcode_15.4.xip                            1 file   │  482 MB  │
│5 Old down│    6.8 GB   ~/Developer/webshop/node_modules                 91,344 files  │          │
│6 Duplicat│    6.4 GB   ~/Developer/rust-playground/target               22,871 files  │          │
│          │    3.2 GB   ~/Library/Caches/com.spotify.client               6,402 files  │          │
│  To revie│  ────────                                                   ─────────────  │          │
│7 Marked  │   36.1 GB   will be freed                                   168,828 files  │          │
│          │                                                                            │          │
│          │  Items go to the Trash and can be put back from there.                     │          │
│  Disk    │  The space is released when the Trash is emptied.                          │          │
│  ████████│                                                                            │          │
│  412.6 of│  ok  all inside ~     ok  none protected     ok  symlinks not followed     │          │
│  81.8 GB │                                                                            │          │
│          │   enter   Move to Trash       D  Delete permanently…       esc  Cancel     │───────── │
│          │  Dry run is off. Press n to turn it on.                                    │e_modules │
│          │                                                                            │ 5 wk ago │
│          └────────────────────────────────────────────────────────────────────────────┘          │
│                          │                                    │ Rebuild with: npm install        │
│                          │                                    │                                  │
└──────────────────────────┴────────────────────────────────────┴──────────────────────────────────┘
 Marked 5 items   36.1 GB will be freed                            x review & delete   u unmark all

 enter move to Trash   D delete permanently…   n dry run on   esc cancel
```

### A6a. Delete confirmation: dry run on

Both `DRY RUN` badges are reverse yellow.

```text
 disklet  ~                                   2,304,118 files  286.4 GB  scanned in 5.5s   DRY RUN
 Build artifacts ▸ webshop/node_modules                                    64 items  sorted by size
┌─ View ───────────────────┬─ Build artifacts ──────────────────┬─ node_modules ───────────────────┐
│1 Folders        286.4 GB │[x] ios-app/DerivedData 11.8 GB ███▸│ [x] .pnpm                4.9 GB ▸│
│          ┌─ Would remove 5 items (Move to Trash) ─────────────────────────────────────┐  612 MB ▸│
│  Reclaima│                                                                            │  388 MB ▸│
│2 Large fi│   DRY RUN   Nothing will be removed. You get a report instead.             │  231 MB ▸│
│3 Caches  │                                                                            │  187 MB ▸│
│4 Build ar│   11.8 GB   ~/Developer/ios-app/DerivedData                  48,210 files  │  482 MB  │
│5 Old down│    7.9 GB   ~/Downloads/Xcode_15.4.xip                            1 file   │          │
│6 Duplicat│    6.8 GB   ~/Developer/webshop/node_modules                 91,344 files  │          │
│          │    6.4 GB   ~/Developer/rust-playground/target               22,871 files  │          │
│  To revie│    3.2 GB   ~/Library/Caches/com.spotify.client               6,402 files  │          │
│7 Marked  │  ────────                                                   ─────────────  │          │
│          │   36.1 GB   would be freed                                  168,828 files  │          │
│          │                                                                            │          │
│  Disk    │  In a real run these items would go to the Trash. The space is             │          │
│  ████████│  released when the Trash is emptied.                                       │          │
│  412.6 of│                                                                            │          │
│  81.8 GB │  ok  all inside ~     ok  none protected     ok  symlinks not followed     │          │
│          │                                                                            │───────── │
│          │   enter   Run dry run       D  Delete permanently…       esc  Cancel       │e_modules │
│          │  Dry run is on. Press n to turn it off.                                    │ 5 wk ago │
│          │                                                                            │          │
│          └────────────────────────────────────────────────────────────────────────────┘ll        │
│                          │                                    │                                  │
└──────────────────────────┴────────────────────────────────────┴──────────────────────────────────┘
 Marked 5 items   36.1 GB will be freed                            x review & delete   u unmark all

 enter run dry run   D delete permanently…   n dry run off   esc cancel
```

### A6b. Delete confirmation: permanent delete

The border, the title, the `!!` line and the typed word are red. Only the word, `enter` and `esc` work here.

```text
 disklet  ~                                              2,304,118 files  286.4 GB  scanned in 5.5s
 Build artifacts ▸ webshop/node_modules                                    64 items  sorted by size
┌─ View ───────────────────┬─ Build artifacts ──────────────────┬─ node_modules ───────────────────┐
│1 Folders        286.4 GB │[x] ios-app/DerivedData 11.8 GB ███▸│ [x] .pnpm                4.9 GB ▸│
│          ╔═ Delete 5 items permanently ═══════════════════════════════════════════════╗  612 MB ▸│
│  Reclaima║                                                                            ║  388 MB ▸│
│2 Large fi║   11.8 GB   ~/Developer/ios-app/DerivedData                  48,210 files  ║  231 MB ▸│
│3 Caches  ║    7.9 GB   ~/Downloads/Xcode_15.4.xip                            1 file   ║  187 MB ▸│
│4 Build ar║    6.8 GB   ~/Developer/webshop/node_modules                 91,344 files  ║  482 MB  │
│5 Old down║    6.4 GB   ~/Developer/rust-playground/target               22,871 files  ║          │
│6 Duplicat║    3.2 GB   ~/Library/Caches/com.spotify.client               6,402 files  ║          │
│          ║  ────────                                                   ─────────────  ║          │
│  To revie║   36.1 GB   freed immediately                               168,828 files  ║          │
│7 Marked  ║                                                                            ║          │
│          ║   !!   This cannot be undone. These items will not go to the Trash.        ║          │
│          ║                                                                            ║          │
│  Disk    ║  ok  all inside ~     ok  none protected     ok  symlinks not followed     ║          │
│  ████████║                                                                            ║          │
│  412.6 of║  Type delete to confirm:  del_                                             ║          │
│  81.8 GB ║  enter works once the word is complete. All other keys are off.            ║          │
│          ║                                                                            ║───────── │
│          ║  esc cancel     Dry run is off.                                            ║e_modules │
│          ║                                                                            ║ 5 wk ago │
│          ╚════════════════════════════════════════════════════════════════════════════╝          │
│                          │                                    │ Rebuild with: npm install        │
│                          │                                    │                                  │
└──────────────────────────┴────────────────────────────────────┴──────────────────────────────────┘
 Marked 5 items   36.1 GB will be freed                            x review & delete   u unmark all

 delete type to confirm   esc cancel
```

### A9. Removal in progress

Drawn over the dim columns, where the review was. The list stays and each row resolves in place.

```text
┌─ Deleting 5 items permanently ─────────────────────────────────────────────┐
│                                                                            │
│  ok  11.8 GB   ~/Developer/ios-app/DerivedData                             │
│  ok   7.9 GB   ~/Downloads/Xcode_15.4.xip                                  │
│  ▸    6.8 GB   ~/Developer/webshop/node_modules                        45% │
│       6.4 GB   ~/Developer/rust-playground/target                          │
│       3.2 GB   ~/Library/Caches/com.spotify.client                         │
│                                                                            │
│  ██████████████████████████████████████████░░░░░░░░░░░░░░░░░░░░░░░░░░  63% │
│  22.8 GB of 36.1 GB     2 of 5 items     14s                               │
│                                                                            │
└────────────────────────────────────────────────────────────────────────────┘
```

- **Marks:** green `ok` for a finished item, cyan `▸` for the current one, red `!!` for one that was
  refused or failed. Waiting items have no mark.
- **Percentage:** on the current row only, and only once part of it is gone. Items going to the
  Trash move in one step, so they never show one.
- **Total:** by size. Items that failed are left out of both numbers, and `1 failed` is added in red.
- **Long lists:** the current row stays in view between `… 12 above` and `… and 9 more`.
- **Title:** `Moving 5 items to the Trash` or `Checking 5 items` in the other two cases.

### A5. Drill-down at 80 x 24

Cursor on `webshop/node_modules`. The active view is in brackets.

```text
 disklet  ~                          2,304,118 files  286.4 GB  scanned in 5.5s
 1 Folders  2 Large  3 Caches  [4 Build 38.9 GB]  5 Old dl  6 Dupes  7 Marked 5
┌─ Build artifacts ───────────────────────┬─ node_modules ─────────────────────┐
│[x] ios-app/DerivedData      11.8 GB ███▸│ [x] .pnpm                  4.9 GB ▸│
│[x] webshop/node_modules      6.8 GB █▊ ▸│ [x] @next                  612 MB ▸│
│[x] rust-playground/target    6.4 GB █▋ ▸│ [x] @swc                   388 MB ▸│
│[ ] ml-experiments/.venv      4.9 GB █▎ ▸│ [x] typescript             231 MB ▸│
│[ ] webshop/.next             3.1 GB ▊  ▸│ [x] esbuild                187 MB ▸│
│[ ] ios-app/Pods              2.7 GB ▋  ▸│ [x] 1,204 more             482 MB  │
│[ ] webshop/dist              1.4 GB ▍  ▸│                                    │
│[ ] notes-site/node_modules   1.2 GB ▎  ▸│                                    │
│[ ] infra/.terraform          212 MB    ▸│                                    │
│[ ] scratch/node_modules      148 MB    ▸│                                    │
│[ ] notes-site/.astro          61 MB    ▸│                                    │
│[ ] dotfiles-o…/node_modules   54 MB    ▸│                                    │
│[ ] ml-experime…/__pycache__   38 MB    ▸│ ────────────────────────────────── │
│[ ] thesis/build               33 MB    ▸│ ~/Developer/webshop/node_modules   │
│[ ] infra/.venv                29 MB    ▸│ 91,344 files  last used 5 wk ago   │
│[ ] scratch/target             21 MB    ▸│ Build artifact (npm)               │
│[ ] webshop/.turbo              9 MB    ▸│ Rebuild with: npm install          │
│    47 more                     7 MB     │                                    │
└─────────────────────────────────────────┴────────────────────────────────────┘
 Marked 5 items   36.1 GB will be freed        x review & delete   u unmark all
 ↑↓/jk move  ←→/hl out/in  1-7 view  space mark  x review  ? help  q quit
```

### A7. Help

Opened with `?` over the overview, which is dim behind it.

```text
 disklet  ~                                              2,304,118 files  286.4 GB  scanned in 5.5s
 ~ ▸ Library                                                                         sorted by size
┌─ Help ───────────────────────────────────────────────────────────────────────────────────────────┐
│                                                                                                  │
│  Move                                              View                                          │
│  ↑ ↓   k j      Move in the column                 /           Filter this column by name        │
│  → l enter      Open the row                       s           Sort: size, name, last used       │
│  ← h            Back to the parent                 o           Reveal in file manager            │
│  g G            First / last row                   r           Rescan this folder                │
│  1-7            Go to a view, 7 is Marked                                                        │
│                                                    On screen                                     │
│  Mark and remove                                   [x]         Marked                            │
│  space          Mark or unmark the row              -          Protected, can't be marked        │
│  x              Review and delete                  ▸           Can be opened                     │
│  u              Unmark everything                  +           Still growing, scan running       │
│  n              Dry run on or off                   DRY RUN    Nothing will be removed           │
│                                                                                                  │
│  In the review                                     Disklet                                       │
│  enter          Confirm: move to Trash             ?           Close this help                   │
│  D              Choose permanent delete            q           Quit, nothing is removed          │
│  delete         Type to delete permanently                                                       │
│  esc            Cancel, nothing is removed                                                       │
│                                                                                                  │
│                                                                                                  │
│                                                                                                  │
│                                                                                                  │
└──────────────────────────────────────────────────────────────────────────────────────────────────┘
 Nothing marked. Press space on a row to mark it. Nothing is removed before you review the list.

 ? close help   esc close help   q quit
```

## Key bindings

| Key | Action |
|---|---|
| `↑` `↓` / `k` `j` | Move in the focused column |
| `→` / `l` / `enter` | Open the row |
| `←` / `h` | Back to the parent column |
| `g` / `G` | First / last row |
| `1` to `7` | Go to a view: Folders, Large files, Caches, Build artifacts, Old downloads, Duplicates, Marked |
| `space` | Mark or unmark the row |
| `x` | Review marked items and delete |
| `u` | Unmark everything |
| `/` | Filter the focused column by name |
| `s` | Cycle sort: size, name, last used |
| `o` | Reveal in the system file manager |
| `n` | Turn dry run on or off |
| `r` | Rescan the folder under the cursor |
| `?` / `q` | Help / quit |

In the confirmation dialog:

| Key | Action |
|---|---|
| `enter` | Move to Trash, or run the dry run |
| `D` | Choose permanent delete |
| `n` | Turn dry run on or off, except while typing `delete` |
| `esc` | Cancel; nothing is removed |
