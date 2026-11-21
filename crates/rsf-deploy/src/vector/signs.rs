//! Signs vectors: `this` (a sign) and the player argument from `pre`, the port, the sign's
//! modelled fields after (sync vars: `__sync_*`, `_serverSyncVarQueue`, `_autosaveBuffer`).

use std::collections::HashSet;

use rsf_vectors::check::Observed;
use rsf_vectors::{Node, Vector};
use serde_json::{Map, Value};

use super::oracle::{Oracle, UNRECORDED};
use crate::env::Ret;
use crate::signs::{self, Class, Frame, Player, Sign};

const ADMINS_ALWAYS: &str = "Signage.AdminsCanAlwaysUpdateSigns";
const QUEUE: &str = "_serverSyncVarQueue";
const BUFFER: &str = "_autosaveBuffer";
const COLOUR: [&str; 4] = ["__sync_TextColour.r", "__sync_TextColour.g", "__sync_TextColour.b", "__sync_TextColour.a"];

const KNOWN: [&str; 23] = [
    "CanUpdateSign", "CanUnlockSign", "CanLockSign", "LogEdit", "EnsureInitialized", "ClearContent", "SetTextureCRCs",
    "ShouldNetworkOwnerInfo", "WriteSyncVar", "ServerInit", "PostInitShared", "__GetWeaverID", "set_EaselId",
    "set_FrameText", "set_TextColour", "set_IsShutterOpen", "SetFrameText", "SetTextColour", "RPC_ToggleShutter",
    "OnFlagToggled", "WriteAutoSaveSyncVars", "AutoSaveSyncVars", "AutoLoadSyncVars",
];

/// The declaring class of `f`'s type name, and the frame subclass of the runtime type.
fn classes(declaring: &str, runtime: &str) -> Option<(Class, Frame)> {
    let frame = Frame::of([runtime].into_iter());
    let class = match declaring {
        "OrnateFrame" | "ShutterFrame" | "FlagTogglePhotoFrame" => Class::PhotoFrame,
        c => Class::of(std::iter::once(c))?,
    };
    Some((class, frame))
}

pub fn run(v: &Vector, probed: &HashSet<String>) -> Option<Result<Observed, String>> {
    let (declaring, method) = v.f.split_once('.')?;
    if !KNOWN.contains(&method) {
        return None;
    }
    let runtime = v.this().map_or(declaring, |n| n.ty.as_str());
    let (class, frame) = classes(declaring, runtime)?;
    // a subclass's `base.` call: the declaring class's own body
    let base = declaring == class.name() && frame != Frame::Plain && matches!(method, "WriteSyncVar" | "WriteAutoSaveSyncVars");
    let method = if base { format!("base.{method}") } else { method.to_string() };
    Some(build(v, class, frame).and_then(|(mut s, p, mut st)| {
        let mut env = Oracle::new(v, probed);
        let admins = v.pre.s.get(ADMINS_ALWAYS).and_then(Value::as_bool).unwrap_or(true);
        let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            call(&mut env, &method, &mut s, p.as_ref(), admins, &v.args, &mut st)
        }));
        let ret = run.unwrap_or_else(|e| match e.downcast_ref::<String>() {
            Some(m) if m.starts_with(UNRECORDED) => Err(m.clone()),
            _ => std::panic::resume_unwind(e),
        })?;
        st.queue |= env.queued;
        st.warmed = env.queued != 0;
        Ok(observe(&s, &st, ret, env.trace.calls))
    }))
}

/// `BaseEntity` state the sync var ports touch.
struct Base {
    queue: u32,
    buffer: Vec<u8>,
    /// Pending invokes (`invokes` probes): `WarmupSyncVars` adds the packed send.
    inv: Option<Vec<String>>,
    /// The call queued a var.
    warmed: bool,
    /// FlagTogglePhotoFrame `flagsToToggle` (an int, or the enum's name).
    toggle: Option<i32>,
}

fn color_arg(v: &Value) -> Result<[f32; 4], String> {
    let a = v.as_array().filter(|a| a.len() == 4).ok_or("Color arg not recorded")?;
    let mut c = [0.0; 4];
    for (o, x) in c.iter_mut().zip(a) {
        *o = rsf_vectors::format::f32_of(x).ok_or("colour component")?;
    }
    Ok(c)
}

#[allow(clippy::too_many_arguments)]
fn call(env: &mut Oracle, m: &str, s: &mut Sign, p: Option<&Player>, admins: bool, args: &Map<String, Value>, st: &mut Base) -> Result<Option<Value>, String> {
    let buffer = &mut st.buffer;
    let player = || p.ok_or_else(|| "no player node".to_string());
    let arg = |k: &str| args.get(k).ok_or_else(|| format!("arg {k}"));
    let text = |k: &str| arg(k).map(|v| v.as_str().map(str::to_owned));
    Ok(match m {
        "CanUpdateSign" => signs::can_update_sign(env, s, player()?, admins).ret(),
        "CanUnlockSign" => signs::can_unlock_sign(env, s, player()?, admins).ret(),
        "CanLockSign" => signs::can_lock_sign(env, s, player()?, admins).ret(),
        "ShouldNetworkOwnerInfo" => signs::should_network_owner_info(env, s).ret(),
        "WriteSyncVar" | "base.WriteSyncVar" => {
            let id = arg("id")?.as_u64().ok_or("arg id")? as u8;
            let write = if m == "WriteSyncVar" { signs::write_sync_var } else { signs::base_write };
            write(env, s, id, &mut Vec::new()).ret()
        }
        "__GetWeaverID" => signs::weaver_id(env, s, arg("propertyName")?.as_str().ok_or("arg propertyName")?).ret(),
        "AutoSaveSyncVars" => signs::auto_save(env, s, buffer).is_some().ret(),
        "AutoLoadSyncVars" => return Err("LoadInfo arg not recorded".into()),
        _ => {
            match m {
                "LogEdit" => {
                    let p = player()?;
                    signs::log_edit(env, s, p.id, p.userid)
                }
                "EnsureInitialized" => signs::ensure_initialized(env, s),
                "ClearContent" => signs::clear_content(env, s),
                "SetTextureCRCs" => {
                    let crcs: Option<Vec<u32>> = args.get("crcs").and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_u64().map(|x| x as u32)).collect());
                    signs::set_texture_crcs(env, s, &crcs.ok_or("arg crcs")?)
                }
                "base.WriteAutoSaveSyncVars" => signs::write_autosave_base(env, s, &mut Vec::new()),
                "ServerInit" if s.frame == Frame::Ornate => signs::ornate_server_init(env, s),
                "ServerInit" if s.class != Class::PhotoFrame => signs::server_init(env, s),
                "PostInitShared" if s.class == Class::Signage => signs::post_init_shared(env, s),
                "set_EaselId" => signs::set_easel_id(env, s, arg("value")?.as_u64().ok_or("arg value")?),
                "set_FrameText" => signs::set_frame_text(env, s, text("value")?),
                "SetFrameText" => signs::ornate_set_frame_text(env, s, text("text")?),
                "set_TextColour" => signs::set_text_colour(env, s, color_arg(arg("value")?)?),
                "SetTextColour" => signs::ornate_set_text_colour(env, s, color_arg(arg("colour")?)?),
                "set_IsShutterOpen" => signs::set_shutter_open(env, s, arg("value")?.as_bool().ok_or("arg value")?),
                "RPC_ToggleShutter" => signs::toggle_shutter(env, s),
                "OnFlagToggled" if s.frame == Frame::Shutter => {
                    signs::shutter_flag_toggled(env, s, arg("state")?.as_bool().ok_or("arg state")?)
                }
                "OnFlagToggled" if s.frame == Frame::Plain => {
                    let mask = st.toggle.ok_or("flagsToToggle not recorded")?;
                    signs::photo_flag_toggled(env, s, mask, arg("state")?.as_bool().ok_or("arg state")?)
                }
                "WriteAutoSaveSyncVars" => signs::write_autosave(env, s, &mut Vec::new()),
                _ => return Err(format!("not ported: {m} on {:?}/{:?}", s.class, s.frame)),
            }
            None
        }
    })
}

fn u64_of(n: &Node, k: &str) -> u64 {
    n.v.get(k).and_then(Value::as_u64).unwrap_or(0)
}

fn build(v: &Vector, class: Class, frame: Frame) -> Result<(Sign, Option<Player>, Base), String> {
    let this = v.this().ok_or("no this node")?;
    let id = v.ent.ok_or("no this id")?;
    let n = |k: &str| this.v.get(k);
    let count = n("TextureCount").and_then(Value::as_u64).unwrap_or(0) as usize;
    let mut s = Sign::new(id, class, count, this.ty == "NeonSign");
    s.frame = frame;
    s.has_toggle = Sign::has_toggle_type(&this.ty);
    s.flags = n("flags").and_then(Value::as_i64).unwrap_or(0) as i32;
    s.owner_id = u64_of(this, "OwnerID");
    s.texture_ids = n("textureIDs").and_then(Value::as_array).map(|a| a.iter().map(|x| x.as_u64().unwrap_or(0) as u32).collect());
    s.edit_history = n("editHistory").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_u64).collect()).unwrap_or_default();
    s.overlay_crc = u64_of(this, "_overlayTextureCrc") as u32;
    s.photo_entity = u64_of(this, "_photoEntity.uid");
    s.easel_id = u64_of(this, "__sync_EaselId");
    s.frame_text = n("__sync_FrameText").and_then(Value::as_str).map(str::to_owned);
    for (c, k) in s.text_colour.iter_mut().zip(COLOUR) {
        *c = n(k).and_then(rsf_vectors::format::f32_of).unwrap_or(0.0);
    }
    s.shutter_open = n("__sync_IsShutterOpen").and_then(Value::as_bool).unwrap_or(false);
    s.required_held = n("RequiredHeldEntity.itemid").and_then(Value::as_i64).map(|x| x as i32);
    let parent = u64_of(this, "parentEntity.uid");
    if parent != 0 && v.pre.node(parent).is_none_or(|p| p.ty == "RentableShop") {
        return Err("rentable shop parent: ShopOwnerId not recorded".into());
    }
    let base = Base {
        queue: u64_of(this, QUEUE) as u32,
        buffer: n(BUFFER).and_then(Value::as_array).map(|a| a.iter().map(|x| x.as_u64().unwrap_or(0) as u8).collect()).unwrap_or_default(),
        inv: this.inv.clone(),
        warmed: false,
        toggle: n("flagsToToggle").and_then(signs::flags_value),
    };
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
    Ok((s, player, base))
}

fn observe(s: &Sign, b: &Base, ret: Option<Value>, calls: Vec<rsf_vectors::Call>) -> Observed {
    let mut m = Map::new();
    m.insert("flags".into(), Value::from(s.flags));
    m.insert("OwnerID".into(), Value::from(s.owner_id));
    m.insert("editHistory".into(), Value::from(s.edit_history.clone()));
    m.insert(QUEUE.into(), Value::from(b.queue));
    if s.class != Class::CarvablePumpkin {
        m.insert("__sync_EaselId".into(), Value::from(s.easel_id));
        if !b.buffer.is_empty() {
            m.insert(BUFFER.into(), Value::from(b.buffer.clone()));
        }
    }
    match s.frame {
        Frame::Ornate => {
            m.insert("__sync_FrameText".into(), s.frame_text.clone().map_or(Value::Null, Value::from));
            for (c, k) in s.text_colour.iter().zip(COLOUR) {
                m.insert(k.into(), rsf_vectors::format::f32_val(*c));
            }
        }
        Frame::Shutter => {
            m.insert("__sync_IsShutterOpen".into(), Value::from(s.shutter_open));
        }
        Frame::Plain => {}
    }
    if s.class.has_slots() {
        m.insert("textureIDs".into(), s.texture_ids.clone().map_or(Value::Null, Value::from));
    } else {
        m.insert("_overlayTextureCrc".into(), Value::from(s.overlay_crc));
        m.insert("_photoEntity.uid".into(), Value::from(s.photo_entity));
    }
    let mut o = Observed { ret, calls, ..Default::default() };
    o.nodes.insert(s.id, m);
    if let Some(mut inv) = b.inv.clone() {
        const SEND: &str = "SendPackedSyncVarQueue";
        if b.warmed && !inv.iter().any(|x| x == SEND) {
            inv.push(SEND.into());
            inv.sort();
        }
        o.inv.insert(s.id, inv);
    }
    o
}
