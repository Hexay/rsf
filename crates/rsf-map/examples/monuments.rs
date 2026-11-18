//! Lists a `.map`'s monument prefab records: `cargo run -p rsf-map --example monuments -- <map>
//! [stringpool.json]` (truth's, for names; default out/truth/26139947/stringpool.json). Prints
//! `<path> <x> <y> <z>` per autospawn monument record, then each monument name's count.

use std::collections::{BTreeMap, HashMap};

const MONUMENT: &str = "assets/bundled/prefabs/autospawn/monument/";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let map_path = args.next().ok_or("usage: monuments <map> [stringpool.json]")?;
    let pool_path = args.next().unwrap_or_else(|| "out/truth/26139947/stringpool.json".into());
    let pool: serde_json::Value = serde_json::from_slice(&std::fs::read(&pool_path)?)?;
    let by_id = pool["byId"].as_array().ok_or("stringpool.json: no byId")?;
    let names: HashMap<u64, &str> = by_id.iter().filter_map(|e| Some((e[0].as_u64()?, e[1].as_str()?))).collect();
    let map = rsf_map::parse(&std::fs::read(&map_path)?)?;
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for p in &map.world.prefabs {
        let Some(name) = names.get(&u64::from(p.id)).filter(|n| n.starts_with(MONUMENT)) else { continue };
        let short = name[MONUMENT.len()..].trim_end_matches(".prefab");
        println!("{short} {:.1} {:.1} {:.1}", p.position.x, p.position.y, p.position.z);
        *counts.entry(short).or_default() += 1;
    }
    let list: Vec<String> = counts.iter().map(|(n, c)| if *c > 1 { format!("{n}×{c}") } else { (*n).to_owned() }).collect();
    println!("size {} monuments {}: {}", map.world.size, counts.values().sum::<usize>(), list.join(" "));
    Ok(())
}
