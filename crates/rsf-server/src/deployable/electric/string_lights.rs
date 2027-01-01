//! StringLights and ChristmasLights: one player at a time lays the line's points. Points, used
//! length and animation live in the `Restored` record's `lightString`, so Save writes them.
//! TODO(exact): creative `unlimitedIo`.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, LightString, LightStringStringPoint};
use rsf_proto::generated::unityengine::Vector3;

use super::{Timer, can_build, timer};
use super::rf::ArmingPlayer;
use crate::base::flags::RESERVED5;
use crate::deployable::ctx::{self, Args, ReadOr, Rpc};
use crate::entity::inventory::PlayerInventory;
use crate::entity::rpc_server::RpcError;
use crate::entity::saved::Restored;
use crate::io::wire_check::can_player_use_wires;
use crate::math::mathf;
use crate::gather::give;
use crate::math::unity::transform::{Local, inverse_transform_direction, inverse_transform_point, transform_point};
use crate::math::unity::{distance_v, normalized_v};

const STRING_LIGHTS: &str = "StringLights";
const CHRISTMAS_LIGHTS: &str = "ChristmasLights";
/// `CheckValidPlacement`'s layers.
const PLACEMENT_MASK: i32 = 1_218_510_849;
const MAX_SLACK: f32 = 2.0;

fn field<'w>(world: &'w World, e: Entity, name: &str) -> Option<&'w serde_json::Value> {
    ctx::prefab(world, e)?.io.as_ref()?.get(name)
}

fn field_f32(world: &World, e: Entity, name: &str, default: f32) -> f32 {
    field(world, e, name).and_then(serde_json::Value::as_f64).map_or(default, |v| v as f32)
}

/// The record; a line never saved has `animationStyle` ON where the class has one.
fn state_of(world: &World, e: Entity) -> LightString {
    let saved = world.get::<Restored>(e).and_then(|r| r.0.light_string.as_deref().cloned());
    saved.unwrap_or_else(|| LightString { animation_style: i32::from(ctx::is(world, e, CHRISTMAS_LIGHTS)), ..Default::default() })
}

fn store(world: &mut World, e: Entity, s: LightString) {
    if let Some(mut r) = world.get_mut::<Restored>(e) {
        r.0.light_string = Some(Box::new(s));
    }
}

/// port: StringLights.Save
/// port: ChristmasLights.Save
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    if ctx::is(world, e, STRING_LIGHTS) {
        msg.light_string = Some(Box::new(state_of(world, e)));
    }
}

/// port: StringLights.OnDeployed
#[crate::probe::hit]
pub fn on_deployed(world: &mut World, e: Entity, player: Entity) {
    if ctx::is(world, e, STRING_LIGHTS) {
        let s = state_of(world, e);
        store(world, e, LightString { length_used: 1, ..s });
        player_starts_deploying(world, e, player);
    }
}

fn using_player(world: &World, e: Entity) -> Option<Entity> {
    world.get::<ArmingPlayer>(e).map(|a| a.0)
}

/// port: StringLights.PlayerStartsDeploying
#[crate::probe::hit]
fn player_starts_deploying(world: &mut World, e: Entity, player: Entity) {
    if ctx::has(world, e, RESERVED5) {
        return;
    }
    world.entity_mut(e).insert(ArmingPlayer(player));
    ctx::set(world, e, RESERVED5, true);
    ctx::invoke_repeating(world, e, timer(Timer::WireDeploying), 0.0, 0.0);
    ctx::rpc_player(world, e, player, "CLIENT_StartDeploying", Args::new());
}

/// port: StringLights.PlayerStopsDeploying
#[crate::probe::hit]
fn player_stops_deploying(world: &mut World, e: Entity, player: Option<Entity>) {
    world.entity_mut(e).remove::<ArmingPlayer>();
    ctx::set(world, e, RESERVED5, false);
    ctx::cancel(world, e, timer(Timer::WireDeploying));
    if let Some(p) = player {
        ctx::rpc_player(world, e, p, "CLIENT_StopDeploying", Args::new());
    }
}

/// port: StringLights.ServerWireDeployingTick — every frame while a player deploys: one who left stops.
#[crate::probe::hit]
pub fn server_wire_deploying_tick(world: &mut World, e: Entity) {
    let player = using_player(world, e).filter(|&p| world.get_entity(p).is_ok());
    if player.is_some_and(|p| crate::clans::tracker::is_connected(world, p)) {
        ctx::rearm(world, e, timer(Timer::WireDeploying), 0.0);
    } else {
        player_stops_deploying(world, e, player);
    }
}

/// port: StringLights.SERVER_StartDeploying
#[crate::probe::hit]
pub fn start_deploying(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if can_build(world, rpc.player) {
        player_starts_deploying(world, rpc.target, rpc.player);
    }
    Ok(())
}

/// port: StringLights.SERVER_StopDeploying
#[crate::probe::hit]
pub fn stop_deploying(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if using_player(world, rpc.target) == Some(rpc.player) && can_build(world, rpc.player) {
        player_stops_deploying(world, rpc.target, Some(rpc.player));
    }
    Ok(())
}

/// port: ChristmasLights.SERVER_SetAnimationStyle
#[crate::probe::hit]
pub fn set_animation_style(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let style = mathf::clamp_int(rpc.read().i32().or_kick(rpc)?, 1, 7);
    let s = state_of(world, rpc.target);
    if style != s.animation_style {
        store(world, rpc.target, LightString { animation_style: style, ..s });
        ctx::update(world, rpc.target);
    }
    Ok(())
}

/// port: StringLights.GetOwnerItem — `FindItemByItemID(itemToConsume)`: (item, uid, amount).
#[crate::probe::hit]
fn owner_item(world: &World, e: Entity, player: Entity) -> (Option<i32>, Option<(u64, i32)>) {
    let name = field(world, e, "itemToConsume").and_then(serde_json::Value::as_str).unwrap_or_default();
    let defs = world.resource::<crate::truth::ItemDefinitions>();
    let Some(id) = defs.by_name(name.trim_start_matches("item:")).map(|d| d.itemid) else { return (None, None) };
    let found = world.get::<PlayerInventory>(player).and_then(|inv| {
        inv.containers.0.iter().flat_map(|c| &c.items).find(|i| i.itemid == id).map(|i| (i.uid, i.amount))
    });
    (Some(id), found)
}

/// Where the next point's length counts from: the last point, else `wireOrigin`.
fn line_end(world: &World, e: Entity, chain: &[Local], points: &[LightStringStringPoint]) -> Vec3 {
    let local = points.last().map(|p| vec(&p.point)).or_else(|| ctx::field_point(world, e, "wireOrigin"));
    transform_point(chain, local.unwrap_or(Vec3::ZERO))
}

fn vec(v: &Vector3) -> Vec3 {
    rsf_physics::v3(v.x, v.y, v.z)
}

fn proto(v: Vec3) -> Vector3 {
    Vector3 { x: v.x, y: v.y, z: v.z }
}

fn finite(v: Vec3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

/// port: StringLights.SERVER_AddPoint
#[crate::probe::hit]
pub fn add_point(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let (e, player) = (rpc.target, rpc.player);
    if using_player(world, e) != Some(player) {
        return Ok(());
    }
    let mut r = rpc.read();
    let (mut at, normal) = (vec(&r.vector3().or_kick(rpc)?), vec(&r.vector3().or_kick(rpc)?));
    let slack = r.f32().or_kick(rpc)?;
    if !(finite(at) && finite(normal) && slack.is_finite()) {
        return Ok(());
    }
    let slack = mathf::clamp(slack, 0.0, MAX_SLACK);
    let Some((uid, amount)) = owner_item(world, e, player).1.filter(|i| i.1 >= 1) else { return Ok(()) };
    let eyes = crate::entity::bounds::eyes_position(world, player);
    if !can_player_use_wires(world, player) || distance_v(at, eyes) > field_f32(world, e, "maxPlaceDistance", 5.0) || !valid_placement(world, at) {
        return Ok(());
    }
    let mut s = state_of(world, e);
    let chain = crate::vehicle::ballista::pose::entity_chain(world, e);
    let per_amount = field_f32(world, e, "lengthPerAmount", 0.5);
    let end = line_end(world, e, &chain, &s.points);
    let mut length = distance_v(at, end).max(per_amount);
    let reach = amount as f32 * per_amount;
    if length > reach {
        length = reach;
        at = end + normalized_v(at - end) * length;
    }
    let used = mathf::ceil_to_int(reach.min(length) / per_amount);
    let normal = proto(inverse_transform_direction(&chain, normal));
    if s.points.is_empty() {
        s.points.push(LightStringStringPoint { point: proto(inverse_transform_point(&chain, end)), normal: normal.clone(), slack });
    }
    s.points.push(LightStringStringPoint { point: proto(inverse_transform_point(&chain, at)), normal, slack });
    s.length_used += used;
    store(world, e, s);
    crate::guns::ammo::use_item(world, player, uid, used);
    // StringLights.UseItemAmount marks the item dirty before it removes it.
    if let Some(mut inv) = world.get_mut::<crate::entity::inventory::PlayerInventory>(player)
        && let Some(c) = inv.containers.0.iter_mut().find(|c| c.items.iter().any(|i| i.uid == uid))
    {
        c.dirty |= used > 0;
    }
    ctx::update(world, e);
    Ok(())
}

/// port: StringLights.CheckValidPlacement(Vector3,float,int)
#[crate::probe::hit]
fn valid_placement(world: &World, at: Vec3) -> bool {
    let near = crate::weapons::explosive::radius::vis_entities(world, at, 0.1, PLACEMENT_MASK);
    !near.into_iter().any(|e| ctx::is(world, e, "AnimatedBuildingBlock"))
}

/// port: StringLights.SERVER_RemovePoint → RemoveLastPoint, GiveItemAmount
#[crate::probe::hit]
pub fn remove_point(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let (e, player) = (rpc.target, rpc.player);
    let mut s = state_of(world, e);
    if using_player(world, e) != Some(player) || !can_player_use_wires(world, player) || s.points.is_empty() {
        return Ok(());
    }
    let chain = crate::vehicle::ballista::pose::entity_chain(world, e);
    let at = |i: usize| transform_point(&chain, vec(&s.points[i].point));
    let n = s.points.len();
    let before = if n > 1 { at(n - 2) } else { crate::entity::bounds::position(world, e).unwrap_or_default() };
    let length = mathf::ceil_to_int(distance_v(at(n - 1), before) / field_f32(world, e, "lengthPerAmount", 0.5));
    s.points.pop();
    if s.points.len() == 1 {
        s.points.clear();
    }
    s.length_used -= length;
    store(world, e, s);
    give_item_amount(world, e, player, length);
    ctx::update(world, e);
    Ok(())
}

/// port: StringLights.GiveItemAmount
#[crate::probe::hit]
fn give_item_amount(world: &mut World, e: Entity, player: Entity, amount: i32) {
    if amount <= 0 {
        return;
    }
    match owner_item(world, e, player) {
        (_, Some((uid, _))) => {
            let Some(mut inv) = world.get_mut::<PlayerInventory>(player) else { return };
            let Some((c, i)) = inv.containers.find(uid) else { return };
            let c = &mut inv.containers.0[c];
            c.items[i].amount += amount;
            crate::item::take::reduce_ownership(&mut c.items[i], amount);
            c.dirty = true;
        }
        (Some(id), None) => {
            if let Some(item) = give::create(world, id, amount) {
                give::give_item(world, player, item, give::GiveReason::PickedUp);
            }
        }
        _ => {}
    }
}
