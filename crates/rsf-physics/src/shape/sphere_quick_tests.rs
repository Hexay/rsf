//! Oracle: wherever `decide` answers, GJK (`Geom::overlaps_gjk`) gives the same answer, on random
//! and on-the-boundary cases at world-scale coordinates.

use super::decide;
use crate::math::{Quat, Vec3, v3};
use crate::narrow::gjk::Obb;
use crate::shape::{Geom, Volume};

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }

    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next()
    }

    fn unit(&mut self) -> Vec3 {
        loop {
            let v = v3(self.range(-1.0, 1.0), self.range(-1.0, 1.0), self.range(-1.0, 1.0));
            let l = v.length();
            if l > 0.1 && l <= 1.0 {
                return v * (1.0 / l);
            }
        }
    }

    fn quat(&mut self) -> Quat {
        let (a, w) = (self.unit(), self.range(-1.0, 1.0));
        let s = (1.0 - w * w).sqrt();
        Quat { x: a.x * s, y: a.y * s, z: a.z * s, w }
    }

    fn base(&mut self) -> Vec3 {
        let k = [0.0, 100.0, 1000.0, 4000.0][(self.next() * 4.0) as usize % 4]; // as-ok: test rng index
        v3(self.range(-k, k), self.range(-50.0, 300.0), self.range(-k, k))
    }
}

/// GJK's answer, and whether `decide` answered (and agreed).
fn check(geom: &Geom, center: Vec3, radius: f32) -> bool {
    let gjk = geom.overlaps_gjk(&Volume::Sphere { center, radius });
    match decide(geom, center, radius) {
        Some(quick) => {
            assert_eq!(quick, gjk, "{geom:?} vs sphere {center:?} r {radius}");
            true
        }
        None => false,
    }
}

/// Offsets from the exact boundary: far, near, and inside the margin.
const DELTAS: [f32; 9] = [-0.5, -0.02, -1e-3, -1e-6, 0.0, 1e-6, 1e-3, 0.02, 0.5];

/// Even cases sit at a boundary offset, odd ones anywhere; returns (random cases decided, of).
fn run(mut case: impl FnMut(&mut Rng, f32) -> (Geom, Vec3, f32)) -> (usize, usize) {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let (mut decided, mut total) = (0, 0);
    for i in 0..40_000 {
        let random = i % 2 == 1;
        let delta = if random { rng.range(-40.0, 40.0) } else { DELTAS[(i / 2) % DELTAS.len()] };
        let (g, c, r) = case(&mut rng, delta);
        let answered = check(&g, c, r);
        if random {
            decided += usize::from(answered);
            total += 1;
        }
    }
    (decided, total)
}

fn mostly_decided((decided, total): (usize, usize)) {
    assert!(decided * 100 >= total * 99, "{decided}/{total} decided");
}

#[test]
fn sphere_sphere_always_decides_as_gjk() {
    let (decided, total) = run(|rng, delta| {
        let (c, r1, r2) = (rng.base(), rng.range(0.0, 3.0), rng.range(0.0, 40.0));
        let at = c + rng.unit() * (r1 + r2 + delta).max(0.0);
        (Geom::Sphere { center: c, radius: r1 }, at, r2)
    });
    assert_eq!(decided, total);
}

#[test]
fn sphere_capsule_agrees_with_gjk() {
    mostly_decided(run(|rng, delta| {
        let a = rng.base();
        let b = a + rng.unit() * rng.range(0.0, 2.0);
        let (rc, rv) = (rng.range(0.05, 1.0), rng.range(0.0, 40.0));
        let axis = b - a;
        let side = axis.cross(rng.unit()).normalize_or_zero();
        let side = if side == Vec3::ZERO { rng.unit() } else { side };
        let on = a + axis * rng.range(-0.3, 1.3);
        let at = on + side * (rc + rv + delta).max(0.0);
        (Geom::Capsule { a, b, radius: rc, physx: None }, at, rv)
    }));
}

#[test]
fn sphere_box_agrees_with_gjk() {
    mostly_decided(run(|rng, delta| {
        let obb = Obb { center: rng.base(), rotation: rng.quat(), half: v3(rng.range(0.01, 3.0), rng.range(0.01, 3.0), rng.range(0.01, 3.0)) };
        let rv = rng.range(0.0, 40.0);
        let face = (rng.next() * 3.0) as usize % 3; // as-ok: test rng index
        let mut local = v3(rng.range(-1.2, 1.2) * obb.half.x, rng.range(-1.2, 1.2) * obb.half.y, rng.range(-1.2, 1.2) * obb.half.z);
        let push = [obb.half.x, obb.half.y, obb.half.z][face] + (rv + delta).max(0.0);
        match face {
            0 => local.x = push,
            1 => local.y = push,
            _ => local.z = push,
        }
        let at = obb.center + obb.rotation.rotate(local);
        (Geom::Box(obb), at, rv)
    }));
}

#[test]
fn scaled_box_rotation_goes_to_gjk() {
    let obb = Obb { center: Vec3::ZERO, rotation: Quat { x: 1.0, y: 0.0, z: 0.0, w: 1.0 }, half: Vec3::ONE };
    assert_eq!(decide(&Geom::Box(obb), v3(10.0, 0.0, 0.0), 1.0), None);
}
