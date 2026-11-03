//! The world, loaded once per process and cloned into every fresh [`Sim`]: the staging build's
//! map + vanilla save + truth + colliders (`real`), or the unit tests' synthetic one.

use std::time::Duration;

use rsf_server::combat::data::CombatData;
use rsf_server::conn::auth::DevAuth;
use rsf_server::config::{DEFAULT_COLLIDERS, DEFAULT_TRUTH};
use rsf_server::sim::Content;
use rsf_server::world::WorldInfo;
use rsf_server::world::sav::SavFile;
use rsf_server::{ServerConfig, Sim};

pub const MAP: &str = "out/m2-26139947/proceduralmap.1000.12345.289.map";
pub const SAVE: &str = "out/m2-26139947/proceduralmap.1000.12345.289.sav";

/// `real` when its files are present, else `synthetic`.
pub fn default_name() -> &'static str {
    let have = [MAP, SAVE, DEFAULT_TRUTH, DEFAULT_COLLIDERS].iter().all(|p| std::path::Path::new(p).exists());
    if have { "real" } else { "synthetic" }
}

pub struct World0 {
    pub name: String,
    cfg: ServerConfig,
    map: WorldInfo,
    content: Content,
    combat: CombatData,
}

impl World0 {
    pub fn load(name: &str, moderators: &[u64]) -> Result<Self, String> {
        let mut users = vec!["+rsf.cfgdir".to_owned(), "none".to_owned()];
        users.extend(moderators.iter().flat_map(|id| ["+moderatorid".to_owned(), id.to_string()]));
        match name {
            "real" => {
                let args = [
                    "+rsf.map", MAP, "+rsf.save", SAVE, "+rsf.truth", DEFAULT_TRUTH, "+rsf.colliders",
                    DEFAULT_COLLIDERS, "+server.port", "0", "+rsf.query", "false",
                ];
                let args = args.iter().map(|s| (*s).to_owned()).chain(users);
                let cfg = ServerConfig::from_args(args)?;
                let (map, content, combat) =
                    rsf_server::runtime::load_world(&cfg).map_err(|e| format!("load world: {e}"))?;
                Ok(Self { name: name.into(), cfg, map, content, combat })
            }
            "synthetic" => {
                use rsf_server::testing::{synthetic_map, synthetic_truth};
                let args = ["+rsf.map".to_owned(), "synthetic.map".to_owned()].into_iter().chain(users);
                let cfg = ServerConfig::from_args(args)?;
                let map = rsf_server::world::map::from_bytes(&synthetic_map(1000, -20.0, 30.0), 4242)
                    .map_err(|e| e.to_string())?;
                let content = Content { truth: synthetic_truth(), ..Default::default() };
                Ok(Self { name: name.into(), cfg, map, content, combat: CombatData::default() })
            }
            _ => Err(format!("unknown world {name:?} (real|synthetic)")),
        }
    }

    /// A fresh Sim, past its first step (the Network/Housekeeping runs due at 0). One at a
    /// time: Sims share the physics world, whose dynamic colliders this clears.
    pub fn sim(&self) -> Sim {
        self.sim_from(self.content.clone())
    }

    /// A fresh Sim restored from `save` (one of ours) instead of the vanilla one.
    pub fn sim_with_save(&self, save: SavFile) -> Sim {
        self.sim_from(Content { save: Some(save), ..self.content.clone() })
    }

    fn sim_from(&self, content: Content) -> Sim {
        if let Some(p) = &self.content.physics {
            p.world.clear_dynamics();
        }
        let mut sim = Sim::new(self.cfg.clone(), self.map.clone(), Box::new(DevAuth::default()), content);
        sim.world_mut().insert_resource(self.combat.clone());
        sim.step(Duration::ZERO, Vec::new());
        sim
    }

    pub fn item_ids(&self) -> Vec<i32> {
        let mut v: Vec<i32> = self.content.truth.items.iter().map(|d| d.itemid).collect();
        v.sort_unstable();
        v
    }

    pub fn shortnames(&self) -> Vec<String> {
        let mut v: Vec<String> = self.content.truth.items.iter().map(|d| d.shortname.clone()).collect();
        v.sort_unstable();
        v
    }
}
