//! `--tree`: a definition as text: the hierarchy with what each node draws or skips, its LOD
//! components and nested prefabs.

use super::{LodKind, PrefabDef, Target};

fn targets(def: &PrefabDef, t: &[Target]) -> String {
    if t.is_empty() {
        return "-".into();
    }
    let names: Vec<String> = t
        .iter()
        .map(|t| match t {
            Target::Node(n) => format!("node {}", def.nodes[*n].name),
            Target::Draw(n, d) => format!("{}#{d}", def.nodes[*n].name),
        })
        .collect();
    names.join(" ")
}

pub fn print_tree(def: &PrefabDef) {
    for n in &def.nodes {
        let skipped: Vec<&str> = n.draws.iter().filter_map(|d| d.skipped).collect();
        let lod = n.draws.iter().filter(|d| d.lod_controlled).count();
        let mut extra = String::new();
        if lod > 0 {
            extra += &format!(" [{lod} LOD-controlled]");
        }
        if let Some(why) = skipped.first() {
            extra += &format!(" [{} skipped: {why}]", skipped.len());
        }
        println!("{}{} {}{extra}", "  ".repeat(n.depth), n.name, n.note);
    }
    for (i, l) in def.lods.iter().enumerate() {
        let at = &def.nodes[l.node].name;
        match &l.kind {
            LodKind::Distance(levels) => {
                let s: Vec<String> = levels
                    .iter()
                    .map(|(d, t)| format!("{d}m: {}", targets(def, t)))
                    .collect();
                println!(
                    "lod {i} {} at {at} ({:?}): {}",
                    l.source,
                    l.mode,
                    s.join(" | ")
                );
            }
            LodKind::ScreenHeight { size, levels } => {
                let s: Vec<String> = levels
                    .iter()
                    .map(|(h, t)| format!(">={h}: {}", targets(def, t)))
                    .collect();
                println!(
                    "lod {i} {} at {at} size {size}: {}",
                    l.source,
                    s.join(" | ")
                );
            }
            LodKind::Master {
                distance,
                replacement,
                children,
            } => println!(
                "lod {i} {} at {at}: past {distance}m draws {} instead of {} components",
                l.source,
                targets(def, replacement),
                children.len()
            ),
        }
    }
    for n in &def.nested {
        println!("nested {} under {}", n.path, def.nodes[n.node].name);
    }
}
