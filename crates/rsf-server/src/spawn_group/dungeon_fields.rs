//! Vector fields of `HalloweenDungeon` / `ProceduralDynamicDungeon` that ours derives: the grid, the
//! entrance cell and the spent seed from `baseseed` once the cells stand, `dungeonPrefab.guid` from truth.

use std::collections::HashMap;
use std::sync::OnceLock;

use bevy_ecs::prelude::*;
use serde_json::Value;

use super::dungeon_cells::DungeonCells;
use super::dungeon_grid::{ENTRANCE, Layout, layout};
use crate::deployable::ctx::is;
use crate::probe::{V, inventory};
use crate::watch::Field;

/// The generated layout; `Some(None)` before GenerateGrid.
fn generated(w: &World, e: Entity) -> Option<Option<Layout>> {
    is(w, e, "ProceduralDynamicDungeon").then(|| {
        w.get::<DungeonCells>(e)?;
        Some(layout(super::dungeon_fresh::saved_seed(w, e)?, super::dungeon_fresh::resolution(w, e)?))
    })
}

/// `entranceHack`'s open side towards the neighbour at (`dx`, `dy`): the pick matched the grid's.
fn side(w: &World, e: Entity, dx: i32, dy: i32) -> Option<V> {
    Some(generated(w, e)?.map_or(V::Null, |l| V::Bool(l.grid.get(ENTRANCE.0 + dx, ENTRANCE.1 + dy))))
}

inventory::submit! {
    Field {
        path: "grid",
        read: |w, e| Some(V::Json(generated(w, e)?.map_or_else(Vec::new, |l| l.grid.cells).into())),
        set: None,
    }
}

inventory::submit! {
    Field {
        path: "seed",
        // before ServerInit generates the layout: the loaded record's
        read: |w, e| {
            let loaded = || w.get::<crate::entity::saved::Restored>(e).and_then(|r| r.0.procedural_dungeon.as_deref().map(|d| d.seed));
            Some(V::Int(generated(w, e)?.map(|l| l.seed).or_else(loaded).unwrap_or(0).into()))
        },
        set: None,
    }
}

inventory::submit! {
    Field { path: "entranceHack.entrance", read: |w, e| Some(generated(w, e)?.map_or(V::Null, |_| V::Bool(true))), set: None }
}

inventory::submit! {
    Field { path: "entranceHack.north", read: |w, e| side(w, e, 0, 1), set: None }
}

inventory::submit! {
    Field { path: "entranceHack.south", read: |w, e| side(w, e, 0, -1), set: None }
}

inventory::submit! {
    Field { path: "entranceHack.west", read: |w, e| side(w, e, -1, 0), set: None }
}

inventory::submit! {
    Field { path: "entranceHack.east", read: |w, e| side(w, e, 1, 0), set: None }
}

/// truth prefabs.json's asset path → guid.
fn guids(w: &World) -> &'static HashMap<String, String> {
    static MAP: OnceLock<HashMap<String, String>> = OnceLock::new();
    MAP.get_or_init(|| {
        let Some(dir) = w.get_resource::<crate::config::ServerConfig>().map(|c| c.truth.clone()) else { return HashMap::new() };
        let json = std::fs::read(dir.join("prefabs.json")).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).unwrap_or_default();
        let lists = json.as_object().into_iter().flat_map(|o| o.values()).filter_map(Value::as_array).flatten();
        lists.filter_map(|p| Some((p.get("name")?.as_str()?.to_owned(), p.get("guid")?.as_str()?.to_owned()))).collect()
    })
}

inventory::submit! {
    Field {
        path: "dungeonPrefab.guid",
        read: |w, e| {
            let path = super::dungeon_fresh::dungeon_prefab(w, e)?;
            guids(w).get(path).map(|g| V::Str(g.clone()))
        },
        set: None,
    }
}
