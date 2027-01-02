//! port: b2RotateNodes (0x1f939e0), box2d v3.0: A's children B (c1) and C (c2); swap a child with a
//! grandchild on the other side when that shrinks the surface area. Leaf tests are `flags & LEAF`.

use super::{B2Node, B2Tree, ENLARGED, area, up, union};

/// A rotation: `out` (A's child on side `out_c1`) trades places with `inner`'s child `moved`
/// (side `moved_c1`); `inner` keeps `stay` and takes the box `union(out, stay)`.
struct Swap {
    out: i32,
    out_c1: bool,
    inner: i32,
    moved: i32,
    moved_c1: bool,
    stay: i32,
}

impl B2Tree {
    pub(super) fn rotate(&mut self, ia: i32) {
        let a = *self.node(ia);
        if a.is_leaf() {
            return;
        }
        let (ib, ic) = (a.c1, a.c2);
        let (b, c) = (*self.node(ib), *self.node(ic));
        let swap = |out: i32, out_c1: bool, inner: i32, moved_c1: bool| {
            let n = self.node(inner);
            let (moved, stay) = if moved_c1 { (n.c1, n.c2) } else { (n.c2, n.c1) };
            Swap { out, out_c1, inner, moved, moved_c1, stay }
        };
        let cost = |s: &Swap| area(union(self.node(s.out).bounds(), self.node(s.stay).bounds()));
        let pick = match (b.is_leaf(), c.is_leaf()) {
            (true, true) => None,
            (true, false) | (false, true) => {
                let (out, out_c1, inner) = if b.is_leaf() { (ib, true, ic) } else { (ic, false, ib) };
                let (first, second) = (swap(out, out_c1, inner, true), swap(out, out_c1, inner, false));
                let base = area(self.node(inner).bounds());
                let (c1, c2) = (cost(&first), cost(&second));
                if base < c1 && base < c2 {
                    None
                } else if c1 < c2 {
                    Some(first)
                } else {
                    Some(second)
                }
            }
            (false, false) => {
                let (area_b, area_c) = (area(b.bounds()), area(c.bounds()));
                let with = |out: &B2Node, stay: i32| area(union(out.bounds(), self.node(stay).bounds()));
                let costs = [area_b + with(&b, c.c2), area_b + with(&b, c.c1), area_c + with(&c, b.c2), area_c + with(&c, b.c1)];
                let (mut best, mut pick) = (area_b + area_c, 4);
                for (i, cost) in costs.into_iter().enumerate() {
                    if cost < best {
                        (best, pick) = (cost, i);
                    }
                }
                match pick {
                    0 | 1 => Some(swap(ib, true, ic, pick == 0)),
                    2 | 3 => Some(swap(ic, false, ib, pick == 2)),
                    _ => None,
                }
            }
        };
        if let Some(s) = pick {
            self.apply(ia, &s);
        }
    }

    fn apply(&mut self, ia: i32, s: &Swap) {
        let (out, stay, moved) = (*self.node(s.out), *self.node(s.stay), *self.node(s.moved));
        let a = self.node_mut(ia);
        if s.out_c1 { a.c1 = s.moved } else { a.c2 = s.moved }
        let inner = self.node_mut(s.inner);
        if s.moved_c1 { inner.c1 = s.out } else { inner.c2 = s.out }
        self.node_mut(s.out).parent = s.inner;
        self.node_mut(s.moved).parent = ia;
        let inner = self.node_mut(s.inner);
        (inner.min, inner.max) = union(out.bounds(), stay.bounds());
        inner.height = up(out.height, stay.height);
        inner.layers = out.layers | stay.layers;
        inner.flags |= (out.flags | stay.flags) & ENLARGED;
        let (ih, if_) = (inner.height, inner.flags);
        let a = self.node_mut(ia);
        a.height = up(ih, moved.height);
        a.flags |= (if_ | moved.flags) & ENLARGED;
    }
}
