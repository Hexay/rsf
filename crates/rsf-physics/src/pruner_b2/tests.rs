use super::*;

fn check(t: &B2Tree, i: i32, parent: i32) -> (u16, i32) {
    let n = t.node(i);
    assert_eq!(n.parent, parent, "node {i}");
    assert_ne!(n.flags & ALLOCATED, 0, "node {i}");
    if n.is_leaf() {
        return (0, 1);
    }
    let ((h1, l1), (h2, l2)) = (check(t, n.c1, i), check(t, n.c2, i));
    assert_eq!(n.height, up(h1, h2), "node {i}");
    let (a, b) = (t.node(n.c1).bounds(), t.node(n.c2).bounds());
    let u = union(a, b);
    assert!((0..3).all(|k| n.min[k] <= u.0[k] && n.max[k] >= u.1[k]), "node {i} must hold its children");
    let below = t.node(n.c1).layers | t.node(n.c2).layers;
    assert_eq!(n.layers & below, below, "node {i} must know its leaves' layers");
    (n.height, l1 + l2)
}

#[test]
fn proxies_stay_reachable_through_creates_moves_destroys_and_growth() {
    let mut t = B2Tree::new(1);
    let mut live = Vec::new();
    let mut s = 0x1234_5678u32;
    let mut r = || {
        s ^= s << 13;
        s ^= s >> 17;
        s ^= s << 5;
        (s % 1000) as f32 / 10.0
    };
    let b = |r: &mut dyn FnMut() -> f32| {
        let (x, y, z, e) = (r(), r(), r(), r() / 20.0);
        ([x, y, z], [x + e, y + e, z + e])
    };
    for k in 0..2000 {
        match k % 5 {
            0..=2 => {
                let p = t.create_proxy(b(&mut r), k);
                t.set_layers(p, 1 << (k % 31));
                live.push(p);
            }
            3 if !live.is_empty() => {
                let p = live.swap_remove(r() as usize % live.len());
                t.destroy_proxy(p);
            }
            _ if !live.is_empty() => {
                let p = live[r() as usize % live.len()];
                t.move_proxy(p, b(&mut r));
            }
            _ => {}
        }
        assert_eq!(t.proxies as usize, live.len());
        if t.root != NULL {
            assert_eq!(check(&t, t.root, NULL).1 as usize, live.len());
        }
    }
    assert!(t.nodes.len() > 31, "the pool grew");
}
