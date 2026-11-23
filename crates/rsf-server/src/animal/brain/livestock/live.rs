//! `rsf.livestock.live`: the restored herd's FSMs drive it. Each animal's writes reach the world
//! right after its own tick, in queue order (vanilla writes inside the tick, so later animals see
//! them). Every pin on their outputs is dropped, seen animals' included (`drop_pins`); pins on
//! inputs stay (research/ai/livestock.md § Live).

use bevy_ecs::prelude::*;
use rsf_ai::math::V3;
use rsf_ai::networking::Inputs;

use super::host::Ls;
use crate::entity::rpc::rpc_to_group;
use crate::gather::pins::SpawnPins;
use crate::truth::StringPool;

/// One tick's writes, taken from the host before the shadow drops them.
pub(super) struct Writes {
    flags: Vec<(i32, bool)>,
    sends: Vec<(&'static str, Vec<u8>)>,
    pose: Option<(V3, [f32; 4])>,
    net: Option<Inputs>,
}

/// `net`: NPCNetworking.Tick's reads after the FSM tick.
pub(super) fn take(ls: &mut Ls, net: Option<Inputs>) -> Writes {
    let mut flags = std::mem::take(&mut ls.h.flags);
    flags.extend(ls.flag_changes.drain(..).map(|(bit, on)| (bit as i32, on)));
    let pose = ls.h.parts.agent.as_ref().map(|g| (g.position, g.rotation));
    Writes { flags, sends: std::mem::take(&mut ls.h.sends), pose, net }
}

/// `w` on `e`: the owner's flag setters, its RPCs, NPCNetworking, then the agent's pose.
pub(super) fn apply(world: &mut World, e: Entity, w: Writes) {
    for (bit, on) in w.flags {
        crate::livestock::herd::set_networked_flag(world, e, bit, on);
    }
    for (name, args) in w.sends {
        let rpc = world.resource::<StringPool>().get(name);
        rpc_to_group(world, e, rpc, args);
    }
    if let Some(i) = w.net {
        crate::npc::networking::tick(world, e, &i);
    }
    if let Some(pose) = w.pose {
        super::super::place::place(world, e, pose);
    }
}

/// The live animals' pinned outputs, which their FSMs now produce: the unseen herd's FSM decisions
/// and a seen animal's wire stream (poses, RPCs, group switches, snapshots). Runs before
/// `puppet::init` takes `animals`.
pub(super) fn drop_pins(world: &mut World, ids: &[u64]) {
    let Some(mut pins) = world.get_resource_mut::<SpawnPins>() else { return };
    for id in ids.iter().map(u64::to_string) {
        pins.clocks.herd_state.remove(&id);
        pins.clocks.herd_flag.remove(&id);
    }
    let seen = pins.animals.pins.len();
    pins.animals.pins.retain(|p| !ids.contains(&p.uid));
    tracing::info!("rsf.livestock.live: {} animals, {} seen ones' wire pins dropped", ids.len(), seen - pins.animals.pins.len());
}
