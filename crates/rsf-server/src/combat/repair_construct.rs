//! ConstructableEntity's DoRepair (siege weapon build progress): each hammer hit adds up to
//! `ceil(amount / hitsToComplete)` of each ingredient from the player; fully built, the
//! constructable is replaced by `entityToSpawn`; CanRepair is `construct_block`. ContainerCorpse and
//! RepairableVehiclePad (their own overrides) are not built here.

use bevy_ecs::prelude::*;
use crate::math::cast::MonoClamp;

use super::hurt::set_health;
use crate::entity::saved::Restored;
use crate::entity::{NetworkDirty, Networkable, Transform};
use crate::truth::repair_fields::{Construct, Repair};
use crate::truth::{ItemDefinitions, Prefabs, StringPool};

const BUILD_FAILED: &str = "Client_OnConstructableBuildFailed";

/// `currentMaterials`, per ingredient; from the restored save until the first hit.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct Construction(pub Vec<i32>);

/// port: ConstructableEntity.DoRepair
#[crate::probe::hit]
pub fn do_repair(world: &mut World, player: Entity, e: Entity, r: &Repair) {
    let Some(c) = r.construct.as_ref() else { return };
    let mut current = materials(world, e, c);
    if !super::construct_block::can_repair(world, player, e, c, &current) {
        return;
    }
    let hits = c.hits_to_complete.max(1);
    let total = c.ingredients.iter().map(|(_, a)| a).sum::<f32>();
    let max = crate::combat::health_port::max_health(world, e);
    let (mut added, mut health) = (false, 0.0f32);
    for (i, (name, amount)) in c.ingredients.iter().enumerate() {
        let Some(itemid) = world.resource::<ItemDefinitions>().by_name(name).map(|d| d.itemid) else { continue };
        let remaining = (amount - current[i] as f32).max(0.0);
        if remaining == 0.0 {
            continue;
        }
        let per_hit = crate::math::mathf::ceil_to_int(amount / hits as f32);
        let have = crate::building::pay::get_amount(world, player, itemid);
        let n = per_hit.min(have).min(crate::math::mathf::floor_to_int(remaining));
        if n <= 0 {
            build_failed(world, player, itemid);
            continue;
        }
        current[i] += n;
        for item in crate::building::pay::take(world, player, itemid, n) {
            crate::building::pay::remove_item(world, &item);
        }
        crate::entity::rpc::command(world, player, "note.inv", &[itemid.to_string(), (-n).to_string()]);
        added = true;
        health += max * (amount / total) * (n as f32 / amount);
    }
    if !added {
        return;
    }
    let done = c.ingredients.iter().zip(&current).all(|((_, a), &have)| have as f32 >= *a);
    let restaged = state(c, &materials(world, e, c)) != state(c, &current);
    world.entity_mut(e).insert(Construction(current));
    if health != 0.0 {
        set_health(world, e, (crate::combat::state::health(world, e) + health).min(max));
    }
    world.entity_mut(e).insert(NetworkDirty);
    if restaged {
        crate::entity::cast_noclip::mark_placed(world, e);
    }
    if done {
        super::repair::effect(world, e, r.full_effect.as_deref().unwrap_or(super::repair::FX_FULL));
        construction_complete(world, e, c);
    } else {
        super::repair::effect(world, e, r.effect.as_deref().unwrap_or(super::repair::FX_REPAIR));
    }
}

/// EnsureCurrentMaterialsValid over the saved `addedResources`.
fn materials(world: &World, e: Entity, c: &Construct) -> Vec<i32> {
    let saved = world.get::<Construction>(e).map(|m| m.0.clone()).or_else(|| {
        world.get::<Restored>(e).and_then(|r| r.0.constructable_entity.as_ref()).map(|m| m.added_resources.clone())
    });
    let mut m = saved.unwrap_or_default();
    m.resize(c.ingredients.len(), 0);
    m
}

/// port: ConstructableEntity.UpdateState — the stage index of GetTotalMaterialFraction; a change
/// stamps `timePlaced`.
#[crate::probe::hit]
fn state(c: &Construct, current: &[i32]) -> i32 {
    let (mut have, mut total) = (0.0f32, 0.0f32);
    for ((_, amount), &n) in c.ingredients.iter().zip(current) {
        have += (n as f32).min(*amount);
        total += amount;
    }
    let fraction = if total > 0.0 { have / total } else { 0.0 };
    let n = c.states as i32;
    crate::math::mathf::floor_to_int(fraction * n as f32).mono_clamp(0, (n - 1).max(0))
}

/// port: ConstructableEntity.OnBuildFailedResources
#[crate::probe::hit]
fn build_failed(world: &mut World, player: Entity, itemid: i32) {
    let conn = world.get::<crate::entity::player::Player>(player).and_then(|p| p.owner);
    let (Some(conn), Some(id)) = (conn, world.get::<Networkable>(player).map(|n| n.id)) else { return };
    let name = world.resource::<StringPool>().get(BUILD_FAILED);
    crate::entity::rpc::client_rpc(&mut world.resource_mut::<crate::net::Outbox>(), conn, id, name, itemid.to_le_bytes().to_vec());
}

/// port: ConstructableEntity.OnConstructionComplete — killed, `entityToSpawn` spawned in its pose
/// with its OwnerID, then `spawnEffect` at that position.
#[crate::probe::hit]
fn construction_complete(world: &mut World, e: Entity, c: &Construct) {
    let owner = crate::deployable::signs::access::owner(world, e);
    let Some(tf) = world.get::<Transform>(e).cloned() else { return };
    crate::entity::kill::kill(world, e);
    let Some(prefab) = c.entity_to_spawn.as_deref().and_then(|p| world.resource::<Prefabs>().id_of(p)) else { return };
    let one = crate::math::Vec3::new(1.0, 1.0, 1.0);
    let Some(spawned) = crate::entity::spawn::create_prefab(world, prefab, tf.position, tf.rotation, one) else { return };
    crate::deployable::signs::access::set_owner(world, spawned, owner);
    crate::building::unplanned::before_server_init(world, spawned);
    crate::lifecycle::server_init(world, spawned);
    crate::children::spawn_with_first_update(world, spawned, |w| crate::entity::network::send_network_update_immediate(w, spawned));
    if let Some(fx) = &c.spawn_effect {
        let up = rsf_physics::v3(0.0, 1.0, 0.0);
        crate::combat::effects::run_at(world, fx, tf.position.into(), up, 0);
    }
}

/// port: ConstructableEntity.Save — `currentMaterials`, sized to the ingredients since ServerInit.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: crate::entity::save::SaveInfo, msg: &mut rsf_proto::generated::protobuf::Entity) {
    crate::entity::class_saves::save_components(world, e, info, msg);
    let Some(c) = crate::deployable::ctx::prefab(world, e).and_then(|p| p.fields.repair.construct.as_ref()) else { return };
    msg.constructable_entity = Some(Box::new(rsf_proto::generated::protobuf::ConstructableEntity { added_resources: materials(world, e, c) }));
}
