//! `rsf.livestock.navtiles <probe.jsonl>`: vanilla's recorded default-navmesh tile landings (a
//! `RSF_TAP_NAV=1` capture with `BackgroundTileBuilder.TickOnMainThread` clocked) landed on the
//! host's navmesh at their frame's `Time.time`: the tiles vanilla built after the window's save,
//! which `window.navmesh` lacks. A recorded input, not ours' tile builder.

use std::path::Path;

use rsf_nav::NavMesh;
use rsf_nav::replay::{self, NavRec};

#[derive(Default)]
pub(super) struct Tiles {
    recs: Vec<(f32, NavRec)>,
    next: usize,
}

impl Tiles {
    /// The landings after `opened`, the save's `Time.time`: `RustNavmesh.BeginSave` builds the
    /// file's payload on the main thread, so it holds every tile landed before it.
    pub(super) fn load(path: &Path, opened: f32) -> Tiles {
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) => {
                tracing::warn!("rsf.livestock.navtiles {}: {e}", path.display());
                return Tiles::default();
            }
        };
        // TODO(exact): the save frame's own landings count as saved (this capture's tick precedes the save by wall t); the frame's order isn't recorded
        let recs: Vec<(f32, NavRec)> = replay::clocked_landings(&text).into_iter().filter(|(tt, _)| *tt > opened).collect();
        tracing::info!("rsf.livestock.navtiles: {} tile landings after the save", recs.len());
        Tiles { recs, next: 0 }
    }

    /// port: RustNavigation.Tick
    /// Lands every recorded change due by `now` (`TickOnMainThread`'s, replayed); the count landed.
    #[crate::probe::hit]
    pub(super) fn land(&mut self, nav: &mut NavMesh, now: f32) -> usize {
        let start = self.next;
        while let Some((_, r)) = self.recs.get(self.next).filter(|(tt, _)| *tt <= now) {
            replay::apply(nav, &r.name, &r.v);
            self.next += 1;
        }
        self.next - start
    }
}
