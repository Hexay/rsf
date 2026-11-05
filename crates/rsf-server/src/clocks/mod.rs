//! World clocks driven by vanilla's frame times and unsaved invoke phases: the bandit-camp auto
//! turrets' idle sweep, monument blockers' decay grace timer, food spoiling in containers, the
//! livestock needs, NPC vending machines' sales countdown and horse decay. A replay runs them on the recording's ticks (`rsf.pins` `clock_ticks`, tools/tap
//! ClockTap); without them (live play, older captures) they stay as loaded. See
//! docs/server/PERSISTENCE.md § Disk form.

mod horse;
pub mod pins;
mod queues;
mod turret;

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, LivestockNeed};
use rsf_proto::generated::unityengine::Vector3;

use crate::entity::{NetId, NetIndex, Networkable};
use crate::gather::pins::SpawnPins;
use crate::truth::Prefabs;
use pins::{ClockPins, Now, due};

fn entity(world: &World, id: u64) -> Option<Entity> {
    world.resource::<NetIndex>().0.get(&NetId(id)).copied()
}

/// The recorded ticks due (Inbound, every frame), oldest first per kind.
pub fn frame(world: &mut World) {
    let now = Now {
        loaded: world.get_resource::<crate::persist::clocks::LoadedAt>().map_or(f32::NEG_INFINITY, |l| l.time),
        game: world.resource::<crate::sim::SimTime>().seconds(),
    };
    let Some(mut c) = world.get_resource_mut::<SpawnPins>().filter(|p| p.clocks.recorded).map(|mut p| std::mem::take(&mut p.clocks))
    else {
        return;
    };
    run(world, &mut c, now);
    world.resource_mut::<SpawnPins>().clocks = c;
}

fn run(world: &mut World, c: &mut ClockPins, now: Now) {
    for (_, id, tick) in due(&mut c.turret, now) {
        let Some(e) = entity(world, id) else { continue };
        let st = c.turrets.entry(id).or_insert_with(|| turret::init(world, e, &tick));
        match tick.dt() {
            Some(dt) => turret::idle_tick(world, e, st, &tick, dt),
            None => turret::send_aim_dir(world, e, st),
        }
    }
    for (_, id, tick) in due(&mut c.decay, now) {
        let (Some(e), Some(dt)) = (entity(world, id), tick.dt()) else { continue };
        let loaded = world.get::<crate::entity::saved::Restored>(e).and_then(|r| r.0.monument_blocker.as_deref()).map_or(0.0, |m| m.grace_period_timer);
        queues::decay_tick(c.grace.entry(id).or_insert(loaded), dt);
    }
    let jobs: Vec<(u64, f32)> = due(&mut c.spoil, now).into_iter().filter_map(|(_, uid, t)| Some((uid, t.dt()?))).collect();
    queues::spoil(world, &jobs);
    for (_, id, tick) in due(&mut c.needs, now) {
        let (Some(e), Some(dt)) = (entity(world, id), tick.dt()) else { continue };
        let Some(f) = world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)).and_then(|p| p.fields.livestock) else {
            continue;
        };
        let needs = c.animals.entry(id).or_insert_with(|| queues::loaded_needs(world, e));
        queues::tick_needs(needs, &f, &tick, dt);
    }
    for (_, id, tick) in due(&mut c.vending, now) {
        let (Some(e), Some(dt)) = (entity(world, id), tick.dt()) else { continue };
        let loaded = world.get::<crate::persist::disk::DiskOnly>(e).and_then(|d| d.0.vending_dynamic_pricing.as_deref()).map(|v| v.time_to_next_sales_update);
        let Some(left) = c.sales.get(&id).copied().or(loaded) else { continue };
        c.sales.insert(id, queues::hour_check(left, dt));
    }
    for (_, id, tick) in due(&mut c.horse_decay, now) {
        horse::decay(world, id, &tick);
    }
}

/// The clocks' fields in `e`'s `Save`, once a recorded tick moved them.
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    let (Some(p), Some(n)) = (world.get_resource::<SpawnPins>(), world.get::<Networkable>(e)) else { return };
    let c = &p.clocks;
    if let (Some(t), Some(a)) = (c.turrets.get(&n.id.0), msg.autoturret.as_mut()) {
        a.aim_dir = Vector3 { x: t.aim.x, y: t.aim.y, z: t.aim.z };
    }
    if let (Some(&g), Some(m)) = (c.grace.get(&n.id.0), msg.monument_blocker.as_mut()) {
        m.grace_period_timer = g;
    }
    if let (Some(needs), Some(l)) = (c.animals.get(&n.id.0), msg.livestock_animal.as_mut()) {
        l.needs = needs.iter().map(|&(need_value, need_tick)| LivestockNeed { need_value, need_tick }).collect();
    }
    if let (Some(&left), Some(v)) = (c.sales.get(&n.id.0), msg.vending_dynamic_pricing.as_mut()) {
        v.time_to_next_sales_update = left;
    }
}
