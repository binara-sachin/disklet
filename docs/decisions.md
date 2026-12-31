# Decisions

Notable decisions made during development, newest last.

## Language and stack: Rust

Chosen for scan speed, fearless parallelism and single static binary distribution. The TUI will use ratatui with crossterm, which is cross-platform including Windows.

## Licence: MIT (provisional)

MIT is the simplest permissive licence. It is to be confirmed with the project owner.

## CI builds on Windows too

Windows is not a supported target yet. Building and testing there keeps us from writing code that rules it out.
