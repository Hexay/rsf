//! The server side of `rsf_deploy::doors` (docs/server/BASE.md § Doors): a door's model from its
//! prefab fields, flags and [`DoorState`]; the port's flag changes, invokes, closer and lock lookups
//! against the world. ServerInit/PostServerLoad, OnFlagsChanged, the animator's end, Save.

use bevy_ecs::prelude::*;
use rsf_deploy::doors::{self, ApartmentSave, Closer, Door, DoorDef, DoorEnv, DoorSave};
use rsf_deploy::env::Env;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{ApartmentDoor as ProtoApartment, Door as ProtoDoor, Entity as ProtoEntity};

use super::flags::{self, BUSY, OPEN};
use super::slots;
use crate::deployable::ctx;
use crate::entity::saved::Restored;
use crate::entity::{Networkable, colliders, network};
use crate::farming::entity_of;
use crate::sim::SimTime;
use crate::truth::base_fields::DoorFields;

/// `DoorCloser.delay` of DoorCloser.prefab, the only closer (entities.json).
const CLOSER_DELAY: f32 = 3.0;

/// A door's server state: the animation's end (`OnAnimatorFinished`, the engine's), `nextKnockTime`,
/// `decayResetTimeLast`, and the model's fields (`canNpcOpen`, the animator's open/initialized).
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct DoorState {
    pub busy_until: Option<f32>,
    pub next_knock: f32,
    pub decay_reset_last: Option<f32>,
    pub can_npc_open: bool,
    /// `canHandOpen` / `isSecurityDoor`: the prefab's, or a restored record's (`Load`).
    pub can_hand_open: bool,
    pub is_security_door: bool,
    pub anim_open: bool,
    pub anim_needs_init: bool,
}

pub fn fields(world: &World, e: Entity) -> Option<DoorFields> {
    ctx::prefab(world, e)?.fields.base.door.clone()
}

fn def(f: &DoorFields) -> DoorDef {
    DoorDef {
        can_npc_open: f.can_npc_open,
        can_hand_open: f.can_hand_open,
        is_security_door: f.is_security_door,
        can_take_lock: f.can_take_lock,
        can_take_closer: f.can_take_closer,
        can_take_knocker: f.can_take_knocker,
        check_phys_boxes_on_open: f.check_phys_boxes_on_open,
        vehicle_push_boxes: f.vehicle_push_boxes,
        open_anim_length: f.open_anim_length,
        close_anim_length: f.close_anim_length,
    }
}

/// `e`'s door now (`None`: no door, or before its ServerInit).
pub fn model(world: &World, e: Entity) -> Option<Door> {
    let s = world.get::<DoorState>(e)?;
    let mut d = Door::new(ctx::net_id(world, e), def(&fields(world, e)?));
    d.flags = flags::get(world, e);
    d.can_npc_open = s.can_npc_open;
    d.def.can_hand_open = s.can_hand_open;
    d.def.is_security_door = s.is_security_door;
    d.anim_open = s.anim_open;
    d.anim_needs_init = s.anim_needs_init;
    if ctx::is(world, e, "ApartmentDoor") {
        let saved = world.get::<Restored>(e).and_then(|r| r.0.apartment_door.as_deref().cloned());
        d.apartment = Some(saved.map_or_else(ApartmentSave::default, |a| ApartmentSave {
            room_number: a.room_number,
            apartment_id: a.apartment_id.0,
        }));
    }
    Some(d)
}

fn store(world: &mut World, e: Entity, d: &Door) {
    if let Some(mut s) = world.get_mut::<DoorState>(e) {
        s.can_npc_open = d.can_npc_open;
        s.can_hand_open = d.def.can_hand_open;
        s.is_security_door = d.def.is_security_door;
        s.anim_open = d.anim_open;
        s.anim_needs_init = d.anim_needs_init;
    }
}

/// The engine side of `DoorEnv`.
pub struct WorldEnv<'w>(pub &'w mut World);

impl Env for WorldEnv<'_> {
    fn can_build(&mut self, player: u64) -> bool {
        entity_of(self.0, player).is_some_and(|p| crate::privilege::lookup::can_build(self.0, p))
    }
}

impl DoorEnv for WorldEnv<'_> {
    /// `SetFlag` through `ctx` (a door no construction placed gets `BaseFlags` on its first
    /// change): the change runs `base::on_flags_changed` (the port's `on_flags_changed` on a fresh
    /// model), so `d` is stored before and re-read after. `Busy` on starts the animation clock.
    fn set_flag(&mut self, d: &mut Door, flag: i32, on: bool, network: bool) {
        let w = &mut *self.0;
        let Some(e) = entity_of(w, d.id) else { return };
        let unchanged = d.has(flag) == on;
        // a new clip (Busy on while busy too) restarts the clock
        if flag == BUSY && (on || !unchanged) {
            let len = fields(w, e).map_or(0.0, |f| if d.has(OPEN) { f.open_clip } else { f.close_clip });
            let until = on.then(|| w.resource::<SimTime>().seconds() + len);
            if let Some(mut s) = w.get_mut::<DoorState>(e) {
                s.busy_until = until;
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

    /// The vehicle push boxes' toggles are engine triggers: not scheduled.
    fn invoke(&mut self, ent: u64, method: &'static str, delay: f32) {
        let Some(e) = entity_of(self.0, ent) else { return };
        let timer = match method {
            "SendClose" => crate::deployable::display::Timer::SendClose,
            "CloseRequest" => crate::deployable::display::Timer::CloseRequest,
            _ => return,
        };
        ctx::invoke(self.0, e, crate::deployable::Timer::Display(timer), delay);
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
}

fn closer_of(world: &mut World, c: Entity) -> Closer {
    let id = ctx::net_id(world, c);
    let has_children = !slots::children_of(world, crate::entity::NetId(id)).is_empty();
    Closer { id, has_children, delay: CLOSER_DELAY }
}

/// Runs `f` on `e`'s door and stores the result; false when `e` is no door.
pub fn with_door(world: &mut World, e: Entity, f: impl FnOnce(&mut WorldEnv, &mut Door)) -> bool {
    let Some(mut d) = model(world, e) else { return false };
    f(&mut WorldEnv(world), &mut d);
    store(world, e, &d);
    true
}

/// port: Door.ServerInit
/// port: Door.PostServerLoad
/// port: AnimatedBuildingBlock.ServerInit
/// port: AnimatedBuildingBlock.PostServerLoad — a restored door's
/// `Load` first; the animator snapped to its state, `InitializeNpcInteraction`.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let Some(f) = fields(world, e) else { return };
    let restored = world.get::<Restored>(e).is_some();
    let saved = world.get::<Restored>(e).and_then(|r| r.0.door.as_deref().cloned());
    let s = DoorState {
        busy_until: None,
        next_knock: f32::NEG_INFINITY,
        decay_reset_last: None,
        can_npc_open: f.can_npc_open,
        can_hand_open: f.can_hand_open,
        is_security_door: f.is_security_door,
        anim_open: true,
        anim_needs_init: true,
    };
    world.entity_mut(e).insert(s);
    with_door(world, e, |env, d| {
        let load = saved.map(|s| DoorSave { can_npc_open: s.can_npc_open, can_hand_open: s.can_hand_open, is_security_door: s.is_security_door });
        doors::load(d, load, None);
        doors::update_animation_parameters(env, d, true);
        doors::initialize_npc_interaction(env, d);
    });
    super::door_colliders::server_init(world, e, restored);
    crate::npc::navbuild::doorflags::register(world, e);
}

/// port: Door.OnFlagsChanged — the port's part, then the colliders: a door in the `.door` sidecar
/// rebuilt from it ([`super::door_colliders`]: groups, posed leaves); otherwise (an older bake) all
/// of them present iff neither `Open` nor `Busy`.
#[crate::probe::hit]
pub fn on_flags_changed(world: &mut World, e: Entity, old: i32, new: i32) {
    if !with_door(world, e, |env, d| doors::on_flags_changed(env, d, old, new)) {
        return;
    }
    // UpdateAnimationParameters animates only when IsOpen() differs from the animator's
    if (old ^ new) & OPEN != 0 {
        super::door_colliders::animated(world, e);
    }
    if super::door_colliders::has_groups(world, e) {
        if super::door_colliders::state_changed(old, new) {
            colliders::rebuild_colliders(world, e);
        }
    } else {
        all_or_nothing(world, e);
    }
    if (old ^ new) & OPEN != 0 {
        crate::npc::navbuild::doorflags::on_door_toggled(world, e);
    }
}

fn all_or_nothing(world: &mut World, e: Entity) {
    let closed = !flags::has(world, e, OPEN) && !flags::has(world, e, BUSY);
    let has = world.get::<colliders::EntityColliders>(e).is_some();
    if closed && !has {
        colliders::add_colliders(world, e);
    } else if !closed && has {
        colliders::remove_colliders(world, e);
    }
}

/// port: AnimatedBuildingBlock.OnAnimatorFinished → PutAnimatorToSleep — every frame: a finished
/// animation clears `Busy` (SendNetworkUpdate). `SendMessageToEntityOnAnimationFinish` fires once
/// the state's normalizedTime reaches 1: its length is the measured clip (`truth::door_clips`).
#[crate::probe::hit]
pub fn tick(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    let mut due: Vec<(u64, Entity)> = crate::entity::net_cached::with_query::<(Entity, &Networkable, &DoorState), (), _>(world, |q, world| {
        q.iter(world).filter(|(_, _, s)| s.busy_until.is_some_and(|t| t <= now)).map(|(e, n, _)| (n.id.0, e)).collect()
    });
    due.sort_unstable();
    for (_, e) in due {
        if let Some(mut s) = world.get_mut::<DoorState>(e) {
            s.busy_until = None;
        }
        flags::set(world, e, BUSY, false);
    }
}

/// port: DoorCloser.SendClose (the closer's timer).
#[crate::probe::hit]
pub fn closer_send_close(world: &mut World, c: Entity) {
    let cl = closer_of(world, c);
    let door = crate::children::parent_of(world, c).filter(|&d| world.get::<DoorState>(d).is_some());
    let mut d = door.and_then(|d| model(world, d));
    doors::send_close(&mut WorldEnv(world), &cl, d.as_mut());
    if let (Some(e), Some(d)) = (door, d) {
        store(world, e, &d);
    }
}

/// port: Door.Save
/// port: ApartmentDoor.Save
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    let Some(d) = model(world, e) else { return };
    let (door, apartment) = doors::save(&d);
    msg.door = Some(Box::new(ProtoDoor {
        can_npc_open: door.can_npc_open,
        can_hand_open: door.can_hand_open,
        is_security_door: door.is_security_door,
    }));
    if let Some(a) = apartment {
        msg.apartment_door = Some(Box::new(ProtoApartment { room_number: a.room_number, apartment_id: NetworkableId(a.apartment_id) }));
    }
}
