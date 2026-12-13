//! The vending vectors' item engine: containers rebuilt from a node's `<prefix>.itemList.*` arrays,
//! vanilla's `MoveToContainer` (stack onto the highest-position stack with room, else the first
//! free slot), `SplitItem`, `PlayerInventory.GiveItem`, and the arrays written back. Item
//! definitions (stack size, condition, usable) come from out/truth/26139947/items.json; without it
//! the vectors that need one skip.

use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

use rsf_vectors::Node;
use rsf_vectors::format::{f32_of, f32_val};
use serde_json::{Map, Value};

/// A recorded column: its key and the value per element.
pub type Field<T> = (&'static str, fn(&T) -> Value);

/// An item definition's fields the moves read.
#[derive(Debug, Clone, Copy, Default)]
pub struct Def {
    pub stackable: i32,
    /// `condition.max` when `condition.enabled`.
    pub condition: Option<f32>,
    /// `condition.max` (a new item's condition and max even when disabled).
    pub cond_max: f32,
    pub usable: bool,
    pub volume: i32,
    /// `contents.capacity` of a new item whose container shows its slots (`ShowSlotsOnIcon`);
    /// not `ItemModContainerArmorSlot`'s, which is rolled per item.
    pub icon_slots: Option<i32>,
}

pub fn def(itemid: i32) -> Option<Def> {
    static DB: OnceLock<HashMap<i32, Def>> = OnceLock::new();
    DB.get_or_init(load).get(&itemid).copied()
}

fn load() -> HashMap<i32, Def> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/truth/26139947/items.json");
    let Ok(text) = std::fs::read_to_string(path) else { return HashMap::new() };
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(&text) else { return HashMap::new() };
    let mut out = HashMap::new();
    for i in items {
        let Some(id) = i.get("itemid").and_then(Value::as_i64) else { continue };
        let c = i.get("condition");
        let enabled = c.and_then(|c| c.get("enabled")).and_then(Value::as_bool).unwrap_or(false);
        let max = c.and_then(|c| c.get("max")).and_then(Value::as_f64).unwrap_or(0.0) as f32;
        let mods = || i.get("components").and_then(Value::as_array).into_iter().flatten();
        let ty = |m: &Value, t: &str| m.get("$type").and_then(Value::as_str) == Some(t);
        let has = |t: &str| mods().any(|m| ty(m, t));
        let shows_slots = |m: &&Value| {
            (ty(m, "ItemModContainer") || ty(m, "ItemModBaitContainer"))
                && m.get("containerFlags").and_then(Value::as_str).is_some_and(|f| f.contains("ShowSlotsOnIcon"))
        };
        out.insert(id as i32, Def {
            stackable: i.get("stackable").and_then(Value::as_i64).unwrap_or(1) as i32,
            condition: (enabled && max > 0.0).then_some(max),
            cond_max: max,
            usable: has("ItemModEntity") || has("ItemModConsume"),
            volume: i.get("volume").and_then(Value::as_i64).unwrap_or(0) as i32,
            icon_slots: mods().find(shows_slots).and_then(|m| m.get("capacity")?.as_i64()).map(|c| c as i32).filter(|&c| c > 0),
        });
    }
    out
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub uid: u64,
    pub itemid: i32,
    pub amount: i32,
    pub position: i32,
    pub skin: u64,
    pub bp_target: i32,
    /// `(condition, maxCondition)`
    pub cond: Option<(f32, f32)>,
    /// The recorded pair when `hasCondition` is false (the fields still hold a value).
    pub raw: (f32, f32),
    /// `heldEntity.uid` (0: none or not recorded).
    pub held: u64,
}

impl Item {
    pub fn new(uid: u64, itemid: i32, amount: i32) -> Result<Self, String> {
        let d = def(itemid).ok_or_else(|| format!("item {itemid}: items.json not available"))?;
        Ok(Self { uid, itemid, amount, position: -1, skin: 0, bp_target: 0, cond: d.condition.map(|c| (c, c)), raw: (d.cond_max, d.cond_max), held: 0 })
    }

    pub fn max_stack(&self) -> i32 {
        def(self.itemid).map_or(1, |d| d.stackable)
    }

    fn can_stack(&self, other: &Item) -> bool {
        let full = |i: &Item| i.cond.is_none_or(|(c, _)| Some(c) == def(i.itemid).and_then(|d| d.condition));
        self.max_stack() > 1 && other.max_stack() > 1 && self.itemid == other.itemid && full(self) && full(other)
            && self.skin == other.skin && self.bp_target == other.bp_target
    }
}

/// One container: capacity and `itemList` in list order.
#[derive(Debug, Clone, Default)]
pub struct Bag {
    pub cap: i32,
    pub items: Vec<Item>,
}

/// Every container of the vector's nodes, by (node id, prefix).
#[derive(Debug, Default)]
pub struct Bags {
    pub map: BTreeMap<(u64, &'static str), Bag>,
    next: u64,
}

fn arr<'a>(n: &'a Node, k: &str) -> Option<&'a Vec<Value>> {
    n.v.get(k).and_then(Value::as_array)
}

impl Bags {
    /// `prefix`'s container of node `n` (None: not recorded on this node).
    pub fn read(&mut self, n: &Node, prefix: &'static str, cap: i32) -> Result<bool, String> {
        let id = n.id.ok_or("node id")?;
        let k = |f: &str| format!("{prefix}.itemList.*.{f}");
        let Some(ids) = arr(n, &k("info.itemid")) else { return Ok(false) };
        let get = |f: &str, i: usize| arr(n, &k(f)).and_then(|a| a.get(i)).cloned();
        let mut bag = Bag { cap, items: Vec::new() };
        for (i, v) in ids.iter().enumerate() {
            let itemid = v.as_i64().ok_or("itemid")? as i32;
            let has_cond = get("hasCondition", i).and_then(|v| v.as_bool());
            let pair = (get("condition", i).as_ref().and_then(f32_of), get("maxCondition", i).as_ref().and_then(f32_of));
            let raw = (pair.0.unwrap_or(0.0), pair.1.unwrap_or(0.0));
            let cond = match has_cond {
                Some(true) => Some((pair.0.ok_or("condition")?, pair.1.ok_or("maxCondition")?)),
                Some(false) => None,
                None => def(itemid).ok_or("items.json not available")?.condition.map(|c| (c, c)),
            };
            bag.items.push(Item {
                uid: (id << 20) | ((self.map.len() as u64) << 10) | i as u64,
                itemid,
                amount: get("amount", i).and_then(|v| v.as_i64()).ok_or("amount")? as i32,
                position: get("position", i).and_then(|v| v.as_i64()).ok_or("position")? as i32,
                skin: get("skin", i).and_then(|v| v.as_u64()).unwrap_or(0),
                bp_target: get("blueprintTarget", i).and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                cond,
                raw,
                held: get("heldEntity.uid", i).and_then(|v| v.as_u64()).unwrap_or(0),
            });
        }
        self.next = self.next.max(id << 20 | 0xF_0000);
        self.map.insert((id, prefix), bag);
        Ok(true)
    }

    pub fn uid(&mut self) -> u64 {
        self.next += 1;
        self.next
    }

    pub fn find(&self, uid: u64) -> Option<((u64, &'static str), usize)> {
        self.map.iter().find_map(|(k, b)| b.items.iter().position(|i| i.uid == uid).map(|p| (*k, p)))
    }

    /// `RemoveFromContainer`
    pub fn take(&mut self, uid: u64) -> Option<Item> {
        let (k, p) = self.find(uid)?;
        self.map.get_mut(&k).map(|b| b.items.remove(p))
    }

    /// `SplitItem(n)`: a new item of `n` off the stack.
    pub fn split(&mut self, uid: u64, n: i32) -> Option<Item> {
        let (k, p) = self.find(uid)?;
        let new = self.uid();
        let src = self.map.get_mut(&k)?.items.get_mut(p)?;
        src.amount -= n;
        Some(Item { uid: new, amount: n, position: -1, ..src.clone() })
    }

    /// `MoveToContainer(to, -1)` of a loose item; `Err` gives it back.
    pub fn move_to(&mut self, mut item: Item, to: (u64, &'static str)) -> Result<(), Item> {
        let Some(bag) = self.map.get_mut(&to) else { return Err(item) };
        let max = item.max_stack();
        let mut target = -1;
        if max > 1 {
            for s in bag.items.iter().filter(|s| s.itemid == item.itemid) {
                if s.position > target && s.can_stack(&item) && s.amount < s.max_stack() {
                    target = s.position;
                }
            }
        }
        if target == -1 {
            target = (0..bag.cap).find(|&p| bag.items.iter().all(|s| s.position != p)).unwrap_or(-1);
            if target == -1 {
                return Err(item);
            }
            item.position = target;
            bag.items.push(item);
            return Ok(());
        }
        let Some(slot) = bag.items.iter_mut().find(|s| s.position == target) else { return Err(item) };
        let n = (slot.max_stack() - slot.amount).min(item.amount);
        slot.amount += n;
        item.amount -= n;
        if item.amount <= 0 {
            return Ok(());
        }
        self.move_to(item, to)
    }

    /// `MoveToContainer(to, slot)` of a loose item into a free `slot` (-1: [`Bags::move_to`]); an
    /// occupied slot refuses (vanilla's swap/stack onto it is not modelled).
    pub fn move_to_slot(&mut self, mut item: Item, to: (u64, &'static str), slot: i32) -> Result<(), Item> {
        if slot < 0 {
            return self.move_to(item, to);
        }
        let Some(bag) = self.map.get_mut(&to) else { return Err(item) };
        if slot >= bag.cap || bag.items.iter().any(|s| s.position == slot) {
            return Err(item);
        }
        item.position = slot;
        bag.items.push(item);
        Ok(())
    }

    /// `PlayerInventory.GiveItem(item)`: the ideal container (an existing stack in the belt, then
    /// main; the belt for usable items), then main, then the belt.
    pub fn give(&mut self, player: u64, item: Item) -> Result<(), Item> {
        let (main, belt) = ((player, "inventory.containerMain"), (player, "inventory.containerBelt"));
        let holds = |b: &Bags, k| b.map.get(&k).is_some_and(|c: &Bag| c.items.iter().any(|i| i.itemid == item.itemid));
        let ideal = if item.max_stack() > 1 && holds(self, belt) {
            Some(belt)
        } else if item.max_stack() > 1 && holds(self, main) {
            Some(main)
        } else if def(item.itemid).is_some_and(|d| d.usable) {
            Some(belt)
        } else {
            None
        };
        let mut item = item;
        for to in ideal.into_iter().chain([main, belt]) {
            match self.move_to(item, to) {
                Ok(()) => return Ok(()),
                Err(back) => item = back,
            }
        }
        Err(item)
    }

    /// The container's arrays, for the keys `n` recorded.
    pub fn write(&self, n: &Node, prefix: &'static str, out: &mut Map<String, Value>) {
        let Some(bag) = n.id.and_then(|id| self.map.get(&(id, prefix))) else { return };
        let fields: [Field<Item>; 10] = [
            ("heldEntity.uid", |i| Value::from(i.held)),
            ("info.itemid", |i| Value::from(i.itemid)),
            ("info.stackable", |i| Value::from(i.max_stack())),
            ("amount", |i| Value::from(i.amount)),
            ("position", |i| Value::from(i.position)),
            ("skin", |i| Value::from(i.skin)),
            ("blueprintTarget", |i| Value::from(i.bp_target)),
            ("hasCondition", |i| Value::from(i.cond.is_some())),
            ("condition", |i| f32_val(i.cond.unwrap_or(i.raw).0)),
            ("maxCondition", |i| f32_val(i.cond.unwrap_or(i.raw).1)),
        ];
        for (f, get) in fields {
            let k = format!("{prefix}.itemList.*.{f}");
            if n.v.get(&k).is_some_and(|v| !v.is_null()) {
                out.insert(k, Value::Array(bag.items.iter().map(get).collect()));
            }
        }
    }
}
