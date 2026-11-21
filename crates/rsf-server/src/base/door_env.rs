//! [`WorldEnv`]: the engine side of `rsf_deploy::doors::DoorEnv` against the world — flag changes
//! and the animation clock, invokes, the closer and lock lookups, the push boxes.

use bevy_ecs::prelude::*;
use rsf_deploy::doors::lifecycle::AnimatorEnv;
use rsf_deploy::doors::{Closer, Door, DoorEnv};
use rsf_deploy::env::Env;

use super::door_model::{DoorState, fields, model, store};
use super::flags::{BUSY, OPEN};
use super::slots;
use crate::deployable::ctx::{self, Args};
use crate::deployable::display::Timer as DisplayTimer;
use crate::entity::network;
use crate::farming::entity_of;
use crate::sim::SimTime;

/// `DoorCloser.delay` of DoorCloser.prefab, the only closer (entities.json).
const CLOSER_DELAY: f32 = 3.0;

/// The engine side of `DoorEnv`.
pub struct WorldEnv<'w>(pub &'w mut World);

impl Env for WorldEnv<'_> {
    fn can_build(&mut self, player: u64) -> bool {
        entity_of(self.0, player).is_some_and(|p| crate::privilege::lookup::can_build(self.0, p))
    }
}

fn timer(method: &str) -> Option<DisplayTimer> {
    Some(match method {
        "SendClose" => DisplayTimer::SendClose,
        "CloseRequest" => DisplayTimer::CloseRequest,
        _ => return None,
    })
}

/// The clip `d` plays: its measured length (`truth::door_clips`).
pub(super) fn clip(w: &World, e: Entity, opening: bool) -> f32 {
    fields(w, e).map_or(0.0, |f| if opening { f.open_clip } else { f.close_clip })
}

impl DoorEnv for WorldEnv<'_> {
    /// `SetFlag` through `ctx` (a door no construction placed gets `BaseFlags` on its first
    /// change): the change runs `base::on_flags_changed` (the port's `on_flags_changed` on a fresh
    /// model), so `d` is stored before and re-read after. `Busy` on starts the animation clock: the
    /// clip's rest, from where `ReverseDoorAnimation` put it.
    fn set_flag(&mut self, d: &mut Door, flag: i32, on: bool, network: bool) {
        let w = &mut *self.0;
        let Some(e) = entity_of(w, d.id) else { return };
        let unchanged = d.has(flag) == on;
        // a new clip (Busy on while busy too) restarts the clock
        if flag == BUSY && (on || !unchanged) {
            let len = clip(w, e, d.has(OPEN));
            let now = w.resource::<SimTime>().seconds();
            if let Some(mut s) = w.get_mut::<DoorState>(e) {
                let from = s.play_from.take().unwrap_or(0.0);
                s.busy_until = on.then_some(now + len * (1.0 - from));
            }
        }
        if unchanged {
            return;
        }
        store(w, e, d);
        if network {
            ctx::set(w, e, flag, on);
        } else {
            ctx::set_local(w, e, flag, on);
        }
        if let Some(now) = model(w, e) {
            d.flags = now.flags;
            d.can_npc_open = now.can_npc_open;
            d.anim_open = now.anim_open;
            d.anim_needs_init = now.anim_needs_init;
        }
    }

    /// The push-box toggles are kept on the door (`base::door_push`), the rest are timers.
    fn invoke(&mut self, ent: u64, method: &'static str, delay: f32) {
        let Some(e) = entity_of(self.0, ent) else { return };
        let at = self.0.resource::<SimTime>().seconds() + delay;
        match method {
            "EnableVehiclePhysBoxes" => super::door_push::schedule(self.0, e, true, at),
            "DisableVehiclePhysBox" => super::door_push::schedule(self.0, e, false, at),
            _ => {
                if let Some(t) = timer(method) {
                    ctx::invoke(self.0, e, crate::deployable::Timer::Display(t), delay);
                }
            }
        }
    }

    fn cancel_invoke(&mut self, ent: u64, method: &'static str) {
        let Some(e) = entity_of(self.0, ent) else { return };
        if method == "DisableVehiclePhysBox" {
            super::door_push::cancel_disable(self.0, e);
        } else if let Some(t) = timer(method) {
            ctx::cancel(self.0, e, crate::deployable::Timer::Display(t));
        }
    }

    fn send_network_update_immediate(&mut self, ent: u64) {
        if let Some(e) = entity_of(self.0, ent) {
            network::send_network_update_immediate(self.0, e);
        }
    }

    fn closer(&mut self, d: &Door) -> Option<Closer> {
        let e = entity_of(self.0, d.id)?;
        let c = slots::get_slot(self.0, e, slots::UPPER_MODIFIER).filter(|&c| ctx::is(self.0, c, "DoorCloser"))?;
        Some(closer_of(self.0, c))
    }

    fn lock(&mut self, d: &Door) -> Option<u64> {
        let l = slots::get_lock(self.0, entity_of(self.0, d.id)?)?;
        Some(ctx::net_id(self.0, l))
    }

    fn lock_permission(&mut self, lock: u64, player: u64) -> bool {
        let (Some(l), Some(p)) = (entity_of(self.0, lock), entity_of(self.0, player)) else { return false };
        super::lock::get_player_lock_permission(self.0, l, p)
    }

    fn toggle_vehicle_push_boxes(&mut self, d: &Door, on: bool) {
        if let Some(e) = entity_of(self.0, d.id) {
            super::door_push::toggle(self.0, e, on);
        }
    }

    /// The other clip plays from `1 - normalizedTime` of this one: the next `Busy` on runs its rest.
    fn reverse_door_animation(&mut self, d: &Door, was_opening: bool, _reverse: bool) {
        let w = &mut *self.0;
        let Some(e) = entity_of(w, d.id) else { return };
        let len = clip(w, e, was_opening);
        let now = w.resource::<SimTime>().seconds();
        if let Some(mut s) = w.get_mut::<DoorState>(e) {
            let n = s.busy_until.map_or(1.0, |u| if len > 0.0 { (1.0 - (u - now) / len).clamp(0.0, 1.0) } else { 1.0 });
            s.play_from = Some(1.0 - n);
        }
    }

    fn client_rpc_bools(&mut self, ent: u64, name: &'static str, args: &[bool]) {
        let Some(e) = entity_of(self.0, ent) else { return };
        let a = args.iter().fold(Args::new(), |a, &b| a.bool(b));
        ctx::rpc_group(self.0, e, name, a);
    }
}

/// Ours' animator is the door's clip clock (`DoorState::busy_until`, `door_model::tick`).
impl AnimatorEnv for WorldEnv<'_> {
    /// Every door prefab has its model and animator.
    fn has_animator(&mut self, _door: u64) -> bool {
        true
    }

    fn log_warning(&mut self, msg: &str) {
        tracing::warn!("{msg}");
    }

    fn recursive_name(&mut self, door: u64) -> String {
        format!("door {door}")
    }

    fn set_animator_enabled(&mut self, door: u64, on: bool) {
        if !on && let Some(mut s) = entity_of(self.0, door).and_then(|e| self.0.get_mut::<DoorState>(e)) {
            s.busy_until = None;
        }
    }

    fn flags_changed(&mut self, door: u64, old: i32, new: i32) {
        let Some(e) = entity_of(self.0, door) else { return };
        if old & !new != 0 {
            super::flags::set(self.0, e, old & !new, false);
        }
        if new & !old != 0 {
            super::flags::set(self.0, e, new & !old, true);
        }
    }

    /// Door has no override (Lift's is no door).
    fn on_animator_disabled(&mut self, _door: u64) {}
}

pub(super) fn closer_of(world: &mut World, c: Entity) -> Closer {
    let id = ctx::net_id(world, c);
    let has_children = !slots::children_of(world, crate::entity::NetId(id)).is_empty();
    Closer { id, has_children, delay: CLOSER_DELAY }
}
