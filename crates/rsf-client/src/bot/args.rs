//! Typed argument generators: each `msg.read.*` of a surface entry gets a plausible value from
//! the state model — item uids from our inventory, container uids, nearby entity ids, positions
//! near the target, codes, small counts — encoded the way `NetWrite` lays them out.

use rsf_net::Vector3;
use rsf_proto::Message;
use rsf_proto::generated::protobuf::PlayerAttack;
use serde_json::{Value, json};

use super::rng::Rng;
use super::surface::RpcEntry;
use super::view::{Near, View};
use crate::attack::{MeleeHit, player_attack};
use crate::movement::EYE_HEIGHT;

/// `ItemCmd` verbs (ItemMod `RunCommand` names).
const ITEM_COMMANDS: [&str; 6] = ["drop", "consume", "unwrap", "study", "upgrade_item", "light"];

/// Marks an integer read before a dynamic (repeated) one: a count, sent as 1 so the handler does
/// not read past the packet (`Server_RequestLootCountdowns` kicked with "RPC Error").
const COUNT_PREFIX: &str = " #count";

/// What one generator call may draw on.
pub struct Ctx<'a> {
    pub view: &'a View,
    /// The RPC's target entity.
    pub target: Option<&'a Near>,
    /// The entity a hit/placement aims at (the target, or the nearest world entity).
    pub aim: Option<&'a Near>,
    /// The cached pose of `aim`, for local hit coordinates.
    pub aim_pose: Option<&'a crate::world::CachedEntity>,
}

pub struct Encoded {
    pub bytes: Vec<u8>,
    pub json: Vec<Value>,
}

impl Encoded {
    fn new() -> Self {
        Self { bytes: Vec::new(), json: Vec::new() }
    }

    pub fn u64(&mut self, v: u64) {
        self.bytes.extend(v.to_le_bytes());
        self.json.push(json!(v));
    }

    fn string(&mut self, s: &str) {
        self.bytes.extend((s.len() as u32).to_le_bytes());
        self.bytes.extend(s.as_bytes());
        self.json.push(json!(s));
    }

    /// Raw bytes for one argument, logged as `note`.
    pub fn raw(&mut self, b: &[u8], note: Value) {
        self.bytes.extend(b);
        self.json.push(note);
    }

    fn vector3(&mut self, v: &Vector3) {
        for f in [v.x, v.y, v.z] {
            self.bytes.extend(f.to_le_bytes());
        }
        self.json.push(json!([v.x, v.y, v.z]));
    }
}

fn eye(v: &View) -> Vector3 {
    Vector3 { y: v.pos.y + EYE_HEIGHT, ..v.pos.clone() }
}

/// An item uid: a loot item when a panel is open (half the time), else one of ours.
fn item_uid(cx: &Ctx, rng: &mut Rng) -> u64 {
    if !cx.view.loot_items.is_empty() && rng.chance(0.5) {
        return rng.pick(&cx.view.loot_items).map_or(0, |i| i.0);
    }
    rng.pick(&cx.view.items).map_or(0, |i| i.uid)
}

fn container_uid(cx: &Ctx, rng: &mut Rng) -> u64 {
    let mut all = vec![cx.view.main_uid, cx.view.belt_uid];
    all.extend(&cx.view.loot_containers);
    all.retain(|c| *c != 0);
    *rng.pick(&all).unwrap_or(&0)
}

fn entity_id(cx: &Ctx, rng: &mut Rng) -> u64 {
    match (cx.target, rng.chance(0.7)) {
        (Some(t), true) => t.id,
        _ => rng.pick(&cx.view.near[..cx.view.near.len().min(8)]).map_or(0, |n| n.id),
    }
}

fn near_pos(cx: &Ctx, rng: &mut Rng) -> Vector3 {
    let base = cx.target.map_or_else(|| cx.view.pos.clone(), |t| t.pos.clone());
    Vector3 {
        x: base.x + rng.range_f32(-1.0, 1.0),
        y: base.y + rng.range_f32(0.0, 1.0),
        z: base.z + rng.range_f32(-1.0, 1.0),
    }
}

/// One `msg.read.<read>`, its value steered by `name`; false when it cannot be built.
fn one(e: &mut Encoded, read: &str, name: &str, cx: &Ctx, rng: &mut Rng) -> bool {
    let (read, name) = (read.to_ascii_lowercase(), name.to_ascii_lowercase());
    let amount = name.contains("amount") || name.contains("count");
    let prefix = name.ends_with(COUNT_PREFIX);
    match read.as_str() {
        "bool" | "bit" => {
            let b = rng.chance(0.5);
            e.bytes.push(u8::from(b));
            e.json.push(json!(b));
        }
        "int8" | "uint8" | "byte" | "sbyte" => {
            let v = if prefix { 1 } else { rng.below(6) as u8 };
            e.bytes.push(v);
            e.json.push(json!(v));
        }
        "int16" | "uint16" => {
            let v = if prefix { 1 } else { rng.below(6) as u16 };
            e.bytes.extend(v.to_le_bytes());
            e.json.push(json!(v));
        }
        "int32" | "uint32" | "int" | "uint" => {
            let v = if prefix { 1 } else if amount { 1 + rng.below(3) as u32 } else { rng.below(6) as u32 };
            e.bytes.extend(v.to_le_bytes());
            e.json.push(json!(v));
        }
        "float" | "single" => {
            let v = rng.f32();
            e.bytes.extend(v.to_le_bytes());
            e.json.push(json!(v));
        }
        "double" => {
            let v = f64::from(rng.f32());
            e.bytes.extend(v.to_le_bytes());
            e.json.push(json!(v));
        }
        "string" | "stringraw" | "stringmultiline" => {
            let s = if name.contains("code") || name.contains("pass") {
                "1234"
            } else if name.contains("cmd") || name.contains("command") {
                rng.pick(&ITEM_COMMANDS).copied().unwrap_or("drop")
            } else {
                "rsfbot"
            };
            e.string(s);
        }
        "vector3" => e.vector3(&near_pos(cx, rng)),
        "ray" => {
            let from = eye(cx.view);
            let at = near_pos(cx, rng);
            let d = Vector3 { x: at.x - from.x, y: at.y - from.y, z: at.z - from.z };
            e.vector3(&from);
            e.vector3(&d);
        }
        "color" => {
            for f in [rng.f32(), rng.f32(), rng.f32(), 1.0] {
                e.bytes.extend(f.to_le_bytes());
            }
            e.json.push(json!("color"));
        }
        "color32" => {
            e.bytes.extend([rng.below(256) as u8, rng.below(256) as u8, rng.below(256) as u8, 255]);
            e.json.push(json!("color32"));
        }
        "itemcontainerid" => e.u64(container_uid(cx, rng)),
        "itemid" => e.u64(item_uid(cx, rng)),
        "entityid" | "networkableid" => e.u64(entity_id(cx, rng)),
        "uint64" | "int64" | "ulong" | "long" => {
            let v = if name.contains("container") {
                container_uid(cx, rng)
            } else if name.contains("item") {
                item_uid(cx, rng)
            } else {
                entity_id(cx, rng)
            };
            e.u64(v);
        }
        // Gotcha: a 0 length reads back as null, and handlers take `.Length` of it (TakePhoto).
        r if r.contains("byteswithsize") => {
            e.bytes.extend(4u32.to_le_bytes());
            e.bytes.extend([0u8; 4]);
            e.json.push(json!("bytes[4]"));
        }
        // An empty message: a 0 key ends `Deserialize(stream)` when more arguments follow.
        "proto" => {
            e.bytes.push(0);
            e.json.push(json!({}));
        }
        // `"?"` (a helper the surface walker did not enter) or a type we cannot build.
        _ => return false,
    }
    true
}

/// A `PlayerAttack` at `aim` from our eyes, 0.3 m short of its centre.
pub fn melee_hit(cx: &Ctx) -> Option<MeleeHit> {
    let aim = cx.aim?;
    let from = eye(cx.view);
    let at = Vector3 { y: aim.pos.y + 1.0, ..aim.pos.clone() };
    let (dx, dy, dz) = (at.x - from.x, at.y - from.y, at.z - from.z);
    let l = (dx * dx + dy * dy + dz * dz).sqrt().max(1e-3);
    let reach = (l - 0.3).max(0.1);
    let d = Vector3 { x: dx / l, y: dy / l, z: dz / l };
    Some(MeleeHit {
        target: aim.id,
        start: from.clone(),
        end: Vector3 { x: from.x + d.x * reach, y: from.y + d.y * reach, z: from.z + d.z * reach },
        normal: Vector3 { x: -d.x, y: -d.y, z: -d.z },
        material: 0,
    })
}

/// `StringPool.Get("spine2")`: a player hit needs a valid bone (MeleeHack "Bone is invalid").
const SPINE2: u32 = 1_547_307_668;

/// The `PlayerAttack` for a swing at `aim`, with a bone when it is a player.
pub fn melee_attack(cx: &Ctx) -> Option<PlayerAttack> {
    let hit = melee_hit(cx)?;
    let mut pa = player_attack(&hit, cx.aim_pose);
    if cx.aim.is_some_and(|a| a.player.is_some())
        && let Some(a) = pa.attack.as_mut()
    {
        a.hit_bone = SPINE2;
    }
    Some(pa)
}

/// The entry's arguments; `None` when one cannot be generated (an unknown proto).
pub fn generate(entry: &RpcEntry, cx: &Ctx, rng: &mut Rng) -> Option<Encoded> {
    if entry.proto.as_deref().is_some_and(super::surface::is_melee) {
        let mut e = Encoded::new();
        e.bytes = melee_attack(cx)?.to_bytes().ok()?;
        e.json.push(json!({"PlayerAttack": {"hit": cx.aim?.id}}));
        return Some(e);
    }
    generate_with(entry, cx, rng, |_, _, _| false)
}

/// The entry's plain arguments, each offered to `edge` first: it may write its own value for
/// the read (and return true) instead.
pub fn generate_with(
    entry: &RpcEntry,
    cx: &Ctx,
    rng: &mut Rng,
    mut edge: impl FnMut(&mut Encoded, &str, &mut Rng) -> bool,
) -> Option<Encoded> {
    let mut e = Encoded::new();
    for (i, a) in entry.args.iter().enumerate() {
        if edge(&mut e, &a.read, rng) {
            continue;
        }
        // The surface names most args "?": the method name carries the hint (UnlockWithCode).
        let mut hint = format!("{} {}", entry.name, a.name);
        if entry.args.get(i + 1).is_some_and(|n| n.dynamic) {
            hint += COUNT_PREFIX;
        }
        if !one(&mut e, &a.read, &hint, cx, rng) {
            return None;
        }
    }
    Some(e)
}
