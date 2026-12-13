//! A scenario's `pre` -> the component, as TmpKind.Run builds it.

use rsf_tmp::TextState;
use rsf_tmp::font::Fonts;
use rsf_tmp::settings::Settings;
use rsf_tmp::types::{Color32, V2, V4, v2};
use serde_json::Value;

use super::{flag, float, fonts, int};

fn codes(v: Option<&Value>) -> impl Iterator<Item = u32> + '_ {
    v.and_then(Value::as_array).into_iter().flatten().map(|c| c.as_u64().unwrap() as u32)
}

/// TmpFonts.ResetStatics: the oracle's `TMP_Settings` defaults, then the scenario's `settings`.
fn settings(pre: &Value) -> Settings {
    let mut s = Settings::default();
    for (name, v) in pre.get("settings").and_then(Value::as_object).into_iter().flatten() {
        match name.as_str() {
            "m_missingGlyphCharacter" => s.missing_glyph_character = v.as_u64().unwrap() as u32,
            "m_UseModernHangulLineBreakingRules" => s.use_modern_hangul_line_breaking_rules = flag(v),
            "leading" => s.leading_characters = codes(Some(v)).collect(),
            "following" => s.following_characters = codes(Some(v)).collect(),
            other => panic!("settings field {other}"),
        }
    }
    s
}

fn byte(v: &Value) -> u8 {
    u8::try_from(int(v)).unwrap()
}

fn apply(s: &mut TextState, name: &str, v: &Value) {
    match name {
        "m_fontSize" => s.font_size = float(v),
        "m_fontSizeBase" => s.font_size_base = float(v),
        "m_fontSizeMin" => s.font_size_min = float(v),
        "m_fontSizeMax" => s.font_size_max = float(v),
        "m_enableAutoSizing" => s.enable_auto_sizing = flag(v),
        "m_ActiveFontFeatures" => s.active_font_features = codes(Some(v)).collect(),
        "m_TextWrappingMode" => s.text_wrapping_mode = int(v),
        "m_characterSpacing" => s.character_spacing = float(v),
        "m_wordSpacing" => s.word_spacing = float(v),
        "m_lineSpacing" => s.line_spacing = float(v),
        "m_paragraphSpacing" => s.paragraph_spacing = float(v),
        "m_margin" => s.margin = V4 { x: float(&v["x"]), y: float(&v["y"]), z: float(&v["z"]), w: float(&v["w"]) },
        "m_parseCtrlCharacters" => s.parse_ctrl_characters = flag(v),
        "m_enableExtraPadding" => s.enable_extra_padding = flag(v),
        "m_characterHorizontalScale" => s.character_horizontal_scale = float(v),
        "m_HorizontalAlignment" => s.horizontal_alignment = int(v),
        "m_VerticalAlignment" => s.vertical_alignment = int(v),
        "m_fontStyle" => s.font_style = int(v),
        "m_fontWeight" => s.font_weight = int(v),
        "m_wordWrappingRatios" => s.word_wrapping_ratios = float(v),
        "m_fontColor32" => s.font_color32 = Color32::new(byte(&v["r"]), byte(&v["g"]), byte(&v["b"]), byte(&v["a"])),
        "m_fontColor" => s.font_color = [float(&v["r"]), float(&v["g"]), float(&v["b"]), float(&v["a"])],
        "m_overrideHtmlColors" => s.override_html_colors = flag(v),
        "m_isRichText" => s.is_rich_text = flag(v),
        "m_overflowMode" => s.overflow_mode = int(v),
        "m_pageToDisplay" => s.page_to_display = int(v),
        "m_maxVisibleCharacters" => s.max_visible_characters = int(v),
        "m_maxVisibleWords" => s.max_visible_words = int(v),
        "m_maxVisibleLines" => s.max_visible_lines = int(v),
        "m_firstVisibleCharacter" => s.first_visible_character = int(v),
        "m_useMaxVisibleDescender" => s.use_max_visible_descender = flag(v),
        "m_charWidthMaxAdj" => s.char_width_max_adj = float(v),
        "m_lineSpacingMax" => s.line_spacing_max = float(v),
        "m_horizontalMapping" => s.horizontal_mapping = int(v),
        "m_verticalMapping" => s.vertical_mapping = int(v),
        "m_uvLineOffset" => s.uv_line_offset = float(v),
        "m_geometrySortingOrder" => s.geometry_sorting_order = int(v),
        other => panic!("component field {other}"),
    }
}

fn pair(v: &Value) -> V2 {
    v2(float(&v[0]), float(&v[1]))
}

/// `None`: the scenario's font tables are not on this machine.
pub fn build(pre: &Value) -> Option<TextState> {
    thread_local! {
        // Freshly read arenas by stem: a layout caches fallback hits in its own copy.
        static ARENAS: std::cell::RefCell<std::collections::HashMap<String, Option<Fonts>>> = Default::default();
    }
    let stem = pre["font"].as_str().unwrap();
    let arena = ARENAS.with_borrow_mut(|a| a.entry(stem.to_owned()).or_insert_with(|| fonts::load(stem).map(Fonts::new)).clone())?;
    let mut s = TextState::new(arena, settings(pre));
    s.text = pre["text"].as_str().unwrap().encode_utf16().collect();
    s.rect_size = pair(&pre["rect"]);
    if let Some(pivot) = pre.get("pivot") {
        s.rect_pivot = pair(pivot);
    }
    for (name, v) in pre["f"].as_object().unwrap() {
        apply(&mut s, name, v);
    }
    s.init();
    Some(s)
}

/// The `[w, h]` queries of `pre.pref`.
pub fn queries(pre: &Value) -> Vec<V2> {
    pre.get("pref").and_then(Value::as_array).into_iter().flatten().map(pair).collect()
}
