//! The project's `TMP Settings` asset from the tree-less `resources.assets`, read in the script's
//! declaration order (`rsre layouts` lists it) and checked by exact consumption.

use super::Fonts;
use crate::loose;
use crate::object::AssetRef;
use crate::object::json::float_hex;
use crate::reader::bad;
use crate::serialized::{self, CLASS_MONOBEHAVIOUR, Object, SerializedFile};
use crate::typed::Cursor;
use serde_json::{Map, Value as Json, json};
use std::io;

const ASSET: &str = "TMP Settings";
const CLASS_TEXTASSET: i32 = 49;
/// `m_GameObject`, `m_Enabled` (aligned) and `m_Script` precede a MonoBehaviour's `m_Name`.
const NAME_OFFSET: usize = 28;

enum Kind {
    Str,
    Int,
    /// A managed bool: one byte, then aligned.
    Bool,
    Float,
    Vec2,
    U32s,
    Font,
    Fonts,
    Text,
}

const FIELDS: &[(&str, Kind)] = &[
    ("assetVersion", Kind::Str),
    ("m_TextWrappingMode", Kind::Int),
    ("m_enableKerning", Kind::Bool),
    ("m_ActiveFontFeatures", Kind::U32s),
    ("m_enableExtraPadding", Kind::Bool),
    ("m_enableParseEscapeCharacters", Kind::Bool),
    ("m_EnableRaycastTarget", Kind::Bool),
    ("m_GetFontFeaturesAtRuntime", Kind::Bool),
    ("m_missingGlyphCharacter", Kind::Int),
    ("m_ClearDynamicDataOnBuild", Kind::Bool),
    ("m_warningsDisabled", Kind::Bool),
    ("m_defaultFontAsset", Kind::Font),
    ("m_defaultFontAssetPath", Kind::Str),
    ("m_defaultFontSize", Kind::Float),
    ("m_defaultAutoSizeMinRatio", Kind::Float),
    ("m_defaultAutoSizeMaxRatio", Kind::Float),
    ("m_defaultTextMeshProTextContainerSize", Kind::Vec2),
    ("m_defaultTextMeshProUITextContainerSize", Kind::Vec2),
    ("m_autoSizeTextContainer", Kind::Bool),
    ("m_IsTextObjectScaleStatic", Kind::Bool),
    ("m_fallbackFontAssets", Kind::Fonts),
    ("m_matchMaterialPreset", Kind::Bool),
    ("m_HideSubTextObjects", Kind::Bool),
    ("m_enableEmojiSupport", Kind::Bool),
    ("m_EmojiFallbackTextAssets", Kind::Fonts),
    ("m_defaultColorGradientPresetsPath", Kind::Str),
    ("m_leadingCharacters", Kind::Text),
    ("m_followingCharacters", Kind::Text),
    ("m_UseModernHangulLineBreakingRules", Kind::Bool),
];

struct Loose<'d> {
    data: &'d [u8],
    sf: SerializedFile,
}

impl Loose<'_> {
    fn cursor(&self, o: &Object, skip: usize) -> io::Result<Cursor<'_>> {
        Cursor::new(self.data, o.start + skip, o.start + o.size as usize)
    }

    fn behaviour_name(&self, o: &Object) -> Option<String> {
        let mut c = self.cursor(o, NAME_OFFSET).ok()?;
        Some(c.string().ok()?.into_owned())
    }

    /// Same-file references only: everything the settings name ships beside them.
    fn target(&self, r: AssetRef, class_id: i32) -> Option<&Object> {
        let same_file = r.file_id == 0 && !r.is_null();
        let o = self.sf.objects.iter().find(|o| same_file && o.path_id == r.path_id)?;
        (o.class_id == class_id).then_some(o)
    }

    /// The export's stem for a font asset: bundles hold their own copy under the same name.
    fn font(&self, fonts: &Fonts<'_, '_>, r: AssetRef) -> Json {
        let name = self.target(r, CLASS_MONOBEHAVIOUR).and_then(|o| self.behaviour_name(o));        let hit = fonts.list.iter().find(|f| Some(&f.name) == name.as_ref());
        hit.map_or(Json::Null, |f| f.stem.as_str().into())
    }

    /// `TextAsset.text`: `m_Name`, then the bytes, without a UTF-8 byte order mark.
    fn text(&self, r: AssetRef) -> Json {
        let read = |o: &Object| {
            let mut c = self.cursor(o, 0).ok()?;
            c.string().ok()?;
            let text = String::from_utf8_lossy(c.bytes().ok()?).into_owned();
            Some(text.strip_prefix('\u{feff}').map(str::to_string).unwrap_or(text))
        };
        self.target(r, CLASS_TEXTASSET).and_then(read).map_or(Json::Null, Json::from)
    }
}

pub fn export(fonts: &Fonts<'_, '_>) -> io::Result<Json> {
    let data = loose::resources_assets()?;
    let file = Loose { data: &data, sf: serialized::read(&data)? };
    let behaviours = file.sf.objects.iter().filter(|o| o.class_id == CLASS_MONOBEHAVIOUR);
    let mut last = bad(format!("no {ASSET:?} in resources.assets"));
    for o in behaviours.filter(|o| file.behaviour_name(o).as_deref() == Some(ASSET)) {
        match decode(&file, fonts, o) {
            Ok(v) => return Ok(v),
            Err(e) => last = e,
        }
    }
    Err(last)
}

fn decode(file: &Loose<'_>, fonts: &Fonts<'_, '_>, o: &Object) -> io::Result<Json> {
    let mut c = file.cursor(o, NAME_OFFSET)?;
    c.string()?;
    let mut out = Map::new();
    for (name, kind) in FIELDS {
        let v: Json = match kind {
            Kind::Str => c.string()?.into_owned().into(),
            Kind::Int => c.i32()?.into(),
            Kind::Bool => {
                let b = c.bool()?;
                c.align()?;
                b.into()
            }
            Kind::Float => float_hex(c.f32()?).into(),
            Kind::Vec2 => {
                let [x, y] = c.floats::<2>()?;
                json!({ "x": float_hex(x), "y": float_hex(y) })
            }
            Kind::U32s => c.u32s()?.into(),
            Kind::Font => file.font(fonts, c.pptr()?),
            Kind::Fonts => c.pptrs()?.into_iter().map(|r| file.font(fonts, r)).collect(),
            Kind::Text => {
                let text = file.text(c.pptr()?);
                out.insert(name.trim_start_matches("m_").to_string(), text);
                continue;
            }
        };
        out.insert((*name).to_string(), v);
    }
    c.finish()?;
    Ok(Json::Object(out))
}
