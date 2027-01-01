//! NPC loadouts (`PlayerInventoryProperties`, spawngroups.json `npcs.*.loadoutSets`) and
//! `GiveToPlayer` into a spawned NPC's inventory: the items, their held entities and contents
//! take net ids in vanilla's order.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use serde_json::Value;

use crate::entity::inventory::PlayerInventory;
use crate::entity::NetIds;
use crate::item::moves::{BELT, MAIN, WEAR};
use crate::truth::ItemDefinitions;

#[derive(Debug, Clone)]
pub struct LoadItem {
    pub shortname: String,
    pub amount: f32,
    pub skin: u64,
    pub blueprint: bool,
}

/// One `PlayerInventoryProperties`: per container (main, belt, wear) whether it is stripped
/// first and what it gives.
#[derive(Debug, Clone, Default)]
pub struct Loadout {
    /// `niceName`.
    pub name: std::sync::Arc<str>,
    pub give_base: Option<Box<Loadout>>,
    pub strip: [bool; 3],
    pub items: [Vec<LoadItem>; 3],
    /// `DeathIconPrefab`, in scriptables.json only.
    pub death_icon: Option<u32>,
}

/// An NPC prefab a group spawns: its loadouts and whether its spawn needs the navmesh.
#[derive(Debug, Clone, Default)]
pub struct NpcDef {
    pub loadouts: Vec<Loadout>,
    pub navmesh: bool,
    /// Gen2: a `BlackboardComponent` (InitShared's draw).
    pub blackboard: bool,
    /// Gen2: `NpcShootingComponent.weaponItemDefinition`.
    pub weapon: Option<String>,
}

/// spawngroups.json `npcs`: every NPCPlayer prefab's [`NpcDef`] by prefab id.
#[derive(Resource, Debug, Default)]
pub struct NpcDefs(pub HashMap<u32, NpcDef>);

impl NpcDefs {
    pub fn parse(json: &Value, pool: &crate::truth::StringPool) -> Self {
        let npcs = json.get("npcs").and_then(Value::as_object).into_iter().flatten();
        Self(npcs.map(|(path, v)| (pool.get(path), parse_npc(v))).collect())
    }
}

fn parse_npc(v: &Value) -> NpcDef {
    let sets = v.get("loadoutSets").and_then(Value::as_array).into_iter().flatten();
    let flag = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
    let weapon = v.get("weapon").and_then(Value::as_str).map(str::to_owned);
    NpcDef { loadouts: sets.map(parse).collect(), navmesh: flag("navmesh"), blackboard: flag("blackboard"), weapon }
}

fn parse(v: &Value) -> Loadout {
    let b = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(true);
    let list = |k: &str| {
        let items = v.get(k).and_then(Value::as_array).into_iter().flatten();
        items
            .filter_map(|i| {
                Some(LoadItem {
                    shortname: i.get("item")?.as_str()?.to_owned(),
                    amount: i.get("amount").and_then(Value::as_f64).unwrap_or(1.0) as f32,
                    skin: i.get("skin").and_then(Value::as_u64).unwrap_or(0),
                    blueprint: i.get("blueprint").and_then(Value::as_bool).unwrap_or(false),
                })
            })
            .collect()
    };
    Loadout {
        name: v.get("name").and_then(Value::as_str).unwrap_or_default().into(),
        give_base: v.get("giveBase").filter(|g| g.is_object()).map(|g| Box::new(parse(g))),
        strip: [b("stripMain"), b("stripBelt"), b("stripWear")],
        items: [list("main"), list("belt"), list("wear")],
        death_icon: None,
    }
}

/// A scriptables.json `PlayerInventoryProperties`. TODO: its `giveBase` (null on the jungle's).
pub fn from_scriptable(o: &serde_json::Map<String, Value>, pool: &crate::truth::StringPool) -> Loadout {
    let strip = |k: &str| o.get(k).and_then(Value::as_bool).unwrap_or(true);
    let item = |i: &Value| {
        Some(LoadItem {
            shortname: i.get("itemDef")?.as_str()?.trim_start_matches("item:").to_owned(),
            amount: i.get("amount")?.as_f64()? as f32,
            skin: i.get("skinOverride")?.as_u64()?,
            blueprint: i.get("blueprint")?.as_bool()?,
        })
    };
    let list = |k: &str| o.get(k).and_then(Value::as_array).into_iter().flatten().filter_map(item).collect();
    Loadout {
        name: o.get("niceName").and_then(Value::as_str).unwrap_or_default().into(),
        give_base: None,
        strip: [strip("StripMain"), strip("StripBelt"), strip("StripWear")],
        items: [list("main"), list("belt"), list("wear")],
        death_icon: o.get("DeathIconPrefab").and_then(Value::as_str).map(|p| pool.get(p)),
    }
}

#[crate::probe::hit]
/// port: PlayerInventoryProperties.GiveToPlayer — `giveBase` first, then belt, main and wear:
/// a non-empty list strips its container first, then each item is created (a blueprint as
/// `blueprintbase`, TODO: its `blueprintTarget`) and given.
pub fn give(world: &mut World, npc: Entity, l: &Loadout) {
    if l.death_icon.is_some()
        && crate::deployable::ctx::is(world, npc, "HumanNPC")
        && let Some(mut n) = world.get_mut::<crate::npc::Npc>(npc)
    {
        n.death_icon = l.death_icon;
    }
    if let Some(base) = &l.give_base {
        give(world, npc, base);
    }
    for c in [BELT, MAIN, WEAR] {
        if l.items[c].is_empty() {
            continue;
        }
        if l.strip[c] {
            strip(world, npc, c);
        }
        for it in &l.items[c] {
            give_item(world, npc, c, it);
        }
    }
}

/// The net ids one NPC of `prefab` takes in its spawn: its own, its three containers', its loadout's. `None`: its
/// loadouts differ in that, or it has none.
pub fn spawn_ids(world: &World, prefab: u32) -> Option<u64> {
    let defs = world.resource::<ItemDefinitions>();
    let mut counts = world.get_resource::<NpcDefs>()?.0.get(&prefab)?.loadouts.iter().map(|l| given_ids(defs, l));
    let n = counts.next()??;
    counts.all(|c| c == Some(n)).then_some(4 + n)
}

/// The net ids [`give`] takes; `None` with an item the definitions lack.
pub(super) fn given_ids(defs: &ItemDefinitions, l: &Loadout) -> Option<u64> {
    let base = l.give_base.as_deref().map_or(Some(0), |b| given_ids(defs, b))?;
    l.items.iter().flatten().try_fold(base, |n, i| Some(n + crate::item_create::given_ids(defs.by_name(item_name(i))?)))
}

fn item_name(it: &LoadItem) -> &str {
    if it.blueprint { "blueprintbase" } else { &it.shortname }
}

/// ItemContainer.Clear: each item removed, its held entity killed.
fn strip(world: &mut World, npc: Entity, c: usize) {
    let Some(mut inv) = world.get_mut::<PlayerInventory>(npc) else { return };
    let gone: Vec<u64> = inv.containers.0[c].items.drain(..).map(|i| i.held_entity).collect();
    if c == WEAR && !gone.is_empty() {
        crate::entity::player_inv_events::on_clothing_changed(world, npc);
    }
    for h in gone.into_iter().filter(|&h| h != 0) {
        if let Some(&e) = world.resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(h)) {
            crate::entity::kill::kill(world, e);
        }
    }
}

fn give_item(world: &mut World, npc: Entity, c: usize, it: &LoadItem) {
    let short = item_name(it);
    let amount = if it.blueprint { 1 } else { crate::math::cast::f32_i32(it.amount) };
    let Some(itemid) = world.resource::<ItemDefinitions>().by_name(short).map(|d| d.itemid) else {
        return tracing::warn!("loadout: no item {short}");
    };
    let Some(mut item) = crate::item_create::create(world, itemid, amount) else { return };
    item.skin = it.skin;
    let uid = item.uid;
    let given = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        world.get_mut::<PlayerInventory>(npc).is_some_and(|mut inv| inv.containers.give(&defs, item, Some(c)).is_ok())
    });
    if given {
        // Item.SetParent: the container's onItemAddedRemoved (Insert), then OnParentChanged
        added(world, npc, uid, itemid);
        // a playerOnlyEntity item (MedicalTool) creates its held entity here
        crate::entity::held_parent::on_given_to_player(world, npc, uid);
    }
}

/// The `onItemAddedRemoved` of the container item `uid` landed in: OnClothingChanged for
/// `containerWear` (its backpack slot re-times the holster update), else OnItemAddedOrRemoved.
fn added(world: &mut World, npc: Entity, uid: u64, itemid: i32) {
    let Some(inv) = world.get::<PlayerInventory>(npc) else { return };
    let worn = inv.containers.0[WEAR].items.iter().find(|i| i.uid == uid).map(|i| i.position);
    let Some(slot) = worn else {
        crate::entity::holster::on_added_removed_before_watch(world, npc, itemid);
        return crate::entity::sash::on_loadout_item(world, npc, itemid);
    };
    crate::entity::player_inv_events::on_clothing_changed(world, npc);
    if slot == crate::item::container::BACKPACK_SLOT {
        crate::entity::holster::queue_update(world, npc);
    }
}

#[crate::probe::hit]
/// port: NPCShopKeeper.ServerInit of a restored shopkeeper (mission providers, vendors): its
/// containers' uids and `EquipLoadout`'s kit, then `PlayerInventory.Load` — the saved inventory
/// replaces the kit, `ItemModEntity.OnRemove` killing its held entities.
pub fn restored_kit(world: &mut World, npc: Entity, prefab: u32) {
    let Some(sets) = world.get_resource::<NpcDefs>().and_then(|d| d.0.get(&prefab)).map(|n| n.loadouts.clone()) else { return };
    let saved = world.entity_mut(npc).take::<PlayerInventory>();
    server_init(world, npc);
    if !sets.is_empty() {
        let pick = crate::rand::range_int(world, "NPCPlayer.EquipLoadout", 0, sets.len() as i32) as usize;
        crate::rand::end_call(world, "NPCPlayer.EquipLoadout");
        give(world, npc, &sets[pick]);
    }
    // the wear's DeferredServerUpdate (delay 0) ran within boot, with no one to send to
    crate::entity::invoke_lockstep::cancel(world, npc, crate::entity::invoke::Invoke::DeferredServerUpdate);
    let kit = world.entity_mut(npc).take::<PlayerInventory>();
    if let Some(s) = saved {
        world.entity_mut(npc).insert(s);
    }
    let held = kit.into_iter().flat_map(|k| k.containers.0.into_iter()).flat_map(|c| c.items).map(|i| i.held_entity);
    for h in held.filter(|&h| h != 0).collect::<Vec<_>>() {
        if let Some(&e) = world.resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(h)) {
            crate::entity::kill::kill(world, e);
        }
    }
}

#[crate::probe::hit]
/// port: PlayerInventory.ServerInit for a spawned NPC: its three containers' uids.
pub fn server_init(world: &mut World, npc: Entity) {
    let inv = PlayerInventory::server_init(&mut world.resource_mut::<NetIds>());
    world.entity_mut(npc).insert(inv);
}
