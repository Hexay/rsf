//! Walks of a [`Bvh`] for some layers only.

use super::Bvh;
use crate::math::{Aabb, Vec3};

/// The layers of the items under each node of one [`Bvh`]: a walk for a mask passes over the nodes holding none of
/// them, which changes neither the order nor the reach of the items on its layers.
#[derive(Clone, Debug, Default)]
pub struct LayerMasks(Vec<i32>);

impl LayerMasks {
    /// `layers`: each item's layer bits (0: in no walk).
    pub fn new(bvh: &Bvh, layers: impl Fn(u32) -> i32) -> LayerMasks {
        let mut masks = vec![0; bvh.nodes.len()];
        // children sit behind their parent
        for (i, n) in bvh.nodes.iter().enumerate().rev() {
            let first = n.first as usize;
            masks[i] = match n.count as usize {
                0 => masks[first] | masks[first + 1],
                count => bvh.items[first..first + count].iter().fold(0, |m, &item| m | layers(item)),
            };
        }
        LayerMasks(masks)
    }

    fn sees(&self, mask: i32) -> impl Fn(u32) -> bool {
        move |node| self.0[node as usize] & mask != 0
    }

    /// [`Bvh::ray`] for the items on `mask`'s layers (and their leaves' other items).
    #[allow(clippy::too_many_arguments)]
    pub fn ray(&self, bvh: &Bvh, mask: i32, origin: Vec3, dir: Vec3, t_max: f32, inflate: f32, visit: impl FnMut(u32, f32) -> Option<f32>) {
        bvh.ray_in(self.sees(mask), origin, dir, t_max, inflate, visit);
    }

    /// [`Bvh::query`] for the items on `mask`'s layers (and their leaves' other items).
    pub fn query(&self, bvh: &Bvh, mask: i32, query: &Aabb, visit: impl FnMut(u32)) {
        bvh.query_in(self.sees(mask), query, visit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::v3;

    #[test]
    fn masked_walks_give_the_layers_items_in_the_unmasked_order() {
        let boxes: Vec<Aabb> = (0..500u32)
            .map(|i| {
                let at = |k: u32| (i.wrapping_mul(k) % 97) as f32;
                Aabb::from_center_half(v3(at(31), at(57), at(83)), v3(3.0, 2.0, 4.0))
            })
            .collect();
        let bvh = Bvh::build(&boxes, 0.0);
        let layer = |i: u32| if i < 40 { 1 << (i % 3) } else { 8 };
        let masks = LayerMasks::new(&bvh, layer);
        let (from, dir) = (v3(-5.0, 40.0, 45.0), v3(0.8, 0.1, 0.05));
        for mask in [1, 2, 6, 8, 15] {
            let (mut all, mut seen, mut visited) = (Vec::new(), Vec::new(), 0);
            let on = |i: u32| layer(i) & mask != 0;
            bvh.ray(from, dir, 200.0, 1.0, |i, _| {
                all.extend(on(i).then_some(i));
                on(i).then_some(120.0)
            });
            masks.ray(&bvh, mask, from, dir, 200.0, 1.0, |i, _| {
                visited += 1;
                seen.extend(on(i).then_some(i));
                on(i).then_some(120.0)
            });
            assert_eq!(seen, all, "ray, mask {mask}");
            let near = Aabb::from_center_half(v3(50.0, 50.0, 50.0), v3(30.0, 30.0, 30.0));
            all.clear();
            seen.clear();
            bvh.query(&near, |i| all.extend(on(i).then_some(i)));
            masks.query(&bvh, mask, &near, |i| seen.extend(on(i).then_some(i)));
            assert_eq!(seen, all, "query, mask {mask}");
            assert!(!all.is_empty() && (mask & 8 != 0 || visited < 200), "mask {mask}: {} of {visited}", all.len());
        }
        masks.query(&bvh, 16, &Aabb::from_center_half(Vec3::ZERO, v3(1e3, 1e3, 1e3)), |i| panic!("item {i}"));
    }
}
