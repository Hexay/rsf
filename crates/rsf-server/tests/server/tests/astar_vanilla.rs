//! The cargo ship's A* graphs against vanilla: data/vectors/BaseNavigator.SetDestination.jsonl (probe
//! data/vector-probes/npc.toml on data/repro/ship-ride.txt) holds a deck scientist's `AStarGraph` node positions,
//! the ship's pose and the path vanilla found. Ours poses the dumped chains there and searches them, bit for bit.

use rsf_physics::{Quat, Vec3, v3};
use serde_json::Value;

use crate::events::bradley::path::find_path;
use crate::math::unity::transform::local;
use crate::npc::brain::spawner_nav::{graphs, posed};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn floats(v: &Value) -> Vec<f32> {
    let bits = |x: &Value| u32::from_str_radix(x.as_str()?.trim_start_matches("0x"), 16).ok().map(f32::from_bits);
    v.as_array().into_iter().flatten().filter_map(bits).collect()
}

fn vec(v: &Value) -> Option<Vec3> {
    let f = floats(v);
    (f.len() == 3).then(|| v3(f[0], f[1], f[2]))
}

fn vecs(v: &Value) -> Vec<Vec3> {
    v.as_array().into_iter().flatten().filter_map(vec).collect()
}

#[test]
#[ignore = "needs out/truth/26139947/cargo.2000.2026.json with astarGraphs (or RSF_CARGO_JSON)"]
fn cargo_graph_paths_match_vanilla() {
    let file = std::env::var("RSF_CARGO_JSON").unwrap_or_else(|_| format!("{ROOT}/out/truth/26139947/cargo.2000.2026.json"));
    let cargo: Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    let graphs = graphs(cargo["astarGraphs"].as_array().unwrap());
    let vectors = std::env::var("RSF_ASTAR_VECTORS").unwrap_or_else(|_| format!("{ROOT}/data/vectors/BaseNavigator.SetDestination.jsonl"));
    let (mut posed_n, mut paths, mut fails) = (0, 0, Vec::new());
    for line in std::fs::read_to_string(vectors).unwrap().lines() {
        let v: Value = serde_json::from_str(line).unwrap();
        let (pre, post) = (&v["pre"]["nodes"][0]["v"], &v["post"]["nodes"][0]["v"]);
        let want = vecs(&pre["AStarGraph.nodes.*.Position"]);
        let (Some(at), q) = (vec(&pre["BaseEntity.transform.parent.position"]), floats(&pre["BaseEntity.transform.parent.rotation"])) else { continue };
        if want.is_empty() || q.len() != 4 {
            continue;
        }
        let root = local(at, Quat { x: q[0], y: q[1], z: q[2], w: q[3] });
        let Some(g) = graphs.iter().map(|g| posed(g, root)).find(|g| g.nodes.iter().map(|n| n.pos).eq(want.iter().copied())) else {
            fails.push(format!("{}: no graph poses as vanilla's {} nodes", v["ent"], want.len()));
            continue;
        };
        posed_n += 1;
        let path = vecs(&post["currentAStarPath.*.Position"]);
        let me = vec(&pre["transform.position"]).unwrap();
        let Some(goal) = path.last().and_then(|p| g.nodes.iter().position(|n| n.pos == *p)) else { continue };
        paths += 1;
        let found = find_path(&g, g.closest_to_point(me), goal).map(|(p, _)| p.iter().map(|&i| g.nodes[i].pos).collect::<Vec<_>>());
        if found.as_ref() != Some(&path) {
            fails.push(format!("{}: path {found:?}, vanilla {path:?}", v["ent"]));
        }
    }
    println!("graphs posed {posed_n}, paths {paths}, fails {}", fails.len());
    assert!(fails.is_empty() && paths > 0, "{} fails, {paths} paths:\n{}", fails.len(), fails[..fails.len().min(5)].join("\n"));
}
