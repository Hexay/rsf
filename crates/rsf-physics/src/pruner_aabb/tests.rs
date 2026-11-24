use super::{AabbPruner, Box3, Handle};

struct Lcg(u64);

impl Lcg {
    fn f(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
}

fn boxed(r: &mut Lcg) -> Box3 {
    let c = [r.f() * 200.0, r.f() * 20.0, r.f() * 200.0];
    let h = [0.2 + r.f(), 0.2 + r.f(), 0.2 + r.f()];
    Box3 { min: std::array::from_fn(|k| c[k] - h[k]), max: std::array::from_fn(|k| c[k] + h[k]) }
}

fn order(p: &mut AabbPruner) -> Vec<u64> {
    p.flush_updates();
    let mut v = Vec::new();
    p.visit(|x| v.push(x));
    v
}

#[test]
fn every_object_visited_once_through_churn() {
    let (mut r, mut p) = (Lcg(7), AabbPruner::new(100));
    let mut live: Vec<(Handle, u64)> = Vec::new();
    for step in 0..2000u64 {
        match (r.f() * 10.0) as u32 {
            0..=3 => live.push((p.add(boxed(&mut r), step), step)),
            4 if !live.is_empty() => {
                let i = (r.f() * live.len() as f32) as usize % live.len();
                p.remove(live.swap_remove(i).0);
            }
            5..=7 if !live.is_empty() => {
                let i = (r.f() * live.len() as f32) as usize % live.len();
                p.mark_dirty(live[i].0, boxed(&mut r));
            }
            _ => p.after_sync(),
        }
        if step % 50 == 0 {
            let mut seen = order(&mut p);
            seen.sort_unstable();
            let mut want: Vec<u64> = live.iter().map(|l| l.1).collect();
            want.sort_unstable();
            assert_eq!(seen, want, "step {step}");
        }
    }
}

#[test]
fn adds_wait_in_the_bucket_until_a_rebuild_lands() {
    let (mut r, mut p) = (Lcg(3), AabbPruner::new(100));
    for i in 0..200 {
        p.add(boxed(&mut r), i);
    }
    p.flush_updates();
    assert!(p.tree.is_some() && p.bucket.len() == 0);
    p.add(boxed(&mut r), 999);
    assert_eq!(p.bucket.len(), 1);
    let mut steps = 0;
    while p.bucket.len() > 0 {
        p.after_sync();
        steps += 1;
        assert!(steps < 300);
    }
    // Prepare (its snapshot holds the new object), init, the build calls (fewer than the rate
    // on a first cycle: nodes above the per-call limit take a call each), new mapping, full
    // refit, last frame; that step's commit swaps the tree in.
    assert!((10..=110).contains(&steps), "{steps}");
}

#[test]
fn split_keeps_greater_half_first() {
    let mut p = AabbPruner::new(100);
    for i in 0..8u64 {
        let x = i as f32 * 10.0;
        p.add(Box3 { min: [x, 0.0, 0.0], max: [x + 1.0, 1.0, 1.0] }, i);
    }
    // One split on x at the middle (35.5): the greater half swapped to the front in scan order.
    assert_eq!(order(&mut p), vec![4, 5, 6, 7, 0, 1, 2, 3]);
}
