//! `--unsaved <prefabs.json> --unsaved-out <file>`: the entity prefabs (truth prefabs.json
//! `entities`) whose root BaseEntity has `enableSaving` off — what vanilla never writes to a
//! save — as a JSON list of lowercase paths.

use rsf_assets::{Library, Resolver, Value, behaviour, catalog};
use std::error::Error;
use std::path::Path;

pub fn run(dir: &Path, prefabs_json: &str, out: &str) -> Result<(), Box<dyn Error>> {
    let truth: serde_json::Value = serde_json::from_slice(&std::fs::read(prefabs_json)?)?;
    let paths: Vec<&str> = truth["entities"]
        .as_array()
        .ok_or("prefabs.json: no entities")?
        .iter()
        .filter_map(serde_json::Value::as_str)
        .collect();
    let lib = Library::open_dir(dir)?;
    let res = Resolver::new(&lib);
    let cat = catalog::build(&res);
    let (mut unsaved, mut missing) = (Vec::new(), 0);
    for path in &paths {
        let Some(root) = cat.find(&path.to_ascii_lowercase()) else {
            missing += 1;
            continue;
        };
        let off = behaviour::on_game_object(&res, root)?.into_iter().any(|b| {
            behaviour::fields(&res, b.at).is_ok_and(|v| match v.get("enableSaving") {
                Some(Value::Int(n)) => *n == 0,
                Some(Value::Bool(b)) => !b,
                _ => false,
            })
        });
        if off {
            unsaved.push(path.to_ascii_lowercase());
        }
    }
    unsaved.sort();
    println!("{} of {} entity prefabs unsaved, {missing} not in the bundles", unsaved.len(), paths.len());
    std::fs::write(out, serde_json::to_string_pretty(&unsaved)?)?;
    Ok(())
}
