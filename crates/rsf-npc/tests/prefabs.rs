//! Truth `npcs.json` (`RSF_NPC_TRUTH`, default out/truth/26139947/npcs.json; skipped without):
//! every Scientist/Scarecrow brain prefab parses with a design the install ships (`RSF_INSTALL`).

use std::path::PathBuf;

#[test]
fn npcs_json_prefabs() {
    let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let path = std::env::var("RSF_NPC_TRUTH").map_or_else(|_| here.join("../../out/truth/26139947/npcs.json"), PathBuf::from);
    let Ok(text) = std::fs::read_to_string(&path) else {
        eprintln!("no {}: skipped", path.display());
        return;
    };
    let v: serde_json::Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let install = std::env::var("RSF_INSTALL").map_or_else(|_| PathBuf::from("/srv/agents/work/rust-builds/26139947"), PathBuf::from);
    let all = rsf_npc::prefab::parse_all(&v);
    let brains: Vec<_> = all.iter().filter(|p| matches!(p.brain_type.as_str(), "ScientistBrain" | "ScarecrowBrain")).collect();
    assert!(!brains.is_empty(), "no Scientist/Scarecrow brains in {}", path.display());
    for p in brains {
        assert!(!p.designs.is_empty(), "{}: no design", p.path);
        assert!(p.senses.max_range > 0.0 && p.senses.sense_types != 0, "{}: senses {:?}", p.path, p.senses);
        for d in &p.designs {
            let f = install.join("cfg/ai").join(d);
            if install.exists() {
                let bytes = std::fs::read(&f).unwrap_or_else(|e| panic!("{}: {}: {e}", p.path, f.display()));
                rsf_npc::design::Design::decode(&bytes).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
            }
        }
        println!("{} {} {:?} range {} fast {}", p.path, p.brain_type, p.designs, p.senses.max_range, p.navigator.speed_fractions[0]);
    }
}
