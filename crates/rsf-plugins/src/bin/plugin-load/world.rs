//! The world a fresh vanilla server has before any player builds: `ServerMgr`'s important
//! entities (EnvSync, the global network handler, the tree manager). No map, physics or navmesh.

use rsf_plugins::{EntityInfo, ItemInfo, Metabolism, NO_GROUP, Route, Site, SkyTime, Terrain, WorldView};

/// (net id, prefab id) of `net_global`, `net_env` and `tree_manager` (truth entities.json); net id 1
/// is the detached CommunityEntity (`rsf.community`).
const IMPORTANT: [(u64, u32); 3] = [(2, 3_337_594_668), (3, 3_134_327_264), (4, 1_308_421_945)];

pub struct Fresh;

fn info(&(net_id, prefab_id): &(u64, u32)) -> EntityInfo {
    EntityInfo { net_id, prefab_id, group: NO_GROUP, ..Default::default() }
}

impl WorldView for Fresh {
    fn entities(&mut self, out: &mut Vec<EntityInfo>) {
        out.extend(IMPORTANT.iter().map(info));
    }

    fn entity(&mut self, net_id: u64) -> Option<EntityInfo> {
        IMPORTANT.iter().find(|e| e.0 == net_id).map(info)
    }

    fn player(&mut self, _user_id: u64) -> Option<EntityInfo> {
        None
    }

    fn metabolism(&mut self, _user_id: u64) -> Option<Metabolism> {
        None
    }

    fn inventory(&mut self, _user_id: u64, _out: &mut Vec<ItemInfo>) {}

    fn sky(&mut self) -> Option<SkyTime> {
        None
    }

    fn team(&mut self, _key: u64, _by_user: bool, _out: &mut Vec<u64>) {}

    fn terrain(&mut self, _kind: Terrain, _x: f32, _z: f32) -> Option<f64> {
        None
    }

    fn subscribers(&mut self, _group: u32, _out: &mut Vec<u64>) {}

    fn original(&mut self, _site: Site, _call: &Route) -> f64 {
        0.0
    }
}
