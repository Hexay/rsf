//! The queue on a server with real clocks: its tiles go to `bake`'s workers, as vanilla's do.

use bevy_ecs::prelude::*;
use rsf_nav::NavMesh;

use super::super::bake::Bake;
use super::super::worker::Ctx;
use super::{Excl, NavTile, ShoreMap, TileBuilder};

impl TileBuilder {
    /// port: Rust.Ai.Gen2.Nav.RustNavigation.RebuildDefaultNavmesh
    /// A map nobody baked: every tile of `nav`, and each asked for later, is built in the background.
    /// TODO(exact): saved as `<save>.navmesh` and loaded from there (`RustNavigation.Save`/`Load`).
    #[crate::probe::hit]
    pub fn bake(&mut self, world: &mut World, nav: &NavMesh) {
        let shore = world.get_resource::<ShoreMap>().map(|s| &s.0);
        let [nx, ny] = self.grid.p.tile_num;
        let all = (0..ny).flat_map(|y| (0..nx).map(move |x| [x, y]));
        let map: Vec<NavTile> = all.filter(|&t| !shore.is_some_and(|s| self.far_from_shore(s, t))).map(|t| (None, t)).collect();
        // the separate navmeshes first: NPC spawners wait for them, and they are small
        let tiles = std::mem::take(&mut self.queue).into_iter().chain(map).collect();
        self.start(world, nav, tiles);
    }

    /// Before a tick's requests: a live server on a loaded navmesh gets its workers, and what is queued goes to them.
    /// Lockstep, det gates and recorded tiles keep building in the frame that asked.
    pub(super) fn hand_over(&mut self, world: &World, nav: &NavMesh) {
        let in_frame = self.sync || self.gate.is_some() || self.check.is_some();
        if self.bake.is_none() && !in_frame && crate::persist::boot_cache::is_live(world) {
            self.start(world, nav, Vec::new());
        }
        if let Some(b) = &mut self.bake {
            std::mem::take(&mut self.queue).into_iter().for_each(|t| b.get_mut().request(t));
        }
    }

    /// Whether nothing asked for is still to be built or landed.
    pub fn is_idle(&mut self) -> bool {
        self.queue.is_empty() && self.built.is_empty() && self.bake.as_mut().is_none_or(|b| b.get_mut().is_built())
    }

    fn start(&mut self, world: &World, nav: &NavMesh, tiles: Vec<NavTile>) {
        let Some(phys) = world.get_resource::<crate::physics::Physics>() else { return };
        let ctx = Ctx { nav: nav.share(), inputs: self.inputs.clone(), lib: phys.library.clone() };
        self.bake = Some(Excl::new(Bake::start(ctx, tiles)));
    }
}
