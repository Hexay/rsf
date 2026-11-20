//! `rsf.dumpnpc`: the NPC world check's dump (tests/npc_world.rs), as tools/tap ScenarioNpcs —
//! one line per live brain NPC by net id: `<netid> <type> <pos bits ×3> <state> <container>
//! <health bits> <target netid or 0>`.

use bevy_ecs::prelude::*;

use super::{Kind, NpcBrain};
use crate::entity::{Networkable, Transform};
use crate::truth::Prefabs;

/// Dumps collected by a test harness (absent: lines go to the log).
#[derive(Resource, Default)]
pub struct NpcDumps(pub Vec<Vec<String>>);

fn bits(f: f32) -> String {
    format!("0x{:08x}", f.to_bits())
}

pub(super) fn core_of(kind: &Kind) -> &rsf_npc::brain::Core {
    match kind {
        Kind::Scientist(b) => &b.core,
        Kind::Scarecrow(b) => &b.core,
    }
}

pub(super) fn core_mut(kind: &mut Kind) -> &mut rsf_npc::brain::Core {
    match kind {
        Kind::Scientist(b) => &mut b.core,
        Kind::Scarecrow(b) => &mut b.core,
    }
}

/// The brain's state and container.
pub(super) fn state_key(kind: &Kind) -> (i32, i32) {
    let c = core_of(kind);
    (c.current.map_or(-1, |s| s.as_i32()), c.current_container)
}

/// A state switch, at debug on `rsf_server::npc` (frame, net id, state, container, target).
pub(super) fn trace_switch(world: &World, e: Entity, id: u64, before: (i32, i32), kind: &Kind) {
    let now = state_key(kind);
    if now != before && tracing::enabled!(target: "rsf_server::npc", tracing::Level::DEBUG) {
        let frame = world.resource::<crate::sim::SimTime>().frame;
        let target = core_of(kind).memory.entity.get(0).unwrap_or(0);
        let prefab = world.get::<Networkable>(e).map_or(0, |n| n.prefab_id);
        let ty = world.resource::<Prefabs>().get(prefab).map_or("?", |p| p.type_name.as_str());
        tracing::debug!(target: "rsf_server::npc", "npc state f{frame} {id} {ty}: {} c{} -> {} c{} target {target}", before.0, before.1, now.0, now.1);
    }
}

pub fn dump(world: &mut World) -> usize {
    let mut q = world.query::<(Entity, &Networkable, &Transform, &NpcBrain)>();
    let mut rows: Vec<(u64, String)> = q
        .iter(world)
        .map(|(e, n, t, b)| {
            let core = core_of(&b.kind);
            let ty = world.resource::<Prefabs>().get(n.prefab_id).map_or("?".into(), |p| p.type_name.clone());
            let health = world.get::<crate::combat::hurt::Combat>(e).map_or(0.0, |c| c.health);
            let p = t.position;
            let state = core.current.map_or(-1, |s| s.as_i32());
            // a destroyed entity is Unity-null: 0, as the tap
            let target = core.memory.entity.get(0).filter(|id| world.resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(*id)).is_some_and(|&e| world.get_entity(e).is_ok())).unwrap_or(0);
            let line = format!("{} {ty} {} {} {} {state} {} {} {target}", n.id.0, bits(p.x), bits(p.y), bits(p.z), core.current_container, bits(health));
            (n.id.0, line)
        })
        .collect();
    rows.sort();
    let lines: Vec<String> = rows.into_iter().map(|r| r.1).collect();
    let n = lines.len();
    match world.get_resource_mut::<NpcDumps>() {
        Some(mut d) => d.0.push(lines),
        None => lines.iter().for_each(|l| tracing::info!("npc {l}")),
    }
    n
}
