//! port: IncrementalAABBTree.rotateTree — moves the leaf of the larger child nearest the smaller
//! child's centre under the smaller child (merged into a leaf there, or paired with one).

use super::Box3;
use super::incremental::{ITree, NONE, max3, min3};
use super::tree::LIMIT;

fn replace_with_last(list: &mut Vec<u32>, n: u32) {
    if let Some(i) = list.iter().position(|&x| x == n) {
        list.swap_remove(i);
    }
}

impl ITree {
    pub(crate) fn rotate(&mut self, node: u32, changed: &mut Vec<u32>, largest_in: u32, bounds: &[Box3], rotate_again: bool) {
        let childs = self.nodes[node as usize].childs;
        let smaller = childs[if largest_in == 0 { 1 } else { 0 }];
        let larger = childs[largest_in as usize];
        let s = self.nodes[smaller as usize];
        let center: [f32; 3] = std::array::from_fn(|k| s.max[k] + s.min[k]);
        let (mut rotate, mut largest) = (false, 0);
        let mut closest = self.nodes[larger as usize].childs[self.direction(larger, center, false, &mut rotate, &mut largest) as usize];
        while !self.is_leaf(closest) {
            closest = self.nodes[closest as usize].childs[self.direction(closest, center, false, &mut rotate, &mut largest) as usize];
        }
        replace_with_last(changed, closest);
        let parent = self.nodes[closest as usize].parent;
        let [c0, c1] = self.nodes[parent as usize].childs;
        let remaining = if c0 == closest { c1 } else { c0 };
        let remaining_leaf = self.is_leaf(remaining);
        let removed_pair = self.collapse(parent, closest);
        if remaining_leaf {
            replace_with_last(changed, remaining);
            changed.push(parent);
        }
        if self.nodes[parent as usize].parent != NONE {
            self.shrink_up(self.nodes[parent as usize].parent, bounds);
        }

        let mut rotation_node = NONE;
        let new_spot = if self.is_leaf(smaller) {
            smaller
        } else {
            let cn = self.nodes[closest as usize];
            let ccenter: [f32; 3] = std::array::from_fn(|k| cn.max[k] + cn.min[k]);
            (largest, rotate) = (0, false);
            let mut test_rotation = rotate_again;
            let dir = self.direction(smaller, ccenter, test_rotation, &mut rotate, &mut largest);
            if rotate && !self.is_leaf(self.nodes[smaller as usize].childs[largest as usize]) {
                rotation_node = smaller;
                test_rotation = false;
            }
            let mut spot = self.nodes[smaller as usize].childs[dir as usize];
            while !self.is_leaf(spot) {
                let dir = self.direction(spot, ccenter, test_rotation, &mut rotate, &mut largest);
                if rotation_node == NONE && rotate && !self.is_leaf(self.nodes[spot as usize].childs[largest as usize]) {
                    rotation_node = spot;
                    test_rotation = false;
                }
                spot = self.nodes[spot as usize].childs[dir as usize];
            }
            spot
        };

        let (spot_blk, closest_blk) = (self.nodes[new_spot as usize].childs[0], self.nodes[closest as usize].childs[0]);
        if self.blocks[spot_blk as usize].nb + self.blocks[closest_blk as usize].nb <= LIMIT {
            let src = self.blocks[closest_blk as usize];
            let dst = &mut self.blocks[spot_blk as usize];
            for &i in &src.idx[..src.nb as usize] {
                dst.idx[dst.nb as usize] = i;
                dst.nb += 1;
            }
            if !changed.contains(&new_spot) {
                changed.push(new_spot);
            }
            self.free_block(closest_blk);
            let cn = self.nodes[closest as usize];
            let sp = &mut self.nodes[new_spot as usize];
            sp.min = min3(sp.min, cn.min);
            sp.max = max3(sp.max, cn.max);
            self.grow_up(new_spot);
        } else {
            let child0 = self.alloc_pair();
            let child1 = child0 + 1;
            let (sp, cn) = (self.nodes[new_spot as usize], self.nodes[closest as usize]);
            self.nodes[child0 as usize] = super::incremental::INode { min: sp.min, max: sp.max, parent: new_spot, childs: [spot_blk, NONE] };
            self.nodes[child1 as usize] = super::incremental::INode { min: cn.min, max: cn.max, parent: new_spot, childs: [closest_blk, NONE] };
            let n = &mut self.nodes[new_spot as usize];
            n.childs = [child0, child1];
            n.min = min3(sp.min, cn.min);
            n.max = max3(sp.max, cn.max);
            self.grow_up(new_spot);
            replace_with_last(changed, new_spot);
            changed.extend([child0, child1]);
        }
        self.free_pair(removed_pair);
        if rotation_node != NONE {
            self.rotate(rotation_node, changed, largest, bounds, false);
        }
    }
}
