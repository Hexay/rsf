//! PhysX's box against box overlap: `Gu::intersectOBBOBB` with its nine edge axes.

use super::gjk::Obb;
use crate::math::Vec3;
use crate::math::physx::mat33_padded;

const PARALLEL: f32 = 1e-6;

/// `a` is the query's box: `PxScene::overlap` passes it first, and at a touch the order decides.
pub(crate) fn intersect(a: &Obb, b: &Obb) -> bool {
    let (ea, eb) = (array(a.half), array(b.half));
    let (ra, rb) = (mat33_padded(a.rotation), mat33_padded(b.rotation));
    let v = b.center - a.center;
    let t = ra.map(|axis| v.dot(axis));
    let r = ra.map(|x| rb.map(|y| x.dot(y)));
    let fr = r.map(|row| row.map(|c| PARALLEL + c.abs()));

    let past_a = |i: usize| t[i].abs() > ea[i] + (eb[0] * fr[i][0] + eb[1] * fr[i][1] + eb[2] * fr[i][2]);
    let past_b = |k: usize| {
        let along = (t[0] * r[0][k] + t[1] * r[1][k] + t[2] * r[2][k]).abs();
        along > ea[0] * fr[0][k] + ea[1] * fr[1][k] + ea[2] * fr[2][k] + eb[k]
    };
    let past_edges = |i: usize, k: usize| {
        let (i1, i2) = others(i);
        let (k1, k2) = others(k);
        let reach_a = ea[i1] * fr[i2][k] + ea[i2] * fr[i1][k];
        let reach_b = eb[k1] * fr[i][k2] + eb[k2] * fr[i][k1];
        (t[i2] * r[i1][k] - t[i1] * r[i2][k]).abs() > reach_a + reach_b
    };
    !(0..3).any(past_a) && !(0..3).any(past_b) && !(0..3).any(|i| (0..3).any(|k| past_edges(i, k)))
}

fn others(i: usize) -> (usize, usize) {
    ((i + 1) % 3, (i + 2) % 3)
}

fn array(v: Vec3) -> [f32; 3] {
    [v.x, v.y, v.z]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{Quat, v3};
    use crate::shape::{Geom, Volume};

    /// A planter's centre check, half sunk into the top of an upgraded foundation far from the origin.
    #[test]
    #[allow(clippy::approx_constant)] // vanilla's own floats
    fn a_small_box_sunk_into_a_foundation_far_out_overlaps_it() {
        let check = Obb {
            center: v3(-260.0, 3.558_413, 436.0),
            rotation: Quat { x: 3.090_862e-8, y: 0.707_106_7, z: 0.707_106_8, w: -3.090_861_6e-8 },
            half: v3(0.05, 0.05, 0.05),
        };
        for rotation in [Quat::IDENTITY, Quat { x: 0.0, y: 1.0, z: 0.0, w: -4.371_139e-8 }] {
            let foundation = Obb {
                center: v3(-260.0, 3.458_413_1, 436.0) + rotation.rotate(v3(-0.000_230_789_18, -1.450_805_9, -0.000_229_120_25)),
                rotation,
                half: v3(1.599_933_6, 1.549_873_6, 1.599_932_4),
            };
            assert!(Geom::Box(foundation).overlaps(&Volume::Box(check)), "{rotation:?}");
        }
    }

    #[test]
    fn a_gap_on_a_face_or_an_edge_separates() {
        let unit = |center, rotation| Obb { center, rotation, half: Vec3::ONE };
        let still = unit(Vec3::ZERO, Quat::IDENTITY);
        assert!(intersect(&still, &unit(v3(1.99, 0.0, 0.0), Quat::IDENTITY)));
        assert!(!intersect(&still, &unit(v3(2.01, 0.0, 0.0), Quat::IDENTITY)));
        // Ridge across ridge: only the cross product of the two (y) separates them.
        let turned = crate::math::unity::euler(0.0, 0.0, 45.0);
        let across = crate::math::unity::euler(45.0, 0.0, 0.0);
        let (a, b) = (unit(Vec3::ZERO, turned), |y| unit(v3(0.0, y, 0.0), across));
        assert!(intersect(&a, &b(2.82)));
        assert!(!intersect(&a, &b(2.84)));
    }
}
