//! `+rsf.savecheck <out.tsv>` (off by default): before each save, every kept `_SaveCache` against
//! the entity serialized now. A row per field that differs: vanilla changes that field without an
//! `InvalidateNetworkCache` too, or ours misses one. See docs/server/PERSISTENCE.md § Save cache.

use std::io::Write as _;
use std::path::Path;

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;
use rsf_proto::{Limits, Message};

use super::{boot_cache, compare};
use crate::entity::save::SaveInfo;
use crate::entity::stream::{Written, to_stream};

/// Appends this save's rows when `rsf.savecheck` is set; the fields that differ, by type, go to the log.
pub fn run(world: &World) {
    let Some(path) = world.get_resource::<crate::ServerConfig>().and_then(|c| c.save_check.clone()) else { return };
    let report = report(world);
    let at = world.resource::<crate::sim::SimTime>().seconds();
    if let Err(e) = append(&path, at, &report) {
        tracing::warn!("savecheck: {}: {e}", path.display());
    }
    let equal: usize = report.byte_equal.values().sum();
    tracing::info!("savecheck: {} kept, {equal} fresh, {} stale", report.a_count, report.differ.len());
}

/// Every kept cache (a) against a serialization now (b).
pub fn report(world: &World) -> compare::Report {
    let clock = world.resource::<crate::sim::SimTime>();
    let info = SaveInfo::disk(clock.seconds(), clock.frame);
    let decode = |b: &[u8]| ProtoEntity::decode(b, Limits::NONE).ok();
    let (kept, fresh): (Vec<_>, Vec<_>) = boot_cache::live(world)
        .into_iter()
        .filter_map(|e| {
            let kept = boot_cache::kept(world, e)?;
            let mut now = Written::default();
            to_stream(world, e, &mut now, info);
            Some((decode(&kept)?, decode(&now.0)?))
        })
        .unzip();
    let prefabs = world.get_resource::<crate::truth::Prefabs>();
    compare::compare(&kept, &fresh, |p| {
        prefabs.and_then(|t| t.get(p)).and_then(|i| i.chain.first().cloned()).unwrap_or_else(|| p.to_string())
    })
}

fn append(path: &Path, at: f32, r: &compare::Report) -> std::io::Result<()> {
    let mut out = String::new();
    for (uid, ty, fields) in &r.differ {
        for (field, kept, now) in fields {
            let text = |v: &Option<String>| v.clone().unwrap_or_else(|| "-".into());
            out += &format!("{at}\t{uid}\t{ty}\t{field}\t{}\t{}\n", text(kept), text(now));
        }
    }
    std::fs::OpenOptions::new().create(true).append(true).open(path)?.write_all(out.as_bytes())
}
