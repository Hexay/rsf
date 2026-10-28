//! `fidelity statediff` matching and flags on the fixture pair in tests/fixtures/state.

use fidelity::state::StateFile;
use fidelity::statediff::{self, Finding, Kind, Report, Tol, allow};
use std::path::Path;

fn load(name: &str) -> Result<StateFile, String> {
    StateFile::read(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/state").join(name))
}

fn fixture_report() -> Result<Report, String> {
    Ok(statediff::diff(&load("a.json")?, &load("b.json")?, Tol::default(), ("a", "b")))
}

fn find<'a>(r: &'a Report, key: &str, kind: Kind) -> Result<&'a Finding, String> {
    r.findings
        .iter()
        .find(|f| f.key == key && f.kind == kind)
        .ok_or_else(|| format!("no {kind:?} finding {key}; have {:#?}", r.findings.iter().map(|f| &f.key).collect::<Vec<_>>()))
}

fn has_flag(f: &Finding, needle: &str) -> bool {
    f.flags.iter().any(|x| x.contains(needle))
}

#[test]
fn globals_values_types_and_one_side_names() -> Result<(), String> {
    let r = fixture_report()?;
    assert!(r.findings.iter().all(|f| f.key != "globals.TOD_Fogginess"), "within tolerance");
    let fog = find(&r, "globals.TOD_FogColor", Kind::Value)?;
    assert!(has_flag(fog, "colour space? b = linear(a)"), "{:?}", fog.flags);
    let sun = find(&r, "globals.TOD_SunDirection", Kind::Value)?;
    assert!(has_flag(sun, "b = a.(x,y,-z)"), "{:?}", sun.flags);
    let steps = find(&r, "globals._StepCount", Kind::Type)?;
    assert!(has_flag(steps, "int vs vector"), "{:?}", steps.flags);
    assert!(r.findings.iter().all(|f| !(f.key == "globals._StepCount" && f.kind == Kind::Value)));
    find(&r, "globals._VanillaOnly", Kind::OnlyA)?;
    find(&r, "globals.rsf:near", Kind::OnlyB)?;
    let kw = find(&r, "keywords", Kind::Keywords)?;
    assert_eq!(kw.a, Some(serde_json::json!(["SHADOWS_SCREEN"])));
    let by = find(&r, "globals.TOD_Brightness", Kind::Value)?;
    assert!(has_flag(by, "scale factor? x2.00000 shared by 2 in globals"), "{:?}", by.flags);
    Ok(())
}

#[test]
fn materials_match_instances_and_flag_shared_factors() -> Result<(), String> {
    let r = fixture_report()?;
    let leaves = find(&r, "materials.Leaves|Core/Foliage.props._BaseColor", Kind::Value)?;
    assert!(has_flag(leaves, "x0.50000 (all components)"), "{:?}", leaves.flags);
    assert!(has_flag(leaves, "shared by 2 in material_props-prop:_BaseColor"), "{:?}", leaves.flags);
    assert!(has_flag(leaves, "b uploaded as linear"), "{:?}", leaves.flags);
    assert!(has_flag(leaves, "compared in linear"), "{:?}", leaves.flags);
    let grass = find(&r, "materials.Grass|Core/Foliage.props._BaseColor", Kind::Value)?;
    assert!(has_flag(grass, "shared by 2 in material_props-prop:_BaseColor"), "{:?}", grass.flags);
    find(&r, "materials.Leaves|Core/Foliage.keywords", Kind::Keywords)?;
    find(&r, "materials.Rock|Rust/Standard", Kind::OnlyA)?;
    assert!(r.findings.iter().all(|f| !f.key.contains("_Roughness")), "equal props stay quiet");
    assert_eq!(r.matched.get("materials"), Some(&2));
    Ok(())
}

#[test]
fn compute_objects_lights_and_draws() -> Result<(), String> {
    let r = fixture_report()?;
    assert!(r.findings.iter().all(|f| !f.key.contains("_Coverage")), "paired by name across shader names");
    find(&r, "compute.rust_clouds_march._Absorption", Kind::OnlyB)?;
    let lerp = find(&r, "objects.TOD_Sky.LerpValue", Kind::Value)?;
    assert!((lerp.rel - 0.1).abs() < 1e-9, "{}", lerp.rel);
    let light = find(&r, "lights.Directional Light~Sun.intensity", Kind::Value)?;
    assert!((light.abs - 1.0).abs() < 1e-9);
    find(&r, "draws.1 Rust/Standard|Deferred|", Kind::OnlyA)?;
    assert!(r.findings.iter().all(|f| !f.key.starts_with("draws.0~0")), "keyword order ignored, cbuffers equal");
    let first_value = r.findings.iter().find(|f| f.kind == Kind::Value).map(|f| f.key.as_str());
    assert_eq!(first_value, Some("globals.TOD_SunDirection"), "sorted by relative error");
    Ok(())
}

#[test]
fn allow_list_and_exit_codes() -> Result<(), String> {
    let a = load("a.json")?;
    let same = statediff::diff(&a, &a, Tol::default(), ("a", "a"));
    assert!(same.findings.is_empty() && same.exit_code() == 0);
    let mut r = fixture_report()?;
    assert_eq!(r.exit_code(), 1);
    let list = allow::parse("[[allow]]\nkey = '*'\nreason = 'fixture'\n")?;
    allow::apply(&mut r.findings, &list, "beach_noon");
    assert_eq!(r.exit_code(), 0);
    let mut r = fixture_report()?;
    let list = allow::parse("[[allow]]\nkey = 'globals.TOD_*'\nkind = 'value'\nscene = 'beach*'\nreason = 'x'\n")?;
    allow::apply(&mut r.findings, &list, "beach_noon");
    assert!(find(&r, "globals.TOD_FogColor", Kind::Value)?.allowed.is_some());
    assert!(find(&r, "globals._StepCount", Kind::Type)?.allowed.is_none());
    assert!(allow::parse("[[allow]]\nkey = 'x'\nreason = ' '\n").is_err());
    let checked_in = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/fidelity/state-allow.toml");
    allow::load(&checked_in)?;
    Ok(())
}

#[test]
fn globs_tolerances_and_reports() -> Result<(), String> {
    assert!(allow::glob("a*c", "abbc") && allow::glob("*", "") && allow::glob("a.b", "a.b"));
    assert!(!allow::glob("a*a", "a") && !allow::glob("a", "ab") && allow::glob("*x*", "axb"));
    let sh = statediff::value::numeric(&[0.0, 0.0, 0.0, 0.0328], &[0.0, 0.0, 0.0, 0.0229], Tol::default());
    assert!(sh.is_some_and(|d| d.flags.iter().all(|f| !f.contains("colour space"))), "zero rgb is no evidence");
    let m = |noise: f64, x: f64| {
        let mut v = [0.0; 16];
        v[0] = x;
        v[1] = noise;
        v[2] = 17411.8;
        v[15] = 1.0;
        v
    };
    let num = statediff::value::numeric;
    assert!(num(&m(0.000447, -24430.08), &m(0.0, -24430.08), Tol::default()).is_none(), "noise beside 1e4 in a column");
    assert!(num(&m(0.0, -24430.08), &m(0.0, 27047.6), Tol::default()).is_some(), "a real matrix difference");
    let t = Tol::parse("rel=1e-2")?;
    assert_eq!((t.rel, t.abs), (1e-2, Tol::default().abs));
    assert!(Tol::parse("bogus=1").is_err());
    let r = fixture_report()?;
    let md = statediff::report::markdown(&r);
    assert!(md.contains("## Value mismatches") && md.contains("## Only in a") && md.contains("colour space?"));
    let mut bad = load("a.json")?;
    bad.schema = 2;
    let dir = std::env::temp_dir().join(format!("statediff-test-{}", std::process::id()));
    let path = dir.join("bad.json");
    bad.write(&path).map_err(|e| e.to_string())?;
    assert!(StateFile::read(&path).is_err(), "schema mismatch is bad input");
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}
