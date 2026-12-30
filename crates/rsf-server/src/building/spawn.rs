//! `Planner.SpawnConstruction` and `OnConstructionBuilt`: the accepted placement becomes an
//! entity — grade, health, owner, building, timers (a block's skin and colliders come with its
//! ServerInit, `super::skin`) — is spawned, announced with its effects, and paid for.

use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3};

use super::block::{Block, Decay, Extra, Placed, ROTATE_SECONDS, flags};
use super::defs::Construction;
use super::geom::euler_angles;
use crate::combat::hurt::Combat;
use crate::sim::SimTime;
use crate::truth::Prefabs;

/// `frame_place`, a block's place effect when its construction names none.
const FRAME_PLACE: &str = "assets/bundled/prefabs/fx/build/frame_place.prefab";

/// Who builds and with what: the owner player and the planner's item.
#[derive(Debug, Clone, Copy)]
pub struct Builder {
    /// The held `Planner` entity.
    pub planner: Entity,
    pub player: Entity,
    pub userid: u64,
    pub item_uid: u64,
    pub item_skin: u64,
    /// `ownerItem.conditionNormalized` when it has a condition.
    pub condition: Option<f32>,
    pub instance_data: Option<i32>,
}

/// The placement's `transform.rotation` (`CreateEntity(prefab, pos, rot)`): not
/// `Quaternion.Euler` of the networked angles, which round-trip it only to a few ulps.
#[derive(Component, Debug, Clone, Copy)]
pub struct PlacedRotation(pub Quat);

fn is(world: &World, prefab: u32, t: &str) -> bool {
    world
        .resource::<Prefabs>()
        .get(prefab)
        .is_some_and(|p| p.is(t))
}

/// port: Planner.SpawnConstruction (+ Construction.CreateConstruction's AttachToBuilding and
/// the ServerInit parts placement owns) — `None` for a prefab the truth dump lacks.
#[crate::probe::hit]
pub fn spawn_construction(
    world: &mut World,
    c: &Arc<Construction>,
    pos: Vec3,
    rot: Quat,
    b: &Builder,
    attach_to: Option<Entity>,
) -> Option<Entity> {
    let rotation = euler_angles(rot);
    crate::entity::id_pins::before_place(world, c.prefab_id, [pos.x, pos.y, pos.z]);
    // gotcha: in the spawn bundle, so the colliders added at spawn pose by the quaternion, not its Euler
    let stored = crate::entity::bounds::StoredRotation { q: crate::math::unity::transform::store(rot), euler: rotation.into() };
    let e = crate::entity::spawn::create_prefab_with(
        world,
        None,
        c.prefab_id,
        pos.into(),
        rotation.into(),
        crate::math::Vec3::new(1.0, 1.0, 1.0),
        (PlacedRotation(rot), stored),
    )?;
    let now = world.resource::<SimTime>().seconds();
    let demolish_seconds = world
        .resource::<crate::config::ServerConfig>()
        .decay
        .demolish_seconds as f32;
    let block = c.is_building_block.then(|| {
        let g = c.default_grade();
        Block {
            grade: g.map_or(0, |g| g.grade),
            skin: 0,
            model_state: 0,
            custom_colour: 0,
            paper: [super::wallpaper::Paper::NONE; 2],
        }
    });
    let decay = is(world, c.prefab_id, "DecayEntity");
    let demolishable = decay && (block.is_some() || c.can_be_demolished);
    let rotatable = block.is_some() && c.can_rotate_after_placement && !c.grades.is_empty();
    let mut fl = crate::base::flags::get(world, e);
    if demolishable {
        fl |= flags::DEMOLISH;
    }
    if rotatable {
        fl |= flags::CAN_ROTATE;
    }
    world.entity_mut(e).insert(Placed {
        construction: c.clone(),
        flags: fl,
        owner: b.userid,
        skin: b.item_skin,
        stop_demolishable_at: demolishable.then_some(now + demolish_seconds),
        stop_rotatable_at: rotatable.then_some(now + ROTATE_SECONDS),
        boat: Default::default(),
    });
    if let Some(bl) = block {
        world.entity_mut(e).insert(bl);
    }
    if decay {
        world.entity_mut(e).insert(Decay {
            building_id: 0,
            time_placed: now,
        });
        super::manager::attach_to(world, e, attach_to);
    }
    if c.door {
        world.entity_mut(e).insert(Extra::Door);
    }
    if c.entity_type == "Workbench" {
        world.entity_mut(e).insert(Extra::Workbench);
    }
    super::block::invoke_stops(world, e);
    crate::base::on_placed(world, e, b.player);
    crate::lifecycle::server_init(world, e);
    // After ServerInit: hurt's would clamp a block's grade health to the prefab's start health.
    init_health(world, e, c, block, b.condition);
    crate::children::spawn_with_first_update(world, e, |w| crate::entity::network::send_network_update_immediate(w, e));
    crate::entity::components_port::broadcast_on_parent_spawning(world, e);
    if block.is_some() {
        let fx = c.place_effect.as_deref().unwrap_or(FRAME_PLACE);
        crate::combat::effects::run_on(world, fx, e, 0, Vec3::ZERO, Vec3::ZERO, 0, 0);
    }
    if world.get::<crate::stability::Stability>(e).is_some() {
        crate::stability::update_surrounding_entities(world, e);
    }
    Some(e)
}

/// `BaseCombatEntity.InitializeHealth(max × condition, StartMaxHealth)`: a block's grade health,
/// a growable's 10 (its `ServerInit`), else the prefab's start health; mirrored into the network form.
fn init_health(
    world: &mut World,
    e: Entity,
    c: &Construction,
    block: Option<Block>,
    condition: Option<f32>,
) {
    let prefab = c.prefab_id;
    let start = world
        .resource::<Prefabs>()
        .get(prefab)
        .and_then(|p| p.start_health)
        .unwrap_or(0.0);
    let max = match block {
        Some(bl) => c.grade(bl.grade, bl.skin).map_or(0.0, |g| g.max_health),
        None => start,
    };
    let mut health = max * condition.unwrap_or(1.0);
    // port: BoatBuildingBlock.ServerInit's SetMaxHealth(ContributingHealth) and SetHealthToMax
    if let Some(max) = super::block_port::boat_max_health(world, e) {
        health = max;
    }
    if world.get::<crate::farming::Growable>(e).is_some() {
        health = crate::farming::SEED_HEALTH;
    }
    if !is(world, prefab, "BaseCombatEntity") {
        return;
    }
    world.entity_mut(e).insert(Combat {
        health,
        dead: false,
        last_notify_frame: 0,
    });
    crate::combat::hurt::set_health(world, e, health);
}
