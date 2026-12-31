# Disklet TUI: three design directions

Status: decided. Direction A, Columns, was chosen on 2026-12-31 and then revised; its current screens
are in [columns.md](columns.md). This proposal, including its recommendation of B, is kept for reference.

Disklet scans a disk or folder, shows what takes the space, and lets the user mark things, review
the list, and move them to the Trash. The reference is the macOS Storage clean-up window: category
tabs with sizes, a largest-first list with drill-down, review, then delete. The three directions
below keep that clarity but organise the screen around three different questions:

| Direction | The screen answers | Organising principle |
|---|---|---|
| A. Columns | "Where am I in the tree?" | Miller columns; categories are virtual folders |
| B. Triage | "What should I deal with next?" | One ranked list per category tab, with a basket that is always visible |
| C. Map | "What is this disk made of?" | A proportional map on top, pick a slice, see its biggest items |

## Shared rules

These hold in every direction, so the mockups can be compared on layout alone.

- **Same data everywhere.** All mockups show one scan of `~` (286.4 GB, 2,304,118 files) and the
  same five marked items (36.1 GB), so you can compare like with like.
- **Reading the mockups.** `>` is the cursor row (reverse video in the app). `*` is the selected
  row in a pane that does not have focus (bold in the app). `[x]` marked, `[ ]` not marked, ` - `
  protected and not markable. `▸` means the row can be opened. A size ending in `+` is still
  growing because the scan has not finished that subtree; `queued` means not started.
- **Streaming.** Rows appear and re-sort while the scan runs, at most four times a second. The
  cursor stays on its item, not on its row number. Marking works during the scan.
- **Marking and review.** `space` marks a file or folder anywhere. Marked items collect in one
  pending list with a running total. `x` opens the review. Nothing is removed before the review
  is confirmed.
- **Trash first.** The default action moves items to the system Trash. The copy says so honestly:
  space is released when the Trash is emptied. Permanent delete is a separate, louder choice.
- **Dry run.** When on, a `DRY RUN` badge sits in the top right of every screen, the review says
  "would remove", and the confirm key runs a report instead of removing anything. To cover all
  three states, the confirmation mockups differ on purpose: A shows Move to Trash, B shows dry
  run on, C shows permanent delete. Each direction supports all three.
- **Protected paths.** System-critical paths show ` - ` where the checkbox would be, are drawn
  dim, and `space` on them shows a one-line reason in the status line instead of marking.
- **Colour.** 16 ANSI colours only, and every colour has a text or shape fallback, listed per
  direction. Red is reserved for permanent delete. Yellow means "marked" or "dry run".
- **Sizes and paths.** Sizes are right-aligned in a fixed 8-character column (`23.4 GB`). Paths
  are truncated in the middle with `…` so both the project and the leaf name survive.
- **Keys.** Arrows and vim keys both work everywhere. The footer always shows the keys that apply
  to the focused pane, and `?` opens the full list.

---

## Direction A: Columns

The whole app is one Miller-column browser, the same model as the File Browser tab in the macOS
window. The leftmost column is fixed and lists the views: the real folder tree first, then the
five reclaimable categories as if they were folders. Moving right drills in, moving left backs
out, and the rightmost column always previews what the cursor row contains, or describes it when
it is a file. It suits people who think in paths and want to understand a tree before deleting
from it, and anyone who has used ranger, lf or Finder's column view.

### A1. Scan in progress

```text
 disklet  ~                                 scanning  1,912,440 files  227.0 GB  416k files/s  4.6s
 ~ ▸ Library                              reading ~/Library/Containers/com.docker.docker/Data/vms/0
┌─ View ──────────────────┬─ ~ ────────────────────────────────┬─ Library ─────────────────────────┐
│*Folders        227.0 GB+│ [ ] Developer             71.8 GB ▸│ [ ] Containers           22.7 GB+▸│
│                         │>[ ] Library               58.4 GB+▸│ [ ] Application Support  19.1 GB+▸│
│ Reclaimable             │ [ ] Movies                48.3 GB ▸│ [ ] Caches               12.9 GB+▸│
│ Large files     44.1 GB+│ [ ] Downloads             31.6 GB ▸│ [ ] Group Containers      3.1 GB ▸│
│ Caches          12.9 GB+│ [ ] Documents              9.7 GB+▸│ [ ] Mail                  612 MB+▸│
│ Build artifacts 38.6 GB │ [ ] Music                  4.1 GB ▸│  -  Keychains              48 MB  │
│ Old downloads   19.2 GB │ [ ] Desktop                2.3 GB ▸│ [ ] Developer             queued ▸│
│ Duplicates           -- │ [ ] 14 hidden items        842 MB ▸│ [ ] 58 more               queued  │
│                         │ [ ] Pictures               queued ▸│                                   │
│ + still growing         │                                    │                                   │
│ -- waits for the scan   │                                    │                                   │
│                         │                                    │                                   │
│                         │                                    │                                   │
│                         │                                    │                                   │
│                         │                                    │                                   │
│                         │                                    │                                   │
│                         │                                    │                                   │
│                         │                                    │                                   │
│                         │                                    │                                   │
│                         │                                    │                                   │
│                         │                                    │                                   │
│                         │                                    │                                   │
└─────────────────────────┴────────────────────────────────────┴───────────────────────────────────┘
 Nothing marked. Press space on any row, even while the scan is running.
 ↑↓/jk move   ←→/hl out/in   space mark   x review & delete   / filter   s sort   ? help   q quit
```

### A2. Results overview

```text
 disklet  ~                                              2,304,118 files  286.4 GB  scanned in 5.5s
 ~ ▸ Library                                                                         sorted by size
┌─ View ──────────────────┬─ ~ ────────────────────────────────┬─ Library ─────────────────────────┐
│*Folders         286.4 GB│>[ ] Library                96.2 GB▸│ [ ] Containers            31.4 GB▸│
│                         │ [ ] Developer              71.8 GB▸│ [ ] Caches                24.9 GB▸│
│ Reclaimable             │ [ ] Movies                 48.3 GB▸│ [ ] Application Support   24.8 GB▸│
│ Large files      61.7 GB│ [ ] Downloads              31.6 GB▸│ [ ] Developer              9.6 GB▸│
│ Caches           27.4 GB│ [ ] Documents              18.9 GB▸│ [ ] Group Containers       3.1 GB▸│
│ Build artifacts  38.9 GB│ [ ] Pictures               12.4 GB▸│ [ ] Mail                   1.3 GB▸│
│ Old downloads    19.2 GB│ [ ] Music                   4.1 GB▸│ [ ] Logs                   412 MB▸│
│ Duplicates        8.6 GB│ [ ] Desktop                 2.3 GB▸│ [ ] Safari                 233 MB▸│
│                         │ [ ] 14 hidden items         842 MB▸│  -  Keychains               48 MB │
│                         │                                    │  -  Preferences             31 MB │
│ Disk                    │                                    │ [ ] 56 more                376 MB │
│ ███████████████████▎░░░ │                                    │                                   │
│ 412.6 of 494.4 GB used  │                                    │                                   │
│ 81.8 GB free            │                                    │                                   │
│                         │                                    │                                   │
│                         │                                    │                                   │
│                         │                                    │                                   │
│                         │                                    │                                   │
│                         │                                    │                                   │
│                         │                                    │                                   │
│                         │                                    │ - protected: can't be marked      │
│                         │                                    │                                   │
└─────────────────────────┴────────────────────────────────────┴───────────────────────────────────┘
 Nothing marked.
 ↑↓/jk move   ←→/hl out/in   space mark   x review & delete   / filter   s sort   ? help   q quit
```

### A3. Drill-down (Build artifacts, three items marked here, two marked earlier elsewhere)

```text
 disklet  ~                                              2,304,118 files  286.4 GB  scanned in 5.5s
 Build artifacts ▸ webshop/node_modules                                    64 items  sorted by size
┌─ View ──────────────────┬─ Build artifacts ──────────────────┬─ node_modules ────────────────────┐
│ Folders         286.4 GB│ [x] ios-app/DerivedData    11.8 GB▸│ [x] .pnpm                  4.9 GB▸│
│                         │>[x] webshop/node_modules    6.8 GB▸│ [x] @next                  612 MB▸│
│ Reclaimable             │ [x] rust-play…und/target    6.4 GB▸│ [x] @swc                   388 MB▸│
│ Large files      61.7 GB│ [ ] ml-experiments/.venv    4.9 GB▸│ [x] typescript             231 MB▸│
│ Caches           27.4 GB│ [ ] webshop/.next           3.1 GB▸│ [x] esbuild                187 MB▸│
│*Build artifacts  38.9 GB│ [ ] ios-app/Pods            2.7 GB▸│ [x] 1,204 more             482 MB │
│ Old downloads    19.2 GB│ [ ] webshop/dist            1.4 GB▸│                                   │
│ Duplicates        8.6 GB│ [ ] notes-sit…de_modules    1.2 GB▸│                                   │
│                         │ [ ] infra/.terraform        212 MB▸│                                   │
│                         │ [ ] scratch/node_modules    148 MB▸│                                   │
│ Disk                    │ [ ] notes-site/.astro        61 MB▸│                                   │
│ ███████████████████▎░░░ │ [ ] dotfiles-…de_modules     54 MB▸│                                   │
│ 412.6 of 494.4 GB used  │ [ ] ml-experi…_pycache__     38 MB▸│                                   │
│ 81.8 GB free            │ [ ] thesis/build             33 MB▸│                                   │
│                         │ [ ] infra/.venv              29 MB▸│ ───────────────────────────────── │
│                         │ [ ] scratch/target           21 MB▸│ ~/Developer/webshop/node_modules  │
│                         │ [ ] webshop/.turbo            9 MB▸│ 91,344 files   last used 5 wk ago │
│                         │     47 more                   7 MB │ Build artifact (npm)              │
│                         │                                    │ Rebuild with: npm install         │
│                         │                                    │                                   │
│                         │                                    │                                   │
│                         │                                    │                                   │
└─────────────────────────┴────────────────────────────────────┴───────────────────────────────────┘
 Marked 5 items   36.1 GB will be freed                            x review & delete   u unmark all
 ↑↓/jk move   ←→/hl out/in   space mark   x review & delete   / filter   s sort   ? help   q quit
```

### A4. Delete confirmation (Move to Trash)

```text
 disklet  ~                                              2,304,118 files  286.4 GB  scanned in 5.5s
 Build artifacts ▸ webshop/node_modules                                    64 items  sorted by size
┌─ View ──────────────────┬─ Build artifacts ──────────────────┬─ node_modules ────────────────────┐
│ Folders         286.4 GB│ [x] ios-app/DerivedData    11.8 GB▸│ [x] .pnpm                  4.9 GB▸│
│                         │>[x] webshop/node_modules    6.8 GB▸│ [x] @next                  612 MB▸│
│ Reclaimable             │ [x] rust-play…und/target    6.4 GB▸│ [x] @swc                   388 MB▸│
│ Large fi ┌─ Move 5 items to Trash ────────────────────────────────────────────────────┐   231 MB▸│
│ Caches   │                                                                            │   187 MB▸│
│*Build ar │   11.8 GB   ~/Developer/ios-app/DerivedData                48,210 files    │   482 MB │
│ Old down │    7.9 GB   ~/Downloads/Xcode_15.4.xip                          1 file     │          │
│ Duplicat │    6.8 GB   ~/Developer/webshop/node_modules               91,344 files    │          │
│          │    6.4 GB   ~/Developer/rust-playground/target             22,871 files    │          │
│          │    3.2 GB   ~/Library/Caches/com.spotify.client             6,402 files    │          │
│ Disk     │  ────────                                                                  │          │
│ ████████ │   36.1 GB   will be freed                                 168,828 files    │          │
│ 412.6 of │                                                                            │          │
│ 81.8 GB  │  Items go to the Trash and can be put back from there.                     │          │
│          │  The space is released when the Trash is emptied.                          │ ──────── │
│          │                                                                            │ modules  │
│          │  enter  Move to Trash       D  Delete permanently…       esc  Cancel       │ 5 wk ago │
│          │  Dry run is off. Press n to turn it on.                                    │          │
│          └────────────────────────────────────────────────────────────────────────────┘          │
│                         │                                    │                                   │
│                         │                                    │                                   │
│                         │                                    │                                   │
└─────────────────────────┴────────────────────────────────────┴───────────────────────────────────┘
 Marked 5 items   36.1 GB will be freed                            x review & delete   u unmark all
 ↑↓/jk move   ←→/hl out/in   space mark   x review & delete   / filter   s sort   ? help   q quit
```

### Key bindings

| Key | Action |
|---|---|
| `↑` `↓` / `k` `j` | Move in the focused column |
| `→` / `l` / `enter` | Open the row (shift columns left) |
| `←` / `h` | Back to the parent column |
| `g` / `G` | First / last row |
| `space` | Mark or unmark the row |
| `x` | Review marked items and delete |
| `u` | Unmark everything |
| `/` | Filter the focused column by name |
| `s` | Cycle sort: size, name, last used |
| `o` | Reveal in the system file manager |
| `n` | Turn dry run on or off |
| `r` | Rescan the folder under the cursor |
| `?` / `q` | Help / quit |

### Colour

Cyan for rows that can be opened (fallback: `▸`). Bold yellow for marked rows (fallback: `[x]`).
Dim grey for protected rows (fallback: ` - ` and a legend line). Reverse video for the cursor,
bold for the trail of selected ancestors. Red only on the permanent-delete choice.

### Trade-offs

- **Strength: context is never lost.** Parent, current level and contents are on screen at once,
  so "what is this and where does it live" needs no extra keypress. Categories and folders share
  one navigation model, so there is only one thing to learn.
- **Weakness: width.** Three columns leave about 20 characters per name. Category rows need
  `project/dir` names and get truncated (`rust-play…und/target`). There is no room for
  proportional bars or a "last used" column, so sizes are compared by reading numbers.
- **Weakness: the basket is a one-line summary.** What is marked elsewhere is invisible until the
  review opens. Deletion feels like a side action of browsing, not the point of the app.
- **Cost: medium.** Three synchronised list states, column shifting, and a preview that must
  render partial results during a scan. No custom widgets.
- **At 80×24:** drops to two columns (current and preview, 39 characters each). The view list
  moves into a one-line switcher above the columns (`1 Folders  2 Large  3 Caches …`). Still
  usable, but the "see three levels at once" advantage is gone.

---

## Direction B: Triage

The app is an inbox of things you could remove. Each category is a tab with its total, each tab
is one flat list sorted largest first, and every row is a decision: mark it or move on. The list
you are building, with its running total, is always on screen at the right, so the review-then-
delete flow is the visible spine of the app instead of a dialog at the end. The folder tree still
exists, as the last tab. It suits people who opened the app to get space back quickly and do not
want to explore a tree to find out where to look.

### B1. Scan in progress

```text
 disklet  ~                                 scanning  1,912,440 files  227.0 GB  416k files/s  4.6s
 1 Everything  2 Large files  3 Caches  4 Build artifacts  5 Old downloads  6 Duplicates  7 Folders
  103.9 GB+      44.1 GB+     12.9 GB+       38.6 GB           19.2 GB       after scan   227.0 GB+
─━━━━━━━━━━━━───────────────────────────────────────────────────────────────────────────────────────
       Size        Path                            Kind    Last    │ Marked                 0 items
  [ ]  11.8 GB ██████ ~/Developer/ios-app/DerivedData build   3 mo │ ──────────────────────────────
  [ ]   9.4 GB ████▊  ~/Movies/Screen…ite-keynote.mov large  14 mo │                                
 >[ ]   7.9 GB ████   ~/Downloads/Xcode_15.4.xip      old dl 19 mo │ Nothing marked yet.
  [ ]   6.8 GB ███▌   ~/Developer/web…op/node_modules build   5 wk │                                
  [ ]   6.4 GB ███▎   ~/Developer/rus…ayground/target build   2 mo │ Press space on a row to add
  [ ]   5.2 GB ██▋    ~/Movies/raw-fo…age-2024-11.mp4 large  25 mo │ it here. Nothing is removed
  [ ]   4.9 GB ██▌    ~/Developer/ml-…periments/.venv build   8 mo │ until you review the list.
  [ ]   4.4 GB ██▎    ~/Downloads/ubu…sktop-amd64.iso old dl 11 mo │                                
  [ ]   3.9 GB ██     ~/Movies/wedding-4k-master.mov  large    3 y │                                
  [ ]   3.6 GB █▉     ~/Library/Caches/Homebrew       cache    6 d │                                
  [ ]   3.1 GB █▋     ~/Developer/webshop/.next       build   5 wk │                                
  [ ]   2.7 GB █▍     ~/Developer/ios-app/Pods        build   3 mo │                                
  [ ]   2.4 GB █▎     ~/Downloads/Fig…rt-final-v3.zip old dl  7 mo │                                
       more arriving; the list re-sorts, the cursor keeps its row  │                                
                                                                   │                                
                                                                   │                                
                                                                   │                                
                                                                   │                                
───────────────────────────────────────────────────────────────────┴────────────────────────────────
 ~/Downloads/Xcode_15.4.xip
 7.9 GB   1 file   downloaded 19 mo ago, never opened since   Old download
 ↑↓/jk move  space mark  enter open  1-7 tab  x review & delete  / filter  s sort  ? help  q quit
```

### B2. Results overview (the Everything tab: all categories merged, each item counted once)

```text
 disklet  ~                                              2,304,118 files  286.4 GB  scanned in 5.5s
 1 Everything  2 Large files  3 Caches  4 Build artifacts  5 Old downloads  6 Duplicates  7 Folders
   141.3 GB       61.7 GB     27.4 GB        38.9 GB           19.2 GB         8.6 GB     286.4 GB
─━━━━━━━━━━━━───────────────────────────────────────────────────────────────────────────────────────
       Size        Path                            Kind    Last    │ Marked                 2 items
 >[ ]  14.6 GB ██████ ~/Library/Conta…data/Docker.raw large    2 d │ ──────────────────────────────
  [ ]  11.8 GB ████▉  ~/Developer/ios-app/DerivedData build   3 mo │   7.9 GB  Xcode_15.4.xip
  [ ]   9.4 GB ███▉   ~/Movies/Screen…ite-keynote.mov large  14 mo │   3.2 GB  Caches/co…ify.client
  [x]   7.9 GB ███▎   ~/Downloads/Xcode_15.4.xip      old dl 19 mo │                                
  [ ]   6.8 GB ██▊    ~/Developer/web…op/node_modules build   5 wk │                                
  [ ]   6.4 GB ██▋    ~/Developer/rus…ayground/target build   2 mo │                                
  [ ]   6.1 GB ██▌    ~/Library/Cache….apple.dt.Xcode cache    2 d │                                
  [ ]   5.2 GB ██▏    ~/Movies/raw-fo…age-2024-11.mp4 large  25 mo │                                
  [ ]   4.9 GB ██     ~/Developer/ml-…periments/.venv build   8 mo │                                
  [ ]   4.4 GB █▊     ~/Downloads/ubu…sktop-amd64.iso old dl 11 mo │                                
  [ ]   3.9 GB █▋     ~/Movies/wedding-4k-master.mov  large    3 y │ Will free              11.1 GB
  [ ]   3.6 GB █▌     ~/Library/Caches/Homebrew       cache    6 d │ ██▍░░░░░░░░░░░░░░░░░░░░░░░░░░░
  [x]   3.2 GB █▍     ~/Library/Cache….spotify.client cache    1 d │ of 141.3 GB reclaimable
  [ ]   3.1 GB █▎     ~/Developer/webshop/.next       build   5 wk │                                
  [ ]   2.8 GB █▏     ~/Documents/Arc…otos-backup.zip dupe     2 y │ x  review and delete
  [ ]   2.7 GB █▏     ~/Developer/ios-app/Pods        build   3 mo │ u  unmark all
  [ ]   2.4 GB █      ~/Downloads/Fig…rt-final-v3.zip old dl  7 mo │                                
       42.1 GB        481 more                                     │                                
───────────────────────────────────────────────────────────────────┴────────────────────────────────
 ~/Library/Containers/com.docker.docker/Data/vms/0/data/Docker.raw
 14.6 GB   1 file   last used 2 d ago   Large file (Docker disk image, in use by Docker Desktop)
 ↑↓/jk move  space mark  enter open  1-7 tab  x review & delete  / filter  s sort  ? help  q quit
```

### B3. Drill-down (Build artifacts tab, three items marked here, two marked earlier)

```text
 disklet  ~                                              2,304,118 files  286.4 GB  scanned in 5.5s
 1 Everything  2 Large files  3 Caches  4 Build artifacts  5 Old downloads  6 Duplicates  7 Folders
   141.3 GB       61.7 GB     27.4 GB        38.9 GB           19.2 GB         8.6 GB     286.4 GB
────────────────────────────────────────━━━━━━━━━━━━━━━━━───────────────────────────────────────────
       Size        Path                            Tool    Last    │ Marked                 5 items
  [x]  11.8 GB ██████ ~/Developer/ios-app/DerivedData xcode   3 mo │ ──────────────────────────────
  [x]   6.8 GB ███▌   ~/Developer/web…op/node_modules npm     5 wk │  11.8 GB  ios-app/DerivedData
  [x]   6.4 GB ███▎   ~/Developer/rus…ayground/target cargo   2 mo │   7.9 GB  Xcode_15.4.xip
 >[ ]   4.9 GB ██▌    ~/Developer/ml-…periments/.venv venv    8 mo │   6.8 GB  webshop/node_modules
  [ ]   3.1 GB █▋     ~/Developer/webshop/.next       next    5 wk │   6.4 GB  rust-play…und/target
  [ ]   2.7 GB █▍     ~/Developer/ios-app/Pods        pods    3 mo │   3.2 GB  Caches/co…ify.client
  [ ]   1.4 GB ▊      ~/Developer/webshop/dist        npm     5 wk │                                
  [ ]   1.2 GB ▋      ~/Developer/not…te/node_modules npm    11 mo │                                
  [ ]   212 MB ▏      ~/Developer/infra/.terraform    tf      4 mo │                                
  [ ]   148 MB ▏      ~/Developer/scr…ch/node_modules npm     6 mo │                                
  [ ]    61 MB        ~/Developer/notes-site/.astro   astro  11 mo │ Will free              36.1 GB
  [ ]    54 MB        ~/Developer/dot…ld/node_modules npm      3 y │ ███████▋░░░░░░░░░░░░░░░░░░░░░░
  [ ]    38 MB        ~/Developer/ml-…nts/__pycache__ python  8 mo │ of 141.3 GB reclaimable
  [ ]    33 MB        ~/Documents/thesis/build        latex    2 y │                                
  [ ]    29 MB        ~/Developer/infra/.venv         venv    4 mo │ x  review and delete
  [ ]    21 MB        ~/Developer/scratch/target      cargo   6 mo │ u  unmark all
  [ ]     9 MB        ~/Developer/webshop/.turbo      turbo   5 wk │                                
          7 MB        47 more                                      │                                
───────────────────────────────────────────────────────────────────┴────────────────────────────────
 ~/Developer/ml-experiments/.venv
 4.9 GB   31,907 files   last used 8 mo ago   Build artifact   Rebuild with: python -m venv .venv
 ↑↓/jk move  space mark  enter open  1-7 tab  x review & delete  / filter  s sort  ? help  q quit
```

`enter` on a folder row opens it in place: the list shows its contents, a breadcrumb replaces the
column header, and `esc` or `h` goes back. The Folders tab works the same way from the scan root.

### B4. Delete confirmation (full-screen review, dry run on)

```text
 disklet  ~  Review                                                                         DRY RUN
────────────────────────────────────────────────────────────────────────────────────────────────────
  DRY RUN   Nothing will be removed. Disklet will report what it would have done.
────────────────────────────────────────────────────────────────────────────────────────────────────

  Would remove 5 items

           Size   Path                                                 Files   Kind    Last used
 > [x]  11.8 GB   ~/Developer/ios-app/DerivedData                     48,210   build        3 mo
   [x]   7.9 GB   ~/Downloads/Xcode_15.4.xip                               1   old dl      19 mo
   [x]   6.8 GB   ~/Developer/webshop/node_modules                    91,344   build        5 wk
   [x]   6.4 GB   ~/Developer/rust-playground/target                  22,871   build        2 mo
   [x]   3.2 GB   ~/Library/Caches/com.spotify.client                  6,402   cache         1 d
       ────────                                               ──────────────
        36.1 GB   would be freed                                     168,828

  Checked before anything runs
   ok  all 5 items are inside the scan root ~
   ok  none is a protected system path
   ok  no symlinks are followed; links are removed, not their targets

  Method
   (*) Move to Trash          can be put back; space is released when the Trash is emptied
   ( ) Delete permanently     cannot be undone

────────────────────────────────────────────────────────────────────────────────────────────────────
 enter run dry run   space unmark item   tab change method   n turn dry run off   esc back   ? help
```

With dry run off, the banner is gone, the heading reads "Removing 5 items", the total reads "will
be freed", and the confirm key reads `enter move to Trash`. Choosing "Delete permanently" turns
the method line red, adds `!!`, and requires typing `delete`.

### Key bindings

| Key | Action |
|---|---|
| `↑` `↓` / `k` `j` | Move in the list |
| `1`–`7`, `tab` / `shift-tab` | Switch category tab |
| `enter` / `l` | Open a folder row in place |
| `esc` / `h` | Back out of an opened folder |
| `space` | Mark or unmark the row (cursor moves down) |
| `a` | Mark every row in the current tab or filter |
| `x` | Review marked items and delete |
| `b` | Move focus to the Marked pane (then `space` unmarks) |
| `u` | Unmark everything |
| `/` | Filter the list by path |
| `s` | Cycle sort: size, last used, path |
| `o` | Reveal in the system file manager |
| `n` | Turn dry run on or off |
| `?` / `q` | Help / quit |

### Colour

Kind tags are tinted per category (fallback: the tag text itself, `build`, `cache`, `large`,
`old dl`, `dupe`). Marked rows are bold yellow (fallback: `[x]`, and the item also appears in the
Marked pane). The active tab is bold with a heavy underline (fallback: the heavy `━` rule is a
different character from `─`). `ok` in the review is green (fallback: the word). The dry-run
banner is reverse yellow (fallback: the words `DRY RUN`).

### Trade-offs

- **Strength: the shortest path from launch to space freed.** The first screen is already the
  answer, sorted by payoff, across all categories. Mark, mark, mark, review. Full paths, a size
  bar, kind and age all fit on one row because the list owns two thirds of the width.
- **Strength: safety is visible all the time.** The Marked pane shows exactly what is pending and
  the total, so the confirmation holds no surprises. The review is a full screen with room for
  the pre-flight checks.
- **Weakness: weak sense of place.** A flat list does not show how a folder relates to its
  siblings. Exploring the tree is possible in the Folders tab but is one level at a time, with
  no preview of what is inside before opening.
- **Cost: low.** One table, one tab bar, one side list, one full-screen review. All stock
  ratatui widgets except the small size bar. Streaming is simple: one sorted list per tab.
- **At 80×24:** the best fit of the three. The Marked pane collapses to a one-line summary above
  the footer (`b` opens it as an overlay), the size bar column is dropped, tab labels shorten
  (`Build`, `Old dl`, `Dupes`) and tab sizes move into the active tab only. The list keeps a
  40-character path column.

---

## Direction C: Map

The screen is a picture of the disk first and a list second. A proportional bar across the top
shows what the current folder is made of. Below it, the left panel lists the slices you can pick
(reclaimable categories, then subfolders, each with a bar), and the right panel always shows the
biggest items in the picked slice. `enter` on a folder zooms the whole screen into it: the map,
the slices and the list are all recomputed for that folder, so the categories are always scoped
to where you are. It suits people who want to understand proportions before acting, the audience
of DaisyDisk-style tools.

### C1. Scan in progress

```text
 disklet  ~                                 scanning  1,912,440 files  227.0 GB  416k files/s  4.6s
┌─ ~   227.0 GB so far ────────────────────────────────────────────────────────────────────────────┐
│ ██████████████████████████████▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒░░░░░░░░░░░░░█████▓▓▓▓ │
│ ██████████████████████████████▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒░░░░░░░░░░░░░█████▓▓▓▓ │
│ Developer                     Library +                Movies             Downloads              │
│ 32%                           26%                      21%                14%          4%   3%   │
├─ Where the space is ───────────────────────┬─ Biggest in Large files ────────────────────────────┤
│ Reclaimable      103.9 GB+                 │         Size  Name                             Last │
│> Large files      44.1 GB+ ████████████████│ [ ]   9.4 GB  Movies/Screen R…ite-keynote.mov 14 mo │
│  Build artifacts  38.6 GB  ██████████████  │ [ ]   7.9 GB  Downloads/Xcode_15.4.xip        19 mo │
│  Old downloads    19.2 GB  ███████         │ [ ]   5.2 GB  Movies/raw-footage-2024-11.mp4  25 mo │
│  Caches           12.9 GB+ ████▋           │ [ ]   4.4 GB  Downloads/ubunt…sktop-amd64.iso 11 mo │
│  Duplicates       after the scan           │ [ ]   3.9 GB  Movies/wedding-4k-master.mov      3 y │
│                                            │ [ ]   2.4 GB  Downloads/Figma…rt-final-v3.zip  7 mo │
│ Folders          227.0 GB+                 │ [ ]   2.1 GB  Movies/Screen R…demo-take-7.mov  9 mo │
│  Developer        71.8 GB  ████████████████│ [ ]   1.9 GB  Developer/ml-ex…a/train.parquet  8 mo │
│  Library          58.4 GB+ █████████████   │ [ ]   1.6 GB  Music/Logic/album-bounce.wav    16 mo │
│  Movies           48.3 GB  ██████████▊     │ [ ]   1.3 GB  Downloads/andro…udio-2024.1.dmg 13 mo │
│  Downloads        31.6 GB  ███████         │       4.0 GB  14 more so far                        │
│  Documents         9.7 GB+ ██▏             │                                                     │
│  Music             4.1 GB  ▉               │ ─────────────────────────────────────────────────── │
│  Desktop           2.3 GB  ▌               │ Large files: single files over 100 MB.              │
│  14 hidden items   842 MB  ▎               │ 24 found so far, 44.1 GB. Oldest untouched: 3 y.    │
│  Pictures          queued                  │                                                     │
│                                            │ reading ~/Library/Containers/com.docker.docker/…    │
│  + still growing                           │                                                     │
└────────────────────────────────────────────┴─────────────────────────────────────────────────────┘
 Nothing marked. Press space on any row, even while the scan is running.
 ↑↓/jk move  tab panel  enter zoom in  bksp zoom out  space mark  x review & delete  ? help  q quit
```

### C2. Results overview

```text
 disklet  ~                                              2,304,118 files  286.4 GB  scanned in 5.5s
┌─ ~   286.4 GB ───────────────────────────────────────────────────────────────────────────────────┐
│ ████████████████████████████████▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒░░░░░░░░░░░██████▓▓▓▓▒▒▒ │
│ ████████████████████████████████▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒░░░░░░░░░░░██████▓▓▓▓▒▒▒ │
│ Library                         Developer               Movies          Downloads                │
│ 34%                             25%                     17%             11%        7%    4%  3%  │
├─ Where the space is ───────────────────────┬─ Biggest in Large files ────────────────────────────┤
│ Reclaimable      141.3 GB                  │         Size  Name                             Last │
│> Large files      61.7 GB  ████████████████│ [ ]  14.6 GB  Library/Contain…data/Docker.raw   2 d │
│  Build artifacts  38.9 GB  ██████████▏     │ [ ]   9.4 GB  Movies/Screen R…ite-keynote.mov 14 mo │
│  Caches           27.4 GB  ███████▏        │ [ ]   7.9 GB  Downloads/Xcode_15.4.xip        19 mo │
│  Old downloads    19.2 GB  █████           │ [ ]   5.2 GB  Movies/raw-footage-2024-11.mp4  25 mo │
│  Duplicates        8.6 GB  ██▎             │ [ ]   4.4 GB  Downloads/ubunt…sktop-amd64.iso 11 mo │
│                                            │ [ ]   3.9 GB  Movies/wedding-4k-master.mov      3 y │
│ Folders          286.4 GB                  │ [ ]   2.8 GB  Documents/Archi…otos-backup.zip   2 y │
│  Library          96.2 GB  ████████████████│ [ ]   2.4 GB  Downloads/Figma…rt-final-v3.zip  7 mo │
│  Developer        71.8 GB  ████████████    │ [ ]   2.1 GB  Movies/Screen R…demo-take-7.mov  9 mo │
│  Movies           48.3 GB  ████████        │ [ ]   1.9 GB  Developer/ml-ex…a/train.parquet  8 mo │
│  Downloads        31.6 GB  █████▎          │ [ ]   1.6 GB  Music/Logic/album-bounce.wav    16 mo │
│  Documents        18.9 GB  ███▏            │ [ ]   1.3 GB  Downloads/andro…udio-2024.1.dmg 13 mo │
│  Pictures         12.4 GB  ██              │       4.2 GB  26 more                               │
│  Music             4.1 GB  ▋               │ ─────────────────────────────────────────────────── │
│  Desktop           2.3 GB  ▍               │ Large files: single files over 100 MB.              │
│  14 hidden items   842 MB  ▏               │ 38 files, 61.7 GB. Oldest untouched: 3 y.           │
│                                            │ Some also appear under Old downloads and Duplicates.│
│                                            │                                                     │
└────────────────────────────────────────────┴─────────────────────────────────────────────────────┘
 Nothing marked.
 ↑↓/jk move  tab panel  enter zoom in  bksp zoom out  space mark  x review & delete  ? help  q quit
```

### C3. Drill-down (zoomed into ~/Developer, focus in the right panel, items marked)

```text
 disklet  ~                                              2,304,118 files  286.4 GB  scanned in 5.5s
┌─ ~ ▸ Developer   71.8 GB   25% of ~ ─────────────────────────────────────────────────────────────┐
│ █████████████████████████████████▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒░░░░░░░░░░░░███████▓▓▓▓▓▒▒▒▒ │
│ █████████████████████████████████▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒░░░░░░░░░░░░███████▓▓▓▓▓▒▒▒▒ │
│ ios-app                          webshop            ml-experiments  rust-…round infra            │
│ 34%                              20%                17%             12%         7%     5%   4%   │
├─ Where the space is ───────────────────────┬─ Biggest in Build artifacts ────────────────────────┤
│ Reclaimable here  42.6 GB                  │         Size  Name                             Last │
│* Build artifacts  38.9 GB  ████████████████│ [x]  11.8 GB  ios-app/DerivedData              3 mo │
│  Large files       3.2 GB  █▍              │>[x]   6.8 GB  webshop/node_modules             5 wk │
│  Caches            412 MB  ▏               │ [x]   6.4 GB  rust-playground/target           2 mo │
│  Duplicates        288 MB  ▏               │ [ ]   4.9 GB  ml-experiments/.venv             8 mo │
│  Old downloads         none                │ [ ]   3.1 GB  webshop/.next                    5 wk │
│                                            │ [ ]   2.7 GB  ios-app/Pods                     3 mo │
│ Folders           71.8 GB                  │ [ ]   1.4 GB  webshop/dist                     5 wk │
│  ios-app          24.6 GB  ████████████████│ [ ]   1.2 GB  notes-site/node_modules         11 mo │
│  webshop          14.2 GB  █████████▎      │ [ ]   212 MB  infra/.terraform                 4 mo │
│  ml-experiments   11.9 GB  ███████▊        │ [ ]   148 MB  scratch/node_modules             6 mo │
│  rust-playground   8.7 GB  █████▋          │ [ ]    61 MB  notes-site/.astro               11 mo │
│  infra             5.3 GB  ███▌            │ [ ]    54 MB  dotfiles-old/node_modules         3 y │
│  dotfiles-old      3.9 GB  ██▌             │ [ ]    38 MB  ml-experiments/__pycache__       8 mo │
│  notes-site        2.1 GB  █▍              │        54 MB  50 more                               │
│  scratch           1.1 GB  ▊               │ ─────────────────────────────────────────────────── │
│                                            │ ~/Developer/webshop/node_modules                    │
│                                            │ 6.8 GB   91,344 files   last used 5 wk ago          │
│                                            │ Build artifact (npm). Rebuild with: npm install     │
└────────────────────────────────────────────┴─────────────────────────────────────────────────────┘
 Marked 5 items   36.1 GB will be freed                            x review & delete   u unmark all
 ↑↓/jk move  tab panel  enter zoom in  bksp zoom out  space mark  x review & delete  ? help  q quit
```

### C4. Delete confirmation (permanent delete chosen)

```text
 disklet  ~                                              2,304,118 files  286.4 GB  scanned in 5.5s
┌─ ~ ▸ Developer   71.8 GB   25% of ~ ─────────────────────────────────────────────────────────────┐
│ █████████████████████████████████▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒░░░░░░░░░░░░███████▓▓▓▓▓▒▒▒▒ │
│ █████████████████████████████████▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒░░░░░░░░░░░░███████▓▓▓▓▓▒▒▒▒ │
│ ios-app                          webshop            ml-experiments  rust-…round infra            │
│ 34%     ╔═ Delete 5 items permanently ═════════════════════════════════════════════════╗    4%   │
├─ Where  ║                                                                              ║ ────────┤
│ Reclaim ║   11.8 GB   ~/Developer/ios-app/DerivedData                  48,210 files    ║    Last │
│* Build  ║    7.9 GB   ~/Downloads/Xcode_15.4.xip                            1 file     ║    3 mo │
│  Large  ║    6.8 GB   ~/Developer/webshop/node_modules                 91,344 files    ║    5 wk │
│  Caches ║    6.4 GB   ~/Developer/rust-playground/target               22,871 files    ║    2 mo │
│  Duplic ║    3.2 GB   ~/Library/Caches/com.spotify.client               6,402 files    ║    8 mo │
│  Old do ║  ────────                                                                    ║    5 wk │
│         ║   36.1 GB   freed immediately                               168,828 files    ║    3 mo │
│ Folders ║                                                                              ║    5 wk │
│  ios-ap ║  ~ now     ██████████████████████████████████████████████████████  286.4 GB  ║   11 mo │
│  websho ║  ~ after   ███████████████████████████████████████████████▎░░░░░░  250.3 GB  ║    4 mo │
│  ml-exp ║                                                                              ║    6 mo │
│  rust-p ║  Method    ( ) Move to Trash      (*) Delete permanently                     ║   11 mo │
│  infra  ║  !! This cannot be undone. These items will not go to the Trash.             ║     3 y │
│  dotfil ║                                                                              ║    8 mo │
│  notes- ║  Type delete to confirm:  del_                                               ║         │
│  scratc ║                                                                              ║ ─────── │
│         ║  tab switch method     esc cancel     Dry run is off; n turns it on.         ║         │
│         ╚══════════════════════════════════════════════════════════════════════════════╝         │
│                                            │ Build artifact (npm). Rebuild with: npm install     │
└────────────────────────────────────────────┴─────────────────────────────────────────────────────┘
 Marked 5 items   36.1 GB will be freed                            x review & delete   u unmark all
 ↑↓/jk move  tab panel  enter zoom in  bksp zoom out  space mark  x review & delete  ? help  q quit
```

With "Move to Trash" selected, the dialog has a single-line border, no `!!` line and no typing:
`enter` confirms. The before and after bars are shown in both modes.

### Key bindings

| Key | Action |
|---|---|
| `↑` `↓` / `k` `j` | Move in the focused panel |
| `tab` / `←` `→` / `h` `l` | Switch between the slice panel and the list |
| `enter` | Zoom into the folder under the cursor |
| `backspace` / `-` | Zoom out one level |
| `~` | Zoom back to the scan root |
| `space` | Mark or unmark (a whole category slice can be marked from the left panel) |
| `x` | Review marked items and delete |
| `u` | Unmark everything |
| `/` | Filter the list |
| `s` | Cycle sort: size, last used, name |
| `o` | Reveal in the system file manager |
| `n` | Turn dry run on or off |
| `?` / `q` | Help / quit |

### Colour

Map segments cycle through blue, cyan, magenta and green (fallback: four fill patterns `█▓▒░`, a
label under each segment wide enough to hold one, and the same order as the Folders list).
Marked rows bold yellow (fallback: `[x]`). Permanent delete is red (fallback: a double-line
border, the `!!` line and the typed confirmation).

### Trade-offs

- **Strength: proportion at a glance.** The map and bars answer "is this worth my time" before
  any number is read, and the before and after bars in the confirmation make the payoff concrete.
  Categories scoped to the current folder ("what is reclaimable in here") is something neither
  other direction offers.
- **Weakness: the densest screen and the longest path to the first deletion.** Three regions
  compete for attention, focus has to move between panels, and a new user must learn that the
  left panel drives the right one.
- **Weakness: the map is noisy during a scan and coarse always.** Segments resize and reorder as
  totals grow. Segments under about 6 cells get no label, so small folders are only identifiable
  in the list below.
- **Cost: high.** A custom stacked-bar widget with label fitting, per-folder category aggregates
  kept for every directory in the tree (memory and bookkeeping in the scanner), and three panes
  that re-root together.
- **At 80×24:** the weakest fit. The map shrinks to one row with no percentage line, bars in the
  left panel drop to 8 cells, the item detail becomes one line, and the Folders section scrolls
  after five rows. It works, but most of what makes the direction distinctive is squeezed out.

---

## Comparison

| | A. Columns | B. Triage | C. Map |
|---|---|---|---|
| Learnability | Good if you know column browsers, otherwise medium | High: tabs and a checklist | Medium: three linked regions |
| Information density | Medium: three levels, little per row | High per row: path, bar, kind, age | Highest overall, lowest per row |
| Speed for power users | High for navigating trees | Highest for clearing space | Medium: more focus changes |
| Fit at 80×24 | Fair: two columns | Good: list survives intact | Poor: map and bars shrink |
| Implementation cost | Medium | Low | High |

## Recommendation: B, Triage

Disklet is a cleaner, not a file browser, and B is the only direction where cleaning is the main
view instead of a side action. It maps most directly onto the reference: category tabs with
sizes, a largest-first list, review, then Trash. It makes the safety model visible the whole
time, because what is pending and how much it frees is always on screen. It is the cheapest to
build and the one that loses least at 80×24, which leaves more of the budget for scan speed and
deletion safety, the two things the project is judged on.

Its real weakness is tree exploration. Borrow to close that gap:

- **From A:** in the Folders tab only, when the terminal is at least 100 columns wide, swap the
  Marked pane's upper half for a contents preview of the folder under the cursor. That gives the
  "look before you open" benefit of columns without a second navigation model.
- **From C:** the before and after bars in the review screen, and a one-row composition bar at
  the top of the Folders tab. Both are cheap and neither needs per-folder category aggregates.
- **From C:** typed confirmation and a double-line red border for permanent delete.
- **From A:** the ` - ` treatment and legend line for protected paths.

If the owner cares more about exploring than cleaning, A is the better choice. C is the most
striking in a demo GIF but costs the most and fits small terminals worst; its map could be a
later addition to B's Folders tab.

## Open design questions for the owner

1. **Overlapping categories.** A file can be a large file, an old download and a duplicate at
   once. Proposed: each tab shows its own total, the Everything total counts each item once, and
   the screen says so. Accept?
2. **"Freed" wording for Trash.** Moving to the Trash releases no space until the Trash is
   emptied. Proposed: say that plainly and never empty the Trash for the user. Or should Disklet
   offer to empty it?
3. **Friction for permanent delete.** Typed `delete` (proposed), a second keypress, or should
   permanent delete also require a command-line flag before it appears in the app at all?
4. **Dry run.** Command-line flag only, or also switchable in the app with `n` (proposed)? If it
   is switchable, is a one-key toggle too easy to turn off by accident?
5. **Category thresholds.** Proposed defaults: large file means 100 MB or more; old download
   means in the Downloads folder and not modified or opened for 6 months. Configurable in v0.1,
   or fixed?
6. **Duplicates.** Hashing runs after the scan and can take a while. Run it automatically, or
   only when the Duplicates tab is first opened? Disklet should never pre-select which copy to
   remove. Agree?
7. **Marking during a scan.** A folder marked while its size is still growing: proposed rule is
   that the review cannot be confirmed until every marked subtree has finished scanning.
8. **Files in use.** Items such as a running Docker disk image are large but risky. Show a
   warning tag in the row and the review (proposed), or exclude them from the suggestions?
9. **Quit with marked items.** Ask before quitting when the Marked list is not empty, or quit
   silently since nothing was removed (proposed)?
