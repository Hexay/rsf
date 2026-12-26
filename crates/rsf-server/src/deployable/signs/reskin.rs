//! `SprayCan.ChangeItemSkin`: skin 0 on what an item places. A redirect's entity gives way to its
//! plain item's (`building::redirect_swap`). Nobody owns another skin here, see `spray`.

use bevy_ecs::prelude::*;

use super::spray::{ERROR, PLAYER_IN_AIR, SKIN_NOT_OWNED, find, flying, on_ground, set_busy};
use super::{access, fields};
use crate::base::flags::BUSY;
use crate::building::redirect_check::{BLOCKED_BY_SOMETHING, Refusal, validate_redirect_swap};
use crate::building::{BuildingDefs, Placed, blocked_by::item_for_entity, redirect_swap::do_redirect_swap};
use crate::deployable::ctx::{self, Args, ReadOr, Rpc};
use crate::entity::rpc_server::RpcError;
use crate::entity::saved::Restored;
use crate::entity::{Networkable, bounds};
use crate::truth::ItemDefinitions;

/// `BaseCombatEntity.CanBeReskinned`'s wait after a hit.
const AFTER_HIT: f32 = 30.0;

/// port: SprayCan.ChangeItemSkin
// TODO: IReskinCallback (SimpleBuildingBlock.PopulateVariants).
// TODO: a redirect whose plain item has only an ItemModEntity or ItemModEntityReference (GetEntityPrefabPath).
#[crate::probe::hit]
pub fn change_item_skin(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let mut r = rpc.read();
    let id = r.u64().or_kick(rpc)?;
    let skin = r.i32().or_kick(rpc)?;
    let Some(mut e) = find(world, id) else { return Ok(()) };
    if let Err(why) = validate_reskin(world, rpc.target, rpc.player, e, skin) {
        show_last_reskin_error(world, rpc.player, why);
        return Ok(());
    }
    let mut def = None;
    if !item_for_entity(world, e, &mut def, false) {
        return Ok(());
    }
    let plain = def.and_then(|d| world.resource::<ItemDefinitions>().get(d)).and_then(|d| d.redirect_of);
    if let Some(item) = plain {
        if let Err(why) = validate_redirect_swap(world, e, item) {
            show_last_reskin_error(world, rpc.player, why);
            return Ok(());
        }
        let Some(prefab) = world.resource::<BuildingDefs>().item_deployables.get(&item).copied() else { return Ok(()) };
        let Some(new) = do_redirect_swap(world, e, prefab, 0) else { return Ok(()) };
        e = new;
    } else {
        clear_skin(world, e);
    }
    ctx::update(world, e);
    let id = world.get::<Networkable>(e).map_or(0, |n| n.id.0);
    ctx::rpc_group(world, rpc.target, "Client_ReskinResult", Args::new().i32(1).u64(id));
    if !crate::guns::fire::infinite_ammo(world, rpc.player) {
        let loss = fields::f32_or(world, rpc.target, "ConditionLossPerReskin", 10.0);
        crate::entity::held::owner_item_lose_condition(world, rpc.target, loss);
    }
    ctx::rpc_group(world, rpc.target, "Client_ChangeSprayColour", Args::new().i32(-1));
    let cooldown = fields::f32_or(world, rpc.target, "SprayCooldown", 2.0);
    set_busy(world, rpc.target, cooldown);
    Ok(())
}

fn clear_skin(world: &mut World, e: Entity) {
    if let Some(mut p) = world.get_mut::<Placed>(e) {
        p.skin = 0;
    }
    if let Some(b) = world.get_mut::<Restored>(e).and_then(|r| r.into_inner().0.base_entity.as_mut()) {
        b.skinid = 0;
    }
}

/// port: SprayCan.ValidateReskin
#[crate::probe::hit]
fn validate_reskin(world: &mut World, can: Entity, player: Entity, target: Entity, skin: i32) -> Result<(), Refusal> {
    let phrase = |p: (&'static str, &'static str)| Err(Refusal::Phrase(p.0, p.1));
    if ctx::has(world, can, BUSY) {
        return Err(Refusal::Silent);
    }
    if !on_ground(world, player) && !flying(world, player) {
        return phrase(PLAYER_IN_AIR);
    }
    if skin != 0 {
        return phrase(SKIN_NOT_OWNED);
    }
    let at = bounds::closest_point(world, target, bounds::eyes_position(world, player));
    if !crate::entity::guards::is_visible_from(world, player, at, 3.0) {
        return phrase(("error_lineofsightblocked", "Line of sight blocked"));
    }
    if !access::can_build(world, player) {
        return Err(Refusal::Silent);
    }
    let feet = bounds::position(world, player).unwrap_or(rsf_physics::Vec3::ZERO);
    if crate::building::volume::build_blocked_by_monument(world, feet) {
        return phrase(("error_reskin_monument", "Cannot reskin objects inside a monument"));
    }
    if ctx::is(world, target, "Door") {
        door_can_be_reskinned(world, target, player)?;
    }
    if ctx::is(world, target, "BaseCombatEntity") {
        combat_can_be_reskinned(world, target)?;
    }
    Ok(())
}

/// port: Door.CanBeReskinned
#[crate::probe::hit]
fn door_can_be_reskinned(world: &mut World, door: Entity, player: Entity) -> Result<(), Refusal> {
    if !crate::base::lock::entity_lock_permission(world, door, player) {
        return Err(Refusal::Phrase("error_needdooraccess", "Need door access"));
    }
    if crate::entity::flags_port::is_open(world, door) || crate::entity::flags_port::is_busy(world, door) {
        return Err(Refusal::Phrase("error_doormustbeclosed", "Door must be closed"));
    }
    if crate::children::parent_of(world, door).is_some_and(|p| ctx::is(world, p, "HotAirBalloonArmor")) {
        return Err(Refusal::Phrase("error_cannotreskindoor", "Cannot reskin that door"));
    }
    Ok(())
}

/// port: BaseCombatEntity.CanBeReskinned
#[crate::probe::hit]
fn combat_can_be_reskinned(world: &mut World, e: Entity) -> Result<(), Refusal> {
    let since = crate::combat::hurt::seconds_since_attacked(world, e);
    if since < AFTER_HIT {
        let left = format!("{}", (AFTER_HIT - since).round());
        return Err(Refusal::PhraseArg("error_reskin_recentlydamaged", "Recently damaged, reskinnable in {0} seconds", left));
    }
    if !crate::deployable::boat_station::stuck_explosives(world, e).is_empty() {
        return Err(Refusal::Phrase("error_explosivesactive", "Cannot reskin an object with explosives attached"));
    }
    Ok(())
}

/// port: SprayCan.ShowLastReskinError
// TODO(exact): vanilla never clears `LastReskinErrorArgString`: once set, every later toast carries it too.
#[crate::probe::hit]
fn show_last_reskin_error(world: &mut World, player: Entity, why: Refusal) {
    match why {
        Refusal::Silent => {}
        Refusal::Phrase(token, english) => ctx::toast(world, player, ERROR, token, english),
        Refusal::PhraseArg(token, english, arg) => crate::base::toast_args(world, player, ERROR, (token, english), &[arg]),
        Refusal::BlockedBy(e) => {
            let id = world.get::<Networkable>(e).map_or(0, |n| n.id.0);
            let args = Args::new().u64(id).string(BLOCKED_BY_SOMETHING.0).string(BLOCKED_BY_SOMETHING.1);
            ctx::rpc_player(world, player, player, "CLIENT_ShowBlockedByToast", args);
        }
    }
}
