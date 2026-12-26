//! The vector harness's invokers of the upgrade calls whose port takes other params than vanilla's.

use std::sync::Arc;

use bevy_ecs::prelude::{Entity, World};

use super::Cx as BuildCx;
use super::defs::Construction;
use super::spawn::Builder;
use super::{BuildingDefs, manager, planner, redirect_swap, simple_upgrade, tier_upgrade};
use crate::deployable::ctx::Rpc;
use crate::entity::Networkable;
use crate::entity::player::Player;
use crate::truth::Prefabs;
use crate::vector::{Cx, FromProbe, Json, Vector, net_entity};

type Out = Result<Option<Json>, String>;

fn arg<T: FromProbe>(world: &World, v: &Vector, name: &str) -> Result<T, String> {
    T::from_probe(&mut Cx::new(world, v), name)
}

pub fn do_simple_upgrade(world: &mut World, v: &Vector) -> Out {
    let rpc: Rpc<'static> = arg(world, v, "msg")?;
    simple_upgrade::do_simple_upgrade(world, rpc.player, rpc.target, rpc.args).map_err(|e| e.to_string())?;
    Ok(None)
}

pub fn item_for_entity(world: &mut World, v: &Vector) -> Out {
    let (be, use_redirect) = (arg(world, v, "be")?, arg(world, v, "useRedirect")?);
    let mut def = None;
    let found = super::blocked_by::item_for_entity(world, be, &mut def, use_redirect);
    crate::vector::answers::put_out("def", crate::probe::V::Json(def.map_or(Json::Null, |id| serde_json::json!({ "itemid": id }))));
    Ok(Some(found.into()))
}

/// Both overloads: the recorded arg tells them apart.
pub fn attach_to_building(world: &mut World, v: &Vector) -> Out {
    let this: Entity = arg(world, v, "this")?;
    match v.args.get("other") {
        Some(other) => {
            let other = net_entity(world, other)?;
            manager::attach_to(world, this, other);
        }
        None => {
            let id = arg(world, v, "id")?;
            manager::attach_to_building(world, this, id);
        }
    }
    Ok(None)
}

/// The new entity's net id is this run's own: a new entity of the asked prefab answers for vanilla's.
fn born(world: &World, v: &Vector, new: Option<Entity>, prefab: u32) -> Option<Json> {
    let made = new.and_then(|e| world.get::<Networkable>(e)).is_some_and(|n| n.prefab_id == prefab);
    if made && v.ret.as_ref().is_some_and(Json::is_u64) { v.ret.clone() } else { Some(Json::Null) }
}

pub fn do_redirect_swap(world: &mut World, v: &Vector) -> Out {
    let entity: Entity = arg(world, v, "entity")?;
    let path = v.args.get("newResourcePath").and_then(Json::as_str).ok_or("arg newResourcePath: not a path")?;
    let prefab = world.resource::<Prefabs>().id_of(path).ok_or("arg newResourcePath: no such prefab")?;
    let skin = arg(world, v, "targetSkinID")?;
    let new = redirect_swap::do_redirect_swap(world, entity, prefab, skin);
    Ok(born(world, v, new, prefab))
}

/// The tier vanilla was asked for, which the tap can't record: `GetUpgradeDeployable` of the planner's own item, as `DoBuild` takes it.
fn tier(world: &World, planner: Entity, player: Entity, replaced: Entity) -> Result<Arc<Construction>, String> {
    let item = planner::owner_item(world, player, planner).ok_or("the planner's item: not recorded")?;
    let defs = world.resource::<BuildingDefs>();
    let deploys = defs.item_deployables.get(&item.itemid).copied().ok_or("the planner's item deploys nothing")?;
    let tier = tier_upgrade::upgrade_deployable(world, deploys, replaced).ok_or("arg tier: not recorded, and the item has none above `replaced`")?;
    defs.get(tier).ok_or_else(|| "arg tier: no construction".into())
}

struct TierCall {
    planner: Entity,
    player: Entity,
    replaced: Entity,
    tier: Arc<Construction>,
}

fn tier_call(world: &World, v: &Vector) -> Result<TierCall, String> {
    let (planner, player, replaced) = (arg(world, v, "this")?, arg(world, v, "player")?, arg(world, v, "replaced")?);
    Ok(TierCall { planner, player, replaced, tier: tier(world, planner, player, replaced)? })
}

pub fn do_upgrade(world: &mut World, v: &Vector) -> Out {
    let c = tier_call(world, v)?;
    let item = planner::owner_item(world, c.player, c.planner).ok_or("the planner's item: not recorded")?;
    let builder = Builder {
        planner: c.planner,
        player: c.player,
        userid: world.get::<Player>(c.player).map_or(0, |p| p.userid),
        item_uid: item.uid,
        item_skin: item.skin,
        condition: item.condition,
        instance_data: item.instance_data,
    };
    let new = tier_upgrade::do_upgrade(world, &builder, c.replaced, &c.tier);
    Ok(born(world, v, new, c.tier.prefab_id))
}

pub fn can_upgrade_in_place(world: &mut World, v: &Vector) -> Out {
    let c = tier_call(world, v)?;
    let cx = BuildCx::new(world).ok_or("no building context")?;
    Ok(Some(tier_upgrade::can_upgrade_in_place(&cx, c.planner, c.player, c.replaced, &c.tier).into()))
}

pub fn passes_tier_placement(world: &mut World, v: &Vector) -> Out {
    let c = tier_call(world, v)?;
    let (position, rotation) = (arg(world, v, "position")?, arg(world, v, "rotation")?);
    let cx = BuildCx::new(world).ok_or("no building context")?;
    Ok(Some(tier_upgrade::passes_tier_placement(&cx, c.planner, c.player, &c.tier, (position, rotation), c.replaced).into()))
}
