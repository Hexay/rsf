//! The blueprint fns in the vector bench. A player's learned list is in no vector: vanilla's disk save of a
//! connected player leaves `persistantData` out.

use std::sync::Arc;

use bevy_ecs::prelude::World;

use super::db::Db;
use crate::persist::Persist;
use crate::probe::V;
use crate::vector::answers::put_out;
use crate::vector::items::{self, ITEM};
use crate::vector::{Cx, FromProbe, Json, Vector};

/// An empty blueprint file: it is keyed by userid, which vectors share, so an earlier one's list would stay.
pub fn fresh_file(world: &mut World) -> Result<(), String> {
    let db = Db::memory(None).map_err(|e| format!("blueprint file: {e}"))?;
    if let Some(mut p) = world.get_resource_mut::<Persist>() {
        p.blueprints.db = Some(Arc::new(db));
    }
    Ok(())
}

pub fn is_item_researchable(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let i = items::index(&mut Cx::new(world, v), "item", ITEM, "item")?.ok_or("arg item: null")?;
    let itemid = items::nodes(v, ITEM).nth(i).and_then(items::info).ok_or("arg item: no definition recorded")?;
    Ok(Some(super::research::is_item_researchable(world, itemid).into()))
}

pub fn scrap_for_research(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let mut cx = Cx::new(world, v);
    let (itemid, level) = (items::itemid_arg(&cx, "info")?, i32::from_probe(&mut cx, "workbenchLevel")?);
    let (cost, tax) = super::tech_tree::scrap_for_research(world, itemid, level);
    put_out("tax", V::from(tax));
    Ok(Some(cost.into()))
}
