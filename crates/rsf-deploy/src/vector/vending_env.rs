//! The vending vectors' [`VendingEnv`]: containers in [`Bags`], invokes per node, the clock and
//! `Random` state from `pre`, map markers from their nodes (a new marker's id from `post`).

use std::collections::{BTreeMap, BTreeSet, HashSet};

use rsf_vectors::format::f32_of;
use rsf_vectors::{Node, Trace, Vector};
use serde_json::Value;

use super::bag::{Bags, Item, def};
use super::oracle::{Oracle, UNRECORDED};
use crate::env::Env;
use crate::rng::UnityRandom;
use crate::vending::{BLUEPRINT_BASE, Condition, Machine, Marker, MarkerEnv, Stack, VendingEnv};

/// The id an id-less `this` (a marker before its Spawn) runs under; compared as `this_node`.
pub const PRE_SPAWN: u64 = u64::MAX;

pub struct VendOracle<'a> {
    pub o: Oracle<'a>,
    pub v: &'a Vector,
    pub bags: Bags,
    pub inv: BTreeMap<u64, BTreeSet<String>>,
    pub markers: BTreeMap<u64, (Marker, bool)>,
    pub rng: UnityRandom,
}

pub fn skip(why: &str) -> ! {
    std::panic::panic_any(format!("{UNRECORDED}{why}"))
}

fn pos(n: &Node) -> Option<[f32; 3]> {
    let a = n.v.get("transform.position")?.as_array()?;
    Some([f32_of(a.first()?)?, f32_of(a.get(1)?)?, f32_of(a.get(2)?)?])
}

impl<'a> VendOracle<'a> {
    pub fn new(v: &'a Vector, probed: &HashSet<String>) -> Self {
        let inv = v.pre.nodes.iter().filter_map(|n| Some((n.id?, n.inv.iter().flatten().cloned().collect()))).collect();
        let rng = UnityRandom { s: v.pre.rng.map_or([0; 4], |s| s.map(|x| x as u32)) };
        Self { o: Oracle::new(v, probed), v, bags: Bags::default(), inv, markers: BTreeMap::new(), rng }
    }

    fn node(&self, id: u64) -> Option<&'a Node> {
        if id == PRE_SPAWN { self.v.this().filter(|n| n.id.is_none()) } else { self.v.pre.node(id) }
    }

    fn stack_of(i: &Item) -> Stack {
        let d = def(i.itemid).unwrap_or_default();
        Stack {
            uid: i.uid,
            itemid: i.itemid,
            amount: i.amount,
            position: i.position,
            skin: i.skin,
            blueprint_target: i.bp_target,
            condition: i.cond.map(|(c, m)| Condition { condition: c, max: m, def_max: d.condition.unwrap_or(m) }),
            stackable: i.max_stack(),
            volume: d.volume,
            attachments: d.icon_slots.map(|cap| (Vec::new(), cap)),
            ..Default::default()
        }
    }

    fn new_item(&mut self, itemid: i32, amount: i32, bp: i32) -> Item {
        let uid = self.bags.uid();
        match Item::new(uid, itemid, amount) {
            Ok(mut i) => {
                i.bp_target = bp;
                i
            }
            Err(e) => skip(&e),
        }
    }

    /// The loose item `n` of stack `uid`: all of it, or a split.
    fn detach(&mut self, uid: u64, n: i32, whole: bool) -> Option<Item> {
        if let Some(((owner, "inventory"), _)) = self.bags.find(uid) {
            self.dirty(owner);
        }
        if whole { self.bags.take(uid) } else { self.bags.split(uid, n) }
    }

    /// `ItemContainer.MarkDirty` → `VendingMachine.OnInventoryDirty`.
    fn dirty(&mut self, m: u64) {
        crate::vending::on_inventory_dirty(self, m);
    }
}

impl Env for VendOracle<'_> {
    fn can_build(&mut self, _player: u64) -> bool {
        skip("BasePlayer.CanBuild")
    }

    fn trace(&mut self) -> Option<&mut Trace> {
        Some(&mut self.o.trace)
    }

    fn answer(&mut self, f: &str) -> Option<Value> {
        self.o.answer(f)
    }
}

impl VendingEnv for VendOracle<'_> {
    fn stackable(&mut self, itemid: i32) -> Option<i32> {
        if def(BLUEPRINT_BASE).is_none() {
            skip("items.json not available");
        }
        def(itemid).map(|d| d.stackable)
    }

    fn item_allowed(&mut self, _itemid: i32, _restriction: i32) -> bool {
        match self.v.pre.s.get("ConVar.Server.Era").and_then(Value::as_i64) {
            Some(0) => true,
            _ => skip("server era not None"),
        }
    }

    fn stock(&mut self, m: u64) -> Vec<Stack> {
        self.bags.map.get(&(m, "inventory")).map(|b| b.items.iter().map(Self::stack_of).collect()).unwrap_or_default()
    }

    fn invoke(&mut self, ent: u64, method: &'static str, _delay: f32) {
        self.inv.entry(ent).or_default().insert(method.into());
    }

    fn cancel_invoke(&mut self, ent: u64, method: &'static str) {
        if let Some(s) = self.inv.get_mut(&ent) {
            s.remove(method);
        }
    }

    fn is_invoking(&mut self, ent: u64, method: &'static str) -> bool {
        self.inv.get(&ent).is_some_and(|s| s.contains(method))
    }

    fn invoke_randomized(&mut self, ent: u64, method: &'static str, _delay: f32, _repeat: f32, _variance: f32) {
        self.invoke(ent, method, 0.0);
    }

    fn realtime(&mut self) -> f32 {
        self.v.pre.realtime().unwrap_or_else(|| skip("clock"))
    }

    fn random_value(&mut self) -> f32 {
        self.rng.value()
    }

    fn random_range(&mut self, min: f32, max: f32) -> f32 {
        self.rng.range(min, max)
    }

    fn random_range_int(&mut self, min: i32, max: i32) -> i32 {
        self.rng.range_int(min, max)
    }

    fn create_into(&mut self, m: u64, itemid: i32, amount: i32, bp_target: i32) {
        let item = self.new_item(itemid, amount, bp_target);
        if self.bags.move_to(item, (m, "inventory")).is_ok() {
            self.dirty(m);
        }
    }

    fn insert_new(&mut self, m: u64, itemid: i32, bp_target: i32) {
        self.dirty(m);
        let mut item = self.new_item(itemid, 1, bp_target);
        let Some(bag) = self.bags.map.get_mut(&(m, "inventory")) else { return };
        if let Some(p) = (0..bag.cap).find(|&p| bag.items.iter().all(|s| s.position != p)) {
            item.position = p;
            bag.items.push(item);
        }
    }

    /// `ItemContainer.AddItem(def, amount, LimitStack.Existing)`: existing stacks up to their max,
    /// the rest as one item (over-stacked: no limit) moved in.
    fn add_item(&mut self, m: u64, itemid: i32, amount: i32) {
        self.dirty(m);
        let mut amount = amount;
        if let Some(bag) = self.bags.map.get_mut(&(m, "inventory")) {
            for i in bag.items.iter_mut().filter(|i| i.itemid == itemid) {
                if amount == 0 {
                    return;
                }
                let max = i.max_stack();
                if max <= i.amount {
                    continue;
                }
                i.amount += amount;
                amount = 0;
                if i.amount > max {
                    amount = i.amount - max;
                    i.amount -= amount;
                }
            }
        }
        if amount > 0 {
            let item = self.new_item(itemid, amount, 0);
            let _ = self.bags.move_to(item, (m, "inventory"));
        }
    }

    fn clear_inventory(&mut self, m: u64) {
        if let Some(b) = self.bags.map.get_mut(&(m, "inventory")).filter(|b| !b.items.is_empty()) {
            b.items.clear();
            self.dirty(m);
        }
    }

    fn buyer_items(&mut self, buyer: u64, itemid: i32) -> Vec<Stack> {
        let mut out = Vec::new();
        for c in ["inventory.containerMain", "inventory.containerBelt"] {
            if let Some(b) = self.bags.map.get(&(buyer, c)) {
                out.extend(b.items.iter().filter(|i| i.itemid == itemid).map(Self::stack_of));
            }
        }
        out
    }

    fn distance(&mut self, a: u64, b: u64) -> f32 {
        let (Some(p), Some(q)) = (self.node(a).and_then(pos), self.node(b).and_then(pos)) else { skip("positions") };
        let d = [p[0] - q[0], p[1] - q[1], p[2] - q[2]];
        (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
    }

    fn take_currency(&mut self, m: &Machine, _buyer: u64, uid: u64, n: i32, whole: bool) {
        let Some(item) = self.detach(uid, n, whole) else { return };
        let id = item.uid;
        let _ = self.bags.move_to(item, (m.id, "inventory"));
        self.dirty(m.id);
        if m.npc.is_some() {
            self.bags.take(id);
        }
    }

    fn give_sold(&mut self, _m: &Machine, buyer: u64, uid: u64, n: i32, whole: bool) {
        let Some(mut item) = self.detach(uid, n, whole) else { return };
        while item.amount > item.max_stack() {
            let part = Item { uid: self.bags.uid(), amount: item.max_stack(), ..item.clone() };
            item.amount -= part.amount;
            let _ = self.bags.give(buyer, part);
        }
        let _ = self.bags.give(buyer, item);
    }

    fn marker(&mut self) -> &mut dyn MarkerEnv {
        self
    }
}

impl MarkerEnv for VendOracle<'_> {
    fn create_marker(&mut self, m: &Machine) -> Marker {
        let id = self.v.post.node(m.id).and_then(|n| n.v.get("myMarker")).and_then(Value::as_u64).unwrap_or_else(|| skip("new marker id"));
        Marker { id, ..Default::default() }
    }

    fn get_marker(&mut self, id: u64) -> Option<Marker> {
        if let Some((mk, _)) = self.markers.get(&id) {
            return Some(mk.clone());
        }
        // a marker reached through a machine's graph carries the machine probe's paths: flags only
        let n = self.node(id)?;
        Some(Marker {
            id,
            flags: n.v.get("flags").and_then(Value::as_i64).unwrap_or_else(|| skip("marker flags")) as i32,
            shop_name: n.v.get("markerShopName").and_then(Value::as_str).unwrap_or_default().to_owned(),
            vm: n.v.get("server_vendingMachine").and_then(Value::as_u64).filter(|&x| x != 0),
        })
    }

    fn put_marker(&mut self, mk: &Marker) {
        let alive = self.markers.get(&mk.id).is_none_or(|m| m.1);
        self.markers.insert(mk.id, (mk.clone(), alive));
    }

    fn spawn_or_update_marker(&mut self, _id: u64, _created: bool) {}

    fn kill_marker(&mut self, id: u64) {
        if let Some(mk) = self.get_marker(id) {
            self.markers.insert(id, (mk, false));
        }
    }
}
