//! `State_Dead` for an animal without a brain (`rsf_ai::animal::dead`): its death clip plays, then
//! `StartRagdoll` is due (`brain::death`). A puppet waits from vanilla's own pinned death montage.
//! No save holds the wait: vanilla's `Invoke` isn't saved and nothing re-enters the state after a
//! load, so an animal saved while dying stays, dead (`BaseCombatEntity.Load`).

use bevy_ecs::prelude::*;
use rsf_ai::animal::dead::Dead;
use rsf_ai::livestock::flags;

use super::brain::env::anim_hash;
use super::pins::{RpcPin, hex};
use super::puppet;
use crate::base::flags::{RESERVED1, has};
use crate::combat::hit::HitInfo;
use crate::entity::invoke::Invoke;
use crate::entity::{Networkable, Transform, invoke_lockstep as invokes};
use crate::truth::{Prefabs, StringPool};

const PLAY_MONTAGE: &str = "CL_PlayMontageDelayed";

fn of(world: &World, e: Entity) -> Option<Dead> {
    world.resource::<Prefabs>().deaths.get(&world.get::<Networkable>(e)?.prefab_id).cloned()
}

/// `State_Dead.OnStateEnter`; `info` `None`: a null HitInfo (old age).
/// TODO(exact): vanilla enters on its FSM's next tick after `OnDied` (0 to 0.5 s on), and a
/// running animal plays the forward clip: neither the tick nor the speed exists without a brain.
pub fn on_died(world: &mut World, e: Entity, info: Option<&HitInfo>) {
    let (Some(dead), Some(uid)) = (of(world, e), world.get::<Networkable>(e).map(|n| n.id.0)) else {
        return super::brain::start_ragdoll(world, e);
    };
    death_effect(world, e, &dead);
    if let Some(due) = puppet::death_due(world, uid) {
        let left = (due - crate::clocks::vanilla::time(world)).max(0.0);
        return invokes::invoke(world, e, Invoke::StartRagdoll, left as f32);
    }
    if let Some(wait) = natural_pose(world, e, &dead, info.is_none()) {
        return invokes::invoke(world, e, Invoke::StartRagdoll, wait);
    }
    let Some(clip) = dead.clip(hit_ahead(world, e, info), has(world, e, RESERVED1)) else {
        return super::brain::start_ragdoll(world, e);
    };
    if !puppet::is_puppet(world, uid) {
        let rpc = world.resource::<StringPool>().get(PLAY_MONTAGE);
        crate::entity::rpc::rpc_to_group(world, e, rpc, anim_hash(&clip.name).to_le_bytes().to_vec());
    }
    invokes::invoke(world, e, Invoke::StartRagdoll, dead.wait(clip));
}

/// port: Rust.Ai.Gen2.State_ScientistDead.OnStateEnter — its `DeathEffect`, before `State_Dead`'s own.
#[crate::probe::hit]
fn death_effect(world: &mut World, e: Entity, dead: &Dead) {
    let (Some(path), Some(tf)) = (&dead.effect, world.get::<Transform>(e)) else { return };
    let at = tf.position.into();
    crate::combat::effects::run_at(world, path, at, rsf_physics::v3(0.0, 1.0, 0.0), 0);
}

/// A puppet's pinned RPC: a death clip of its species starts the wait there, before or after ours
/// counts it dead.
pub fn pinned(world: &mut World, e: Entity, uid: u64, rpc: &RpcPin) {
    if rpc.name != world.resource::<StringPool>().get(PLAY_MONTAGE) {
        return;
    }
    let Some(dead) = of(world, e) else { return };
    let args = hex(&rpc.args);
    let played = |c: &&rsf_ai::montage::Clip| args == anim_hash(&c.name).to_le_bytes();
    let Some(wait) = [&dead.static_clip, &dead.forward_clip, &dead.swimming_clip].into_iter().flatten().find(played).map(|c| dead.wait(c)) else { return };
    if invokes::pending(world, e, Invoke::StartRagdoll) {
        invokes::invoke(world, e, Invoke::StartRagdoll, wait);
    } else {
        puppet::note_death(world, uid, crate::clocks::vanilla::time(world) + f64::from(wait));
    }
}

/// `INaturalDeathPose` (`LivestockAnimal`): lying already, or gone quietly of old age; its wait.
/// TODO(exact): `IsLyingDown` also wants `poseHeldFor` past the lie-down clip.
fn natural_pose(world: &mut World, e: Entity, dead: &Dead, natural: bool) -> Option<f32> {
    if !crate::deployable::ctx::is(world, e, "LivestockAnimal") {
        return None;
    }
    let lying = [flags::SLEEPING, flags::RESTING, flags::LYING_IN].iter().any(|&f| has(world, e, f as i32));
    let wait = dead.pose_wait(natural, lying)?;
    if !lying {
        crate::livestock::herd::set_networked_flag(world, e, flags::SLEEPING as i32, true);
    }
    Some(wait)
}

/// `diedOfNaturalCauses || dot(attackNormal, forward) >= 0`.
fn hit_ahead(world: &World, e: Entity, info: Option<&HitInfo>) -> bool {
    let (Some(info), Some(tf)) = (info, world.get::<Transform>(e)) else { return true };
    let (n, r) = (info.attack_normal(), tf.rotation);
    let q = crate::math::unity::euler(rsf_physics::v3(r.x, r.y, r.z));
    let forward = rsf_ai::math::rotate([q.x, q.y, q.z, q.w], [0.0, 0.0, 1.0]);
    rsf_ai::math::dot([n.x, n.y, n.z], forward) >= 0.0
}
