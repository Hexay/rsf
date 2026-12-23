//! `npc::brain::world_zones` against vanilla's own `AIInformationZone.zones` of a world, bit for bit.

use rsf_npc::zone_grid::Grid;
use rsf_server::npc::brain::data::Zone;
use rsf_server::npc::brain::world_zones;
use rsf_server::truth::monument_zones::MonumentZones;
use serde_json::Value;

const OUT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out");

fn floats(v: &Value, keys: &[&str]) -> Vec<u32> {
    keys.iter().map(|k| (v[*k].as_f64().unwrap() as f32).to_bits()).collect()
}

fn vec(v: &Value) -> Vec<u32> {
    floats(v, &["x", "y", "z"])
}

fn rot(v: &Value) -> Vec<u32> {
    floats(v, &["x", "y", "z", "w"])
}

fn bits(v: &[f32]) -> Vec<u32> {
    v.iter().map(|f| f.to_bits()).collect()
}

fn forward(v: &Value) -> Vec<u32> {
    let q: Vec<f32> = rot(v).into_iter().map(f32::from_bits).collect();
    bits(&rsf_ai::math::rotate([q[0], q[1], q[2], q[3]], [0.0, 0.0, 1.0]))
}

fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

fn indices(v: &Value) -> Vec<i64> {
    list(v).iter().filter_map(Value::as_i64).filter(|&i| i >= 0).collect()
}

/// Rows of (what, bits); float bits as u32, counts and flags as themselves.
type Rows = Vec<(String, Vec<u32>)>;

fn dumped(z: &Value) -> Rows {
    let mut out: Rows = vec![
        ("position".into(), vec(&z["position"])),
        ("areaBox.position".into(), vec(&z["areaBox"]["position"])),
        ("areaBox.extents".into(), vec(&z["areaBox"]["extents"])),
        ("areaBox.rotation".into(), rot(&z["areaBox"]["rotation"])),
        ("flags".into(), vec![u32::from(z["virtual"] == "True" || z["virtual"] == true), u32::from(z["$path"].as_str().unwrap().ends_with("/AIZ"))]),
    ];
    for (i, m) in list(&z["movePoints"]).iter().enumerate() {
        out.push((format!("move {i}"), vec(&m["position"])));
        out.push((format!("move {i} radius wait"), floats(m, &["radius", "waitTime"])));
        out.push((format!("move {i} active"), vec![u32::from(m["active"].as_bool().unwrap())]));
        for l in list(&m["lookAtPoints"]) {
            out.push((format!("move {i} look"), vec(l.get("position").unwrap_or(l))));
        }
    }
    for (i, c) in list(&z["coverPoints"]).iter().enumerate() {
        assert_eq!(c["active"], true, "an inactive registered cover point");
        out.push((format!("cover {i}"), [vec(&c["position"]), forward(&c["rotation"]), floats(c, &["coverDot"])].concat()));
    }
    for (i, p) in list(&z["paths"]).iter().enumerate() {
        out.push((format!("path {i}"), std::iter::once(i64::from(p["loopMode"] == "Loop")).chain(indices(&p["points"])).map(|n| n as u32).collect()));
    }
    let g = &z["grid"];
    if !g.is_null() {
        let count = |k: &str| g[k].as_i64().unwrap() as u32;
        out.push(("grid".into(), [vec![count("cellSize"), count("xCellCount"), count("zCellCount")], vec(&g["origin"])].concat()));
        for (i, c) in list(&g["cells"]).iter().enumerate() {
            let of = |k: &str| indices(&c[k]).into_iter().map(|n| n as u32).collect();
            out.push((format!("cell {i} moves"), of("moves")));
            out.push((format!("cell {i} covers"), of("covers")));
        }
    }
    out
}

fn grid_rows(g: &Grid, out: &mut Rows) {
    out.push(("grid".into(), [vec![g.cell_size as u32, g.x_count as u32, g.z_count as u32], bits(&g.origin)].concat()));
    for (i, c) in g.cells.iter().enumerate() {
        out.push((format!("cell {i} moves"), c.move_points.iter().map(|&n| n as u32).collect()));
        out.push((format!("cell {i} covers"), c.cover_points.iter().map(|&n| n as u32).collect()));
    }
}

fn built(z: &Zone) -> Rows {
    let mut out: Rows = vec![
        ("position".into(), bits(&z.position)),
        ("areaBox.position".into(), bits(&z.center)),
        ("areaBox.extents".into(), bits(&z.extents)),
        ("areaBox.rotation".into(), bits(&z.rotation)),
        ("flags".into(), vec![u32::from(z.virtual_), u32::from(z.dungeon_wake)]),
    ];
    for (i, m) in z.move_points.iter().enumerate() {
        out.push((format!("move {i}"), bits(&m.pos)));
        out.push((format!("move {i} radius wait"), bits(&[m.radius, m.wait_time])));
        out.push((format!("move {i} active"), vec![u32::from(m.active)]));
        m.look_at.iter().for_each(|l| out.push((format!("move {i} look"), bits(l))));
    }
    for (i, c) in z.cover_points.iter().enumerate() {
        out.push((format!("cover {i}"), [bits(&c.pos), bits(&c.forward), bits(&[c.cover_dot])].concat()));
    }
    for (i, p) in z.paths.iter().enumerate() {
        out.push((format!("path {i}"), std::iter::once(u32::from(p.looped)).chain(p.points.iter().map(|&n| n as u32)).collect()));
    }
    if let Some(g) = &z.grid {
        grid_rows(g, &mut out);
    }
    out
}

/// Differing rows of the built zones against the dump, both counts included.
fn differences(map: &str, dump: &str) -> Vec<String> {
    let truth = std::env::var("RSF_ZONE_TRUTH").unwrap_or_else(|_| format!("{OUT}/truth-stage/front/full"));
    let read = |name: &str| std::fs::read_to_string(format!("{truth}/{name}")).unwrap();
    let monuments = MonumentZones::from_json(&read("monumentzones.json")).unwrap();
    let info = rsf_server::world::map::load(std::path::Path::new(&format!("{OUT}/{map}")), None).unwrap();
    let ours: Vec<Rows> = world_zones::build(&info.prefabs, &monuments, true).iter().map(built).collect();
    let dump: Value = serde_json::from_str(&read(dump)).unwrap();
    let theirs = list(&dump["zones"]);
    let mut out = Vec::new();
    if ours.len() != theirs.len() {
        out.push(format!("{} zones, vanilla {}", ours.len(), theirs.len()));
    }
    for (i, (o, z)) in ours.iter().zip(theirs).enumerate() {
        let t = dumped(z);
        if o.len() != t.len() {
            out.push(format!("zone {i} {}: {} rows, vanilla {}", z["$path"], o.len(), t.len()));
        }
        let differ = o.iter().zip(&t).filter(|(a, b)| a != b);
        out.extend(differ.map(|(a, b)| format!("zone {i} {}: ours {:x?} vanilla {} {:x?}", a.0, a.1, b.0, b.1)));
    }
    out
}

fn assert_same(map: &str, dump: &str) {
    let d = differences(map, dump);
    assert!(d.is_empty(), "{} rows differ:\n{}", d.len(), d[..d.len().min(30)].join("\n"));
}

#[test]
#[ignore = "needs out/truth-stage/front/full (monumentzones.json, npczones.1000.12345.json) and out/det/world-quiet"]
fn small_world_zones_are_vanillas() {
    assert_same("det/world-quiet/proceduralmap.1000.12345.289.map", "npczones.1000.12345.json");
}

#[test]
#[ignore = "needs out/truth-stage/front/full (monumentzones.json, npczones.2000.2026.json) and out/regress/det-ai-short"]
fn big_world_zones_are_vanillas() {
    assert_same("regress/det-ai-short/proceduralmap.2000.2026.289.map", "npczones.2000.2026.json");
}
