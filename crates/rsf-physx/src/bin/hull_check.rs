//! `hull-check --install <server> --library L --map M --answers A`: vanilla's answers (tools/truth ConvexOracle.cs, `ORACLE=convex
//! tools/physics-oracle.sh`) against ours: every cooked hull word for word with the one `hull-bake` would write, and the
//! rays at placed convex colliders with the library's hulls (L's `.hull` sidecar) and, as "own", with `mesh::hull`'s.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

use rsf_physics::library::{ColliderLibrary, shipped_hulls};
use rsf_physics::mesh::bv4::mesh_hash;
use rsf_physics::mesh::{TriMesh, raycast_convex};
use rsf_physics::{PhysicsWorld, Quat, QueryFilter, Vec3, quat, v3};
use rsf_physx::convex::{ConvexCfg, Hull};
use rsf_physx::{SceneCfg, World};

/// (distance, point, normal)
type Answer = Option<(f32, Vec3, Vec3)>;

struct Ours {
    hull: Hull,
    mesh: Arc<TriMesh>,
    own: TriMesh,
    seen: bool,
}

struct Placed {
    ours: Option<usize>,
    pose: (Vec3, Quat, Vec3),
    entity: bool,
    path: String,
}

#[derive(Default)]
struct Tally {
    rays: usize,
    flips: usize,
    bits: usize,
    far: f32,
    turned: usize,
    worst: String,
}

impl Tally {
    fn add(&mut self, want: Answer, got: Answer, what: &str) {
        self.rays += 1;
        let (Some(w), Some(g)) = (want, got) else {
            self.flips += usize::from(want.is_some() != got.is_some());
            return;
        };
        let words = |a: (f32, Vec3, Vec3)| [a.0, a.1.x, a.1.y, a.1.z, a.2.x, a.2.y, a.2.z].map(f32::to_bits);
        self.bits += usize::from(words(w) != words(g));
        self.turned += usize::from(w.2.dot(g.2) < 1f32.to_radians().cos());
        if (w.0 - g.0).abs() > self.far {
            (self.far, self.worst) = ((w.0 - g.0).abs(), what.to_owned());
        }
    }

    fn print(&self, name: &str) {
        println!("{name}: {} rays, {} hit or miss differs, {} hits differ in a bit, {} normals over 1 degree, most {:.3} mm {}", self.rays, self.flips, self.bits, self.turned, self.far * 1000.0, self.worst);
    }
}

fn hex(w: &str) -> u32 {
    u32::from_str_radix(w, 16).expect("hex word")
}

fn vec3(w: &[&str]) -> Vec3 {
    let f = |i: usize| f32::from_bits(hex(w[i]));
    v3(f(0), f(1), f(2))
}

/// An `h` line's fields after its id; the mass words are not in it.
fn hull(w: &[&str]) -> Hull {
    let words = |from: usize, n: usize| w[from..from + n].iter().map(|x| hex(x)).collect::<Vec<u32>>();
    let np: usize = w[15].parse().expect("polygons");
    let nv: usize = w[16 + 5 * np].parse().expect("vertices");
    let index = w[17 + 5 * np + 3 * nv].as_bytes().chunks(2).map(|b| hex(std::str::from_utf8(b).expect("index")) as u8).collect();
    Hull {
        nb_edges: hex(w[1]) & 0xffff,
        aabb: words(2, 6),
        com: words(8, 3),
        internal: words(11, 4),
        polygons: words(16, 5 * np).chunks(5).map(<[u32]>::to_vec).collect(),
        vertices: words(17 + 5 * np, 3 * nv),
        index,
        mass_info: Vec::new(),
        tables: None,
    }
}

fn ours(lib: &ColliderLibrary, install: &std::path::Path) -> Vec<Ours> {
    let streams = shipped_hulls(install).expect("read the bundles");
    let mut world = World::new(&SceneCfg::default()).expect("PhysX world");
    let mut out: BTreeMap<u64, Ours> = BTreeMap::new();
    for &m in &lib.convex_meshes() {
        let points: Vec<[f32; 3]> = m.vertices().iter().map(|v| [v.x, v.y, v.z]).collect();
        let shipped = streams.get(&mesh_hash(m)).and_then(|s| s.iter().flatten().next()).and_then(|s| world.load_convex(s));
        let Some(mut hull) = shipped.or_else(|| world.cook_convex(&points, &ConvexCfg::default())) else { continue };
        hull.mass_info.clear();
        let index: Vec<u32> = (0..m.triangle_count() as u32).flat_map(|t| m.triangle_indices(t)).collect();
        let own = TriMesh::new(m.vertices().to_vec(), &index).expect("a library mesh");
        out.insert(mesh_hash(m), Ours { hull, mesh: m.clone(), own, seen: false });
    }
    out.into_values().collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |k: &str| args.iter().position(|a| a == k).map(|i| PathBuf::from(&args[i + 1])).unwrap_or_else(|| panic!("{k} <…>"));
    let lib = ColliderLibrary::load(&opt("--library")).expect("load the library");
    let map = rsf_map::parse(&std::fs::read(opt("--map")).expect("read the map")).expect("parse the map");
    let (world, _) = PhysicsWorld::from_map(&map, &lib).expect("build the world");
    let mut ours = ours(&lib, &opt("--install"));
    let text = std::fs::read_to_string(opt("--answers")).expect("read the answers");

    let mut fields: BTreeMap<String, usize> = BTreeMap::new();
    let (mut of_hull, mut placed): (HashMap<&str, Option<usize>>, Vec<Placed>) = (HashMap::new(), Vec::new());
    let mut tallies: BTreeMap<&str, Tally> = BTreeMap::new();
    let (mut elsewhere, mut shapeless) = (0, 0);
    for line in text.lines() {
        let w: Vec<&str> = line.split(' ').collect();
        match w[0] {
            "h" => {
                let want = hull(&w[2..]);
                let near = (0..ours.len()).filter(|&i| ours[i].hull.vertices == want.vertices).min_by_key(|&i| ours[i].hull.diff(&want).len());
                let d = near.map_or_else(|| "no mesh of ours has these vertices".to_owned(), |i| format!("{:?}", ours[i].hull.diff(&want)));
                if d != "[]" {
                    println!("hull {} {}: {d}", w[1], w[2]);
                }
                *fields.entry(d).or_default() += 1;
                if let Some(i) = near {
                    ours[i].seen = true;
                }
                of_hull.insert(w[1], near);
            }
            "c" => {
                let q = vec3(&w[7..]);
                let pose = (vec3(&w[4..]), quat(q.x, q.y, q.z, f32::from_bits(hex(w[10]))), vec3(&w[11..]));
                placed.push(Placed { ours: of_hull.get(w[2]).copied().flatten(), pose, entity: w[21] != "-", path: w[22..].join(" ") });
            }
            "m" => shapeless += usize::from(w[1] == "-"),
            "r" | "p" => {
                let c = &placed[w[1].parse::<usize>().expect("collider")];
                let (o, d, max) = (vec3(&w[2..]), vec3(&w[5..]), f32::from_bits(hex(w[8])));
                let want = (w[9] != "-").then(|| (f32::from_bits(hex(w[9])), vec3(&w[10..]), vec3(&w[13..])));
                let ferry = c.path.contains("ferry_terminal");
                if w[0] == "p" {
                    // only what the map itself places is in our world
                    if want.is_some() && !w[16].parse::<usize>().is_ok_and(|k| !placed[k].entity) {
                        elsewhere += 1;
                        continue;
                    }
                    let got = world.raycast(o, d, max, &QueryFilter::mask(-1)).map(|h| (h.distance, h.point, h.normal));
                    tallies.entry(if ferry { "Physics.Raycast, ferry terminal" } else { "Physics.Raycast, elsewhere" }).or_default().add(want, got, &c.path);
                    continue;
                }
                let Some(i) = c.ours else { continue };
                let cast = |m: &TriMesh| raycast_convex(m, c.pose.0, c.pose.1, c.pose.2, o, d, max).map(|h| (h.distance, h.point, h.normal));
                let names = if ferry { ["Collider.Raycast, ferry terminal, own hull", "Collider.Raycast, ferry terminal, library"] } else { ["Collider.Raycast, elsewhere, own hull", "Collider.Raycast, elsewhere, library"] };
                tallies.entry(names[0]).or_default().add(want, cast(&ours[i].own), &c.path);
                tallies.entry(names[1]).or_default().add(want, cast(&ours[i].mesh), &c.path);
            }
            other => panic!("unknown line {other:?}"),
        }
    }
    println!("vanilla's hulls by the fields that differ: {fields:?}");
    println!("{} of our {} hulls seen in vanilla; {shapeless} prefab meshes without a shape there", ours.iter().filter(|o| o.seen).count(), ours.len());
    println!("{} placed colliders, {} of an unknown hull; {elsewhere} Physics.Raycast hits on something else left out", placed.len(), placed.iter().filter(|p| p.ours.is_none()).count());
    for (name, t) in &tallies {
        t.print(name);
    }
}
