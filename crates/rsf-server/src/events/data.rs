//! truth events.json (tools/truth EventDump): the world's `EventSchedule`s in `allEvents` order
//! and the Rigidbody of the event entities whose fall the server steps.

use std::collections::HashMap;

use serde::Deserialize;

fn bits(s: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(s, 16).unwrap_or(0))
}

#[derive(Debug, Clone, Deserialize)]
pub struct TriggeredEvent {
    #[serde(rename = "type")]
    pub ty: String,
    #[serde(rename = "targetPrefab", default)]
    pub target_prefab: Option<String>,
    #[serde(rename = "shouldBroadcastSpawn", default)]
    pub should_broadcast_spawn: bool,
    #[serde(rename = "notificationType", default)]
    pub notification_type: i32,
}

#[derive(Debug, Clone, Deserialize)]
struct RawSchedule {
    name: String,
    #[serde(rename = "type")]
    ty: String,
    key: String,
    enabled: bool,
    #[serde(rename = "minHours")]
    min_hours: String,
    #[serde(rename = "maxHours")]
    max_hours: String,
    events: Vec<TriggeredEvent>,
}

/// One `EventSchedule` prefab.
#[derive(Debug, Clone)]
pub struct ScheduleDef {
    /// `GetName()`: the prefab's file name (`event_airdrop`).
    pub name: String,
    /// `EventSchedule`, `EventScheduleDynamicTickrate` or `EventScheduleWipeOffset`.
    pub ty: String,
    pub key: String,
    pub enabled: bool,
    pub min_hours: f32,
    pub max_hours: f32,
    pub events: Vec<TriggeredEvent>,
}

#[derive(Debug, Clone, Deserialize)]
struct RawCollider {
    #[serde(rename = "type")]
    ty: String,
    #[serde(default)]
    center: Vec<String>,
    #[serde(default)]
    size: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct RawBody {
    mass: String,
    drag: String,
    #[serde(rename = "centerOfMass", default)]
    center_of_mass: Vec<String>,
    #[serde(default)]
    colliders: Vec<RawCollider>,
}

/// A Rigidbody's mass and drag, its first `BoxCollider` (center, size) in root space, and the
/// spawned body's `centerOfMass` (the box's centre when not dumped).
#[derive(Debug, Clone, Copy)]
pub struct BodyDef {
    pub mass: f32,
    pub drag: f32,
    pub box_center: [f32; 3],
    pub box_size: [f32; 3],
    pub center_of_mass: [f32; 3],
}

/// A dumped body record (events.json `bodies` shape, also truth ch47.json `crate`).
pub fn body_def(v: &serde_json::Value) -> Option<BodyDef> {
    RawBody::deserialize(v).ok().map(RawBody::into_def)
}

fn v3(v: &[String]) -> [f32; 3] {
    [0, 1, 2].map(|i| v.get(i).map_or(0.0, |s| bits(s)))
}

impl RawBody {
    fn into_def(self) -> BodyDef {
        let b = self.colliders.iter().find(|c| c.ty == "BoxCollider");
        let box_center = b.map_or([0.0; 3], |c| v3(&c.center));
        BodyDef {
            mass: bits(&self.mass),
            drag: bits(&self.drag),
            box_center,
            box_size: b.map_or([0.0; 3], |c| v3(&c.size)),
            center_of_mass: if self.center_of_mass.len() == 3 { v3(&self.center_of_mass) } else { box_center },
        }
    }
}

#[derive(Deserialize)]
struct Raw {
    schedules: Vec<RawSchedule>,
    #[serde(default)]
    bodies: HashMap<String, RawBody>,
}

#[derive(bevy_ecs::prelude::Resource, Debug, Clone, Default)]
pub struct EventData {
    pub schedules: Vec<ScheduleDef>,
    /// By lowercase prefab path.
    pub bodies: HashMap<String, BodyDef>,
}

impl EventData {
    pub fn from_json(text: &str) -> Result<Self, String> {
        let raw: Raw = serde_json::from_str(text).map_err(|e| format!("events.json: {e}"))?;
        let schedules = raw
            .schedules
            .into_iter()
            .map(|s| ScheduleDef {
                name: s.name,
                ty: s.ty,
                key: s.key,
                enabled: s.enabled,
                min_hours: bits(&s.min_hours),
                max_hours: bits(&s.max_hours),
                events: s.events,
            })
            .collect();
        let bodies = raw.bodies.into_iter().map(|(k, b)| (k.to_lowercase(), b.into_def())).collect();
        Ok(Self { schedules, bodies })
    }
}
