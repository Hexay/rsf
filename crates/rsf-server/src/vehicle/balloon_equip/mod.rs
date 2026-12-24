//! HotAirBalloon equipment (the armor): `RPC_ReqEquipItem` → `ItemModHABEquipment.ApplyToHAB`,
//! `HotAirBalloonArmor.Added` (max health and health), the panels' `HealthThresholdToggle`
//! (`panels.rs`), the armor's `Hurt` passed to its balloon, `RebuildMaxHealthFromEquipment` on
//! load. Status: docs/server/VEHICLES.md § Boats and balloons.

pub mod panels;

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, RpcMessage};
use rsf_physics::Vec3 as PVec3;

use crate::base::slots::Child;
use crate::combat::hit::HitInfo;
use crate::combat::hurt::Outcome;
use crate::entity::bounds::WorldTransform;
use crate::entity::rpc_server::RpcError;
use crate::entity::{Networkable, Transform};
use crate::truth::hab_equipment::HabEquipment;
use panels::Toggle;

const REQ_EQUIP: &str = "HotAirBalloon.RPC_ReqEquipItem";

/// The balloon's `_maxHealth` (from its first equipment change or load) and `NextUpgradeTime`.
#[derive(Component, Debug, Clone, Copy)]
pub struct HabEquip {
    pub max_health: f32,
    pub next_upgrade: f32,
}

fn is(world: &World, e: Entity, t: &str) -> bool {
    super::prefab(world, e).is_some_and(|i| i.is(t))
}

fn armor_health(world: &World, e: Entity) -> Option<f32> {
    super::prefab(world, e)?.fields.vehicle.as_ref()?.hab_armor_health
}

fn equipment(world: &mut World, hab: Entity) -> Vec<Entity> {
    super::engine::car::children(world, hab, "HotAirBalloonEquipment")
}

/// `_maxHealth` once equipment set it (`combat::max_health`'s HotAirBalloon arm).
pub fn max_health(world: &World, hab: Entity) -> Option<f32> {
    world.get::<HabEquip>(hab).map(|h| h.max_health)
}

pub fn on_rpc(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    let Some(decl) = crate::rpc_surface::dispatch::decl_for(world, target, msg.name_id).filter(|d| d.key == REQ_EQUIP) else {
        return Ok(false);
    };
    if crate::rpc_surface::dispatch::conditions(world, player, target, decl, msg)? {
        let itemid = NetReader::new(&msg.args).i32()?;
        req_equip_item(world, player, target, itemid);
    }
    Ok(true)
}

/// port: HotAirBalloon.RPC_ReqEquipItem — the player's first item of that id (main, belt, wear)
/// with an `ItemModHABEquipment` that `CanEquipToHAB`: applied, one used, `SendNetworkUpdateImmediate`.
#[crate::probe::hit]
fn req_equip_item(world: &mut World, player: Entity, hab: Entity, itemid: i32) {
    let Some(&uid) = crate::guns::ammo::find_items_by_itemid(world, player, itemid).first() else { return };
    let Some(eq) = world.resource::<crate::truth::ItemDefinitions>().get(itemid).and_then(|d| d.hab_equipment.clone()) else { return };
    if !can_equip_to_hab(world, hab, &eq) {
        tracing::debug!(target: "rsf_server::validate", "RPC_ReqEquipItem: CanEquipToHAB");
        return;
    }
    apply_to_hab(world, hab, &eq);
    crate::building::pay::use_item(world, player, uid);
    crate::entity::network::send_network_update_immediate(world, hab);
}

fn next_upgrade(world: &World, hab: Entity) -> f32 {
    world.get::<HabEquip>(hab).map_or(f32::NEG_INFINITY, |h| h.next_upgrade)
}

/// port: HotAirBalloon.CanModifyEquipment
#[crate::probe::hit]
pub fn can_modify_equipment(world: &World, hab: Entity) -> bool {
    crate::determinism::start::time(world) >= next_upgrade(world, hab)
}

/// port: ItemModHABEquipment.CanEquipToHAB (with GetEquipmentCount)
#[crate::probe::hit]
fn can_equip_to_hab(world: &mut World, hab: Entity, eq: &HabEquipment) -> bool {
    if !can_modify_equipment(world, hab) {
        return false;
    }
    let count = equipment(world, hab).into_iter().filter(|&c| world.get::<Networkable>(c).is_some_and(|n| n.prefab_id == eq.prefab)).count();
    let grounded = world.get::<super::balloon_ground::Grounded>(hab).is_some_and(|g| g.0);
    count < eq.max_equip_count as usize && (!eq.ground_equip_only || grounded)
}

/// port: ItemModHABEquipment.ApplyToHAB — the equipment at the balloon's pose, parented
/// (`OnChildAdded` → `Added` before its `Spawn`), then `applyEffect` on the balloon.
#[crate::probe::hit]
fn apply_to_hab(world: &mut World, hab: Entity, eq: &HabEquipment) {
    let (Some(tf), Some(net)) = (world.get::<Transform>(hab).copied(), world.get::<Networkable>(hab).cloned()) else { return };
    let one = crate::math::Vec3::new(1.0, 1.0, 1.0);
    let Some(e) = crate::entity::spawn::create_prefab(world, eq.prefab, tf.position, tf.rotation, one) else { return };
    // TODO(exact): the world pose stays the equip's as the balloon flies on
    world.entity_mut(e).insert((Child { parent: net.id, bone: 0 }, WorldTransform, crate::children::SpawnedBy(hab), Toggle::default()));
    set_mask_bytes(world, e, 0);
    if let Some(g) = net.group {
        crate::entity::groups::switch_group(world, e, g);
    }
    added(world, e, hab);
    update_equipment_health_toggles(world, hab, 0.0);
    crate::lifecycle::server_init(world, e);
    crate::children::spawn_with_first_update(world, e, |w| crate::entity::network::send_network_update_immediate(w, e));
    if let Some(mut t) = world.get_mut::<Toggle>(e) {
        t.delay_on_remove = eq.delay_next_upgrade_on_remove;
    }
    if let Some(fx) = eq.apply_effect.as_deref() {
        crate::combat::effects::run_on(world, fx, hab, 0, PVec3::ZERO, PVec3::ZERO, 0, 0);
    }
}

/// port: HotAirBalloonArmor.Added (not from a save) — `SetMaxHealth(MaxHealth() + AdditionalHealth)`,
/// then `health += AdditionalHealth` (clamped to the new max).
#[crate::probe::hit]
fn added(world: &mut World, armor: Entity, hab: Entity) {
    let Some(add) = armor_health(world, armor) else { return };
    let max = crate::combat::health_port::max_health(world, hab) +add;
    let next = next_upgrade(world, hab);
    world.entity_mut(hab).insert((HabEquip { max_health: max, next_upgrade: next }, crate::entity::NetworkDirty));
    let h = crate::combat::state::health(world, hab).min(max);
    crate::combat::state::set_any_health(world, hab, (h + add).min(max));
}

/// port: HotAirBalloon.OnHealthChanged's `UpdateEquipmentHealthToggles(healed fraction)`
/// (`combat::hurt::set_health`).
#[crate::probe::hit]
pub fn on_health_changed(world: &mut World, e: Entity, old: f32, new: f32) {
    let Some(max) = max_health(world, e) else { return };
    let healed = if new > old { (new - old) / max } else { 0.0 };
    update_equipment_health_toggles(world, e, healed);
}

/// port: HotAirBalloon.UpdateEquipmentHealthToggles —
/// a changed mask goes out as the equipment's packed sync var.
/// port: HotAirBalloonEquipment.UpdateArmorPanels
#[crate::probe::hit]
fn update_equipment_health_toggles(world: &mut World, hab: Entity, healed: f32) {
    let fraction = crate::combat::state::health(world, hab) / crate::combat::health_port::max_health(world, hab);
    for eq in equipment(world, hab) {
        let entries = super::prefab(world, eq).map(|i| i.components.thresholds.clone()).unwrap_or_default();
        let (Some(old), false) = (mask(world, eq), entries.is_empty()) else { continue };
        let Some(mut t) = world.get_mut::<Toggle>(eq) else { continue };
        if healed > 0.0 {
            panels::note_healing(&mut t, healed);
        }
        let new = panels::update_detached_mask(&mut t, &entries, old, fraction);
        if new != old {
            set_mask_bytes(world, eq, new);
            crate::entity::sync_vars::queue(world, eq, 0, layout);
        }
    }
}

fn layout(b: &[u8]) -> Option<Vec<std::ops::Range<usize>>> {
    (b.len() >= 4).then(|| std::iter::once(0..4).collect())
}

/// `DetachedPanelsSync`.
fn mask(world: &World, eq: Entity) -> Option<i32> {
    let b = crate::entity::sync_vars::bytes(world, eq)?;
    Some(i32::from_le_bytes(b.get(..4)?.try_into().ok()?))
}

fn set_mask_bytes(world: &mut World, eq: Entity, m: i32) {
    if let Some(mut r) = world.get_mut::<crate::entity::saved::Restored>(eq)
        && let Some(b) = r.0.base_entity.as_deref_mut()
    {
        b.sync_vars = Some(m.to_le_bytes().to_vec());
    }
}

/// port: HotAirBalloon.Hurt's `NoteBalloonDamage` to each equipment (before the damage).
#[crate::probe::hit]
pub fn note_balloon_damage(world: &mut World, hab: Entity, info: &HitInfo) {
    if world.get::<HabEquip>(hab).is_none() || info.hit_position_world == PVec3::ZERO {
        return;
    }
    let (root, q) = crate::entity::bounds::world_frame(world, hab);
    let local = q.conjugate().rotate(info.hit_position_world - root);
    let total = info.damage_types.total();
    for eq in equipment(world, hab) {
        if let Some(mut t) = world.get_mut::<Toggle>(eq) {
            panels::note_damage(&mut t, local, total);
        }
    }
}

/// port: HotAirBalloonArmor.Hurt — parented to a balloon: the balloon's `Hurt` with the armor's
/// `baseProtection`.
#[crate::probe::hit]
pub fn armor_owner(world: &World, e: Entity) -> Option<Entity> {
    if !is(world, e, "HotAirBalloonArmor") {
        return None;
    }
    crate::children::parent_of(world, e).filter(|&p| is(world, p, "HotAirBalloon"))
}

/// port: HotAirBalloon.OnChildRemoved → HotAirBalloonArmor.Removed — `DelayNextUpgrade(DelayNextUpgradeOnRemoveDuration)`
/// on the balloon (`entity::kill`).
#[crate::probe::hit]
pub fn on_kill(world: &mut World, e: Entity) {
    let Some(hab) = armor_owner(world, e) else { return };
    let delay = world.get::<Toggle>(e).map_or(0.0, |t| t.delay_on_remove);
    delay_next_upgrade(world, hab, delay);
}

/// port: HotAirBalloon.DelayNextUpgrade
#[crate::probe::hit]
fn delay_next_upgrade(world: &mut World, hab: Entity, delay: f32) {
    let at = crate::determinism::start::time(world) + delay;
    if at > next_upgrade(world, hab) {
        let max_health = max_health(world, hab).unwrap_or_else(|| crate::combat::max_health::base_max_health(world, hab));
        world.entity_mut(hab).insert(HabEquip { max_health, next_upgrade: at });
    }
}

/// The balloon's `Hurt` for a hit on its armor (`combat::structure::hurt`).
pub fn armor_hurt(world: &mut World, armor: Entity, hab: Entity, info: &mut HitInfo) -> Outcome {
    if crate::combat::state::is_dead(world, hab) {
        return Outcome::Alive;
    }
    note_balloon_damage(world, hab, info);
    let dead = crate::combat::hurt::base_hurt(world, hab, info, |w, i| crate::combat::structure::scale_damage(w, armor, i));
    if dead && crate::combat::hurt::die(world, hab) { Outcome::PassedOnDied(hab) } else { Outcome::Alive }
}

/// port: HotAirBalloonEquipment.Health — as Save writes it: the balloon's.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut rsf_proto::generated::protobuf::Entity) {
    let Some(hab) = armor_owner(world, e).or_else(|| crate::children::parent_of(world, e).filter(|_| is(world, e, "HotAirBalloonEquipment"))) else { return };
    if let Some(bc) = msg.base_combat.as_mut() {
        bc.health = crate::combat::state::health(world, hab);
    }
}

/// port: HotAirBalloon.PostServerLoad's `RebuildMaxHealthFromEquipment` (no `maxHealthOverride`):
/// start health plus each armor's, and the saved health back (`combat::hurt::server_init`
/// clamped it to the start health). The rest of PostServerLoad is a live snapshot's (skipped).
#[crate::probe::hit]
pub fn post_server_load(world: &mut World) {
    let habs: Vec<Entity> = world.query::<(Entity, &Networkable)>().iter(world).map(|(e, _)| e).filter(|&e| is(world, e, "HotAirBalloon")).collect();
    for hab in habs {
        let armor: f32 = equipment(world, hab).into_iter().filter_map(|c| armor_health(world, c)).sum();
        if armor == 0.0 || crate::combat::max_health::max_health_override(world, hab) > 0.0 {
            continue;
        }
        let max = crate::combat::health_port::max_health(world, hab) +armor;
        world.entity_mut(hab).insert(HabEquip { max_health: max, next_upgrade: f32::NEG_INFINITY });
        let saved = world.get::<crate::entity::saved::Restored>(hab).and_then(|r| r.0.base_combat.as_deref()).map(|c| c.health);
        if let Some(h) = saved.filter(|h| !h.is_nan()) {
            crate::combat::hurt::set_health(world, hab, h.min(max));
        }
        for c in equipment(world, hab) {
            world.entity_mut(c).insert(Toggle::default());
        }
    }
}
