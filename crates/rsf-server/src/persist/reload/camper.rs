//! VehicleModuleCamper.PostConditionalRefresh in the model: it assigns its seats', oven's and storage's world pose from the active
//! `CamperSeatConfig`; Save writes the local pose Unity makes of that.

use rsf_physics::Vec3 as PVec3;
use rsf_proto::generated::protobuf::Entity;

use super::{Records, loaded_rotation, prefab_of, set_pose, uid};
use crate::math::Vec3;
use crate::math::unity::transform::{Local, inverse_transform_point, local, local_for_world, world_position, world_rotation};
use crate::truth::Prefabs;
use crate::vehicle::conditionals::data::{ModuleData, SeatConfig};

fn position(e: &Entity) -> PVec3 {
    e.base_entity.as_deref().map_or(PVec3::ZERO, |b| Vec3::from_proto(&b.pos).into())
}

/// The record's `Transform` and its parents', root first.
fn chain(e: &Entity, records: &Records) -> Vec<Local> {
    let mut out = vec![local(position(e), loaded_rotation(e))];
    let mut at = e;
    while let Some(parent) = at.parent.as_deref().and_then(|p| records.get(&p.uid.0)) {
        out.insert(0, local(position(parent), loaded_rotation(parent)));
        at = parent;
    }
    out
}

/// Which target of a config `e` is, and whether its rotation is assigned too.
fn target<'c>(e: &Entity, module: &Entity, c: &'c SeatConfig) -> Option<(&'c [Local], bool)> {
    let id = uid(e);
    if let Some(m) = module.camper_module.as_deref() {
        for (link, to) in [(m.bbq_id.0, &c.stove), (m.storage_id.0, &c.storage)] {
            if link == id {
                return Some((to.as_deref()?, true));
            }
        }
    }
    let seat = module.base_vehicle.as_deref()?.mount_points.iter().find(|p| p.mountable_id.0 == id)?;
    Some((c.seats.get(usize::try_from(seat.index).ok()?)?.as_deref()?, false))
}

/// The config is the one `raw`, vanilla's own save, stands at: a load changes no conditional.
pub(super) fn refresh(e: &mut Entity, raw: &Entity, records: &Records, prefabs: &Prefabs, modules: &ModuleData) {
    let Some(module) = raw.parent.as_deref().and_then(|p| records.get(&p.uid.0)) else { return };
    let prefab = prefab_of(module);
    if !prefabs.get(prefab).is_some_and(|i| i.is("VehicleModuleCamper")) {
        return;
    }
    let configs = modules.modules.get(&prefab).into_iter().flat_map(|m| &m.conditionals).filter_map(|c| c.seat_config.as_ref());
    let stands = |to: &[Local]| (world_position(to) - position(raw)).length();
    let nearest = configs.filter_map(|c| target(raw, module, c)).min_by(|a, b| stands(a.0).total_cmp(&stands(b.0)));
    let Some((to, turns)) = nearest else { return };
    let frame = chain(module, records);
    let full: Vec<Local> = frame.iter().chain(to).copied().collect();
    let pos = inverse_transform_point(&frame, world_position(&full));
    let kept = loaded_rotation(raw);
    let rot = if turns {
        let own: Vec<Local> = frame.iter().copied().chain([local(pos, kept)]).collect();
        local_for_world(&own, world_rotation(&full))
    } else {
        kept
    };
    set_pose(e, Some(pos), rot);
}
