//! `collpose-check --library <colliders5.bin> --stringpool <json> --probes <in> --answers <out> [--show N]`: each
//! prefab of tools/truth ColliderPoseOracle's probes placed by ours, against vanilla's answers, stage by stage: the
//! collider GameObject's transform (position, rotation, lossyScale), its world bounds, its static-pruner leaf as
//! the old `Box3::inflated` and as `ColliderLibrary::part_px_shape`'s bounds at `PRUNER_INFLATION` (created, and
//! after a move and a query's flush). Vanilla's rows are its solid, enabled, active colliders, matched to our parts
//! in order. Prints per stage how many match bit for bit, then the first mismatches.

use rsf_physics::library::{Trs, read_stringpool};
use rsf_physics::math::px_bounds;
use rsf_physics::math::unity::normalize_on_store;
use rsf_physics::pruner_aabb::Box3;
use rsf_physics::{Aabb, Quat, Vec3, quat, v3};

use crate::{flag, load_library, required};

struct Row {
    layer: u8,
    kind: String,
    vals: Vec<u32>,
    leaf: Option<Vec<u32>>,
}

/// One answer block: the probe line it answers, whether it is the moved pose, its prefab and rows.
struct Block {
    probe: usize,
    moved: bool,
    path: String,
    rows: Vec<Row>,
}

const STAGES: [&str; 6] = ["position", "rotation", "lossyScale", "bounds", "leaf-old", "tree"];

fn bits(s: &str) -> u32 {
    u32::from_str_radix(s, 16).unwrap_or(0)
}

fn f(b: u32) -> f32 {
    f32::from_bits(b)
}

fn answers(path: &str) -> Result<Vec<Block>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let mut out: Vec<Block> = Vec::new();
    for line in text.lines() {
        let w: Vec<&str> = line.split(' ').collect();
        match w.first() {
            Some(&"p") => out.push(Block { probe: w[1].parse().unwrap_or(0), moved: false, path: w[2].replace("%20", " "), rows: Vec::new() }),
            Some(&"m") => {
                let path = out.last().map(|b| b.path.clone()).unwrap_or_default();
                out.push(Block { probe: w[1].parse().unwrap_or(0), moved: true, path, rows: Vec::new() });
            }
            Some(&"c") if w[3] == "011" => {
                let vals = w[4..20].iter().map(|s| bits(s)).collect();
                let leaf = (w[20] != "-").then(|| w[20..26].iter().map(|s| bits(s)).collect());
                if let Some(last) = out.last_mut() {
                    last.rows.push(Row { layer: w[2].parse().unwrap_or(255), kind: w[1].to_string(), vals, leaf });
                }
            }
            _ => {}
        }
    }
    Ok(out)
}

fn aabb_bits(b: Aabb) -> Vec<u32> {
    [b.min.x, b.min.y, b.min.z, b.max.x, b.max.y, b.max.z].iter().map(|x| x.to_bits()).collect()
}

pub fn run(argv: &[String]) -> Result<(), String> {
    let library = load_library(&required(argv, "--library")?)?;
    let pool = required(argv, "--stringpool")?;
    let paths = read_stringpool(&std::fs::read_to_string(&pool).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let probes: Vec<Vec<u32>> = std::fs::read_to_string(required(argv, "--probes")?)
        .map_err(|e| e.to_string())?
        .lines()
        .map(|l| l.split(' ').skip(1).map(bits).collect())
        .collect();
    let show: usize = flag(argv, "--show").and_then(|s| s.parse().ok()).unwrap_or(12);
    let (mut ok, mut all, mut shown) = ([[0usize; 6]; 2], [[0usize; 6]; 2], 0);
    for block in answers(&required(argv, "--answers")?)? {
        let Some(w) = probes.get(block.probe) else { continue };
        let Some(id) = paths.iter().find(|(_, p)| p.to_lowercase() == block.path).map(|(id, _)| *id) else { continue };
        let Some(parts) = library.prefab(id) else { continue };
        let o = if block.moved { 7 } else { 0 };
        let Some(w) = w.get(o..o + 7) else { continue };
        let (position, rotation) = (v3(f(w[0]), f(w[1]), f(w[2])), quat(f(w[3]), f(w[4]), f(w[5]), f(w[6])));
        let root = Trs { position, rotation: normalize_on_store(rotation), scale: Vec3::ONE };
        let mut geoms = Vec::new();
        library.instantiate(id, position, rotation, Vec3::ONE, 7, &mut geoms);
        if parts.len() != block.rows.len() || geoms.len() != parts.len() {
            println!("{}: {} parts, {} placed, vanilla {} solid colliders", block.path, parts.len(), geoms.len(), block.rows.len());
            continue;
        }
        let m = block.moved as usize;
        for (k, ((part, geom), row)) in parts.iter().zip(&geoms).zip(&block.rows).enumerate() {
            let (p, q, s) = part.world_transform(&root);
            let a = geom.geom.aabb();
            let old = Box3::from(a).inflated();
            let tree = library.part_px_shape(part, &root, None).map(|s| aabb_bits(s.bounds(px_bounds::PRUNER_INFLATION)));
            let ours: [Option<Vec<u32>>; 6] = [
                Some(vec3(p)),
                Some(quat_bits(q)),
                Some(vec3(s)),
                Some([vec3((a.min + a.max) * 0.5), vec3((a.max - a.min) * 0.5)].concat()),
                Some(old.min.iter().chain(&old.max).map(|x| x.to_bits()).collect()),
                tree,
            ];
            let theirs: [Option<Vec<u32>>; 6] = [
                Some(row.vals[0..3].to_vec()),
                Some(row.vals[3..7].to_vec()),
                Some(row.vals[7..10].to_vec()),
                Some(row.vals[10..16].to_vec()),
                row.leaf.clone(),
                row.leaf.clone(),
            ];
            for i in 0..6 {
                let (Some(t), Some(mine)) = (&theirs[i], &ours[i]) else { continue };
                all[m][i] += 1;
                if t == mine {
                    ok[m][i] += 1;
                } else if shown < show && i != 4 {
                    shown += 1;
                    let ulps: Vec<i64> = t.iter().zip(mine).map(|(&x, &y)| ulp(x, y)).collect();
                    println!("probe {}{} {} #{k} L{} {} {}: ulps {ulps:?}", block.probe, if block.moved { "m" } else { "" }, block.path, row.layer, row.kind, STAGES[i]);
                }
            }
        }
    }
    for (m, name) in ["created", "moved"].iter().enumerate() {
        for i in 0..6 {
            println!("{name:<8} {:<10} {} of {} exact", STAGES[i], ok[m][i], all[m][i]);
        }
    }
    Ok(())
}

fn vec3(v: Vec3) -> Vec<u32> {
    vec![v.x.to_bits(), v.y.to_bits(), v.z.to_bits()]
}

fn quat_bits(q: Quat) -> Vec<u32> {
    vec![q.x.to_bits(), q.y.to_bits(), q.z.to_bits(), q.w.to_bits()]
}

/// Signed distance in representable floats (vanilla − ours).
fn ulp(a: u32, b: u32) -> i64 {
    let key = |x: u32| if x & 0x8000_0000 != 0 { -((x & 0x7fff_ffff) as i64) } else { x as i64 };
    key(a) - key(b)
}
