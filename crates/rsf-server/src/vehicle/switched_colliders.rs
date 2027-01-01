//! Solids a vehicle's script switches as a whole: a balloon's envelope (`balloonColliders`) and the box of a scooter's
//! rider (`characterWorldCollider`), in the query world and on the PhysX body (`physx::boat::switch`).

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;
use rsf_physics::layers::layer;
use rsf_physics::library::{Part, PartShape};
use rsf_vehicle::Kind;

use super::engine::Engine;
use crate::base::flags;
use crate::entity::Networkable;
use crate::physics::Physics;
use crate::truth::Prefabs;
use crate::truth::field_poses::FieldShape;

/// Which of a prefab's parts are switched. Gotcha: parts carry no names; the envelope's mesh is also the prefab's one
/// Prevent Building mesh, which stays.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Switched {
    Envelope { mesh: u32 },
    Rider { center: Vec3, size: Vec3 },
}

impl Switched {
    pub fn holds(self, p: &Part) -> bool {
        match (self, &p.shape) {
            (Switched::Envelope { mesh }, PartShape::Mesh { mesh: m, .. }) => *m == mesh && p.layer != layer::PREVENT_BUILDING,
            (Switched::Rider { center, size }, PartShape::Box { center: c, size: s }) => (*c, *s) == (center, size),
            _ => false,
        }
    }
}

/// `e`'s switched parts and whether they are active; `None` for every other prefab.
pub fn state(world: &World, e: Entity) -> Option<(Switched, bool)> {
    let id = world.get::<Networkable>(e)?.prefab_id;
    let prefabs = world.get_resource::<Prefabs>()?;
    let info = prefabs.get(id)?;
    if info.is("HotAirBalloon") {
        let parts = world.get_resource::<Physics>()?.library.prefab(id)?;
        let mesh = parts.iter().filter(|p| p.layer == layer::PREVENT_BUILDING).find_map(|p| match p.shape {
            PartShape::Mesh { mesh, .. } => Some(mesh),
            _ => None,
        })?;
        return Some((Switched::Envelope { mesh }, !folded(world, e)));
    }
    if info.is("DiverPropulsionVehicle") {
        let FieldShape::Box { center, size } = prefabs.field_poses.get(id, "characterWorldCollider")?.shape else { return None };
        return Some((Switched::Rider { center, size }, flags::has(world, e, flags::BUSY)));
    }
    None
}

/// The parts of `e`'s prefab in the query world now, for a prefab with switched ones.
pub fn keep(world: &World, e: Entity) -> Option<impl Fn(&Part) -> bool + use<>> {
    let (what, on) = state(world, e)?;
    Some(move |p: &Part| on || !what.holds(p))
}

fn folded(world: &World, e: Entity) -> bool {
    world.get::<Engine>(e).is_some_and(|en| en.0.balloon.folded)
}

fn switch(world: &mut World, e: Entity) {
    crate::entity::colliders::move_colliders(world, e);
    #[cfg(feature = "physx")]
    crate::item_physics::physx::boat::switch(world, e);
}

/// `step`, vehicle `e`'s FixedUpdate, then its envelope where that folded or raised it.
pub fn around_step(world: &mut World, e: Entity, kind: Kind, step: impl FnOnce(&mut World)) {
    let before = folded(world, e);
    step(world);
    if kind == Kind::Balloon && folded(world, e) != before {
        switch(world, e);
    }
}

/// port: DiverPropulsionVehicle.OnFlagsChanged — the rider's box follows `Busy`.
#[crate::probe::hit]
pub fn on_flags_changed(world: &mut World, e: Entity, old: i32, new: i32) {
    if (old ^ new) & flags::BUSY != 0 && matches!(state(world, e), Some((Switched::Rider { .. }, _))) {
        switch(world, e);
    }
}
