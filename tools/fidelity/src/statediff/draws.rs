//! Layer B draws (when either file has them): paired in sequence order by shader + pass +
//! keyword set, then their constant buffers by name.

use super::Kind;
use super::sections::Ctx;
use super::value::entry_of;
use crate::state::Draw;
use serde_json::json;

fn signature(d: &Draw) -> String {
    let mut kw = d.keywords.clone();
    kw.sort();
    format!(
        "{}|{}|{}",
        d.shader.as_deref().unwrap_or("?"),
        d.pass.as_deref().unwrap_or("?"),
        kw.join(" ")
    )
}

pub fn compare(c: &mut Ctx, a: &[Draw], b: &[Draw]) {
    if a.is_empty() && b.is_empty() {
        return;
    }
    let sb: Vec<String> = b.iter().map(signature).collect();
    let mut used = vec![false; b.len()];
    let mut next = 0;
    for da in a {
        let sig = signature(da);
        let hit = (next..b.len()).find(|&j| !used[j] && sb[j] == sig);
        let Some(j) = hit else {
            c.only(format!("draws.{} {sig}", da.seq), Kind::OnlyA, Some(json!(da.kind)));
            continue;
        };
        used[j] = true;
        next = j + 1;
        let db = &b[j];
        let id = format!("draws.{}~{} {sig}", da.seq, db.seq);
        for (name, va) in &da.cbuffers {
            let key = format!("{id}.{name}");
            match db.cbuffers.get(name) {
                Some(vb) => c.pair("draws", key, &entry_of(va), &entry_of(vb), vec![id.clone()]),
                None => c.only(key, Kind::OnlyA, Some(va.clone())),
            }
        }
        for (name, vb) in db.cbuffers.iter().filter(|(n, _)| !da.cbuffers.contains_key(*n)) {
            c.only(format!("{id}.{name}"), Kind::OnlyB, Some(vb.clone()));
        }
    }
    for (db, sig) in b.iter().zip(&sb).zip(&used).filter(|(_, u)| !**u).map(|(x, _)| x) {
        c.only(format!("draws.{} {sig}", db.seq), Kind::OnlyB, Some(json!(db.kind)));
    }
}
