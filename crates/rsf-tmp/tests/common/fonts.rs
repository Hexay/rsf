//! Font tables (JSON by serialized field name, as `tmporacle` reads them) -> `FontSource`s.

use std::path::PathBuf;

use rsf_tmp::font::*;
use serde_json::Value;

use super::{flag, float, int};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Tracked synthetic tables first, then the player's exported ones (`rsf-assets-tmpfont`, untracked).
fn table(stem: &str) -> Option<Value> {
    let file = format!("{stem}.json");
    let text = [root().join("data/vectors/ui/tmp/fonts"), root().join("out/uioracle/fonts")].iter().find_map(|d| std::fs::read_to_string(d.join(&file)).ok())?;
    Some(serde_json::from_str(&text).unwrap())
}

fn u(v: &Value) -> u32 {
    u32::try_from(v.as_u64().unwrap()).unwrap()
}

fn face(f: &Value) -> FaceInfo {
    FaceInfo {
        point_size: float(&f["m_PointSize"]),
        scale: float(&f["m_Scale"]),
        line_height: float(&f["m_LineHeight"]),
        ascent_line: float(&f["m_AscentLine"]),
        cap_line: float(&f["m_CapLine"]),
        mean_line: float(&f["m_MeanLine"]),
        baseline: float(&f["m_Baseline"]),
        descent_line: float(&f["m_DescentLine"]),
        superscript_offset: float(&f["m_SuperscriptOffset"]),
        superscript_size: float(&f["m_SuperscriptSize"]),
        subscript_offset: float(&f["m_SubscriptOffset"]),
        subscript_size: float(&f["m_SubscriptSize"]),
        underline_offset: float(&f["m_UnderlineOffset"]),
        underline_thickness: float(&f["m_UnderlineThickness"]),
        strikethrough_offset: float(&f["m_StrikethroughOffset"]),
        strikethrough_thickness: float(&f["m_StrikethroughThickness"]),
        tab_width: float(&f["m_TabWidth"]),
    }
}

fn glyph(g: &Value) -> Glyph {
    let (m, r) = (&g["m_Metrics"], &g["m_GlyphRect"]);
    Glyph {
        index: u(&g["m_Index"]),
        metrics: GlyphMetrics {
            width: float(&m["m_Width"]),
            height: float(&m["m_Height"]),
            horizontal_bearing_x: float(&m["m_HorizontalBearingX"]),
            horizontal_bearing_y: float(&m["m_HorizontalBearingY"]),
            horizontal_advance: float(&m["m_HorizontalAdvance"]),
        },
        rect: GlyphRect { x: int(&r["m_X"]), y: int(&r["m_Y"]), width: int(&r["m_Width"]), height: int(&r["m_Height"]) },
        scale: float(&g["m_Scale"]),
        atlas_index: int(&g["m_AtlasIndex"]),
    }
}

fn value_record(v: &Value) -> ValueRecord {
    ValueRecord { x_placement: float(&v["m_XPlacement"]), y_placement: float(&v["m_YPlacement"]), x_advance: float(&v["m_XAdvance"]), y_advance: float(&v["m_YAdvance"]) }
}

fn pair(p: &Value) -> PairRecord {
    let (a, b) = (&p["m_FirstAdjustmentRecord"], &p["m_SecondAdjustmentRecord"]);
    PairRecord {
        first_glyph: u(&a["m_GlyphIndex"]),
        first: value_record(&a["m_GlyphValueRecord"]),
        second_glyph: u(&b["m_GlyphIndex"]),
        second: value_record(&b["m_GlyphValueRecord"]),
        feature_lookup_flags: int(&p["m_FeatureLookupFlags"]),
    }
}

fn mark(m: &Value, base: &str, anchor: &str, mark: &str, adjust: &str) -> MarkRecord {
    MarkRecord {
        base_glyph: u(&m[base]),
        anchor_x: float(&m[anchor]["m_XCoordinate"]),
        anchor_y: float(&m[anchor]["m_YCoordinate"]),
        mark_glyph: u(&m[mark]),
        adjust_x: float(&m[adjust]["m_XPositionAdjustment"]),
        adjust_y: float(&m[adjust]["m_YPositionAdjustment"]),
    }
}

fn list<T>(v: &Value, f: impl FnMut(&Value) -> T) -> Vec<T> {
    v.as_array().into_iter().flatten().map(f).collect()
}

fn material(m: &Value) -> Material {
    let names = |k: &str| match &m[k] {
        Value::Object(o) => o.keys().cloned().collect(),
        other => list(other, |n| n.as_str().unwrap().to_owned()).into_iter().collect(),
    };
    Material {
        name: m["name"].as_str().unwrap().to_owned(),
        floats: m["floats"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), float(v))).collect(),
        textures: names("textures"),
        keywords: names("keywords"),
    }
}

/// The arena for a scenario: `stem` first, then every font it reaches. `None` when a table is not on this machine.
pub fn load(stem: &str) -> Option<Vec<FontSource>> {
    let mut stems = vec![stem.to_owned()];
    let mut sources = Vec::new();
    while sources.len() < stems.len() {
        let t = table(&stems[sources.len()])?;
        let mut index = |v: &Value| -> Option<usize> {
            let s = v.as_str()?;
            // Dynamic fonts are left out of a chain, as TmpFonts.Reference does.
            if table(s).is_some_and(|t| int(&t["m_AtlasPopulationMode"]) != 0) {
                return None;
            }
            Some(stems.iter().position(|k| k == s).unwrap_or_else(|| {
                stems.push(s.to_owned());
                stems.len() - 1
            }))
        };
        let features = &t["m_FontFeatureTable"];
        let weights = list(&t["m_FontWeightTable"], |w| (index(&w["regularTypeface"]), index(&w["italicTypeface"])));
        let fallbacks = t["m_FallbackFontAssetTable"].as_array().into_iter().flatten().filter_map(&mut index).collect();
        sources.push(FontSource {
            name: t["name"].as_str().unwrap().to_owned(),
            version: t["m_Version"].as_str().unwrap().to_owned(),
            face: face(&t["m_FaceInfo"]),
            glyphs: list(&t["m_GlyphTable"], glyph),
            characters: list(&t["m_CharacterTable"], |c| CharacterEntry { unicode: u(&c["m_Unicode"]), glyph_index: u(&c["m_GlyphIndex"]), scale: float(&c["m_Scale"]) }),
            atlas_width: int(&t["m_AtlasWidth"]),
            atlas_height: int(&t["m_AtlasHeight"]),
            atlas_padding: int(&t["m_AtlasPadding"]),
            atlas_population_mode: int(&t["m_AtlasPopulationMode"]),
            atlas_render_mode: int(&t["m_AtlasRenderMode"]),
            is_multi_atlas_textures_enabled: t.get("m_IsMultiAtlasTexturesEnabled").is_some_and(flag),
            pairs: list(&features["m_GlyphPairAdjustmentRecords"], pair),
            mark_to_base: list(&features["m_MarkToBaseAdjustmentRecords"], |m| mark(m, "m_BaseGlyphID", "m_BaseGlyphAnchorPoint", "m_MarkGlyphID", "m_MarkPositionAdjustment")),
            mark_to_mark: list(&features["m_MarkToMarkAdjustmentRecords"], |m| mark(m, "m_BaseMarkGlyphID", "m_BaseMarkGlyphAnchorPoint", "m_CombiningMarkGlyphID", "m_CombiningMarkPositionAdjustment")),
            weights,
            fallbacks,
            normal_style: float(&t["normalStyle"]),
            normal_spacing_offset: float(&t["normalSpacingOffset"]),
            bold_style: float(&t["boldStyle"]),
            bold_spacing: float(&t["boldSpacing"]),
            italic_style: u8::try_from(int(&t["italicStyle"])).unwrap(),
            tab_size: u8::try_from(int(&t["tabSize"])).unwrap(),
            material: material(&t["m_Material"]),
        });
    }
    Some(sources)
}
