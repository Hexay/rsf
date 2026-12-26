//! Whether the spray can may swap an entity for another item's prefab: `CanBeRedirectSwapped` and
//! `SprayCan.ValidateRedirectSwap`. The swap itself: `redirect_swap`.

use bevy_ecs::prelude::*;

use super::volume::DeployHit;
use super::{Cx, blocked_by, simple_upgrade, vis};
use crate::deployable::ctx;
use crate::entity::bounds;

/// `SprayCan.LastReskinError` with what else `ShowLastReskinError` sends.
#[derive(Debug)]
pub enum Refusal {
    Silent,
    Phrase(&'static str, &'static str),
    PhraseArg(&'static str, &'static str, String),
    /// `LastReskinErrorEntity`: named by the client.
    BlockedBy(Entity),
}

pub const BLOCKED_BY_SOMETHING: (&str, &str) = ("error_blockedbysomething", "Blocked by something");

/// `Vis.Entities`' mask in `CanBeRedirectSwapped`.
const SWAP_MASK: i32 = -2_145_386_240;

/// Classes whose `Reskin_Preserve` or `Reskin_Restore` keeps what `redirect_swap` does not.
const NOT_KEPT: [&str; 4] = ["StorageContainer", "IOEntity", "BaseLock", "ComputerStation"];

fn blocker(world: &World, e: Entity) -> Refusal {
    let named = Cx::new(world).and_then(|cx| blocked_by::translated_name(&cx, e)).is_some_and(|n| !n.is_empty());
    if named { Refusal::BlockedBy(e) } else { Refusal::Phrase(BLOCKED_BY_SOMETHING.0, BLOCKED_BY_SOMETHING.1) }
}

/// port: SimpleBuildingBlock.CanBeRedirectSwapped
/// port: Gate.CanBeRedirectSwapped
#[crate::probe::hit]
fn bounds_clear(world: &World, e: Entity) -> Result<(), Refusal> {
    const PASS: [&str; 5] = ["BuildingBlock", "SimpleBuildingBlock", "Door", "BaseOven", "Barricade"];
    let (Some(cx), Some(obb)) = (Cx::new(world), bounds::world_bounds(world, e)) else { return Ok(()) };
    let blocking = vis::colliders(cx.phys, &super::geom::obb_volume(&obb), SWAP_MASK)
        .into_iter()
        .filter_map(|h| vis::entity_of(world, h.owner))
        .find(|&o| o != e && !PASS.iter().any(|c| ctx::is(world, o, c)));
    blocking.map_or(Ok(()), |o| Err(blocker(world, o)))
}

/// port: BaseMountable.CanBeRedirectSwapped
// TODO(exact): the name is the streamer-mode one for a viewer in streamer mode.
#[crate::probe::hit]
fn nobody_mounted(world: &mut World, e: Entity) -> Result<(), Refusal> {
    let Some(p) = crate::vehicle::mount::get_mounted(world, e) else { return Ok(()) };
    let name = world.get::<crate::entity::player::Player>(p).map(|p| p.name.clone()).unwrap_or_default();
    Err(Refusal::PhraseArg("error_playerismounted", "Player {0} is mounted", name))
}

/// port: SprayCan.ValidateRedirectSwap
// TODO: AutoTurret's and BaseLock's CanBeRedirectSwapped, with the `Reskin_Preserve` of every class in `NOT_KEPT`.
// TODO: `Construction.lastPlacementError` when a socket mod refuses (silent here).
#[crate::probe::hit]
pub fn validate_redirect_swap(world: &mut World, e: Entity, item: i32) -> Result<(), Refusal> {
    if NOT_KEPT.iter().any(|c| ctx::is(world, e, c)) {
        tracing::debug!(target: "rsf_server::validate", "ChangeItemSkin: {e:?} would lose its state in a swap");
        return Err(Refusal::Silent);
    }
    if ctx::is(world, e, "SimpleBuildingBlock") || ctx::is(world, e, "Gate") {
        bounds_clear(world, e)?;
    }
    if ctx::is(world, e, "BaseMountable") {
        nobody_mounted(world, e)?;
    }
    match simple_upgrade::upgrade_block(world, e, item) {
        None => Ok(()),
        Some(None) => Err(Refusal::Silent),
        Some(Some(hit)) => {
            let by = match hit {
                DeployHit::EntityPrevent(o, _) => Some(o),
                DeployHit::Collider(h) => vis::entity_of(world, h.owner),
                DeployHit::PreventBuilding(_) | DeployHit::Volume => None,
            };
            Err(by.map_or(Refusal::Phrase(BLOCKED_BY_SOMETHING.0, BLOCKED_BY_SOMETHING.1), |o| blocker(world, o)))
        }
    }
}
