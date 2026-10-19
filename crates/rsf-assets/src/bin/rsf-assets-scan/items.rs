//! `--items`: loads `ItemDefs`, prints count and timings, and compares them with the server
//! truth dump's `items.json` (the oracle, never a data source) when it exists.
//! `--root-scripts <a,b>`: the root GameObject's scripts of each prefab path.

use rsf_assets::items::{CATEGORIES, ItemDef, ItemDefs, MeleeDef};
use rsf_assets::{Library, Resolver, behaviour, catalog};
use serde_json::Value as Json;
use std::collections::HashMap;
use std::error::Error;
use std::path::Path;
use std::time::Instant;

const TRUTH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../out/truth/25675327/items.json"
);
const MUST_MATCH: &[&str] = &[
    "rock",
    "stonehatchet",
    "hatchet",
    "pickaxe",
    "stone.pickaxe",
    "torch",
    "wood",
    "stones",
    "cloth",
    "box.wooden",
    "box.wooden.large",
];
const SHOW: usize = 12;

pub fn run(dir: &Path, truth: Option<&str>) -> Result<(), Box<dyn Error>> {
    let t = Instant::now();
    let lib = Library::open_dir(dir)?;
    let res = Resolver::new(&lib);
    let cat = catalog::build(&res);
    let t_cat = t.elapsed().as_secs_f64();
    let t = Instant::now();
    let items = ItemDefs::load(&res, &cat)?;
    let t_items = t.elapsed().as_secs_f64();
    let melee = items.iter().filter(|i| i.melee.is_some()).count();
    let held = items.iter().filter(|i| i.held_prefab.is_some()).count();
    println!(
        "{} items ({held} held, {melee} melee), {} skipped; library+catalog {t_cat:.2}s, items {t_items:.2}s",
        items.len(),
        items.skipped().len()
    );
    for s in items.skipped().iter().take(SHOW) {
        println!("  skipped {s}");
    }
    let path = truth.unwrap_or(TRUTH);
    if !Path::new(path).is_file() {
        println!("no truth at {path}; nothing to compare");
        return Ok(());
    }
    compare(&items, &serde_json::from_slice(&std::fs::read(path)?)?)
}

pub fn root_scripts(dir: &Path, paths: &str) -> Result<(), Box<dyn Error>> {
    let lib = Library::open_dir(dir)?;
    let res = Resolver::new(&lib);
    let cat = catalog::build(&res);
    for p in paths.split(',') {
        match behaviour::root_scripts(&res, &cat, p) {
            Ok(s) => println!("{p}: {}", s.join(", ")),
            Err(e) => println!("{p}: <{e}>"),
        }
    }
    Ok(())
}

/// A truth item in `ItemDef` shape.
fn truth_def(j: &Json) -> Option<ItemDef> {
    let int = |k: &str| j.get(k)?.as_i64().map(|i| i as i32);
    let held = j.get("heldEntity").filter(|h| !h.is_null());
    let f = |k: &str| held?.get(k)?.as_f64().map(|x| x as f32);
    let melee = match (f("repeatDelay"), f("maxDistance"), f("attackRadius")) {
        (Some(repeat_delay), Some(max_distance), Some(attack_radius)) => Some(MeleeDef {
            repeat_delay,
            max_distance,
            attack_radius,
        }),
        _ => None,
    };
    let category = j.get("category")?.as_str()?;
    Some(ItemDef {
        itemid: int("itemid")?,
        shortname: j.get("shortname")?.as_str()?.to_string(),
        display_name: j.get("displayName")?.as_str()?.to_string(),
        category: CATEGORIES.iter().position(|c| *c == category)? as i32,
        stackable: int("stackable")?,
        // `heldEntity` is only dumped for HeldEntity roots; weapon mods and racks still spawn.
        held_prefab: j
            .get("components")?
            .as_array()?
            .iter()
            .find(|c| c.get("$type").and_then(Json::as_str) == Some("ItemModEntity"))
            .and_then(|c| c.get("entityPrefab")?.as_str())
            .map(str::to_ascii_lowercase),
        melee,
    })
}

/// Field names where `ours` differs from `truth`.
fn diff(ours: &ItemDef, truth: &ItemDef) -> Vec<&'static str> {
    let mut out = Vec::new();
    let checks = [
        ("shortname", ours.shortname == truth.shortname),
        ("display_name", ours.display_name == truth.display_name),
        ("category", ours.category == truth.category),
        ("stackable", ours.stackable == truth.stackable),
        ("held_prefab", ours.held_prefab == truth.held_prefab),
        ("melee", ours.melee == truth.melee),
    ];
    for (name, same) in checks {
        if !same {
            out.push(name);
        }
    }
    out
}

fn field(i: &ItemDef, name: &str) -> String {
    match name {
        "shortname" => i.shortname.clone(),
        "display_name" => format!("{:?}", i.display_name),
        "category" => i.category.to_string(),
        "stackable" => i.stackable.to_string(),
        "held_prefab" => format!("{:?}", i.held_prefab),
        _ => format!("{:?}", i.melee),
    }
}

fn compare(items: &ItemDefs, truth: &Json) -> Result<(), Box<dyn Error>> {
    let list = truth.as_array().ok_or("items.json is not an array")?;
    let truth: Vec<ItemDef> = list.iter().filter_map(truth_def).collect();
    println!(
        "truth: {} items ({} unreadable)",
        truth.len(),
        list.len() - truth.len()
    );
    let mut by_field: HashMap<&str, Vec<String>> = HashMap::new();
    let mut mismatched = 0;
    let mut missing = Vec::new();
    for t in &truth {
        let Some(ours) = items.get(t.itemid) else {
            missing.push(t.shortname.as_str());
            continue;
        };
        let d = diff(ours, t);
        mismatched += usize::from(!d.is_empty());
        for f in d {
            by_field.entry(f).or_default().push(format!(
                "    {}: ours {} | truth {}",
                t.shortname,
                field(ours, f),
                field(t, f)
            ));
        }
    }
    let extra = items.len().saturating_sub(truth.len() - missing.len());
    println!(
        "{mismatched} mismatched, {} only in truth, {extra} only in client",
        missing.len()
    );
    println!("  only in truth: {:?}", &missing[..missing.len().min(SHOW)]);
    let mut fields: Vec<_> = by_field.into_iter().collect();
    fields.sort();
    for (f, lines) in fields {
        println!("  {f}: {}", lines.len());
        lines.iter().take(SHOW).for_each(|l| println!("{l}"));
    }
    let mut failed = Vec::new();
    for name in MUST_MATCH {
        let ok = truth
            .iter()
            .find(|t| t.shortname == *name)
            .is_some_and(|t| items.get(t.itemid).is_some_and(|o| diff(o, t).is_empty()));
        if !ok {
            failed.push(*name);
        }
    }
    if failed.is_empty() {
        println!("must-match items: all {} exact", MUST_MATCH.len());
        Ok(())
    } else {
        Err(format!("must-match items differ: {failed:?}").into())
    }
}
