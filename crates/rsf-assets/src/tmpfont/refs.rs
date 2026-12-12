//! What a font asset's PPtrs become in the export: another font asset's stem, the material's
//! property bag, a texture's size; anything else null.

use crate::object::json::float_hex;
use crate::object::AssetRef;
use crate::resolve::{Located, Resolver, SectionId};
use crate::serialized::{CLASS_MATERIAL, CLASS_MONOBEHAVIOUR, CLASS_TEXTURE2D};
use crate::shader;
use crate::typed::{Material, Texture2D};
use serde_json::{Map, Value as Json, json};
use std::collections::HashMap;

pub(super) struct Refs<'r, 'a> {
    pub res: &'r Resolver<'a>,
    pub stems: HashMap<(SectionId, i64), String>,
}

impl Refs<'_, '_> {
    pub fn json(&self, from: SectionId, r: AssetRef) -> Json {
        let Ok(Some(at)) = self.res.resolve(from, r) else {
            return Json::Null;
        };
        match at.object.class_id {
            CLASS_MONOBEHAVIOUR => self
                .stems
                .get(&(at.section, at.object.path_id))
                .map_or(Json::Null, |s| s.as_str().into()),
            CLASS_MATERIAL => self.material(at).unwrap_or(Json::Null),
            CLASS_TEXTURE2D => self.texture(at),
            _ => Json::Null,
        }
    }

    fn texture(&self, at: Located<'_>) -> Json {
        match self.res.typed::<Texture2D<'_>>(at) {
            Ok(t) => json!({ "width": t.width, "height": t.height }),
            Err(_) => Json::Null,
        }
    }

    fn shader_name(&self, from: SectionId, r: AssetRef) -> Option<String> {
        let at = self.res.resolve(from, r).ok()??;
        let s = self.res.section(at.section).ok()?;
        Some(shader::read(s, at.object).ok()?.name)
    }

    fn material(&self, at: Located<'_>) -> Option<Json> {
        let m: Material<'_> = self.res.typed(at).ok()?;
        let floats: Map<String, Json> = m
            .floats
            .iter()
            .map(|(k, f)| (k.to_string(), float_hex(*f).into()))
            .collect();
        let colors: Map<String, Json> = m
            .colors
            .iter()
            .map(|(k, c)| (k.to_string(), c.iter().map(|f| float_hex(*f)).collect()))
            .collect();
        let textures: Map<String, Json> = m
            .tex_envs
            .iter()
            .map(|(k, t)| {
                let tex = self.res.resolve(at.section, t.texture).ok().flatten();
                let size = tex.filter(|x| x.object.class_id == CLASS_TEXTURE2D);
                (k.to_string(), size.map_or(Json::Null, |x| self.texture(x)))
            })
            .collect();
        let keywords: Vec<&str> = m
            .valid_keywords
            .iter()
            .chain(&m.invalid_keywords)
            .map(|k| k.as_ref())
            .collect();
        Some(json!({
            "name": m.name,
            "shader": self.shader_name(at.section, m.shader),
            "floats": floats,
            "colors": colors,
            "textures": textures,
            "keywords": keywords,
        }))
    }
}
