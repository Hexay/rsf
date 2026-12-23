//! `replay sav near <file.sav> x z r [--prefab S] [--names F]`: a save's entities within r (XZ) of
//! a point, nearest first, each with its saved children. `replay sav diff <a.sav> <b.sav>`: every
//! field that differs, by net id. See docs/net/REPLAY.md § Which tool.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::Path;
use std::process::ExitCode;

use capdiff::names::Names;
use rsf_proto::generated::protobuf::Entity;
use rsf_proto::generated::unityengine::Vector3;
use rsf_server::config::DEFAULT_TRUTH;

use crate::events::short;

type Flags = Vec<(String, String)>;

const USAGE: &str = "usage: replay sav near <file.sav> <x> <z> <r> [--prefab S] | diff <a.sav> <b.sav>  [--names stringpool.json]";

pub fn main(args: &[String]) -> ExitCode {
    match run(args) {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("sav: {e}");
            ExitCode::from(2)
        }
    }
}

fn run(args: &[String]) -> Result<String, String> {
    let (pos, flags) = split_args(args)?;
    let default_names = format!("{DEFAULT_TRUTH}/stringpool.json");
    let names = Names::load(flag(&flags, "names").unwrap_or(&default_names))?;
    let load = |file: &String| rsf_server::world::sav::load(Path::new(file)).map(|s| s.entities).map_err(|e| e.to_string());
    let num = |s: &String| s.parse::<f32>().map_err(|e| format!("{s}: {e}"));
    match pos.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["near", _, _, _, _] => Ok(near(&load(&pos[1])?, &names, (num(&pos[2])?, num(&pos[3])?, num(&pos[4])?), flag(&flags, "prefab"))),
        ["diff", _, _] => Ok(diff(&load(&pos[1])?, &load(&pos[2])?, &names)),
        _ => Err(USAGE.into()),
    }
}

/// A row per field that differs, by net id: `uid prefab field a b`; then the records only one side has.
fn diff(a: &[Entity], b: &[Entity], names: &Names) -> String {
    let r = rsf_server::persist::compare::compare(a, b, |p| short(&names.get(p)).to_owned());
    let mut out = String::new();
    for (uid, prefab, fields) in &r.differ {
        for (field, x, y) in fields {
            let text = |v: &Option<String>| v.clone().unwrap_or_else(|| "-".into());
            let _ = writeln!(out, "{uid}\t{prefab}\t{field}\t{}\t{}", text(x), text(y));
        }
    }
    for (side, only) in [("a", &r.only_a), ("b", &r.only_b)] {
        for (uid, prefab) in only {
            let _ = writeln!(out, "{uid}\t{prefab}\t<only {side}>\t-\t-");
        }
    }
    out
}

/// Only `--k` is a flag: `regress::parse_flags` takes `-k` too, which eats negative coordinates.
fn split_args(args: &[String]) -> Result<(Vec<String>, Flags), String> {
    let (mut pos, mut flags) = (Vec::new(), Vec::new());
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.strip_prefix("--") {
            Some(k) => flags.push((k.to_owned(), it.next().ok_or(format!("{a} needs a value"))?.clone())),
            _ => pos.push(a.clone()),
        }
    }
    Ok((pos, flags))
}

fn flag<'a>(flags: &'a [(String, String)], k: &str) -> Option<&'a str> {
    flags.iter().rev().find(|f| f.0 == k).map(|f| f.1.as_str())
}

pub(crate) fn near(ents: &[Entity], names: &Names, (x, z, r): (f32, f32, f32), prefab: Option<&str>) -> String {
    let uid = |e: &Entity| e.base_networkable.as_ref().map_or(0, |n| n.uid.0);
    let mut children: HashMap<u64, Vec<&Entity>> = HashMap::new();
    let mut roots = Vec::new();
    for e in ents {
        match e.parent.as_ref().map(|p| p.uid.0).filter(|&p| p != 0) {
            Some(p) => children.entry(p).or_default().push(e),
            None => {
                let Some(b) = &e.base_entity else { continue };
                let d = (b.pos.x - x).hypot(b.pos.z - z);
                if d <= r {
                    roots.push((d, e));
                }
            }
        }
    }
    roots.sort_by(|a, b| a.0.total_cmp(&b.0).then(uid(a.1).cmp(&uid(b.1))));
    let matches = |e: &Entity| prefab.is_none_or(|p| name(e, names).contains(p));
    let mut out = String::new();
    for (d, e) in roots {
        let kids = children.get(&uid(e)).map_or(&[][..], Vec::as_slice);
        if !matches(e) && !kids.iter().any(|k| matches(k)) {
            continue;
        }
        _ = writeln!(out, "{} d={d:.2}", line(e, names));
        for k in kids {
            _ = writeln!(out, "  child {} (local)", line(k, names));
        }
    }
    if out.is_empty() {
        out = format!("no saved entity within {r} of ({x}, {z})\n");
    }
    out
}

fn name(e: &Entity, names: &Names) -> String {
    e.base_networkable.as_ref().map_or_else(|| "?".into(), |n| short(&names.get(n.prefab_id)).to_owned())
}

fn line(e: &Entity, names: &Names) -> String {
    let id = e.base_networkable.as_ref().map_or(0, |n| n.uid.0);
    let v = |v: &Vector3| format!("{},{},{}", v.x, v.y, v.z);
    let wires = e.io_entity.as_ref().map_or_else(String::new, |io| {
        let outs: Vec<String> = io.outputs.iter().map(|o| format!("{}:{}", o.connected_id.0, o.connected_to_slot)).collect();
        if outs.iter().all(|o| o.starts_with("0:")) { String::new() } else { format!(" out=[{}]", outs.join(",")) }
    });
    match &e.base_entity {
        Some(b) => {
            let sync = b.sync_vars.as_ref().map_or_else(String::new, |s| format!(" sync={}", s.iter().map(|x| format!("{x:02x}")).collect::<String>()));
            format!("{id} {} pos={} rot={} flags={}{sync}{wires}", name(e, names), v(&b.pos), v(&b.rot), b.flags)
        }
        None => format!("{id} {} (no BaseEntity){wires}", name(e, names)),
    }
}

#[cfg(test)]
mod tests {
    use rsf_proto::generated::global::NetworkableId;
    use rsf_proto::generated::protobuf::{BaseEntity, BaseNetworkable, ParentInfo};

    use super::*;

    fn ent(uid: u64, prefab: u32, pos: (f32, f32), parent: u64) -> Entity {
        Entity {
            base_networkable: Some(Box::new(BaseNetworkable { uid: NetworkableId(uid), prefab_id: prefab, ..Default::default() })),
            base_entity: Some(Box::new(BaseEntity { pos: Vector3 { x: pos.0, y: 1.0, z: pos.1 }, ..Default::default() })),
            parent: (parent != 0).then(|| Box::new(ParentInfo { uid: NetworkableId(parent), bone: 0 })),
            ..Default::default()
        }
    }

    #[test]
    fn nearest_first_with_children_and_prefab_filter() {
        let names = Names::from_pairs([(1, "assets/x/minicopter.entity.prefab".into()), (2, "assets/y/box.prefab".into())]);
        let ents = [ent(10, 2, (5.0, 0.0), 0), ent(11, 1, (1.0, 1.0), 0), ent(12, 2, (0.5, 0.0), 11), ent(13, 2, (50.0, 0.0), 0)];
        let out = near(&ents, &names, (0.0, 0.0, 10.0), None);
        let lines: Vec<_> = out.lines().collect();
        assert_eq!(lines.len(), 3, "{out}");
        assert!(lines[0].starts_with("11 minicopter.entity pos=1,1,1"), "{out}");
        assert!(lines[1].starts_with("  child 12 box"), "{out}");
        assert!(lines[2].starts_with("10 box") && lines[2].ends_with("d=5.00"), "{out}");
        let out = near(&ents, &names, (0.0, 0.0, 10.0), Some("minicopter"));
        assert_eq!(out.lines().count(), 2, "{out}");
    }

    #[test]
    fn negative_coordinates_are_positionals() -> Result<(), String> {
        let args: Vec<String> = ["near", "f.sav", "-12.5", "--prefab", "box", "-3", "4"].map(String::from).into();
        let (pos, flags) = split_args(&args)?;
        assert_eq!(pos, ["near", "f.sav", "-12.5", "-3", "4"]);
        assert_eq!(flag(&flags, "prefab"), Some("box"));
        Ok(())
    }
}
