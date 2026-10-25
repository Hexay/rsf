//! The client install: shader lookup by name and material lookup by name or path.

use rayon::prelude::*;
use rsf_assets::object::{self, Value};
use rsf_assets::serialized::CLASS_MATERIAL;
use rsf_assets::shader::{self, Shader};
use rsf_assets::typed::Material;
use rsf_assets::upload::GpuTexture;
use rsf_assets::{Library, Located, Resolver, SectionId, install};
use std::error::Error;

pub type Res<T> = Result<T, Box<dyn Error>>;

pub fn open() -> Res<Library> {
    let dir = install::client_bundles().ok_or("no Rust client install found")?;
    Ok(Library::open_dir(&dir)?)
}

/// A shader's metadata and its full value (programs included).
pub struct FullShader<'a> {
    pub meta: Shader,
    pub full: Value<'a>,
}

/// Every Shader object, metadata only: `(section, object index, metadata)`.
pub fn shaders(res: &Resolver<'_>) -> Vec<(SectionId, usize, Shader)> {
    let mut out = Vec::new();
    for id in res.ids() {
        let Ok(s) = res.section(id) else { continue };
        for (i, o) in s.sf.objects.iter().enumerate() {
            if o.class_id == shader::CLASS_SHADER
                && let Ok(meta) = shader::read(s, o)
            {
                out.push((id, i, meta));
            }
        }
    }
    out
}

pub fn read_full<'a>(res: &'a Resolver<'a>, id: SectionId, index: usize) -> Res<FullShader<'a>> {
    let s = res.section(id)?;
    let o = &s.sf.objects[index];
    Ok(FullShader {
        meta: shader::read(s, o)?,
        full: object::read(&s.data, &s.sf, o)?,
    })
}

/// The client's `resources.assets` (RRP's pass shaders live there, without type trees).
pub fn resources_assets() -> Res<Vec<u8>> {
    Ok(rsf_assets::loose::resources_assets()?)
}

/// Shaders by name from a serialized file without type trees (`data`); in `names` order, None
/// where absent.
pub fn loose_shaders<'a>(
    res: &Resolver<'_>,
    data: &'a [u8],
    names: &[&str],
) -> Res<Vec<Option<FullShader<'a>>>> {
    let mut found: Vec<Option<FullShader<'a>>> = names.iter().map(|_| None).collect();
    for sh in loose_all(res, data)? {
        if let Some(i) = names.iter().position(|n| *n == sh.meta.name) {
            found[i] = Some(sh);
        }
    }
    Ok(found)
}

/// Every shader of a serialized file without type trees (`data`), decoded with a bundle
/// shader's type tree (same Unity build).
pub fn loose_all<'a>(res: &Resolver<'_>, data: &'a [u8]) -> Res<Vec<FullShader<'a>>> {
    let tree = |s: &rsf_assets::section::Section<'_>| {
        s.sf.objects
            .iter()
            .filter(|o| o.class_id == shader::CLASS_SHADER)
            .map(|o| s.sf.nodes(o).len())
            .any(|n| n > 0)
    };
    let section = res
        .ids()
        .filter_map(|id| res.section(id).ok())
        .find(|s| tree(s))
        .ok_or("no bundle shader with a type tree")?;
    let donor = section
        .sf
        .objects
        .iter()
        .filter(|o| o.class_id == shader::CLASS_SHADER)
        .map(|o| section.sf.nodes(o))
        .find(|n| !n.is_empty())
        .ok_or("no bundle shader with a type tree")?;
    let sf = rsf_assets::serialized::read(data)?;
    Ok(sf
        .objects
        .iter()
        .filter(|o| o.class_id == shader::CLASS_SHADER)
        .filter_map(|o| object::read_with(data, donor, o.start, o.size).ok())
        .map(|full| FullShader {
            meta: shader::parse(&full),
            full,
        })
        .collect())
}

/// A Texture2D by name from `resources.assets` (`rsf_assets::loose::texture`).
pub fn loose_texture(res: &Resolver<'_>, data: &[u8], name: &str) -> Res<GpuTexture> {
    Ok(rsf_assets::loose::texture(res, data, name)?)
}

/// A bundle shader by exact name.
pub fn bundle_shader<'a>(res: &'a Resolver<'a>, name: &str) -> Res<FullShader<'a>> {
    let (id, index, _) = shaders(res)
        .into_iter()
        .find(|(_, _, m)| m.name == name)
        .ok_or_else(|| format!("no shader {name:?} in the bundles"))?;
    read_full(res, id, index)
}

/// A material and where it lives.
pub struct FoundMaterial<'a> {
    pub at: SectionId,
    pub material: Material<'a>,
}

/// Every material, as `(section, path id, name)`, without decoding the rest.
pub fn materials(res: &Resolver<'_>) -> Vec<(SectionId, i64, String)> {
    let ids: Vec<SectionId> = res.ids().collect();
    ids.into_par_iter()
        .flat_map_iter(|id| {
            let mut out = Vec::new();
            if let Ok(s) = res.section(id) {
                for o in s.sf.objects.iter().filter(|o| o.class_id == CLASS_MATERIAL) {
                    if let Ok(m) = s.typed::<Material<'_>>(o) {
                        out.push((id, o.path_id, m.name.to_string()));
                    }
                }
            }
            out
        })
        .collect()
}

pub fn material<'a>(res: &'a Resolver<'a>, id: SectionId, path_id: i64) -> Res<FoundMaterial<'a>> {
    let s = res.section(id)?;
    let o = s.by_path_id(path_id).ok_or("material object vanished")?;
    Ok(FoundMaterial {
        at: id,
        material: s.typed::<Material<'_>>(o)?,
    })
}

/// A material by exact name (first match), else by `<section>:<path id>`.
pub fn material_by_name<'a>(res: &'a Resolver<'a>, name: &str) -> Res<FoundMaterial<'a>> {
    if let Some((sec, pid)) = name.rsplit_once(':')
        && let (Some(id), Ok(pid)) = (res.cab(sec), pid.parse::<i64>())
    {
        return material(res, id, pid);
    }
    let (id, pid, _) = materials(res)
        .into_iter()
        .find(|(_, _, n)| n == name)
        .ok_or_else(|| format!("no material named {name:?}"))?;
    material(res, id, pid)
}

/// The material's shader, resolved through its PPtr.
pub fn material_shader<'a>(res: &'a Resolver<'a>, m: &FoundMaterial<'_>) -> Res<FullShader<'a>> {
    let Located { section, object } = res
        .resolve(m.at, m.material.shader)?
        .ok_or("material's shader not found")?;
    let s = res.section(section)?;
    let index =
        s.sf.objects
            .iter()
            .position(|o| std::ptr::eq(o, object))
            .ok_or("shader object index")?;
    read_full(res, section, index)
}
