//! A Save override's `info` and `msg` on the bench. The tap records the SaveInfo arg (`forDisk`,
//! `forConnection` = its player's net id and SteamID, `cachedTime`, the entry msg) and the msg
//! after the call ([`rsf_vectors::Vector::msg`]); the port's `&mut ProtoEntity` is handed back
//! through [`ToWorld`] and compared as `Observed::msg`. Vectors from before those records read as
//! disk saves of `this`'s recorded save.

use std::cell::RefCell;

use bevy_ecs::prelude::{Entity, World};
use rsf_proto::Message as _;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;
use serde_json::{Map, Value};

use super::{Cx, FromProbe, FromValue, ToWorld};
use crate::entity::groups::SubscriberIndex;
use crate::entity::player::Player;
use crate::entity::save::SaveInfo;
use crate::net::ConnId;

/// The connections the bench lends a vector's viewers; far from the driver's and det input's.
const BENCH_CONN: u64 = 1 << 62;

thread_local! {
    static MSG_OUT: RefCell<Option<Vec<u8>>> = const { RefCell::new(None) };
}

/// The msg the port's call handed back, cleared for the next vector.
pub fn take_msg() -> Option<Vec<u8>> {
    MSG_OUT.with(|m| m.borrow_mut().take())
}

fn viewer_id(info: &Map<String, Value>) -> Option<Option<u64>> {
    let c = info.get("forConnection")?;
    if c.is_null() {
        return None;
    }
    Some(c.get("player").and_then(Value::as_u64))
}

/// Vanilla's `forConnection` is its player's live connection: the built player gets one
/// (`Player.owner`, `SubscriberIndex`), as a connected player has. Undone by `restore`.
pub fn connect_viewer(world: &mut World, v: &rsf_vectors::Vector) -> Result<(), String> {
    let Some(info) = v.save_info() else { return Ok(()) };
    let Some(id) = viewer_id(info) else { return Ok(()) };
    let id = id.ok_or("info.forConnection: no player")?;
    let e = super::net_entity(world, &Value::from(id))?.ok_or("info.forConnection: no player")?;
    let conn = ConnId(BENCH_CONN + id);
    world.get_mut::<Player>(e).ok_or_else(|| format!("info.forConnection: {id} is not a player"))?.owner = Some(conn);
    world.resource_mut::<SubscriberIndex>().0.insert(conn, e);
    Ok(())
}

/// Drops the connections [`connect_viewer`] lent to entities the vector built.
pub fn disconnect_viewers(world: &mut World, kept: &dyn Fn(Entity) -> bool) {
    world.resource_mut::<SubscriberIndex>().0.retain(|c, e| c.0 < BENCH_CONN || kept(*e));
}

/// A Save's `info`: the recorded SaveInfo, else (older vectors) a disk save at the bench clock.
fn save_info(world: &World, v: &rsf_vectors::Vector) -> Result<SaveInfo, String> {
    let clock = world.resource::<crate::sim::SimTime>();
    let Some(info) = v.save_info() else { return Ok(SaveInfo::disk(clock.seconds(), clock.frame)) };
    let for_disk = info.get("forDisk").and_then(Value::as_bool).ok_or("info.forDisk: not a bool")?;
    let time = info.get("time").and_then(f32::from_value).ok_or("info.time: not recorded")?;
    let frame = info.get("frame").and_then(Value::as_u64).ok_or("info.frame: not recorded")?;
    let for_connection = match viewer_id(info) {
        None => SaveInfo::NO_CONNECTION,
        Some(id) => ConnId(BENCH_CONN + id.ok_or("info.forConnection: no player")?),
    };
    Ok(SaveInfo { for_connection, time, frame, for_disk })
}

impl FromProbe for SaveInfo {
    fn from_probe(cx: &mut Cx, _: &str) -> Result<Self, String> {
        save_info(cx.world, cx.v)
    }
}

/// Vanilla's recorded msg after an override holds its whole `base.Save` chain, while a port is one
/// part of ours' flat `entity::save::save`. So a vector with a msg compares that whole save of
/// `this` (`Observed::msg_chain`). None: no msg recorded, or `this` isn't a networkable.
pub fn chain_msg(world: &World, v: &rsf_vectors::Vector) -> Option<Vec<u8>> {
    v.msg.as_ref()?;
    let e = super::net_entity(world, &Value::from(v.ent?)).ok()??;
    let info = save_info(world, v).ok()?;
    crate::entity::save::save(world, e, info)?.to_bytes().ok()
}

/// A Load's `disk`/`msg`: the LoadInfo's record. A Save's `msg`: the SaveInfo's entry msg, else
/// `this`'s recorded disk save. A Load vector without the LoadInfo (pre's save isn't the record) skips.
impl FromProbe for ProtoEntity {
    fn from_probe(cx: &mut Cx, name: &str) -> Result<Self, String> {
        if let Some(m) = cx.v.load_info().and_then(|i| i.get("msg")).filter(|_| matches!(name, "disk" | "msg")) {
            return super::scope::decode(m.as_str().ok_or("info.msg: not recorded")?);
        }
        match name {
            "msg" => {}
            "disk" => return Err("arg disk: no LoadInfo recorded (Load captures before 2026-11-24)".into()),
            _ => return Err(format!("signature: {name}")),
        }
        if let Some(m) = cx.v.save_info().and_then(|i| i.get("msg")) {
            return super::scope::decode(m.as_str().ok_or("info.msg: not recorded")?);
        }
        let this = cx.v.pre.nodes.iter().find(|n| n.id.is_some() && n.id == cx.v.ent).ok_or_else(|| format!("arg {name}: no this node"))?;
        super::scope::decode(this.save.as_deref().ok_or_else(|| format!("arg {name}: this has no save"))?)
    }
}

impl ToWorld for ProtoEntity {
    fn put(self, _: &mut World, _: &rsf_vectors::Vector) -> Result<(), String> {
        let bytes = self.to_bytes().map_err(|e| format!("msg: {e:?}"))?;
        MSG_OUT.with(|m| *m.borrow_mut() = Some(bytes));
        Ok(())
    }
}
