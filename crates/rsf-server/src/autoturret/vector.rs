//! The vector harness's invokers of turret ports that take the `Brain` (taken out of the entity,
//! or read in place); its fields by vanilla name: `vector_fields`.

use bevy_ecs::prelude::{Entity, World};

use super::{Brain, with_brain};
use crate::probe::V;
use crate::vector::{Cx, FromProbe, Json, Vector};

/// `aim::idle_tick`'s invoker: `this`'s `Brain` taken out, the tick run, put back.
pub fn idle_tick(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let (e, dt) = {
        let mut cx = Cx::new(world, v);
        (Entity::from_probe(&mut cx, "this")?, f32::from_probe(&mut cx, "dt")?)
    };
    with_brain(world, e, |w, b| super::aim::idle_tick(w, e, b, dt)).ok_or("no Brain")?;
    Ok(None)
}

/// `f` on `this`'s `Brain`, taken out and put back.
fn on_brain(world: &mut World, v: &Vector, f: impl FnOnce(&mut World, Entity, &mut Brain)) -> Result<Option<Json>, String> {
    let e = this(world, v)?;
    with_brain(world, e, |w, b| f(w, e, b)).ok_or("no Brain")?;
    Ok(None)
}

/// `tick::target_tick`'s invoker.
pub fn target_tick(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    on_brain(world, v, super::tick::target_tick)
}

/// `scan::target_scan`'s invoker.
pub fn target_scan(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    on_brain(world, v, super::scan::target_scan)
}

/// `scan::set_target`'s invoker: arg `newTarget`.
pub fn set_target(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let new = Option::<Entity>::from_probe(&mut Cx::new(world, v), "newTarget")?;
    on_brain(world, v, |w, e, b| super::scan::set_target(w, e, b, new))
}

/// `clocks::sentry::fire::fire_gun`'s invoker from the `Brain`: arg `target` (`targetPos` is
/// overwritten by vanilla; `aimCone` is the rig's), the gun at `aimDir`.
pub fn fire_gun(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let t = Option::<Entity>::from_probe(&mut Cx::new(world, v), "target")?.ok_or("no target")?;
    let e = this(world, v)?;
    let rig = crate::clocks::sentry::geom::rig(world, e).ok_or("no sentry rig")?;
    on_brain(world, v, |w, e, b| {
        let visible = super::scan::target_visible(w, e, b);
        let gun = super::aim::sentry_gun(w, e, rig, b);
        crate::clocks::sentry::fire::fire_gun(w, e, rig, gun, t, visible, &mut b.misses);
    })
}

fn this(world: &World, v: &Vector) -> Result<Entity, String> {
    Entity::from_probe(&mut Cx::new(world, v), "this")
}

/// `is_being_controlled` on `this`'s `Brain`.
pub fn is_being_controlled(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let e = this(world, v)?;
    let r = super::is_being_controlled(brain(world, e).ok_or("no Brain")?);
    Ok(crate::vector::ret_json(world, Some(V::Bool(r))))
}

/// `weapon::gun` on `this`'s `Brain`: `TryGetAttachedWeapon`'s bool.
pub fn try_get_attached_weapon(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let e = this(world, v)?;
    let r = super::weapon::gun(world, brain(world, e).ok_or("no Brain")?).is_some();
    Ok(crate::vector::ret_json(world, Some(V::Bool(r))))
}

fn brain(w: &World, e: Entity) -> Option<&Brain> {
    w.get::<Brain>(e)
}
