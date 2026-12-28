//! A finished `PlayerBoat`'s parenting triggers: `Init` moves every block's skin's `TriggerParentDelayedExit` under the
//! boat (`BoatBuildingBlock.SetTriggerParent`), where it stays whatever becomes of the block. They stand in for the
//! boat prefab's own `TriggerParent`, which is inactive.

use bevy_ecs::prelude::*;
use rsf_physics::{Geom, Quat, Vec3};

use crate::children::parenting::local_pose_of;
use crate::deployable::ctx;
use crate::entity::hierarchy_port::axis;
use crate::physics::Physics;
use crate::truth::parent_triggers::{Kind, ParentTrigger, SkinMesh, upright_height};
use crate::vehicle::Vehicle;

/// `interestLayers` of every boat skin's trigger.
const INTEREST_LAYERS: i32 = -2_147_350_016;

/// port: PlayerBoat.ParentBlockTriggers — of `boat`'s blocks, parented to it already.
/// TODO(exact): `dismountPositions`; `TriggerHurtNotChild.SetSourceEntity`.
#[crate::probe::hit]
pub fn parent_block_triggers(world: &mut World, boat: Entity, blocks: &[Entity]) {
    let all: Vec<ParentTrigger> = blocks.iter().filter_map(|&b| of_block(world, b)).collect();
    if let Some(mut v) = world.get_mut::<Vehicle>(boat) {
        v.block_triggers = all;
    }
}

/// `SetShouldTriggersParentSwimmers` and `SetTriggersMovementMask`: `Init` lets the triggers parent swimmers and wakes
/// them on X and Z only, `OnDied` undoes both.
pub fn set_parents_swimmers(world: &mut World, boat: Entity, on: bool) {
    let mask = if on { axis::X | axis::Z } else { axis::X | axis::Y | axis::Z };
    if let Some(mut v) = world.get_mut::<Vehicle>(boat) {
        for t in &mut v.block_triggers {
            (t.parent_swimmers, t.trigger_mask) = (on, mask);
        }
    }
}

/// `PostServerLoad`'s `Init` part of this, for every finished boat of a save: once its blocks have their skins.
pub fn restore(world: &mut World) {
    let boats: Vec<Entity> = super::trigger::hosts(world).iter().map(|&(_, e)| e).filter(|&e| ctx::is(world, e, "PlayerBoat")).collect();
    for boat in boats {
        if world.get::<Vehicle>(boat).is_none_or(|v| !v.block_triggers.is_empty()) {
            continue;
        }
        let kids = world.get::<crate::entity::networkable_port::NetChildren>(boat).map(|c| c.0.clone()).unwrap_or_default();
        let blocks: Vec<Entity> = kids.into_iter().filter(|&c| ctx::is(world, c, "BoatBuildingBlock")).collect();
        parent_block_triggers(world, boat, &blocks);
        set_parents_swimmers(world, boat, true);
    }
}

/// The skin's `parentTrigger` of a block that `ProvidesParentingTrigger`, in the boat's space.
fn of_block(world: &World, block: Entity) -> Option<ParentTrigger> {
    let info = ctx::prefab(world, block)?;
    if !info.fields.base.boat_block?.provides_parenting_trigger {
        return None;
    }
    let (skin, ..) = *crate::building::skin::models(world, block)?.first()?;
    let library = &world.resource::<Physics>().library;
    let placed = |at: Vec3, q: Quat| {
        let mut out = Vec::new();
        library.instantiate_triggers(skin, at, q, Vec3::ONE, 0, &mut out);
        // Gotcha: parts carry no names; a hull's other trigger, `PlayerPush`, is the one under the deck
        out.into_iter().map(|c| c.geom).find(|g| middle(g).is_some_and(|m| m.y > at.y))
    };
    let at = local_pose_of(world, block)?;
    let (center, size, rotation, under) = match placed(at.0, at.1)? {
        Geom::Box(b) => (b.center, b.half * 2.0, b.rotation, None),
        g @ Geom::Mesh { .. } => {
            let own = placed(Vec3::ZERO, Quat::IDENTITY)?;
            let Geom::Mesh { mesh, scale, rotation, .. } = &own else { return None };
            let bounds = mesh.local_bounds();
            let mesh_size = bounds.max - bounds.min;
            let under = SkinMesh { skin, center: middle(&own)?, size: mesh_size, rotation: *rotation, at };
            let Geom::Mesh { rotation, .. } = &g else { return None };
            (middle(&g)?, mesh_size.mul_elem(*scale), *rotation, Some(under))
        }
        _ => return None,
    };
    let is = |name: &str| info.path.to_ascii_lowercase().ends_with(name);
    Some(ParentTrigger {
        kind: Kind::DelayedExit,
        path: String::new(),
        interest_layers: INTEREST_LAYERS,
        center,
        size,
        rotation,
        mesh: under.as_ref().map(|u| u.size),
        under,
        height: upright_height(center, size, rotation),
        ignore_if_on_ladder: false,
        padding: 0.0,
        pivot_point: false,
        parent_mounted_players: true,
        parent_sleepers: true,
        parent_swimmers: false,
        override_other_triggers: false,
        check_for_obj_under_feet: !is("/wall.doorway.prefab") && !is("/wall.window.prefab"),
        do_clipping_check: !is("/stair.prefab"),
        expensive_clipping: true,
        trigger_mask: axis::X | axis::Y | axis::Z,
        entity_mask: axis::X | axis::Y | axis::Z,
        ignore_entity_colliders: false,
        associated_mountable: Some(String::new()),
    })
}

/// The middle of a trigger's collider.
fn middle(g: &Geom) -> Option<Vec3> {
    match g {
        Geom::Box(b) => Some(b.center),
        Geom::Mesh { mesh, position, rotation, scale, .. } => {
            let b = mesh.local_bounds();
            Some(*position + rotation.rotate(((b.min + b.max) * 0.5).mul_elem(*scale)))
        }
        _ => None,
    }
}
