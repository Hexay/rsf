//! Leading a horse on foot: `RidableHorse.SERVER_Lead`, `SetLeading`, what the fixed step does with
//! the leader, and `AIHorseInputProvider`.
//! TODO(exact): `OnRagdollStartServer`'s `SetLeading(null)` (a horse never ragdolls here).

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, RpcMessage};
use rsf_physics::{Vec3, v3};

use super::{Vehicle, mount, mount_anchor};
use crate::base::flags::{self, RESERVED12, RESERVED14, RESERVED16};
use crate::deployable::ctx;
use crate::emit::live::getters::{horse_is_for_sale, horse_is_leading};
use crate::entity::bounds::world_frame;
use crate::entity::rpc_server::RpcError;
use crate::entity::{NetId, NetIndex};
use crate::math::mathf;
use crate::math::unity::{self as u, transform};
use crate::modifiers::{self, PlayerModifiers, Source, Type};

/// `StringPool.Get("SERVER_Lead")` (RidableHorse.OnRpcMessage).
pub const SERVER_LEAD: u32 = 299_778_156;
/// `CanPlayerSeeMountPoint`'s mask.
const MOUNT_VIEW: i32 = 1_218_652_417;
const VEHICLE_DETAILED: u8 = 13;
/// `SetLeading`'s `new AIHorseInputProvider(this, target.transform, 3f)`.
const STOPPING_DISTANCE: f32 = 3.0;
const TURN_CHANGE_COOLDOWN: f32 = 0.3;
/// N, at the horse's head
#[cfg(feature = "physx")]
const PULL: f32 = 5000.0;

/// `leadingPlayer`, `playerLeadingId`, `lastPullerPosition` and the `AIHorseInputProvider`'s state.
#[derive(Debug, Clone, Default)]
pub struct HorseLead {
    pub player: Option<Entity>,
    pub id: u64,
    pub last_puller: Vec3,
    pub steer: f32,
    pub turn_timer: f32,
}

/// `leadingPlayer`, `None` once destroyed.
fn leader(world: &World, horse: Entity) -> Option<Entity> {
    let lead = &world.get::<Vehicle>(horse)?.lead;
    match lead.player {
        Some(p) => world.get_entity(p).is_ok().then_some(p),
        // a live snapshot's leader: only its id is recorded
        None => world.resource::<NetIndex>().0.get(&NetId(lead.id)).copied().filter(|_| lead.id != 0),
    }
}

/// port: RidableHorse.SERVER_Lead (guards IsVisible(3), CallsPerSecond(1)); `false`: no horse.
#[crate::probe::hit]
pub fn server_lead(world: &mut World, player: Entity, horse: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    if !ctx::is(world, horse, "RidableHorse") {
        return Ok(false);
    }
    let Some(decl) = crate::rpc_surface::dispatch::decl_for(world, horse, msg.name_id) else { return Ok(false) };
    if !crate::rpc_surface::dispatch::conditions(world, player, horse, decl, msg)? {
        return Ok(true);
    }
    let lead = NetReader::new(&msg.args).bool().map_err(|_| RpcError::InHandler("SERVER_Lead"))?;
    let allowed = if lead { can_lead(world, horse, player) } else { can_stop_lead(world, horse, player) };
    if !allowed {
        tracing::debug!(target: "rsf_server::validate", "SERVER_Lead: refused ({lead})");
        return Ok(true);
    }
    set_leading(world, horse, lead.then_some(player));
    Ok(true)
}

/// port: RidableHorse.CanLead
#[crate::probe::hit]
fn can_lead(world: &World, horse: Entity, player: Entity) -> bool {
    !super::mountable_port::is_mounted(world, horse)
        && near_mount_point(world, horse, player)
        && !flags::has(world, horse, RESERVED12)
        && world.get::<mount::Mounted>(player).is_none()
        && !horse_is_leading(world, horse)
        && !flags::has(world, horse, RESERVED14)
        && !horse_is_for_sale(world, horse)
}

/// port: RidableHorse.CanStopLead
#[crate::probe::hit]
fn can_stop_lead(world: &World, horse: Entity, player: Entity) -> bool {
    horse_is_leading(world, horse) && leader(world, horse) == Some(player) && near_mount_point(world, horse, player)
}

/// port: BaseMountable.NearMountPoint
#[crate::probe::hit]
fn near_mount_point(world: &World, mountable: Entity, player: Entity) -> bool {
    let Some(max) = super::prefab(world, mountable).and_then(|i| i.fields.vehicle.as_ref()).map(|f| f.max_mount_distance) else {
        return false;
    };
    let anchor = mount_anchor::anchor_position(world, mountable);
    u::distance_v(world_frame(world, player).0, anchor) <= max && can_player_see_mount_point(world, mountable, player, 2.0)
}

/// port: BaseMountable.CanPlayerSeeMountPoint — along `eyes.HeadRay()`.
#[crate::probe::hit]
fn can_player_see_mount_point(world: &World, mountable: Entity, player: Entity, max: f32) -> bool {
    let (eyes, dir) = crate::entity::player_eyes::head_ray(world, player);
    let Some(hit) = crate::events::heli::flight::sphere_cast(world, eyes, dir, 0.25, max, MOUNT_VIEW) else { return false };
    let Some(&e) = world.resource::<NetIndex>().0.get(&NetId(hit.owner)) else { return false };
    if e == mountable {
        return true;
    }
    if let Some(m) = world.get::<mount::Mounted>(e)
        && (m.seat == mountable || super::vehicle_of(world, m.seat) == Some(mountable))
    {
        return true;
    }
    hit.layer == VEHICLE_DETAILED && super::parent_of(world, e) == Some(mountable)
}

/// port: RidableHorse.SetLeading
#[crate::probe::hit]
pub fn set_leading(world: &mut World, horse: Entity, target: Option<Entity>) {
    let changed = flags::set_local(world, horse, RESERVED16, target.is_some());
    let old = leader(world, horse);
    if target == old {
        if changed {
            ctx::update(world, horse);
        }
        return;
    }
    if let Some(p) = target {
        let defs = super::prefab(world, horse).and_then(|i| i.fields.vehicle.as_ref()).map(|f| f.pulling_player_modifiers.clone());
        modifiers::add_to_player(world, p, &defs.unwrap_or_default());
    } else if let Some(p) = old {
        remove_interaction(world, p);
    }
    let id = target.map_or(0, |p| ctx::net_id(world, p));
    if let Some(mut v) = world.get_mut::<Vehicle>(horse) {
        // the provider is only replaced by a new leader's; lastPullerPosition is never reset
        let last_puller = v.lead.last_puller;
        v.lead = HorseLead { player: target, id, last_puller, ..Default::default() };
    }
    ctx::update_now(world, horse);
    // LeadingChanged
    if !horse_is_leading(world, horse) {
        super::horse_hitch::try_to_hitch(world, horse);
    }
    ctx::rpc_group(world, horse, if target.is_some() { "CLIENT_StartLeading" } else { "CLIENT_StopLeading" }, Default::default());
}

fn remove_interaction(world: &mut World, player: Entity) {
    if let Some(mut m) = world.get_mut::<PlayerModifiers>(player) {
        m.remove_from_source(Source::INTERACTION);
    }
}

/// RidableHorse.VehicleFixedUpdate's `IsLeading` block: without a leader who can walk, the lead ends
/// (`None`); else the provider's `(throttle, steer)`.
pub fn end_or_inputs(world: &mut World, horse: Entity, speed: f32, dt: f32) -> Option<(f32, f32)> {
    let p = leader(world, horse).filter(|&p| !crate::combat::state::is_dead(world, p) && !crate::entity::player_flags::is_sleeping(world, p));
    let Some(p) = p else {
        set_leading(world, horse, None);
        return None;
    };
    Some((move_input(world, horse, p, speed), steer_input(world, horse, p, dt)))
}

/// The leader's offset on the level.
fn to_leader(world: &World, horse: Entity, leader: Entity) -> Vec3 {
    let d = u::sub_v(world_frame(world, leader).0, world_frame(world, horse).0);
    v3(d.x, 0.0, d.z)
}

/// port: AIHorseInputProvider.GetMoveInput
#[crate::probe::hit]
fn move_input(world: &World, horse: Entity, leader: Entity, speed: f32) -> f32 {
    let d = to_leader(world, horse, leader);
    if speed > 2.0 {
        return -1.0;
    }
    if u::magnitude(d) > STOPPING_DISTANCE {
        let (pos, rot) = world_frame(world, horse);
        return mathf::clamp(transform::inverse_transform_direction(&[transform::local(pos, rot)], u::normalized_v(d)).z, 0.0, 1.0);
    }
    0.0
}

/// port: AIHorseInputProvider.GetSteerInput
#[crate::probe::hit]
fn steer_input(world: &mut World, horse: Entity, leader: Entity, dt: f32) -> f32 {
    let d = to_leader(world, horse, leader);
    let wanted = if u::magnitude(d) > STOPPING_DISTANCE - 2.0 {
        let rot = world_frame(world, horse).1;
        let side = u::cross_v(u::rotate(rot, v3(0.0, 0.0, 1.0)), u::normalized_v(d)).y;
        let angle = u::angle(rot, u::look_rotation(d, u::up()));
        if angle > 160.0 && angle < 180.0 {
            -1.0
        } else if side > 0.4 {
            1.0
        } else if side < -0.4 {
            -1.0
        } else {
            0.0
        }
    } else {
        0.0
    };
    let Some(mut v) = world.get_mut::<Vehicle>(horse) else { return 0.0 };
    let lead = &mut v.lead;
    if wanted != lead.steer && lead.turn_timer <= 0.0 {
        lead.steer = wanted;
        lead.turn_timer = TURN_CHANGE_COOLDOWN;
    }
    if lead.turn_timer > 0.0 {
        lead.turn_timer -= dt;
    }
    lead.steer
}

/// RidableHorse.MovementsUpdate's `IsLeading` block: a leader pulling away from a taut lead is slowed,
/// a simulated horse dragged past 5 m, and one past 7 m lets go.
pub fn pull(world: &mut World, horse: Entity) {
    if !horse_is_leading(world, horse) || flags::has(world, horse, RESERVED12) {
        return;
    }
    // only on the ground or swimming; a horse that isn't simulated never leaves it
    if world.get::<super::engine::Engine>(horse).is_some_and(|v| v.0.horse.run.air_time > 0.0) {
        return;
    }
    let Some(p) = leader(world, horse) else { return };
    let (pos, rot) = world_frame(world, horse);
    let head = transform::transform_point(&[transform::local(pos, rot)], v3(0.0, 1.8, 1.0));
    let at = world_frame(world, p).0;
    let far = u::distance_v(at, head);
    let mut slow = 0.0;
    if far > 3.5
        && let Some(mut v) = world.get_mut::<Vehicle>(horse)
    {
        let walked = u::sub_v(at, std::mem::replace(&mut v.lead.last_puller, at));
        if u::dot_v(u::normalized_v(u::sub_v(at, pos)), u::normalized_v(walked)) > 0.5 {
            slow = mathf::lerp(0.0, -0.9, mathf::clamp01(mathf::inverse_lerp(3.5, 7.0, far)));
            #[cfg(feature = "physx")]
            if far > 5.0 {
                let force = u::normalized_v(u::sub_v(at, head)) * PULL;
                super::horse_px::push_at(world, horse, force, head);
            }
        }
    }
    let god = crate::entity::player::is_god(world, p);
    if let Some(mut m) = world.get_mut::<PlayerModifiers>(p) {
        m.set_value(Source::INTERACTION, Type::MOVE_SPEED, slow, god);
    }
    if far > 7.0 {
        remove_interaction(world, p);
        set_leading(world, horse, None);
    }
}
