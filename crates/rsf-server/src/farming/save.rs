//! `GrowableEntity` and `PlanterBox` Save/Load: the farm's state ↔ the entity message.

use bevy_ecs::prelude::*;
use rsf_farm::lifecycle::Saved;
use rsf_proto::generated::protobuf::{BaseResource, Entity as ProtoEntity, GrowableEntity as ProtoGrowable};

use super::{Farming, net_id};
use crate::entity::save::SaveInfo;
use crate::entity::saved::Restored;

/// A restored growable's saved state; `None` for a fresh spawn. Vanilla's Save always writes
/// the growable message, and a fresh spawn's `Restored` is only its network template.
pub fn saved_growable(world: &World, e: Entity) -> Option<Saved> {
    let r = world.get::<Restored>(e)?;
    r.0.growable_entity.as_deref().map(|g| Saved {
        state: g.state,
        total_age: g.total_age,
        stage_age: g.stage_age,
        yield_fraction: g.yield_fraction,
        yield_pool: g.yield_pool,
        fertilized: g.fertilized,
        genes: g.genes,
        previous_genes: g.previous_genes,
    })
}

/// port: PlanterBox.Load — `soilSaturation = resource.stage`.
#[crate::probe::hit]
pub fn load_planter(world: &mut World, e: Entity, id: u64) {
    let Some(stage) = world.get::<Restored>(e).and_then(|r| r.0.resource.as_deref()).map(|r| r.stage) else { return };
    if let Some(p) = world.resource_mut::<Farming>().0.planters.get_mut(&id) {
        p.soil_saturation = stage;
    }
}

/// port: GrowableEntity.Save
/// port: PlanterBox.Save
/// — the qualities go to clients only; the genes are rsf-farm's GrowableGenes.Save.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let (Some(id), Some(f)) = (net_id(world, e), world.get_resource::<Farming>()) else { return };
    let fm = &f.0;
    if let Some(p) = fm.planters.get(&id) {
        msg.resource = Some(Box::new(BaseResource { stage: p.soil_saturation, ..Default::default() }));
        return;
    }
    let Some(g) = fm.growables.get(&id) else { return };
    let s = rsf_farm::lifecycle::save(fm, id);
    let mut out = ProtoGrowable {
        state: s.state,
        total_age: s.total_age,
        stage_age: s.stage_age,
        yield_fraction: s.yield_fraction,
        yield_pool: s.yield_pool,
        fertilized: s.fertilized,
        genes: s.genes,
        previous_genes: s.previous_genes,
        ..Default::default()
    };
    if !info.for_disk {
        out.light_modifier = g.light_quality;
        out.ground_modifier = g.ground_quality;
        out.water_modifier = g.water_quality;
        out.happiness = g.overall_quality;
        out.temperature_modifier = g.temperature_quality;
        out.water_consumption = g.water_consumption;
    }
    msg.growable_entity = Some(Box::new(out));
    if let Some((pos, rot)) = super::parent::local_pose(world, e)
        && let Some(b) = msg.base_entity.as_deref_mut()
    {
        b.pos = crate::math::Vec3::from(pos).proto();
        b.rot = crate::math::Vec3::from(rot).proto();
    }
}

/// The client's quality panel (`RPC_ReceiveQualityUpdate`): the network form's qualities.
pub fn qualities(world: &World, id: u64) -> Option<ProtoGrowable> {
    let g = world.get_resource::<Farming>()?.0.growables.get(&id)?;
    Some(ProtoGrowable {
        light_modifier: g.light_quality,
        ground_modifier: g.ground_quality,
        water_modifier: g.water_quality,
        happiness: g.overall_quality,
        temperature_modifier: g.temperature_quality,
        water_consumption: g.water_consumption,
        ..Default::default()
    })
}
