//! The lab's `WakeAIZ` stops ticking over an empty grid; an NPC that walks into one of its cells starts it again
//! (`SubscribePlayerChanges`: `Grid.Move` of any BasePlayer).

use bevy_ecs::prelude::{Entity, World};

use crate::entity::invoke_handler::{InvokeHandler, cancel_invoke, is_invoking};
use crate::entity::position_net::network_position_tick;
use crate::math::Vec3;

const TICK: &str = "WakeAIZ.TickWakeAIZ";
const NPC: &str = "assets/rust.ai/agents/npcplayer/humannpc/scientist/scientistnpc_rhib.prefab";
/// Either side of the trigger's north edge, where the coaling tower recording's 5859 crossed at frame 439.
const OUTSIDE: Vec3 = Vec3::new(619.5, 0.1, -271.9);
const INSIDE: Vec3 = Vec3::new(620.1, 0.1, -272.6);

fn tick_to(w: &mut World, e: Entity, to: Vec3) {
    w.get_mut::<crate::entity::Transform>(e).unwrap().position = to;
    network_position_tick(w, e);
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and the install's cfg/ai"]
fn an_npc_entering_the_labs_cells_starts_its_wake_tick() {
    let mut sim = super::player_water::boot_with(|c| {
        c.determ.start_follows = true;
        c.ai.npc_live = true;
        c.ai.npc_designs = Some("/srv/agents/work/rust-builds/26139947/cfg/ai".into());
    });
    let w = sim.world_mut();
    crate::determinism::start::install_free(w);
    let lab = w.resource::<InvokeHandler>().listed_senders(TICK).next().expect("the map's lab");
    let id = w.resource::<crate::truth::Prefabs>().id_of(NPC).expect(NPC);
    let npc = crate::entity::spawn::create_entity(w, id, OUTSIDE, Vec3::ZERO).unwrap();
    tick_to(w, npc, OUTSIDE);
    cancel_invoke(w, lab, TICK);
    tick_to(w, npc, Vec3::new(OUTSIDE.x - 1.0, OUTSIDE.y, OUTSIDE.z));
    assert!(!is_invoking(w, lab, TICK), "a move inside its own cell");
    tick_to(w, npc, INSIDE);
    assert!(is_invoking(w, lab, TICK), "a cell the trigger subscribed");
}
