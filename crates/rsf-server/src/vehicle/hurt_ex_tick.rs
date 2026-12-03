//! TriggerHurtEx's invokes on a [`super::hurt_ex::Slot`]: `ProcessQueues` and `OnTick`, with
//! `DoDamage`.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, v3};

use super::hurt::HurtState;
use super::hurt_ex::slot_mut;
use super::hurt_ex_fields::{Damage, HurtEx, Kind, hurt_ex, records};
use crate::combat::hit::HitInfo;
use crate::entity::Networkable;
use crate::truth::StringPool;

/// port: TriggerHurtEx.DoDamage
#[crate::probe::hit]
fn do_damage(world: &mut World, host: Entity, at: Vec3, e: Entity, d: &Damage, multiply: f32) {
    if !d.types.is_empty() && world.get::<Networkable>(e).is_some() {
        let point_end = crate::entity::bounds::position(world, e).unwrap_or_default();
        let mut info = HitInfo { initiator: Some(host), did_hit: true, point_start: at, point_end, ..Default::default() };
        info.damage_types.add(&d.types);
        info.damage_types.scale_all(multiply);
        if d.simple {
            crate::combat::hurt_call::hurt_info(world, e, &mut info);
        } else {
            crate::melee::on_attacked(world, e, &mut info);
        }
    }
    if let Some(fx) = &d.effect {
        let closest = world.resource::<StringPool>().get("closest");
        crate::combat::effects::run_on(world, fx, e, closest, at, v3(0.0, 1.0, 0.0), 0, 0);
    }
}

/// port: TriggerHurtEx.ProcessQueues
#[crate::probe::hit]
fn process_queues(world: &mut World, host: Entity, i: usize, f: &HurtEx) {
    let Some((add, leave)) = slot_mut(world, host, i).map(|mut s| (std::mem::take(&mut s.add), std::mem::take(&mut s.leave))) else { return };
    for e in add {
        if !crate::entity::is_valid(world, Some(e)) {
            continue;
        }
        if f.enabled {
            do_damage(world, host, f.at, e, &f.enter, 1.0);
        }
        let pos = crate::entity::bounds::position(world, e).unwrap_or_default();
        if let Some(mut s) = slot_mut(world, host, i) {
            s.info.enter(e, pos);
        }
    }
    for e in leave {
        if !crate::entity::is_valid(world, Some(e)) {
            continue;
        }
        if f.enabled {
            do_damage(world, host, f.at, e, &f.leave, 1.0);
        }
        if let Some(mut s) = slot_mut(world, host, i) {
            s.info.retain(|p| p != e);
        }
    }
}

/// port: TriggerHurtEx.OnTick
#[crate::probe::hit]
fn on_tick(world: &mut World, host: Entity, i: usize, f: &HurtEx) {
    process_queues(world, host, i, f);
    // OnTick copies `entityInfo` in the dictionary's order.
    let Some(list) = slot_mut(world, host, i).map(|s| s.info.iter().collect::<Vec<_>>()) else { return };
    for (e, last) in list {
        if !crate::entity::is_valid(world, Some(e)) {
            continue;
        }
        let pos = crate::entity::bounds::position(world, e).unwrap_or_default();
        let magnitude = crate::math::unity::magnitude(pos - last);
        if magnitude > 0.01 {
            if let Some(mut s) = slot_mut(world, host, i) {
                s.info.set(e, pos);
            }
            if f.enabled {
                do_damage(world, host, f.at, e, &f.on_move, magnitude);
            }
        }
        if f.enabled {
            do_damage(world, host, f.at, e, &f.timer, f.repeat_rate);
        }
    }
}

/// The HurtEx invokes due this frame: `ProcessQueues` (0.1 s after an enter or leave), then the
/// repeating `OnTick`. Runs after `hurt::ticks`; a replay step between vanilla's frames holds them.
pub fn ticks(world: &mut World) {
    if crate::clocks::grid::between_frames(world) {
        return;
    }
    let now = crate::determinism::start::time(world);
    let mut busy: Vec<(u64, Entity)> = world
        .query::<(Entity, &Networkable, &HurtState)>()
        .iter(world)
        .filter(|(_, _, s)| s.1.iter().any(|x| x.process_at.is_some() || x.next_tick.is_some()))
        .map(|(e, n, _)| (n.id.0, e))
        .collect();
    busy.sort_unstable();
    for (_, host) in busy {
        let count = world.get::<HurtState>(host).map_or(0, |s| s.1.len());
        for i in 0..count {
            let Some((Kind::HurtEx { repeat_rate }, process, tick)) = slot_mut(world, host, i).map(|s| (s.kind, s.process_at, s.next_tick)) else { continue };
            let process_due = process.is_some_and(|t| t <= now);
            let tick_due = tick.is_some_and(|t| t <= now);
            if !process_due && !tick_due {
                continue;
            }
            let Some(rec) = records(world, host).get(i).copied() else { continue };
            let f = hurt_ex(world, host, rec);
            if process_due {
                if let Some(mut s) = slot_mut(world, host, i) {
                    s.process_at = None;
                }
                process_queues(world, host, i, &f);
            }
            if let Some(due) = tick.filter(|_| tick_due) {
                if let Some(mut s) = slot_mut(world, host, i) {
                    s.next_tick = Some(crate::entity::invoke_handler::reschedule(now, due, repeat_rate));
                }
                on_tick(world, host, i, &f);
            }
        }
    }
}
