//! `ConstructionGrade.CostToBuild` against the dump (`RSF_TRUTH`, default out/truth/25675327):
//! from grade None every grade of every construction costs exactly the dump's `costToBuild`.

use std::path::PathBuf;

use crate::building::defs::grade;

fn truth_dir() -> PathBuf {
    std::env::var_os("RSF_TRUTH").map_or_else(
        || {
            PathBuf::from(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../out/truth/25675327"
            ))
        },
        PathBuf::from,
    )
}

#[test]
#[ignore = "needs out/truth (or RSF_TRUTH)"]
fn cost_to_build_from_none_is_the_dumps() {
    let dir = truth_dir();
    let truth = crate::truth::load(&dir).unwrap();
    let src = crate::building::source::BuildingSource::read(&dir, None).unwrap();
    let defs = crate::building::load::defs(&src, &truth.items);
    let mut n = 0;
    for c in defs.constructions.values() {
        for g in &c.grades {
            assert_eq!(
                defs.cost_to_build(c, g, grade::NONE, 1.0),
                g.cost,
                "{} {}",
                c.path,
                g.asset
            );
            n += 1;
        }
    }
    assert!(n > 100, "{n} grades");
}
