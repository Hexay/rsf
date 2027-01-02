//! Diagnostic: each contact pair of the bodies whose uids `RSF_PX_TRACE_UIDS` lists (comma
//! separated), after every step, on target `physx_trace`. Needs the shim's `RSF_PX_CONTACTS=1`.

use std::sync::OnceLock;

use bevy_ecs::prelude::*;

use super::{PhysxBody, Scene};
use crate::entity::Networkable;

/// `PxPairFlag::eNOTIFY_TOUCH_FOUND`
const TOUCH_FOUND: u32 = 0x4;

fn traced() -> &'static [u64] {
    static UIDS: OnceLock<Vec<u64>> = OnceLock::new();
    UIDS.get_or_init(|| {
        let on = std::env::var("RSF_PX_CONTACTS").is_ok_and(|v| v == "1");
        let list = std::env::var("RSF_PX_TRACE_UIDS").unwrap_or_default();
        if on { list.split(',').filter_map(|s| s.trim().parse().ok()).collect() } else { Vec::new() }
    })
}

/// After a step ending at `now`: one line per pair touching a traced body (partner, points, the
/// deepest separation and its point and normal).
pub(super) fn log_step(world: &mut World, now: f32) {
    if traced().is_empty() {
        return;
    }
    let mut bodies: Vec<(u64, i32)> = world
        .query::<(&Networkable, &PhysxBody)>()
        .iter(world)
        .filter_map(|(n, b)| match *b {
            PhysxBody::Live { id, .. } if traced().contains(&n.id.0) => Some((n.id.0, i32::try_from(id).ok()?)),
            _ => None,
        })
        .collect();
    let Some(s) = world.get_non_send::<Scene>() else { return };
    for c in s.cars.iter().filter(|c| traced().contains(&c.uid)) {
        let ids = [Some(c.id), c.door.as_ref().map(|d| d.id)];
        bodies.extend(ids.into_iter().flatten().filter_map(|id| Some((c.uid, i32::try_from(id).ok()?))));
    }
    let pairs = s.world.contacts();
    for (uid, id) in bodies {
        for p in pairs.iter().filter(|p| p.a == id || p.b == id) {
            let other = if p.a == id { p.b } else { p.a };
            let owner = super::entity_actors::owner_uid(&s.cells, other).map_or_else(|| "map/terrain".to_string(), |u| format!("uid {u}"));
            let deepest = p.points.iter().min_by(|x, y| x[6].total_cmp(&y[6]));
            if p.events & TOUCH_FOUND != 0
                && let Some(info) = u32::try_from(-1 - other).ok().and_then(|i| s.world.static_info(i))
            {
                tracing::debug!(target: "physx_trace", "touches static {other}: pose p {:?} q {:?} mesh scale {:?} bounds {:?}", &info[..3], &info[3..7], &info[19..], &info[7..13]);
            }
            for q in &p.points {
                tracing::debug!(target: "physx_trace", "  point {now:.4} {uid} {other} {q:?}");
            }
            match deepest {
                Some(d) => tracing::debug!(target: "physx_trace", "contact {now:.4} uid {uid} vs actor {other} ({owner}) points {} sep {:.4} at {:?} n {:?} events {:#x}", p.points.len(), d[6], &d[0..3], &d[3..6], p.events),
                None => tracing::debug!(target: "physx_trace", "contact {now:.4} uid {uid} vs actor {other} ({owner}) lost events {:#x}", p.events),
            }
        }
    }
}
