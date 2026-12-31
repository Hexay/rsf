//! The server side of `rsf_deploy::doors` (docs/server/BASE.md § Doors): a door's model from its
//! prefab fields, flags and [`DoorState`]; the port's flag changes, invokes, closer and lock lookups
//! against the world. ServerInit/PostServerLoad, OnFlagsChanged, the animator's end, Save.

use bevy_ecs::prelude::*;
use rsf_deploy::doors::{self, ApartmentSave, Door, DoorDef, DoorSave};
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{ApartmentDoor as ProtoApartment, Door as ProtoDoor, Entity as ProtoEntity};

use super::flags::{self, BUSY, OPEN};
use crate::deployable::ctx;
use crate::entity::save::SaveInfo;
use crate::entity::save_chain::SaveLink;
use crate::entity::saved::Restored;
use crate::entity::{Networkable, colliders};
use crate::sim::SimTime;
use crate::truth::base_fields::DoorFields;

pub use super::door_env::WorldEnv;

/// A door's server state: the animation's end (`OnAnimatorFinished`, the engine's), `nextKnockTime`,
/// `decayResetTimeLast`, the model's fields (`canNpcOpen`, the animator's open/initialized), the
/// push boxes (`base::door_push`).
#[derive(Component, Debug, Clone, PartialEq)]
pub struct DoorState {
    pub wounded: super::door_wounded::Announced,
    pub busy_until: Option<f32>,
    /// `ReverseDoorAnimation`'s start of the next clip (normalizedTime), for its `Busy` span.
    pub play_from: Option<f32>,
    pub next_knock: f32,
    /// `GestureDoor.wasKick`
    pub was_kick: bool,
    pub decay_reset_last: Option<f32>,
    pub can_npc_open: bool,
    /// `canHandOpen` / `isSecurityDoor`: the prefab's, or a restored record's (`Load`).
    pub can_hand_open: bool,
    pub is_security_door: bool,
    pub anim_open: bool,
    pub anim_needs_init: bool,
    /// The pending `EnableVehiclePhysBoxes` / `DisableVehiclePhysBox` invokes.
    pub push_enable_at: Option<f32>,
    pub push_disable_at: Option<f32>,
    /// The boxes are on, and which hold something.
    pub push_on: bool,
    pub push_held: [bool; 4],
    /// The leaves' load pose (`door_colliders::server_init`), until a flag change animates them.
    pub leaves: Option<rsf_physics::library::DoorState>,
}

impl DoorState {
    /// Before the first animation, the prefab's flags off.
    pub fn idle() -> Self {
        Self {
            wounded: Default::default(),
            busy_until: None,
            play_from: None,
            next_knock: f32::NEG_INFINITY,
            was_kick: false,
            decay_reset_last: None,
            can_npc_open: false,
            can_hand_open: false,
            is_security_door: false,
            anim_open: true,
            anim_needs_init: true,
            push_enable_at: None,
            push_disable_at: None,
            push_on: false,
            push_held: [false; 4],
            leaves: None,
        }
    }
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

pub(super) fn store(world: &mut World, e: Entity, d: &Door) {
    if let Some(mut s) = world.get_mut::<DoorState>(e) {
        s.can_npc_open = d.can_npc_open;
        s.can_hand_open = d.def.can_hand_open;
        s.is_security_door = d.def.is_security_door;
        s.anim_open = d.anim_open;
        s.anim_needs_init = d.anim_needs_init;
    }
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
    let s = DoorState { can_npc_open: f.can_npc_open, can_hand_open: f.can_hand_open, is_security_door: f.is_security_door, ..DoorState::idle() };
    world.entity_mut(e).insert(s);
    with_door(world, e, |env, d| {
        let load = saved.map(|s| DoorSave { can_npc_open: s.can_npc_open, can_hand_open: s.can_hand_open, is_security_door: s.is_security_door });
        doors::load(d, load, None);
        doors::update_animation_parameters(env, d, true);
        doors::initialize_npc_interaction(env, d);
        doors::push::disable_vehicle_phys_box(env, d);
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
    if (old ^ new) & (OPEN | BUSY) != 0 {
        super::door_reparent::reparent_disabled_explosives(world, e);
    }
    // after the reparent: vanilla's animator moves the bones from the next frame
    if super::door_colliders::state_changed(old, new) {
        crate::children::parenting::refresh_bone_poses(world, e);
    }
    if (old ^ new) & OPEN != 0 {
        super::room_occlusion::on_portal_state_changed(world, e, new & OPEN != 0);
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
    let mut busy: Vec<(u64, Entity, bool)> = crate::entity::net_cached::with_query::<(Entity, &Networkable, &DoorState), (), _>(world, |q, world| {
        q.iter(world).filter_map(|(e, n, s)| Some((n.id.0, e, s.busy_until? <= now))).collect()
    });
    busy.sort_unstable();
    busy.retain(|&(_, e, done)| !super::lift::animate(world, e, done));
    for &(id, e, done) in &busy {
        if !done {
            continue;
        }
        let mut f = flags::get(world, e);
        doors::lifecycle::put_animator_to_sleep(&mut WorldEnv(world), id, &mut f);
    }
    // the animator moves a swinging door's leaves (and stuck bones) every frame
    for (_, e, _) in busy.into_iter().filter(|b| !b.2) {
        if super::door_colliders::sweeping(world, e) {
            colliders::rebuild_colliders(world, e);
            crate::children::parenting::refresh_bone_poses(world, e);
        }
    }
}

/// port: DoorCloser.SendClose (the closer's timer).
#[crate::probe::hit]
pub fn closer_send_close(world: &mut World, c: Entity) {
    let cl = super::door_env::closer_of(world, c);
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
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    crate::entity::save_chain::base(world, e, info, msg, "Door");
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

crate::probe::inventory::submit! { SaveLink { class: "Door", run: save } }
