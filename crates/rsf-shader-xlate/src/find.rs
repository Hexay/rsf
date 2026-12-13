//! A shader, pass and keyword variant in the client install: Shader objects from the bundles or
//! from the loose serialized files (RRP's pass shaders), and the variant's DXBC and layouts.

use rsf_assets::object::{self, Value};
use rsf_assets::shader::params::{self, Layout};
use rsf_assets::shader::program::{Blob, Stage};
use rsf_assets::shader::variant::{self, Selection};
use rsf_assets::shader::{self, Shader};
use rsf_assets::{Located, Resolver, SectionId, dxbc};
use std::io;

/// Loose serialized files that hold shaders, in search order.
pub const LOOSE_FILES: [&str; 2] = ["resources.assets", "globalgamemanagers.assets"];

fn err(msg: impl Into<String>) -> io::Error {
    io::Error::other(msg.into())
}

/// A shader's metadata and its full value (programs included).
pub struct FullShader<'a> {
    pub meta: Shader,
    pub full: Value<'a>,
}

/// Every bundle Shader object, metadata only: `(section, object index, metadata)`.
pub fn bundle_shaders(res: &Resolver<'_>) -> Vec<(SectionId, usize, Shader)> {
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

pub fn read_full<'a>(res: &'a Resolver<'a>, id: SectionId, index: usize) -> io::Result<FullShader<'a>> {
    let s = res.section(id)?;
    let o = &s.sf.objects[index];
    Ok(FullShader {
        meta: shader::read(s, o)?,
        full: object::read(&s.data, &s.sf, o)?,
    })
}

/// The full value (programs included) of the Shader object at `at`.
pub fn full_at<'a>(res: &'a Resolver<'a>, at: Located<'_>) -> io::Result<Value<'a>> {
    let s = res.section(at.section)?;
    object::read(&s.data, &s.sf, at.object)
}

/// A bundle shader by exact name.
pub fn bundle_shader<'a>(res: &'a Resolver<'a>, name: &str) -> io::Result<FullShader<'a>> {
    let (id, index, _) = bundle_shaders(res)
        .into_iter()
        .find(|(_, _, m)| m.name == name)
        .ok_or_else(|| err(format!("no shader {name:?} in the bundles")))?;
    read_full(res, id, index)
}

/// The bytes of every file of [`LOOSE_FILES`] the install has.
pub fn loose_files() -> io::Result<Vec<Vec<u8>>> {
    let files: Vec<Vec<u8>> =
        LOOSE_FILES.iter().filter_map(|f| rsf_assets::loose::data_file(f).ok()).collect();
    if files.is_empty() {
        return Err(err("no Rust client install found"));
    }
    Ok(files)
}

/// Every shader of a serialized file without type trees (`data`), decoded with a bundle
/// shader's type tree (same Unity build).
pub fn loose_all<'a>(res: &Resolver<'_>, data: &'a [u8]) -> io::Result<Vec<FullShader<'a>>> {
    let donor = res
        .ids()
        .filter_map(|id| res.section(id).ok())
        .find_map(|s| {
            s.sf.objects
                .iter()
                .filter(|o| o.class_id == shader::CLASS_SHADER)
                .map(|o| s.sf.nodes(o))
                .find(|n| !n.is_empty())
        })
        .ok_or_else(|| err("no bundle shader with a type tree"))?;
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

/// Shaders by name from one loose file; in `names` order, None where absent.
pub fn loose_shaders<'a>(
    res: &Resolver<'_>,
    data: &'a [u8],
    names: &[&str],
) -> io::Result<Vec<Option<FullShader<'a>>>> {
    let mut found: Vec<Option<FullShader<'a>>> = names.iter().map(|_| None).collect();
    for sh in loose_all(res, data)? {
        if let Some(i) = names.iter().position(|n| *n == sh.meta.name) {
            found[i] = Some(sh);
        }
    }
    Ok(found)
}

/// Shaders by name from [`loose_files`]' bytes (first file that has each); all must exist.
pub fn loose_named<'a>(
    res: &Resolver<'_>,
    files: &'a [Vec<u8>],
    names: &[&str],
) -> io::Result<Vec<FullShader<'a>>> {
    let mut found: Vec<Option<FullShader<'a>>> = names.iter().map(|_| None).collect();
    for data in files {
        for (slot, sh) in found.iter_mut().zip(loose_shaders(res, data, names)?) {
            if slot.is_none() {
                *slot = sh;
            }
        }
    }
    found
        .into_iter()
        .zip(names)
        .map(|(s, n)| s.ok_or_else(|| err(format!("no shader {n:?} in {LOOSE_FILES:?}"))))
        .collect()
}

/// `(sub-shader, pass)` of the first pass whose name or `LightMode` tag is `want`.
pub fn find_pass(sh: &Shader, want: &str) -> Option<(usize, usize)> {
    sh.sub_shaders.iter().enumerate().find_map(|(si, s)| {
        s.passes
            .iter()
            .position(|p| {
                p.name == want
                    || p.tags.iter().any(|(k, v)| {
                        k.eq_ignore_ascii_case("LightMode") && v.eq_ignore_ascii_case(want)
                    })
            })
            .map(|pi| (si, pi))
    })
}

/// `(sub-shader, pass)` of the first sub-shader's pass `index` (shaders with unnamed passes).
pub fn pass_index(sh: &Shader, index: usize) -> Option<(usize, usize)> {
    sh.sub_shaders.first().filter(|s| index < s.passes.len()).map(|_| (0, index))
}

/// One stage of a pass variant as the install holds it.
pub struct StageBlob {
    pub selection: Selection,
    pub dxbc: Vec<u8>,
    pub layout: Layout,
}

pub struct PassBlobs {
    pub vs: StageBlob,
    pub ps: StageBlob,
}

/// The vertex and fragment variants of pass `(sub, pass)` for the `enabled` keywords.
pub fn pass_blobs(full: &Value<'_>, at: (usize, usize), enabled: &[&str]) -> io::Result<PassBlobs> {
    pass_blobs_from(full, &Blob::d3d11(full)?, at, enabled)
}

/// [`pass_blobs`] with the shader's decompressed programs at hand (most of the cost for large
/// shaders).
pub fn pass_blobs_from(
    full: &Value<'_>,
    blob: &Blob,
    (sub, pass): (usize, usize),
    enabled: &[&str],
) -> io::Result<PassBlobs> {
    let stage = |st: Stage| -> io::Result<StageBlob> {
        let selection = variant::select_in(full, sub, pass, st, enabled)
            .ok_or_else(|| err(format!("pass {sub}/{pass}: no {} variants", st.short())))?;
        let dxbc = blob
            .entry(selection.program.blob)
            .and_then(dxbc::find_container)
            .ok_or_else(|| err(format!("pass {sub}/{pass} {}: no DXBC", st.short())))?
            .to_vec();
        let layout = params::variant(full, sub, pass, st, &selection.program, blob)?;
        Ok(StageBlob {
            selection,
            dxbc,
            layout,
        })
    };
    Ok(PassBlobs {
        vs: stage(Stage::Vertex)?,
        ps: stage(Stage::Fragment)?,
    })
}
