//! The dynamic colliders on a Rigidbody: PhysX's dynamic scene-query pruner (`pruner_aabb`), whose
//! state decides their order in a query (research/physics/query-order.md § Order model).

use std::sync::{Mutex, PoisonError};

use crate::math::{Aabb, Vec3};
use crate::pruner_aabb::{AabbPruner, Box3, Handle, sphere_sweep_box};

/// `PxSceneDesc::dynamicTreeRebuildRateHint` as Unity sets it (UnityPlayer.so 26139947 rodata 0x15be20).
const REBUILD_RATE_HINT: u32 = 100;

const UNRANKED: u32 = u32::MAX;

pub(crate) struct Bodies {
    inner: Mutex<Inner>,
}

struct Inner {
    pruner: AabbPruner,
    /// Bumped by every edit; `rank` is valid while `ranked` equals it.
    version: u64,
    ranked: u64,
    /// Per dynamic slot index, its place in the pruner's overlap order.
    rank: Vec<u32>,
}

impl Default for Bodies {
    fn default() -> Self {
        Bodies { inner: Mutex::new(Inner { pruner: AabbPruner::new(REBUILD_RATE_HINT), version: 1, ranked: 0, rank: Vec::new() }) }
    }
}

/// TODO(exact): PhysX's shape bounds (`Gu::computeBounds` of the geometry at its pose); ours is the collider's AABB.
fn bounds(aabb: &Aabb) -> Box3 {
    Box3::from(*aabb).inflated()
}

impl Bodies {
    fn edit(&mut self) -> &mut Inner {
        let inner = self.inner.get_mut().unwrap_or_else(PoisonError::into_inner);
        inner.version += 1;
        inner
    }

    /// PhysX:SceneQueryManager.addPrunerShape — the slot `index`'s collider joins the pruner.
    pub(crate) fn add(&mut self, index: u32, aabb: &Aabb) -> Handle {
        self.edit().pruner.add(bounds(aabb), u64::from(index))
    }

    /// PhysX:SceneQueryManager.markForUpdate — its new bounds land at the next flush.
    pub(crate) fn mark(&mut self, h: Handle, aabb: &Aabb) {
        self.edit().pruner.mark_dirty(h, bounds(aabb));
    }

    pub(crate) fn remove(&mut self, h: Handle) {
        self.edit().pruner.remove(h);
    }

    /// PhysX:SceneQueryManager.afterSync — once per simulation step.
    pub(crate) fn after_sync(&mut self) {
        self.edit().pruner.after_sync();
    }

    /// PhysX:SceneQueryManager.flushUpdates, this pruner's part: every scene query runs it first.
    pub(crate) fn flush(&self) {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner).pruner.flush_updates();
    }

    /// PhysX:AABBPruner.raycast / sweep (a sphere's pruner box when `radius` > 0), after the query's
    /// `flushUpdates`: `hit(slot index, distance)` in the pruner's order, which may shrink the distance.
    pub(crate) fn cast(&self, origin: Vec3, dir: Vec3, mut dist: f32, radius: f32, hit: impl FnMut(u64, &mut f32)) {
        let mut guard = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        guard.pruner.flush_updates();
        let (o, d) = ([origin.x, origin.y, origin.z], [dir.x, dir.y, dir.z]);
        if radius > 0.0 {
            let (centre, extents) = sphere_sweep_box(o, radius);
            guard.pruner.cast(centre, d, &mut dist, Some(extents), hit);
        } else {
            guard.pruner.cast(o, d, &mut dist, None, hit);
        }
    }

    /// Orders slot indices of body colliders as the pruner's overlap reports them, after its
    /// `flushUpdates` (which a query runs first).
    pub(crate) fn sort(&self, ids: &mut [u32]) {
        let mut guard = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        let inner = &mut *guard;
        inner.pruner.flush_updates();
        if inner.ranked != inner.version {
            inner.rank.fill(UNRANKED);
            let (rank, mut n) = (&mut inner.rank, 0u32);
            inner.pruner.visit(|payload| {
                let i = payload as usize;
                if rank.len() <= i {
                    rank.resize(i + 1, UNRANKED);
                }
                rank[i] = n;
                n += 1;
            });
            inner.ranked = inner.version;
        }
        let rank = &inner.rank;
        ids.sort_by_key(|&i| rank.get(i as usize).copied().unwrap_or(UNRANKED));
    }
}

#[cfg(test)]
mod tests {
    use crate::layers::{bit, layer};
    use crate::math::{Vec3, v3};
    use crate::pruner_aabb::AabbPruner;
    use crate::shape::{Collider, Geom, Volume};
    use crate::world::{PhysicsWorld, QueryFilter};

    fn ball(at: Vec3, owner: u64) -> Collider {
        Collider { geom: Geom::Sphere { center: at, radius: 0.5 }, layer: layer::PLAYER_SERVER, owner, px: None }
    }

    fn reference_order(p: &mut AabbPruner) -> Vec<u64> {
        p.flush_updates();
        let mut v = Vec::new();
        p.visit(|o| v.push(o));
        v
    }

    #[test]
    fn casts_meet_bodies_in_the_pruners_ray_order() {
        let w = PhysicsWorld::new(None, Vec::new());
        let f = QueryFilter::mask(bit(layer::PLAYER_SERVER));
        let mut reference = AabbPruner::new(super::REBUILD_RATE_HINT);
        let mut handles = Vec::new();
        for i in 0..60u64 {
            let c = ball(v3((i * 37 % 61) as f32 - 30.0, (i % 3) as f32 * 0.3, (i * 11 % 7) as f32 * 0.2), i + 1);
            reference.add(super::bounds(&c.geom.aabb()), i + 1);
            handles.push(w.add_dynamic_body(c));
            if i % 9 == 0 {
                w.dynamic_after_sync();
                reference.after_sync();
            }
        }
        reference.flush_updates();
        let (origin, dir) = ([-40.0, 0.3, 0.6], [1.0, 0.0, 0.0]);
        let mut want = Vec::new();
        reference.cast(origin, dir, &mut 100.0, None, |o, _| want.push(o));
        let mut hits = Vec::new();
        w.raycast_all(v3(origin[0], origin[1], origin[2]), v3(dir[0], dir[1], dir[2]), 100.0, &f, &mut hits);
        let got: Vec<u64> = hits.iter().map(|h| h.owner).collect();
        want.retain(|o| got.contains(o));
        assert!(got.len() > 10);
        assert_eq!(got, want);
    }

    #[test]
    fn statics_come_first_then_bodies_in_the_pruners_order_through_moves_removes_and_steps() {
        let w = PhysicsWorld::new(None, Vec::new());
        let f = QueryFilter::mask(bit(layer::PLAYER_SERVER));
        let all = Volume::Sphere { center: Vec3::ZERO, radius: 500.0 };
        let mut reference = AabbPruner::new(super::REBUILD_RATE_HINT);
        let mut handles = Vec::new();
        w.add_dynamic(ball(v3(3.0, 0.0, 0.0), 1000));
        for i in 0..40u64 {
            let at = v3((i * 37 % 101) as f32, 0.0, (i * 53 % 97) as f32 - 50.0);
            let c = ball(at, i + 1);
            let r = reference.add(super::bounds(&c.geom.aabb()), i + 1);
            handles.push((w.add_dynamic_body(c), r, i + 1));
            if i % 7 == 0 {
                w.dynamic_after_sync();
                reference.after_sync();
            }
        }
        w.add_dynamic(ball(v3(-3.0, 0.0, 0.0), 999));
        for step in 0..120u64 {
            let (h, r, o) = handles[(step * 13 % handles.len() as u64) as usize];
            let g = ball(v3((step % 90) as f32, 1.0, (step * 7 % 80) as f32 - 40.0), o).geom;
            reference.mark_dirty(r, super::bounds(&g.aabb()));
            assert!(w.set_dynamic_geom(h, g, None));
            if step % 17 == 5 {
                let (h, r, _) = handles.remove(0);
                w.remove_dynamic(h);
                reference.remove(r);
            }
            w.dynamic_after_sync();
            reference.after_sync();
            let mut want = vec![999, 1000];
            want.extend(reference_order(&mut reference));
            assert_eq!(w.overlap_owners_ordered(&all, &f), want, "step {step}");
        }
    }
}
