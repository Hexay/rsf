//! `VehicleModuleSlidingComponent`: a module's armoured windows, whose colliders slide with their flag, for shots
//! (`entity::colliders`) and for the car's Rigidbody (`Car::body`).

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;
use rsf_physics::library::{ColliderLibrary, Part, Trs};
use rsf_physics::rigid::attach::owner_words;
use rsf_physics::rigid::closest::Pose;
use rsf_physics::rigid::shape_pose::{box_local_pose, owner};
use rsf_unity::mathf::clamp01;
use rsf_unity::unity::vec::lerp_v;

use super::conditionals::data::{ModuleData, Slider};
use super::engine::Engine;
use crate::entity::Networkable;
use crate::item_physics::FIXED_DT;

/// Each slider's `positionPercent`; `None` until it first moves: its transforms stand as in the prefab, which isn't
/// the closed position.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct SlidingWindows(pub Vec<Option<f32>>);

/// A window's transform: its levels below the module in the prefab, the last one's `localPosition` as set.
struct Slid {
    levels: Vec<Trs>,
    position: Vec3,
}

impl Slid {
    /// Puts the window's level of `chain` where it stands; false if `chain` isn't under it or it stands there.
    fn apply(&self, chain: &mut [Trs]) -> bool {
        let Some((window, above)) = self.levels.split_last() else { return false };
        let Some(level) = chain.get(above.len()).copied() else { return false };
        let same = chain.starts_with(above) && level.rotation == window.rotation && level.scale == window.scale;
        if !same || level.position == self.position {
            return false;
        }
        chain[above.len()].position = self.position;
        true
    }
}

fn sliders(world: &World, module: Entity) -> &[Slider] {
    let def = world.get::<Networkable>(module).and_then(|n| world.get_resource::<ModuleData>()?.modules.get(&n.prefab_id));
    def.map_or(&[], |d| &d.sliders)
}

pub fn server_init(world: &mut World, e: Entity) {
    let n = sliders(world, e).len();
    if n > 0 && world.get::<SlidingWindows>(e).is_none() {
        world.entity_mut(e).insert(SlidingWindows(vec![None; n]));
    }
}

/// The windows of `module` that have moved.
fn slid(world: &World, module: Entity) -> Vec<Slid> {
    let (Some(at), Some(net)) = (world.get::<SlidingWindows>(module), world.get::<Networkable>(module)) else { return Vec::new() };
    let Some(body) = world.get_resource::<ModuleData>().and_then(|d| d.bodies.get(&net.prefab_id)) else { return Vec::new() };
    let moved = sliders(world, module).iter().zip(&at.0).filter_map(|(s, percent)| Some((s, (*percent)?)));
    let parts = moved.flat_map(|(s, percent)| s.parts.iter().map(move |p| (p, lerp_v(p.closed, p.open, percent))));
    parts.filter_map(|(p, position)| Some(Slid { levels: body.colliders.iter().find(|c| c.path == p.path)?.levels.clone(), position })).collect()
}

/// `chain`, below `module` in its prefab, as the module's windows stand.
pub fn stand(world: &World, module: Entity, mut chain: Vec<Trs>) -> Vec<Trs> {
    for s in slid(world, module) {
        s.apply(&mut chain);
    }
    chain
}

/// The solid parts of a module with windows, the ones its conditionals switch off left out; `None` for any other entity.
pub fn parts(world: &World, e: Entity, lib: &ColliderLibrary) -> Option<Vec<Part>> {
    world.get::<SlidingWindows>(e)?;
    let mut parts = lib.prefab(world.get::<Networkable>(e)?.prefab_id)?.to_vec();
    if let Some(keep) = super::conditionals::keep(world, e, lib) {
        parts.retain(keep);
    }
    for s in slid(world, e) {
        for p in &mut parts {
            s.apply(&mut p.chain);
        }
    }
    Some(parts)
}

/// port: VehicleModuleSlidingComponent.CheckPosition — the new `positionPercent`, `None` where it returns early.
#[crate::probe::hit(vector = skip("positionPercent is private: no probe records it"))]
fn check_position(percent: f32, open: bool, move_time: f32, dt: f32) -> Option<f32> {
    if (open && percent == 1.0) || (!open && percent == 0.0) {
        return None;
    }
    let step = if open { dt / move_time } else { 0.0 - dt / move_time };
    Some(clamp01(percent + step))
}

/// BaseVehicleModule.VehicleFixedUpdate's `slidingComponents[i].ServerUpdateTick(this)` for the modules on `car`.
pub fn fixed_update(world: &mut World, car: Entity) {
    for module in crate::entity::child_colliders::body_children(world, car).into_iter().rev() {
        let Some(now) = world.get::<SlidingWindows>(module) else { continue };
        let tick = |(s, percent): (&Slider, &Option<f32>)| {
            let open = crate::base::flags::has(world, module, s.flag);
            check_position(percent.unwrap_or(0.0), open, s.move_time, FIXED_DT).or(*percent)
        };
        let next = SlidingWindows(sliders(world, module).iter().zip(&now.0).map(tick).collect());
        if next == *now {
            continue;
        }
        if let Some(mut w) = world.get_mut::<SlidingWindows>(module) {
            *w = next;
        }
        crate::entity::colliders::move_colliders(world, module);
        move_shapes(world, car, module);
    }
}

/// `car`'s Rigidbody after a window of `module` moved: Unity re-places its shape and re-derives the automatic tensor.
/// TODO(exact): a window that is no box keeps its pose (every window of 26139947 is one).
fn move_shapes(world: &mut World, car: Entity, module: Entity) {
    let Some(id) = world.get::<Networkable>(module).map(|n| n.id.0) else { return };
    let Some(mut body) = world.get::<Engine>(car).filter(|en| en.0.car.live_body).map(|en| en.0.car.body.clone()) else { return };
    let (windows, module_chain, car_chain) = (slid(world, module), super::car_sync::chain(world, module), super::car_sync::chain(world, car));
    // the words of a shape under a window that stands elsewhere now, and its local pose
    let place = |words: &[u32]| {
        let mut o = owner(words).filter(|o| o.entity == id && o.kind == 1)?;
        let moved = windows.iter().fold(false, |moved, s| s.apply(&mut o.levels) || moved);
        let chain: Vec<Trs> = module_chain.iter().chain(&o.levels).copied().collect();
        moved.then(|| (owner_words(o.entity, o.kind, o.center, &o.levels, &o.conditionals), box_local_pose(&chain, o.center, &car_chain)))
    };
    let mut moved = Vec::new();
    for i in 0..body.shapes.len() {
        let Some((words, (p, q))) = body.owners.get(i).and_then(|w| place(w)) else { continue };
        body.owners[i] = words;
        body.set_shape_local_pose(i, p, q);
        if let Err(why) = body.update_mass_distribution() {
            return super::car_sync::failed(world, car, &why);
        }
        moved.push((i, Pose { q, p }));
    }
    // a conditional's detached window: `conditional_on` places it from these levels
    for (_, words) in &mut body.detached {
        if let Some((now, _)) = place(words) {
            *words = now;
        }
    }
    store(world, car, body, &moved);
}

#[cfg_attr(not(feature = "physx"), allow(unused_variables))]
fn store(world: &mut World, car: Entity, body: rsf_physics::rigid::body::Body, moved: &[(usize, Pose)]) {
    let Some(mut en) = world.get_mut::<Engine>(car) else { return };
    let before = std::mem::replace(&mut en.0.car.body, body);
    #[cfg(feature = "physx")]
    {
        use crate::item_physics::physx::cars;
        // shapes that joined or left since the last step: `cars::sync` makes the actor again from the body as it is now
        if !moved.is_empty() && cars::holds(world, car, &before.shapes) {
            cars::move_shapes(world, car, moved);
            if let Some(body) = world.get::<Engine>(car).map(|en| en.0.car.body.clone()) {
                cars::store_mass(world, car, &body, true);
            }
        }
    }
    drop(before);
}
