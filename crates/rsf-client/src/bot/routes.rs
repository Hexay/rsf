//! Setup routes: what puts an entity of an RPC's class within a bot's reach — an item whose held
//! entity is of it (give it, wield it), or a prefab of it to `entity.spawn` beside the bot (an
//! item's deployed prefab before any other). From truth `items.json` and the prefab chains.

use std::collections::{HashMap, HashSet};

use serde::Deserialize;

use super::truth::{Prefab, Truth};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setup {
    Hold { itemid: i32 },
    Spawn { prefab: u32 },
}

#[derive(Deserialize)]
struct RawItem {
    itemid: i32,
    shortname: String,
    #[serde(default)]
    hidden: bool,
    #[serde(default)]
    components: Vec<RawComponent>,
}

#[derive(Deserialize)]
struct RawComponent {
    #[serde(rename = "$type", default)]
    ty: String,
    #[serde(rename = "entityPrefab", default)]
    entity_prefab: Option<String>,
}

/// Prefab paths never spawned: things that hurt the bots (NPCs, traps, explosives, fire, turrets
/// with weapons), world machinery bound to a monument or a track, and server systems.
const SPAWN_DENY: &[&str] = &[
    "/npc/", "explosive", "grenade", "rocket", "landmine", "beartrap", "guntrap", "flameturret",
    "fireball", "/fire/", "oilfire", "/fx/", "/effects/", "/system/", "/modding/", "patrol",
    "cargo", "ch47", "bradley", "/monument", "static", "/structures/", "/scenes/", "/missions/",
    "/gamemodes/", "corpse", "/autospawn/", "debris", "/trains/", "sedanrail", "tugboat",
    "deepsea", "nexus", "apartment", "rentable", "satellite", "/radtown/", "/events/",
    "excavator", "/building core/", "/test", "/dev/", "player.prefab", "scientist", "zombie",
    "murderer", "beeswarm", "beehive",
];
/// Except: an unpowered turret only stands there.
const SPAWN_ALLOW: &[&str] = &["autoturret_deployed"];
/// Never spawned whatever the path: players and AI.
const CLASS_DENY: &[&str] = &["BasePlayer", "BaseNpc", "BaseNPC2", "BaseAIBrain"];
/// Items never given: they explode, burn or call in the sky.
const ITEM_DENY: &[&str] = &[
    "explosive", "grenade", "c4", "satchel", "molotov", "beancan", "rocket.", "signal", "bomb",
    "flamethrower", "torch.torch",
];
const MAX_ROUTES: usize = 4;

/// Base prefabs (`_bikebase`), icon renders and test rigs are not things a player meets.
fn spawnable(p: &Prefab) -> bool {
    let stem = p.short.to_ascii_lowercase();
    let odd = stem.starts_with('_') || stem.contains("iconrender") || stem.contains("test");
    let path_ok = SPAWN_ALLOW.iter().any(|a| p.path.contains(a)) || !SPAWN_DENY.iter().any(|d| p.path.contains(d));
    path_ok && !odd && !p.chain.iter().any(|c| CLASS_DENY.contains(&c.as_str()))
}

/// How far up the prefab's chain `class` sits (0 = its own type): lower is a closer fit.
fn depth(truth: &Truth, prefab: u32, class: &str) -> Option<usize> {
    truth.chain(prefab).iter().position(|c| c == class)
}

/// Routes per class in `classes`, the closest fits first, at most [`MAX_ROUTES`] of each kind.
pub fn build(truth: &Truth, items_json: Option<&str>, classes: &HashSet<String>) -> HashMap<String, Vec<Setup>> {
    let items: Vec<RawItem> = items_json.and_then(|j| serde_json::from_str(j).ok()).unwrap_or_default();
    let by_path: HashMap<&str, u32> = truth.prefabs.iter().map(|(id, p)| (p.path.as_str(), *id)).collect();
    // `entity.spawn <stem>` takes an exact file name only when no other prefab has it.
    let mut stems: HashMap<String, u32> = HashMap::new();
    for p in truth.prefabs.values() {
        *stems.entry(p.short.to_ascii_lowercase()).or_default() += 1;
    }
    let unique = |id: u32| truth.prefabs.get(&id).is_some_and(|p| stems.get(&p.short.to_ascii_lowercase()) == Some(&1));
    let (mut held, mut deployed) = (Vec::new(), Vec::new());
    for it in items.iter().filter(|i| !i.hidden && !ITEM_DENY.iter().any(|d| i.shortname.contains(d))) {
        for c in &it.components {
            let Some(&prefab) = c.entity_prefab.as_deref().and_then(|p| by_path.get(p.to_ascii_lowercase().as_str())) else {
                continue;
            };
            match c.ty.as_str() {
                "ItemModEntity" => held.push((it.itemid, prefab)),
                "ItemModDeployable" if unique(prefab) && spawnable(&truth.prefabs[&prefab]) => deployed.push(prefab),
                _ => {}
            }
        }
    }
    let mut others: Vec<u32> = truth.prefabs.iter().filter(|(id, p)| unique(**id) && spawnable(p)).map(|(id, _)| *id).collect();
    others.sort_unstable();
    let mut out = HashMap::new();
    for class in classes {
        let fit = |prefab: u32| depth(truth, prefab, class);
        let mut hold: Vec<(usize, i32)> = held.iter().filter_map(|(i, p)| Some((fit(*p)?, *i))).collect();
        hold.sort_unstable();
        hold.dedup_by_key(|h| h.1);
        let mut spawn: Vec<(usize, u32)> = deployed.iter().filter_map(|p| Some((fit(*p)?, *p))).collect();
        if spawn.is_empty() {
            spawn = others.iter().filter_map(|p| Some((fit(*p)?, *p))).collect();
        }
        spawn.sort_unstable();
        spawn.dedup_by_key(|s| s.1);
        // A held class is reached through its item.
        let routes: Vec<Setup> = if !hold.is_empty() {
            hold.into_iter().take(MAX_ROUTES).map(|(_, itemid)| Setup::Hold { itemid }).collect()
        } else {
            spawn.into_iter().take(MAX_ROUTES).map(|(_, prefab)| Setup::Spawn { prefab }).collect()
        };
        if !routes.is_empty() {
            out.insert(class.clone(), routes);
        }
    }
    out
}
