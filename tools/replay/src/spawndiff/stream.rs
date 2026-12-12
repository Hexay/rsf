//! One side's `det-spawns.jsonl` as a net-id stream: every id taken (`uid`), labelled with the
//! entity spawned under it (its prefab) or the non-entity use vanilla names (`what`), in id order;
//! the save's entities (spawned with their id, nothing taken); and the kills.

use std::collections::HashMap;
use std::path::Path;

use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Label {
    Entity(u32),
    /// An item, a container or another non-entity take (ours can't tell which).
    Other,
}

#[derive(Debug, Clone)]
pub struct Take {
    pub id: u64,
    /// Vanilla's frame (ours' minus the offset); -1 = boot.
    pub frame: i64,
    pub label: Label,
    pub what: String,
    pub site: String,
    pub pos: Option<[f32; 3]>,
    /// At the end of the spawn's frame: vanilla's `parent` events of that frame override the spawn's.
    pub parent: u64,
}

/// A `parent` event after its entity's spawn frame.
#[derive(Debug, Clone)]
pub struct Reparent {
    pub frame: i64,
    pub id: u64,
    pub parent: u64,
}

#[derive(Debug, Clone)]
pub struct Kill {
    pub frame: i64,
    pub id: u64,
    pub prefab: u32,
}

#[derive(Debug, Default)]
pub struct Stream {
    pub takes: Vec<Take>,
    /// Save records: id → prefab.
    pub loads: HashMap<u64, u32>,
    pub kills: Vec<Kill>,
    pub reparents: Vec<Reparent>,
    /// The stream has `parent` events at all (vanilla captures before them don't).
    pub parent_events: bool,
    /// Vanilla's short prefab names, by prefab id.
    pub names: HashMap<u32, String>,
}

#[derive(Deserialize)]
struct Line {
    ev: String,
    f: Option<i64>,
    frame: Option<i64>,
    id: u64,
    #[serde(default)]
    prefab: u32,
    #[serde(default)]
    what: String,
    #[serde(default)]
    site: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    parent: u64,
    pos: Option<[f32; 3]>,
    load: Option<bool>,
}

struct Spawn {
    frame: i64,
    prefab: u32,
    pos: Option<[f32; 3]>,
    parent: u64,
    load: Option<bool>,
}

/// `offset` is subtracted from ours' `frame` (vanilla's lines carry `f`); lines past `frames` drop.
pub fn load(path: &Path, offset: i64, frames: i64) -> Result<Stream, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut s = Stream::default();
    let mut uids: Vec<(u64, i64, String, String)> = Vec::new();
    let mut spawns: HashMap<u64, Spawn> = HashMap::new();
    for (n, line) in text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
        let l: Line = serde_json::from_str(line).map_err(|e| format!("{}:{}: {e}", path.display(), n + 1))?;
        let frame = l.f.or(l.frame.map(|f| f - offset)).unwrap_or(-1);
        if frame > frames {
            continue;
        }
        if !l.name.is_empty() {
            s.names.entry(l.prefab).or_insert(l.name);
        }
        match l.ev.as_str() {
            "uid" => uids.push((l.id, frame, l.what, l.site)),
            "spawn" => _ = spawns.entry(l.id).or_insert(Spawn { frame, prefab: l.prefab, pos: l.pos, parent: l.parent, load: l.load }),
            "parent" => {
                s.parent_events = true;
                match spawns.get_mut(&l.id) {
                    Some(sp) if sp.frame == frame => sp.parent = l.parent,
                    _ => s.reparents.push(Reparent { frame, id: l.id, parent: l.parent }),
                }
            }
            "kill" => s.kills.push(Kill { frame, id: l.id, prefab: l.prefab }),
            _ => {}
        }
    }
    // the boot's takes first, then by id (`align_split` cuts there)
    uids.sort_by_key(|u| (u.1 >= 0, u.0));
    for (id, frame, what, site) in uids {
        let sp = spawns.remove(&id);
        let label = sp.as_ref().map_or(Label::Other, |sp| Label::Entity(sp.prefab));
        let (pos, parent) = sp.map_or((None, 0), |sp| (sp.pos, sp.parent));
        s.takes.push(Take { id, frame, label, what, site, pos, parent });
    }
    // what's left spawned with an id nothing took: a save record (vanilla says so outright)
    s.loads = spawns.into_iter().filter(|(_, sp)| sp.load != Some(false)).map(|(id, sp)| (id, sp.prefab)).collect();
    Ok(s)
}
