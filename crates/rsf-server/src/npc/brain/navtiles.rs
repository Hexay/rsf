//! `+rsf.navtiles`: vanilla's runtime default-navmesh tile changes, landed on the NPC navmesh at
//! their det frame. Ours builds no tiles (`BackgroundTileBuilder` is unported), so a world check
//! replays vanilla's (docs/server/NPCS.md § Live brains, navmesh).

use bevy_ecs::prelude::*;
use rsf_nav::NavMesh;
use rsf_nav::replay::{self, NavRec};

#[derive(Resource)]
pub struct NavTiles {
    recs: Vec<NavRec>,
    next: usize,
}

impl NavTiles {
    pub fn load(path: &std::path::Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let recs: Vec<NavRec> = replay::records(&text).into_iter().filter(|r| replay::is_change(&r.name) && r.frame.is_some()).collect();
        Ok(NavTiles { recs, next: 0 })
    }

    pub fn len(&self) -> usize {
        self.recs.len()
    }

    /// Lands every change stamped at or before det frame `frame`; the count landed.
    pub fn land(&mut self, nav: &mut NavMesh, frame: u64) -> usize {
        let start = self.next;
        while let Some(r) = self.recs.get(self.next).filter(|r| r.frame.is_some_and(|f| f <= frame)) {
            replay::apply(nav, &r.name, &r.v);
            self.next += 1;
        }
        self.next - start
    }
}

pub fn init(world: &mut World, path: Option<&std::path::Path>) {
    let Some(p) = path else { return };
    match NavTiles::load(p) {
        Ok(t) => {
            tracing::info!("rsf.navtiles: {} tile changes", t.len());
            world.insert_resource(t);
        }
        Err(e) => tracing::warn!("rsf.navtiles: {e}"),
    }
}

/// The frame's due tile changes. `SimTime.frame` runs 2 ahead of vanilla's det (census) frame.
pub fn frame(world: &mut World, nav: Option<&mut NavMesh>) {
    let (Some(nav), Some(frame)) = (nav, world.get_resource::<crate::sim::SimTime>().map(|t| t.frame)) else { return };
    let Some(mut tiles) = world.get_resource_mut::<NavTiles>() else { return };
    let n = tiles.land(nav, frame.saturating_sub(2));
    if n > 0 {
        tracing::debug!(target: "rsf_server::npc", "npc navtiles f{frame}: {n} tile changes landed");
    }
}
