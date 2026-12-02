//! `ConstructionErrors.GetBlockedByErrorFromCollider` / `GetBlockedByErrorFromEntity`: the
//! detailed text a blocked deploy volume shows instead of "Not enough space".

use bevy_ecs::prelude::*;

use super::volume::DeployHit;
use super::{Cx, errors, vis};
use crate::entity::Networkable;
use crate::entity::player::Player;
use crate::truth::{ItemDefinitions, Prefabs};

const BLOCKED_BY: &str = "Blocked by {0}";
const PLAYER_NAME: &str = "Player {0}";
const HORSE_NAME: &str = "Horse";
const MODULAR_CAR_NAME: &str = "Modular Car";
const TREE_NAME: &str = "Tree";
const DEBRIS_NAME: &str = "Debris";
const ORE_NAME: &str = "Ore";
const DROPPED_ITEM_NAME: &str = "Dropped item";

/// port: ConstructionErrors.GetBlockedByErrorFromCollider — `None` leaves `NotEnoughSpace`.
// TODO: ColliderInfo_Pipe ("Blocked by industrial piping"): pipe colliders are not baked.
#[crate::probe::hit]
pub fn blocked_by_error(cx: &Cx, hit: &DeployHit) -> Option<String> {
    if let Some(m) = prevent_building_monument_tag(hit) {
        return Some(errors::TOO_CLOSE_TO_MONUMENT.1.replace("{0}", m));
    }
    match hit {
        DeployHit::EntityPrevent(e, _) => blocked_by_entity(cx, *e),
        DeployHit::Collider(h) => match vis::entity_of(cx.world, h.owner) {
            Some(e) => blocked_by_entity(cx, e),
            None if h.collider == rsf_physics::ColliderRef::Terrain => {
                Some(errors::BLOCKED_BY_TERRAIN.1.to_owned())
            }
            None => None,
        },
        _ => None,
    }
}

/// port: ConstructionErrors.GetPreventBuildingMonumentTag(Collider) — the tag's attached monument
/// (`GetAttachedMonument().displayPhrase`) as baked with the volume; `None` when it has none.
#[crate::probe::hit]
fn prevent_building_monument_tag(hit: &DeployHit) -> Option<&str> {
    match hit {
        DeployHit::PreventBuilding(m) | DeployHit::EntityPrevent(_, m) if !m.is_empty() => Some(m.as_str()),
        _ => None,
    }
}

/// `HumanNPC.displayName`: the overriding types' static phrases (english), else
/// `BasePlayer.displayName` (a bot's is its userID string, set at ServerInit).
fn human_npc_display_name(w: &World, e: Entity, p: &crate::truth::PrefabInfo) -> Option<String> {
    for (class, name) in [("ScientistNPC", "Scientist"), ("TunnelDweller", "Tunnel Dweller"), ("UnderwaterDweller", "Underwater Dweller")] {
        if p.is(class) {
            return Some(name.to_owned());
        }
    }
    w.get::<Player>(e).map(|pl| pl.name.clone())
}

/// port: ConstructionErrors.GetBlockedByErrorFromEntity
#[crate::probe::hit]
fn blocked_by_entity(cx: &Cx, e: Entity) -> Option<String> {
    translated_name(cx, e)
        .filter(|n| !n.is_empty())
        .map(|n| BLOCKED_BY.replace("{0}", &n))
}

/// port: ConstructionErrors.GetTranslatedNameFromEntity — English names. TODO: a seat's horse
/// parent, a held entity's item.
#[crate::probe::hit]
fn translated_name(cx: &Cx, e: Entity) -> Option<String> {
    let w = cx.world;
    let prefab = w.get::<Networkable>(e)?.prefab_id;
    let p = w.resource::<Prefabs>().get(prefab)?;
    let named = |n: &str| Some(n.to_owned());
    if p.is("ModularCar") || p.is("BaseVehicleModule") {
        return named(MODULAR_CAR_NAME);
    }
    if p.is("BaseNPC2") {
        return Some(crate::animal::display_name(w, prefab));
    }
    if p.is("HumanNPC") {
        return human_npc_display_name(w, e, p);
    }
    if p.is("RidableHorse") || p.is("HorseSaddle") {
        return named(HORSE_NAME);
    }
    if p.is("BasePlayer") {
        let name = w.get::<Player>(e).map(|pl| pl.name.clone()).unwrap_or_default();
        return Some(PLAYER_NAME.replace("{0}", &name));
    }
    if p.is("BuildingBlock") {
        return cx.defs.get(prefab).map(|c| c.name.clone());
    }
    for (class, name) in [
        ("DebrisEntity", DEBRIS_NAME),
        ("TreeEntity", TREE_NAME),
        ("OreResourceEntity", ORE_NAME),
        ("DroppedItem", DROPPED_ITEM_NAME),
    ] {
        if p.is(class) {
            return named(name);
        }
    }
    item_for_entity(w, p).map(|n| n.to_owned())
}

/// port: SprayCan.GetItemDefinitionForEntity (no redirects) — a combat entity's pickup item, else
/// its repair item: the display name.
#[crate::probe::hit]
fn item_for_entity<'w>(w: &'w World, p: &crate::truth::PrefabInfo) -> Option<&'w str> {
    if !p.is("BaseCombatEntity") {
        return None;
    }
    let pickup = p
        .fields
        .base
        .pickup
        .as_ref()
        .filter(|f| f.enabled)
        .and_then(|f| f.item_target.clone());
    let repair = p.fields.repair.enabled.then(|| p.fields.repair.item.clone()).flatten();
    let short = pickup.or(repair)?;
    w.resource::<ItemDefinitions>()
        .by_name(&short)
        .map(|d| d.display_name.as_str())
}
