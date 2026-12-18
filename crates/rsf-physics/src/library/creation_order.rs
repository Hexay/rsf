//! The order Unity creates a placed prefab's static colliders in, as ranks over its solids and
//! triggers together, in the `.ordr` sidecar (old readers ignore it; without it a prefab keeps
//! solids-then-triggers library order).
//!
//! Rule (vanilla's RigidSim IDs over 40 map placements, out/car-sim/census/order): post-order,
//! children before their parent in `m_Children` order, then `m_Component` order; an
//! `EnvironmentVolume`'s trigger (`UpdateTrigger`'s collider, made or reused) comes after the
//! whole placement, in the same order among themselves. A woken `BiomeVisuals` variant's solids
//! follow everything (`biome_visuals`). TODO(exact): other late colliders (`Trigger` scripts) need
//! truth ranks, which this sidecar takes unchanged.

use std::collections::HashMap;
use std::io;

use super::ColliderLibrary;
use super::codec::{Reader, bad, put_str, put_u32};
use super::codec_sections::{put_list, read_list};

const MAGIC: &[u8; 8] = b"RSFORD02";
/// v1: post-order ranks only (`instantiate_order` falls back to them).
const MAGIC_V1: &[u8; 8] = b"RSFORD01";

/// A collider's place in creation order; `Ord` is that order.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct CreationKey {
    late: bool,
    /// Sibling indices from the root down, then `u16::MAX` (after every child), then the component index.
    path: Vec<u16>,
}

impl CreationKey {
    pub(super) fn new(siblings: &[u16], component: u16, late: bool) -> CreationKey {
        CreationKey { late, path: siblings.iter().copied().chain([u16::MAX, component]).collect() }
    }

    /// The key in `Object.Instantiate`'s order: a GameObject's components before its children's (pre-order), as
    /// a dynamic prefab's colliders join its Rigidbody (gdb trace of UnityPlayer 0x15c2aa0, research/thrown-handover.md).
    pub(super) fn pre_order(&self) -> CreationKey {
        let n = self.path.len() - 2;
        let path = self.path[..n].iter().map(|s| s.saturating_add(1)).chain([0, self.path[n + 1]]).collect();
        CreationKey { late: self.late, path }
    }

    /// `sib <path> comp <c> late <0|1>`, as the bake's order dump prints it.
    pub(super) fn describe(&self) -> String {
        let n = self.path.len() - 2;
        let sib = if n == 0 { "-".to_owned() } else { self.path[..n].iter().map(u16::to_string).collect::<Vec<_>>().join("/") };
        format!("sib {sib} comp {} late {}", self.path[n + 1], u8::from(self.late))
    }
}

/// A prefab's creation ranks: `solids[i]` for library part `i`, `triggers[k]` for trigger part `k`; the
/// `instantiate_*` ranks the same parts in `CreationKey::pre_order` (empty from a v1 sidecar).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Creation {
    pub solids: Vec<u32>,
    pub triggers: Vec<u32>,
    pub instantiate_solids: Vec<u32>,
    pub instantiate_triggers: Vec<u32>,
}

/// Ranks from the parts' keys; ties keep solids first, then index order.
fn ranks(solids: &[CreationKey], triggers: &[CreationKey]) -> (Vec<u32>, Vec<u32>) {
    let mut all: Vec<(&CreationKey, bool, usize)> =
        solids.iter().enumerate().map(|(i, k)| (k, false, i)).chain(triggers.iter().enumerate().map(|(i, k)| (k, true, i))).collect();
    all.sort();
    let (mut s, mut t) = (vec![0; solids.len()], vec![0; triggers.len()]);
    for (rank, (_, trigger, i)) in all.into_iter().enumerate() {
        let slot = if trigger { &mut t[i] } else { &mut s[i] };
        *slot = rank as u32;
    }
    (s, t)
}

/// `(is trigger, index)` by rank.
fn by_rank(solids: &[u32], triggers: &[u32]) -> Vec<(bool, u32)> {
    let mut all: Vec<(u32, bool, u32)> = solids.iter().enumerate().map(|(i, &r)| (r, false, i as u32)).collect();
    all.extend(triggers.iter().enumerate().map(|(i, &r)| (r, true, i as u32)));
    all.sort_unstable();
    all.into_iter().map(|(_, t, i)| (t, i)).collect()
}

impl Creation {
    pub(super) fn rank(solids: &[CreationKey], triggers: &[CreationKey]) -> Creation {
        let pre = |keys: &[CreationKey]| keys.iter().map(CreationKey::pre_order).collect::<Vec<_>>();
        let (solids_r, triggers_r) = ranks(solids, triggers);
        let (instantiate_solids, instantiate_triggers) = ranks(&pre(solids), &pre(triggers));
        Creation { solids: solids_r, triggers: triggers_r, instantiate_solids, instantiate_triggers }
    }

    /// `(is trigger, index)` in creation order.
    pub fn order(&self) -> Vec<(bool, u32)> {
        by_rank(&self.solids, &self.triggers)
    }

    /// `(is trigger, index)` in `Object.Instantiate`'s order; `None` without those ranks.
    pub fn instantiate_order(&self) -> Option<Vec<(bool, u32)>> {
        (self.instantiate_solids.len() == self.solids.len() && self.instantiate_triggers.len() == self.triggers.len())
            .then(|| by_rank(&self.instantiate_solids, &self.instantiate_triggers))
    }
}

/// The bake's keys of one prefab's kept parts, then every prefab's ranks. `RSF_BAKE_ORDER_DUMP=<file>`
/// writes `ord <id> solid|trigger <index> <CreationKey::describe> rank <r>` lines.
#[derive(Default)]
pub(super) struct CreationBake {
    solids: Vec<CreationKey>,
    triggers: Vec<CreationKey>,
    pub ranks: HashMap<u32, Creation>,
    dump: String,
}

impl CreationBake {
    pub fn solid(&mut self, key: CreationKey) {
        self.solids.push(key);
    }

    pub fn trigger(&mut self, key: CreationKey) {
        self.triggers.push(key);
    }

    /// Ranks the keys added since the last call under prefab `id`.
    pub fn finish(&mut self, id: u32) {
        let (solids, triggers) = (std::mem::take(&mut self.solids), std::mem::take(&mut self.triggers));
        if solids.is_empty() && triggers.is_empty() {
            return;
        }
        let c = Creation::rank(&solids, &triggers);
        if std::env::var_os("RSF_BAKE_ORDER_DUMP").is_some() {
            for (kind, keys, ranks) in [("solid", &solids, &c.solids), ("trigger", &triggers, &c.triggers)] {
                for (i, (k, r)) in keys.iter().zip(ranks).enumerate() {
                    self.dump += &format!("ord {id} {kind} {i} {} rank {r}\n", k.describe());
                }
            }
        }
        self.ranks.insert(id, c);
    }

    pub fn done(self) -> io::Result<HashMap<u32, Creation>> {
        if let Some(path) = std::env::var_os("RSF_BAKE_ORDER_DUMP") {
            std::fs::write(path, &self.dump)?;
        }
        Ok(self.ranks)
    }
}

impl ColliderLibrary {
    /// Prefab `id`'s creation ranks; `None` without the sidecar or the prefab.
    pub fn creation(&self, id: u32) -> Option<&Creation> {
        self.creation.get(&id)
    }

    /// Prefab `id`'s `(is trigger, index)` in creation order; solids then triggers in library order
    /// without ranks (or with ranks for other part counts: a stale sidecar).
    pub fn creation_order(&self, id: u32) -> Vec<(bool, u32)> {
        self.ranked(id, Creation::order)
    }

    /// `creation_order` as `Object.Instantiate` wakes a prefab's colliders (pre-order); `creation_order`'s
    /// fallbacks, and its post-order from a v1 sidecar.
    pub fn instantiate_order(&self, id: u32) -> Vec<(bool, u32)> {
        self.ranked(id, |c| c.instantiate_order().unwrap_or_else(|| c.order()))
    }

    fn ranked(&self, id: u32, order: impl Fn(&Creation) -> Vec<(bool, u32)>) -> Vec<(bool, u32)> {
        let (solids, triggers) = (self.prefab(id).map_or(0, <[_]>::len), self.triggers(id).len());
        match self.creation(id).filter(|c| c.solids.len() == solids && c.triggers.len() == triggers) {
            Some(c) => order(c),
            None => (0..solids as u32).map(|i| (false, i)).chain((0..triggers as u32).map(|i| (true, i))).collect(),
        }
    }

    pub fn creation_path(colliders: &std::path::Path) -> std::path::PathBuf {
        colliders.with_extension("ordr")
    }
}

pub(super) fn encode(build: &str, creation: &HashMap<u32, Creation>) -> Vec<u8> {
    let mut w = Vec::new();
    w.extend_from_slice(MAGIC);
    put_str(&mut w, build);
    let mut ids: Vec<u32> = creation.keys().copied().collect();
    ids.sort_unstable();
    put_u32(&mut w, ids.len() as u32);
    for id in ids {
        put_u32(&mut w, id);
        let c = &creation[&id];
        for list in [&c.solids, &c.triggers, &c.instantiate_solids, &c.instantiate_triggers] {
            put_list(&mut w, list);
        }
    }
    w
}

/// The sidecar's build and creation ranks.
pub(super) fn decode(bytes: &[u8]) -> io::Result<(String, HashMap<u32, Creation>)> {
    let mut r = Reader { bytes, at: 0 };
    let v2 = match r.take(8)? {
        m if m == MAGIC => true,
        m if m == MAGIC_V1 => false,
        _ => return Err(bad("not a creation-order sidecar (bad magic)")),
    };
    let build = r.string()?;
    let mut out = HashMap::new();
    for _ in 0..r.u32()? {
        let id = r.u32()?;
        let (solids, triggers) = (read_list(&mut r)?, read_list(&mut r)?);
        let (instantiate_solids, instantiate_triggers) =
            if v2 { (read_list(&mut r)?, read_list(&mut r)?) } else { (Vec::new(), Vec::new()) };
        out.insert(id, Creation { solids, triggers, instantiate_solids, instantiate_triggers });
    }
    if r.at != r.bytes.len() {
        return Err(bad("trailing bytes after the creation ranks"));
    }
    Ok((build, out))
}

#[cfg(test)]
mod tests {
    use super::*;

    // the climbable powerline pole's shape: children before their parent, siblings in order, volumes last
    #[test]
    fn post_order_then_late() -> io::Result<()> {
        let solids = [CreationKey::new(&[1], 1, false), CreationKey::new(&[1, 0], 1, false), CreationKey::new(&[0], 2, false)];
        let triggers = [CreationKey::new(&[0], 1, true), CreationKey::new(&[1, 1], 1, false)];
        let c = Creation::rank(&solids, &triggers);
        assert_eq!(c.order(), vec![(false, 2), (false, 1), (true, 1), (false, 0), (true, 0)]);
        assert_eq!(c.instantiate_order(), Some(vec![(false, 2), (false, 0), (false, 1), (true, 1), (true, 0)]));
        let (build, back) = decode(&encode("b", &HashMap::from([(7, c.clone())])))?;
        assert_eq!((build.as_str(), &back[&7]), ("b", &c));
        let v1 = Creation { instantiate_solids: Vec::new(), instantiate_triggers: Vec::new(), ..c };
        let mut bytes = MAGIC_V1.to_vec();
        put_str(&mut bytes, "b");
        put_u32(&mut bytes, 1);
        put_u32(&mut bytes, 7);
        put_list(&mut bytes, &v1.solids);
        put_list(&mut bytes, &v1.triggers);
        let (_, back) = decode(&bytes)?;
        assert_eq!((&back[&7], back[&7].instantiate_order()), (&v1, None));
        Ok(())
    }
}
