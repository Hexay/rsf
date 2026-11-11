//! Signs vectors: `this` (a sign) and the player argument from `pre`, the port, the sign's
//! modelled fields after.

use std::collections::HashSet;

use rsf_vectors::check::Observed;
use rsf_vectors::{Node, Vector};
use serde_json::{Map, Value};

use super::oracle::{Oracle, UNRECORDED};
use crate::env::Ret;
use crate::signs::{self, Class, Player, Sign};

const ADMINS_ALWAYS: &str = "Signage.AdminsCanAlwaysUpdateSigns";

pub fn run(v: &Vector, probed: &HashSet<String>) -> Option<Result<Observed, String>> {
    let (class, method) = v.f.split_once('.')?;
    let class = Class::of(std::iter::once(class))?;
    let known = [
        "CanUpdateSign", "CanUnlockSign", "CanLockSign", "LogEdit", "EnsureInitialized", "ClearContent",
        "SetTextureCRCs", "ShouldNetworkOwnerInfo", "WriteSyncVar",
    ];
    if !known.contains(&method) {
        return None;
    }
    let method = method.to_string();
    Some(build(v, class).and_then(|(mut s, p)| {
        let mut env = Oracle::new(v, probed);
        let admins = v.pre.s.get(ADMINS_ALWAYS).and_then(Value::as_bool).unwrap_or(true);
        let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            call(&mut env, &method, &mut s, p.as_ref(), admins, &v.args)
        }));
        let ret = run.unwrap_or_else(|e| match e.downcast_ref::<String>() {
            Some(m) if m.starts_with(UNRECORDED) => Err(m.clone()),
            _ => std::panic::resume_unwind(e),
        })?;
        Ok(observe(&s, ret, env.trace.calls))
    }))
}

fn call(env: &mut Oracle, m: &str, s: &mut Sign, p: Option<&Player>, admins: bool, args: &Map<String, Value>) -> Result<Option<Value>, String> {
    let player = || p.ok_or_else(|| "no player node".to_string());
    Ok(match m {
        "CanUpdateSign" => signs::can_update_sign(env, s, player()?, admins).ret(),
        "CanUnlockSign" => signs::can_unlock_sign(env, s, player()?, admins).ret(),
        "CanLockSign" => signs::can_lock_sign(env, s, player()?, admins).ret(),
        "LogEdit" => {
            let p = player()?;
            signs::log_edit(env, s, p.id, p.userid);
            None
        }
        "EnsureInitialized" => {
            signs::ensure_initialized(env, s);
            None
        }
        "ClearContent" => {
            signs::clear_content(env, s);
            None
        }
        "SetTextureCRCs" => {
            let crcs: Option<Vec<u32>> = args.get("crcs").and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_u64().map(|x| x as u32)).collect());
            signs::set_texture_crcs(env, s, &crcs.ok_or("arg crcs")?);
            None
        }
        "ShouldNetworkOwnerInfo" => signs::should_network_owner_info(env, s).ret(),
        "WriteSyncVar" => {
            let id = args.get("id").and_then(Value::as_u64).ok_or("arg id")? as u8;
            signs::write_sync_var(env, s, id, &mut Vec::new()).ret()
        }
        _ => return Err(format!("not ported: {m}")),
    })
}

fn u64_of(n: &Node, k: &str) -> u64 {
    n.v.get(k).and_then(Value::as_u64).unwrap_or(0)
}

fn build(v: &Vector, class: Class) -> Result<(Sign, Option<Player>), String> {
    let this = v.this().ok_or("no this node")?;
    let id = v.ent.ok_or("no this id")?;
    let n = |k: &str| this.v.get(k);
    let count = n("TextureCount").and_then(Value::as_u64).unwrap_or(0) as usize;
    let mut s = Sign::new(id, class, count, this.ty == "NeonSign");
    s.flags = n("flags").and_then(Value::as_i64).unwrap_or(0) as i32;
    s.owner_id = u64_of(this, "OwnerID");
    s.texture_ids = n("textureIDs").and_then(Value::as_array).map(|a| a.iter().map(|x| x.as_u64().unwrap_or(0) as u32).collect());
    s.edit_history = n("editHistory").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_u64).collect()).unwrap_or_default();
    s.overlay_crc = u64_of(this, "_overlayTextureCrc") as u32;
    s.photo_entity = u64_of(this, "_photoEntity.uid");
    s.easel_id = u64_of(this, "__sync_EaselId");
    s.required_held = n("RequiredHeldEntity.itemid").and_then(Value::as_i64).map(|x| x as i32);
    let parent = u64_of(this, "parentEntity.uid");
    if parent != 0 && v.pre.node(parent).is_none_or(|p| p.ty == "RentableShop") {
        return Err("rentable shop parent: ShopOwnerId not recorded".into());
    }
    let pid = v.args.get("player").or_else(|| v.args.get("byPlayer")).and_then(Value::as_u64);
    let player = match pid {
        None => None,
        Some(pid) => {
            let pn = v.pre.node(pid).ok_or("player node missing")?;
            if s.required_held.is_some() {
                return Err("held item not recorded".into());
            }
            let userid = pn.v.get("UserIDString").and_then(Value::as_str).ok_or("player userID not recorded")?;
            Some(Player {
                id: pid,
                userid: userid.parse().map_err(|_| "player userID")?,
                flags: pn.v.get("playerFlags").and_then(Value::as_i64).unwrap_or(0) as i32,
                owner_id: u64_of(pn, "OwnerID"),
                held_item: None,
            })
        }
    };
    Ok((s, player))
}

fn observe(s: &Sign, ret: Option<Value>, calls: Vec<rsf_vectors::Call>) -> Observed {
    let mut m = Map::new();
    m.insert("flags".into(), Value::from(s.flags));
    m.insert("OwnerID".into(), Value::from(s.owner_id));
    m.insert("editHistory".into(), Value::from(s.edit_history.clone()));
    if s.class != Class::CarvablePumpkin {
        m.insert("__sync_EaselId".into(), Value::from(s.easel_id));
    }
    if s.class.has_slots() {
        m.insert("textureIDs".into(), s.texture_ids.clone().map_or(Value::Null, Value::from));
    } else {
        m.insert("_overlayTextureCrc".into(), Value::from(s.overlay_crc));
        m.insert("_photoEntity.uid".into(), Value::from(s.photo_entity));
    }
    let mut o = Observed { ret, calls, ..Default::default() };
    o.nodes.insert(s.id, m);
    o
}
