//! What the vector files can't say about their capture, by hand beside them (docs/net/PROBES.md § Vectors):
//! `<dir>/unrecorded.txt`: `<fn> <src> # <Type>#<net id>[: why]`, an entity the call read that `pre` lacks,
//! or the id counter (`Network.Server.TakeUID#<the id it gave>`) of a call that spawns;
//! `<dir>/own-map.txt`: `<run>` (the part of `src` before `#`) whose vectors need the map they ran on.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use rsf_vectors::Vector;
use rsf_vectors::reason;

const ENTITY: &str = "input ";

#[derive(Default)]
pub struct Captures {
    missing: HashMap<String, (u64, String)>,
    own_map: HashSet<String>,
}

fn lines(path: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(str::to_owned).collect()
}

impl Captures {
    /// Err names a line without a net id: it would excuse a fail without saying what is missing.
    pub fn load(server: &Path) -> Result<Self, String> {
        let mut c = Self::default();
        for dir in std::fs::read_dir(server).into_iter().flatten().flatten() {
            c.own_map.extend(lines(&dir.path().join("own-map.txt")));
            for l in lines(&dir.path().join("unrecorded.txt")) {
                let parsed = l.split_once(" # ").and_then(|(key, what)| {
                    let entity = what.split([':', ' ']).next()?;
                    Some((key.trim().to_owned(), (entity.split_once('#')?.1.parse().ok()?, what.to_owned())))
                });
                let (key, what) = parsed.ok_or_else(|| format!("{}: no `# <Type>#<net id>` in: {l}", dir.path().display()))?;
                c.missing.insert(key, what);
            }
        }
        Ok(c)
    }

    /// The input `v` lacks; an entity `pre` holds after all excuses nothing.
    pub fn missing(&self, v: &Vector) -> Option<String> {
        let (id, what) = self.missing.get(&format!("{} {}", v.f, v.src))?;
        let (ty, rest) = what.split_once('#')?;
        (!v.pre.nodes.iter().any(|n| n.id == Some(*id))).then(|| reason::detail(reason::unrecorded(format!("{ENTITY}{ty}")), rest))
    }

    pub fn needs_own_map(&self, v: &Vector) -> bool {
        v.src.split_once('#').is_some_and(|(run, _)| self.own_map.contains(run))
    }
}

/// Whether an `Observed::unmodelled` entry is [`Captures::missing`]'s: vanilla read it, by the line's own word.
pub fn is_missing(unmodelled: &str) -> bool {
    reason::parse(unmodelled).is_some_and(|(kind, key)| kind == "unrecorded" && key.starts_with(ENTITY))
}
