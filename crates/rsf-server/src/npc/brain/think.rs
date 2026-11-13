//! `NPCPlayer.ServerThink_Internal`'s 0.1 s invoke: NPCs that are not load balanced (scarecrows)
//! think from it as well as from the Human queue, so they think on even frames too.

use bevy_ecs::prelude::*;

use super::{Kind, NpcAi, NpcBrain, with_host};

pub const SERVER_THINK: &str = "NPCPlayer.ServerThink_Internal";

/// `ServerMgr.Update`'s `AI.spliceupdates` (default on): the Human queue (`AIThinkManager`) runs
/// every other frame, the odd ones from vanilla's start frame (npcw1's thinks: f103, f109, f113…).
pub(super) fn human_queue_frame(world: &World) -> bool {
    let f = world.resource::<crate::sim::SimTime>().frame;
    let start = world.get_resource::<crate::determinism::start::StartFrame>().map_or(0, |s| s.frame);
    f.saturating_sub(start) % 2 == 1
}

/// port: NPCPlayer.IsLoadBalanced (HumanNPC and BasePet override it to true)
#[crate::probe::hit]
pub fn load_balanced(world: &World, prefab: u32) -> bool {
    world.resource::<crate::truth::Prefabs>().get(prefab).is_some_and(|i| i.is("HumanNPC") || i.is("BasePet"))
}

/// port: NPCPlayer.ServerThink_Internal (`ScarecrowNPC.ServerThink`: think if due)
#[crate::probe::hit]
pub fn server_think(world: &mut World, e: Entity) {
    if world.get::<crate::combat::hurt::Combat>(e).is_some_and(|c| c.dead) {
        return;
    }
    let Some(mut ai) = world.remove_resource::<NpcAi>() else { return };
    if let Some(mut brain) = world.entity_mut(e).take::<NpcBrain>() {
        with_host(world, e, &mut ai, &mut brain, |kind, h| {
            let t = h.now();
            match kind {
                Kind::Scientist(b) if b.should_server_think(t) => b.do_think(h),
                Kind::Scarecrow(b) if b.should_server_think(t) => b.do_think(h),
                _ => {}
            }
        });
        world.entity_mut(e).insert(brain);
    }
    world.insert_resource(ai);
}
