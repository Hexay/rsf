//! Each dump block, ours against vanilla: turrets' target, `totalAmmo` and magazine exactly (aim in
//! ulps: UnityPlayer's native sin/cos in `Euler`/`AngleAxis` aren't libm's), NPCs' health and
//! whether they're gone exactly (position in ulps).

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;

use super::log::{Block, hex};
use crate::entity::Networkable;
use crate::entity::bounds::{eyes_position, position, rotation_of};

fn bits(v: f32) -> String {
    format!("0x{:08x}", v.to_bits())
}

/// The tap's `ent`/`turret` lines for ours' tagged entities.
pub fn ours_block(w: &World, tags: &BTreeMap<String, Entity>) -> Block {
    let mut out = Block::new();
    for (tag, &e) in tags {
        let key = |k: &str| (k.to_owned(), tag.clone());
        let Some(net) = w.get_entity(e).ok().and_then(|_| w.get::<Networkable>(e)) else {
            out.insert(key("ent"), vec!["gone".into()]);
            continue;
        };
        let ty = w.resource::<crate::truth::Prefabs>().get(net.prefab_id).map_or("?".into(), |p| p.type_name.clone());
        let (p, r) = (position(w, e).unwrap_or_default(), rotation_of(w, e));
        let mut v = vec![ty, bits(p.x), bits(p.y), bits(p.z), bits(r.x), bits(r.y), bits(r.z), bits(r.w)];
        v.push(w.get::<crate::combat::hurt::Combat>(e).map_or("-".into(), |c| bits(c.health)));
        if crate::npc::is(w, e) {
            let eyes = eyes_position(w, e);
            v.extend([bits(eyes.x), bits(eyes.y), bits(eyes.z)]);
        }
        out.insert(key("ent"), v);
        if let Some(b) = crate::autoturret::brain(w, e).filter(|b| b.player) {
            let target = b.target.and_then(|t| w.get::<Networkable>(t)).map_or(0, |n| n.id.0);
            let mag = crate::autoturret::weapon::gun(w, b).map_or(-1, |g| g.2.contents);
            let total = crate::autoturret::weapon::total_ammo(w, e);
            let a = b.aim_dir;
            out.insert(key("turret"), vec![bits(a.x), bits(a.y), bits(a.z), target.to_string(), total.to_string(), mag.to_string()]);
        }
    }
    out
}

fn ulps(a: &[String], b: &[String]) -> u32 {
    a.iter().zip(b).filter_map(|(x, y)| Some((hex(x)? as i64 - hex(y)? as i64).unsigned_abs() as u32)).max().unwrap_or(0)
}

/// Prints every difference; the totals line is what `task io:world` reports.
pub fn blocks(want: &[Block], ours: &[Block]) {
    let (mut same, mut total) = (0, 0);
    for (i, (w, o)) in want.iter().zip(ours).enumerate() {
        for ((kind, tag), v) in w {
            let g = o.get(&(kind.clone(), tag.clone()));
            let (ok, ulp) = match (kind.as_str(), g) {
                ("turret", Some(g)) => (v[3..6] == g[3..6], ulps(&v[0..3], &g[0..3])),
                ("ent", Some(g)) if v[0] == "gone" || g[0] == "gone" => (v[0] == g[0], 0),
                ("ent", Some(g)) if v[0].ends_with("NPC") => (v.get(8) == g.get(8), ulps(&v[1..4], &g[1..4])),
                ("ent", _) => continue,
                _ => (false, 0),
            };
            total += 1;
            same += usize::from(ok);
            if !ok || ulp > 0 {
                let fmt = |x: Option<&Vec<String>>| x.map_or("-".into(), |x| x.join(" "));
                println!("{} block {i} {kind} {tag}: vanilla {} | ours {} (±{ulp} ulp)", if ok { "  " } else { "!!" }, fmt(Some(v)), fmt(g));
            }
        }
    }
    if total > 0 {
        println!("turret/NPC check: {same}/{total} identical over {} dumps (target, ammo, magazine, health)", want.len());
    }
}
