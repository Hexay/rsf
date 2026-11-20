//! HBHFSensor's and PressurePad's `PlayerDetectionTrigger` (HBHF: a 13 m sphere on the prefab
//! root, Player layer; pad: a box over the plate) and HBHF's
//! `CountDetectedPlayers` for rsf-io's detector port. Membership is re-tested each Network run,
//! as `craft::workbench::update_triggers` does.

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use rsf_io::kind::Kind;
use rsf_physics::layers::mask::SERVER_PLAYERS;
use rsf_physics::{Obb, QueryFilter, Volume, v3};

use super::IoState;
use crate::entity::bounds::{closest_point, rotation_of};
use crate::entity::player::{Player, flags};
use crate::entity::{Networkable, Transform};
use crate::physics::Physics;

/// The trigger's SphereCollider radius (hbhfsensor.deployed.prefab `DetectionTrigger`, client
/// bundles of 26139947; not in truth components.json).
const TRIGGER_RADIUS: f32 = 13.0;

/// pressurepad.deployed.prefab's `trigger` BoxCollider (centre y 0.25, 0.918 × 0.5 × 0.918) and
/// its PlayerDetectionTrigger `interestLayers` (AI, Vehicle World, Player Server; client bundles).
const PAD_CENTER_Y: f32 = 0.25;
const PAD_HALF: [f32; 3] = [0.459, 0.25, 0.459];
const PAD_LAYERS: i32 = 165_888;

/// `myTrigger.entityContents` per sensor net id: the players' net ids.
#[derive(Resource, Default)]
pub struct DetectorTriggers(pub BTreeMap<u64, Vec<u64>>);

#[derive(Clone, Copy)]
enum Sensor {
    Hbhf,
    Pad,
    Laser,
}

fn sensors(world: &World) -> Vec<(u64, Entity, Sensor)> {
    let Some(s) = world.get_resource::<IoState>() else { return Vec::new() };
    s.io.nodes
        .of(|k| matches!(k, Kind::Hbhf(_) | Kind::PressurePad(_) | Kind::Laser))
        .filter_map(|n| {
            let kind = match n.kind {
                Kind::Hbhf(_) => Sensor::Hbhf,
                Kind::PressurePad(_) => Sensor::Pad,
                Kind::Laser => Sensor::Laser,
                _ => return None,
            };
            Some((n.id, *s.ents.get(&n.id)?, kind))
        })
        .collect()
}

/// The sensor's trigger volume and interest layers.
fn trigger(world: &World, e: Entity, sensor: Sensor) -> Option<(Volume, i32)> {
    let p: rsf_physics::Vec3 = world.get::<Transform>(e)?.position.into();
    match sensor {
        Sensor::Hbhf => Some((Volume::Sphere { center: p, radius: TRIGGER_RADIUS }, SERVER_PLAYERS)),
        Sensor::Laser => Some((super::laser::trigger(world, e)?, super::laser::INTEREST_LAYERS)),
        Sensor::Pad => {
            let rotation = rotation_of(world, e);
            let half = v3(PAD_HALF[0], PAD_HALF[1], PAD_HALF[2]);
            Some((Volume::Box(Obb { center: p + rotation.rotate(v3(0.0, PAD_CENTER_Y, 0.0)), rotation, half }), PAD_LAYERS))
        }
    }
}

/// port: TriggerBase.OnEntityEnter (PlayerDetectionTrigger) — first one in:
/// the detector's `OnObjects`; last one out: `OnEmpty`.
/// port: TriggerBase.OnEntityLeave
#[crate::probe::hit]
pub fn update_triggers(world: &mut World) {
    let list = sensors(world);
    if list.is_empty() && world.get_resource::<DetectorTriggers>().is_none_or(|t| t.0.is_empty()) {
        return;
    }
    let phys = world.resource::<Physics>().clone();
    let mut trig = world.remove_resource::<DetectorTriggers>().unwrap_or_default();
    trig.0.retain(|id, _| list.iter().any(|(s, _, _)| s == id));
    let mut changes = Vec::new();
    for (id, e, sensor) in list {
        let Some((volume, mask)) = trigger(world, e, sensor) else { continue };
        let mut now = phys.world.overlap_owners(&volume, &QueryFilter::mask(mask));
        now.sort_unstable();
        now.dedup();
        let (had, has) = (trig.0.get(&id).is_some_and(|v| !v.is_empty()), !now.is_empty());
        if had != has {
            changes.push((id, has));
        }
        trig.0.insert(id, now);
    }
    world.insert_resource(trig);
    for (id, has) in changes {
        super::queues::with_env(world, |io, env| rsf_io::detector::on_contents(io, env, id, has));
    }
}

/// port: HBHFSensor.CountDetectedPlayers — awake players in the trigger, filtered by the
/// sensor's authorized/others flags against its privilege, seen from 0.1 m in front of it and
/// seeing 0.5 m past their closest point back.
#[crate::probe::hit]
pub fn count_detected_players(world: &World, ents: &BTreeMap<u64, Entity>, id: u64) -> i32 {
    let Some(&e) = ents.get(&id) else { return 0 };
    let inside = world.get_resource::<DetectorTriggers>().and_then(|t| t.0.get(&id)).cloned().unwrap_or_default();
    if inside.is_empty() {
        return 0;
    }
    let s = world.resource::<IoState>();
    let n = s.io.n(id);
    let (others, authed_too) = (n.has(rsf_io::graph::RESERVED4), n.has(rsf_io::graph::RESERVED3));
    let range = match &n.kind {
        Kind::Hbhf(h) => h.range as f32,
        _ => return 0,
    };
    let Some(pos) = world.get::<Transform>(e).map(|t| rsf_physics::Vec3::from(t.position)) else { return 0 };
    let eye = pos + rotation_of(world, e).rotate(v3(0.0, 0.0, 1.0)) * 0.1;
    let players: BTreeMap<u64, Entity> = world
        .iter_entities()
        .filter(|r| r.contains::<Player>())
        .filter_map(|r| Some((r.get::<Networkable>()?.id.0, r.id())))
        .collect();
    // GetPrivilege runs once, on the first awake player
    let mut privilege: Option<Option<Entity>> = None;
    let mut count = 0;
    for pid in inside {
        let Some(&pe) = players.get(&pid) else { continue };
        let Some(pl) = world.get::<Player>(pe) else { continue };
        if crate::combat::state::is_dead(world, pe) || pl.flags & flags::SLEEPING != 0 {
            continue;
        }
        let tc = *privilege.get_or_insert_with(|| crate::privilege::decay::entity_privilege(world, e));
        let authed = tc
            .and_then(|tc| world.get::<crate::privilege::cupboard::Privilege>(tc))
            .is_some_and(|p| p.is_authed(pl.userid));
        if (authed && !authed_too) || (!authed && !others) {
            continue;
        }
        let near = closest_point(world, pe, eye);
        let past = near + rsf_physics::math::unity::normalized_managed(near - eye) * 0.5;
        if crate::entity::guards::visible_from(world, pe, eye, near, range) && crate::entity::guards::can_see(world, pe, near, past) {
            count += 1;
        }
    }
    count
}
