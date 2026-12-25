//! `rsf.livestock.live`: the restored herd's FSMs drive it. Each animal's writes reach the world
//! right after its own tick, in queue order (vanilla writes inside the tick, so later animals see
//! them). Every pin on their outputs is dropped, seen animals' included (`drop_pins`); pins on
//! inputs stay (research/ai/livestock.md § Live).

use bevy_ecs::prelude::*;
use rsf_ai::math::V3;
use rsf_ai::networking::Inputs;

use super::host::Ls;
use crate::entity::invoke::Invoke;
use crate::entity::invoke_lockstep::invoke;
use crate::entity::rpc::rpc_to_group;
use crate::gather::pins::SpawnPins;
use crate::truth::StringPool;

/// One tick's writes, taken from the host before the shadow drops them.
pub(super) struct Writes {
    flags: Vec<(i32, bool)>,
    pub(super) sends: Vec<(&'static str, Vec<u8>)>,
    pub(super) pose: Option<(V3, [f32; 4])>,
    net: Option<Inputs>,
    /// `MarkOvergrazed` positions (graze.rs).
    overgraze: Vec<V3>,
    /// The sense tick's AddFamiliarity calls (host.rs `credits`).
    credits: Vec<(u64, f32, f32)>,
    /// TryAdoptHome's cupboard (host.rs `adopted`).
    adopted: Option<u64>,
    /// PlayServerTick's `InvokeRepeating` (true) / `CancelInvoke` (false), in call order.
    montage: Vec<bool>,
    /// `ConsumeFromBarrel` calls (host.rs `drinks`).
    drinks: Vec<(u64, i32)>,
    /// `State_Dead`'s `Invoke(StartRagdoll)` delay (0: at once).
    pub(super) ragdoll: Option<f32>,
}

/// `net`: NPCNetworking.Tick's reads after the FSM tick.
pub(super) fn take(ls: &mut Ls, net: Option<Inputs>, overgraze: Vec<V3>) -> Writes {
    let mut flags = std::mem::take(&mut ls.h.flags);
    flags.extend(ls.flag_changes.drain(..).map(|(bit, on)| (bit as i32, on)));
    let pose = ls.h.parts.agent.as_ref().map(|g| (g.position, g.rotation));
    let (credits, drinks) = (std::mem::take(&mut ls.credits), std::mem::take(&mut ls.drinks));
    let now = std::mem::take(&mut ls.h.ragdoll_now).then_some(0.0);
    let ragdoll = ls.h.parts.ragdoll_at.take().map(|at| (at - ls.h.now) as f32).or(now);
    Writes { flags, sends: std::mem::take(&mut ls.h.sends), pose, net, overgraze, credits, adopted: ls.adopted.take(), montage: std::mem::take(&mut ls.h.montage_invokes), drinks, ragdoll }
}

/// `w` on `e`: its drink, the owner's flag setters, its RPCs, NPCNetworking, then the agent's pose.
pub(super) fn apply(world: &mut World, e: Entity, w: Writes) {
    for (container, drink) in w.drinks {
        crate::livestock::feed::consume_from_barrel(world, e, container, drink);
    }
    for (bit, on) in w.flags {
        crate::livestock::herd::set_networked_flag(world, e, bit, on);
    }
    // TODO(exact): vanilla credits inside the sense tick, before the FSM tick's flag sets and sends
    for (user, seconds, at) in w.credits {
        crate::livestock::familiarity::add_at(world, e, user, seconds, at);
    }
    if let Some(tc) = w.adopted {
        crate::livestock::sync::set_home_tc(world, e, tc);
    }
    for (name, args) in w.sends {
        let rpc = world.resource::<StringPool>().get(name);
        rpc_to_group(world, e, rpc, args);
    }
    for p in w.overgraze {
        crate::livestock::overgrazed::mark_overgrazed(world, crate::math::Vec3 { x: p[0], y: p[1], z: p[2] });
    }
    super::super::montage::queue(world, e, &w.montage);
    if let Some(delay) = w.ragdoll {
        invoke(world, e, Invoke::StartRagdoll, delay);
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
        pins.clocks.herd_pose.remove(&id);
    }
    // latched first: forgetting runs while credits are recorded, and theirs are now live
    pins.clocks.familiar_recorded();
    for id in ids.iter().map(u64::to_string) {
        pins.clocks.herd_familiar.remove(&id);
    }
    // MarkOvergrazed's only caller is a grazing FSM, and the pins don't name which animal grazed.
    // TODO(exact): an in-window spawn's grazes (not live) are lost with them
    pins.clocks.overgraze.clear();
    let seen = pins.animals.pins.len();
    pins.animals.pins.retain(|p| !ids.contains(&p.uid));
    tracing::info!("rsf.livestock.live: {} animals, {} seen ones' wire pins dropped", ids.len(), seen - pins.animals.pins.len());
}
