//! Which vanilla record is which of ours, and vanilla's inner ids (parent, owner, held entity,
//! item and container uids) translated into ours' id space before fields are compared.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use serde::Deserialize;

use super::tree::{IdKind, Leaves, Val};

pub struct Record {
    pub uid: u64,
    pub prefab: u32,
    pub leaves: Leaves,
}

/// `idmap.json` as the capture writes it (docs/net/replay/STATEDIFF.md § World-state diff).
#[derive(Deserialize)]
struct File {
    #[serde(default)]
    net: HashMap<String, u64>,
    #[serde(default)]
    uid: HashMap<String, u64>,
    #[serde(default = "yes")]
    identity_for_loaded: bool,
}

fn yes() -> bool {
    true
}

/// Every id the window's start save holds: these keep their id in ours.
#[derive(Default)]
pub struct Loaded {
    pub net: HashSet<u64>,
    pub uid: HashSet<u64>,
}

impl Loaded {
    pub fn of(records: &[Record]) -> Self {
        let mut l = Self::default();
        for v in records.iter().flat_map(|r| r.leaves.values()) {
            match v {
                Val::Id(IdKind::Net, x) => _ = l.net.insert(*x),
                Val::Id(_, x) => _ = l.uid.insert(*x),
                _ => {}
            }
        }
        l
    }
}

pub struct IdMap {
    pub net: HashMap<u64, u64>,
    pub uid: HashMap<u64, u64>,
    identity: bool,
    /// `None`: every unmapped id is its own (no start save to tell loaded from created).
    loaded: Option<Loaded>,
}

impl IdMap {
    pub fn identity(loaded: Option<Loaded>) -> Self {
        Self { net: HashMap::new(), uid: HashMap::new(), identity: true, loaded }
    }

    /// Vanilla net id → ours' from `net`; ids loaded from the start save stay themselves.
    pub fn with_net(net: HashMap<u64, u64>, loaded: Option<Loaded>) -> Self {
        Self { net, uid: HashMap::new(), identity: true, loaded }
    }

    pub fn load(path: &Path, loaded: Option<Loaded>) -> Result<Self, String> {
        let s = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let f: File = serde_json::from_str(&s).map_err(|e| format!("{}: {e}", path.display()))?;
        let parse = |m: HashMap<String, u64>| -> Result<HashMap<u64, u64>, String> {
            m.into_iter().map(|(k, v)| k.parse().map(|k| (k, v)).map_err(|e| format!("{}: id {k}: {e}", path.display()))).collect()
        };
        Ok(Self { net: parse(f.net)?, uid: parse(f.uid)?, identity: f.identity_for_loaded, loaded })
    }

    /// Ours' id for vanilla's `v`, `None` when nothing says.
    pub fn get(&self, k: IdKind, v: u64) -> Option<u64> {
        let (table, loaded) = match k {
            IdKind::Net => (&self.net, self.loaded.as_ref().map(|l| &l.net)),
            _ => (&self.uid, self.loaded.as_ref().map(|l| &l.uid)),
        };
        if v == 0 {
            return Some(0);
        }
        table.get(&v).copied().or_else(|| (self.identity && loaded.is_none_or(|l| l.contains(&v))).then_some(v))
    }

    /// Two of ours' runs of one window: A's id → vanilla's (A's map, inverted) → B's (B's map).
    /// Ids neither map names (loaded, or ours-only) stay their own.
    pub fn compose(a: &IdMap, b: &IdMap) -> Self {
        // b's table only: its identity fallback would hand A's fresh ids vanilla's number
        let via = |am: &HashMap<u64, u64>, bm: &HashMap<u64, u64>| -> HashMap<u64, u64> { am.iter().filter_map(|(v, &ao)| Some((ao, *bm.get(v)?))).collect() };
        Self { net: via(&a.net, &b.net), uid: via(&a.uid, &b.uid), identity: true, loaded: None }
    }

    /// Vanilla's leaves with every id in ours' space (an unmapped one left as it is).
    pub fn translate(&self, l: &Leaves) -> Leaves {
        l.iter()
            .map(|(k, v)| match v {
                Val::Id(kind, x) => (k.clone(), Val::Id(*kind, self.get(*kind, *x).unwrap_or(*x))),
                _ => (k.clone(), v.clone()),
            })
            .collect()
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct Pairs {
    pub pairs: Vec<(usize, usize)>,
    pub missing: Vec<usize>,
    pub extra: Vec<usize>,
}

/// How far apart a fresh same-id guess may be: ckpt-hunt-r2's two bandit_shopkeeper 49214 are 360 m.
const NEAR: f32 = 1.0;

/// Same parent and (local) position within [`NEAR`]; a record without a position matches on parent.
fn same_place(v: &Leaves, o: &Leaves) -> bool {
    // An absent component is its proto default, 0.
    let pos = |l: &Leaves| {
        ["x", "y", "z"].map(|a| match l.get(&format!("baseEntity.pos.{a}")) {
            Some(Val::F32(b)) => f32::from_bits(*b),
            _ => 0.0,
        })
    };
    let near = pos(v).iter().zip(pos(o)).map(|(a, b)| (a - b) * (a - b)).sum::<f32>() <= NEAR * NEAR;
    near && v.get("parent.uid") == o.get("parent.uid")
}

/// Mapped records first, so an identity guess never takes an id the map gave away; an identity
/// pair needs the same prefab (two windows' fresh ids can coincide). A fresh id neither side's map
/// names pairs with ours' same id when also in the same place: a pin spawned under vanilla's uid that
/// the wire never showed (combat3-metabolism-s2's keycards 23014/23035).
pub fn pair(van: &[Record], ours: &[Record], ids: &IdMap) -> Pairs {
    let by_uid: HashMap<u64, usize> = ours.iter().enumerate().map(|(j, r)| (r.uid, j)).collect();
    let mapped: HashSet<u64> = ids.net.values().copied().collect();
    let mut taken = HashSet::new();
    let mut out = Pairs::default();
    let mut rest = Vec::new();
    for (i, v) in van.iter().enumerate() {
        match ids.net.get(&v.uid).map(|o| by_uid.get(o)) {
            Some(Some(&j)) if taken.insert(j) => out.pairs.push((i, j)),
            Some(_) => out.missing.push(i),
            None => rest.push(i),
        }
    }
    for i in rest {
        let v = &van[i];
        let known = ids.get(IdKind::Net, v.uid);
        let guess = known.is_none() && !mapped.contains(&v.uid);
        let j = known.or(guess.then_some(v.uid)).and_then(|o| by_uid.get(&o)).copied();
        match j.filter(|&j| ours[j].prefab == v.prefab && (!guess || same_place(&v.leaves, &ours[j].leaves))) {
            Some(j) if taken.insert(j) => out.pairs.push((i, j)),
            _ => out.missing.push(i),
        }
    }
    out.pairs.sort_unstable();
    out.extra = (0..ours.len()).filter(|j| !taken.contains(j)).collect();
    out
}
