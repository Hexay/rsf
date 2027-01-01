//! The AIRoot's `AIInformationZone` (bradley.json `scientists.zone`, poses local to the hull): the
//! deployed scientists' `VirtualInfoZone`, riding the hull (`npc::brain::overrides`).

use std::sync::Arc;

use serde_json::Value;

use crate::events::heli::data::{bits, rot, vec};
use crate::npc::brain::data::{CoverPoint, MovePoint, Zone};

fn v(p: Option<&Value>) -> [f32; 3] {
    p.and_then(vec).map_or([0.0; 3], |p| [p.x, p.y, p.z])
}

/// Every point counts as active: the truth dump reads `activeInHierarchy` under the prefab's
/// inactive AIRoot. TODO: `SetMovePointTerrainYOnEnable` (move points' y snapped to the terrain
/// when the AIRoot activates).
pub fn parse(z: Option<&Value>) -> Arc<Zone> {
    let Some(z) = z else { return Arc::default() };
    let list = |k: &str| z.get(k).and_then(Value::as_array).into_iter().flatten();
    let f = |p: &Value, k: &str, d: f32| p.get(k).and_then(bits).unwrap_or(d);
    let q = z.get("rotation").and_then(rot).unwrap_or_default();
    Arc::new(Zone {
        source: None,
        position: v(z.get("position")),
        center: v(z.get("boundsCenter")),
        extents: v(z.get("boundsExtents")),
        rotation: [q.x, q.y, q.z, q.w],
        virtual_: z.get("virtual").and_then(Value::as_bool).unwrap_or(true),
        dungeon_wake: false,
        move_points: list("movePoints")
            .map(|p| MovePoint { pos: v(p.get("position")), radius: f(p, "radius", 1.0), wait_time: f(p, "waitTime", 0.0), look_at: Vec::new(), active: true, gone: false })
            .collect(),
        cover_points: list("coverPoints")
            .map(|p| {
                let q = p.get("rotation").and_then(rot).unwrap_or_default();
                CoverPoint { pos: v(p.get("position")), forward: rsf_ai::math::rotate([q.x, q.y, q.z, q.w], [0.0, 0.0, 1.0]), cover_dot: f(p, "coverDot", 0.5), gone: false }
            })
            .collect(),
        paths: Vec::new(),
        grid: None,
    })
}
