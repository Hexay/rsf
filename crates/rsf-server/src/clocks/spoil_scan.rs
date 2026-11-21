//! One holder kind's walk for `spoil::each_holder`, in the `(Entity, Ref<C>)` query's order.
//! Between archetype generations that order is the query's tables in a fixed order, rows in
//! table order; a table whose rows and change ticks show nothing new since the last walk
//! replays its food holders without touching a row.

use bevy_ecs::archetype::ArchetypeGeneration;
use bevy_ecs::change_detection::Tick;
use bevy_ecs::component::{ComponentId, StorageType};
use bevy_ecs::prelude::*;
use bevy_ecs::query::QueryState;
use bevy_ecs::storage::{Table, TableId};
use bevy_ecs::world::WorldId;

use crate::entity::net_cached::with_query;

/// `scanned`: the world's change tick at the last walk; a component changed before it is as
/// read then (one changed in that very tick is read again). `slots`: by holder entity index.
#[derive(Debug, Clone, Default)]
pub struct Kind {
    scanned: Option<Tick>,
    slots: Slots,
    tables: Option<Tables>,
}

/// Whether each holder index holds food (dense, so the walk past the rest stays cheap) and the
/// entity with its food uids.
#[derive(Debug, Clone, Default)]
struct Slots {
    food: Vec<bool>,
    at: Vec<(Option<Entity>, Vec<u64>)>,
}

/// The query's non-empty tables in walk order, as of the last walk under `generation`.
#[derive(Debug, Clone)]
struct Tables {
    world: WorldId,
    generation: ArchetypeGeneration,
    segs: Vec<Seg>,
}

/// A table's rows at the last walk and the food holders among them, in row order.
#[derive(Debug, Clone)]
struct Seg {
    id: TableId,
    rows: Vec<Entity>,
    food: Vec<Entity>,
}

impl Slots {
    /// `e` at its row: refilled by `fill` unless `read` and cached for `e`; whether it holds food.
    fn row(&mut self, e: Entity, read: bool, fill: impl FnOnce(&mut Vec<u64>)) -> bool {
        let i = e.index_u32() as usize;
        if read && !self.food.get(i).copied().unwrap_or(false) {
            return false;
        }
        if self.at.len() <= i {
            self.at.resize_with(i + 1, Default::default);
            self.food.resize(i + 1, false);
        }
        let slot = &mut self.at[i];
        if !read || slot.0 != Some(e) {
            slot.1.clear();
            fill(&mut slot.1);
            slot.0 = Some(e);
            self.food[i] = !slot.1.is_empty();
        }
        self.food[i]
    }

    fn uids(&self, e: Entity) -> &[u64] {
        &self.at[e.index_u32() as usize].1
    }
}

/// A holder's food uids, onto the list.
pub type Fill<'a, C> = &'a dyn Fn(&World, &C, &mut Vec<u64>);

fn ticks(t: &Table, id: ComponentId) -> impl Iterator<Item = Tick> + '_ {
    // SAFETY: read-only through `&World`; nothing writes the column meanwhile.
    t.get_changed_ticks_slice_for(id).unwrap_or_default().iter().map(|c| unsafe { *c.get() })
}

/// `each(holder, food uids)` for every `C` holder with food, in query order; `fill` lists a
/// holder's food uids.
pub fn scan<C: Component>(world: &mut World, k: &mut Kind, fill: Fill<C>, each: &mut dyn FnMut(Entity, &[u64])) {
    let now = world.read_change_tick();
    let scanned = k.scanned.replace(now);
    with_query::<(Entity, Ref<C>), (), _>(world, |q, w| {
        let id = w.component_id::<C>().filter(|_| C::STORAGE_TYPE == StorageType::Table);
        match (scanned, id, k.tables.as_mut()) {
            (Some(s), Some(id), Some(t)) if same_tables(q, w, t) => walk_tables(&*w, &mut k.slots, &mut t.segs, id, s, now, fill, each),
            _ => k.tables = walk_query(q, &*w, &mut k.slots, scanned, now, fill, each),
        }
    });
}

/// Whether the query still walks `t`'s tables: same world and generation, the same non-empty ones.
fn same_tables<C: Component>(q: &QueryState<(Entity, Ref<C>)>, w: &World, t: &Tables) -> bool {
    if t.world != w.id() || t.generation != w.archetypes().generation() {
        return false;
    }
    let tables = &w.storages().tables;
    let mut live = q.matched_tables().filter(|&id| tables.get(id).is_some_and(|t| !t.is_empty()));
    let mut seen = 0;
    let all = live.all(|id| {
        seen += 1;
        t.segs.iter().any(|s| s.id == id)
    });
    all && seen == t.segs.len()
}

#[allow(clippy::too_many_arguments)]
fn walk_tables<C: Component>(w: &World, slots: &mut Slots, segs: &mut [Seg], id: ComponentId, s: Tick, now: Tick, fill: Fill<C>, each: &mut dyn FnMut(Entity, &[u64])) {
    for seg in segs {
        let Some(t) = w.storages().tables.get(seg.id) else { continue };
        let fresh = ticks(t, id).fold(false, |any, c| any | !s.is_newer_than(c, now));
        if !fresh && t.entities() == seg.rows.as_slice() {
            seg.food.iter().for_each(|&e| each(e, slots.uids(e)));
            continue;
        }
        seg.rows.clear();
        seg.rows.extend_from_slice(t.entities());
        seg.food.clear();
        for (&e, c) in t.entities().iter().zip(ticks(t, id)) {
            if slots.row(e, s.is_newer_than(c, now), |out| w.get::<C>(e).into_iter().for_each(|c| fill(w, c, out))) {
                each(e, slots.uids(e));
                seg.food.push(e);
            }
        }
    }
}

/// The plain query walk; for a table-stored `C`, its tables in walk order with their food holders.
fn walk_query<C: Component>(q: &mut QueryState<(Entity, Ref<C>)>, w: &World, slots: &mut Slots, scanned: Option<Tick>, now: Tick, fill: Fill<C>, each: &mut dyn FnMut(Entity, &[u64])) -> Option<Tables> {
    let table = C::STORAGE_TYPE == StorageType::Table;
    let mut segs: Vec<Seg> = Vec::new();
    let mut left = 0;
    for (e, c) in q.iter(w) {
        if table && left == 0 {
            let Ok(at) = w.entities().get_spawned(e) else { return None };
            let rows = w.storages().tables.get(at.table_id).map_or(&[][..], |t| t.entities());
            left = rows.len();
            segs.push(Seg { id: at.table_id, rows: rows.to_vec(), food: Vec::new() });
        }
        left = left.saturating_sub(1);
        let read = scanned.is_some_and(|s| s.is_newer_than(c.last_changed(), now));
        if slots.row(e, read, |out| fill(w, &c, out)) {
            each(e, slots.uids(e));
            segs.last_mut().into_iter().for_each(|s| s.food.push(e));
        }
    }
    table.then(|| Tables { world: w.id(), generation: w.archetypes().generation(), segs })
}
