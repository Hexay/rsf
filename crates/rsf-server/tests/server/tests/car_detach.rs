//! Detach oracle (research/vehicles/car-sim.md § d2 (e)): each change between two consecutive shape dumps of a car in
//! a CarShapesTap history capture replayed the way car_body_detach does it: the leaving shapes swap_removed in
//! (owner, `oi`) order, the returning ones appended, then one mass round at the dump's mass and centre of mass; the
//! resulting order, mass-space inertia (` it`) and mass frame (` cmass`) against the later dump. Report only:
//! `RSF_CAR_HIST=<carshapes.txt> [RSF_CONVEXHULLS_JSON=<convexhulls.json>] cargo test --profile sim -p rsf-server --test server car_detach_oracle -- --ignored --nocapture`.
#![allow(clippy::unwrap_used)]

use std::collections::{BTreeMap, HashMap};

use rsf_physics::rigid::body::Body;

#[derive(Clone)]
struct Shape {
    addr: String,
    owner: u64,
    oi: usize,
    path: String,
    words: Option<Vec<u32>>,
}

struct Dump {
    car: String,
    tag: String,
    mass: u32,
    com: [u32; 3],
    it: [u32; 3],
    cmass: [u32; 7],
    shapes: Vec<Shape>,
}

fn hex(w: &str) -> u32 {
    u32::from_str_radix(w, 16).unwrap()
}

fn after<'a>(t: &'a [&'a str], key: &str, n: usize) -> Option<&'a [&'a str]> {
    let i = t.iter().position(|w| *w == key)?;
    t.get(i + 1..i + 1 + n)
}

fn words<const N: usize>(t: &[&str], key: &str) -> [u32; N] {
    after(t, key, N).map_or([0; N], |w| std::array::from_fn(|i| hex(w[i])))
}

/// The shape's PhysX words: [type, flags, q, p, geometry]; `None` for a mesh (not ported).
/// `hull`: the fuel tank's cooked hull words (truth convexhulls.json, the only convex mesh on a car).
fn shape(t: &[&str], hull: Option<&[u32]>) -> Shape {
    let col = after(t, "col", 2).unwrap();
    let owner = after(t, "owner", 2).unwrap();
    let ty = match col[0] {
        "SphereCollider" => Some(0),
        "CapsuleCollider" => Some(2),
        "BoxCollider" => Some(3),
        "MeshCollider" if hull.is_some() => Some(4),
        _ => None,
    };
    let trigger = after(t, "trig", 1).unwrap()[0] == "1";
    // ` geom <type> <words…>`, then trailing words past the geometry; a convex mesh's: scale, scale rotation, mesh
    // pointer, flags
    let words = ty.map(|ty: u32| {
        assert_eq!(hex(after(t, "geom", 1).unwrap()[0]), ty);
        let mut w = vec![ty, if trigger { 0x0e } else { 0x0b }];
        w.extend(after(t, "pose", 7).unwrap().iter().map(|x| hex(x)));
        if ty == 4 {
            let g: Vec<u32> = after(t, "geom", 11).unwrap()[1..].iter().map(|x| hex(x)).collect();
            w.push(g[9]);
            w.extend(&g[..7]);
            w.extend(hull.unwrap());
        } else {
            let n = [1, 0, 2, 3][ty as usize];
            w.extend(after(t, "geom", 1 + n).unwrap()[1..].iter().map(|x| hex(x)));
        }
        w
    });
    Shape { addr: t[2].to_owned(), owner: owner[1].parse().unwrap(), oi: after(t, "oi", 1).unwrap()[0].parse().unwrap(), path: col[1].to_owned(), words }
}

fn dumps(hist: &str, hull: Option<&[u32]>) -> Vec<Dump> {
    let mut out: Vec<Dump> = Vec::new();
    let mut open = false;
    for line in hist.lines() {
        let t: Vec<&str> = line.split_whitespace().collect();
        if line.starts_with("  s ") {
            if open {
                out.last_mut().unwrap().shapes.push(shape(&t, hull));
            }
            continue;
        }
        open = t.contains(&"nb") && t.contains(&"cmass");
        if open {
            let car = t.iter().position(|w| *w == "frame").map(|i| t[i - 1].to_owned()).unwrap();
            out.push(Dump { car, tag: format!("{} {}", t[0], t[1]), mass: words::<1>(&t, "mass")[0], com: words(&t, "com"), it: words(&t, "it"), cmass: words(&t, "cmass"), shapes: Vec::new() });
        }
    }
    out.retain(|d| !d.shapes.is_empty());
    out
}

/// `before` turned into `after` the car_body_detach way: `Err` names why it can't replay.
fn replay(before: &Dump, after: &Dump) -> Result<(Vec<String>, Body), String> {
    let left = |s: &Shape, d: &Dump| !d.shapes.iter().any(|o| o.addr == s.addr);
    let mut gone: Vec<&Shape> = before.shapes.iter().filter(|s| left(s, after)).collect();
    gone.sort_by_key(|s| (s.owner, s.oi));
    let mut list: Vec<&Shape> = before.shapes.iter().collect();
    for g in gone {
        let i = list.iter().position(|s| s.addr == g.addr).unwrap();
        list.swap_remove(i);
    }
    list.extend(after.shapes.iter().filter(|s| left(s, before)));
    let mut b = Body::default();
    b.set_mass(f32::from_bits(after.mass));
    // the later dump's words: a shape re-posed in between (a camper's bbq hood after load) isn't the detach's doing
    let now = |s: &Shape| after.shapes.iter().find(|o| o.addr == s.addr).map_or(s.words.clone(), |o| o.words.clone());
    b.shapes = list.iter().map(|s| now(s).ok_or(format!("mesh {}", s.path))).collect::<Result<_, _>>()?;
    let com = rsf_physics::v3(f32::from_bits(after.com[0]), f32::from_bits(after.com[1]), f32::from_bits(after.com[2]));
    b.update_mass_distribution_com(Some(com))?;
    Ok((list.iter().map(|s| s.addr.clone()).collect(), b))
}

#[test]
#[ignore]
fn car_detach_oracle() {
    let hist = std::fs::read_to_string(std::env::var("RSF_CAR_HIST").unwrap()).unwrap();
    let hull = std::env::var("RSF_CONVEXHULLS_JSON").ok().map(|p| {
        let h = rsf_server::truth::convex_hulls::ConvexHulls::from_json(&std::fs::read_to_string(p).unwrap()).unwrap();
        h.get("Module_FuelTank_COL").unwrap().record_tail()
    });
    let all = dumps(&hist, hull.as_deref());
    let mut last: HashMap<&str, &Dump> = HashMap::new();
    let mut counts: BTreeMap<String, [u32; 2]> = BTreeMap::new();
    let mut bump = |k: &str, ok: bool| counts.entry(k.to_owned()).or_default()[usize::from(!ok)] += 1;
    for d in &all {
        // a fuel-tank car's own list, one round: the cooked hull's mass in the round
        if d.shapes.iter().any(|s| s.words.as_ref().is_some_and(|w| w[0] == 4))
            && let Ok((_, b)) = replay(d, d)
        {
            let it = b.inertia();
            bump("convex car: own list's round", [it.x, it.y, it.z].map(f32::to_bits) == d.it);
        }
        let Some(prev) = last.insert(&d.car, d) else { continue };
        let moved = prev.shapes.iter().filter(|s| d.shapes.iter().any(|o| o.addr == s.addr && o.words != s.words)).count();
        if moved > 0 {
            bump("kept shapes re-posed between dumps", false);
        }
        let changed = prev.shapes.len() != d.shapes.len() || prev.shapes.iter().zip(&d.shapes).any(|(a, b)| a.addr != b.addr);
        if !changed {
            continue;
        }
        let event = d.tag.split(' ').next().unwrap_or_default();
        let kind = format!("{} at {event}", if d.shapes.len() < prev.shapes.len() { "detach" } else { "attach" });
        let kind = kind.as_str();
        let (order, b) = match replay(prev, d) {
            Ok(r) => r,
            Err(why) => {
                bump(&format!("{kind}: unported"), false);
                println!("{} {}: {why}", d.car, d.tag);
                continue;
            }
        };
        let order_ok = order == d.shapes.iter().map(|s| s.addr.clone()).collect::<Vec<_>>();
        let it = b.inertia();
        let it_ok = [it.x, it.y, it.z].map(f32::to_bits) == d.it;
        let c = b.cmass;
        let cm_ok = [c.q.x, c.q.y, c.q.z, c.q.w, c.p.x, c.p.y, c.p.z].map(f32::to_bits) == d.cmass;
        bump(&format!("{kind}: order"), order_ok);
        bump(&format!("{kind}: inertia"), it_ok);
        bump(&format!("{kind}: cmass"), cm_ok);
        if !(order_ok && it_ok && cm_ok) {
            let h = |w: &[u32]| w.iter().map(|x| format!("{x:08x}")).collect::<Vec<_>>().join(" ");
            println!("{} {} ({} -> {}): order {order_ok} it {it_ok} cmass {cm_ok}", d.car, d.tag, prev.shapes.len(), d.shapes.len());
            println!("  ours it {} cmass {}", h(&[it.x, it.y, it.z].map(f32::to_bits)), h(&[c.q.x, c.q.y, c.q.z, c.q.w, c.p.x, c.p.y, c.p.z].map(f32::to_bits)));
            println!("  rec  it {} cmass {}", h(&d.it), h(&d.cmass));
        }
    }
    for (k, [ok, bad]) in &counts {
        println!("{k}: {ok} equal, {bad} differ");
    }
}
