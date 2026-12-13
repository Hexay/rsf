//! The class-nested part of `Save(SaveInfo)`: each registered override ([`SaveLink`]) runs its base
//! class's link first, inside its own `#[hit]`, as vanilla's `base.Save(info)` does, so a vector's
//! direct callees (`vector::callees`) match. Links follow the prefab's truth chain; the most-derived
//! one runs from its own flat call site in `entity::save::save` ([`flat`]). Parts not registered stay
//! flat; one joins when a vector or oracle row needs its callee shape (research/translator-handover.md).

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use super::player::Player;
use super::save::SaveInfo;
use crate::probe::inventory;

/// One class's `Save` override.
pub struct SaveLink {
    pub class: &'static str,
    pub run: fn(&World, Entity, SaveInfo, &mut ProtoEntity),
}

inventory::collect!(SaveLink);

fn link(class: &str) -> Option<&'static SaveLink> {
    inventory::iter::<SaveLink>().find(|l| l.class == class)
}

/// `e`'s truth chain, most-derived first; none for a player (`save_player` nests BasePlayer's).
fn chain(world: &World, e: Entity) -> Option<&[String]> {
    if world.get::<Player>(e).is_some() {
        return None;
    }
    let id = world.get::<super::Networkable>(e)?.prefab_id;
    world.get_resource::<crate::truth::Prefabs>()?.get(id).map(|p| p.chain.as_slice())
}

/// Whether `class`'s flat call site saves `e`: false when a registered link derived from `class`
/// already nests it.
pub fn flat(world: &World, e: Entity, class: &str) -> bool {
    let Some(c) = chain(world, e) else { return true };
    let Some(at) = c.iter().position(|t| t == class) else { return true };
    !c[..at].iter().any(|t| link(t).is_some())
}

/// `base.Save(info)` from `class`'s override: the next registered link below it in `e`'s chain.
pub fn base(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity, class: &str) {
    let Some(c) = chain(world, e) else { return };
    let Some(at) = c.iter().position(|t| t == class) else { return };
    if let Some(l) = c[at + 1..].iter().find_map(|t| link(t)) {
        (l.run)(world, e, info, msg);
    }
}

/// port: BaseCombatEntity.Save — a non-player's `baseCombat` is its record's, kept current where
/// health changes (`combat::hurt`); a player's is `save_player`'s.
#[crate::probe::hit]
pub fn base_combat_save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    base(world, e, info, msg, "BaseCombatEntity");
}

inventory::submit! { SaveLink { class: "BaseCombatEntity", run: base_combat_save } }
