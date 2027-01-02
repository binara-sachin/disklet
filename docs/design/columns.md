# Columns: revised screens

The TUI direction chosen in [decisions.md](../decisions.md). These screens replace the direction A
mockups in [directions.md](directions.md); the shared rules there still apply. The screens are the
app's own frames, from the demo tree that `scripts/gen-fixture.py` makes. The disks on the Disks page
are made up, and so is the removal in A9.

## Reading the screens

Each block is 100 x 30 cells, except A5 and D3, which are 80 x 24, and D1 and D2, which show the
window in a terminal of 120 x 34. Plain text cannot show the styles, so the line above each block says
where the cursor is.

| Element | Style | Fallback without colour |
|---|---|---|
| Cursor row | Reverse video, up to the size; the size bar and `▸` are not reversed | Reverse video |
| Current view | Grey row: dim and reverse | Reverse video |
| Focused column | Bold title, others dim | Bold |
| Row that can be opened | Cyan `▸`; the name keeps the default colour | `▸` |
| Marked row | Bold yellow, including the size bar | `[x]` |
| Protected row | Dim | ` - ` and the legend line |
| Dry run | Reverse yellow badge, top right of every screen | `DRY RUN` |
| Permanent delete | Red | Double border, `!!`, typed `delete` |
| Checks in the dialog | Green `ok` | `ok` |

## Layout rules

- **Window:** 90% of the terminal, centred, with a heavy border. It never goes below 100 x 30 while
  the terminal has that much, and it fills a smaller terminal. The least is 80 x 24.
- **Title:** in the top border: the two pages with the current one in brackets, then the folder, the
  file count, the size and the age of the scan. What does not fit goes, from the left.
- **Columns at 100 wide:** View 27 cells, current level 36, preview 33, with one-cell borders.
- **Columns at 80 wide:** current level 41, preview 36. The views move to the line under the title.
- **View column:** number, name and size, one view per row. No gaps, bars, counts or hints, apart
  from the number of marked items and the two notes while the scan runs.
- **Size bar:** 3 cells, half a row high, in 6 steps, scaled to the largest row in the column. No bar
  when it would round to nothing.
- **Sizes:** at most 7 characters. From 100 GB up the decimal is dropped, as in `143 GB`.
- **Disk usage:** on the Disks page only. The bar uses neither yellow nor red, which mean marked and
  permanent delete, and each part ends in a thin gap, so that it can be read without colour.
- **Names:** shorten the project part and keep the leaf whole, as in `websh…/node_modules`.
- **Growing sizes:** `+` sits in its own cell after the size, so sizes stay aligned.
- **Marked view:** always listed as view 7. It shows `none` when nothing is marked.

## Screens

### A1. Scan in progress

Cursor on `Library`, middle column focused, view 1 active.

```text
┏━ disklet ━ [Clean up]  Disks  ━━━━━━━━━━━━━━━━ ~  541 files  341 MB  scanning  2k files/s  0.3s ━┓
┃ ~ ▸ Library                                      reading ~/Developer/webshop/node_modules/pkg-22 ┃
┠─ View ────────────────────┬─ ~ ────────────────────────────────┬─ Library ───────────────────────┨
┃ 1 Folders          341 MB+│[ ] Developer            173 MB+▄▄▄▸│ [ ] Caches               50 MB ▸┃
┃ 2 Large files         0 B+│ -  Library               54 MB ▄  ▸│  -  Applicati… Support    4 MB ▸┃
┃ 3 Caches              0 B+│ -  Downloads             50 MB ▄  ▸│  -  Preferences           4 kB ▸┃
┃ 4 Build artifacts  160 MB+│ -  Movies                38 MB ▖  ▸│                                 ┃
┃ 5 Old downloads       0 B+│ -  Documents             18 MB ▖  ▸│                                 ┃
┃ 6 Duplicates           -- │ -  Music                  8 MB    ▸│                                 ┃
┃ 7 Marked             none │ -  Desktop                4 kB    ▸│                                 ┃
┃                           │[ ] .disklet-…o-fixture     0 B     │                                 ┃
┃   + still growing         │ -  Pictures             queued    ▸│                                 ┃
┃  -- waits for the scan    │                                    │                                 ┃
┃                           │                                    │                                 ┃
┃                           │                                    │                                 ┃
┃                           │                                    │                                 ┃
┃                           │                                    │                                 ┃
┃                           │                                    │                                 ┃
┃                           │                                    │                                 ┃
┃                           │                                    │ ─────────────────────────────── ┃
┃                           │                                    │ ~/Library                       ┃
┃                           │                                    │ 52 files  last used today       ┃
┃                           │                                    │ Protected: a standard folder in ┃
┃                           │                                    │ your home. Open it to mark      ┃
┃                           │                                    │ items inside.                   ┃
┃                           │                                    │                                 ┃
┠───────────────────────────┴────────────────────────────────────┴─────────────────────────────────┨
┃ Nothing marked. Press space on any row, even while the scan is running.                          ┃
┃ ↑↓ move  ←→ out/in  space mark  x review  / filter  s sort  r rescan  d disks  ? help  q quit    ┃
┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛
```

### A2. Results overview

Cursor on `Developer`, middle column focused, view 1 active.

```text
┏━ disklet ━ [Clean up]  Disks  ━━━━━━━━━━━━━━━━━━━━━━━━ ~  1,403 files  408 MB  scanned just now ━┓
┃ ~ ▸ Developer                                                                     sorted by size ┃
┠─ View ────────────────────┬─ ~ ────────────────────────────────┬─ Developer ─────────────────────┨
┃ 1 Folders          408 MB │[ ] Developer            217 MB ▄▄▄▸│ [ ] webshop              88 MB ▸┃
┃ 2 Large files      121 MB │ -  Library               54 MB ▖  ▸│ [ ] rust-playground      54 MB ▸┃
┃ 3 Caches            50 MB │ -  Downloads             50 MB ▖  ▸│ [ ] ios-app              45 MB ▸┃
┃ 4 Build artifacts  204 MB │ -  Movies                38 MB ▖  ▸│ [ ] ml-experiments       26 MB ▸┃
┃ 5 Old downloads     50 MB │ -  Pictures              23 MB ▖  ▸│ [ ] notes-site            3 MB ▸┃
┃ 6 Duplicates      press 6 │ -  Documents             18 MB    ▸│ [ ] scratch               2 MB ▸┃
┃ 7 Marked             none │ -  Music                  8 MB    ▸│                                 ┃
┃                           │ -  Desktop                4 kB    ▸│                                 ┃
┃                           │[ ] .disklet-…o-fixture     0 B     │                                 ┃
┃                           │                                    │                                 ┃
┃                           │                                    │                                 ┃
┃                           │                                    │                                 ┃
┃                           │                                    │                                 ┃
┃                           │                                    │                                 ┃
┃                           │                                    │                                 ┃
┃                           │                                    │                                 ┃
┃                           │                                    │                                 ┃
┃                           │                                    │                                 ┃
┃                           │                                    │                                 ┃
┃                           │                                    │ ─────────────────────────────── ┃
┃                           │                                    │ ~/Developer                     ┃
┃                           │                                    │ 1,324 files  last used today    ┃
┃                           │                                    │                                 ┃
┠───────────────────────────┴────────────────────────────────────┴─────────────────────────────────┨
┃ Nothing marked. Press space on a row to mark it. Nothing is removed before you review the list.  ┃
┃ ↑↓ move  ←→ out/in  space mark  x review  / filter  s sort  r rescan  d disks  ? help  q quit    ┃
┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛
```

### A3. Drill-down with items marked

Cursor on `ml-experiments/.venv`, middle column focused, view 4 active. Marking a row moves the cursor
to the next one. The contents of a marked folder show as marked too, as in A8: `[x]` in yellow, but
not bold.

```text
┏━ disklet ━ [Clean up]  Disks  ━━━━━━━━━━━━━━━━━━━━━━━━ ~  1,403 files  408 MB  scanned just now ━┓
┃ Build artifacts ▸ ml-experiments/.venv                                   9 items  sorted by size ┃
┠─ View ────────────────────┬─ Build artifacts ──────────────────┬─ .venv ─────────────────────────┨
┃ 1 Folders          408 MB │[x] websh…/node_modules   64 MB ▄▄▄▸│ [ ] lib                  15 MB ▸┃
┃ 2 Large files      121 MB │[x] rust-playgr…/target   54 MB ▄▄▖▸│                                 ┃
┃ 3 Caches            50 MB │[ ] ios-app/DerivedData   37 MB ▄▄ ▸│                                 ┃
┃ 4 Build artifacts  204 MB │[x] webshop/.next         18 MB ▄  ▸│                                 ┃
┃ 5 Old downloads     50 MB │[ ] ml-experimen…/.venv   15 MB ▖  ▸│                                 ┃
┃ 6 Duplicates      press 6 │[ ] ios-app/Pods           8 MB ▖  ▸│                                 ┃
┃ 7 Marked  3        136 MB │[ ] webshop/dist           6 MB ▖  ▸│                                 ┃
┃                           │[ ] notes…/node_modules    3 MB    ▸│                                 ┃
┃                           │[ ] ml-exp…/__pycache__  164 kB    ▸│                                 ┃
┃                           │                                    │                                 ┃
┃                           │                                    │                                 ┃
┃                           │                                    │                                 ┃
┃                           │                                    │                                 ┃
┃                           │                                    │                                 ┃
┃                           │                                    │                                 ┃
┃                           │                                    │                                 ┃
┃                           │                                    │                                 ┃
┃                           │                                    │ ─────────────────────────────── ┃
┃                           │                                    │ ~/Developer/ml-…periments/.venv ┃
┃                           │                                    │ 80 files  last used today       ┃
┃                           │                                    │ Build artifact (venv)           ┃
┃                           │                                    │ Rebuild with: p…n -m venv .venv ┃
┃                           │                                    │                                 ┃
┠───────────────────────────┴────────────────────────────────────┴─────────────────────────────────┨
┃ Marked 3 items   136 MB will be freed                           x review & delete   u unmark all ┃
┃ ↑↓ move  ←→ out/in  space mark  x review  / filter  s sort  r rescan  d disks  ? help  q quit    ┃
┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛
```

### A8. Marked view

Cursor on `webshop/node_modules`, middle column focused, view 7 active.

```text
┏━ disklet ━ [Clean up]  Disks  ━━━━━━━━━━━━━━━━━━━━━━━━ ~  1,403 files  408 MB  scanned just now ━┓
┃ Marked ▸ webshop/node_modules                                            3 items  sorted by size ┃
┠─ View ────────────────────┬─ Marked ───────────────────────────┬─ node_modules ──────────────────┨
┃ 1 Folders          408 MB │[x] websh…/node_modules   64 MB ▄▄▄▸│ [x] .pnpm                12 MB ▸┃
┃ 2 Large files      121 MB │[x] rust-playgr…/target   54 MB ▄▄▖▸│ [x] pkg-15                1 MB ▸┃
┃ 3 Caches            50 MB │[x] webshop/.next         18 MB ▄  ▸│ [x] pkg-33                1 MB ▸┃
┃ 4 Build artifacts  204 MB │                                    │ [x] pkg-21                1 MB ▸┃
┃ 5 Old downloads     50 MB │    space unmarks a row             │ [x] pkg-05                1 MB ▸┃
┃ 6 Duplicates      press 6 │    u unmarks everything            │ [x] pkg-36                1 MB ▸┃
┃ 7 Marked  3        136 MB │    x opens the review              │ [x] pkg-00                1 MB ▸┃
┃                           │                                    │ [x] pkg-01                1 MB ▸┃
┃                           │                                    │ [x] pkg-22                1 MB ▸┃
┃                           │                                    │ [x] pkg-35                1 MB ▸┃
┃                           │                                    │ [x] pkg-25                1 MB ▸┃
┃                           │                                    │ [x] pkg-38                1 MB ▸┃
┃                           │                                    │ [x] pkg-06                1 MB ▸┃
┃                           │                                    │ [x] pkg-07                1 MB ▸┃
┃                           │                                    │ [x] pkg-03                1 MB ▸┃
┃                           │                                    │ [x] pkg-37                1 MB ▸┃
┃                           │                                    │     25 more              31 MB  ┃
┃                           │                                    │ ─────────────────────────────── ┃
┃                           │                                    │ ~/Developer/web…op/node_modules ┃
┃                           │                                    │ 1,001 files  last used today    ┃
┃                           │                                    │ Build artifact (npm)            ┃
┃                           │                                    │ Rebuild with: npm install       ┃
┃                           │                                    │                                 ┃
┠───────────────────────────┴────────────────────────────────────┴─────────────────────────────────┨
┃ Marked 3 items   136 MB will be freed                           x review & delete   u unmark all ┃
┃ ↑↓ move  ←→ out/in  space mark  x review  / filter  s sort  r rescan  d disks  ? help  q quit    ┃
┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛
```

### A4. Delete confirmation: Move to Trash

The screen behind the dialog is dim. The footer shows the dialog's keys.

```text
┏━ disklet ━ [Clean up]  Disks  ━━━━━━━━━━━━━━━━━━━━━━━━ ~  1,403 files  408 MB  scanned just now ━┓
┃ Build artifacts ▸ ml-experiments/.venv                                   9 items  sorted by size ┃
┠─ View ────────────────────┬─ Build artifacts ──────────────────┬─ .venv ─────────────────────────┨
┃ 1 Folders          408 MB │[x] websh…/node_modules   64 MB ▄▄▄▸│ [ ] lib                  15 MB ▸┃
┃ 2 Large files      121 MB │[x] rust-playgr…/target   54 MB ▄▄▖▸│                                 ┃
┃ 3 Caches            50 MB │[ ] ios-app/DerivedData   37 MB ▄▄ ▸│                                 ┃
┃ 4 Build  ┌─ Move 3 items to Trash ────────────────────────────────────────────────────┐          ┃
┃ 5 Old do │                                                                            │          ┃
┃ 6 Duplic │     64 MB   ~/Developer/webshop/node_modules                  1,001 files  │          ┃
┃ 7 Marked │     54 MB   ~/Developer/rust-playground/target                   90 files  │          ┃
┃          │     18 MB   ~/Developer/webshop/.next                             1 file   │          ┃
┃          │  ────────                                                   ─────────────  │          ┃
┃          │    136 MB   will be freed                                     1,092 files  │          ┃
┃          │                                                                            │          ┃
┃          │  Items go to the Trash and can be recovered from there.                    │          ┃
┃          │  The space is released when the Trash is emptied.                          │          ┃
┃          │                                                                            │          ┃
┃          │  ok all inside ~     ok none protected     ok symlinks not followed        │          ┃
┃          │                                                                            │          ┃
┃          │   enter   Move to Trash       D  Delete permanently…       esc  Cancel     │          ┃
┃          │  Dry run is off. Press n to turn it on.                                    │ ──────── ┃
┃          │                                                                            │ ts/.venv ┃
┃          └────────────────────────────────────────────────────────────────────────────┘ ay       ┃
┃                           │                                    │ Build artifact (venv)           ┃
┃                           │                                    │ Rebuild with: p…n -m venv .venv ┃
┃                           │                                    │                                 ┃
┠───────────────────────────┴────────────────────────────────────┴─────────────────────────────────┨
┃ Marked 3 items   136 MB will be freed                           x review & delete   u unmark all ┃
┃ enter move to Trash   D delete permanently…   n dry run on   esc cancel                          ┃
┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛
```

### A6a. Delete confirmation: dry run on

Both `DRY RUN` badges are reverse yellow.

```text
┏━ disklet ━ [Clean up]  Disks  ━━━━━━━━━━━━━ ~  1,403 files  408 MB  scanned just now ━━ DRY RUN ━┓
┃ Build artifacts ▸ ml-experiments/.venv                                   9 items  sorted by size ┃
┠─ View ────────────────────┬─ Build artifacts ──────────────────┬─ .venv ─────────────────────────┨
┃ 1 Folders          408 MB │[x] websh…/node_modules   64 MB ▄▄▄▸│ [ ] lib                  15 MB ▸┃
┃ 2 Large files      121 MB │[x] rust-playgr…/target   54 MB ▄▄▖▸│                                 ┃
┃ 3 Caches ┌─ Would remove 3 items (Move to Trash) ─────────────────────────────────────┐          ┃
┃ 4 Build  │                                                                            │          ┃
┃ 5 Old do │   DRY RUN   Nothing will be removed. You get a report instead.             │          ┃
┃ 6 Duplic │                                                                            │          ┃
┃ 7 Marked │     64 MB   ~/Developer/webshop/node_modules                  1,001 files  │          ┃
┃          │     54 MB   ~/Developer/rust-playground/target                   90 files  │          ┃
┃          │     18 MB   ~/Developer/webshop/.next                             1 file   │          ┃
┃          │  ────────                                                   ─────────────  │          ┃
┃          │    136 MB   would be freed                                    1,092 files  │          ┃
┃          │                                                                            │          ┃
┃          │  In a real run these items would go to the Trash. The space is             │          ┃
┃          │  released when the Trash is emptied.                                       │          ┃
┃          │                                                                            │          ┃
┃          │  ok all inside ~     ok none protected     ok symlinks not followed        │          ┃
┃          │                                                                            │          ┃
┃          │   enter   Run dry run         D  Delete permanently…       esc  Cancel     │ ──────── ┃
┃          │  Dry run is on. Press n to turn it off.                                    │ ts/.venv ┃
┃          │                                                                            │ ay       ┃
┃          └────────────────────────────────────────────────────────────────────────────┘          ┃
┃                           │                                    │ Rebuild with: p…n -m venv .venv ┃
┃                           │                                    │                                 ┃
┠───────────────────────────┴────────────────────────────────────┴─────────────────────────────────┨
┃ Marked 3 items   136 MB would be freed                          x review & delete   u unmark all ┃
┃ enter run dry run   D delete permanently…   n dry run off   esc cancel                           ┃
┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛
```

### A6b. Delete confirmation: permanent delete

The border, the title, the `!!` line and the typed word are red. Only the word, `enter` and `esc` work here.

```text
┏━ disklet ━ [Clean up]  Disks  ━━━━━━━━━━━━━━━━━━━━━━━━ ~  1,403 files  408 MB  scanned just now ━┓
┃ Build artifacts ▸ ml-experiments/.venv                                   9 items  sorted by size ┃
┠─ View ────────────────────┬─ Build artifacts ──────────────────┬─ .venv ─────────────────────────┨
┃ 1 Folders          408 MB │[x] websh…/node_modules   64 MB ▄▄▄▸│ [ ] lib                  15 MB ▸┃
┃ 2 Large files      121 MB │[x] rust-playgr…/target   54 MB ▄▄▖▸│                                 ┃
┃ 3 Caches ╔═ Delete 3 items permanently ═══════════════════════════════════════════════╗          ┃
┃ 4 Build  ║                                                                            ║          ┃
┃ 5 Old do ║     64 MB   ~/Developer/webshop/node_modules                  1,001 files  ║          ┃
┃ 6 Duplic ║     54 MB   ~/Developer/rust-playground/target                   90 files  ║          ┃
┃ 7 Marked ║     18 MB   ~/Developer/webshop/.next                             1 file   ║          ┃
┃          ║  ────────                                                   ─────────────  ║          ┃
┃          ║    136 MB   freed immediately                                 1,092 files  ║          ┃
┃          ║                                                                            ║          ┃
┃          ║   !!   This cannot be undone. These items will not go to the Trash.        ║          ┃
┃          ║                                                                            ║          ┃
┃          ║  ok all inside ~     ok none protected     ok symlinks not followed        ║          ┃
┃          ║                                                                            ║          ┃
┃          ║  Type delete to confirm:  del_                                             ║          ┃
┃          ║  enter works once the word is complete. All other keys are off.            ║          ┃
┃          ║                                                                            ║          ┃
┃          ║  esc cancel     Dry run is off.                                            ║ ──────── ┃
┃          ║                                                                            ║ ts/.venv ┃
┃          ╚════════════════════════════════════════════════════════════════════════════╝ ay       ┃
┃                           │                                    │ Build artifact (venv)           ┃
┃                           │                                    │ Rebuild with: p…n -m venv .venv ┃
┃                           │                                    │                                 ┃
┠───────────────────────────┴────────────────────────────────────┴─────────────────────────────────┨
┃ Marked 3 items   136 MB will be freed                           x review & delete   u unmark all ┃
┃ type delete to confirm   esc cancel                                                              ┃
┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛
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

Cursor on `ml-experiments/.venv`. The current view is in brackets.

```text
┏━ disklet ━ [Clean up]  Disks  ━━━━ ~  1,403 files  408 MB  scanned just now ━┓
┃ 1 Folders  2 Large  3 Caches  [4 Build 204 MB]  5 Old  6 Dupes  7 Marked 3   ┃
┠─ Build artifacts ───────────────────────┬─ .venv ────────────────────────────┨
┃[x] webshop/node_modules       64 MB ▄▄▄▸│ [ ] lib                     15 MB ▸┃
┃[x] rust-playground/target     54 MB ▄▄▖▸│                                    ┃
┃[ ] ios-app/DerivedData        37 MB ▄▄ ▸│                                    ┃
┃[x] webshop/.next              18 MB ▄  ▸│                                    ┃
┃[ ] ml-experiments/.venv       15 MB ▖  ▸│                                    ┃
┃[ ] ios-app/Pods                8 MB ▖  ▸│                                    ┃
┃[ ] webshop/dist                6 MB ▖  ▸│                                    ┃
┃[ ] notes-site/node_modules     3 MB    ▸│                                    ┃
┃[ ] ml-experime…/__pycache__  164 kB    ▸│                                    ┃
┃                                         │                                    ┃
┃                                         │                                    ┃
┃                                         │ ────────────────────────────────── ┃
┃                                         │ ~/Developer/ml-experiments/.venv   ┃
┃                                         │ 80 files  last used today          ┃
┃                                         │ Build artifact (venv)              ┃
┃                                         │ Rebuild with: python -m venv .venv ┃
┃                                         │                                    ┃
┠─────────────────────────────────────────┴────────────────────────────────────┨
┃ Marked 3 items   136 MB will be freed       x review & delete   u unmark all ┃
┃ ↑↓ move  ←→ out/in  space mark  x review  r rescan  d disks  ? help  q quit  ┃
┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛
```

### A7. Help

Opened with `?` over the overview, which is dim behind it.

```text
┏━ disklet ━ [Clean up]  Disks  ━━━━━━━━━━━━━━━━━━━━━━━━ ~  1,403 files  408 MB  scanned just now ━┓
┃ ~ ▸ Developer                                                                     sorted by size ┃
┠─ Help ───────────────────────────────────────────────────────────────────────────────────────────┨
┃                                                                                                  ┃
┃  Move                                              View                                          ┃
┃  ↑ ↓   k j      Move in the column                 /           Filter by name or folder          ┃
┃  PgUp/PgDn      Move a page                        s           Sort by size, name or age         ┃
┃  → l enter      Open the row                       o           Reveal in file manager            ┃
┃  ← h            Back to the parent                 r  R        Rescan everything / this folder   ┃
┃  Home/End       First / last row (g G)             d           Disks page, and back              ┃
┃  1-7            Go to a view                                                                     ┃
┃  tab            Next view                          On screen                                     ┃
┃                                                    [x]         Marked                            ┃
┃  Mark and remove                                   -           Protected or unknown contents:    ┃
┃  space          Mark or unmark the row                         can't be marked                   ┃
┃  x              Review and delete                  ▸           Can be opened                     ┃
┃  u              Unmark everything                  +           Still growing                     ┃
┃  n              Dry run on or off                   DRY RUN    Nothing will be removed           ┃
┃                                                                                                  ┃
┃  In the review                                     Disklet                                       ┃
┃  enter          Confirm: move to Trash             ?           Close this help                   ┃
┃  D              Choose permanent delete            q           Quit, nothing is removed          ┃
┃  delete         Type to delete permanently                                                       ┃
┃  esc            Cancel, nothing is removed                                                       ┃
┃                                                                                                  ┃
┃                                                                                                  ┃
┃                                                                                                  ┃
┠──────────────────────────────────────────────────────────────────────────────────────────────────┨
┃ ? close help   esc close help   q quit                                                           ┃
┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛
```

### D1. Disks page

Cursor on `Macintosh HD`, the disk with the scanned folder, which always comes first. Its bar names the
four largest folders of the scan in blue, magenta, cyan and green, then the rest of the scanned folder
in the default colour, then used space outside it, dim. Free space is `░`.

```text
┏━ disklet ━  Clean up  [Disks] ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ ~  1,403 files  408 MB  scanned just now ━┓
┃                                                                                                          ┃
┃ Macintosh HD                                                                          412 of 494 GB used ┃
┃                                                                                                          ┃
┃ ██████████████████████████████████████████████████████████████████████████████████████▉░░░░░░░░░░░░░░░░░ ┃
┃ ██████████████████████████████████████████████████████████████████████████████████████▉░░░░░░░░░░░░░░░░░ ┃
┃                                                                                                          ┃
┃ ▄ Developer     217 MB    ▄ Library        54 MB    ▄ Downloads      50 MB    ▄ Movies         38 MB     ┃
┃ ▄ Other in ~     49 MB    ▄ Outside ~     412 GB    ░ Free         82.3 GB                               ┃
┃                                                                                                          ┃
┃                                                                                                          ┃
┠─ All disks ──────────────────────────────────────────────────────────────────────────────────────────────┨
┃ Disk             Filesystem          Size      Used      Free   Use%               Mounted on            ┃
┃ Macintosh HD     /dev/disk3s5      494 GB    412 GB   82.3 GB    83%   ▄▄▄▄▄▄▄▄▖   /                     ┃
┃ Backup SSD       /dev/disk5s1      1.0 TB    731 GB    269 GB    73%   ▄▄▄▄▄▄▄▖    /Volumes/Backup SSD   ┃
┃ Media            //nas/media       4.0 TB    3.7 TB    312 GB    92%   ▄▄▄▄▄▄▄▄▄   /Volumes/Media        ┃
┃ USB STICK        /dev/disk6s1     31.0 GB    4.2 GB   26.8 GB    14%   ▄▖          /Volumes/USB STICK    ┃
┃                                                                                                          ┃
┃                                                                                                          ┃
┃                                                                                                          ┃
┃                                                                                                          ┃
┃                                                                                                          ┃
┃                                                                                                          ┃
┃                                                                                                          ┃
┃                                                                                                          ┃
┃                                                                                                          ┃
┃                                                                                                          ┃
┃                                                                                                          ┃
┠──────────────────────────────────────────────────────────────────────────────────────────────────────────┨
┃ System volumes sharing a disk's space are left out.                                        read just now ┃
┃ ↑↓ move  r read again  d back to clean up  ? help  q quit                                                ┃
┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛
```

- **Used:** everything in use on the disk, including system volumes that share its space.
- **Order:** the scanned disk, then the others by folder. A filesystem mounted twice is listed once.
- **A disk that does not answer** within 2 seconds is listed with `--` for its sizes.
- **More disks than rows:** the list follows the cursor, and its title says `All disks, 1 to 8 of 16`.

### D2. A disk that was not scanned

Cursor on `Media`.

```text
┏━ disklet ━  Clean up  [Disks] ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ ~  1,403 files  408 MB  scanned just now ━┓
┃                                                                                                          ┃
┃ Media                                                                                 3.7 of 4.0 TB used ┃
┃                                                                                                          ┃
┃ ███████████████████████████████████████████████████████████████████████████████████████████████▉░░░░░░░░ ┃
┃ ███████████████████████████████████████████████████████████████████████████████████████████████▉░░░░░░░░ ┃
┃                                                                                                          ┃
┃ ▄ Used          3.7 TB    ░ Free          312 GB                                                         ┃
┃                                                                                                          ┃
┃ Not scanned. To see what fills it, run: disklet /Volumes/Media                                           ┃
┃                                                                                                          ┃
┠─ All disks ──────────────────────────────────────────────────────────────────────────────────────────────┨
┃ Disk             Filesystem          Size      Used      Free   Use%               Mounted on            ┃
┃ Macintosh HD     /dev/disk3s5      494 GB    412 GB   82.3 GB    83%   ▄▄▄▄▄▄▄▄▖   /                     ┃
┃ Backup SSD       /dev/disk5s1      1.0 TB    731 GB    269 GB    73%   ▄▄▄▄▄▄▄▖    /Volumes/Backup SSD   ┃
┃ Media            //nas/media       4.0 TB    3.7 TB    312 GB    92%   ▄▄▄▄▄▄▄▄▄   /Volumes/Media        ┃
┃ USB STICK        /dev/disk6s1     31.0 GB    4.2 GB   26.8 GB    14%   ▄▖          /Volumes/USB STICK    ┃
┃                                                                                                          ┃
┃                                                                                                          ┃
┃                                                                                                          ┃
┃                                                                                                          ┃
┃                                                                                                          ┃
┃                                                                                                          ┃
┃                                                                                                          ┃
┃                                                                                                          ┃
┃                                                                                                          ┃
┃                                                                                                          ┃
┃                                                                                                          ┃
┠──────────────────────────────────────────────────────────────────────────────────────────────────────────┨
┃ System volumes sharing a disk's space are left out.                                        read just now ┃
┃ ↑↓ move  r read again  d back to clean up  ? help  q quit                                                ┃
┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛
```

### D3. Disks page at 80 x 24

The filesystem column and the small bars are left out.

```text
┏━ disklet ━  Clean up  [Disks] ━━━━ ~  1,403 files  408 MB  scanned just now ━┓
┃                                                                              ┃
┃ Macintosh HD                                              412 of 494 GB used ┃
┃                                                                              ┃
┃ ██████████████████████████████████████████████████████████████▉░░░░░░░░░░░░░ ┃
┃ ██████████████████████████████████████████████████████████████▉░░░░░░░░░░░░░ ┃
┃                                                                              ┃
┃ ▄ Developer    217 MB    ▄ Library       54 MB    ▄ Downloads     50 MB      ┃
┃ ▄ Movies        38 MB    ▄ Other in ~    49 MB    ▄ Outside ~    412 GB      ┃
┃ ░ Free        82.3 GB                                                        ┃
┠─ All disks ──────────────────────────────────────────────────────────────────┨
┃ Disk                 Size      Used      Free   Use%   Mounted on            ┃
┃ Macintosh HD       494 GB    412 GB   82.3 GB    83%   /                     ┃
┃ Backup SSD         1.0 TB    731 GB    269 GB    73%   /Volumes/Backup SSD   ┃
┃ Media              4.0 TB    3.7 TB    312 GB    92%   /Volumes/Media        ┃
┃ USB STICK         31.0 GB    4.2 GB   26.8 GB    14%   /Volumes/USB STICK    ┃
┃                                                                              ┃
┃                                                                              ┃
┃                                                                              ┃
┃                                                                              ┃
┠──────────────────────────────────────────────────────────────────────────────┨
┃ System volumes sharing a disk's space are left out.            read just now ┃
┃ ↑↓ move  r read again  d back to clean up  ? help  q quit                    ┃
┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛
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
| `r` | Rescan everything and keep the marks, except those on duplicates |
| `R` | Rescan the folder under the cursor and drop the marks inside it |
| `d` | Go to the Disks page |
| `?` / `q` | Help / quit |

On the Disks page:

| Key | Action |
|---|---|
| `↑` `↓` / `k` `j` | Choose a disk |
| `r` | Read the disks again |
| `d` / `esc` | Back to Clean up |
| `?` / `q` | Help / quit |

In the confirmation dialog:

| Key | Action |
|---|---|
| `enter` | Move to Trash, or run the dry run |
| `D` | Choose permanent delete |
| `n` | Turn dry run on or off, except while typing `delete` |
| `esc` | Cancel; nothing is removed |
