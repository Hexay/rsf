//! HBHFSensor's, PressurePad's and LaserDetector's `PlayerDetectionTrigger` (`myTrigger`'s truth
//! record, `trigger_port::prefab_trigger`) and HBHF's
//! `CountDetectedPlayers` for rsf-io's detector port. Membership is re-tested each Network run,
//! as `craft::workbench::update_triggers` does.

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use rsf_io::kind::Kind;
use rsf_physics::{QueryFilter, v3};

use super::IoState;
use crate::entity::bounds::{closest_point, rotation_of};
use crate::entity::player::{Player, flags};
use crate::entity::{Networkable, Transform};
use crate::physics::Physics;

pub const MY_TRIGGER: &str = "myTrigger";

/// `myTrigger.entityContents` per sensor net id: the players' net ids.
#[derive(Resource, Default)]
pub struct DetectorTriggers(pub BTreeMap<u64, Vec<u64>>);

fn sensors(world: &World) -> Vec<(u64, Entity)> {
    let Some(s) = world.get_resource::<IoState>() else { return Vec::new() };
    s.io.nodes
        .of(|k| matches!(k, Kind::Hbhf(_) | Kind::PressurePad(_) | Kind::Laser))
        .filter_map(|n| Some((n.id, *s.ents.get(&n.id)?)))
        .collect()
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
    trig.0.retain(|id, _| list.iter().any(|(s, _)| s == id));
    let mut changes = Vec::new();
    for (id, e) in list {
        let Some((volume, mask)) = crate::entity::trigger_port::prefab_trigger(world, e, MY_TRIGGER) else { continue };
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

/// port: BaseEntity.ForceUpdateTriggers (`MovePosition`'s) for the detection triggers: the ones `player` no
/// longer overlaps leave, then the newly overlapped ones enter (a teleport onto a pressure pad).
#[crate::probe::hit]
pub fn force_update(world: &mut World, player: Entity, enter: bool, exit: bool) {
    let Some(me) = world.get::<Networkable>(player).map(|n| n.id.0).filter(|_| world.get::<Player>(player).is_some()) else { return };
    let list = sensors(world);
    if list.is_empty() {
        return;
    }
    let phys = world.resource::<Physics>().clone();
    let (mut left, mut entered) = (Vec::new(), Vec::new());
    for (id, e) in list {
        let Some((volume, mask)) = crate::entity::trigger_port::prefab_trigger(world, e, MY_TRIGGER) else { continue };
        let now = phys.world.overlap_owners(&volume, &QueryFilter::mask(mask)).contains(&me);
        let had = world.get_resource::<DetectorTriggers>().and_then(|t| t.0.get(&id)).is_some_and(|v| v.contains(&me));
        match (had, now) {
            (true, false) if exit => left.push(id),
            (false, true) if enter => entered.push(id),
            _ => {}
        }
    }
    for (id, has) in left.into_iter().map(|id| (id, false)).chain(entered.into_iter().map(|id| (id, true))) {
        let mut trig = world.get_resource_or_init::<DetectorTriggers>();
        let inside = trig.0.entry(id).or_default();
        let was_empty = inside.is_empty();
        if has {
            inside.push(me);
            inside.sort_unstable();
        } else {
            inside.retain(|&p| p != me);
        }
        if was_empty != inside.is_empty() {
            super::queues::with_env(world, |io, env| rsf_io::detector::on_contents(io, env, id, has));
        }
    }
}

/// port: HBHFSensor.CountDetectedPlayers — awake players in the trigger, filtered by the
/// sensor's authorized/others flags against its privilege, seen from 0.1 m in front of it and
/// seeing 0.5 m past their closest point back.
#[crate::probe::hit]
pub fn count_detected_players(world: &World, ents: &super::Ents, id: u64) -> i32 {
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
