//! The convex hull of a mesh's vertices as planes, for `raycast_convex` where PhysX's cooked ones are not at hand.
//! TODO(exact): PhysX's cooker orders and rounds its planes its own way, merges near-coplanar faces and stops at 255
//! vertices.

use crate::math::Vec3;

/// `n · x + d <= 0` inside.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane {
    pub n: Vec3,
    pub d: f32,
}

type P = [f64; 3];

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: P, b: P) -> P {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn unit(a: P) -> Option<P> {
    let l = dot(a, a).sqrt();
    (l > 0.0).then(|| a.map(|c| c / l))
}

struct Face {
    v: [usize; 3],
    n: P,
    d: f64,
    /// Points in front of it, no other face holding them.
    outside: Vec<usize>,
}

impl Face {
    /// A face without area gets no normal: nothing lies in front of it, and it only closes the surface.
    fn new(points: &[P], v: [usize; 3]) -> Face {
        let [a, b, c] = v.map(|i| points[i]);
        let n = unit(cross(sub(b, a), sub(c, a))).unwrap_or([0.0; 3]);
        Face { v, n, d: -dot(n, a), outside: vec![] }
    }

    fn height(&self, p: P) -> f64 {
        dot(self.n, p) + self.d
    }
}

fn furthest(candidates: impl Iterator<Item = usize>, measure: impl Fn(usize) -> f64) -> Option<(usize, f64)> {
    candidates.map(|i| (i, measure(i))).max_by(|a, b| a.1.total_cmp(&b.1))
}

/// Four points spanning a volume, wound so that all faces look outwards; `None` for flat input.
fn tetrahedron(points: &[P], resolution: f64) -> Option<[[usize; 3]; 4]> {
    let all = || 0..points.len();
    let (a, _) = furthest(all(), |i| points[i][0])?;
    let far = |(i, distance): (usize, f64)| (distance > resolution).then_some(i);
    let b = far(furthest(all(), |i| dot(sub(points[i], points[a]), sub(points[i], points[a])).sqrt())?)?;
    let along = unit(sub(points[b], points[a]))?;
    let aside = |i: usize| cross(sub(points[i], points[a]), along);
    let c = far(furthest(all(), |i| dot(aside(i), aside(i)).sqrt())?)?;
    let base = Face::new(points, [a, b, c]);
    let d = far(furthest(all(), |i| base.height(points[i]).abs())?)?;
    let (b, c) = if base.height(points[d]) > 0.0 { (c, b) } else { (b, c) };
    Some([[a, b, c], [a, d, b], [b, d, c], [c, d, a]])
}

/// Quickhull over the vertices; empty for flat input, which PhysX does not cook either.
pub(super) fn planes_of(vertices: &[Vec3]) -> Vec<Plane> {
    let points: Vec<P> = vertices.iter().map(|v| [f64::from(v.x), f64::from(v.y), f64::from(v.z)]).collect();
    let largest = points.iter().flatten().fold(0.0f64, |m, c| m.max(c.abs()));
    // the f32 vertices' own resolution: a point closer to a face than this is on it
    let resolution = largest * f64::from(f32::EPSILON);
    let Some(first) = tetrahedron(&points, resolution) else { return vec![] };
    let mut faces: Vec<Face> = first.map(|v| Face::new(&points, v)).into();
    let assign = |faces: &mut [Face], i: usize| {
        if let Some(f) = faces.iter_mut().find(|f| f.height(points[i]) > resolution) {
            f.outside.push(i);
        }
    };
    (0..points.len()).for_each(|i| assign(&mut faces, i));
    while let Some(at) = faces.iter().position(|f| !f.outside.is_empty()) {
        let Some((apex, _)) = furthest(faces[at].outside.iter().copied(), |i| faces[at].height(points[i])) else { break };
        let (seen, kept): (Vec<Face>, Vec<Face>) = faces.into_iter().partition(|f| f.height(points[apex]) > resolution);
        let edges: Vec<[usize; 2]> = seen.iter().flat_map(|f| [[f.v[0], f.v[1]], [f.v[1], f.v[2]], [f.v[2], f.v[0]]]).collect();
        let horizon = edges.iter().filter(|[u, v]| !edges.contains(&[*v, *u]));
        let mut fresh: Vec<Face> = horizon.map(|&[u, v]| Face::new(&points, [u, v, apex])).collect();
        seen.iter().flat_map(|f| &f.outside).filter(|&&i| i != apex).for_each(|&i| assign(&mut fresh, i));
        faces = kept;
        faces.append(&mut fresh);
    }
    let mut planes: Vec<Plane> = vec![];
    for f in faces.iter().filter(|f| f.n != [0.0; 3]) {
        // through the outermost vertex, so that no rounding cuts one off
        let reach = points.iter().map(|&p| dot(f.n, p)).fold(f64::MIN, f64::max);
        let [x, y, z] = f.n.map(|c| c as f32);
        let plane = Plane { n: Vec3 { x, y, z }, d: -reach as f32 };
        if !planes.contains(&plane) {
            planes.push(plane);
        }
    }
    planes
}
