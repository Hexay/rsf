//! What `Signage.Load` and `CarvablePumpkin.Load` do with the files db: a picture whose file is gone is cleared, and a sign
//! without any picture is unlocked.
//! Not vanilla: with a db that wasn't there at start nothing is touched, so moving only a `.sav` costs no painting or lock.

use bevy_ecs::prelude::*;
use rsf_deploy::file_storage::Kind;
use rsf_deploy::signs::Class;

use super::{fields, state};
use crate::base::flags::LOCKED;
use crate::deployable::ctx;
use crate::entity::file_storage;
use crate::entity::saved::Restored;

/// The loaded signs' and pumpkins' `textureIDs`, one per paintable source.
fn slots(world: &World, e: Entity) -> Option<Vec<u32>> {
    let sign = world.get::<Restored>(e)?.0.sign.as_deref()?;
    state::class(world, e).filter(|c: &Class| c.has_slots())?;
    let mut ids = if sign.image_ids.is_empty() { vec![sign.imageid] } else { sign.image_ids.clone() };
    ids.resize(fields::paintable_sources(world, e), 0);
    Some(ids)
}

/// The boot's signs. A snapshot of a running server (`live_save`) was never loaded by vanilla, so it has no such pass.
pub fn load_files(world: &mut World, es: &[(u64, Entity)]) {
    if world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save) {
        return;
    }
    super::sculpture_data::load_files(world, es);
    let signs: Vec<(Entity, Vec<u32>)> = es.iter().filter_map(|&(_, e)| Some((e, slots(world, e)?))).collect();
    if signs.is_empty() {
        return;
    }
    if file_storage::is_complete(world) {
        for (e, ids) in signs {
            load(world, e, ids);
        }
        return;
    }
    let painted = signs.iter().filter(|(_, ids)| ids.iter().any(|&id| id != 0)).count();
    if painted > 0 {
        file_storage::mark_incomplete(world);
        tracing::warn!(
            "UPLOADED FILES MISSING: the save has {painted} painted signs, but it came without its sv.files.289.db. They show \
             no picture; their pictures' ids and locks are kept. Stop the server and copy that file from the old server beside \
             the cfg folder to get them back."
        );
    }
}

/// port: Signage.Load
/// port: CarvablePumpkin.Load
/// — the files' part; the fields are `state`'s.
#[crate::probe::hit]
fn load(world: &mut World, e: Entity, mut ids: Vec<u32>) {
    let (mut any, mut cleared) = (false, false);
    for (part, id) in (0u32..).zip(&mut ids).filter(|(_, id)| **id != 0) {
        if file_storage::get(world, e, *id, Kind::Png as u8, part).is_some() {
            any = true;
            continue;
        }
        tracing::info!("Frame {part} (id={id}) doesn't exist, clearing");
        *id = 0;
        cleared = true;
    }
    if cleared && let Some(sign) = world.get_mut::<Restored>(e).and_then(|r| r.into_inner().0.sign.as_deref_mut()) {
        sign.image_ids = ids;
    }
    if !any && ctx::has(world, e, LOCKED) {
        ctx::set_local(world, e, LOCKED, false);
    }
}
