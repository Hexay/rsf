//! The gun's own prefab colliders on its turning nodes (the mortar's tube under its pitch node):
//! Unity carries them with the nodes, so each changed pose re-places them from `pose::chain`.

use bevy_ecs::prelude::*;
use rsf_physics::Collider;
use rsf_physics::library::{Part, Trs};

use super::Gun;
use super::pose::chain;
use crate::entity::Networkable;
use crate::entity::colliders::{EntityColliders, owner};
use crate::math::unity::transform::Local;
use crate::physics::Physics;

fn trs(l: &Local) -> Trs {
    Trs { position: l.position, rotation: l.rotation, scale: l.scale }
}

/// The deepest gun node on `part`'s transform chain (matched level by level on the prefab's
/// local poses) and how many chain levels it stands for.
fn on_node(gun: &Gun, part: &Part) -> (usize, usize) {
    let nodes = &gun.def.nodes.nodes;
    let mut at = (0, 0);
    for (depth, t) in part.chain.iter().enumerate() {
        let l = |i: usize| nodes[i].local;
        let next = (0..nodes.len()).find(|&i| {
            nodes[i].parent == Some(at.0) && l(i).position == t.position && l(i).rotation == t.rotation && l(i).scale == t.scale
        });
        match next {
            Some(i) => at = (i, depth + 1),
            None => break,
        }
    }
    at
}

/// Re-places the gun's prefab colliders at its node poses; a prefab with none on a gun node keeps
/// the entity-level placement.
pub fn place(world: &mut World, e: Entity) {
    let (Some(phys), Some(gun), Some(net)) = (world.get_resource::<Physics>(), world.get::<Gun>(e), world.get::<Networkable>(e))
    else {
        return;
    };
    let Some(parts) = phys.library.prefab(net.prefab_id) else { return };
    let placed: Vec<(usize, usize)> = parts.iter().map(|p| on_node(gun, p)).collect();
    if placed.iter().all(|&(node, _)| node == 0) || world.get::<EntityColliders>(e).is_none() {
        return;
    }
    let mut out = Vec::with_capacity(parts.len());
    for (part, &(node, depth)) in parts.iter().zip(&placed) {
        let posed = chain(world, e, gun, node);
        let Some((root, levels)) = posed.split_first() else { continue };
        let p = Part { chain: levels.iter().map(trs).chain(part.chain[depth..].iter().copied()).collect(), ..part.clone() };
        if let Some(geom) = phys.library.place_part(&p, &trs(root)) {
            out.push(Collider { geom, layer: part.layer, owner: owner(net.id) });
        }
    }
    let phys = phys.clone();
    let old = world.entity_mut(e).take::<EntityColliders>().map_or_else(Vec::new, |c| c.0);
    for h in old {
        phys.world.remove_dynamic(h);
    }
    let handles = out.into_iter().map(|c| phys.world.add_dynamic(c)).collect();
    world.entity_mut(e).insert(EntityColliders(handles));
}
