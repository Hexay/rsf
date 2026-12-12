use super::{Fonts, stem};
use crate::tests::TestResult;
use crate::{Library, Resolver, install};
use serde_json::Value as Json;
use std::collections::HashSet;

fn is_float(v: &Json) -> bool {
    v.as_str().is_some_and(|s| s.len() == 10 && s.starts_with("0x"))
}

#[test]
fn stems_keep_only_lowercase_letters_and_digits() {
    assert_eq!(stem("Some Font-Bold SDF_2"), "some-font-bold-sdf-2");
}

#[test]
#[ignore = "needs the Rust client install"]
fn every_font_exports_its_tables_with_references_resolved() -> TestResult {
    let Some(dir) = install::client_bundles() else {
        eprintln!("skipped: no client install");
        return Ok(());
    };
    let lib = Library::open_dir(&dir)?;
    let res = Resolver::new(&lib);
    let fonts = Fonts::find(&res)?;
    assert!(!fonts.list.is_empty(), "no TMP_FontAsset in the install");
    let stems: HashSet<&str> = fonts.list.iter().map(|f| f.stem.as_str()).collect();
    assert_eq!(stems.len(), fonts.list.len(), "stems collide");
    let mut with_material = 0;
    for f in &fonts.list {
        let v = fonts.export(f)?;
        assert_eq!(v["stem"], f.stem.as_str());
        assert_eq!(v["name"], f.name.as_str());
        assert!(v.get("m_UsedGlyphRects").is_none() && v.get("m_FreeGlyphRects").is_none());
        assert!(v["m_GlyphTable"].is_array() && v["m_CharacterTable"].is_array(), "{}", f.name);
        assert!(is_float(&v["m_FaceInfo"]["m_PointSize"]), "{}", f.name);
        assert!(v["m_Script"].is_null() && v["m_AtlasWidth"].is_i64(), "{}", f.name);
        for fallback in v["m_FallbackFontAssetTable"].as_array().ok_or("no fallback table")? {
            let known = fallback.as_str().is_some_and(|s| stems.contains(s));
            assert!(fallback.is_null() || known, "{}: fallback {fallback}", f.name);
        }
        let material = &v["m_Material"];
        if !material.is_null() {
            with_material += 1;
            assert!(is_float(&material["floats"]["_GradientScale"]), "{}", f.name);
            assert!(material["keywords"].is_array(), "{}", f.name);
        }
    }
    assert!(with_material > 0, "no font asset's material resolved");
    Ok(())
}
