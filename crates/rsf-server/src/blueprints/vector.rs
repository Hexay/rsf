//! The blueprint fns in the vector bench. A player's learned list comes from the `cachedPersistantPlayer` state
//! path (vanilla's disk save of a connected player leaves `persistantData` out), a file's row from the
//! `PersistantPlayer.Deserialize` that read it.

use std::sync::Arc;

use bevy_ecs::prelude::{Entity, World};
use rsf_proto::Message;
use rsf_proto::generated::protobuf::PersistantPlayer;
use serde_json::json;

use super::db::Db;
use crate::entity::player::Player;
use crate::persist::Persist;
use crate::probe::{V, inventory};
use crate::vector::answers::put_out;
use crate::vector::items::{self, ITEM};
use crate::vector::{Cx, FromProbe, Json, Vector};

inventory::submit! {
    crate::watch::Field {
        path: "cachedPersistantPlayer.unlockedItems",
        read: |w, e| {
            w.get::<Player>(e)?;
            Some(super::player::cached(w, e).map_or(V::Null, |p| V::Json(p.unlocked_items.clone().into())))
        },
        set: Some(|w, e, v| {
            let list: Option<Vec<i32>> = serde_json::from_value(v.clone()).map_err(|e| format!("learned items: {e}"))?;
            let mut p = w.get_resource_mut::<Persist>().ok_or("no blueprint file")?;
            match list {
                Some(unlocked_items) => p.blueprints.cached.insert(e, PersistantPlayer { unlocked_items, ..Default::default() }),
                None => p.blueprints.cached.remove(&e),
            };
            Ok(())
        }),
    }
}

/// An empty blueprint file: it is keyed by userid, which vectors share, so an earlier one's list would stay.
pub fn fresh_file(world: &mut World) -> Result<(), String> {
    let db = Db::memory(None).map_err(|e| format!("blueprint file: {e}"))?;
    if let Some(mut p) = world.get_resource_mut::<Persist>() {
        p.blueprints.db = Some(Arc::new(db));
    }
    Ok(())
}

/// The row vanilla read during the call. A vector holds direct callees only, so GetPlayerInfo's comes from what
/// FetchFromDatabase returned to it; the row's own bytes are checked by that fn's vector.
fn recorded_row(v: &Vector) -> Result<Option<Vec<u8>>, String> {
    if let Some(bytes) = v.calls.iter().find_map(|c| c.args.get("buffer").filter(|_| c.f == "PersistantPlayer.Deserialize")) {
        return serde_json::from_value(bytes.clone()).map(Some).map_err(|e| format!("the row's bytes: {e}"));
    }
    let Some(info) = v.calls.iter().find(|c| c.f == "UserPersistance.FetchFromDatabase").and_then(|c| c.ret.as_ref()) else {
        return Ok(None);
    };
    if info.is_null() {
        return Ok(None);
    }
    let field = |e| format!("the fetched info: {e}");
    let p = PersistantPlayer {
        unlocked_items: serde_json::from_value(info["unlockedItems"].clone()).map_err(field)?,
        protocol_version: serde_json::from_value(info["protocolVersion"].clone()).map_err(field)?,
    };
    p.to_bytes().map(Some).map_err(|e| format!("the fetched info: {e}"))
}

/// A file with the row vanilla read during the call, if it read one, and the call's user.
fn recorded_file(world: &World, v: &Vector) -> Result<(Db, u64), String> {
    let userid = Cx::new(world, v).arg("playerID")?.as_u64().ok_or("arg playerID: no id")?;
    let db = Db::memory(None).map_err(|e| format!("blueprint file: {e}"))?;
    if let Some(row) = recorded_row(v)? {
        db.set_row(userid, &row, 0).map_err(|e| format!("blueprint file: {e}"))?;
    }
    Ok((db, userid))
}

fn recorded_form(p: &PersistantPlayer) -> Json {
    json!({"unlockedItems": p.unlocked_items, "protocolVersion": p.protocol_version})
}

pub fn fetch_from_database(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let (db, userid) = recorded_file(world, v)?;
    Ok(Some(db.fetch(userid).as_ref().map_or(Json::Null, recorded_form)))
}

pub fn get_player_info(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let (db, userid) = recorded_file(world, v)?;
    Ok(Some(recorded_form(&db.player_info(userid))))
}

pub fn is_item_researchable(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let i = items::index(&mut Cx::new(world, v), "item", ITEM, "item")?.ok_or("arg item: null")?;
    let itemid = items::nodes(v, ITEM).nth(i).and_then(items::info).ok_or("arg item: no definition recorded")?;
    Ok(Some(super::research::is_item_researchable(world, itemid).into()))
}

pub fn scrap_for_research(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let mut cx = Cx::new(world, v);
    let (itemid, level) = (items::itemid_arg(&cx, "info")?, i32::from_probe(&mut cx, "workbenchLevel")?);
    let bench = Option::<Entity>::from_probe(&mut cx, "workbench")?;
    let (cost, tax) = super::tech_tree::scrap_for_research(world, itemid, level, bench);
    put_out("tax", V::from(tax));
    Ok(Some(cost.into()))
}
