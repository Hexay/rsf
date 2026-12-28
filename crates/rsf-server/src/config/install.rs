//! Facepunch's own server folders: their databases and cfg files are never ours to write.

use std::path::{Path, PathBuf};

/// `path` lies in a Facepunch server's folder; logged, as `what` then isn't kept.
pub fn refuses(path: &Path, what: &str) -> bool {
    let inside = std::path::absolute(path).is_ok_and(|p| p.ancestors().any(|dir| dir.join("RustDedicated_Data").is_dir()));
    if inside {
        tracing::error!("{what} not written: {} lies in a game install", path.display());
    }
    inside
}

/// A database's file: `None` (memory) inside a game install.
pub fn outside(path: Option<PathBuf>, what: &str) -> Option<PathBuf> {
    path.filter(|p| !refuses(p, what))
}
