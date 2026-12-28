//! A talking NPC's per-type overrides (`GetConversationFor`, `UpdateFlags`, the conditions a
//! provider answers) and its prefab data. A provider type joins by its overrides being ported.

use std::sync::Arc;

use bevy_ecs::prelude::*;

use crate::deployable::ctx;
use crate::truth::conversations::{ConversationData, Conversations};
use crate::truth::talking_fields::{ResultAction, TalkingFields};

/// Types whose overrides ours ports (NPCSimpleMissionProvider, livestock and apartment vendors, the
/// tutorial NPC, the farm guard: TODO).
const PORTED: [&str; 2] = ["VehicleVendor", "NPCMissionProvider"];

pub fn ported(world: &World, npc: Entity) -> bool {
    ctx::prefab(world, npc).is_some_and(|i| PORTED.contains(&i.type_name.as_str()))
}

/// An `NPCTalking` of any type, ported or not.
pub fn is_talking(world: &World, npc: Entity) -> bool {
    fields(world, npc).is_some()
}

fn fields(world: &World, npc: Entity) -> Option<&TalkingFields> {
    ctx::prefab(world, npc)?.fields.npc.talking.as_ref()
}

/// The graphs of the prefab's `conversations`, in order (`None` where the dump lacks one).
fn conversations(world: &World, npc: Entity) -> Vec<Option<Arc<ConversationData>>> {
    let Some(f) = fields(world, npc) else { return Vec::new() };
    let all = world.resource::<Conversations>();
    f.conversations.iter().map(|n| all.get(n)).collect()
}

/// port: NPCTalking.GetConversationFor (VehicleVendor's too) — `conversations[0]`.
#[crate::probe::hit]
pub fn conversation_for(world: &World, npc: Entity) -> Option<Arc<ConversationData>> {
    conversations(world, npc).into_iter().next().flatten()
}

/// port: NPCTalking.GetConversationIndex
#[crate::probe::hit]
pub fn conversation_index(world: &World, npc: Entity, shortname: &str) -> i32 {
    conversations(world, npc).iter().position(|c| c.as_ref().is_some_and(|c| c.shortname == shortname)).map_or(-1, |i| i as i32)
}

/// `conversationResultActions`.
pub fn result_actions(world: &World, npc: Entity) -> Vec<ResultAction> {
    fields(world, npc).map(|f| f.result_actions.clone()).unwrap_or_default()
}

/// port: NPCTalking.UpdateFlags (virtual; VehicleVendor's sets Reserved1).
#[crate::probe::hit]
pub fn update_flags(world: &mut World, npc: Entity) {
    if ctx::is(world, npc, "VehicleVendor") {
        crate::vehicle::spawner::vendor::update_flags(world, npc);
    }
}

/// port: NPCTalking.ProviderBusy — Reserved1.
#[crate::probe::hit]
pub fn provider_busy(world: &World, npc: Entity) -> bool {
    ctx::has(world, npc, crate::base::flags::RESERVED1)
}

/// `ConditionType.VehiclePadRepaired`: a VehicleVendor's `Conversation_IsPadUsable`, else false.
pub fn is_pad_usable(world: &mut World, npc: Entity) -> bool {
    ctx::is(world, npc, "VehicleVendor") && crate::vehicle::spawner::vendor::conversation_is_pad_usable(world, npc)
}
