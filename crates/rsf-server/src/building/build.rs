//! `Planner.DoBuild(Construction.Target, Construction)`: the socket and line-of-sight gates,
//! `DoPlacement` (UpdatePlacement), the spawn, the deployable's place effect and payment.

use std::sync::Arc;

use bevy_ecs::prelude::*;

use super::defs::Construction;
use super::errors::{self, show_toast};
use super::planner::reject;
use super::spawn::{Builder, spawn_construction};
use super::target::Target;
use super::{Cx, pay};
use crate::entity::Networkable;

/// port: Planner.DoBuild(Construction.Target, Construction)
#[crate::probe::hit]
pub fn do_build(
    world: &mut World,
    target: &mut Target,
    c: &Arc<Construction>,
    b: &Builder,
    deployable_item: Option<u64>,
) {
    let finite = |v: rsf_physics::Vec3| v.is_finite();
    if !finite(target.ray_origin)
        || !finite(target.ray_dir)
        || !finite(target.position)
        || !finite(target.normal)
    {
        return;
    }
    if let Some(e) = target.entity() {
        crate::stability::links::entity_links(world, e, true);
    }
    let player = b.player;
    if let Some((i, s)) = target.socket.clone() {
        if !s.female {
            return reject(
                world,
                player,
                errors::SOCKET_NOT_FEMALE,
                "socket not female",
            );
        }
        if target
            .entity()
            .is_some_and(|e| super::manager::is_occupied(world, e, i))
        {
            return reject(world, player, errors::SOCKET_OCCUPIED, "socket occupied");
        }
        if target.on_terrain {
            tracing::debug!(target: "rsf_server::validate", "DoPlace rejected: on terrain with a socket");
            return;
        }
    }
    let deploy_pos = target.world_position().unwrap_or(target.position);
    let inside = {
        let Some(cx) = Cx::new(world) else { return };
        super::inside::test_is_building_inside_something(&cx, target.ray_origin, deploy_pos)
    };
    if inside {
        return reject(world, player, errors::INSIDE_OBJECTS, "inside objects");
    }
    let blocked = {
        let Some(cx) = Cx::new(world) else { return };
        c.alternative_los.is_empty() && !super::los::has_line_of_sight(&cx, deploy_pos, target, c)
    };
    if !blocked && !crate::base::bag_rpc::can_build_bed(world, player, c.prefab_id) {
        return;
    }
    let placed = {
        let Some(cx) = Cx::new(world) else { return };
        if blocked {
            let (t, e) = errors::LINE_OF_SIGHT_BLOCKED;
            Err(Some((t.to_owned(), e.to_owned())))
        } else {
            match super::placement::update_placement(&cx, c, target) {
                Some(pose) => Ok(pose),
                None => Err(cx.error.take().phrase),
            }
        }
    };
    let (pos, rot) = match placed {
        Ok(p) => p,
        Err(phrase) => {
            tracing::debug!(target: "rsf_server::validate", "DoPlace rejected: placement {phrase:?}");
            if let Some((t, e)) = phrase.filter(|(_, e)| !e.is_empty()) {
                show_toast(world, player, (&t, &e), &[]);
            }
            return;
        }
    };
    let Some(e) = spawn_construction(world, c, pos, rot, b, target.entity()) else {
        return;
    };
    crate::entity::cast_noclip::mark_placed(world, e);
    crate::plugins::hooks::entity_built(world, b.planner, player, e);
    // TODO: SetParent onto building blocks (`farming::parent::supports_child_deployables`' classes only);
    // a socket's parentToBone bone.
    if target.should_parent
        && let Some(t) = target.entity()
        && world.get::<Networkable>(t).is_some_and(|n| crate::farming::parent::supports_child_deployables(world, n.prefab_id))
    {
        if world.get::<crate::farming::Growable>(e).is_some() {
            crate::farming::parent::set_parent(world, e, t);
        } else {
            crate::children::parenting::set_parent(world, e, Some(t), 0, true, false);
        }
    }
    // port: Planner.OnConstructionBuilt's ReceiveInstanceData (after SetParent)
    if let Some(data) = b
        .instance_data
        .filter(|_| c.deployable.as_ref().is_some_and(|d| d.wants_instance_data))
        && world.get::<crate::farming::Growable>(e).is_some()
    {
        crate::farming::receive_instance_data(world, e, data);
    }
    if world.get::<crate::farming::Growable>(e).is_some() {
        crate::farming::on_deployed_genes(world, e, player, b.instance_data.is_some());
    }
    let (fx_pos, fx_normal) = match (target.entity.as_ref(), target.socket.as_ref()) {
        (Some(t), Some((_, s))) => (
            super::geom::trs_point(t.position, t.rotation, s.position),
            t.rotation.rotate(rsf_physics::v3(0.0, 1.0, 0.0)),
        ),
        _ => (target.position, target.normal),
    };
    if deployable_item.is_some() {
        crate::privilege::cupboard::on_deployed(world, e, b.userid);
        crate::io::door::on_deployed(world, e, target.entity(), player);
        crate::io::ceiling_light_on_deployed(world, e);
        crate::entity::held::take_deployed_ownership(world, e, b.planner);
        crate::deployable::signs::content::on_deployed(world, e, b.planner);
        crate::deployable::signs::sculpture_data::on_deployed(world, e, b.planner);
        crate::io::splash_targets::register(world, e);
        crate::vehicle::siege_explosive::on_deployed(world, e, player);
        crate::deployable::steering_wheel::on_deployed(world, e, player);
        crate::deployable::elevator::on_deployed(world, e, player);
        crate::deployable::electric::tin_can::on_deployed(world, e, player);
        crate::deployable::electric::string_lights::on_deployed(world, e, player);
        if crate::io::node_id(world, e).is_some() && world.get::<crate::io::turret::TurretAuth>(e).is_some() {
            crate::deployable::electric::add_self_authorize(world, e, player);
        }
    }
    if let Some(fx) = c.deployable.as_ref().and_then(|d| d.place_effect.clone()) {
        crate::combat::effects::run_at(world, &fx, fx_pos, fx_normal, 0);
    }
    let cost = c
        .default_grade()
        .map(|g| g.cost.clone())
        .unwrap_or_default();
    if !crate::plugins::hooks::pay_for_placement(world, b.planner, player, c.prefab_id) {
        pay::pay(world, player, &cost, deployable_item);
    }
    tracing::debug!(
        "DoPlace: {} {:?} at {pos:?}",
        c.path,
        world.get::<Networkable>(e).map(|n| n.id)
    );
}
