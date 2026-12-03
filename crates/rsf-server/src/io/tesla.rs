//! TeslaCoil's host side: `CanDischarge` (health fraction) mirrored into rsf-io each frame and
//! `Discharge`'s shock and self damage.

use bevy_ecs::prelude::*;
use rsf_io::kind::Kind;
use rsf_physics::{QueryFilter, Volume, v3};

use super::IoState;
use crate::entity::bounds::{center_point, position, rotation_of};
use crate::entity::{NetId, NetIndex};
use crate::physics::Physics;

/// teslacoil.deployed.prefab's `Server/trigger` SphereCollider (radius 3, at the root); client
/// bundles of 26139947. TODO(truth): the targetTrigger record's volume (truth::triggers).
const TRIGGER_RADIUS: f32 = 3.0;
const ELECTRIC_SHOCK: usize = 20;

fn can_discharge(world: &World, e: Entity) -> bool {
    let max = crate::combat::health_port::max_health(world, e);
    max <= 0.0 || crate::combat::state::health(world, e) / max >= 0.1
}

/// port: TeslaCoil.OnRepair (from DoRepair below max health).
#[crate::probe::hit]
pub fn on_repair(world: &mut World, e: Entity) {
    let Some(id) = super::node_id(world, e) else { return };
    let can = can_discharge(world, e);
    super::with_io(world, |io| rsf_io::tesla::on_repair(io, id, can));
}

/// port: TeslaCoil.CanDischarge — mirrored for DesiredPower / UpdateFromInput.
#[crate::probe::hit]
pub fn poll(world: &mut World) {
    let list: Vec<(u64, Entity)> = match world.get_resource::<IoState>() {
        Some(s) => s.io.nodes.of(|k| matches!(k, Kind::Tesla(_))).filter_map(|n| Some((n.id, *s.ents.get(&n.id)?))).collect(),
        None => return,
    };
    for (id, e) in list {
        let can = can_discharge(world, e);
        rsf_io::tesla::set_can_discharge(&mut world.resource_mut::<IoState>().io, id, can);
    }
}

/// port: TeslaCoil.Discharge — every combat entity in the trigger visible from `damageEyes` takes
/// an ElectricShock hit; then the coil's own Hurt; too hurt to go on: SendChangedToRoot.
#[crate::probe::port(this = e)]
pub fn discharge(world: &mut World, e: Entity, id: u64) {
    let (damage, self_frac) = super::with_io(world, |io| rsf_io::tesla::discharge(io, id));
    let (Some(p), Some(local)) = (position(world, e), crate::deployable::ctx::field_point(world, e, "damageEyes")) else { return };
    let eyes = p + rotation_of(world, e).rotate(local);
    let layers = crate::entity::trigger_port::prefab_layers(world, e, "targetTrigger");
    let sphere = Volume::Sphere { center: p, radius: TRIGGER_RADIUS };
    let inside = layers.map_or(Vec::new(), |m| world.resource::<Physics>().clone().world.overlap_owners_ordered(&sphere, &QueryFilter::mask(m)));
    let targets: Vec<Entity> = inside.into_iter().filter_map(|o| world.resource::<NetIndex>().0.get(&NetId(o)).copied()).collect();
    for t in targets {
        if world.get::<crate::combat::hurt::Combat>(t).is_none() && world.get::<crate::entity::player::Player>(t).is_none() {
            continue;
        }
        if !crate::entity::guards::visible_from(world, t, eyes, center_point(world, t), f32::INFINITY) {
            continue;
        }
        let at = position(world, t).unwrap_or_default();
        let mut info = crate::combat::hit::HitInfo::new_damage(Some(e), t, ELECTRIC_SHOCK, damage, at, p);
        crate::melee::on_attacked(world, t, &mut info);
    }
    let amount = self_frac * crate::combat::health_port::max_health(world, e);
    crate::combat::hurt_call::hurt_amount(world, e, amount, ELECTRIC_SHOCK, Some(e), false);
    if world.get_entity(e).is_err() || can_discharge(world, e) {
        return;
    }
    super::with_io(world, |io| {
        rsf_io::tesla::set_can_discharge(io, id, false);
        rsf_io::base::send_changed_to_root(io, id, true);
    });
}
