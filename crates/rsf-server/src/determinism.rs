//! Determinism tooling: the draw log (`rsf.randlog`, `rand::log`) and order canaries
//! (`rsf.canary`). A canary changes only what a correct port can't depend on: archetype and
//! resource ids (bevy's query order follows them), which entity index a spawn gets, and the
//! base of ours' fresh net ids (the replay remaps those). A replay whose numbers move under one
//! depends on such an order (`replay regress run --canary`; docs/net/REPLAY.md § Order canaries).

use std::path::PathBuf;

use bevy_ecs::prelude::*;

use crate::entity::NetIds;

/// `rsf.randlog <path>`, `rsf.randstack <frames>`, `rsf.canary <k=v,…>`.
#[derive(Debug, Clone, Default)]
pub struct DetermConvars {
    pub randlog: Option<PathBuf>,
    pub randstack: usize,
    pub canary: Canary,
}

impl DetermConvars {
    pub fn owns(k: &str) -> bool {
        matches!(k, "rsf.randlog" | "rsf.randstack" | "rsf.canary")
    }

    pub fn set(&mut self, k: &str, v: &str) -> Result<(), String> {
        match k {
            "rsf.randlog" => self.randlog = Some(v.into()),
            "rsf.randstack" => self.randstack = v.parse().map_err(|e| format!("{e}"))?,
            _ => self.canary = Canary::parse(v)?,
        }
        Ok(())
    }
}

/// `archetypes=N` (≤ 63 throwaway archetypes before any real one), `resources=N` (≤ 8
/// throwaway resources first), `entities=N` (N indices freed before the first real spawn, so
/// the first spawns get them in reverse), `uidbase=K` (ours' fresh net ids start K later).
/// Gotcha: bevy 0.20 buffers up to 128 freed indices locally before `alloc` can reuse them; a
/// `free_many` of more goes straight to the shared list, so `entities` + `archetypes` ≤ 128
/// reuses nothing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Canary {
    pub archetypes: u32,
    pub resources: u32,
    pub entities: u32,
    pub uidbase: u64,
}

impl Canary {
    pub fn parse(s: &str) -> Result<Self, String> {
        let mut c = Self::default();
        for kv in s.split(',').map(str::trim).filter(|kv| !kv.is_empty()) {
            let (k, v) = kv.split_once('=').ok_or(format!("canary: want k=v, got {kv}"))?;
            let n: u64 = v.parse().map_err(|e| format!("canary {k}: {e}"))?;
            match k {
                "archetypes" => c.archetypes = n.min(63) as u32,
                "resources" => c.resources = n.min(8) as u32,
                "entities" => c.entities = n as u32,
                "uidbase" => c.uidbase = n,
                _ => return Err(format!("canary: unknown {k}")),
            }
        }
        Ok(c)
    }

    pub fn is_off(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Component)]
struct Pad<const I: u8>;

#[derive(Resource)]
struct PadRes<const I: u8>;

/// The id-shifting half of `c`, on a fresh world: before anything else is inserted.
pub fn pad(world: &mut World, c: Canary) {
    if c.is_off() {
        return;
    }
    tracing::warn!("canary: {c:?} (order-dependence check, not a normal run)");
    macro_rules! res_pad {
        ($($i:literal)*) => { $( if $i < c.resources { world.insert_resource(PadRes::<$i>); } )* };
    }
    res_pad!(0 1 2 3 4 5 6 7);
    let mut spawned: Vec<Entity> = (1..=c.archetypes as u8).map(|mask| spawn_combo(world, mask)).collect();
    spawned.extend((0..c.entities).map(|_| world.spawn_empty().id()));
    // bevy reuses a freed batch first to last: descending makes the first spawns run backwards.
    spawned.sort_by(|a, b| b.cmp(a));
    let freed: Vec<Entity> = spawned.into_iter().filter_map(|e| world.despawn_no_free(e)).collect();
    world.entity_allocator_mut().free_many(&freed);
}

/// One entity with the `Pad<i>` set whose bits are `mask` (one archetype per mask).
fn spawn_combo(world: &mut World, mask: u8) -> Entity {
    let mut e = world.spawn_empty();
    macro_rules! bit {
        ($($i:literal)*) => { $( if mask & (1 << $i) != 0 { e.insert(Pad::<$i>); } )* };
    }
    bit!(0 1 2 3 4 5);
    e.id()
}

/// The net-id half of `c`, after startup has registered and reserved vanilla's ids.
pub fn shift_uids(world: &mut World, c: Canary) {
    if c.uidbase > 0 {
        world.resource_mut::<NetIds>().skip(c.uidbase);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_reverses_the_first_spawns() {
        let c = Canary::parse("archetypes=5, entities=4,uidbase=1000").unwrap();
        assert_eq!(c, Canary { archetypes: 5, resources: 0, entities: 4, uidbase: 1000 });
        assert!(Canary::parse("bogus=1").is_err());
        let mut w = World::new();
        pad(&mut w, Canary { entities: 300, resources: 2, ..c });
        let ids: Vec<u32> = (0..3).map(|_| w.spawn_empty().id().index_u32()).collect();
        assert!(ids.windows(2).all(|p| p[0] > p[1]), "{ids:?}");
    }
}
