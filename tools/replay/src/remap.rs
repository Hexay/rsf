//! Vanilla ids → ours. World entities restored from the .sav keep their uid; the own player,
//! its containers, items and held entities map by role; other players by userid; other runtime entities (ore hotspots,
//! dropped items — also by their item —, collectibles) by prefab and nearest position. See docs/net/replay/HOW-IT-WORKS.md § How it works (Id remapping).

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::idmap::IdPairs;
use crate::view::{ItemRole, View};

/// How far a runtime entity may sit from its vanilla counterpart.
const NEAR: f32 = 2.0;
/// For a dropped item of the same itemid and amount: ours has no item physics, vanilla's falls.
const NEAR_DROPPED: f32 = 8.0;

#[derive(Debug, Default, Clone)]
pub struct Remap {
    pub map: HashMap<u64, u64>,
    /// The keys of `map` that are item or container uids (the rest are entity net ids).
    pub uids: HashSet<u64>,
    /// The latest look-alike match of ids `map` does not hold yet (`find`), for reports.
    pub weak: HashMap<u64, u64>,
    /// Vanilla ids nothing in ours matched, with what vanilla knew of them.
    pub unresolved: BTreeMap<u64, String>,
    /// Entities no message named, matched for reports only (`settle`): never used to rewrite.
    pub settled: HashMap<u64, u64>,
    /// The newest id alive at the window's start (saved, pinned at boot); ids above it are
    /// window-created on both sides. `None`: every id may be kept.
    pub fresh_above: Option<u64>,
}

fn same_role(a: ItemRole, b: ItemRole) -> bool {
    a.container == b.container && a.slot == b.slot && a.itemid == b.itemid
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

impl Remap {
    /// `None` for 0 and for ids nothing matched (sent unchanged; noted once).
    pub fn resolve(&mut self, v: u64, van: &View, ours: &View) -> Option<u64> {
        if v == 0 {
            return None;
        }
        if let Some(&o) = self.map.get(&v) {
            return Some(o);
        }
        let (found, sure) = self.find(v, van, ours);
        match found {
            Some(o) if sure => {
                self.insert(v, o, van);
                self.weak.remove(&v);
            }
            Some(o) => {
                self.weak.insert(v, o);
            }
            None => {
                let what = van.ents.get(&v).map_or_else(
                    || match van.items.get(&v) {
                        Some(r) => format!("item {r:?}"),
                        None => "unknown to vanilla's stream".into(),
                    },
                    |e| {
                        let near = ours
                            .ents
                            .values()
                            .filter(|o| o.prefab == e.prefab)
                            .map(|o| dist(o.pos, e.pos))
                            .min_by(f32::total_cmp);
                        match near {
                            Some(d) => format!("entity prefab {} at {:?} (ours' nearest {d:.1} m)", e.prefab, e.pos),
                            None => format!("entity prefab {} at {:?} (none in ours)", e.prefab, e.pos),
                        }
                    },
                );
                self.unresolved.entry(v).or_insert(what);
            }
        }
        found
    }

    fn insert(&mut self, v: u64, o: u64, van: &View) {
        self.map.insert(v, o);
        if van.items.contains_key(&v) || van.containers.contains(&v) || van.loot.contains(&v) || van.item_containing(v).is_some() {
            self.uids.insert(v);
        }
    }

    /// `map` plus every id `van` still shows that `find` pairs for sure, split into entity net
    /// ids and item/container uids. Works on a copy: the replay's own resolutions stay as they were.
    pub fn paired(&self, van: &View, ours: &View) -> IdPairs {
        let mut r = self.clone();
        let contents = van.items.values().map(|r| &r.contents);
        let mut ids: Vec<u64> = van.ents.keys().chain(van.items.keys()).chain(&van.containers).chain(&van.loot).chain(contents).copied().collect();
        ids.sort_unstable();
        ids.dedup();
        for v in ids.into_iter().filter(|&v| v != 0) {
            if r.map.contains_key(&v) {
                continue;
            }
            if let (Some(o), true) = r.find(v, van, ours) {
                r.insert(v, o, van);
            }
        }
        let mut out = IdPairs::default();
        for (v, o) in r.map {
            let side = if r.uids.contains(&v) { &mut out.uid } else { &mut out.net };
            side.insert(v, o);
        }
        out
    }

    /// What `v` was last resolved to, without resolving.
    pub fn last(&self, v: u64) -> Option<u64> {
        self.map.get(&v).or_else(|| self.settled.get(&v)).or_else(|| self.weak.get(&v)).copied()
    }

    /// Matches vanilla entity `v` (one in `van` no message named yet) for reports: probe records
    /// of a gun or a shell name ids the client never sends. Called before `v` leaves the view.
    pub fn settle(&mut self, v: u64, van: &View, ours: &View) {
        if self.map.contains_key(&v) || self.settled.contains_key(&v) {
            return;
        }
        if let Some(o) = self.find_entity(v, van, ours).filter(|o| !self.settled.values().any(|s| s == o)) {
            self.settled.insert(v, o);
        }
    }

    /// Like `resolve`, falling back to the vanilla id.
    pub fn id(&mut self, v: u64, van: &View, ours: &View) -> u64 {
        self.resolve(v, van, ours).unwrap_or(v)
    }

    /// The match and whether it is final. An item matched off its exact role is not: ours may
    /// not have sent that item yet (a give whose container update is still due), and caching the
    /// look-alike would keep the uid on the wrong item after ours does.
    fn find(&self, v: u64, van: &View, ours: &View) -> (Option<u64>, bool) {
        if let Some(&role) = van.items.get(&v) {
            let m = self.item(role, ours);
            return (m.map(|(u, _)| u), m.is_some_and(|(_, r)| same_role(r, role)));
        }
        if let Some((_, role)) = van.item_holding(v) {
            let m = self.item(role, ours).filter(|(_, r)| r.held != 0);
            return (m.map(|(_, r)| r.held), m.is_some_and(|(_, r)| same_role(r, role)));
        }
        if let Some(role) = van.item_containing(v) {
            let m = self.item(role, ours).filter(|(_, r)| r.contents != 0);
            return (m.map(|(_, r)| r.contents), m.is_some_and(|(_, r)| same_role(r, role)));
        }
        (self.find_entity(v, van, ours), true)
    }

    fn find_entity(&self, v: u64, van: &View, ours: &View) -> Option<u64> {
        if van.own == Some(v) {
            return ours.own;
        }
        if let Some(ty) = van.containers.iter().position(|&c| c == v) {
            return Some(ours.containers[ty]).filter(|&c| c != 0);
        }
        if let Some(k) = van.loot.iter().position(|&c| c == v) {
            return ours.loot.get(k).copied();
        }
        if let Some(o) = ours.same_spawn(van, v) {
            return Some(o);
        }
        let e = van.ents.get(&v)?;
        let near = if e.item.0 != 0 { NEAR_DROPPED } else { NEAR };
        // A window-created id is ours' own allocation: the same entity only where it stands.
        let kept = self.fresh_above.is_none_or(|f| v <= f);
        if ours.ents.get(&v).is_some_and(|o| o.prefab == e.prefab && o.owner == e.owner && (kept || dist(o.pos, e.pos) <= near)) {
            return Some(v);
        }
        if let Some((user, _)) = van.players.iter().find(|&(_, &id)| id == v)
            && let Some(&o) = ours.players.get(user)
        {
            return Some(o);
        }
        let taken: HashSet<u64> = self.map.values().copied().collect();
        // A child's position is parent-local (a lock in a box's slot is at zero): match its parent.
        let parent = (e.parent != 0).then(|| {
            self.map.get(&e.parent).copied().or_else(|| self.find_entity(e.parent, van, ours))
        });
        ours.ents
            .iter()
            .filter(|(id, o)| o.prefab == e.prefab && o.item == e.item && o.owner == e.owner && !taken.contains(id))
            .filter(|(_, o)| parent.is_none_or(|p| p == Some(o.parent)))
            .map(|(&id, o)| (id, dist(o.pos, e.pos)))
            .filter(|&(_, d)| d <= near)
            .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)))
            .map(|(id, _)| id)
    }

    /// Same container, slot and itemid; else the same itemid in that container; else anywhere.
    fn item(&self, role: ItemRole, ours: &View) -> Option<(u64, ItemRole)> {
        let mut c: Vec<(u64, ItemRole)> = ours.items.iter().map(|(&u, &r)| (u, r)).collect();
        c.sort_unstable_by_key(|&(u, _)| u);
        let pick = |f: &dyn Fn(&ItemRole) -> bool| c.iter().copied().find(|(_, r)| f(r));
        pick(&|r| same_role(*r, role))
            .or_else(|| pick(&|r| r.container == role.container && r.itemid == role.itemid))
            .or_else(|| pick(&|r| r.itemid == role.itemid))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOX: i32 = -180_129_657;

    fn role(container: usize, slot: i32) -> ItemRole {
        ItemRole { container, slot, itemid: BOX, held: 0, contents: 0 }
    }

    /// mf6-v1: a tape moved into a recorder made in the window; ours' recorder has other ids.
    #[test]
    fn an_items_contents_map_through_the_item() {
        let (mut van, mut ours) = (View::new(1), View::new(1));
        van.items.insert(24841, ItemRole { contents: 24843, ..role(1, 0) });
        ours.items.insert(24005, ItemRole { contents: 24007, ..role(1, 0) });
        let mut r = Remap::default();
        assert_eq!(r.resolve(24843, &van, &ours), Some(24007));
        assert!(r.uids.contains(&24843));
    }

    /// batch-2 s2: a give lands in main slot 8 while belt slot 2 holds the same item; vanilla's
    /// client is told at once, ours a run later. The look-alike stands in meanwhile, not after.
    #[test]
    fn a_look_alike_item_is_not_kept_once_ours_sends_the_real_one() {
        let (mut van, mut ours) = (View::new(1), View::new(1));
        van.items.insert(4735, role(1, 2));
        van.items.insert(5330, role(0, 8));
        ours.items.insert(70, role(1, 2));
        let mut r = Remap::default();
        assert_eq!(r.resolve(4735, &van, &ours), Some(70));
        assert_eq!(r.resolve(5330, &van, &ours), Some(70), "the belt stack, for now");
        assert_eq!(r.last(5330), Some(70));
        ours.items.insert(90, role(0, 8));
        assert_eq!(r.resolve(5330, &van, &ours), Some(90));
        ours.items.insert(91, role(0, 8));
        assert_eq!(r.resolve(5330, &van, &ours), Some(90), "an exact match is kept");
    }

    /// batch-3 s1: a vending machine killed by its spawner whose snapshot neither view held; the
    /// spawn replies name both ids.
    #[test]
    fn an_admin_spawn_maps_through_its_replies() {
        let (mut van, mut ours) = (View::new(1), View::new(1));
        let named = |l: &[(&str, u64)]| l.iter().map(|&(n, id)| (n.to_owned(), id)).collect();
        van.spawned = named(&[("box", 10), ("vending", 11), ("box", 12)]);
        ours.spawned = named(&[("vending", 71), ("box", 70), ("box", 72)]);
        let mut r = Remap::default();
        assert_eq!(r.resolve(12, &van, &ours), Some(72));
        assert_eq!(r.resolve(11, &van, &ours), Some(71));
    }

    /// hunt-1 s4: a mortar no message named ticks in every window; its probes pair through a
    /// match made only for reports, which the rewriter never sees.
    #[test]
    fn an_unnamed_entity_settles_for_reports_only() {
        use crate::view::Ent;
        let ent = |prefab, pos| Ent { prefab, pos, parent: 0, item: (0, 0), owner: 0 };
        let (mut van, mut ours) = (View::new(1), View::new(1));
        van.ents.insert(31695, ent(7, [-579.0, 3.0, 527.0]));
        ours.ents.insert(33752, ent(7, [-572.0, 3.6, 529.0]));
        ours.ents.insert(33754, ent(7, [-579.0, 3.0, 527.2]));
        let mut r = Remap::default();
        r.settle(31695, &van, &ours);
        assert_eq!(r.last(31695), Some(33754));
        assert!(r.map.is_empty());
    }

    /// bigmap-build2 s6: every code lock sits at its box's local zero; nearest position picked an
    /// older lock on another box.
    #[test]
    fn a_child_maps_through_its_parent() {
        use crate::view::Ent;
        let ent = |prefab, pos, parent| Ent { prefab, pos, parent, item: (0, 0), owner: 0 };
        let (mut van, mut ours) = (View::new(1), View::new(1));
        van.ents.insert(100, ent(7, [10.0, 0.0, 0.0], 0));
        van.ents.insert(101, ent(9, [0.0; 3], 100));
        ours.ents.insert(50, ent(7, [0.0; 3], 0));
        ours.ents.insert(51, ent(9, [0.0; 3], 50));
        ours.ents.insert(60, ent(7, [10.0, 0.0, 0.0], 0));
        ours.ents.insert(61, ent(9, [0.0; 3], 60));
        let mut r = Remap::default();
        assert_eq!(r.resolve(101, &van, &ours), Some(61));
    }

    /// hunt-13 s28: two bots died on one spot; ours gave the other bot's corpse vanilla's id.
    #[test]
    fn a_fresh_corpse_keeps_its_id_only_for_the_same_dead_player() {
        use crate::view::Ent;
        let corpse = |pos, owner| Ent { prefab: 7, pos, parent: 0, item: (0, 0), owner };
        let (mut van, mut ours) = (View::new(1), View::new(1));
        van.ents.insert(38613, corpse([-378.6, 11.3, -257.6], 1));
        ours.ents.insert(38613, corpse([-378.0, 11.5, -257.4], 2));
        ours.ents.insert(38620, corpse([-377.9, 11.5, -257.0], 1));
        let mut r = Remap { fresh_above: Some(38000), ..Remap::default() };
        assert_eq!(r.resolve(38613, &van, &ours), Some(38620));
    }
}
