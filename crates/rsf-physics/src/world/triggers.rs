//! Trigger colliders (`library::triggers`): the map placements' in their own BVH, the entities'
//! in their own dynamic set. Casts and overlaps visit them only for a filter with `hit_triggers`.

use std::sync::{PoisonError, RwLock, RwLockReadGuard};

use super::dynamic::{DynamicHandle, DynamicSet};
use super::pruner::NodeTest;
use super::{ColliderRef, PhysicsWorld, QueryFilter, TriggerRef};
use crate::bvh::{Bvh, LayerMasks};
use crate::math::{Aabb, Vec3};
use crate::shape::{Collider, Geom, Owner, ShapeHit, Volume};

#[derive(Default)]
pub(super) struct Triggers {
    statics: Vec<Collider>,
    bvh: Option<(Bvh, LayerMasks)>,
    dynamic: RwLock<DynamicSet>,
}

impl Triggers {
    fn read(&self) -> RwLockReadGuard<'_, DynamicSet> {
        self.dynamic.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn write<R>(&self, f: impl FnOnce(&mut DynamicSet) -> R) -> R {
        f(&mut self.dynamic.write().unwrap_or_else(PoisonError::into_inner))
    }
}

impl PhysicsWorld {
    /// Sets the map placements' trigger colliders (owner 0).
    pub fn set_static_triggers(&mut self, statics: Vec<Collider>) {
        let boxes: Vec<Aabb> = statics.iter().map(|c| c.geom.aabb()).collect();
        self.triggers.bvh = (!boxes.is_empty()).then(|| {
            let bvh = Bvh::build(&boxes, 0.0);
            let masks = LayerMasks::new(&bvh, |i| crate::layers::bit(statics[i as usize].layer));
            (bvh, masks)
        });
        self.triggers.statics = statics;
    }

    pub fn static_triggers(&self) -> &[Collider] {
        &self.triggers.statics
    }

    pub fn static_trigger_count(&self) -> usize {
        self.triggers.statics.len()
    }

    pub fn add_trigger(&self, collider: Collider) -> DynamicHandle {
        self.triggers.write(|set| set.insert(collider, false))
    }

    pub fn set_trigger_geom(&self, handle: DynamicHandle, geom: Geom) -> bool {
        self.triggers.write(|set| set.set_geom(handle, geom, None))
    }

    pub fn set_trigger_owner(&self, handle: DynamicHandle, owner: Owner) -> bool {
        self.triggers.write(|set| set.set_owner(handle, owner))
    }

    pub fn remove_trigger(&self, handle: DynamicHandle) -> Option<Collider> {
        self.triggers.write(|set| set.remove(handle))
    }

    pub fn dynamic_trigger_count(&self) -> usize {
        self.triggers.read().len()
    }

    pub fn trigger(&self, t: TriggerRef) -> Option<Collider> {
        match t {
            TriggerRef::Static(i) => self.triggers.statics.get(i as usize).cloned(),
            TriggerRef::Dynamic(h) => self.triggers.read().get(h).cloned(),
        }
    }

    /// Every trigger the filter accepts near the ray, each with its narrow-phase hit.
    pub(super) fn cast_triggers(&self, filter: &QueryFilter, mut narrow: impl FnMut(&Collider) -> Option<ShapeHit>, origin: Vec3, dir: Vec3, reach: f32, radius: f32) -> Vec<(ColliderRef, ShapeHit, u8, u64)> {
        let mut out = Vec::new();
        if !filter.hit_triggers {
            return out;
        }
        if let Some((bvh, masks)) = &self.triggers.bvh {
            masks.ray(bvh, filter.mask, origin, dir, reach, radius, |i, _| {
                let c = &self.triggers.statics[i as usize];
                if filter.accepts(c.layer, c.owner)
                    && let Some(hit) = narrow(c)
                {
                    out.push((ColliderRef::Trigger(TriggerRef::Static(i)), hit, c.layer, c.owner));
                }
                None
            });
        }
        let set = self.triggers.read();
        for (h, c) in set.near_ray(origin, dir, reach, radius, filter.mask) {
            if filter.accepts(c.layer, c.owner)
                && let Some(hit) = narrow(c)
            {
                out.push((ColliderRef::Trigger(TriggerRef::Dynamic(h)), hit, c.layer, c.owner));
            }
        }
        out
    }

    /// `cast_triggers` for a box sweep: candidates by the swept bounds `query`.
    pub(super) fn sweep_triggers(&self, filter: &QueryFilter, query: &Aabb, mut narrow: impl FnMut(&Collider) -> Option<ShapeHit>) -> Vec<(ColliderRef, ShapeHit, u8, u64)> {
        let mut out = Vec::new();
        if !filter.hit_triggers {
            return out;
        }
        if let Some((bvh, masks)) = &self.triggers.bvh {
            masks.query(bvh, filter.mask, query, |i| {
                let c = &self.triggers.statics[i as usize];
                if filter.accepts(c.layer, c.owner)
                    && let Some(hit) = narrow(c)
                {
                    out.push((ColliderRef::Trigger(TriggerRef::Static(i)), hit, c.layer, c.owner));
                }
            });
        }
        for (h, c) in self.triggers.read().near_box(query, filter.mask) {
            if filter.accepts(c.layer, c.owner)
                && let Some(hit) = narrow(c)
            {
                out.push((ColliderRef::Trigger(TriggerRef::Dynamic(h)), hit, c.layer, c.owner));
            }
        }
        out
    }

    /// Calls `found` per trigger `volume` overlaps until it returns `true`; returns whether it did.
    pub(super) fn overlap_triggers(&self, volume: &Volume, test: &NodeTest, filter: &QueryFilter, found: &mut impl FnMut(ColliderRef) -> bool) -> bool {
        if !filter.hit_triggers {
            return false;
        }
        let query = test.lookup(volume);
        let mut stop = false;
        if let Some((bvh, masks)) = &self.triggers.bvh {
            masks.query(bvh, filter.mask, &query, |i| {
                let c = &self.triggers.statics[i as usize];
                if !stop && filter.accepts(c.layer, c.owner) && c.geom.overlaps(volume) && test.admits(c) {
                    stop = found(ColliderRef::Trigger(TriggerRef::Static(i)));
                }
            });
        }
        if stop {
            return true;
        }
        let set = self.triggers.read();
        set.near_box(&query, filter.mask)
            .into_iter()
            .any(|(h, c)| filter.accepts(c.layer, c.owner) && c.geom.overlaps(volume) && test.admits(c) && found(ColliderRef::Trigger(TriggerRef::Dynamic(h))))
    }
}
