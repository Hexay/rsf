//! Which entities a volume touches: `overlap_owners`, and a per-caller cache of it for triggers
//! that ask every frame from the same place (turret `TargetTrigger`s).

use super::{PhysicsWorld, QueryFilter};
use crate::math::Vec3;
use crate::shape::{Collider, Owner, Volume};

/// One caller's last sphere `overlap_owners`; reused while the sphere, filter, world and every
/// grid cell under it are unchanged (`DynamicSet::region_stamp`; statics never change).
#[derive(Clone, Debug, Default)]
pub struct OwnersCache {
    key: Option<([u32; 4], QueryFilter, u64, u64)>,
    owners: Vec<Owner>,
}

impl PhysicsWorld {
    /// The non-zero owners of the colliders `overlap` lists for `volume`, each once, unordered,
    /// without walking the statics when none has an owner (terrain and water have none).
    pub fn overlap_owners(&self, volume: &Volume, filter: &QueryFilter) -> Vec<Owner> {
        self.count_query();
        let query = volume.aabb();
        let mut out = Vec::new();
        // Owners found so far, hashed once there are many (a big base in a blast).
        let mut many: Option<rustc_hash::FxHashSet<Owner>> = None;
        let mut visit = |c: &Collider| {
            if c.owner == 0 || !filter.accepts(c.layer, c.owner) {
                return;
            }
            let found = many.as_ref().map_or_else(|| out.contains(&c.owner), |s| s.contains(&c.owner));
            if found || !c.geom.overlaps(volume) {
                return;
            }
            out.push(c.owner);
            match &mut many {
                Some(s) => {
                    s.insert(c.owner);
                }
                None if out.len() > 32 => many = Some(out.iter().copied().collect()),
                None => {}
            }
        };
        if self.owned_statics && filter.mask & self.static_layers != 0 {
            self.static_bvh.query(&query, |i| visit(&self.statics[i as usize]));
        }
        self.read_dynamic().for_each_near(&query, filter.mask, visit);
        out
    }

    /// The non-zero owners `overlap` lists for `volume`, each once at its first collider: the static
    /// pruner's (map statics, entity colliders off a Rigidbody) by owner (TODO(exact): Unity's
    /// BVHPruner order), then the dynamic pruner's in its overlap order.
    pub fn overlap_owners_ordered(&self, volume: &Volume, filter: &QueryFilter) -> Vec<Owner> {
        self.count_query();
        let query = volume.aabb();
        let keep = |c: &Collider| c.owner != 0 && filter.accepts(c.layer, c.owner) && c.geom.overlaps(volume);
        let mut out = Vec::new();
        if self.owned_statics && filter.mask & self.static_layers != 0 {
            self.static_bvh.query(&query, |i| {
                let c = &self.statics[i as usize];
                if keep(c) {
                    out.push(c.owner);
                }
            });
        }
        let dynamic = self.read_dynamic();
        let near = dynamic.near_box(&query, filter.mask);
        let split = near.partition_point(|&(h, _)| !dynamic.on_body(h));
        out.extend(near[..split].iter().filter(|(_, c)| keep(c)).map(|(_, c)| c.owner));
        out.sort_unstable();
        out.dedup();
        let statics = out.len();
        for (_, c) in &near[split..] {
            if keep(c) && out[..statics].binary_search(&c.owner).is_err() && !out[statics..].contains(&c.owner) {
                out.push(c.owner);
            }
        }
        out
    }

    /// `overlap_owners` of a sphere through `cache`, sorted (still one query for `query_count`).
    pub fn overlap_owners_cached<'c>(&self, center: Vec3, radius: f32, filter: &QueryFilter, cache: &'c mut OwnersCache) -> &'c [Owner] {
        let volume = Volume::Sphere { center, radius };
        let stamp = self.read_dynamic().region_stamp(&volume.aabb());
        let key = ([center.x.to_bits(), center.y.to_bits(), center.z.to_bits(), radius.to_bits()], *filter, self.id, stamp);
        if cache.key == Some(key) {
            self.count_query();
        } else {
            cache.owners = self.overlap_owners(&volume, filter);
            cache.owners.sort_unstable();
            cache.key = Some(key);
        }
        &cache.owners
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layers::{bit, layer};
    use crate::math::v3;
    use crate::shape::Geom;

    fn ball(x: f32, owner: Owner) -> Collider {
        Collider { geom: Geom::Sphere { center: v3(x, 0.0, 0.0), radius: 0.5 }, layer: layer::PLAYER_SERVER, owner, px: None }
    }

    #[test]
    fn the_cache_follows_every_change_under_the_sphere_and_only_those() {
        let w = PhysicsWorld::new(None, Vec::new());
        let f = QueryFilter::mask(bit(layer::PLAYER_SERVER));
        let mut cache = OwnersCache::default();
        let at = Vec3::ZERO;
        let mut cached = |w: &PhysicsWorld| {
            let got = w.overlap_owners_cached(at, 10.0, &f, &mut cache).to_vec();
            let mut fresh = w.overlap_owners(&Volume::Sphere { center: at, radius: 10.0 }, &f);
            fresh.sort_unstable();
            assert_eq!(got, fresh);
            got
        };
        assert!(cached(&w).is_empty());
        let near = w.add_dynamic(ball(5.0, 1));
        let far = w.add_dynamic(ball(500.0, 2));
        assert_eq!(cached(&w), [1]);
        assert!(w.set_dynamic_geom(far, ball(9.8, 2).geom, None));
        assert_eq!(cached(&w), [1, 2]);
        assert!(w.set_dynamic_geom(near, ball(30.0, 1).geom, None));
        assert_eq!(cached(&w), [2]);
        w.remove_dynamic(far);
        assert!(cached(&w).is_empty());
        let queries = w.query_count();
        cached(&w);
        assert_eq!(w.query_count(), queries + 2, "a cache hit still counts as a query");
    }
}
