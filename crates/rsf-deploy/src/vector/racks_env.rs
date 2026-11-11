//! The weapon rack vectors' engine: the rack's and the player's containers ([`Bags`]), loose items,
//! held-entity magazines from their nodes, UnloadAmmo.

use std::collections::{BTreeMap, HashMap, HashSet};

use rsf_vectors::format::f32_of;
use rsf_vectors::{Node, Trace, Vector};
use serde_json::Value;

use super::bag::{Bags, Item};
use super::item_info;
use super::oracle::{Oracle, UNRECORDED};
use crate::env::Env;
use crate::racks::defs::RackTruth;
use crate::racks::{Ammo, MountConfig, RackEnv, RackItem, Where};

pub const RACK: &str = "inventory";
pub const BELT: &str = "inventory.containerBelt";
pub const MAIN: &str = "inventory.containerMain";
pub const WEAR: &str = "inventory.containerWear";

pub struct RackOracle<'a> {
    pub o: Oracle<'a>,
    pub v: &'a Vector,
    pub bags: Bags,
    pub loose: Vec<Item>,
    /// Container uid → (node, prefix).
    pub containers: HashMap<u64, (u64, &'static str)>,
    /// Held entity → `primaryMagazine.contents` written.
    pub contents: BTreeMap<u64, i32>,
    truth: &'static RackTruth,
}

fn unrecorded(what: &str) -> ! {
    std::panic::panic_any(format!("{UNRECORDED}{what}"))
}

impl<'a> RackOracle<'a> {
    pub fn new(v: &'a Vector, probed: &HashSet<String>, truth: &'static RackTruth) -> Result<Self, String> {
        let mut env = Self { o: Oracle::new(v, probed), v, bags: Bags::default(), loose: Vec::new(), containers: HashMap::new(), contents: BTreeMap::new(), truth };
        for n in &v.pre.nodes {
            let Some(id) = n.id else { continue };
            for (prefix, cap) in [(RACK, n.v.get("inventory.capacity").and_then(Value::as_i64).unwrap_or(0) as i32), (BELT, 6), (MAIN, 24), (WEAR, 8)] {
                if env.bags.read(n, prefix, cap)?
                    && let Some(uid) = n.v.get(&format!("{prefix}.uid")).and_then(Value::as_u64)
                {
                    env.containers.insert(uid, (id, prefix));
                }
            }
        }
        Ok(env)
    }

    pub fn node(&self, id: u64) -> Option<&'a Node> {
        self.v.pre.node(id)
    }

    /// The item at `position` of the container with uid `parent` (an Item argument).
    pub fn item_at(&self, parent: u64, position: i32) -> Option<u64> {
        let key = self.containers.get(&parent)?;
        self.bags.map.get(key)?.items.iter().find(|i| i.position == position).map(|i| i.uid)
    }

    fn find(&self, uid: u64) -> Option<&Item> {
        self.loose.iter().find(|i| i.uid == uid).or_else(|| self.bags.map.values().flat_map(|b| b.items.iter()).find(|i| i.uid == uid))
    }

    fn rack_item(item: &Item) -> RackItem {
        let info = item_info::info(item.itemid).unwrap_or_default();
        RackItem {
            uid: item.uid,
            itemid: item.itemid,
            position: item.position,
            condition_normalized: item.cond.map_or(1.0, |(c, m)| c / m),
            backpack: info.backpack,
            backpack_mod: info.backpack_mod,
            contents: 0,
        }
    }

    /// `MoveToContainer(to, slot)`: a refused item stays where it was.
    fn relocate(&mut self, uid: u64, to: (u64, &'static str), slot: i32) -> bool {
        let (item, back) = match self.loose.iter().position(|i| i.uid == uid) {
            Some(p) => (self.loose.remove(p), None),
            None => {
                let Some((k, p)) = self.bags.find(uid) else { return false };
                let Some(item) = self.bags.map.get_mut(&k).map(|b| b.items.remove(p)) else { return false };
                (item, Some((k, p)))
            }
        };
        let pos = item.position;
        match self.bags.move_to_slot(item, to, slot) {
            Ok(()) => true,
            Err(mut item) => {
                item.position = pos;
                match back.and_then(|(k, p)| Some((self.bags.map.get_mut(&k)?, p))) {
                    Some((bag, p)) => bag.items.insert(p, item),
                    None => self.loose.push(item),
                }
                false
            }
        }
    }

    fn mag(&self, held: u64) -> Option<&'a Node> {
        self.node(held).filter(|n| n.v.get("primaryMagazine.capacity").is_some_and(|x| !x.is_null()))
    }

    fn i(n: &Node, k: &str) -> i32 {
        n.v.get(k).and_then(Value::as_i64).unwrap_or(0) as i32
    }

    fn f(n: &Node, k: &str) -> f32 {
        n.v.get(k).and_then(f32_of).unwrap_or(0.0)
    }
}

impl Env for RackOracle<'_> {
    fn can_build(&mut self, _player: u64) -> bool {
        unrecorded("BasePlayer.CanBuild")
    }

    fn trace(&mut self) -> Option<&mut Trace> {
        Some(&mut self.o.trace)
    }

    fn answer(&mut self, f: &str) -> Option<Value> {
        self.o.answer(f)
    }
}

impl RackEnv for RackOracle<'_> {
    fn mount_config(&mut self, itemid: i32) -> Option<MountConfig> {
        self.truth.mount.get(&itemid).cloned()
    }

    fn item_exists(&mut self, itemid: i32) -> bool {
        item_info::info(itemid).is_some()
    }

    fn item_allowed(&mut self, _itemid: i32) -> bool {
        true
    }

    fn rack_item(&mut self, rack: u64, position: i32) -> Option<RackItem> {
        self.bags.map.get(&(rack, RACK))?.items.iter().find(|i| i.position == position).map(Self::rack_item)
    }

    fn item(&mut self, uid: u64) -> Option<RackItem> {
        self.find(uid).map(Self::rack_item)
    }

    fn ammo(&mut self, uid: u64) -> Option<Ammo> {
        let held = self.find(uid)?.held;
        let n = self.mag(held)?;
        let contents = self.contents.get(&held).copied().unwrap_or_else(|| Self::i(n, "primaryMagazine.contents"));
        let capacity = Self::i(n, "primaryMagazine.capacity");
        let reload_duration = if n.v.get("fractionalReload").and_then(Value::as_bool).unwrap_or(false) {
            // GetAvailableAmmo without an owner: the magazine's contents
            let k = (capacity - contents).min(contents);
            Self::f(n, "reloadStartDuration") + Self::f(n, "reloadEndDuration") + Self::f(n, "reloadFractionDuration") * k as f32
        } else {
            Self::f(n, "reloadTime")
        };
        Some(Ammo { ammo_item: Self::i(n, "primaryMagazine.ammoType.itemid"), contents, capacity, ammo_types: Self::i(n, "primaryMagazine.definition.ammoTypes"), reload_duration })
    }

    fn move_to_rack(&mut self, rack: u64, uid: u64) -> bool {
        self.relocate(uid, (rack, RACK), -1)
    }

    fn move_to_player(&mut self, uid: u64, player: u64, to: Where, slot: i32) -> bool {
        let prefix = match to {
            Where::Wear => WEAR,
            Where::Belt => BELT,
            Where::Main => MAIN,
        };
        self.relocate(uid, (player, prefix), slot)
    }

    fn remove_from_container(&mut self, uid: u64) {
        if let Some(i) = self.bags.take(uid) {
            self.loose.push(i);
        }
    }

    fn drop(&mut self, _rack: u64, uid: u64) {
        self.bags.take(uid);
        self.loose.retain(|i| i.uid != uid);
    }

    fn held_item(&mut self, player: u64) -> Option<u64> {
        let active = self.node(player).and_then(|n| n.v.get("svActiveItemID")).and_then(Value::as_u64);
        match active {
            Some(0) => None,
            _ => unrecorded("an active item"),
        }
    }

    fn backpack(&mut self, player: u64) -> Option<RackItem> {
        self.bags.map.get(&(player, WEAR))?.items.iter().find(|i| i.position == 7).map(Self::rack_item)
    }

    /// port: BaseProjectile.UnloadAmmo — the contents back to the player in stacks.
    fn unload_ammo(&mut self, uid: u64, player: u64) {
        let Some(held) = self.find(uid).map(|i| i.held) else { return };
        let Some(n) = self.mag(held) else { return };
        if !n.v.get("canUnloadAmmo").and_then(Value::as_bool).unwrap_or(false) {
            return;
        }
        let Some(a) = self.ammo(uid) else { return };
        if a.contents <= 0 {
            return;
        }
        self.contents.insert(held, 0);
        let stack = super::bag::def(a.ammo_item).map_or(1, |d| d.stackable).max(1);
        let mut parts = vec![stack; (a.contents / stack) as usize];
        if a.contents % stack > 0 {
            parts.push(a.contents % stack);
        }
        for amount in parts {
            let item = Item::new(self.bags.uid(), a.ammo_item, amount).unwrap_or_else(|e| unrecorded(&e));
            let _ = self.bags.give(player, item);
        }
    }

    fn reload_with(&mut self, _uid: u64, _player: u64, _ammo_id: i32) -> Option<i32> {
        unrecorded("TryReloadMagazine")
    }

    fn client_rpc(&mut self, _rack: u64, _player: u64, _name: &'static str, _args: &[i64]) {}

    fn do_removes(&mut self) {}

    fn send_network_update_immediate(&mut self, _rack: u64) {}
}
