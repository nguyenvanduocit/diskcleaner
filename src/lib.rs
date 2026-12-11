//! Disk cleaner core: what can be reclaimed, how much, and how to remove it safely.
//!
//! Prior art studied (GitHub): ClearDisk and spark-clean (developer caches in a menu bar app), kondo and npkill
//! (project build artifacts), dua-cli and SquirrelDisk (parallel size scans), mac-cleaner-cli (a safe-by-default
//! category list). The shape taken: a fixed catalog of known caches, plus a scan for rebuildable project
//! directories, every item shown with its size before anything is removed, and removal limited to the user's home.

pub mod access;
pub mod artifacts;
pub mod catalog;
pub mod claude;
pub mod clean;
pub mod command;
pub mod docker;
pub mod format;
mod explore;
mod inventory;
pub mod scan;
pub mod ui;
mod platform;

use std::path::PathBuf;

/// How much looking is needed before an item is removed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Risk {
    /// The owner rebuilds it on demand and nothing is lost but time.
    Safe,
    /// Removal can lose something the user may want: look first.
    Review,
}

/// One thing that can be reclaimed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// Stable across scans: the path.
    pub id: String,
    pub group: &'static str,
    pub name: String,
    pub path: PathBuf,
    /// Bytes on disk.
    pub size: u64,
    pub risk: Risk,
    pub removal: Removal,
}

/// How an item is removed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Removal {
    /// What is inside the directory (`~/Library/Caches`); the directory stays.
    Contents,
    /// The file or directory itself.
    Whole,
    ReviewedFile { len: u64, modified: std::time::SystemTime, keep: Option<PathBuf> },
    /// `docker rmi`, by image id.
    DockerImage(String),
    /// `docker builder prune`.
    DockerCache,
}
