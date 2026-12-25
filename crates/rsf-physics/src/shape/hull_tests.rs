//! Rays and sphere sweeps aimed into a convex hull hit it wherever in the world it stands, and every ray's answer is
//! vanilla's `raycast_convexMesh`'s, bit for bit (tools/unity-native `cr` lines; skipped without its build in out/).

use super::Geom;
use crate::math::physx::quat_normalized_seq;
use crate::math::{Quat, Vec3, v3};
use crate::mesh::TriMesh;
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::Arc;

const CASTS: usize = 8000;
const RADIUS: f32 = 0.5;
const REACH: f32 = 1200.0;
const ORACLE: &str = "../../out/unity-native/physx_oracle";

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

    fn sign(&mut self) -> f32 {
        if self.next() < 0.5 { -1.0 } else { 1.0 }
    }
}

/// A boat-like wedge, 8 m long, wound outwards.
fn wedge() -> Option<Arc<TriMesh>> {
    let verts = vec![v3(-1.2, 0.0, -4.0), v3(1.2, 0.0, -4.0), v3(1.2, 1.0, -4.0), v3(-1.2, 1.0, -4.0), v3(0.0, 0.1, 4.0), v3(0.0, 1.1, 4.0)];
    let faces = [0, 2, 1, 0, 3, 2, 4, 1, 5, 1, 2, 5, 4, 5, 0, 0, 5, 3, 3, 5, 2, 0, 1, 4];
    TriMesh::new(verts, &faces).map(Arc::new)
}

struct Cast {
    geom: Geom,
    position: Vec3,
    rotation: Quat,
    scale: Vec3,
    origin: Vec3,
    dir: Vec3,
}

/// `CASTS` casts at |x| = |z| = `coordinate` from 10 to 110 hull sizes away. Each aims at a point `depth` of the way
/// from the hull's centre to one of its corners.
fn casts(mesh: &Arc<TriMesh>, coordinate: f32, scale: Vec3, depth: [f32; 2]) -> Vec<Cast> {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let vertices = mesh.vertices();
    let centre = vertices.iter().fold(Vec3::ZERO, |s, &v| s + v) * (1.0 / vertices.len() as f32);
    let one = |_| {
        let position = v3(coordinate * rng.sign(), rng.range(-1.0, 30.0), coordinate * rng.sign());
        let rotation = rng.quat();
        let corner = vertices[(rng.next() * vertices.len() as f32) as usize]; // as-ok: test rng index
        let aim = rotation.rotate((centre + (corner - centre) * rng.range(depth[0], depth[1])).mul_elem(scale)) + position;
        let dir = rng.unit();
        let origin = aim - dir * (scale.x * rng.range(10.0, 110.0));
        let geom = Geom::Mesh { mesh: mesh.clone(), position, rotation, scale, convex: true };
        Cast { geom, position, rotation, scale, origin, dir }
    };
    (0..CASTS).map(one).collect()
}

fn hex(words: &[f32]) -> String {
    words.iter().map(|w| format!(" {:08x}", w.to_bits())).collect()
}

/// `hit distance point normal` as the oracle prints them.
fn ours(c: &Cast) -> String {
    let hit = c.geom.raycast(c.origin, c.dir, REACH, false);
    hit.map_or("0".to_string(), |h| "1".to_string() + &hex(&[h.t, h.point.x, h.point.y, h.point.z, h.normal.x, h.normal.y, h.normal.z]))
}

/// Vanilla's answers over the mesh's planes; `None` without an oracle build that knows `cr`.
fn vanilla(mesh: &TriMesh, casts: &[Cast]) -> Option<Vec<String>> {
    let planes = mesh.hull_planes();
    let planes = format!(" 7 {}", planes.len()) + &planes.iter().map(|p| hex(&[p.n.x, p.n.y, p.n.z, p.d])).collect::<String>() + "\n";
    let line = |c: &Cast| {
        // normalised as the actor's setGlobalPose does
        let q = quat_normalized_seq(c.rotation);
        let (p, s, o, d) = (c.position, c.scale, c.origin, c.dir);
        "cr".to_string() + &hex(&[q.x, q.y, q.z, q.w, p.x, p.y, p.z, s.x, s.y, s.z, o.x, o.y, o.z, d.x, d.y, d.z, REACH]) + &planes
    };
    let lines: String = casts.iter().map(line).collect();
    let mut child = Command::new(ORACLE).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().ok()?;
    let mut stdin = child.stdin.take()?;
    let writer = std::thread::spawn(move || stdin.write_all(lines.as_bytes()));
    let answers: Vec<String> = BufReader::new(child.stdout.take()?).lines().map_while(Result::ok).collect();
    writer.join().ok()?.ok()?;
    child.wait().ok()?;
    let fields = |a: &String| if a.starts_with("1 ") { a.split(' ').take(8).collect::<Vec<_>>().join(" ") } else { "0".to_string() };
    (answers.len() == casts.len() && !answers[0].starts_with('?')).then(|| answers.iter().map(fields).collect())
}

/// Rays that miss, and rays whose answer is not vanilla's.
fn compare(mesh: &TriMesh, casts: &[Cast]) -> (usize, Option<usize>) {
    let mine: Vec<String> = casts.iter().map(ours).collect();
    let differ = vanilla(mesh, casts).map(|theirs| mine.iter().zip(&theirs).filter(|(a, b)| a != b).count());
    (mine.iter().filter(|m| *m == "0").count(), differ)
}

#[test]
fn casts_at_a_hull_answer_as_vanilla_anywhere_in_the_world() -> Result<(), &'static str> {
    let mesh = wedge().ok_or("mesh")?;
    let mut wrong = 0;
    for scale in [Vec3::ONE, Vec3::ONE * 5.0, v3(1.5, 0.75, 1.25)] {
        for coordinate in [0.0, 250.0, 500.0, 1000.0, 1500.0, 2000.0] {
            let inside = casts(&mesh, coordinate, scale, [0.0, 0.7]);
            let spheres = inside.iter().filter(|c| c.geom.sweep_sphere_hit(RADIUS, c.origin, c.dir, REACH).is_none()).count();
            let (missed, differ) = compare(&mesh, &inside);
            let (missed_around, differ_around) = compare(&mesh, &casts(&mesh, coordinate, scale, [0.7, 2.0]));
            println!(
                "MISS scale {} |c| {coordinate:>4} of {CASTS}: rays {missed} spheres {spheres}, not vanilla's bits {differ:?}; around it: rays {missed_around}, not vanilla's bits {differ_around:?}",
                scale.x
            );
            wrong += missed + spheres + differ.unwrap_or(0) + differ_around.unwrap_or(0);
        }
    }
    assert_eq!(wrong, 0, "casts that missed the hull or answered otherwise than vanilla");
    Ok(())
}

#[test]
fn hull_planes_are_the_wedges_faces() -> Result<(), &'static str> {
    let mesh = wedge().ok_or("mesh")?;
    let planes = mesh.hull_planes();
    for i in 0..8 {
        let [a, b, c] = mesh.triangle(i);
        let n = (b - a).cross(c - a);
        let n = n * (1.0 / n.length());
        assert!(planes.iter().any(|p| (p.n - n).length() < 1e-6 && (p.d + n.dot(a)).abs() < 1e-6), "face {i} has no plane");
    }
    Ok(())
}

#[test]
fn hull_planes_hold_every_point_of_a_cloud_and_touch_it() -> Result<(), &'static str> {
    let mut rng = Rng(7);
    for n in [4u32, 5, 9, 40, 200] {
        // on a coarse grid, so that many points are coplanar, collinear or equal
        let cloud: Vec<Vec3> = (0..n).map(|_| rng.unit() * rng.range(1.0, 6.0)).map(|v| v3(v.x.round(), v.y.round(), v.z.round())).collect();
        let indices: Vec<u32> = (2..n).flat_map(|i| [0, 1, i]).collect();
        let mesh = TriMesh::new(cloud.clone(), &indices).ok_or("mesh")?;
        assert!(mesh.hull_planes().len() >= 4, "{n} points: no hull");
        for p in mesh.hull_planes() {
            let heights: Vec<f32> = cloud.iter().map(|v| p.n.dot(*v) + p.d).collect();
            assert!(heights.iter().all(|&h| h < 4e-6), "{n} points: one is cut off");
            assert!(heights.iter().filter(|&&h| h > -4e-6).count() >= 3, "{n} points: a plane is no face");
        }
    }
    Ok(())
}
