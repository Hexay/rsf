//! `+rsf.navtiles <file> +rsf.navtiles.replay 1`: vanilla's runtime default-navmesh tile changes,
//! landed on the NPC navmesh at their det frame instead of ours' builds (`npc::navbuild`); a
//! fallback, docs/server/NPCS.md § Live brains, navmesh.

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
            tracing::info!("rsf.navtiles: {} tile changes", t.recs.len());
            world.insert_resource(t);
        }
        Err(e) => tracing::warn!("rsf.navtiles: {e}"),
    }
}

/// The frame's due tile changes. `SimTime.frame` runs 2 ahead of vanilla's det (census) frame.
pub fn frame(time: Option<Res<crate::sim::SimTime>>, tiles: Option<ResMut<NavTiles>>, ai: Option<ResMut<super::NpcAi>>) {
    let (Some(time), Some(mut tiles), Some(mut ai)) = (time, tiles, ai) else { return };
    let Some(nav) = ai.nav.as_mut().map(|n| n.get_mut()) else { return };
    let frame = time.frame;
    let n = tiles.land(nav, frame.saturating_sub(2));
    if n > 0 {
        tracing::debug!(target: "rsf_server::npc", "npc navtiles f{frame}: {n} tile changes landed");
    }
}
