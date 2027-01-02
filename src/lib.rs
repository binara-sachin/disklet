//! Disklet: a fast terminal disk-space cleaner.
//!
//! The crate is split so that everything except terminal I/O can be tested
//! without a terminal:
//!
//! - [`scan`] walks the filesystem in parallel and streams batches.
//! - [`model`] is the in-memory tree those batches are applied to.
//! - [`classify`] decides which entries are reclaimable and why.
//! - [`dupes`] finds duplicate files on demand.
//! - [`disks`] lists the mounted disks.
//! - [`safety`] and [`delete`] decide what may be removed and remove it.
//! - [`app`] is the UI state machine and [`ui`] renders it.

pub mod app;
pub mod classify;
pub mod cli;
pub mod delete;
pub mod disks;
pub mod dupes;
pub mod fmt;
pub mod model;
pub mod safety;
pub mod scan;
pub mod ui;
