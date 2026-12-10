use rsf_server::determinism::census;
use rsf_server::rand::UnityRandom;

fn ahead(s: [u32; 4], n: usize) -> [u32; 4] {
    let mut g = UnityRandom::from_state(s);
    (0..n).for_each(|_| _ = g.next_u32());
    g.s
}

/// An outer call longer than 65,536 draws (a 250-attempt SubFill) keeps the draws its nested calls don't own.
#[test]
fn long_record_keeps_its_own_draws() {
    let s0 = [1, 2, 3, 4];
    let (inner0, inner1, end) = (ahead(s0, 10), ahead(s0, 70_010), ahead(s0, 70_020));
    let rec = |site: &str, a: [u32; 4], b: [u32; 4]| {
        serde_json::json!({ "f": 5, "site": site, "s0": a, "s1": b }).to_string()
    };
    let dir = std::env::temp_dir().join(format!("rsf-census-reach-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("det-rand.jsonl");
    std::fs::write(&file, [rec("Inner.Draw", inner0, inner1), rec("Outer.Fill", s0, end)].join("\n")).unwrap();
    let draws = census::load(&file);
    std::fs::remove_dir_all(&dir).unwrap();
    let draws = draws.unwrap();
    let count = |site: &str| draws.iter().filter(|d| d.site == site).count();
    assert_eq!((count("Inner.Draw"), count("Outer.Fill")), (70_000, 20));
    assert_eq!(draws.first().map(|d| (d.site.as_str(), d.s0)), Some(("Outer.Fill", s0)));
}
