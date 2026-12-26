//! `Geom::overlaps` of a box against a box, beside PhysX's own (docs/physics/PHYSICS.md § API).
//! `OBB_TABLE=<path>` writes the cases of crates/rsf-physics/tests/data/obb_obb.txt.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};
use std::fmt::Write;

use rsf_physics::math::{Quat, Vec3, quat, v3};
use rsf_physics::{Geom, Obb, Volume};
use rsf_physx::dropped::{DROPPED_LAYER, scene_cfg};
use rsf_physx::query::{BoxAt, overlap_boxes};
use rsf_physx::{Shape, World};

const PAIRS: usize = 20_000;
/// Steps on each side of the distance where the answer flips.
const NEAR: i32 = 8;
const TABLE_ROWS: usize = 200;

struct Rng(u64);

impl Rng {
    fn unit(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u32 << 24) as f32
    }

    fn span(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }

    fn pick<T: Copy>(&mut self, of: &[T]) -> T {
        of[(self.unit() * of.len() as f32) as usize]
    }

    fn vec(&mut self, reach: f32) -> Vec3 {
        v3(self.span(-reach, reach), self.span(-reach, reach), self.span(-reach, reach))
    }

    fn rotation(&mut self) -> Quat {
        let turn = |angle: f32| quat(0.0, (angle * 0.5).sin(), 0.0, (angle * 0.5).cos());
        let q = match self.pick(&[0, 1, 2, 3, 4]) {
            0 => return Quat::IDENTITY,
            1 => turn(self.pick(&[1.0, 2.0, 3.0]) * FRAC_PI_2),
            2 => turn(self.pick(&[1.0, 3.0]) * FRAC_PI_4),
            3 => turn(self.span(-3.2, 3.2)),
            _ => quat(self.span(-1.0, 1.0), self.span(-1.0, 1.0), self.span(-1.0, 1.0), self.span(0.1, 1.0)),
        };
        let s = 1.0 / (q.x * q.x + q.y * q.y + q.z * q.z + q.w * q.w).sqrt();
        quat(q.x * s, q.y * s, q.z * s, q.w * s)
    }

    /// The check boxes of 10 cm, foundations, thin plates and anything between.
    fn half(&mut self) -> Vec3 {
        match self.pick(&[0, 1, 2, 3]) {
            0 => v3(0.05, 0.05, 0.05),
            1 => v3(1.5, self.pick(&[0.1, 1.55]), 1.5),
            2 => v3(self.span(0.5, 3.0), self.span(0.005, 0.05), self.span(0.5, 3.0)),
            _ => v3(self.span(0.05, 3.0), self.span(0.05, 3.0), self.span(0.05, 3.0)),
        }
    }

    fn obb(&mut self, center: Vec3) -> Obb {
        Obb { center, rotation: self.rotation(), half: self.half() }
    }

    /// Two boxes and the direction `b` moves away in: anywhere, or square to a face of `a`.
    fn pair(&mut self) -> (Obb, Obb, Vec3) {
        let reach = self.pick(&[0.0, 10.0, 500.0, 4000.0]);
        let center = self.vec(reach);
        let (a, b) = (self.obb(center), self.obb(center));
        let away = match self.pick(&[0, 1, 2, 3]) {
            0 => a.rotation.rotate(v3(1.0, 0.0, 0.0)),
            1 => a.rotation.rotate(v3(0.0, 1.0, 0.0)),
            _ => self.vec(1.0) + v3(0.0, 0.0, 1e-3),
        };
        (a, b, away * (1.0 / away.dot(away).sqrt()))
    }
}

fn at(o: &Obb) -> BoxAt {
    let (h, c, q) = (o.half, o.center, o.rotation);
    [h.x, h.y, h.z, c.x, c.y, c.z, q.x, q.y, q.z, q.w]
}

fn ours(query: &Obb, own: &Obb) -> bool {
    Geom::Box(*own).overlaps(&Volume::Box(*query))
}

#[derive(Default, Debug)]
struct Tally {
    cases: u32,
    overlaps: u32,
    order_matters: u32,
    wrong: u32,
}

impl Tally {
    /// Both argument orders; the library's answer with `a` as the query.
    fn compare(&mut self, a: &Obb, b: &Obb, table: &mut Vec<String>) -> bool {
        let (ab, ba) = (overlap_boxes(&at(a), &at(b)), overlap_boxes(&at(b), &at(a)));
        self.cases += 2;
        self.overlaps += u32::from(ab) + u32::from(ba);
        self.wrong += u32::from(ours(a, b) != ab) + u32::from(ours(b, a) != ba);
        if ab != ba {
            self.order_matters += 1;
            if table.len() < TABLE_ROWS {
                let mut row = String::new();
                for v in at(a).iter().chain(&at(b)) {
                    let _ = write!(row, "{:08x} ", v.to_bits());
                }
                table.push(format!("{row}{} {}", u8::from(ab), u8::from(ba)));
            }
        }
        ab
    }
}

fn moved(b: &Obb, by: Vec3) -> Obb {
    Obb { center: b.center + by, ..*b }
}

/// The two neighbouring distances between which the library's answer flips, and the step around them.
fn flip(a: &Obb, b: &Obb, away: Vec3, mut visit: impl FnMut(&Obb) -> bool) -> (f32, f32) {
    let (mut inside, mut outside) = (0.0f32, 12.0f32);
    for _ in 0..30 {
        let mid = 0.5 * (inside + outside);
        if visit(&moved(b, away * mid)) { inside = mid } else { outside = mid }
    }
    let largest = [a.center.x, a.center.y, a.center.z, outside].map(f32::abs).into_iter().fold(0.0, f32::max);
    (outside, largest * f32::EPSILON * 0.5)
}

#[test]
fn a_box_overlaps_a_box_where_the_library_says_so() {
    let (mut rng, mut tally, mut table) = (Rng(0x9e37_79b9_7f4a_7c15), Tally::default(), Vec::new());
    for _ in 0..PAIRS {
        let (a, b, away) = rng.pair();
        assert!(tally.compare(&a, &b, &mut table), "one centre: {a:?} {b:?}");
        let (edge, step) = flip(&a, &b, away, |b| tally.compare(&a, b, &mut table));
        for k in -NEAR..=NEAR {
            tally.compare(&a, &moved(&b, away * (edge + k as f32 * step)), &mut table);
        }
    }
    println!("{tally:?}");
    if let Ok(path) = std::env::var("OBB_TABLE") {
        std::fs::write(path, table.join("\n") + "\n").unwrap();
    }
    assert_eq!(tally.wrong, 0, "{tally:?}");
    assert!(tally.order_matters > 0, "no case tells the argument orders apart: {tally:?}");
}

/// The same through `PxScene::overlap`: which box a scene query passes first.
#[test]
fn a_scene_query_passes_its_own_box_first() {
    let mut world = World::new(&scene_cfg([u32::MAX; 32])).unwrap();
    let (mut rng, mut tally) = (Rng(0x2545_f491_4f6c_dd1d), Tally::default());
    for _ in 0..PAIRS / 10 {
        let (query, own, away) = rng.pair();
        let (edge, step) = flip(&query, &own, away, |own| overlap_boxes(&at(&query), &at(own)));
        for k in -NEAR..=NEAR {
            let own = moved(&own, away * (edge + k as f32 * step));
            let (h, c, q) = (own.half, own.center, own.rotation);
            let mut shape = Shape::new(Shape::BOX, h.x, h.y, h.z);
            shape.layer = DROPPED_LAYER;
            let id = world.add_static([c.x, c.y, c.z, q.x, q.y, q.z, q.w], &[shape]).unwrap();
            let pose = world.static_info(id).unwrap();
            let own = Obb { center: v3(pose[0], pose[1], pose[2]), rotation: quat(pose[3], pose[4], pose[5], pose[6]), half: h };
            let hit = world.check_box(&at(&query));
            world.remove_static(id);
            tally.cases += 1;
            tally.overlaps += u32::from(hit);
            tally.wrong += u32::from(ours(&query, &own) != hit);
            tally.order_matters += u32::from(ours(&own, &query) != hit);
        }
    }
    println!("{tally:?}");
    assert_eq!(tally.wrong, 0, "{tally:?}");
    assert!(tally.order_matters > 0, "no case tells the argument orders apart: {tally:?}");
}
