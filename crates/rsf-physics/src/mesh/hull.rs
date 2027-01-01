//! The convex hull of a mesh's vertices as planes, for `raycast_convex` where PhysX's cooked ones are not at hand.
//! TODO(exact): PhysX's cooker orders and rounds its planes its own way, merges near-coplanar faces and stops at 255
//! vertices.

use std::collections::{HashMap, HashSet};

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

/// What one hull took: points added, the largest surface, the edges of the faces taken away.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Work {
    pub rounds: usize,
    pub most_faces: usize,
    pub edges: usize,
}

/// The points in steps of 2^-36 of the largest coordinate: [`in_front`] then fits an i128.
fn on_grid(points: &[P], largest: f64) -> Vec<[i128; 3]> {
    let steps = 2f64.powi(36) / largest;
    points.iter().map(|p| p.map(|c| i128::from(rsf_cast::f64_i64((c * steps).round())))).collect()
}

/// Whether point `p` lies in front of face `v`, without rounding.
fn in_front(grid: &[[i128; 3]], v: [usize; 3], p: usize) -> bool {
    let from = |i: usize| [0, 1, 2].map(|k| grid[i][k] - grid[v[0]][k]);
    let ([ax, ay, az], [bx, by, bz], [px, py, pz]) = (from(v[1]), from(v[2]), from(p));
    (ay * bz - az * by) * px + (az * bx - ax * bz) * py + (ax * by - ay * bx) * pz > 0
}

/// Whether `edges` are one closed loop through each of its points once.
fn is_loop(edges: &[[usize; 2]]) -> bool {
    let next: HashMap<usize, usize> = edges.iter().map(|&[u, v]| (u, v)).collect();
    let Some(&[start, _]) = edges.first() else { return false };
    let mut at = start;
    let walked = edges.iter().take_while(|_| next.get(&at).is_some_and(|&v| { at = v; at != start })).count();
    next.len() == edges.len() && at == start && walked + 1 == edges.len()
}

/// The closed surface round all points, grown from `first`; `sees`: whether a point is in front of a face. `None` once
/// what a point sees has no single loop round it: near-coplanar points make a rounding `sees` contradict itself, and
/// the faces would multiply from there. With a loop each time it never has more than `2 * points - 4` faces.
fn surface(points: &[P], first: [[usize; 3]; 4], sees: impl Fn(&Face, usize) -> bool, work: &mut Work) -> Option<Vec<Face>> {
    let mut faces: Vec<Face> = first.map(|v| Face::new(points, v)).into();
    let assign = |faces: &mut [Face], i: usize| {
        if let Some(f) = faces.iter_mut().find(|f| sees(f, i)) {
            f.outside.push(i);
        }
    };
    (0..points.len()).for_each(|i| assign(&mut faces, i));
    while let Some(at) = faces.iter().position(|f| !f.outside.is_empty()) {
        let (apex, _) = furthest(faces[at].outside.iter().copied(), |i| faces[at].height(points[i]))?;
        let (seen, kept): (Vec<Face>, Vec<Face>) = faces.into_iter().partition(|f| sees(f, apex));
        let edges: Vec<[usize; 2]> = seen.iter().flat_map(|f| [[f.v[0], f.v[1]], [f.v[1], f.v[2]], [f.v[2], f.v[0]]]).collect();
        let known: HashSet<[usize; 2]> = edges.iter().copied().collect();
        let horizon: Vec<[usize; 2]> = edges.iter().copied().filter(|&[u, v]| !known.contains(&[v, u])).collect();
        if !is_loop(&horizon) {
            return None;
        }
        let mut fresh: Vec<Face> = horizon.iter().map(|&[u, v]| Face::new(points, [u, v, apex])).collect();
        seen.iter().flat_map(|f| &f.outside).filter(|&&i| i != apex).for_each(|&i| assign(&mut fresh, i));
        faces = kept;
        faces.append(&mut fresh);
        work.rounds += 1;
        work.edges += edges.len();
        work.most_faces = work.most_faces.max(faces.len());
    }
    Some(faces)
}

/// Quickhull over the vertices; empty for flat input, which PhysX does not cook either.
pub fn planes_of(vertices: &[Vec3]) -> (Vec<Plane>, Work) {
    let points: Vec<P> = vertices.iter().map(|v| [f64::from(v.x), f64::from(v.y), f64::from(v.z)]).collect();
    let largest = points.iter().flatten().fold(0.0f64, |m, c| m.max(c.abs()));
    // the f32 vertices' own resolution: a point closer to a face than this is on it
    let resolution = largest * f64::from(f32::EPSILON);
    let mut work = Work::default();
    let Some(first) = tetrahedron(&points, resolution) else { return (vec![], work) };
    let grid = on_grid(&points, largest);
    let faces = surface(&points, first, |f, i| f.height(points[i]) > resolution, &mut work)
        .or_else(|| surface(&points, first, |f, i| in_front(&grid, f.v, i), &mut work))
        .unwrap_or_default();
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
    (planes, work)
}
