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
