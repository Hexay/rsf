//! `--connect` without `--map`: finds a cached `.map` matching the server's `Approved` (size,
//! seed, level URL) in the places a map is cached on this machine.

use std::path::{Path, PathBuf};

/// Worldgen/save protocol of the build (`2634.289.1`); other protocols generate other worlds.
pub const SAVE_PROTOCOL: u32 = 289;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapQuery {
    pub level: String,
    pub size: u32,
    pub seed: u32,
    pub level_url: String,
}

impl MapQuery {
    pub fn from_approval(a: &rsf_net::Approved) -> Self {
        let a = &a.0;
        Self {
            level: a.level.clone().unwrap_or_default(),
            size: a.level_size,
            seed: a.level_seed,
            level_url: a.level_url.clone().unwrap_or_default(),
        }
    }

    /// The file name a level URL downloads to, if the server advertises one.
    fn url_file(&self) -> Option<&str> {
        let path = self.level_url.split(['?', '#']).next()?;
        path.rsplit('/').next().filter(|f| f.ends_with(".map"))
    }

    /// Rank of a candidate file name; lower is better, `None` doesn't match.
    fn rank(&self, name: &str) -> Option<u8> {
        let name = name.to_ascii_lowercase();
        if let Some(f) = self.url_file() {
            let f = f.to_ascii_lowercase();
            let stem = f.trim_end_matches(".map");
            return if name == f {
                Some(0)
            } else {
                name.starts_with(stem).then_some(1)
            };
        }
        let exact = format!(
            "proceduralmap.{}.{}.{SAVE_PROTOCOL}.map",
            self.size, self.seed
        );
        // The client's own cache appends `_<hash>_<n>` to the same stem.
        let cached = format!("proceduralmap.{}.{}.{SAVE_PROTOCOL}_", self.size, self.seed);
        if name == exact {
            Some(0)
        } else if name.starts_with(&cached) && name.ends_with(".map") {
            Some(2)
        } else {
            None
        }
    }
}

/// Directories that may hold maps: ours (`out/`), the client's cache, vanilla server identities.
pub fn search_dirs(client_bundles: Option<&Path>) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = ["out/m2", "out/maps"].iter().map(PathBuf::from).collect();
    dirs.extend(subdirs(Path::new("out/physics")));
    if let Some(game) = client_bundles.and_then(Path::parent) {
        dirs.push(game.join("maps"));
    }
    let mut roots = vec![PathBuf::from(r"C:\steamcmd")];
    roots.extend(subdirs(Path::new(r"C:\rust-builds")));
    for steam in [r"C:\Program Files (x86)\Steam", r"C:\Program Files\Steam"] {
        roots.push(Path::new(steam).join(r"steamapps\common\rust_dedicated"));
    }
    for root in roots {
        dirs.extend(subdirs(&root.join("server")));
    }
    dirs
}

fn subdirs(dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    rd.filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect()
}

/// The best match over `dirs`: lowest rank, then newest file.
pub fn find_map(q: &MapQuery, dirs: &[PathBuf]) -> Result<PathBuf, String> {
    let mut best: Option<(u8, std::time::SystemTime, PathBuf)> = None;
    for dir in dirs {
        let Ok(rd) = std::fs::read_dir(dir) else {
            continue;
        };
        for path in rd.filter_map(|e| e.ok().map(|e| e.path())) {
            let Some(rank) = path.file_name().and_then(|n| q.rank(&n.to_string_lossy())) else {
                continue;
            };
            let modified = path
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(std::time::UNIX_EPOCH);
            let better = best
                .as_ref()
                .is_none_or(|(r, t, _)| rank < *r || (rank == *r && modified > *t));
            if better {
                best = Some((rank, modified, path));
            }
        }
    }
    best.map(|(_, _, p)| p).ok_or_else(|| {
        let want = q.url_file().map_or_else(
            || format!("proceduralmap.{}.{}.{SAVE_PROTOCOL}.map", q.size, q.seed),
            str::to_string,
        );
        let looked: Vec<String> = dirs
            .iter()
            .filter(|d| d.is_dir())
            .map(|d| d.display().to_string())
            .collect();
        format!(
            "no cached map {want} for level \"{}\" (size {}, seed {}{}); looked in: {}. Join the \
             server once with the game client (it caches the map under Rust/maps), copy the \
             server's map into out/maps, or pass --map <file.map>",
            q.level,
            q.size,
            q.seed,
            if q.level_url.is_empty() {
                String::new()
            } else {
                format!(", url {}", q.level_url)
            },
            looked.join(", ")
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(url: &str) -> MapQuery {
        MapQuery {
            level: "Procedural Map".into(),
            size: 1000,
            seed: 12345,
            level_url: url.into(),
        }
    }

    #[test]
    fn ranks_exact_names_over_client_cache_names() {
        let q = q("");
        assert_eq!(q.rank("proceduralmap.1000.12345.289.map"), Some(0));
        assert_eq!(q.rank("proceduralmap.1000.12345.289_ab12_77.map"), Some(2));
        assert_eq!(q.rank("proceduralmap.1000.12345.286_ab12_77.map"), None);
        assert_eq!(q.rank("proceduralmap.1000.123456.289.map"), None);
        assert_eq!(q.rank("proceduralmap.2000.12345.289.map"), None);
    }

    #[test]
    fn a_level_url_names_the_file() {
        let q = q("https://maps.example/x/Custom_Island.map?sig=1");
        assert_eq!(q.url_file(), Some("Custom_Island.map"));
        assert_eq!(q.rank("custom_island.map"), Some(0));
        assert_eq!(q.rank("proceduralmap.1000.12345.289.map"), None);
    }

    #[test]
    fn missing_map_error_names_the_file() {
        let Err(err) = find_map(&q(""), &[]) else {
            panic!("found a map in no directories");
        };
        assert!(err.contains("proceduralmap.1000.12345.289.map"), "{err}");
    }
}
