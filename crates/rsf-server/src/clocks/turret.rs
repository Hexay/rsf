//! `AutoTurret`'s idle sweep (`IdleTick`) and its `SendAimDir` broadcast, on vanilla's recorded
//! ticks; the sentries' targeting is `clocks::sentry`. Not ported: the offline/controlled
//! branches and the turret's own `ServerThink`/`InvokeRandomized` schedule (live play: no sweep).

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, v3};

use super::pins::{ClockPins, Tick, Turret, vec3};
use crate::deployable::ctx::{self, Args};
use crate::entity::groups::Groups;
use crate::entity::{Networkable, Transform};
use crate::math::unity;
use crate::rand::unity::UnityRandom;

const UP: Vec3 = v3(0.0, 1.0, 0.0);

/// The loaded record's `aimDir`, else `Vector3.forward` (the field's initializer).
fn loaded_aim(world: &World, e: Entity) -> Vec3 {
    world
        .get::<crate::entity::saved::Restored>(e)
        .and_then(|r| r.0.autoturret.as_deref())
        .map_or(unity::FORWARD, |a| v3(a.aim_dir.x, a.aim_dir.y, a.aim_dir.z))
}

fn forward(world: &World, e: Entity, tick: &Tick) -> Vec3 {
    if let Some(f) = tick.fwd {
        return vec3(f);
    }
    let r = world.get::<Transform>(e).map_or(crate::math::Vec3::ZERO, |t| t.rotation);
    unity::rotate(unity::euler(v3(r.x, r.y, r.z)), unity::FORWARD)
}

/// port: AutoTurret.IdleTick — the retarget's two draws come from the recorded state. Gotcha:
/// the rotation and `Mathf.Pow` here are libm-dependent (an ulp or so off Windows), so the
/// recorded state before the tick and the recorded retarget are taken over ours when present.
#[crate::probe::hit(vector = skip("replay stand-in: autoturret::aim::idle_tick owns the vectors"))]
pub fn idle_tick(world: &World, e: Entity, st: &mut Turret, tick: &Tick, dt: f32) {
    if let Some(aim) = tick.aim0 {
        st.aim = vec3(aim);
    }
    if let Some(target) = tick.target0 {
        st.target = vec3(target);
    }
    if let Some(s0) = tick.s0 {
        let mut r = UnityRandom::from_state(s0);
        r.range(4.0, 5.0);
        let q = unity::look_rotation(forward(world, e, tick), UP);
        let q = unity::mul(q, unity::angle_axis(r.range(-45.0, 45.0), UP));
        st.target = unity::rotate(q, unity::FORWARD);
        if let Some(want) = tick.target.map(vec3).filter(|&w| w != st.target) {
            tracing::debug!("turret {e:?}: retarget {:?}, vanilla {want:?}", st.target);
            st.target = want;
        }
    }
    st.aim = unity::mathx_lerp_v(st.aim, st.target, 2.0, dt);
}

/// The turret's idle state at its first recorded tick: vanilla's own when the tick carries it
/// (the window's slice starts mid-sweep, and `targetAimDir` is not saved). `lastSentAimDir` is not saved either, and nobody is
/// connected before a window, so it is its initializer and whoever comes first gets the aim at the next send.
/// TODO(exact): on a server that ran other sessions before the window it is the last aim those got.
pub fn init(world: &World, e: Entity, tick: &Tick) -> Turret {
    let aim = tick.aim0.map_or_else(|| loaded_aim(world, e), vec3);
    Turret { aim, target: tick.target0.map_or(unity::FORWARD, vec3), last_sent: unity::FORWARD }
}

/// The recorded `SendAimDir` run of turret `id`.
pub(super) fn send(world: &mut World, c: &mut ClockPins, id: u64) {
    let Some(e) = super::entity(world, id) else { return };
    let Some(st) = c.turrets.get_mut(&id) else { return };
    let player = crate::autoturret::replay::send_state(world, e, st);
    let targeting = player.unwrap_or_else(|| c.sentries.has_target(world, id));
    send_aim_dir(world, e, st.aim, &mut st.last_sent, targeting);
}

/// The frame's recorded `SendAimDir` runs, where InvokeHandler runs them: after Update, so who came into the turret's group in the
/// frame's UpdateSubscriptions gets the aim too; before the players' own `UpdateNetworkGroup` invokes, which stand behind the turrets'
/// in its curList (a turret's is added at its spawn, a player's at a move).
/// TODO(exact): curList's swap-remove can put a player's invoke into an earlier gap; no record has the list.
pub fn late_sends(world: &mut World) {
    let pins = world.get_resource_mut::<crate::gather::pins::SpawnPins>().filter(|p| !p.clocks.late_aims.is_empty());
    let Some(mut c) = pins.map(|mut p| std::mem::take(&mut p.clocks)) else { return };
    for id in std::mem::take(&mut c.late_aims) {
        send(world, &mut c, id);
    }
    world.resource_mut::<crate::gather::pins::SpawnPins>().clocks = c;
}

/// port: AutoTurret.SendAimDir — while targeting always, idle only when the aim moved over 1°;
/// and only with someone in the turret's group (`HasConnections`).
#[crate::probe::hit]
pub fn send_aim_dir(world: &mut World, e: Entity, aim: Vec3, last_sent: &mut Vec3, targeting: bool) {
    let watched = world
        .get::<Networkable>(e)
        .and_then(|n| n.group)
        .is_some_and(|g| !world.resource::<Groups>().subscribers(g).is_empty());
    if !watched || (!targeting && unity::angle_v(*last_sent, aim) <= 1.0) {
        return;
    }
    send_aim_dir_immediate(world, e, aim, last_sent);
}

/// port: AutoTurret.SendAimDirImmediate
#[crate::probe::hit]
pub fn send_aim_dir_immediate(world: &mut World, e: Entity, aim: Vec3, last_sent: &mut Vec3) {
    *last_sent = aim;
    ctx::rpc_group(world, e, "CLIENT_ReceiveAimDir", Args::new().vec3([aim.x, aim.y, aim.z]));
}
