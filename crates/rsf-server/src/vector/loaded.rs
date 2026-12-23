//! A `Load(LoadInfo)` override's fresh `this` (pre: a prefab instance at its defaults, `Spawn`ed). Ours never has that
//! state: a record makes its entity (`entity::saved::spawn_record`, `BaseEntity.Load`'s part), so the bench builds `this`
//! from the record, not from pre, and the call's own part runs on it. Post is compared whole. What the call can't have
//! touched yet stays pre's: the network group (`Spawn`'s, `SaveRestore.Load` updates it after every Load) and what a more
//! derived override loads once this one returned ([`outer`]).

use bevy_ecs::prelude::World;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;
use rsf_vectors::Vector;
use serde_json::Value;

use crate::truth::Prefabs;

/// The bench's `this` for such a call; `None` for any other.
pub fn record(world: &World, v: &Vector) -> Result<Option<ProtoEntity>, String> {
    let Some(msg) = msg(v) else { return Ok(None) };
    let mut to = super::scope::decode(msg)?;
    let Some(pre) = v.this().and_then(|n| n.save.as_deref()) else { return Ok(Some(to)) };
    let pre = super::scope::decode(pre)?;
    outer(world, &v.f, &mut to, &pre);
    if to.parent.is_none()
        && let (Some(b), Some(p)) = (to.base_networkable.as_deref_mut(), pre.base_networkable.as_deref())
    {
        b.group = p.group;
    }
    Ok(Some(to))
}

/// `SetParent` moves `this` to the parent's group: an input the vector lacks unless the parent is a node.
pub fn unrecorded(v: &Vector, record: &ProtoEntity) -> Option<String> {
    let parent = record.parent.as_deref()?.uid.0;
    let node = v.pre.nodes.iter().any(|n| n.id == Some(parent));
    (!node).then(|| format!("pre parentEntity.net: parent {parent} is no node"))
}

// every fromDisk caller (SaveRestore, CopyPaste, TransferHandler) loads an entity it just created
fn msg(v: &Vector) -> Option<&str> {
    let over = v.f.ends_with(".Load") && v.f != "BaseNetworkable.Load";
    let info = v.load_info().filter(|i| over && i.get("fromDisk") == Some(&Value::Bool(true)))?;
    let fresh = v.this().and_then(|n| n.v.get("flags")) == Some(&Value::from(0));
    info.get("msg").and_then(Value::as_str).filter(|_| fresh)
}

/// The fields an override below `f` in `this`' chain loads after `f` returned, at pre's values.
fn outer(world: &World, f: &str, to: &mut ProtoEntity, pre: &ProtoEntity) {
    let id = to.base_networkable.as_deref().map_or(0, |b| b.prefab_id);
    let Some(info) = world.resource::<Prefabs>().get(id) else { return };
    match f {
        // HalloweenDungeon.Load: dungeonInstance, secondsUsed, timeAlive
        "BasePortal.Load" if info.is("HalloweenDungeon") => {
            let Some(io) = to.io_entity.as_deref_mut() else { return };
            let p = pre.io_entity.as_deref().cloned().unwrap_or_default();
            (io.generic_ent_ref3, io.generic_float1, io.generic_float2) = (p.generic_ent_ref3, p.generic_float1, p.generic_float2);
        }
        // LootableCorpse.Load: the names, playerSteamID, containers
        "BaseCorpse.Load" if info.is("LootableCorpse") => to.lootable_corpse = pre.lootable_corpse.clone(),
        _ => {}
    }
}
