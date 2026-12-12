//! Translation results on disk, keyed by DXBC hash. They derive from Facepunch's bytecode, so they
//! live only in the user's cache directory, like the install itself (README § Cache).

use std::path::{Path, PathBuf};

/// Overrides the cache directory.
pub const ENV: &str = "RSF_SHADER_CACHE";
/// Part of every key: bump when a fix-up or the binding scheme changes.
const SALT: &[u8] = b"rsf-shader-xlate 2";

/// `%LOCALAPPDATA%/rsf`, else `$XDG_CACHE_HOME/rsf`, else `~/.cache/rsf`.
pub fn user_dir() -> Option<PathBuf> {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    var("LOCALAPPDATA")
        .or_else(|| var("XDG_CACHE_HOME"))
        .or_else(|| var("HOME").map(|h| h.join(".cache")))
        .map(|d| d.join("rsf"))
}

pub fn key(dxbc: &[u8]) -> String {
    let mut h = blake3::Hasher::new();
    h.update(SALT);
    h.update(dxbc);
    h.finalize().to_hex()[..32].to_string()
}

#[derive(Clone, Debug)]
pub struct Cache {
    dir: PathBuf,
}

impl Cache {
    pub fn at(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// The user's cache; None when no cache directory can be named.
    pub fn user() -> Option<Self> {
        std::env::var_os(ENV)
            .map(PathBuf::from)
            .or_else(|| user_dir().map(|d| d.join("shader-cache")))
            .map(Self::at)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn path(&self, key: &str, ext: &str) -> PathBuf {
        self.dir.join(format!("{key}.{ext}"))
    }

    pub fn get(&self, key: &str, ext: &str) -> Option<Vec<u8>> {
        std::fs::read(self.path(key, ext)).ok()
    }

    /// Best effort: a cache that cannot be written only costs a re-translation.
    pub fn put(&self, key: &str, ext: &str, bytes: &[u8]) {
        let path = self.path(key, ext);
        let tmp = self.dir.join(format!("{key}.{ext}.{}.tmp", std::process::id()));
        let written = std::fs::create_dir_all(&self.dir)
            .and_then(|()| std::fs::write(&tmp, bytes))
            .and_then(|()| std::fs::rename(&tmp, &path));
        if written.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_keys_differ_by_content() {
        let dir = std::env::temp_dir().join(format!("rsf-xlate-cache-test-{}", std::process::id()));
        let c = Cache::at(&dir);
        let (a, b) = (key(b"DXBC one"), key(b"DXBC two"));
        assert_ne!(a, b);
        assert_eq!(c.get(&a, "spv"), None);
        c.put(&a, "spv", &[1, 2, 3]);
        assert_eq!(c.get(&a, "spv"), Some(vec![1, 2, 3]));
        assert_eq!(c.get(&b, "spv"), None);
        let _ = std::fs::remove_dir_all(dir);
    }
}
