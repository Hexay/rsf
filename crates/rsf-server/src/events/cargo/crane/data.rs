//! The harbor cranes' data: truth cranes.json (tools/truth CraneDump): the pickup crane prefab's
//! fields and `ServerTowerGrab` chain, the container prefab's bounds, the cargo ship's
//! `CargoShipContainerDestination` chains per layout, and each live crane's `Stacks` (its
//! `Vis.Components` spawn points, in their order) and `startForward`. World-dependent.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3, v3};
use serde_json::Value;

use crate::events::heli::data::{bits, chain_of, rot, vec};
use crate::math::unity::transform::Local;

/// One `ContainerStack`: its `RootPoint` world pose and `MaxStackSize`.
#[derive(Debug, Clone, Copy)]
pub struct Stack {
    pub position: PVec3,
    pub rotation: Quat,
    pub max: i32,
}

/// A crane of the dumped world, found by its position.
#[derive(Debug, Clone)]
pub struct LiveCrane {
    pub position: PVec3,
    pub start_forward: PVec3,
    pub stacks: Vec<Stack>,
}

#[derive(Resource, Debug, Clone, Default)]
pub struct CraneData {
    pub lock_time: f32,
    pub max_move_distance: f32,
    pub rotation_speed: f32,
    pub max_stack: i32,
    pub grab_offset: PVec3,
    pub container_prefab: String,
    /// The container prefab's `bounds` (centre, size).
    pub container_bounds: (PVec3, PVec3),
    /// `DressingVariants.Length`
    pub container_variants: i32,
    /// `ServerTowerGrab`'s chain under the crane root (its own local pose last).
    pub tower_grab: Vec<Local>,
    /// HarborCrane's `ArmRoot`, `CraneGrab`, `ArmSupportLower`, `ArmSupportUpper` chains (scene poses).
    pub arm: [Vec<Local>; 4],
    /// `(layout or -1, chain under the ship)` in `GetComponentsInChildren` order.
    pub destinations: Vec<(i32, Vec<Local>)>,
    pub live: Vec<LiveCrane>,
}

fn stack(s: &Value) -> Option<Stack> {
    Some(Stack { position: vec(s.get("position")?)?, rotation: rot(s.get("rotation")?)?, max: s.get("maxStackSize")?.as_i64()? as i32 })
}

fn live(c: &Value) -> Option<LiveCrane> {
    let stacks = c.get("stacks")?.as_array()?.iter().filter_map(stack).collect();
    Some(LiveCrane { position: vec(c.get("position")?)?, start_forward: vec(c.get("startForward")?)?, stacks })
}

impl CraneData {
    pub fn from_json(j: &Value) -> Self {
        let crane = j.get("crane").cloned().unwrap_or(Value::Null);
        let f = |k: &str, d: f32| crane.get(k).and_then(bits).unwrap_or(d);
        let container = j.get("container").cloned().unwrap_or(Value::Null);
        let cv = |k: &str| container.get(k).and_then(vec).unwrap_or(PVec3::ZERO);
        let named = |n: Option<&Value>| n.and_then(Value::as_str).and_then(|n| j.get("transforms")?.get(n)).map(chain_of).unwrap_or_default();
        let tower = named(crane.get("ServerTowerGrab"));
        let base = |k: &str| named(crane.get("$base").and_then(|b| b.get(k)));
        let arm = ["ArmRoot", "CraneGrab", "ArmSupportLower", "ArmSupportUpper"].map(base);
        let arr = |k: &str| j.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
        Self {
            lock_time: f("LockTime", 5.0),
            max_move_distance: f("MaxMoveDistance", 32.0),
            rotation_speed: f("PickedUpObjectRotationSpeed", 30.0),
            max_stack: crane.get("MaxContainerStackSize").and_then(Value::as_i64).unwrap_or(3) as i32,
            grab_offset: crane.get("grabOffset").and_then(vec).unwrap_or(v3(0.0, 19.0, 0.0)),
            container_prefab: crane.get("ContainerPrefab").and_then(Value::as_str).unwrap_or_default().to_owned(),
            container_bounds: (cv("boundsCenter"), cv("boundsSize")),
            container_variants: container.get("variants").and_then(Value::as_i64).unwrap_or(0) as i32,
            tower_grab: tower,
            arm,
            destinations: arr("destinations")
                .iter()
                .map(|d| (d.get("$layout").and_then(Value::as_i64).unwrap_or(-1) as i32, d.get("$chain").map(chain_of).unwrap_or_default()))
                .collect(),
            live: arr("live").iter().filter_map(live).collect(),
        }
    }

    /// The dumped crane at `pos` (a map entity keeps its placement).
    pub fn live_at(&self, pos: PVec3) -> Option<&LiveCrane> {
        self.live.iter().find(|c| (c.position - pos).length_squared() < 1e-4)
    }
}

/// Startup: `<truth>/cranes.json` (empty without it: cranes keep no stacks and never move).
pub fn install(world: &mut World) {
    let path = world.resource::<crate::config::ServerConfig>().truth.join("cranes.json");
    let data = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string()));
    match data {
        Ok(j) => world.insert_resource(CraneData::from_json(&j)),
        Err(e) => {
            tracing::debug!("cranes: {}: {e}", path.display());
            world.insert_resource(CraneData::default());
        }
    }
}
