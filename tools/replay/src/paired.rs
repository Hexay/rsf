//! A run dir's two captures side by side: `report.json`'s window and connections, `idmap.json`'s net ids.
//! Ours' window is vanilla's length from `ours_origin`. Read by `sendcounts.rs` and `fields.rs`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use capdiff::session;
use rsf_net::{Direction, Packet};
use serde_json::Value;

/// What a run dir lacks to be counted: no `idmap.json` (runs without end saves pair nothing), ours'
/// or vanilla's capture. Such a run is unmeasured, not failed.
pub fn unmeasurable(dir: &Path) -> Option<String> {
    let tap = dir.parent().map(|p| p.join("tap.jsonl"));
    [dir.join("idmap.json"), dir.join("ours.jsonl"), dir.join("report.json")]
        .into_iter()
        .chain(tap)
        .find(|p| !p.exists())
        .map(|p| format!("no {}", p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned())))
}

/// Vanilla ↔ ours net ids: `idmap.json`'s `net`, plus the identity for entities loaded from the window's
/// save that it leaves out (its `identity_for_loaded`) and neither side's id is claimed by another pair.
pub struct Pairs {
    to_ours: HashMap<u64, u64>,
    to_vanilla: HashMap<u64, u64>,
    loaded: HashSet<u64>,
}

impl Pairs {
    pub fn load(idmap: &Path, save: &Path) -> Result<Self, String> {
        let loaded = if save.exists() {
            let s = rsf_server::world::sav::load(save).map_err(|e| format!("{}: {e}", save.display()))?;
            s.entities.iter().filter_map(|e| e.base_networkable.as_ref().map(|n| n.uid.0)).collect()
        } else {
            HashSet::new()
        };
        Self::read(idmap, loaded)
    }

    /// `loaded`: the ids the window's save held.
    pub fn read(idmap: &Path, loaded: HashSet<u64>) -> Result<Self, String> {
        let j = read_json(idmap)?;
        let to_ours: HashMap<u64, u64> =
            j["net"].as_object().into_iter().flatten().filter_map(|(v, o)| Some((v.parse().ok()?, o.as_u64()?))).collect();
        let identity = j["identity_for_loaded"].as_bool() == Some(true);
        Ok(Self::from_net(to_ours, if identity { loaded } else { HashSet::new() }))
    }

    pub fn from_net(to_ours: HashMap<u64, u64>, loaded: HashSet<u64>) -> Self {
        // two vanilla ids paired to one ours id: the identity pair wins, else the lowest id (HashMap order varies)
        let mut sorted: Vec<(u64, u64)> = to_ours.iter().map(|(&v, &o)| (v, o)).collect();
        sorted.sort_unstable();
        let mut to_vanilla = HashMap::new();
        for (v, o) in sorted {
            let e = to_vanilla.entry(o).or_insert(v);
            if v == o {
                *e = v;
            }
        }
        Self { to_ours, to_vanilla, loaded }
    }

    fn identity(&self, id: u64) -> bool {
        self.loaded.contains(&id) && !self.to_ours.contains_key(&id) && !self.to_vanilla.contains_key(&id)
    }

    /// `None` too for a vanilla id whose ours id another vanilla id holds: its sends can't be told apart.
    pub fn ours(&self, vanilla: u64) -> Option<u64> {
        match self.to_ours.get(&vanilla) {
            Some(&o) => (self.to_vanilla.get(&o) == Some(&vanilla)).then_some(o),
            None => self.identity(vanilla).then_some(vanilla),
        }
    }

    pub fn vanilla(&self, ours: u64) -> Option<u64> {
        self.to_vanilla.get(&ours).copied().or_else(|| self.identity(ours).then_some(ours))
    }
}

/// One paired connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Viewer {
    /// Vanilla's connection guid.
    pub conn: u64,
    pub userid: u64,
}

/// A run dir ready to read: its entry dir holds vanilla's `tap.jsonl`.
pub struct Run {
    pub pairs: Pairs,
    vanilla: Capture,
    ours: Capture,
}

struct Capture {
    path: PathBuf,
    span: (f64, f64),
    /// Its connection guid → who it is on both sides.
    viewers: HashMap<u64, Viewer>,
}

impl Run {
    pub fn load(dir: &Path) -> Result<Self, String> {
        let report = read_json(&dir.join("report.json"))?;
        let w = &report["window"];
        let (Some(start), Some(end), Some(oo)) = (w["start"].as_f64(), w["end"].as_f64(), w["ours_origin"].as_f64()) else {
            return Err("report.json has no window".into());
        };
        let conns = report["connections"].as_array().ok_or("report.json has no connections")?;
        let viewers = |key: &str| {
            conns
                .iter()
                .filter_map(|c| {
                    let viewer = Viewer { conn: c["conn"].as_u64()?, userid: c["userid"].as_u64().unwrap_or(0) };
                    Some((c[key].as_u64()?, viewer))
                })
                .collect()
        };
        let entry = dir.parent().ok_or("run dir has no entry dir")?;
        Ok(Self {
            pairs: Pairs::load(&dir.join("idmap.json"), &entry.join("window.sav"))?,
            vanilla: Capture { path: entry.join("tap.jsonl"), span: (start, end), viewers: viewers("conn") },
            ours: Capture { path: dir.join("ours.jsonl"), span: (oo, oo + (end - start)), viewers: viewers("ours_conn") },
        })
    }

    /// Every S2C packet of vanilla's capture with its paired recipients, none for one outside the window.
    /// report.json's window is on warped time, the tap's stamps on wall.
    pub fn each_vanilla(&self, f: impl FnMut(&Packet, &[Viewer])) -> Result<(), String> {
        let warp = crate::warp::Warp::of_capture(&self.vanilla.path)?;
        self.vanilla.each(|t| warp.at(t), f)
    }

    /// [`Self::each_vanilla`] of ours'.
    pub fn each_ours(&self, f: impl FnMut(&Packet, &[Viewer])) -> Result<(), String> {
        self.ours.each(|t| t, f)
    }
}

impl Capture {
    fn each(&self, clock: impl Fn(f64) -> f64, mut f: impl FnMut(&Packet, &[Viewer])) -> Result<(), String> {
        for r in session::load(&self.path.display().to_string())? {
            if r.dir != "out" || r.fake {
                continue;
            }
            let Ok(p) = Packet::decode(Direction::ServerToClient, &r.raw) else { continue };
            let t = clock(r.t);
            let inside = t >= self.span.0 && t <= self.span.1;
            let to = if r.conns.is_empty() { std::slice::from_ref(&r.conn) } else { &r.conns[..] };
            let to: Vec<Viewer> = to.iter().filter(|_| inside).filter_map(|c| self.viewers.get(c).copied()).collect();
            f(&p, &to);
        }
        Ok(())
    }
}

pub fn read_json(p: &Path) -> Result<Value, String> {
    let s = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
    serde_json::from_str(&s).map_err(|e| format!("{}: {e}", p.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loaded_entities_pair_to_themselves_unless_an_idmap_pair_claims_the_id() {
        // vanilla 5 → ours 900 (spawned), 7 → 7 listed; 8 and 9 loaded and left out; ours 9 is claimed by vanilla 3
        let to_ours = HashMap::from([(5, 900), (7, 7), (3, 9)]);
        let p = Pairs::from_net(to_ours, HashSet::from([7, 8, 9]));
        let shared = Pairs::from_net(HashMap::from([(20, 30), (30, 30)]), HashSet::new());
        assert_eq!((shared.ours(30), shared.ours(20), shared.vanilla(30)), (Some(30), None, Some(30)), "identity wins a shared ours id");
        assert_eq!((p.ours(5), p.vanilla(900)), (Some(900), Some(5)));
        assert_eq!((p.ours(8), p.vanilla(8)), (Some(8), Some(8)), "loaded, unlisted: identity");
        assert_eq!((p.ours(9), p.vanilla(9)), (None, Some(3)), "ours 9 is vanilla 3's");
        assert_eq!(p.ours(42), None, "not loaded, not listed: unpaired");
    }
}
