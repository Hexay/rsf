//! The client install: shader lookup by name and material lookup by name or path.

use rsf_assets::object::{self, Value};
use rsf_assets::serialized::{CLASS_MATERIAL, CLASS_TEXTURE2D};
use rsf_assets::shader::{self, Shader};
use rsf_assets::typed::{Cursor, Decode, Material, StreamInfo, Texture2D};
use rsf_assets::upload::{self, GpuTexture, Role};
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
    let dir = install::client_bundles().ok_or("no Rust client install found")?;
    let root = dir.parent().ok_or("bundles dir has no parent")?;
    let path = root.join("RustClient_Data").join("resources.assets");
    Ok(std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?)
}

/// Shaders by name from a serialized file without type trees (`data`), decoded with a bundle
/// shader's type tree (same Unity build); in `names` order, None where absent.
pub fn loose_shaders<'a>(
    res: &Resolver<'_>,
    data: &'a [u8],
    names: &[&str],
) -> Res<Vec<Option<FullShader<'a>>>> {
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
    let mut found: Vec<Option<FullShader<'a>>> = names.iter().map(|_| None).collect();
    for o in sf
        .objects
        .iter()
        .filter(|o| o.class_id == shader::CLASS_SHADER)
    {
        let Ok(full) = object::read_with(data, donor, o.start, o.size) else {
            continue;
        };
        let meta = shader::parse(&full);
        if let Some(i) = names.iter().position(|n| *n == meta.name) {
            found[i] = Some(FullShader { meta, full });
        }
    }
    Ok(found)
}

/// A Texture2D by name from `resources.assets` (`data`; its streamed bytes from the `.resS`
/// beside it), uploaded as stored (`Role::Color`, every mip).
pub fn loose_texture(res: &Resolver<'_>, data: &[u8], name: &str) -> Res<GpuTexture> {
    let sf = rsf_assets::serialized::read(data)?;
    let dir = install::client_bundles().ok_or("no Rust client install found")?;
    let data_dir = dir
        .parent()
        .ok_or("bundles dir has no parent")?
        .join("RustClient_Data");
    let any = res.ids().next().ok_or("empty library")?;
    let mut last_err = String::new();
    for o in sf.objects.iter().filter(|o| o.class_id == CLASS_TEXTURE2D) {
        // No type trees here, so no tree hash to check: the bundles' decoder (same Unity build)
        // is trusted, with the exact-consumption check as the guard.
        let decoded = Cursor::new(data, o.start, o.start + o.size as usize).and_then(|mut c| {
            let t = Texture2D::decode(&mut c)?;
            c.finish()?;
            Ok(t)
        });
        let t = match decoded {
            Ok(t) => t,
            Err(e) => {
                last_err = e.to_string();
                continue;
            }
        };
        if t.name != name {
            continue;
        }
        let bytes = if t.stream.is_streamed() {
            let file = std::fs::read(data_dir.join(t.stream.path.as_ref()))?;
            let at = t.stream.offset as usize;
            file.get(at..at + t.stream.size as usize)
                .ok_or("stream range outside the .resS")?
                .to_vec()
        } else {
            t.image_data.to_vec()
        };
        let inline = Texture2D {
            image_data: &bytes,
            stream: StreamInfo {
                offset: 0,
                size: 0,
                path: "".into(),
            },
            ..t
        };
        return Ok(upload::texture2d(&inline, res.bundle(any), Role::Color)?);
    }
    Err(format!("no Texture2D {name:?} in resources.assets (last decode error: {last_err})").into())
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
