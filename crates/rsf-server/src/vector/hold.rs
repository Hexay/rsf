//! State the pre saves record that ours' restore replaces or takes from entities outside the vector, put back after the
//! build and dropped by [`release`].

use bevy_ecs::prelude::{Entity, World};
use rsf_proto::generated::protobuf::Entity as ProtoEntity;
use rsf_vectors::Vector;
use rsf_vectors::format::Node;
use serde_json::Value;

use super::FromValue;
use crate::entity::NetIndex;
use crate::entity::saved::Restored;
use crate::loot::LootInventory;
use crate::persist::clocks::LoadedAt;
use crate::sim::SimTime;

/// `ServerInit`'s container has no uid until Load or `OnInventoryFirstCreated` (it saves as 0); ours' restore gives one.
pub fn no_container_uid(world: &mut World, e: Entity, r: &ProtoEntity) {
    let unset = r.storage_box.as_deref().and_then(|s| s.contents.as_deref()).is_some_and(|c| c.uid.0 == 0);
    if unset && let Some(mut i) = world.get_mut::<LootInventory>(e) {
        i.0.uid = 0;
    }
}

/// `ProtoBuf.VendingMachine` goes back to its pool with "" strings (`ResetToPool`): only the first marker the entry
/// snapshot saved can lack the token, no later save does.
pub fn pooled_token(world: &mut World, e: Entity) {
    if !crate::deployable::ctx::is(world, e, "VendingMachineMapMarker") {
        return;
    }
    let record = world.get_mut::<Restored>(e);
    if let Some(vm) = record.and_then(|r| r.into_inner().0.vending_machine.as_deref_mut()) {
        vm.translation_token.get_or_insert_default();
    }
}

/// A placed OrnateFrame's null `FrameText`: its save writes "".
pub fn null_text(world: &mut World, e: Entity, n: &Node) -> Result<(), String> {
    const TEXT: &str = "__sync_FrameText";
    match n.v.get(TEXT) {
        Some(Value::Null) if n.ty == "OrnateFrame" => super::fields::set(world, e, TEXT, &Value::Null),
        _ => Ok(()),
    }
}

/// `sheltersPerPlayer` in a player's save: a shelter that is no node counts as net id 0.
pub fn shelters(world: &mut World, r: &ProtoEntity) {
    let Some(p) = r.base_player.as_deref().filter(|p| p.shelter_count > 0) else { return };
    let lists = &mut world.resource_mut::<NetIndex>().into_inner().1.shelters.lists;
    let list = lists.entry(p.userid).or_default();
    while i32::try_from(list.len()).is_ok_and(|n| n < p.shelter_count) {
        list.push(0);
    }
}

pub fn release(world: &mut World) {
    world.remove_resource::<LoadedAt>();
    let lists = &mut world.resource_mut::<NetIndex>().into_inner().1.shelters.lists;
    lists.values_mut().for_each(|l| l.retain(|id| *id != 0));
    lists.retain(|_, l| !l.is_empty());
}

/// A ResearchTable saves `researchFinishedTime - realtime`: the record's part counts from its own save's realtime.
pub fn research_clock(world: &mut World, v: &Vector, records: &[ProtoEntity]) {
    if !records.iter().any(|r| r.research_table.is_some()) {
        return;
    }
    let Some(real) = v.this().and_then(|n| n.save_rt.as_ref()).and_then(<f32 as FromValue>::from_value) else { return };
    let time = world.resource::<SimTime>().seconds();
    world.insert_resource(LoadedAt { time, real });
}
