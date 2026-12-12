//! Crafting data and parsing: `GetCraftTime` over the whole 26139947 dump (ignored: needs
//! `out/truth`), console argument splitting.

use std::path::Path;

use crate::console_args::split_args;
use crate::truth;

const OUT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out");

#[test]
#[ignore = "needs out/truth/26139947"]
fn every_blueprint_crafts_in_the_time_vanilla_computes() {
    let t = truth::load(&Path::new(OUT).join("truth/26139947")).unwrap();
    assert!(t.blueprints.len() > 600, "{}", t.blueprints.len());
    let mut bad = Vec::new();
    for bp in t.blueprints.iter() {
        let def = t.items.get(bp.itemid).unwrap();
        if bp.craft_time(def) != bp.dumped_craft_time {
            bad.push((
                def.shortname.clone(),
                bp.craft_time(def),
                bp.dumped_craft_time,
            ));
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
    let planner = t.items.by_name("building.planner").unwrap().itemid;
    assert!(t.blueprints.is_default(planner));
    let spear = t.items.by_name("spear.wooden").unwrap();
    assert_eq!(
        t.blueprints.get(spear.itemid).unwrap().craft_time(spear),
        15.0
    );
}

#[test]
fn console_arguments_split_on_spaces_outside_quotes() {
    assert_eq!(
        split_args(r#""1525520776" "1" "0" "True" "0""#),
        ["1525520776", "1", "0", "True", "0"]
    );
    assert_eq!(split_args(r#"12  "a b" """#), ["12", "a b", ""]);
    assert!(split_args("").is_empty());
}
