//! `SimpleShark` (rsf_ai's port): ServerInit's water clamp, shrinkwrapped patrol ring (64 draws)
//! and `InvokeRandomized(CheckSleepState, 0, 1, 0.5)`, then Think every frame: patrol, chase, bite.
//! A recorded world's sharks move by its recording: no [`Shark`], ServerInit's draws alone.

mod host;

use bevy_ecs::prelude::*;
use rsf_ai::animal::shark::SimpleShark;

use self::host::Host;
use crate::combat::hit::HitInfo;
use crate::deployable::ctx;
use crate::entity::player::Player;
use crate::entity::{NetId, Networkable};
use crate::item_physics::net_position;

pub const CHECK_SLEEP_STATE: &str = "SimpleShark.CheckSleepState";

/// The shark's own state, on every shark that thinks.
#[derive(Component)]
pub struct Shark(SimpleShark);

/// The prefab's fields over the script's defaults.
fn from_prefab(world: &World, e: Entity) -> SimpleShark {
    let mut s = SimpleShark::default();
    let field = |name: &str| ctx::prefab(world, e)?.io.as_ref()?.get(name)?.as_f64().map(|v| v as f32);
    for (name, to) in [
        ("minSpeed", &mut s.min_speed),
        ("maxSpeed", &mut s.max_speed),
        ("minTurnSpeed", &mut s.min_turn_speed),
        ("maxTurnSpeed", &mut s.max_turn_speed),
        ("attackCooldown", &mut s.attack_cooldown),
        ("aggroRange", &mut s.aggro_range),
        ("obstacleDetectionRadius", &mut s.obstacle_detection_radius),
    ] {
        if let Some(v) = field(name) {
            *to = v;
        }
    }
    s
}

/// Runs `f` on `e`'s state, held out of the world meanwhile; `None` for anything else.
fn with<R>(world: &mut World, e: Entity, f: impl FnOnce(&mut SimpleShark, &mut Host) -> R) -> Option<R> {
    let mut s = std::mem::take(&mut world.get_mut::<Shark>(e)?.0);
    let out = f(&mut s, &mut Host { world, e });
    if let Some(mut c) = world.get_mut::<Shark>(e) {
        c.0 = s;
    }
    Some(out)
}

/// port: SimpleShark.ServerInit (a restored shark's invoke comes from the start list: no handler
/// exists at load; in a recorded world its patrol draws were vanilla's boot ones).
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if !ctx::is(world, e, "SimpleShark") {
        return;
    }
    let loading = world.contains_resource::<crate::stability::LoadingSave>();
    if crate::determinism::start::is_recorded(world) {
        if !loading {
            SimpleShark::default().server_init(&mut Host { world, e });
        }
        return;
    }
    let shark = from_prefab(world, e);
    world.entity_mut(e).insert(Shark(shark));
    if loading {
        net_position::start_loaded(world, e);
    } else {
        net_position::start_synced_late(world, e);
    }
    with(world, e, |s, host| s.server_init(host));
}

/// Every shark's `Update`.
/// TODO(exact): Unity's order between it and the other scripts' Updates.
pub fn frame(world: &mut World) {
    let all: Vec<Entity> = crate::entity::net_cached::with_query::<Entity, With<Shark>, _>(world, |q, w| q.iter(w).collect());
    for e in all {
        with(world, e, |s, host| s.update(host));
    }
}

/// `CheckSleepState`'s invoke.
pub fn check_sleep_state(world: &mut World, e: Entity) {
    with(world, e, |s, host| s.check_sleep_state(host));
}

/// `SimpleShark.OnAttacked`, after the base's.
pub fn on_attacked(world: &mut World, e: Entity, info: &HitInfo) {
    let player = info.initiator.filter(|&p| world.get::<Player>(p).is_some());
    let id = player.and_then(|p| world.get::<Networkable>(p)).map(|n| {
        let NetId(id) = n.id;
        id
    });
    let total = info.damage_types.total();
    with(world, e, |s, host| s.on_attacked(host, total, id));
}
