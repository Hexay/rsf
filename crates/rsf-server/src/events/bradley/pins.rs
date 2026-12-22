//! Vanilla's Bradley hull poses (probe.jsonl): `BradleyAPC.FixedUpdate` records (transform and
//! velocity as PhysX left them before the step) and `BradleyAPC.LateUpdate` records (the frame's
//! interpolated transform: the body interpolates). The n-th Bradley ours spawns takes the n-th
//! recorded body; its k-th fixed step reads FixedUpdate record k and leaves record k+1 (the step's
//! physics); frame k after the spawn frame reads LateUpdate record k (k − 1 for a launch-site
//! spawn) before `Update` (Unity applies interpolation then, so `Update` and `LateUpdate` both
//! see it).

use std::io::BufRead;

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3, quat, v3};

use super::Bradley;

const FIXED: &str = "BradleyAPC.FixedUpdate";
const LATE: &str = "BradleyAPC.LateUpdate";

#[derive(Debug, Clone, Copy)]
pub struct Pose {
    pub pos: PVec3,
    pub rot: Quat,
    pub vel: PVec3,
}

#[derive(Debug, Default)]
struct Body {
    ent: u64,
    fixed: Vec<Pose>,
    late: Vec<Pose>,
    /// Each record's pins'-clock time (a replay's `pt`; empty in a world check).
    fixed_at: Vec<f64>,
    late_at: Vec<f64>,
}

#[derive(Resource, Debug, Default)]
pub struct BradleyPins {
    bodies: Vec<Body>,
    assigned: usize,
}

#[derive(Component, Debug, Clone, Copy)]
struct Cursor {
    body: usize,
    fixed: usize,
    late: usize,
    /// The `fixed` record the colliders stand at.
    placed: Option<usize>,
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

impl BradleyPins {
    /// The run's records, streamed (none: `None`).
    pub fn load(probe_jsonl: &std::path::Path) -> Option<Self> {
        let file = std::fs::File::open(probe_jsonl).ok()?;
        let lines = std::io::BufReader::new(file).lines().map_while(Result::ok).filter(|l| l.contains(FIXED) || l.contains(LATE));
        Self::from_records(lines.filter_map(|l| serde_json::from_str(&l).ok()))
    }

    /// From probe records in file order (`rsf.pins` `bradley`: tools/replay `probe_bradley.rs`);
    /// other functions' records are skipped.
    pub fn from_records(records: impl IntoIterator<Item = serde_json::Value>) -> Option<Self> {
        let mut bodies: Vec<Body> = Vec::new();
        for r in records {
            if r["fn"] != FIXED && r["fn"] != LATE {
                continue;
            }
            let (Some(ent), v) = (r["ent"].as_u64(), &r["v"]) else { continue };
            let (Some(p), Some(q)) = (arr::<3>(&v["this.transform.position"]), arr::<4>(&v["this.transform.rotation"])) else { continue };
            let vel = arr::<3>(&v["this.myRigidBody.linearVelocity"]).map_or(PVec3::ZERO, |l| v3(l[0], l[1], l[2]));
            let pose = Pose { pos: v3(p[0], p[1], p[2]), rot: quat(q[0], q[1], q[2], q[3]), vel };
            let i = match bodies.iter().position(|b| b.ent == ent) {
                Some(i) => i,
                None => {
                    bodies.push(Body { ent, ..Default::default() });
                    bodies.len() - 1
                }
            };
            let b = &mut bodies[i];
            if r["fn"] == FIXED {
                b.fixed.push(pose);
                b.fixed_at.extend(r["pt"].as_f64());
            } else {
                b.late.push(pose);
                b.late_at.extend(r["pt"].as_f64());
            }
        }
        for b in &mut bodies {
            if b.late_at.len() != b.late.len() {
                b.late_at.clear();
            }
            if b.fixed_at.len() != b.fixed.len() {
                b.fixed_at.clear();
            }
        }
        (!bodies.is_empty()).then_some(BradleyPins { bodies, assigned: 0 })
    }
}

fn cursor(world: &mut World, e: Entity) -> Option<Cursor> {
    if let Some(c) = world.get::<Cursor>(e).copied() {
        return Some(c);
    }
    // LateUpdate record 0 is the spawn frame's, unless the spawn ran in LateUpdate itself (the
    // launch site's InvokeHandler): Unity's first LateUpdate is then the next frame's
    let late = usize::from(world.get::<super::spawner::LaunchSpawned>(e).is_none());
    let mut pins = world.get_resource_mut::<BradleyPins>()?;
    let c = Cursor { body: pins.assigned, fixed: 0, late, placed: None };
    pins.assigned += 1;
    world.entity_mut(e).insert(c);
    Some(c)
}

fn pose(world: &World, c: Cursor, fixed: bool, k: usize) -> Option<Pose> {
    let b = world.get_resource::<BradleyPins>()?.bodies.get(c.body)?;
    if fixed { b.fixed.get(k) } else { b.late.get(k) }.copied()
}

fn set(b: &mut Bradley, p: &Pose, vel: bool) {
    b.pos = p.pos;
    b.rot = p.rot;
    if vel {
        b.vel = p.vel;
    }
}

/// How many of the body's records (`at`: their times) the pins' clock has reached; `None` untimed.
fn reached(world: &World, c: Cursor, at: impl Fn(&Body) -> &Vec<f64>) -> Option<usize> {
    let now = crate::populate::pinned::clock(world)?;
    let at = at(world.get_resource::<BradleyPins>()?.bodies.get(c.body)?);
    (!at.is_empty()).then(|| at.partition_point(|&t| t <= now))
}

/// The step's pose from the pins; false when nothing pins this Bradley.
pub fn take(world: &mut World, e: Entity, b: &mut Bradley) -> bool {
    let Some(c) = cursor(world, e) else { return false };
    let Some(p) = pose(world, c, true, c.fixed) else { return false };
    set(b, &p, true);
    world.entity_mut(e).insert(Cursor { placed: Some(c.fixed), ..c });
    true
}

/// The body's pose as the last step's physics left it, where its colliders stay while the
/// transform interpolates up to it: the record the next step will read (with record times the
/// first one after the pins' clock). False when they already stand there.
pub fn take_body(world: &mut World, e: Entity, b: &mut Bradley) -> bool {
    let Some(c) = cursor(world, e) else { return false };
    let k = reached(world, c, |b| &b.fixed_at).unwrap_or(c.fixed);
    if c.placed == Some(k) {
        return false;
    }
    let Some(p) = pose(world, c, true, k) else { return false };
    set(b, &p, false);
    world.entity_mut(e).insert(Cursor { placed: Some(k), ..c });
    true
}

/// After the step: the next record (the step's physics).
pub fn advance(world: &mut World, e: Entity, b: &mut Bradley) {
    let Some(mut c) = world.get::<Cursor>(e).copied() else { return };
    c.fixed += 1;
    world.entity_mut(e).insert(c);
    if let Some(p) = pose(world, c, true, c.fixed) {
        set(b, &p, true);
    }
}

/// The frame's interpolated pose for `LateUpdate`: record k in frame k, or with record times (a
/// replay, whose frames are not vanilla's) the last record at or before the pins' clock.
pub fn take_late(world: &mut World, e: Entity, b: &mut Bradley) {
    let Some(mut c) = cursor(world, e) else { return };
    let k = match reached(world, c, |b| &b.late_at) {
        Some(0) => return,
        Some(n) => n - 1,
        None => c.late,
    };
    if let Some(p) = pose(world, c, false, k) {
        set(b, &p, false);
    }
    c.late = k + 1;
    world.entity_mut(e).insert(c);
}

/// The pose in the frame that kills the hull, which leaves no `LateUpdate` record. Unity writes each frame's
/// transform as `lerp(last step, next step, (Time.time - fixedTime) / step)`, and the next step's `FixedUpdate`
/// never comes: the same line runs through the last step's pose and the last `LateUpdate`'s.
/// TODO(exact): Unity lerps on the double `Time.time`; the capture has it as f32 (~2 ulp of position).
/// TODO(exact): killed in its step's first frame, the hull keeps the last record's pose.
pub fn death_pose(world: &World, e: Entity, b: &mut Bradley) {
    let Some((step, late, t)) = dying_frame(world, e) else { return };
    b.pos = crate::math::unity::native_vec::lerp_native(step.pos, late.pos, t);
    b.rot = crate::math::unity::lerp_unclamped(step.rot, late.rot, t);
}

/// The last step's pose, the last `LateUpdate`'s, and how far the frame after it is along from the one to the other.
fn dying_frame(world: &World, e: Entity) -> Option<(Pose, Pose, f32)> {
    const STEP: f64 = crate::clocks::fixed::FIXED_DT;
    let body = world.get_resource::<BradleyPins>()?.bodies.get(world.get::<Cursor>(e)?.body)?;
    let clocks = &world.get_resource::<crate::gather::pins::SpawnPins>()?.clocks;
    let phase = crate::weapons::body_pins::recorded_phase(world)?;
    let seen = clocks.frame_origin? + body.late_at.last()?;
    let frames = crate::clocks::grid::recorded(clocks);
    let k = frames.partition_point(|f| f.0 <= seen);
    let (last, dying) = (frames.get(k.checked_sub(1)?)?.0, frames.get(k)?.0);
    let step = ((dying - phase) / STEP).floor() * STEP + phase;
    // ours can die before vanilla's hull does: its records then still hold
    let alive = crate::clocks::frames::vanilla_now(world)? <= last;
    (!alive && last > step).then_some((*body.fixed.last()?, *body.late.last()?, (dying - step) as f32 / (last - step) as f32))
}

/// The hull's pose into its transform (the pinned rotation stored as is).
pub fn write_pose(world: &mut World, e: Entity) {
    let Some((pos, rot)) = world.get::<Bradley>(e).map(|b| (b.pos, b.rot)) else { return };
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
