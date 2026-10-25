//! `Planner.SpawnConstruction` and `OnConstructionBuilt`: the accepted placement becomes an
//! entity — grade, health, owner, building, timers, colliders (a block's are its grade skin's) —
//! is spawned, announced with its effects, and paid for.

use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3};

use super::block::{Block, Decay, Extra, Placed, ROTATE_SECONDS, flags};
use super::defs::Construction;
use super::geom::euler_angles;
use super::growable::{Growable, from_instance_data};
use crate::combat::hurt::Combat;
use crate::entity::colliders::{EntityColliders, owner};
use crate::entity::{Networkable, Transform};
use crate::physics::Physics;
use crate::sim::SimTime;
use crate::truth::{Prefabs, StringPool};

/// `frame_place`, a block's place effect when its construction names none.
const FRAME_PLACE: &str = "assets/bundled/prefabs/fx/build/frame_place.prefab";

/// Who builds and with what: the owner player and the planner's item.
#[derive(Debug, Clone, Copy)]
pub struct Builder {
    pub player: Entity,
    pub userid: u64,
    pub item_uid: u64,
    pub item_skin: u64,
    /// `ownerItem.conditionNormalized` when it has a condition.
    pub condition: Option<f32>,
    pub instance_data: Option<i32>,
}

/// port: BuildingBlock.ChangeSkin (colliders) — the old skin's colliders go, the current
/// grade's `skinObject` colliders come at the entity's current pose.
pub fn change_skin(world: &mut World, e: Entity) {
    let (Some(p), Some(b)) = (
        world.get::<Placed>(e).map(|p| p.construction.clone()),
        world.get::<Block>(e).copied(),
    ) else {
        return;
    };
    crate::entity::colliders::remove_colliders(world, e);
    add_skin_colliders(world, e, &p, b.grade, b.skin);
}

/// A block's colliders are its `ConstructionGrade.skinObject`'s (`BuildingBlock.ChangeSkin`).
pub(crate) fn add_skin_colliders(world: &mut World, e: Entity, c: &Construction, grade: i32, skin: u64) {
    let Some(path) = c.grade(grade, skin).and_then(|g| g.skin_prefab.clone()) else {
        return;
    };
    let skin_id = world.resource::<StringPool>().get(&path);
    let (Some(phys), Some(net), Some(tf)) = (
        world.get_resource::<Physics>().cloned(),
        world.get::<Networkable>(e).cloned(),
        world.get::<Transform>(e).copied(),
    ) else {
        return;
    };
    let mut parts = Vec::new();
    phys.library.instantiate(
        skin_id,
        tf.position.into(),
        crate::entity::bounds::rotation_of(world, e),
        rsf_physics::Vec3::ONE,
        owner(net.id),
        &mut parts,
    );
    let mut handles: Vec<_> = parts
        .into_iter()
        .map(|p| phys.world.add_dynamic(p))
        .collect();
    if handles.is_empty() {
        return;
    }
    if let Some(mut existing) = world.get_mut::<EntityColliders>(e) {
        existing.0.append(&mut handles);
    } else {
        world.entity_mut(e).insert(EntityColliders(handles));
    }
}

fn is(world: &World, prefab: u32, t: &str) -> bool {
    world
        .resource::<Prefabs>()
        .get(prefab)
        .is_some_and(|p| p.is(t))
}

/// port: Planner.SpawnConstruction (+ Construction.CreateConstruction's AttachToBuilding and
/// the ServerInit parts placement owns) — `None` for a prefab the truth dump lacks.
pub fn spawn_construction(
    world: &mut World,
    c: &Arc<Construction>,
    pos: Vec3,
    rot: Quat,
    b: &Builder,
    attach_to: Option<Entity>,
) -> Option<Entity> {
    let rotation = euler_angles(rot);
    let e = crate::entity::spawn::create_prefab(
        world,
        c.prefab_id,
        pos.into(),
        rotation.into(),
        crate::math::Vec3::new(1.0, 1.0, 1.0),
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
        }
    });
    let decay = is(world, c.prefab_id, "DecayEntity");
    let demolishable = decay && (block.is_some() || c.can_be_demolished);
    let rotatable = block.is_some() && c.can_rotate_after_placement && !c.grades.is_empty();
    let mut fl = 0;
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
    });
    if let Some(bl) = block {
        world.entity_mut(e).insert(bl);
        add_skin_colliders(world, e, c, bl.grade, bl.skin);
    }
    if decay {
        world.entity_mut(e).insert(Decay {
            building_id: 0,
            time_placed: now,
        });
        super::manager::attach_to(world, e, attach_to);
    }
    if let Some(d) = c.door {
        world.entity_mut(e).insert(Extra::Door {
            can_npc_open: d.0,
            can_hand_open: d.1,
            is_security_door: d.2,
        });
    }
    if c.entity_type == "Workbench" {
        world.entity_mut(e).insert(Extra::Workbench);
    }
    if is(world, c.prefab_id, "GrowableEntity") {
        let g: Growable = super::growable::server_init(world);
        world.entity_mut(e).insert(g);
    }
    crate::base::on_placed(world, e, b.player);
    crate::lifecycle::server_init(world, e);
    if decay {
        // port: DecayEntity.ServerInit — `CheckMerge` now that the links exist.
        super::manager::check_merge(world, e);
    }
    // After ServerInit: hurt's would clamp a block's grade health to the prefab's start health.
    init_health(world, e, c, block, b.condition);
    crate::entity::network::send_network_update_immediate(world, e);
    if block.is_some() {
        let fx = c.place_effect.as_deref().unwrap_or(FRAME_PLACE);
        crate::combat::effects::run_on(world, fx, e, 0, Vec3::ZERO, Vec3::ZERO, 0, 0);
    }
    if world.get::<crate::stability::Stability>(e).is_some() {
        crate::stability::update_surrounding_entities(world, e);
    }
    if let Some(data) = b
        .instance_data
        .filter(|_| c.deployable.as_ref().is_some_and(|d| d.wants_instance_data))
        && world.get::<Growable>(e).is_some()
    {
        world
            .entity_mut(e)
            .insert((from_instance_data(data), crate::entity::NetworkDirty));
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
    if world.get::<Growable>(e).is_some() {
        health = super::growable::SEED_HEALTH;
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
