//! WaterWheelMountable: the treadmill seat of an ElectricWaterWheel. `Reserved11` while a fed rider
//! holds forward; the wheel's `PowerUpdate` reads it (`io::queues::ServerEnv::wheel_mountable`).

use bevy_ecs::prelude::*;

use crate::base::flags::RESERVED11;
use crate::deployable::ctx;
use crate::entity::player::Player;
use crate::entity::player::buttons::FORWARD;
use crate::metabolism::Metabolism;

/// `lastToastWarning`'s stamp (a `TimeSince` starts at 0).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct LastToast(f32);

const NEED_SUSTENANCE: (&str, &str) = ("waterwheel.needSustenance", "Too hungry to use...");

pub fn is(world: &World, seat: Entity) -> bool {
    ctx::is(world, seat, "WaterWheelMountable")
}

fn field(world: &World, seat: Entity, name: &str) -> f32 {
    ctx::prefab(world, seat).and_then(|p| p.io.as_ref()?.get(name)?.as_f64()).unwrap_or(10.0) as f32
}

/// `AnyMounted()`, `HasFlag(Reserved11)`.
pub fn state(world: &World, seat: Entity) -> (bool, bool) {
    (super::mount::mounted_on(world, seat).is_some(), crate::base::flags::has(world, seat, RESERVED11))
}

/// port: WaterWheelMountable.PlayerServerInput — a hungry rider gets a toast (at most every 2 s);
/// running drains calories and hydration per minute.
#[crate::probe::hit]
pub fn player_server_input(world: &mut World, player: Entity, seat: Entity) {
    if !is(world, seat) {
        return;
    }
    let forward = world.get::<Player>(player).is_some_and(|p| p.buttons.0 & FORWARD != 0);
    let hungry = world.get::<Metabolism>(player).is_some_and(|m| m.calories.value < field(world, seat, "caloriesRequired"));
    let (now, dt) = (crate::determinism::start::time(world), world.resource::<crate::sim::SimTime>().delta);
    let last = world.get::<LastToast>(seat).map_or(0.0, |l| l.0);
    if hungry && now - last > 2.0 {
        crate::base::toast(world, player, 1, NEED_SUSTENANCE);
        world.entity_mut(seat).insert(LastToast(now));
    }
    if forward && !hungry {
        let (cal, hyd) = (field(world, seat, "calorieDrainPerMinute"), field(world, seat, "hydrationDrainPerMinute"));
        if let Some(mut m) = world.get_mut::<Metabolism>(player) {
            m.calories.value -= cal / 60.0 * dt;
            m.hydration.value -= hyd / 60.0 * dt;
        }
        crate::metabolism::send::send_changes(world, player);
    }
    let running = state(world, seat).0 && !hungry && forward;
    ctx::set(world, seat, RESERVED11, running);
}

/// port: WaterWheelMountable.OnPlayerDismounted
#[crate::probe::hit]
pub fn on_player_dismounted(world: &mut World, seat: Entity) {
    if is(world, seat) {
        ctx::set(world, seat, RESERVED11, false);
    }
}

/// port: WaterWheelMountable.AttemptMount — `false`: refused before BaseMountable's checks.
#[crate::probe::hit]
pub fn attempt_mount(world: &World, player: Entity, seat: Entity) -> bool {
    if !is(world, seat) {
        return true;
    }
    let at = world.get::<crate::entity::Transform>(player).map_or(rsf_physics::Vec3::ZERO, |t| t.position.into());
    let open = is_mounting_from_open_side(world, seat, at);
    if !open {
        tracing::debug!(target: "rsf_server::validate", "RPC_WantsMount: WaterWheelMountable.IsMountingFromOpenSide");
    }
    open
}

/// port: WaterWheelMountable.IsMountingFromOpenSide — from in front of the anchor only.
#[crate::probe::hit]
fn is_mounting_from_open_side(world: &World, seat: Entity, from: rsf_physics::Vec3) -> bool {
    use rsf_physics::math::unity::{normalized_managed, rotate_native};
    let (_, q) = super::mount::seat_frame(world, seat);
    let forward = rotate_native(q, rsf_physics::v3(0.0, 0.0, 1.0));
    crate::math::unity::dot_v(normalized_managed(from - super::mount::anchor_position(world, seat)), forward) > 0.2
}
