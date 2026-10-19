//! The client install: shader lookup by name and material lookup by name or path.

use rsf_assets::object::{self, Value};
use rsf_assets::serialized::CLASS_MATERIAL;
use rsf_assets::shader::{self, Shader};
use rsf_assets::typed::Material;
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

/// A material and where it lives.
pub struct FoundMaterial<'a> {
    pub at: SectionId,
    pub material: Material<'a>,
}

/// Every material, as `(section, path id, name)`, without decoding the rest.
pub fn materials(res: &Resolver<'_>) -> Vec<(SectionId, i64, String)> {
    let mut out = Vec::new();
    for id in res.ids() {
        let Ok(s) = res.section(id) else { continue };
        for o in s.sf.objects.iter().filter(|o| o.class_id == CLASS_MATERIAL) {
            if let Ok(m) = s.typed::<Material<'_>>(o) {
                out.push((id, o.path_id, m.name.to_string()));
            }
        }
    }
    out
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
