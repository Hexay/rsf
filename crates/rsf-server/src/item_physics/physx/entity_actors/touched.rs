//! The entities a step's `sync_entities` has to look at: those whose Transform, skin or colliders were written since the
//! last one, and the few whose placement also hangs on something no component tick shows.

use bevy_ecs::change_detection::Tick;

use super::*;
use crate::base::slots::Child;
use crate::entity::child_colliders::BodyChild;
use crate::entity::net_cached::with_query;
use crate::item_physics::ItemBody;
use crate::entity::saved::Restored;
use crate::weapons::world_object::Parented;

/// A sphere body (`ItemBody`: a crate, a fireball) is a Rigidbody in vanilla, simulated by ours. A trigger-only prefab
/// (every BushEntity) has EntityTriggers and no EntityColliders.
type Colliding = (Or<(With<EntityColliders>, With<EntityTriggers>)>, Without<PhysxBody>, Without<ItemBody>);
type Written = Or<(Changed<Transform>, Changed<Networkable>, Changed<Skin>, Added<EntityColliders>, Added<EntityTriggers>, Added<BodyChild>)>;
type Relinked = Or<(Changed<Child>, Changed<Parented>, Added<Restored>)>;

/// Entity, prefab, position, rotation (euler), net id.
pub(super) type Row = (Entity, u32, Vec3, Vec3, u64);

fn row((e, n, t): (Entity, &Networkable, &Transform)) -> Row {
    (e, n.prefab_id, t.position.into(), t.rotation.into(), n.id.0)
}

/// A body child's Transform is parent-local: its placement goes by its world pose.
pub(super) fn child_key(pos: Vec3, q: Quat) -> (Vec3, Vec3) {
    (pos, rsf_physics::v3(q.x, q.y, q.z))
}

/// Whether `e`'s actors are what `sync_entities` would leave them as.
pub(in crate::item_physics::physx) fn in_place(world: &World, cells: &Cells, e: Entity) -> bool {
    let (Some(p), Ok(r)) = (cells.entities.get(&e), world.get_entity(e)) else { return false };
    let colliding = (r.contains::<EntityColliders>() || r.contains::<EntityTriggers>()) && !r.contains::<PhysxBody>() && !r.contains::<ItemBody>();
    let Some(t) = r.get::<Transform>().filter(|_| colliding) else { return false };
    let (pos, rot) = match r.contains::<BodyChild>() {
        true => {
            let (pos, q) = crate::entity::child_colliders::pose(world, e);
            child_key(pos, q)
        }
        false => (t.position.into(), t.rotation.into()),
    };
    p.pos == pos && p.rot == rot && p.same_colliders(world, e)
}

#[derive(Default)]
pub(in crate::item_physics::physx) struct Touched {
    seen: Tick,
    /// Had a body at the last sync: one that lost it since gets actors again.
    bodied: Vec<Entity>,
    /// Placed under a body or with a nested, turning or carved collider: compared every step.
    watched: EntityHashSet,
    kinematic: EntityHashSet,
    /// Whose parent may be another one since the last sync.
    relinked: Vec<Entity>,
    boats: EntityHashSet,
}

impl Touched {
    /// Every entity to compare with its placement; the first time all of them.
    pub(super) fn rows(&mut self, world: &mut World, first: bool) -> Vec<Row> {
        let since = std::mem::replace(&mut self.seen, world.increment_change_tick());
        let mut found: Vec<Entity> = std::mem::take(&mut self.bodied);
        self.bodied = with_query::<Entity, Or<(With<PhysxBody>, With<ItemBody>)>, _>(world, |q, w| q.iter(w).collect());
        if first {
            return with_query::<(Entity, &Networkable, &Transform), Colliding, _>(world, |q, w| q.iter(w).map(row).collect());
        }
        world.last_change_tick_scope(since, |world| {
            with_query::<Entity, (Colliding, Written), _>(world, |q, w| found.extend(q.iter(w)));
            self.relinked = with_query::<Entity, Relinked, _>(world, |q, w| q.iter(w).collect());
        });
        found.extend(&self.watched);
        found.extend(crate::deployable::signs::sculpture_mesh::carved(world));
        found.sort_unstable();
        found.dedup();
        with_query::<(Entity, &Networkable, &Transform), Colliding, _>(world, |q, w| found.iter().filter_map(|&e| q.get(w, e).ok()).map(row).collect())
    }

    pub(super) fn watch(&mut self, e: Entity) {
        self.watched.insert(e);
    }

    pub(super) fn placed(&mut self, e: Entity, p: &Placed) {
        if p.held.is_some() || p.turn.is_some() || p.marched.is_some() {
            self.watched.insert(e);
        }
        if matches!(p.actor, Actor::Kinematic(_)) {
            self.kinematic.insert(e);
        }
    }

    /// Placed entities whose actors a simulated body takes over, as `s.cells.entities` meets them: a car that started
    /// simulating takes its hierarchy's kinematic ones, a boat its children's, which would sit inside it
    /// (TODO(exact): vanilla's are its shapes).
    pub(super) fn taken(&mut self, world: &World, s: &Scene, boats: &EntityHashSet) -> Vec<Entity> {
        let of_cars: EntityHashSet = match s.cars.is_empty() {
            true => EntityHashSet::default(),
            false => self.kinematic.iter().copied().filter(|&e| in_simulated_car(s, crate::vehicle::car_body_live::car_above(world, e))).collect(),
        };
        let placed = &s.cells.entities;
        let mut taken: Vec<Entity> = match of_cars.len() {
            0 | 1 => of_cars.iter().copied().collect(),
            _ => placed.keys().copied().filter(|e| of_cars.contains(e)).collect(),
        };
        let carried = |e: Entity| crate::item_physics::physx::boat::carried(world, boats, e);
        if !boats.is_empty() && (self.boats != *boats || self.relinked.iter().any(|&e| carried(e))) {
            taken.extend(placed.iter().filter(|(e, p)| !matches!(p.actor, Actor::None) && carried(**e)).map(|(e, _)| *e));
        }
        self.boats.clone_from(boats);
        for e in &taken {
            self.kinematic.remove(e);
        }
        taken
    }

    /// Placed entities that have no colliders of their own any more, by net id.
    pub(super) fn gone(&mut self, world: &mut World, placed: &EntityHashMap<Placed>) -> Vec<(u64, Entity)> {
        // every colliding entity is placed by now: as many of each are the same ones
        let mut gone: Vec<(u64, Entity)> = with_query::<(Entity, &Networkable, &Transform), Colliding, _>(world, |q, w| {
            if q.iter(w).size_hint() == (placed.len(), Some(placed.len())) {
                return Vec::new();
            }
            placed.iter().filter(|&(&e, _)| q.get(w, e).is_err()).map(|(e, p)| (p.uid, *e)).collect()
        });
        gone.sort_unstable();
        for (_, e) in &gone {
            self.watched.remove(e);
            self.kinematic.remove(e);
        }
        gone
    }
}
