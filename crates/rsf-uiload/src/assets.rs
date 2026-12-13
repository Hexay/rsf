//! The sprites and textures a prefab's graphics name, as the metric tables of a scenario (`pre.sprites`,
//! `pre.textures`; rsf-ugui's `Sprite` / `Texture`) plus a handle per entry for a renderer to fetch pixels by.
//! What the asset stores is read; what Unity's native side derives (texel size, outer / inner UVs, padding,
//! the pivot in pixels) is derived here by our own formulas: docs/client/UI-PORT.md § Native model.

use std::collections::HashMap;

use rsf_assets::object::read_pruned;
use rsf_assets::{Located, Resolver, SectionId, Value};
use rsf_ugui::{Rect, Sprite, Texture};
use serde_json::{Value as Json, json};

use crate::model::{Port, Prefab};
use crate::value::{float_json, float_of};

const CLASS_TEXTURE2D: i32 = 28;
const CLASS_SPRITE: i32 = 213;
const SPRITE_MARK: &str = "$s";
const TEXTURE_MARK: &str = "$t";

/// Where an entry of the tables lives in the install.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Handle {
    pub section: String,
    pub path_id: i64,
    pub name: String,
    /// A sprite packed into a SpriteAtlas: the atlas's path id in the sprite's section. Its texture and
    /// texture rect are the atlas's to give (rsf-assets does not read the atlas's render-data map yet).
    pub atlas: Option<i64>,
}

/// Every sprite and texture the loader has met, across prefabs.
#[derive(Default)]
pub struct AssetCache {
    sprite_ids: HashMap<(SectionId, i64), Option<usize>>,
    texture_ids: HashMap<(SectionId, i64), Option<usize>>,
    /// The scenario entry (its `texture` unset), the handle, the texture's index here.
    sprites: Vec<(Json, Handle, Option<usize>)>,
    textures: Vec<(Json, Handle)>,
}

fn floats<const N: usize>(v: Option<&Value<'_>>, keys: [&str; N]) -> Option<[f32; N]> {
    let v = v?;
    let mut out = [0.0; N];
    for (to, key) in out.iter_mut().zip(keys) {
        *to = v.get(key)?.as_f64()? as f32;
    }
    Some(out)
}

fn list(v: &[f32]) -> Json {
    v.iter().map(|f| float_json(*f)).collect()
}

fn name_of(v: &Value<'_>) -> String {
    v.get("m_Name").and_then(Value::as_str).unwrap_or("").to_string()
}

impl AssetCache {
    fn texture(&mut self, res: &Resolver<'_>, at: Located<'_>) -> Option<usize> {
        let key = (at.section, at.object.path_id);
        if let Some(known) = self.texture_ids.get(&key) {
            return *known;
        }
        let read = || {
            let section = res.section(at.section).ok()?;
            let v = read_pruned(&section.data, &section.sf, at.object, &["image data", "m_PlatformBlob"]).ok()?;
            let size = [v.get("m_Width")?.as_i64()?, v.get("m_Height")?.as_i64()?];
            let wrap = v.get("m_TextureSettings")?.get("m_WrapU")?.as_i64()?;
            let texel = [1.0 / size[0] as f32, 1.0 / size[1] as f32];
            let handle = Handle { section: res.name(at.section).to_string(), path_id: at.object.path_id, name: name_of(&v), atlas: None };
            Some((json!({ "size": size, "texel": list(&texel), "wrap": wrap }), handle))
        };
        let slot = read().map(|entry| {
            self.textures.push(entry);
            self.textures.len() - 1
        });
        self.texture_ids.insert(key, slot);
        slot
    }

    fn sprite(&mut self, res: &Resolver<'_>, at: Located<'_>) -> Option<usize> {
        let key = (at.section, at.object.path_id);
        if let Some(known) = self.sprite_ids.get(&key) {
            return *known;
        }
        let slot = self.read_sprite(res, at).map(|entry| {
            self.sprites.push(entry);
            self.sprites.len() - 1
        });
        self.sprite_ids.insert(key, slot);
        slot
    }

    fn read_sprite(&mut self, res: &Resolver<'_>, at: Located<'_>) -> Option<(Json, Handle, Option<usize>)> {
        let section = res.section(at.section).ok()?;
        let v = read_pruned(&section.data, &section.sf, at.object, &["m_VertexData", "m_IndexBuffer", "m_SubMeshes", "m_Bindpose", "m_PhysicsShape", "m_Bones"]).ok()?;
        let rd = v.get("m_RD")?;
        let rect = floats(v.get("m_Rect"), ["x", "y", "width", "height"])?;
        let border = floats(v.get("m_Border"), ["x", "y", "z", "w"])?;
        let pivot = floats(v.get("m_Pivot"), ["x", "y"])?;
        let tr = floats(rd.get("textureRect"), ["x", "y", "width", "height"])?;
        let offset = floats(rd.get("textureRectOffset"), ["x", "y"])?;
        let packed = rd.get("settingsRaw")?.as_i64()? & 1 != 0;
        let texture = rd.get("texture").and_then(|t| match t {
            Value::Pptr(file, id) if *id != 0 => res.resolve(at.section, rsf_assets::AssetRef { file_id: *file, path_id: *id }).ok().flatten(),
            _ => None,
        });
        let texture = texture.filter(|t| t.object.class_id == CLASS_TEXTURE2D).and_then(|t| self.texture(res, t));
        let texel = texture.map_or([0.0; 2], |t| [0, 1].map(|i| float_of(&self.textures[t].0["texel"][i]).unwrap_or(0.0)));
        let padding = [offset[0], offset[1], rect[2] - tr[2] - offset[0], rect[3] - tr[3] - offset[1]];
        let outer = [tr[0] * texel[0], tr[1] * texel[1], (tr[0] + tr[2]) * texel[0], (tr[1] + tr[3]) * texel[1]];
        let cut = [0, 1, 2, 3].map(|i| (border[i] - padding[i]).max(0.0));
        let inner = [(tr[0] + cut[0]) * texel[0], (tr[1] + cut[1]) * texel[1], (tr[0] + tr[2] - cut[2]) * texel[0], (tr[1] + tr[3] - cut[3]) * texel[1]];
        let atlas = v.get("m_SpriteAtlas").and_then(Value::as_pptr).filter(|id| *id != 0);
        let entry = json!({
            "rect": list(&rect), "border": list(&border), "pivot": list(&[pivot[0] * rect[2], pivot[1] * rect[3]]), "ppu": float_json(v.get("m_PixelsToUnits")?.as_f64()? as f32),
            "outer": list(&outer), "inner": list(&inner), "padding": list(&padding), "packed": packed, "texture": -1,
        });
        Some((entry, Handle { section: res.name(at.section).to_string(), path_id: at.object.path_id, name: name_of(&v), atlas }, texture))
    }

    /// A reference to a Sprite or a Texture2D as a marker `bind` resolves, and what the census counts it as.
    pub fn reference(&mut self, res: &Resolver<'_>, at: Located<'_>) -> Option<(Json, &'static str)> {
        match at.object.class_id {
            CLASS_SPRITE => Some((json!({ SPRITE_MARK: self.sprite(res, at)? }), "Sprite (metric table)")),
            CLASS_TEXTURE2D => Some((json!({ TEXTURE_MARK: self.texture(res, at)? }), "Texture2D (metric table)")),
            _ => None,
        }
    }
}

fn marked(v: &Json, mark: &str) -> Option<usize> {
    v.get(mark)?.as_u64().map(|i| i as usize)
}

fn scrub(v: &mut Json) {
    match v {
        Json::Array(a) => a.iter_mut().for_each(scrub),
        Json::Object(m) if m.contains_key(SPRITE_MARK) || m.contains_key(TEXTURE_MARK) => *v = json!(-1),
        Json::Object(m) => m.values_mut().for_each(scrub),
        _ => {}
    }
}

/// Fills the prefab's tables with what its Images' `m_Sprite` and RawImages' `m_Texture` name, in first-use
/// order, and turns those markers into table indices; a marker in any other field becomes null.
pub fn bind(prefab: &mut Prefab, cache: &AssetCache) {
    let (mut sprite_at, mut texture_at) = (HashMap::new(), HashMap::new());
    let (mut sprites, mut textures, mut handles) = (Vec::new(), Vec::new(), Handles::default());
    let mut texture = |global: usize, textures: &mut Vec<Json>, handles: &mut Handles| {
        *texture_at.entry(global).or_insert_with(|| {
            textures.push(cache.textures[global].0.clone());
            handles.textures.push(cache.textures[global].1.clone());
            textures.len() - 1
        })
    };
    for comp in prefab.nodes.iter_mut().flat_map(|n| &mut n.comps).filter(|c| c.port == Port::Ui) {
        if let Some(global) = comp.fields.get("m_Sprite").filter(|_| comp.class == "Image").and_then(|v| marked(v, SPRITE_MARK)) {
            let local = *sprite_at.entry(global).or_insert_with(|| {
                let (mut entry, handle, of) = cache.sprites[global].clone();
                if let Some(of) = of {
                    entry["texture"] = json!(texture(of, &mut textures, &mut handles));
                }
                sprites.push(entry);
                handles.sprites.push(handle);
                sprites.len() - 1
            });
            comp.fields["m_Sprite"] = json!(local);
        }
        if let Some(global) = comp.fields.get("m_Texture").filter(|_| comp.class == "RawImage").and_then(|v| marked(v, TEXTURE_MARK)) {
            comp.fields["m_Texture"] = json!(texture(global, &mut textures, &mut handles));
        }
    }
    for comp in prefab.nodes.iter_mut().flat_map(|n| &mut n.comps) {
        comp.fields.values_mut().for_each(scrub);
    }
    (prefab.sprites, prefab.textures, prefab.handles) = (sprites, textures, handles);
}

#[derive(Clone, Debug, Default)]
pub struct Handles {
    pub sprites: Vec<Handle>,
    pub textures: Vec<Handle>,
}

/// The tables as rsf-ugui holds them; an entry's `id` is its index.
#[derive(Clone, Debug, Default)]
pub struct Tables {
    pub sprites: Vec<Sprite>,
    pub textures: Vec<Texture>,
}

fn vec<const N: usize>(v: &Json) -> [f32; N] {
    std::array::from_fn(|i| float_of(&v[i]).unwrap_or(0.0))
}

pub fn tables(prefab: &Prefab) -> Tables {
    let int = |v: &Json| v.as_i64().unwrap_or(0) as i32;
    let textures: Vec<Texture> = prefab.textures.iter().zip(0..).map(|(t, id)| Texture { id, width: int(&t["size"][0]), height: int(&t["size"][1]), texel_size: vec(&t["texel"]), wrap_repeat: int(&t["wrap"]) == 0 }).collect();
    let sprites = prefab.sprites.iter().zip(0..).map(|(s, id)| {
        let r: [f32; 4] = vec(&s["rect"]);
        Sprite {
            id,
            rect: Rect { x: r[0], y: r[1], width: r[2], height: r[3] },
            border: vec(&s["border"]),
            pixels_per_unit: float_of(&s["ppu"]).unwrap_or(0.0),
            texture: usize::try_from(s["texture"].as_i64().unwrap_or(-1)).ok().map(|t| textures[t]),
            packed: s["packed"] == true,
            outer_uv: vec(&s["outer"]),
            inner_uv: vec(&s["inner"]),
            padding: vec(&s["padding"]),
        }
    });
    Tables { sprites: sprites.collect(), textures }
}
