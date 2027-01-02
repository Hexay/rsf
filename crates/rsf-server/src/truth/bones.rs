//! `bones.json` (tools/truth BoneDump.cs): entity prefabs' `Model` bones in prefab-root space, for
//! `BaseEntity.SetParent` onto a bone. Rest poses: the server animates no skeleton here.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::thread::JoinHandle;

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3, v3};
use serde_json::Value;

/// A transform's pose in its prefab root's space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub pos: Vec3,
    pub rot: Quat,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModelBones {
    /// The `Model`'s own transform: `BoneDictionary.FindBone`'s fallback.
    pub model: Pose,
    /// `StringPool` id → (the id `SetParent` keeps, pose): `ReparentToTargetBone` already applied.
    pub by_id: HashMap<u32, (u32, Pose)>,
    /// Transform name → its Prevent_Building BoxCollider.
    pub prevent_boxes: HashMap<String, PreventBox>,
}

/// A BoxCollider: its transform's pose, `center` and `size`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PreventBox {
    pub pose: Pose,
    pub center: Vec3,
    pub size: Vec3,
}

fn prevent_box(bone: &Value) -> Option<(String, PreventBox)> {
    let layer = rsf_physics::layers::layer::PREVENT_BUILDING;
    let boxed = |c: &&Value| c["type"] == "BoxCollider" && c["layer"].as_u64() == Some(u64::from(layer));
    let c = bone.get("colliders")?.as_array()?.iter().find(boxed)?;
    let v = |k: &str| {
        let f = |i: usize| c[k][i].as_f64().map(|x| x as f32);
        Some(v3(f(0)?, f(1)?, f(2)?))
    };
    Some((bone.get("name")?.as_str()?.to_owned(), PreventBox { pose: pose(bone)?, center: v("center")?, size: v("size")? }))
}

/// Prefab id → its model's bones; empty without bones.json.
#[derive(Resource, Debug, Default)]
pub struct Bones(pub HashMap<u32, ModelBones>);

impl ModelBones {
    /// port: Model.FindBone(string) — of `StringPool.Get(id)`, + SetParent's `ReparentToTargetBone` redirect.
    #[crate::probe::hit]
    pub fn find(&self, id: u32) -> (u32, Pose) {
        self.by_id.get(&id).copied().unwrap_or((id, self.model))
    }
}

fn pose(v: &Value) -> Option<Pose> {
    let f = |o: &Value, k: &str| o.get(k).and_then(Value::as_f64).map(|x| x as f32);
    let (p, r) = (v.get("position")?, v.get("rotation")?);
    Some(Pose {
        pos: v3(f(p, "x")?, f(p, "y")?, f(p, "z")?),
        rot: Quat { x: f(r, "x")?, y: f(r, "y")?, z: f(r, "z")?, w: f(r, "w")? },
    })
}

pub fn parse(v: &Value) -> Bones {
    let mut out = HashMap::new();
    for rec in v.as_array().into_iter().flatten() {
        let (Some(id), Some(model)) = (rec.get("prefabID").and_then(Value::as_u64), rec.get("model").and_then(pose)) else { continue };
        let mut by_id = HashMap::new();
        for b in rec.get("bones").and_then(Value::as_array).into_iter().flatten() {
            let (Some(hash), Some(at)) = (b.get("hash").and_then(Value::as_u64), pose(b)) else { continue };
            let target = b.get("targetHash").and_then(Value::as_u64).filter(|&t| t != 0).zip(b.get("targetPose").and_then(pose));
            let found = target.map_or((hash as u32, at), |(t, p)| (t as u32, p));
            // BoneDictionary keeps a name's first transform.
            by_id.entry(hash as u32).or_insert(found);
        }
        let prevent_boxes = rec.get("bones").and_then(Value::as_array).into_iter().flatten().filter_map(prevent_box).collect();
        out.insert(id as u32, ModelBones { model, by_id, prevent_boxes });
    }
    Bones(out)
}

/// One model transform as dumped (no redirect): its rest pose in root space, its local pose and
/// transform parent (bones.json dumps before them have neither).
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub root: Pose,
    pub local: Option<Pose>,
    pub scale: Vec3,
    pub parent: Option<String>,
}

/// A model's [`Node`]s by transform name (a name's first).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tree(pub HashMap<String, Node>);

/// Prefab id → its [`Tree`].
#[derive(Resource, Debug, Default)]
pub struct BoneTree(pub HashMap<u32, Tree>);

pub fn parse_tree(v: &Value) -> BoneTree {
    let mut out = HashMap::new();
    for rec in v.as_array().into_iter().flatten() {
        let Some(id) = rec.get("prefabID").and_then(Value::as_u64) else { continue };
        let mut t = HashMap::new();
        for b in rec.get("bones").and_then(Value::as_array).into_iter().flatten() {
            let (Some(name), Some(root)) = (b.get("name").and_then(Value::as_str), pose(b)) else { continue };
            let local = b.get("local").and_then(pose);
            let f = |k: &str| b.get("local")?.get("scale")?.get(k)?.as_f64().map(|x| x as f32);
            let scale = f("x").zip(f("y")).zip(f("z")).map_or(Vec3::ONE, |((x, y), z)| v3(x, y, z));
            let parent = b.get("parent").and_then(Value::as_str).map(str::to_owned);
            t.entry(name.to_owned()).or_insert(Node { root, local, scale, parent });
        }
        out.insert(id as u32, Tree(t));
    }
    BoneTree(out)
}

/// [`get`]'s [`BoneTree`].
pub fn tree(world: &mut World) -> &BoneTree {
    get(world);
    world.get_resource_or_init::<BoneTree>().into_inner()
}

type Read = Result<(Bones, BoneTree), String>;

/// A [`read_ahead`] no world has taken yet.
static AHEAD: Mutex<Option<(PathBuf, JoinHandle<Read>)>> = Mutex::new(None);

/// Starts reading `truth`'s bones on a thread for the first [`get`] of a world on it.
pub fn read_ahead(truth: &Path) {
    let path = truth.join("bones.json");
    let from = path.clone();
    *AHEAD.lock().unwrap_or_else(|e| e.into_inner()) = Some((path, std::thread::spawn(move || read(&from))));
}

fn read(path: &Path) -> Read {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let v = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    Ok((parse(&v), parse_tree(&v)))
}

/// `<rsf.truth>/bones.json`, read once on first use (absent: no bones, a bone is the root).
pub fn get(world: &mut World) -> &Bones {
    if world.get_resource::<Bones>().is_none() {
        let path = world.resource::<crate::config::ServerConfig>().truth.join("bones.json");
        let ahead = AHEAD.lock().unwrap_or_else(|e| e.into_inner()).take_if(|(p, _)| *p == path);
        let (bones, tree) = match ahead.map_or_else(|| read(&path), |(_, r)| crate::runtime::joined(r.join())) {
            Ok(read) => read,
            Err(e) => {
                tracing::warn!("bones: {}: {e} — SetParent onto a bone uses the parent's root", path.display());
                (Bones::default(), BoneTree::default())
            }
        };
        world.insert_resource(bones);
        world.insert_resource(tree);
    }
    world.resource::<Bones>()
}
