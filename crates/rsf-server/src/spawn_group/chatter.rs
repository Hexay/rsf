//! `ScientistNPC` radio chatter: ServerInit's SetChatterType(Idle) queues it, IdleCheck (every
//! 20 s) queues it again, each PlayRadioChatter plays an effect and queues the next. Gotcha:
//! SetChatterType never sets `radioChatterType`, so a prefab not born Idle queues on every call.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use crate::entity::invoke_handler::invoke_randomized;
use crate::entity::Networkable;
use crate::rand;
use crate::truth::npc_fields::ScientistFields;
use crate::truth::{Prefabs, StringPool};

fn fields(world: &World, e: Entity) -> Option<ScientistFields> {
    let n = world.get::<Networkable>(e)?;
    world.resource::<Prefabs>().get(n.prefab_id)?.fields.npc.scientist.clone()
}

#[crate::probe::hit]
/// port: ScientistNPC.ServerInit — SetChatterType(Idle), `InvokeRandomized(IdleCheck, 0, 20, 1)`.
pub fn server_init(world: &mut World, e: Entity) {
    let Some(s) = fields(world, e) else { return };
    set_chatter_idle(world, e, &s);
    invoke_randomized(world, e, "ScientistNPC.IdleCheck", 0.0, 20.0, 1.0);
}

#[crate::probe::hit]
/// port: ScientistNPC.IdleCheck — never alerted (no AI), so always SetChatterType(Idle).
pub fn idle_check(world: &mut World, e: Entity) {
    if let Some(s) = fields(world, e) {
        set_chatter_idle(world, e, &s);
    }
}

#[crate::probe::hit]
/// port: ScientistNPC.PlayRadioChatter — a random chatter effect on the head, the next queued.
pub fn play_radio_chatter(world: &mut World, e: Entity) {
    let Some(s) = fields(world, e).filter(|s| !s.chatter_effects.is_empty()) else { return };
    let pick = rand::range_int(world, "ScientistNPC.PlayRadioChatter", 0, s.chatter_effects.len() as i32) as usize;
    let head = world.resource::<StringPool>().get("head");
    crate::combat::effects::run_on(world, &s.chatter_effects[pick], e, head, PVec3::ZERO, PVec3::ZERO, 0, 0);
    queue_radio_chatter(world, e, &s);
}

/// port: ScientistNPC.SetChatterType(RadioChatterType)
/// Only ever called with Idle.
#[crate::probe::hit]
fn set_chatter_idle(world: &mut World, e: Entity, s: &ScientistFields) {
    if !s.chatter_idle {
        queue_radio_chatter(world, e, s);
    }
}

/// port: ScientistNPC.QueueRadioChatter — `Invoke(PlayRadioChatter, Range(IdleChatterRepeatRange))`.
#[crate::probe::hit]
fn queue_radio_chatter(world: &mut World, e: Entity, s: &ScientistFields) {
    let delay = rand::range(world, "ScientistNPC.QueueRadioChatter", s.idle_chatter.0, s.idle_chatter.1);
    invoke_randomized(world, e, "ScientistNPC.PlayRadioChatter", delay, -1.0, 0.0);
}
