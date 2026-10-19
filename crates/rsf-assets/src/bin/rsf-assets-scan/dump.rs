//! `--dump-trees <class>[,<class>...]`: every distinct type tree of those classes, by hash.

use rsf_assets::Section;
use rsf_assets::typetree::Node;
use std::collections::BTreeMap;

struct Seen {
    objects: u64,
    files: u64,
    text: String,
}

fn render(nodes: &[Node]) -> String {
    nodes
        .iter()
        .map(|n| {
            format!(
                "{:indent$}{} {} size={} flags={:#x}\n",
                "",
                n.type_name,
                n.name,
                n.byte_size,
                n.meta_flag,
                indent = n.level as usize * 2
            )
        })
        .collect()
}

pub fn print(sections: &[(usize, Section<'_>)], classes: &[i32]) {
    let mut seen: BTreeMap<(i32, u64), Seen> = BTreeMap::new();
    for (_, s) in sections {
        for t in &s.sf.types {
            if !classes.contains(&t.class_id) || t.nodes.is_empty() {
                continue;
            }
            let e = seen.entry((t.class_id, t.hash)).or_insert_with(|| Seen {
                objects: 0,
                files: 0,
                text: render(&t.nodes),
            });
            e.files += 1;
        }
        for o in &s.sf.objects {
            let t = &s.sf.types[o.type_index];
            if let Some(e) = seen.get_mut(&(o.class_id, t.hash)) {
                e.objects += 1;
            }
        }
    }
    for ((class, hash), e) in &seen {
        println!(
            "== class {class} hash {hash:#018x}: {} objects in {} files\n{}",
            e.objects, e.files, e.text
        );
    }
}
