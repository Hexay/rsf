//! Clip binding paths -> transforms under an Animator. Rule and evidence: docs/client/ANIMATION.md
//! "Binding rule".

use super::crc32;
use std::collections::{HashMap, HashSet};

/// Transforms by CRC32 of their path relative to the avatar root.
pub struct PathIndex<T> {
    exact: HashMap<u32, T>,
    /// The avatar root's path relative to the Animator ("" = the Animator itself).
    pub root: String,
}

impl<T: Copy> PathIndex<T> {
    /// `paths` are relative to the Animator ("" = its own transform); `skeleton` is the
    /// avatar's `m_AvatarSkeleton` ids (empty without an avatar: the root is the Animator).
    pub fn new(paths: impl IntoIterator<Item = (String, T)>, skeleton: &[u32]) -> Self {
        let paths: Vec<(String, T)> = paths.into_iter().collect();
        let root = avatar_root(paths.iter().map(|(p, _)| p.as_str()), skeleton).to_string();
        let exact = paths
            .iter()
            .filter_map(|(p, v)| Some((crc32(relative(&root, p)?), *v)))
            .collect();
        Self { exact, root }
    }

    pub fn get(&self, hash: u32) -> Option<T> {
        self.exact.get(&hash).copied()
    }
}

/// `path` relative to `root`, if it lies under it.
pub fn relative<'p>(root: &str, path: &'p str) -> Option<&'p str> {
    match (path == root, root.is_empty()) {
        (true, _) => Some(""),
        (false, true) => Some(path),
        _ => path.strip_prefix(root)?.strip_prefix('/'),
    }
}

/// The transform under which most of the skeleton's paths exist; ties go to the shallowest,
/// then the first listed. Gotcha: bear/stag/crocodile Animators sit one or two levels above
/// the hierarchy their avatar (and clips) were built from.
pub fn avatar_root<'p>(paths: impl Iterator<Item = &'p str> + Clone, skeleton: &[u32]) -> &'p str {
    let ids: HashSet<u32> = skeleton.iter().copied().filter(|&i| i != 0).collect();
    let mut best = ("", 0, usize::MAX);
    for root in paths.clone() {
        let depth = if root.is_empty() { 0 } else { root.matches('/').count() + 1 };
        let hits = paths
            .clone()
            .filter_map(|p| relative(root, p))
            .filter(|r| ids.contains(&crc32(r)))
            .count();
        if hits > best.1 || (hits == best.1 && hits > 0 && depth < best.2) {
            best = (root, hits, depth);
        }
    }
    best.0
}
