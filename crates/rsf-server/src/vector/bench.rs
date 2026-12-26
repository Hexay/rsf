//! The booted worlds vectors are built into.

use std::cell::{OnceCell, RefCell};
use std::path::{Path, PathBuf};

use rsf_vectors::Vector;

use super::captures::Captures;
use super::gen2;
use crate::conn::auth::DevAuth;
use crate::{ServerConfig, Sim};

/// A map's world: truth, no spawn populations; the static colliders are kept (terrain pushback, visibility traces).
pub struct Bench {
    pub sim: Sim,
}

type Booted = Result<RefCell<Bench>, String>;

/// Map 1000/12345 (the det run's) for every vector but those whose capture asks for its own, 2000/2026 (`Captures::needs_own_map`).
pub struct Benches {
    root: PathBuf,
    first: Booted,
    second: OnceCell<Booted>,
}

impl Benches {
    pub fn new(root: &Path) -> Self {
        // RSF_VECTORS_MAP: the map a private capture ran on, for calls that read its terrain
        let map = std::env::var_os("RSF_VECTORS_MAP").map_or_else(|| root.join("out/m2-26139947/proceduralmap.1000.12345.289.map"), Into::into);
        Self { root: root.to_owned(), first: Bench::boot(root, map).map(RefCell::new), second: OnceCell::new() }
    }

    pub fn first(&self) -> &Booted {
        &self.first
    }

    pub fn of(&self, v: &Vector, captures: &Captures) -> Result<&RefCell<Bench>, String> {
        let own = std::env::var_os("RSF_VECTORS_MAP").is_none() && captures.needs_own_map(v);
        let booted = match v.map.as_ref().filter(|_| own).map(|m| (m.size, m.seed)) {
            None | Some((1000, 12345)) => &self.first,
            Some((2000, 2026)) => self.second.get_or_init(|| {
                Bench::boot(&self.root, self.root.join("out/m2-26139947-2000/proceduralmap.2000.2026.289.map")).map(RefCell::new)
            }),
            Some((size, seed)) => return Err(format!("no bench for map {size}/{seed}")),
        };
        booted.as_ref().map_err(Clone::clone)
    }
}

impl Bench {
    /// Err when `out/` lacks the map or truth, or the world fails to load: every vector then
    /// skips with that reason.
    pub fn boot(root: &Path, map: PathBuf) -> Result<Self, String> {
        // RSF_VECTORS_TRUTH: an overlay with staged dumps (out/truth-stage/<you>/), before they're installed
        let truth = std::env::var_os("RSF_VECTORS_TRUTH").map_or_else(|| root.join("out/truth/26139947"), Into::into);
        if !map.exists() || !truth.join("entities.json").exists() {
            return Err(format!("no truth: {} or {}/entities.json missing", map.display(), truth.display()));
        }
        let mut cfg = ServerConfig::new(map);
        cfg.truth = truth;
        cfg.cfg_dir = None;
        // cargo test runs in the crate dir; the default data paths are root-relative
        // a staged bake (its sidecars) before it is installed: RSF_VECTORS_COLLIDERS, else the gate's RSF_REGRESS_COLLIDERS
        let staged = std::env::var_os("RSF_VECTORS_COLLIDERS").or_else(|| std::env::var_os("RSF_REGRESS_COLLIDERS"));
        let colliders = staged.map_or_else(|| root.join(crate::config::DEFAULT_COLLIDERS), |p| root.join(p));
        cfg.colliders = Some(colliders);
        cfg.building = Some(root.join(crate::config::DEFAULT_BUILDING));
        cfg.combat = Some(root.join(crate::config::DEFAULT_COMBAT));
        cfg.climate = root.join(crate::config::DEFAULT_CLIMATE);
        let (map, mut content, combat) = crate::runtime::load_world(&cfg).map_err(|e| format!("vector bench: {e}"))?;
        content.spawns = None;
        let mut sim = Sim::new(cfg, map, Box::new(DevAuth::default()), content);
        sim.world_mut().insert_resource(combat);
        crate::world::monuments::load(sim.world_mut());
        gen2::load(root, sim.world_mut());
        // pre saves are live snapshots, not files vanilla loaded (memory: window save = live snapshot)
        sim.world_mut().resource_mut::<crate::gather::pins::SpawnPins>().live_save = true;
        sim.world_mut().insert_resource(crate::persist::sleeper::LoadAwake);
        Ok(Self { sim })
    }
}
