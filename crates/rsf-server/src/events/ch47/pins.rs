//! Vanilla's CH47 body poses, one per fixed step (probe.jsonl's
//! `CH47HelicopterAIController.VehicleFixedUpdate` records: transform and velocities as PhysX left
//! them before the step's update). The n-th CH47 ours spawns takes the n-th recorded body; its k-th
//! fixed step reads record k and leaves record k+1 (the step's physics) for the frame's `Update`.

use std::io::BufRead;

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3, quat, v3};

use super::Ch47;

const FN: &str = "CH47HelicopterAIController.VehicleFixedUpdate";

#[derive(Debug, Clone, Copy)]
pub struct Pose {
    pub pos: PVec3,
    pub rot: Quat,
    pub vel: PVec3,
    pub angvel: PVec3,
}

#[derive(Resource, Debug, Default)]
pub struct Ch47Pins {
    streams: Vec<Vec<Pose>>,
    /// `CalculateOverrideAltitude`'s returns, one per fixed step (its sphere casts' hit points).
    alts: Vec<Vec<f32>>,
    assigned: usize,
}

const ALT_FN: &str = "CH47HelicopterAIController.CalculateOverrideAltitude";

#[derive(Component, Debug, Clone, Copy)]
struct Cursor {
    stream: usize,
    next: usize,
}

fn bits(v: &serde_json::Value) -> Option<f32> {
    u32::from_str_radix(v.as_str()?.trim_start_matches("0x"), 16).ok().map(f32::from_bits)
}

fn arr<const N: usize>(v: &serde_json::Value) -> Option<[f32; N]> {
    let a = v.as_array()?;
    let mut out = [0.0; N];
    for (i, x) in out.iter_mut().enumerate() {
        *x = bits(a.get(i)?)?;
    }
    Some(out)
}

impl Ch47Pins {
    /// The run's records, streamed (none: `None`).
    pub fn load(probe_jsonl: &std::path::Path) -> Option<Self> {
        let file = std::fs::File::open(probe_jsonl).ok()?;
        let mut by_ent: Vec<(u64, Vec<Pose>)> = Vec::new();
        let mut alts: Vec<(u64, Vec<f32>)> = Vec::new();
        for line in std::io::BufReader::new(file).lines().map_while(Result::ok).filter(|l| l.contains(FN) || l.contains(ALT_FN)) {
            let Ok(r) = serde_json::from_str::<serde_json::Value>(&line) else { continue };
            let (Some(ent), v) = (r["ent"].as_u64(), &r["v"]) else { continue };
            if r["fn"] == ALT_FN {
                let Some(ret) = bits(&v["ret"]) else { continue };
                match alts.iter_mut().find(|(id, _)| *id == ent) {
                    Some((_, s)) => s.push(ret),
                    None => alts.push((ent, vec![ret])),
                }
                continue;
            }
            let (Some(p), Some(q), Some(l), Some(a)) = (
                arr::<3>(&v["this.transform.position"]),
                arr::<4>(&v["this.transform.rotation"]),
                arr::<3>(&v["this.rigidBody.linearVelocity"]),
                arr::<3>(&v["this.rigidBody.angularVelocity"]),
            ) else {
                continue;
            };
            let pose = Pose { pos: v3(p[0], p[1], p[2]), rot: quat(q[0], q[1], q[2], q[3]), vel: v3(l[0], l[1], l[2]), angvel: v3(a[0], a[1], a[2]) };
            match by_ent.iter_mut().find(|(id, _)| *id == ent) {
                Some((_, s)) => s.push(pose),
                None => by_ent.push((ent, vec![pose])),
            }
        }
        let alts = by_ent.iter().map(|(id, _)| alts.iter().find(|(a, _)| a == id).map(|(_, s)| s.clone()).unwrap_or_default()).collect();
        (!by_ent.is_empty()).then(|| Ch47Pins { streams: by_ent.into_iter().map(|(_, s)| s).collect(), alts, assigned: 0 })
    }
}

/// This fixed step's recorded `CalculateOverrideAltitude` (read between `take` and `advance`).
pub fn override_altitude(world: &World, e: Entity) -> Option<f32> {
    let c = world.get::<Cursor>(e)?;
    world.get_resource::<Ch47Pins>()?.alts.get(c.stream)?.get(c.next).copied()
}

fn set(h: &mut Ch47, p: &Pose) {
    h.pos = p.pos;
    h.rot = p.rot;
    h.vel = p.vel;
    h.angvel = p.angvel;
}

/// The step's pose from the pins (assigning the next recorded body on the first step); false when
/// nothing pins this CH47.
pub fn take(world: &mut World, e: Entity, h: &mut Ch47) -> bool {
    let cursor = match world.get::<Cursor>(e).copied() {
        Some(c) => c,
        None => {
            let Some(mut pins) = world.get_resource_mut::<Ch47Pins>() else { return false };
            let c = Cursor { stream: pins.assigned, next: 0 };
            pins.assigned += 1;
            world.entity_mut(e).insert(c);
            c
        }
    };
    let Some(p) = world.get_resource::<Ch47Pins>().and_then(|pins| pins.streams.get(cursor.stream)?.get(cursor.next)).copied() else { return false };
    set(h, &p);
    true
}

/// After the step: the next record (the step's physics) for the frame's readers.
pub fn advance(world: &mut World, e: Entity, h: &mut Ch47) {
    let Some(mut c) = world.get::<Cursor>(e).copied() else { return };
    c.next += 1;
    world.entity_mut(e).insert(c);
    if let Some(p) = world.get_resource::<Ch47Pins>().and_then(|pins| pins.streams.get(c.stream)?.get(c.next)).copied() {
        set(h, &p);
    }
}

/// The CH47's pose into its transform (the pinned rotation stored as is) and its riders'.
pub fn write_pose(world: &mut World, e: Entity) {
    let Some((pos, rot)) = world.get::<Ch47>(e).map(|h| (h.pos, h.rot)) else { return };
    // already as Unity stored it: no second normalize
    let stored = crate::entity::bounds::StoredRotation { q: rot, euler: crate::math::unity::euler_angles(rot).into() };
    if let Some(mut tf) = world.get_mut::<crate::entity::Transform>(e) {
        tf.position = pos.into();
        tf.rotation = stored.euler;
    }
    if let Some(mut t) = world.get_mut::<crate::item_physics::net_position::PositionTick>(e) {
        t.changed = true;
    }
    world.entity_mut(e).insert(stored);
}
