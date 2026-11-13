//! Every shipped `cfg/ai/*` design decodes, its default container exists and each trigger names
//! a container. Needs the install (`RSF_INSTALL`, default the Linux 26139947 one); skipped without.

use std::path::PathBuf;

use rsf_npc::design::Design;

#[test]
fn shipped_designs_decode() {
    let root = std::env::var("RSF_INSTALL").map_or_else(|_| PathBuf::from("/srv/agents/work/rust-builds/26139947"), PathBuf::from);
    let Ok(dir) = std::fs::read_dir(root.join("cfg/ai")) else {
        eprintln!("no install at {}: skipped", root.display());
        return;
    };
    let mut names: Vec<PathBuf> = dir.filter_map(|e| e.ok().map(|e| e.path())).collect();
    names.sort();
    for p in names {
        let bytes = std::fs::read(&p).unwrap_or_default();
        let d = match Design::decode(&bytes) {
            Ok(d) => d,
            Err(e) => panic!("{}: {e}", p.display()),
        };
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        assert!(d.container(d.default_container).is_some(), "{name}: no default container");
        for c in &d.containers {
            for e in &c.events {
                assert!(e.trigger == -1 || d.container(e.trigger).is_some(), "{name}: event {} → {}", e.id, e.trigger);
            }
        }
        let states: Vec<String> = d.containers.iter().map(|c| format!("{}:{:?}[{}]", c.id, c.state, c.events.len())).collect();
        println!("{name}: default {} {}", d.default_container, states.join(" "));
    }
}
