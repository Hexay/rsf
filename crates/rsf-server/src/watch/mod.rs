//! Per-frame entity and statics trace (`+rsf.watch <spec>` / `RSF_WATCH`): each chosen frame
//! writes the chosen entities' disk `Save` proto, plus registered [`Field`]s and [`Static`]s, to
//! `watch.jsonl` beside `rsf.capture`. The tap writes the same records from vanilla;
//! `replay statediff --watch` diffs them. Spec, record and differ: docs/net/replay/STATEDIFF.md § Watch.
//! Off (no `Watch` resource), a frame costs one resource lookup.

mod combat;
pub mod entity;
mod explosive;
pub mod pinned;
mod player;
pub mod spec;
mod spawnable;
mod weapon;

use std::collections::HashSet;
use std::io::Write;
use std::sync::{Mutex, OnceLock};

use base64::Engine as _;
use bevy_ecs::prelude::{Entity, Resource, World};
use rsf_proto::Message;
use serde_json::{Map, Value, json};

pub use spec::Spec;

use crate::config::ServerConfig;
use crate::entity::save::{SaveInfo, save};
use crate::entity::{NetId, NetIndex, Networkable};
use crate::probe::{V, bits, inventory};
use crate::sim::SimTime;

/// Writes a vanilla-encoded value (a vector's `pre`) into ours.
pub type SetField = fn(&mut World, Entity, &Value) -> Result<(), String>;
pub type SetStatic = fn(&mut World, &Value) -> Result<(), String>;

/// A member path off an entity, named as vanilla's (`FSMComponent.CurrentState.Name`), read from
/// ours; `set` lets the vector harness restore it from a `pre` (`crate::vector`).
pub struct Field {
    pub path: &'static str,
    pub read: fn(&World, Entity) -> Option<V>,
    pub set: Option<SetField>,
}

/// A static path, named as vanilla's (`SpawnHandler.Instance.SpawnGroups.Count`), read from ours.
pub struct Static {
    pub path: &'static str,
    pub read: fn(&World) -> V,
    pub set: Option<SetStatic>,
}

inventory::collect!(Field);
inventory::collect!(Static);

#[derive(Resource)]
pub struct Watch {
    spec: Spec,
    fields: Vec<&'static Field>,
    statics: Vec<&'static Static>,
    prefab_ids: OnceLock<HashSet<u32>>,
    out: Mutex<std::io::BufWriter<std::fs::File>>,
}

/// `rsf.watch`, else `RSF_WATCH`; a bad spec logs and stays off.
pub fn install(world: &mut World, cfg: &ServerConfig) {
    let Some(text) = cfg.watch.clone().or_else(|| std::env::var("RSF_WATCH").ok()).filter(|s| !s.trim().is_empty()) else { return };
    let spec = match Spec::parse(&text) {
        Ok(s) => s,
        Err(e) => return tracing::error!("watch off: {e}"),
    };
    let path = crate::probe::out_path(cfg).with_file_name("watch.jsonl");
    let file = match std::fs::File::create(&path) {
        Ok(f) => f,
        Err(e) => return tracing::error!("watch off: {}: {e}", path.display()),
    };
    let fields: Vec<&Field> = inventory::iter::<Field>().filter(|f| spec.fields.iter().any(|p| p == f.path)).collect();
    let statics: Vec<&Static> = inventory::iter::<Static>().filter(|s| spec.statics.iter().any(|p| p == s.path)).collect();
    let unread: Vec<&String> = spec.fields.iter().chain(&spec.statics).filter(|p| !fields.iter().any(|f| f.path == *p) && !statics.iter().any(|s| s.path == *p)).collect();
    tracing::info!("watch: {text:?} → {}; not registered in ours (vanilla only): {unread:?}", path.display());
    let out = Mutex::new(std::io::BufWriter::with_capacity(1 << 16, file));
    world.insert_resource(Watch { spec, fields, statics, prefab_ids: OnceLock::new(), out });
}

impl Watch {
    fn prefab_ids(&self, world: &World) -> &HashSet<u32> {
        self.prefab_ids.get_or_init(|| {
            let Some(p) = world.get_resource::<crate::truth::prefabs::Prefabs>() else { return HashSet::new() };
            p.iter().filter(|i| self.spec.prefab(&i.path)).map(|i| i.id).collect()
        })
    }

    /// The chosen entities alive now, by net id.
    fn chosen(&self, world: &World) -> Vec<(u64, Entity)> {
        let Some(index) = world.get_resource::<NetIndex>() else { return Vec::new() };
        let s = &self.spec;
        let mut out: Vec<(u64, Entity)> = s.ids.iter().filter_map(|&id| index.0.get(&NetId(id)).map(|&e| (id, e))).collect();
        if !s.prefabs.is_empty() || s.players {
            let ids = self.prefab_ids(world);
            out.extend(index.0.iter().filter(|(_, e)| {
                world.get::<Networkable>(**e).is_some_and(|n| ids.contains(&n.prefab_id))
                    || (s.players && world.get::<crate::entity::player::Player>(**e).is_some())
            }).map(|(id, &e)| (id.0, e)));
        }
        out.sort_unstable_by_key(|r| r.0);
        out.dedup_by_key(|r| r.0);
        out
    }
}

/// Frame end: the records of this frame when the spec selects it.
pub fn frame(world: &World) {
    let Some(w) = world.get_resource::<Watch>() else { return };
    let clock = world.resource::<SimTime>();
    // records carry vanilla's Time.time, so `statediff --watch` pairs a replay's frames exactly
    let (f, tt) = (clock.frame, crate::clocks::vanilla::time(world) as f32);
    if !w.spec.due(f, tt) {
        return;
    }
    let info = SaveInfo::disk(clock.seconds(), f);
    // vanilla's clock in a replayed window (statediff --watch --by vt); held frames have none
    let window = world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.clocks.frame_origin.is_some());
    let vt = window.then(|| crate::clocks::frames::vanilla_now(world)).flatten();
    let stamp = |mut r: Value| {
        if let Some(v) = vt {
            r["vt"] = bits(v as f32).into();
        }
        r
    };
    let mut lines = Vec::new();
    for (id, e) in w.chosen(world) {
        let Some(rec) = save(world, e, info) else { continue };
        let bytes = rec.to_bytes().unwrap_or_default();
        let mut r = stamp(json!({"f": f, "tt": bits(tt), "ent": id, "pid": rec.base_networkable.as_deref().map_or(0, |n| n.prefab_id),
            "save": base64::engine::general_purpose::STANDARD.encode(bytes)}));
        if !w.fields.is_empty() {
            let v: Map<String, Value> = w.fields.iter().map(|x| (x.path.to_owned(), (x.read)(world, e).unwrap_or(V::Null).json())).collect();
            r["v"] = Value::Object(v);
        }
        lines.push(r.to_string());
    }
    if !w.statics.is_empty() {
        let v: Map<String, Value> = w.statics.iter().map(|s| (s.path.to_owned(), (s.read)(world).json())).collect();
        lines.push(stamp(json!({"f": f, "tt": bits(tt), "statics": v})).to_string());
    }
    let mut out = w.out.lock().unwrap_or_else(|e| e.into_inner());
    for l in lines {
        _ = writeln!(out, "{l}");
    }
    _ = out.flush();
}
