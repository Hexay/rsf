//! Harmony routing (docs/server/PLUGINS.md § Harmony routing): a port whose vanilla method a plugin
//! patched calls the patched stand-in method instead of running its body; the stand-in's body
//! comes back here (`original`) with the arguments the prefixes left. Each entry returns
//! false/None when unpatched (one load + branch) or when the host cannot route it (no host, a call
//! already in flight, no proxy): the port then runs its body itself.

use bevy_ecs::prelude::*;
use rsf_plugins::{Route, Site, patched};
use rsf_proto::generated::global::{EffectData, NetworkableId};

pub(super) use super::route_gate::gate;
use super::{Plugins, with_host};
use crate::entity::{NetId, NetIndex, Networkable};
use crate::math::Vec3;

/// BasePlayer.Teleport(Vector3): `vec` = position.
pub fn teleport(world: &mut World, e: Entity, to: Vec3) -> bool {
    patched(Site::BasePlayerTeleport)
        && call(world, Site::BasePlayerTeleport, Some(e), Route { vec: [to.x, to.y, to.z], ..Route::default() }).is_some()
}

/// BaseEntity.SignalBroadcast(Signal,string,Connection,string,float): `i` = (signal, source
/// user id), `s` = (arg, fallback effect), `f[0]` = max distance. Our callers pass `arg` "".
pub fn signal_broadcast(world: &mut World, e: Entity, signal: i32, source: u64, fallback: Option<&str>, max_distance: f32) -> bool {
    if !patched(Site::BaseEntitySignalBroadcast) {
        return false;
    }
    let call_args = Route {
        i: [signal.into(), source as i64],
        s: [String::new(), fallback.unwrap_or_default().to_owned(), String::new()],
        f: [max_distance, 0.0],
        ..Route::default()
    };
    call(world, Site::BaseEntitySignalBroadcast, Some(e), call_args).is_some()
}

/// EffectNetwork.Send(Effect,EntityNetworkRange) (static, a gate around `send_unrouted`): `s[0]`
/// = effect path, `i` = (source user id, bone), `vec`/`vec2` = world position/normal, `other` =
/// the attached entity's net id.
pub fn effect_send(world: &mut World, path: &str, fx: EffectData, attached: Option<Entity>) {
    if !patched(Site::EffectNetworkSend) {
        return crate::combat::effects::send_unrouted(world, path, fx, attached);
    }
    let other = attached.and_then(|e| world.get::<Networkable>(e)).map_or(0, |n| n.id.0);
    let call_args = Route {
        other,
        vec: [fx.origin.x, fx.origin.y, fx.origin.z],
        vec2: [fx.normal.x, fx.normal.y, fx.normal.z],
        i: [fx.source as i64, fx.bone.into()],
        s: [path.to_owned(), String::new(), String::new()],
        ..Route::default()
    };
    gate(world, Site::EffectNetworkSend, None, call_args, |w, _| crate::combat::effects::send_unrouted(w, path, fx, attached));
}

/// Item.SetItemOwnership(BasePlayer,Translate.Phrase) (a gate around `set`): `ent` = item uid,
/// `i[0]` = item id, `other` = the player's net id, `s[0]` = the phrase token.
pub fn item_ownership(world: &mut World, uid: u64, itemid: i32, player: Entity, phrase: &str, set: impl FnOnce()) {
    let Some(other) = world.get::<Networkable>(player).filter(|_| patched(Site::ItemSetItemOwnership)).map(|n| n.id.0) else {
        return set();
    };
    let call_args = Route { ent: uid, other, i: [itemid.into(), 0], s: [phrase.to_owned(), String::new(), String::new()], ..Route::default() };
    gate(world, Site::ItemSetItemOwnership, None, call_args, |_, _| set());
}

/// BasePlayer.CanBeLooted(BasePlayer) (a query): `other` = the looter's net id.
pub fn can_be_looted(world: &mut World, target: Entity, looter: Entity) -> Option<bool> {
    if !patched(Site::BasePlayerCanBeLooted) {
        return None;
    }
    let other = world.get::<Networkable>(looter)?.id.0;
    call(world, Site::BasePlayerCanBeLooted, Some(target), Route { other, ..Route::default() }).map(|r| r != 0.0)
}

/// ItemCrafter.GetScaledDuration(ItemBlueprint,float,bool) (static, a query): `i[0]` = the
/// blueprint's item id, `f[0]` = the workbench level. The patched method's result.
pub fn scaled_duration(world: &mut World, itemid: i32, workbench_level: f32) -> Option<f32> {
    if !patched(Site::ItemCrafterGetScaledDuration) {
        return None;
    }
    let call_args = Route { i: [itemid.into(), 0], f: [workbench_level, 0.0], ..Route::default() };
    call(world, Site::ItemCrafterGetScaledDuration, None, call_args).map(|r| r as f32)
}

/// CollectibleEntity.DoPickup(BasePlayer,bool): `other` = the player's net id, `i[0]` = eat.
pub fn collectible_pickup(world: &mut World, c: Entity, player: Entity, eat: bool) -> bool {
    if !patched(Site::CollectibleEntityDoPickup) {
        return false;
    }
    let Some(other) = world.get::<Networkable>(player).map(|n| n.id.0) else { return false };
    call(world, Site::CollectibleEntityDoPickup, Some(c), Route { other, i: [eat.into(), 0], ..Route::default() }).is_some()
}

/// ResourceDispenser.GiveResourceFromItem(BasePlayer,ItemAmount,float,float,AttackEntity) and
/// AssignFinishBonus(BasePlayer,float,AttackEntity) (gates) on `e`'s dispenser: `other` = the
/// player's net id, `i[0]` = the item id, `f` = (gatherDamage, destroyFraction) or (fraction, _),
/// which `body` gets as the prefixes left them.
pub fn dispenser_gate(world: &mut World, site: Site, e: Entity, player: Entity, itemid: i32, f: [f32; 2], body: impl FnOnce(&mut World, [f32; 2])) {
    let Some(other) = world.get::<Networkable>(player).filter(|_| patched(site)).map(|n| n.id.0) else {
        return body(world, f);
    };
    let args = Route { other, i: [itemid.into(), 0], f, ..Route::default() };
    gate(world, site, Some(e), args, |w, r| body(w, r.f));
}

/// BaseCombatEntity.Die(HitInfo) (a gate around `body`, the death): `other` = the initiator's net
/// id. false = a prefix skipped it.
pub fn combat_die(world: &mut World, e: Entity, initiator: Option<Entity>, body: impl FnOnce(&mut World)) -> bool {
    if !patched(Site::BaseCombatEntityDie) {
        body(world);
        return true;
    }
    let other = initiator.and_then(|i| world.get::<Networkable>(i)).map_or(0, |n| n.id.0);
    gate(world, Site::BaseCombatEntityDie, Some(e), Route { other, ..Route::default() }, |w, _| body(w))
}

/// BasePlayer.OnDisconnected() (a gate around `body`: OnPlayerDisconnected and the player's
/// teardown).
pub fn player_disconnected(world: &mut World, player: Entity, body: impl FnOnce(&mut World)) {
    if !patched(Site::BasePlayerOnDisconnected) {
        return body(world);
    }
    gate(world, Site::BasePlayerOnDisconnected, Some(player), Route::default(), |w, _| body(w));
}

/// BasePlayer.ShouldDropActiveItem() (a query); None = unpatched (vanilla's `true`).
pub fn should_drop_active_item(world: &mut World, player: Entity) -> Option<bool> {
    if !patched(Site::BasePlayerShouldDropActiveItem) {
        return None;
    }
    call(world, Site::BasePlayerShouldDropActiveItem, Some(player), Route::default()).map(|r| r != 0.0)
}

fn call(world: &mut World, site: Site, e: Option<Entity>, mut args: Route) -> Option<f64> {
    call_mut(world, site, e, &mut args)
}

/// The patched method's `ret`; `e` = the instance (None: static, or `args.ent` set by the caller).
/// A gate's `args` come back as its prefixes left them.
pub(super) fn call_mut(world: &mut World, site: Site, e: Option<Entity>, args: &mut Route) -> Option<f64> {
    if let Some(e) = e {
        args.ent = world.get::<Networkable>(e)?.id.0;
    }
    let fx = with_host(world, |h| h.routed(site, args)).flatten()?;
    if let Some(mut p) = world.get_resource_mut::<Plugins>() {
        p.queued.push(fx);
    }
    Some(args.ret)
}

pub(super) fn entity(world: &World, id: u64) -> Option<Entity> {
    world.get_resource::<NetIndex>()?.0.get(&NetId(id)).copied()
}

/// The vanilla body of `site` (our port, unrouted) with the arguments the patched method passed;
/// its result (0 for void). A gate here is a plugin's own call.
pub(super) fn original(world: &mut World, site: Site, call: &Route) -> f64 {
    let e = entity(world, call.ent);
    match site {
        Site::BasePlayerTeleport => {
            let [x, y, z] = call.vec;
            if let Some(e) = e {
                crate::entity::antihack::teleport_unrouted(world, e, Vec3::new(x, y, z));
            }
        }
        Site::BaseEntitySignalBroadcast => {
            let fallback = (!call.s[1].is_empty()).then_some(call.s[1].as_str());
            if let Some(e) = e {
                crate::guns::broadcast::signal_broadcast_unrouted(world, e, call.i[0] as i32, call.i[1] as u64, fallback, call.f[0]);
            }
        }
        Site::EffectNetworkSend => {
            let v = |[x, y, z]: [f32; 3]| rsf_proto::generated::unityengine::Vector3 { x, y, z };
            let attached = entity(world, call.other);
            let fx = EffectData {
                origin: v(call.vec),
                normal: v(call.vec2),
                source: call.i[0] as u64,
                bone: call.i[1] as u32,
                entity: NetworkableId(call.other),
                ..Default::default()
            };
            crate::combat::effects::send_unrouted(world, &call.s[0], fx, attached);
        }
        // A plugin's own call on an item proxy: the item is not in the world to change. A
        // dispenser's: no hit to gather from.
        Site::ItemSetItemOwnership | Site::ResourceDispenserGiveResourceFromItem | Site::ResourceDispenserAssignFinishBonus => {}
        Site::BasePlayerCanBuild => return f64::from(u8::from(e.is_some_and(|p| crate::privilege::lookup::can_build(world, p)))),
        Site::BasePlayerShouldDropActiveItem => return 1.0,
        // A plugin's own call: the server's teardown runs at the disconnect itself.
        Site::BasePlayerOnDisconnected => {}
        Site::BaseCombatEntityDie => {
            if let Some(e) = e {
                crate::combat::hurt_call::die_call(world, e, entity(world, call.other));
            }
        }
        Site::BasePlayerCanBeLooted => {
            let looter = entity(world, call.other);
            let ok = e.zip(looter).is_some_and(|(t, l)| crate::persist::sleeper_loot::can_be_looted_unrouted(world, t, l));
            return f64::from(u8::from(ok));
        }
        Site::ItemCrafterGetScaledDuration => {
            let bp = world.resource::<crate::truth::blueprints::Blueprints>().get(call.i[0] as i32).cloned();
            let scaled = |bp| crate::craft::update::scaled_duration(bp, crate::craft::update::blueprint_time(world, bp), call.f[0]);
            return bp.as_ref().map_or(0.0, |bp| scaled(bp).into());
        }
        Site::CollectibleEntityDoPickup => {
            if let Some((c, p)) = e.zip(entity(world, call.other)) {
                crate::loot::pickup::collectible_pickup_unrouted(world, p, c, call.i[0] != 0);
            }
        }
        Site::ChatSayImpl
        | Site::ChatBroadcast
        | Site::BasePlayerPlayerInit
        | Site::SaveRestoreDoAutomatedSave
        | Site::SaveRestoreLoad
        | Site::ServerMgrOpenConnection
        | Site::BootstrapStartupShared
        | Site::ChatSay
        | Site::ChatBroadcastPlayerAction
        | Site::ChatBroadcastPlayerAction2 => {
            return super::route_server::original(world, site, e, call);
        }
        Site::BaseMountableMountPlayer
        | Site::BaseOvenSVSwitch
        | Site::CowTryMilk
        | Site::CowMilkedAmount
        | Site::BaseOvenCanRunWithNoFuel
        | Site::GrowableEntityPickFruit
        | Site::GrowableEntityTakeClone
        | Site::GrowableEntityRemoveDying
        | Site::GrowableEntityPickFruitAll
        | Site::GrowableEntityTakeCloneAll
        | Site::GrowableEntityRemoveDyingAll => return super::route_entity::original(world, site, e, call),
        Site::BaseEntitySetParent
        | Site::BaseCombatEntityHurt
        | Site::BasePlayerEndLooting
        | Site::PlayerLootClear
        | Site::BasePlayerEnsureDismounted
        | Site::BasePlayerDie
        | Site::BaseMountableDismountPlayer
        | Site::BaseOvenStartCooking
        | Site::BaseOvenStopCooking
        | Site::BaseNetworkableKill
        | Site::BaseNetworkableLimitNetworking
        | Site::LootContainerSpawnLoot
        | Site::LootContainerPopulateLoot => super::calls::original(world, site, e, call),
    }
    0.0
}
