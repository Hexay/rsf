//! The deep sea's `TriggerRadiation` volumes (`DeepSeaManager.CreateRadVolumes`, children of the
//! manager): a 250 m slab on every side but the exit's, and the wipe volume over the whole bounds,
//! on only in the radiation phase. They dose players as `metabolism::radiation::OwnedZones`
//! owned by the manager. TODO: PostServerLoad's re-create for a loaded open deep sea.

use bevy_ecs::prelude::*;
use rsf_physics::terrain::deep_sea::SIZE;
use rsf_physics::v3;

use crate::metabolism::radiation::{OwnedZones, Zone};
use crate::truth::radiation::{RadiationVolume, Shape, tier_amount};

/// The slabs' thickness and their per-axis falloff along it.
const SLAB: f32 = 250.0;
const SLAB_FALLOFF: f32 = 60.0;

// The `TriggerBase.UseExcludeLayers` server var: off by default, and ours has no exclude masks.
crate::probe::inventory::submit! {
    crate::watch::Static { path: "TriggerBase.UseExcludeLayers", read: |_| crate::probe::V::Bool(false), set: None }
}
crate::probe::inventory::submit! {
    crate::watch::Static { path: "TriggerBase._useExcludeLayers", read: |_| crate::probe::V::Bool(false), set: None }
}

#[derive(Component, Debug, Clone)]
pub struct RadVolumes {
    edges: Vec<Zone>,
    wipe: Zone,
    /// The wipe volume's `RadiationAmountOverride` while active.
    wipe_override: Option<f32>,
}

/// `CreateRadiationVolume`: a box trigger on the manager's transform, `BypassArmor`, per-axis
/// falloff 60 along a 250 m side; `RadiationAmountOverride` 0 = the default tier (LOW).
fn volume(manager: &crate::entity::Transform, center: [f32; 3], size: [f32; 3]) -> Zone {
    let per_axis = size.map(|s| if s == SLAB { SLAB_FALLOFF } else { 0.0 });
    let v = RadiationVolume {
        amount: tier_amount("LOW"),
        bypass_armor: true,
        scale_by_armor: false,
        falloff: 0.1,
        per_axis: Some(per_axis),
        shape: Shape::Box { center, size },
        position: [0.0; 3],
        rotation: [0.0, 0.0, 0.0, 1.0],
        lossy_scale: [1.0; 3],
        use_los: false,
        increase_near_center: true,
        min_local_height: None,
        ignore_above_ground: false,
    };
    let r = manager.rotation;
    Zone { v, position: manager.position.into(), rotation: crate::math::unity::euler(v3(r.x, r.y, r.z)), lossy_scale: v3(1.0, 1.0, 1.0) }
}

/// port: DeepSeaManager.CreateRadVolumes — the exit side (`GetEntrancePortalDirection().Opposite()`)
/// gets no slab.
#[crate::probe::hit]
pub fn create_rad_volumes(world: &mut World, e: Entity) {
    destroy_rad_volumes(world, e);
    let Some(tf) = world.get::<crate::entity::Transform>(e).cloned() else { return };
    let exit = crate::deep_sea_open::opposite(crate::deep_sea::entrance_direction(world, e));
    let h = SIZE / 2.0;
    // (side it is not built on, centre, size): Left/West, Right/East, Front/North, Back/South
    let sides = [(4, [-h, 0.0, 0.0], [SLAB, SIZE, SIZE]), (2, [h, 0.0, 0.0], [SLAB, SIZE, SIZE]), (1, [0.0, 0.0, h], [SIZE, SIZE, SLAB]), (3, [0.0, 0.0, -h], [SIZE, SIZE, SLAB])];
    let edges = sides.iter().filter(|s| s.0 != exit).map(|s| volume(&tf, s.1, s.2)).collect();
    let wipe = volume(&tf, [0.0; 3], [SIZE; 3]);
    world.entity_mut(e).insert(RadVolumes { edges, wipe, wipe_override: None });
    publish(world, e);
}

/// port: DeepSeaManager.DestroyRadVolumes
#[crate::probe::hit]
pub fn destroy_rad_volumes(world: &mut World, e: Entity) {
    world.entity_mut(e).remove::<RadVolumes>();
    if let Some(mut o) = world.get_resource_mut::<OwnedZones>() {
        o.0.remove(&e);
    }
}

/// ServerTick's radiation phase: the wipe volume on with `RadiationAmountOverride` (`Some`), or off.
pub fn set_wipe(world: &mut World, e: Entity, amount_override: Option<f32>) {
    let Some(mut r) = world.get_mut::<RadVolumes>(e) else { return };
    if r.wipe_override == amount_override {
        return;
    }
    r.wipe_override = amount_override;
    publish(world, e);
}

/// The manager's active volumes as its owned zones.
fn publish(world: &mut World, e: Entity) {
    let Some(r) = world.get::<RadVolumes>(e).cloned() else { return };
    let mut zones = r.edges;
    if let Some(o) = r.wipe_override {
        let mut w = r.wipe;
        // GetRadiationAmount: an override ≤ 0 falls back to the tier
        if o > 0.0 {
            w.v.amount = o;
        }
        zones.push(w);
    }
    world.get_resource_or_insert_with(OwnedZones::default).0.insert(e, zones);
}

#[cfg(test)]
mod tests {
    use rsf_physics::Quat;

    use super::*;

    #[test]
    fn a_slab_falls_off_only_along_its_thin_side() {
        let tf = crate::entity::Transform::default();
        let z = volume(&tf, [2000.0, 0.0, 0.0], [SLAB, SIZE, SIZE]);
        assert_eq!(z.v.per_axis, Some([SLAB_FALLOFF, 0.0, 0.0]));
        assert_eq!(volume(&tf, [0.0; 3], [SIZE; 3]).v.per_axis, Some([0.0; 3]));
        assert_eq!(z.rotation, Quat::IDENTITY);
    }
}
