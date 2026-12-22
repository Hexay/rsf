//! `eyes.bodyRotation`: the facing vanilla throws drops along (`PlayerEyes.BodyForward`) and turns
//! a player's corpse to. `ServerInit` takes it from the transform (the spawn point's yaw, or the
//! save's rotation); a finalized tick that turned or validly moved the player sets it to
//! `Quaternion.Euler(viewAngles)`, a parent change re-expresses it (`TransformState`); `RespawnAt`
//! leaves it. A replay also applies vanilla's recorded values (BodyTap `body`, `clocks::pins`).

use bevy_ecs::prelude::*;
use crate::math::unity::builtins::euler3 as euler;
use rsf_physics::{Quat, quat};

use super::player::Player;
use crate::gather::pins::SpawnPins;

/// A use takes recorded values this far past ours' game clock: vanilla's record is stamped with
/// its frame's `Time.time`, which ours may reach a step later.
const AHEAD: f32 = 0.1;

fn yaw(q: Quat) -> Quat {
    euler(0.0, crate::math::unity::euler_angles(q).y, 0.0)
}

/// port: PlayerEyes.get_parentRotation — the parent's yaw, unless mounted or unparented.
#[crate::probe::hit]
pub(crate) fn parent_rotation(world: &World, e: Entity) -> Quat {
    if world.get::<crate::vehicle::Mounted>(e).is_some() {
        return Quat::IDENTITY;
    }
    world.get::<Player>(e).and_then(|p| p.parent).map_or(Quat::IDENTITY, |p| yaw(super::bounds::rotation_of(world, p.entity)))
}

/// port: PlayerEyes.get_rotation — `parentRotation * bodyRotation`.
/// An NPC (no `Player`) keeps its eyes in `ServerRotation`: its transform's (`NPCPlayer.SetAimDirection`).
#[crate::probe::hit]
pub fn rotation(world: &World, e: Entity) -> Quat {
    let body = world.get::<Player>(e).map_or_else(|| super::bounds::rotation_of(world, e), |p| p.body_rotation);
    crate::math::unity::mul(parent_rotation(world, e), body)
}

/// port: PlayerEyes.NetworkUpdate's `bodyRotation = Quaternion.Euler(viewAngles)` (ServerFinalizePlayers);
/// `view` is vanilla's viewAngles (`player_pins::view_angles`).
#[crate::probe::hit]
pub fn network_update(p: &mut Player, view: crate::math::Vec3) {
    p.body_rotation = euler(view.x, view.y, view.z);
}

/// ServerFinalizePlayers' `tickViewAngles != viewAngles` (Vector3 ==, approximate; once a frame
/// however many ticks came): raw angles, `transform.rotation` to identity [mobile mounts keep
/// theirs: not modelled], the broadcast and NetworkPositionTick's group update. Whether it turned.
pub fn finalize_view(world: &mut World, e: Entity, now: f32) -> bool {
    let Some(mut p) = world.get_mut::<Player>(e) else { return false };
    if crate::math::unity::eq_v(p.tick_view_angles.into(), p.view_angles.into()) {
        return false;
    }
    p.view_angles = p.tick_view_angles;
    p.transform_yaw = 0.0;
    let mut ent = world.entity_mut(e);
    ent.remove::<super::player_pins::PreWindowView>();
    ent.insert(super::PositionDirty);
    super::network::try_schedule_group_update(&mut ent, now);
    true
}

/// port: BasePlayer.TransformState's eyes part — `Euler(0, matrix.rotation.eulerAngles.y, 0) * bodyRotation`
/// for the old parent's `localToWorldMatrix`, then the new one's `worldToLocalMatrix`.
#[crate::probe::hit]
pub fn transform_state(world: &mut World, player: Entity, old: Option<Entity>, new: Option<Entity>) {
    let to_world = old.map(|o| yaw(super::bounds::rotation_of(world, o)));
    let to_local = new.map(|n| {
        let q = super::bounds::rotation_of(world, n);
        yaw(quat(-q.x, -q.y, -q.z, q.w))
    });
    let Some(mut p) = world.get_mut::<Player>(player) else { return };
    for m in [to_world, to_local].into_iter().flatten() {
        p.body_rotation = crate::math::unity::mul(m, p.body_rotation);
    }
}

fn q_of(bits: [u32; 4]) -> Quat {
    quat(f32::from_bits(bits[0]), f32::from_bits(bits[1]), f32::from_bits(bits[2]), f32::from_bits(bits[3]))
}

/// A recorded value replaces ours; a differing one is logged (target `body_facing`) as the port's check.
fn set(world: &mut World, e: Entity, q: Quat, site: &str) {
    let Some(mut p) = world.get_mut::<Player>(e) else { return };
    if p.body_rotation != q {
        tracing::debug!(target: "body_facing", "user {} {site}: ours {:?} vanilla {:?}", p.userid, p.body_rotation, q);
    }
    p.body_rotation = q;
}

/// Recorded values due by `until` for `player`, newest last.
fn take(world: &mut World, user: u64, until: f32) -> Vec<(Quat, String)> {
    let Some(mut pins) = world.get_resource_mut::<SpawnPins>() else { return Vec::new() };
    let Some(q) = pins.clocks.body.get_mut(&user.to_string()) else { return Vec::new() };
    let mut out = Vec::new();
    while q.front().is_some_and(|t| t.tt.is_some_and(|tt| f32::from_bits(tt) <= until)) {
        let Some(t) = q.pop_front() else { break };
        out.extend(t.q.map(|b| (q_of(b), t.state.clone().unwrap_or_default())));
    }
    out
}

/// Before a use (a launch, a corpse): vanilla's recorded `bodyRotation`s due by then.
pub fn apply_recorded(world: &mut World, player: Entity) {
    let Some(user) = world.get::<Player>(player).map(|p| p.userid) else { return };
    let game = world.resource::<crate::sim::SimTime>().seconds();
    for (q, site) in take(world, user, game + AHEAD) {
        set(world, player, q, &site);
    }
}

/// A recorded value due on the clock (`clocks::run`): a marker's snapshot, or a use ours had none for.
pub fn apply_due(world: &mut World, user: u64, tick: &crate::clocks::pins::Tick) {
    let Some(q) = tick.q.map(q_of) else { return };
    let mut players = world.query::<(Entity, &Player)>();
    let Some(e) = players.iter(world).find(|(_, p)| p.userid == user).map(|(e, _)| e) else { return };
    set(world, e, q, tick.state.as_deref().unwrap_or(""));
}
