//! The SHADOW's opening (`install`): the class records, the navmesh and the senses' prefabs; with a
//! replay's `rsf.livestock`, the window's records and, in shadow or live mode, every recorded herd
//! animal restored. With ours' brains on (`rsf.ai`) it opens without a replay too, for fresh.rs.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_nav::NavMesh;

use super::records::{self, Records};
use super::trace::Trace;
use super::{Animal, Shadow, class_of, graze, navtiles, prefab, restore};
use crate::entity::Networkable;
use crate::world::layers::TerrainLayers;

/// The shadow and, live, the restored animals' ids; `fresh`: opened for fresh.rs's first animal
/// (startup opens only a replay's restoring shadow: a second navmesh load costs every other run).
pub(super) fn open(world: &World, fresh: bool) -> Option<(Shadow, Option<Vec<u64>>)> {
    let cfg = world.resource::<crate::config::ServerConfig>();
    let dir = cfg.ai.livestock_shadow.clone();
    let save = cfg.save.clone().filter(|_| cfg.ai.livestock.is_some());
    let restoring = save.is_some() && (dir.is_some() || cfg.ai.livestock_live);
    if !restoring && !(fresh && cfg.ai.prefabs.is_some()) {
        return None;
    }
    let path = records_path(&cfg.ai)?;
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) => {
            tracing::warn!("rsf.livestock {}: {e}", path.display());
            return None;
        }
    };
    let prefabs = prefab::load(&text);
    let opened = world.get_resource::<crate::persist::clocks::LoadedAt>().map_or(0.0, |l| l.time);
    let recs = save.as_deref().map_or_else(Records::default, |s| records::read(s, opened));
    // TODO(exact): vanilla's one navmesh; ours' brains (`rsf.navmesh`) and the herd each load a copy
    let native = cfg.ai.livestock_native.as_ref().or(cfg.ai.rustnative.as_ref());
    let mut nav = match (native, cfg.ai.livestock_navmesh.as_ref().or(cfg.ai.navmesh.as_ref())) {
        (Some(lib), Some(mesh)) => NavMesh::load(lib, mesh, 1).map_err(|e| tracing::warn!("rsf.livestock.navmesh: {e}")).ok(),
        _ => None,
    };
    let speeds = std::fs::read_to_string(cfg.truth.join(rsf_ai::motion_curves::FILE)).map_or_else(|_| HashMap::new(), |t| prefab::gait_speeds(&t));
    let live = cfg.ai.livestock_live;
    let mut animals = Vec::new();
    if restoring {
        let mut ents: Vec<(u64, Entity)> = world.resource::<crate::entity::NetIndex>().0.iter().map(|(n, e)| (n.0, *e)).collect();
        ents.sort_unstable();
        for (id, e) in ents {
            let (Some(p), Some(start)) = (class_of(world, &prefabs, e), recs.start.get(&id)) else { continue };
            let calls = recs.calls.get(&id).map_or(&[][..], Vec::as_slice);
            let speed = world.get::<Networkable>(e).and_then(|n| speeds.get(&n.prefab_id)).copied();
            if let Some((fsm, ls)) = restore::build(world, e, p, speed, start, calls, &mut nav, nav_ready(&recs, id)) {
                let skips = recs.skips.get(&id).cloned().unwrap_or_default();
                animals.push(Animal { fsm, ls, traced: 0, from: f64::from(start.at), skips, live, world_rand: false });
            }
        }
    }
    let entry = save.as_deref().and_then(|s| s.parent()).and_then(|d| d.file_name()).map_or("window".into(), |n| n.to_string_lossy().into_owned());
    let mut trace = Trace::open(dir.as_deref().filter(|_| restoring), &entry);
    trace.vanilla(&recs);
    tracing::info!("rsf.livestock.shadow: opened {opened}, {} marked, {} animals, navmesh {}", recs.start.len(), animals.len(), nav.is_some());
    let layers = world.get_resource::<TerrainLayers>().cloned();
    let ai = cfg.ai.livestock_ai.as_ref().or(cfg.ai.prefabs.as_ref()).and_then(|p| {
        let text = std::fs::read_to_string(p).map_err(|e| tracing::warn!("rsf.livestock.ai {}: {e}", p.display())).ok()?;
        let prefabs = rsf_ai::prefab::load(&text).into_iter().map(|(c, p)| (c, Arc::new(p))).collect();
        Some(Arc::new(super::super::Ai { prefabs, ..Default::default() }))
    });
    for a in &mut animals {
        a.ls.ai = ai.clone();
    }
    let ids = live.then(|| animals.iter().map(|a| a.ls.id).collect());
    let grazed = graze::start_cells(world);
    let tiles = cfg.ai.livestock_navtiles.as_deref().map_or_else(Default::default, |p| navtiles::Tiles::load(p, opened));
    let sh = Shadow { nav, layers, ai, animals, trace, prev: f64::NEG_INFINITY, live, grazed, tiles, prefabs, recs, speeds };
    Some((sh, ids))
}

/// Pin: a waiting animal's recorded exit (vanilla's async navmesh build, as brain/restore.rs pins it).
pub(super) fn nav_ready(recs: &Records, id: u64) -> f64 {
    recs.entries.get(&id).and_then(|q| q.first()).map_or(f64::INFINITY, |e| f64::from(e.tt))
}

/// `rsf.livestock`, else the class records beside `rsf.ai`'s (`prefabs-<build>.jsonl` →
/// `livestock-<build>.jsonl`, both written by ai-prefab-states).
pub(in crate::animal::brain) fn records_path(ai: &super::super::AiConvars) -> Option<PathBuf> {
    if let Some(p) = &ai.livestock {
        return Some(p.clone());
    }
    let p = ai.prefabs.as_ref()?;
    let name = p.file_name()?.to_str()?.strip_prefix("prefabs-")?;
    Some(p.with_file_name(format!("livestock-{name}")))
}
