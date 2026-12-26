//! A tiered deployable (sandbags) placed onto its lower tier: `Planner.GetUpgradeDeployable`, `CanUpgradeInPlace`,
//! `DoUpgrade`. `DoBuild` comes here when the item's deployable is not the one asked for.

use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3};

use super::defs::Construction;
use super::errors::{self, show_toast};
use super::socket_def::SocketKind;
use super::spawn::{Builder, spawn_construction};
use super::target::Placement;
use super::{BuildingDefs, Cx, blocked_by, pay};
use crate::combat::hurt::seconds_since_attacked;
use crate::entity::{Networkable, bounds};
use crate::truth::Prefabs;

const MAX_TIERS: usize = 8;

fn next_tier(world: &World, c: &Construction) -> Option<Arc<Construction>> {
    let path = c.deployable.as_ref()?.upgrades_to.as_deref()?;
    let id = world.resource::<Prefabs>().id_of(path)?;
    world.resource::<BuildingDefs>().get(id).filter(|c| c.deployable.is_some())
}

/// port: Planner.GetUpgradeDeployable(Deployable,BaseEntity) — the tier above `target`'s, walked up from the item's.
#[crate::probe::hit]
pub fn upgrade_deployable(world: &World, item: u32, target: Entity) -> Option<u32> {
    let target = world.get::<Networkable>(target)?.prefab_id;
    let mut tier = world.resource::<BuildingDefs>().get(item);
    for _ in 0..MAX_TIERS {
        let c = tier?;
        let above = next_tier(world, &c);
        if c.prefab_id == target {
            return above.map(|a| a.prefab_id);
        }
        tier = above;
    }
    None
}

/// port: Planner.CanUpgradeInPlace
#[crate::probe::port(world = cx.world, this = this, player = player, vector = super::upgrade_vector::can_upgrade_in_place)]
pub(super) fn can_upgrade_in_place(cx: &Cx, this: Entity, player: Entity, replaced: Entity, tier: &Construction) -> bool {
    let w = cx.world;
    let reach = tier.max_place_distance + 1.0;
    if crate::deployable::ctx::is(w, replaced, "BaseCombatEntity") {
        // TODO: `Creative.freeRepair` (no creative mode here) drops the cooldown.
        let (cooldown, since) = (crate::combat::repair_own::cooldown(w, replaced),seconds_since_attacked(w, replaced));
        if since <= cooldown {
            let left = rsf_vectors::cs_format::fixed_single(cooldown - since, 0);
            // Gotcha: formatted text, so the toast's phrase has no token (DoSimpleUpgrade sends phrase and argument).
            cx.error.set_owned(String::new(), errors::CANT_UPGRADE_RECENTLY_DAMAGED.1.replace("{0}", &left));
            return false;
        }
    }
    let eyes = crate::entity::player_eyes::eyes_position(w, player);
    if bounds::distance(w, replaced, eyes) > reach {
        cx.error.set(errors::TOO_FAR_AWAY);
        return false;
    }
    if !crate::entity::guards::is_visible_from(w, replaced, eyes, reach) {
        cx.error.set(errors::LINE_OF_SIGHT_BLOCKED);
        return false;
    }
    let Some(pos) = bounds::position(w, replaced) else { return false };
    passes_tier_placement(cx, this, player, tier, (pos, bounds::rotation_of(w, replaced)), replaced)
}

/// port: Planner.PassesTierPlacement
#[crate::probe::port(world = cx.world, this = this, player = player, vector = super::upgrade_vector::passes_tier_placement)]
pub(super) fn passes_tier_placement(cx: &Cx, this: Entity, player: Entity, tier: &Construction, pose: (Vec3, Quat), replaced: Entity) -> bool {
    let (pos, rot) = pose;
    use crate::privilege::lookup::{is_building_blocked_at, obb_of};
    if !tier.can_bypass_building_permission && is_building_blocked_at(cx.world, player, &obb_of(pos, rot, tier.bounds)) {
        cx.error.set(errors::NO_PERMISSION);
        return false;
    }
    if let Some(hit) = super::volume::check_hit(cx, tier, pos, rot, -1, Some(replaced)) {
        match blocked_by::blocked_by_error(cx, &hit) {
            Some(text) => cx.error.set_owned(String::new(), text),
            None => cx.error.set(errors::NOT_ENOUGH_SPACE),
        }
        return false;
    }
    passes_socket_mods(cx, tier, pos, rot, replaced)
}

/// port: Planner.PassesSocketMods — the mods of every `Socket_Free`.
#[crate::probe::port(world = cx.world, ent = None)]
fn passes_socket_mods(cx: &Cx, c: &Construction, position: Vec3, rotation: Quat, replaced: Entity) -> bool {
    (0..c.sockets.len()).filter(|&i| matches!(c.sockets[i].kind, SocketKind::Free(_) | SocketKind::FreeSnappable(_))).all(|i| {
        let mut place = Placement { position, rotation, is_populated: true, ignored_entity: Some(replaced), ..Placement::none() };
        super::socket_mod::check_socket_mods(cx, c, i, &mut place)
    })
}

/// port: Planner.DoUpgrade — the new tier in the old one's pose with its skin and health fraction; the old one is killed
/// after the item is paid.
#[crate::probe::hit(vector = super::upgrade_vector::do_upgrade)]
pub fn do_upgrade(world: &mut World, b: &Builder, replaced: Entity, tier: &Arc<Construction>) -> Option<Entity> {
    let error = {
        let cx = Cx::new(world)?;
        (!can_upgrade_in_place(&cx, b.planner, b.player, replaced, tier)).then(|| cx.error.take().phrase)
    };
    if let Some(phrase) = error {
        tracing::debug!(target: "rsf_server::validate", "DoPlace rejected: upgrade in place {phrase:?}");
        if let Some((token, english)) = phrase.filter(|(_, e)| !e.is_empty()) {
            show_toast(world, b.player, (&token, &english), &[]);
        }
        return None;
    }
    let pos = bounds::position(world, replaced)?;
    let rot = bounds::rotation_of(world, replaced);
    let keeps = world.resource::<crate::config::ServerConfig>().decay.upgrade_keeps_health;
    let fraction = if keeps { crate::combat::health_port::health_fraction(world, replaced) } else { 1.0 };
    let skin = world.get::<super::Placed>(replaced).map_or(0, |p| p.skin);
    let builder = Builder {
        condition: Some(fraction * b.condition.unwrap_or(1.0)),
        item_skin: if skin != 0 { skin } else { b.item_skin },
        ..*b
    };
    let e = spawn_construction(world, tier, pos, rot, &builder, Some(replaced))?;
    crate::entity::cast_noclip::mark_placed(world, e);
    crate::plugins::hooks::entity_built(world, b.planner, b.player, e);
    if let Some(parent) = crate::children::parent_of(world, replaced) {
        crate::children::parenting::set_parent(world, e, Some(parent), 0, true, false);
    }
    // OnConstructionBuilt. TODO: ProcessMissionEvent(DEPLOY) (no mission event for placements here).
    crate::entity::held::take_deployed_ownership(world, e, b.planner);
    if let Some(fx) = tier.deployable.as_ref().and_then(|d| d.place_effect.clone()) {
        crate::combat::effects::run_at(world, &fx, pos, rsf_physics::v3(0.0, 1.0, 0.0), 0);
    }
    if !crate::plugins::hooks::pay_for_placement(world, b.planner, b.player, tier.prefab_id) {
        pay::pay(world, b.player, &[], Some(b.item_uid));
    }
    crate::entity::kill::kill(world, replaced);
    super::simple_upgrade::placed_now(world, e);
    Some(e)
}
