//! Saved items, corpses and dropped containers under a parent.

use bevy_ecs::prelude::*;

use crate::children::{SpawnedBy, parenting};
use crate::entity::saved::Restored;
use crate::entity::world_item::WorldItem;
use crate::entity::{NetId, NetIndex};
use crate::parent::trigger::Contacts;
use crate::weapons::world_object::Parented;

type Unlinked = (Or<(With<WorldItem>, With<Contacts>)>, Without<Parented>);

/// `PostInitShared` of a saved body whose parent was loaded: its saved pose is local to it.
pub fn link_restored(world: &mut World) {
    let saved: Vec<(Entity, u64, u32)> = world
        .query_filtered::<(Entity, &Restored), Unlinked>()
        .iter(world)
        .filter_map(|(e, r)| r.0.parent.as_deref().map(|p| (e, p.uid.0, p.bone)))
        .collect();
    for (e, uid, bone) in saved {
        let Some(parent) = world.resource::<NetIndex>().0.get(&NetId(uid)).copied() else { continue };
        let (bone, at) = parenting::bone_pose(world, parent, bone);
        parenting::attach_restored(world, e, parent, bone, at);
        world.entity_mut(e).insert(SpawnedBy(parent));
        if world.get::<WorldItem>(e).is_some() {
            super::parented::server_init(world, e);
            super::parented::on_parented(world, e);
        }
    }
}
