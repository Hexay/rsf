//! `convex-query-check --install <server> --library L --answers A [--n N]`: random spheres, capsules, boxes and points
//! swept, overlapped and measured against every cooked hull, UnityPlayer.so's own functions (points: PhysX from source)
//! against `mesh::convex_query` bit for bit; then `PxScene::sweep` from source against its clipped sweep and against
//! `PhysicsWorld`'s queries with the library's hulls ("library") and without ("own"). Poses and scales are those of
//! vanilla's placed solid colliders (A: the `c` lines of tools/truth ConvexOracle.cs); a hull A does not place stands at
//! the origin, unscaled, and is counted apart.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

use rsf_physics::library::{ColliderLibrary, shipped_hulls};
use rsf_physics::math::unity::normalized_managed;
use rsf_physics::mesh::TriMesh;
use rsf_physics::mesh::bv4::mesh_hash;
use rsf_physics::mesh::convex_query::{Moved, PlacedHull};
use rsf_physics::{Collider, Geom, PhysicsWorld, Quat, QueryFilter, Vec3, quat, v3};
use rsf_physx::answers::{hull_line, pose_line};
use rsf_physx::convex::ConvexCfg;
use rsf_physx::convex_query::{Calls, Placed};
use rsf_physx::{SceneCfg, World};

const PLACEMENTS: usize = 8;
const RADII: [f32; 5] = [0.05, 0.1, 0.25, 0.5, 1.5];
/// A standing player's capsule and the thinner ones of movement checks: radius, half segment.
const CAPSULES: [(f32, f32); 3] = [(0.5, 0.4), (0.4, 0.5), (0.3, 0.3)];
const BOXES: [Vec3; 4] = [v3(0.1, 0.1, 0.1), v3(0.5, 0.9, 0.5), v3(1.5, 0.05, 1.5), v3(0.02, 1.0, 2.0)];

struct Rng(u64);

impl Rng {
    /// -1..1
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 40) as f32 / (1u32 << 23) as f32 - 1.0
    }

    fn vec3(&mut self) -> Vec3 {
        v3(self.next(), self.next(), self.next())
    }

    fn direction(&mut self) -> Vec3 {
        loop {
            let v = self.vec3();
            if (0.01..=1.0).contains(&v.length_squared()) {
                return v.normalize_or_zero();
            }
        }
    }

    fn pick<T: Copy>(&mut self, of: &[T]) -> T {
        of[(((self.next() + 1.0) * 0.5 * of.len() as f32) as usize).min(of.len() - 1)]
    }
}

#[derive(Default)]
struct Tally {
    queries: usize,
    hits: usize,
    flips: usize,
    bits: usize,
    /// Per hull: flips, the largest distance.
    hulls: BTreeMap<String, (usize, f32)>,
}

impl Tally {
    fn add(&mut self, hull: &str, hit: bool, flip: bool, bits: bool, gap: f32) {
        self.queries += 1;
        self.hits += usize::from(hit);
        self.flips += usize::from(flip);
        self.bits += usize::from(bits);
        let h = self.hulls.entry(hull.to_owned()).or_default();
        *h = (h.0 + usize::from(flip), h.1.max(gap));
    }

    fn print(&self, name: &str) {
        let over = |mm: f32| self.hulls.values().filter(|h| h.1 * 1000.0 > mm).count();
        println!(
            "{name}: {} queries, {} hits, {} flips ({:.4} %) at {} hulls, {} hits differ in a bit; of {} hulls gap over 1 mm {}, 1 cm {}, 10 cm {}",
            self.queries, self.hits, self.flips, 100.0 * self.flips as f64 / self.queries.max(1) as f64,
            self.hulls.values().filter(|h| h.0 > 0).count(), self.bits, self.hulls.len(), over(1.0), over(10.0), over(100.0)
        );
        let mut worst: Vec<_> = self.hulls.iter().collect();
        worst.sort_by(|a, b| (b.1.1, b.1.0).partial_cmp(&(a.1.1, a.1.0)).expect("no NaN"));
        for (hull, h) in worst.iter().take(4).filter(|(_, h)| h.1 > 1e-4 || h.0 > 0) {
            println!("    {:.2} mm, {} flips: {hull}", h.1 * 1000.0, h.0);
        }
    }
}

type Poses = Vec<(Vec3, Quat, Vec3)>;

/// Vanilla's hulls by their vertex words: name and poses.
fn placed(answers: &str) -> HashMap<Vec<u32>, (String, Poses)> {
    let mut of_id: HashMap<&str, Vec<u32>> = HashMap::new();
    let mut out: HashMap<Vec<u32>, (String, Poses)> = HashMap::new();
    for line in answers.lines() {
        let w: Vec<&str> = line.split(' ').collect();
        if w[0] == "h" {
            let words = hull_line(&w[2..]).vertices;
            out.entry(words.clone()).or_insert_with(|| (w[2].to_owned(), vec![]));
            of_id.insert(w[1], words);
        } else if w[0] == "c" && w[2] != "-" {
            out.get_mut(&of_id[w[2]]).expect("a hull line first").1.push(pose_line(&w));
        }
    }
    out
}

fn query_shape(kind: usize, rng: &mut Rng) -> (&'static str, Moved, f32) {
    match kind {
        0 => {
            let r = rng.pick(&RADII);
            ("sphere", Moved::sphere(Vec3::ZERO, r), r)
        }
        1 => {
            let (r, h) = rng.pick(&CAPSULES);
            // half of them upright, as the game's are
            let along = if rng.next() < 0.0 { v3(0.0, 1.0, 0.0) } else { rng.direction() };
            ("capsule", Moved::capsule(along * h, along * -h, r), r + h)
        }
        _ => {
            let (half, turn) = (rng.pick(&BOXES), rng.direction());
            let (s, c) = (rng.next() * std::f32::consts::PI).sin_cos();
            ("box", Moved::Box { center: Vec3::ZERO, rotation: quat(turn.x * s, turn.y * s, turn.z * s, c), half }, half.length())
        }
    }
}

fn at(m: &Moved, p: Vec3) -> Moved {
    match *m {
        Moved::Capsule { rotation, half, radius, .. } => Moved::Capsule { center: p, rotation, half, radius },
        Moved::Box { rotation, half, .. } => Moved::Box { center: p, rotation, half },
    }
}

fn ends(center: Vec3, rotation: Quat, half: f32) -> (Vec3, Vec3) {
    let along = rotation.rotate(v3(half, 0.0, 0.0));
    (center - along, center + along)
}

/// Whether the world's sweep meets the hull, and how far off (a capsule's callers ask only whether).
fn world_sweep(w: &PhysicsWorld, m: &Moved, dir: Vec3, max: f32) -> (bool, Option<f32>) {
    let all = QueryFilter::mask(-1);
    let t = match *m {
        Moved::Capsule { center, half, radius, .. } if half == 0.0 => w.spherecast(center, dir, radius, max, &all).map(|h| h.distance),
        Moved::Capsule { center, rotation, half, radius } => {
            let (a, b) = ends(center, rotation, half);
            return (w.capsule_cast_any(a, b, radius, dir, max, &all), None);
        }
        Moved::Box { center, rotation, half } => w.box_cast(center, half, dir, rotation, max, &all).map(|h| h.distance),
    };
    (t.is_some(), t)
}

fn world_overlap(w: &PhysicsWorld, m: &Moved) -> bool {
    let all = QueryFilter::mask(-1);
    match *m {
        Moved::Capsule { center, half, radius, .. } if half == 0.0 => w.check_sphere(center, radius, &all),
        Moved::Capsule { center, rotation, half, radius } => {
            let (a, b) = ends(center, rotation, half);
            w.check_capsule(a, b, radius, &all)
        }
        Moved::Box { center, rotation, half } => w.check_box(center, half, rotation, &all),
    }
}

fn words(h: Option<(f32, Vec3, Vec3)>) -> Option<[u32; 7]> {
    h.map(|(t, p, n)| [t, p.x, p.y, p.z, n.x, n.y, n.z].map(f32::to_bits))
}

fn bits(p: Option<Vec3>) -> Option<[u32; 3]> {
    p.map(|p| [p.x, p.y, p.z].map(f32::to_bits))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let find = |k: &str| args.iter().position(|a| a == k).map(|i| PathBuf::from(&args[i + 1]));
    let opt = |k: &str| find(k).unwrap_or_else(|| panic!("{k} <…>"));
    let n: usize = find("--n").and_then(|p| p.to_str()?.parse().ok()).unwrap_or(4000);
    let install = opt("--install");
    let lib = ColliderLibrary::load(&opt("--library")).expect("load the library");
    let vanilla = placed(&std::fs::read_to_string(opt("--answers")).expect("read the answers"));
    let streams = shipped_hulls(&install).expect("read the bundles");
    let unity = Calls::unity(&install.join("UnityPlayer.so")).expect("UnityPlayer.so");
    let mut world = World::new(&SceneCfg::default()).expect("PhysX world");
    let meshes: BTreeMap<u64, Arc<TriMesh>> = lib.convex_meshes().into_iter().map(|m| (mesh_hash(m), m.clone())).collect();

    let mut tallies: BTreeMap<String, Tally> = BTreeMap::new();
    let (mut source_differs, mut asked, mut unplaced) = (0usize, 0usize, 0usize);
    let mut rng = Rng(43);
    for (hash, m) in &meshes {
        let points: Vec<[f32; 3]> = m.vertices().iter().map(|v| [v.x, v.y, v.z]).collect();
        let stream = streams.get(hash).and_then(|s| s.iter().flatten().next()).map(|s| &s[..]);
        let hull = stream.and_then(|s| world.load_convex(s)).or_else(|| world.cook_convex(&points, &ConvexCfg::default()));
        let (Some(hull), Some(mesh)) = (hull, world.keep_convex(&points, stream)) else { continue };
        let cooked = m.cooked().expect("the library's .hull holds what GJK reads (rebake)");
        let (name, poses) = vanilla.get(&hull.vertices).cloned().unwrap_or_default();
        let (place, poses) = if poses.is_empty() {
            unplaced += 1;
            ("not placed", vec![(Vec3::ZERO, Quat::IDENTITY, Vec3::ONE)])
        } else {
            ("placed", poses.into_iter().take(PLACEMENTS).collect())
        };
        let name = format!("{name} {hash:016x}");
        let index: Vec<u32> = (0..m.triangle_count() as u32).flat_map(|t| m.triangle_indices(t)).collect();
        let own = Arc::new(TriMesh::new(m.vertices().to_vec(), &index).expect("a library mesh"));
        for (position, rotation, scale) in &poses {
            let theirs = Placed { mesh, position: *position, rotation: *rotation, scale: *scale };
            let ours = PlacedHull::new(cooked, *position, *rotation, *scale);
            let geom = |mesh: &Arc<TriMesh>| Geom::Mesh { mesh: mesh.clone(), position: *position, rotation: *rotation, scale: *scale, convex: true };
            let b = geom(m).aabb();
            let scene = world.stand(&theirs);
            let worlds = [("own", geom(&own)), ("library", geom(m))].map(|(v, g)| (v, g.clone(), PhysicsWorld::new(None, vec![Collider { geom: g, layer: 0, owner: 0, px: None }])));
            let (center, half) = ((b.min + b.max) * 0.5, (b.max - b.min) * 0.5);
            for i in 0..n / poses.len() {
                let (kind, shape, reach) = query_shape(i % 3, &mut rng);
                asked += 1;
                // past 10 m from the bounds PxScene moves the start
                let away = half.length() + reach + 1.0 + (rng.next() * 40.0).max(0.0);
                let origin = center + rng.direction() * away;
                let (from, max) = (at(&shape, origin), away * 2.0);
                let dir = (center + half.mul_elem(rng.vec3()) - origin).normalize_or_zero();
                let inside = at(&shape, center + (half + Vec3::ONE * reach).mul_elem(rng.vec3()));
                let want = theirs.sweep(unity, &from, dir, max);
                let meets = theirs.overlaps(unity, &inside);
                source_differs += usize::from(words(want) != words(theirs.sweep(Calls::SOURCE, &from, dir, max)) || meets != theirs.overlaps(Calls::SOURCE, &inside));
                let mut tally = |what: &str, by: &str, hit, flip, bits, gap| tallies.entry(format!("{place}, {kind} {what}, {by}")).or_default().add(&name, hit, flip, bits, gap);

                let got = ours.sweep_shape(&from, dir, max);
                let gap = want.zip(got).map_or(0.0, |(w, g)| (w.0 - g.0).abs());
                tally("sweep", "PhysX's loop", want.is_some(), want.is_some() != got.is_some(), want.is_some() && got.is_some() && words(want) != words(got), gap);
                tally("overlap", "PhysX's loop", meets, ours.overlaps(&inside) != meets, false, 0.0);
                let want = scene.sweep(&from, dir, max);
                let got = ours.sweep(&from, dir, max);
                let gap = want.zip(got).map_or(0.0, |(w, g)| (w.0 - g.0).abs());
                tally("sweep", "PxScene's clip", want.is_some(), want.is_some() != got.is_some(), want.is_some() && got.is_some() && words(want) != words(got), gap);
                // Unity normalises the direction it is given once more
                let want = scene.sweep(&from, normalized_managed(dir), max);
                let (narrow, meets) = (meets, scene.overlaps(&inside));
                let lib = world_overlap(&worlds[1].2, &inside);
                if narrow != meets || lib != meets {
                    println!("{place}, {kind} overlap: the function {narrow}, PxScene {meets}, library {lib} at {name}, {inside:?}; the collider {b:?}");
                }
                for (by, _, w) in &worlds {
                    let (hit, t) = world_sweep(w, &from, dir, max);
                    let gap = want.zip(t).map_or(0.0, |(w, t)| (w.0 - t).abs());
                    tally("sweep", by, want.is_some(), want.is_some() != hit, gap != 0.0, gap);
                    tally("overlap", by, meets, world_overlap(w, &inside) != meets, false, 0.0);
                }
                if kind != "sphere" {
                    continue;
                }
                let p = center + (half + Vec3::ONE * reach).mul_elem(rng.vec3());
                let want = theirs.closest_point(p);
                let got = ours.closest_point(p);
                let mut point = |by: &str, got: Option<Vec3>| {
                    let gap = (want.unwrap_or(p) - got.unwrap_or(p)).length();
                    let t = tallies.entry(format!("{place}, closest point, {by}")).or_default();
                    t.add(&name, want.is_some(), want.is_some() != got.is_some(), want.is_some() && got.is_some() && bits(want) != bits(got), gap);
                };
                point("PhysX's loop", got);
                // Unity hands back the point itself for one inside, so a closest point equal to it looks the same
                if want == Some(p) {
                    println!("{place}, closest point: outside {name}, yet PhysX's point is the query's own, {p:?}; library {:?}", worlds[1].1.closest_point(p));
                }
                for (by, g, _) in &worlds {
                    let q = g.closest_point(p);
                    point(by, if q == p && want == Some(p) { want } else { Some(q).filter(|q| *q != p) });
                }
            }
        }
    }
    println!("{} hulls, {unplaced} of them not placed in the answers; {asked} sweeps and as many overlaps; PhysX from source differs from UnityPlayer.so in {source_differs}", meshes.len());
    for (name, t) in &tallies {
        t.print(name);
    }
}
