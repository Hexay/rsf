//! Constant-buffer contents for the reference side. Each field of a variant's layout is filled
//! from, in order: the material (shader property: material value, else the shader default;
//! Color properties converted to linear as Unity does in a linear project, except `[HDR]` ones
//! (`uploads_raw`) and those named by `--raw-color`), a texture's `_ST`/`_TexelSize`/`_HDR`, the
//! fixed globals below, else zero.
//! Every source is recorded so a run lists exactly which globals the variant reads and what they
//! were set to.

use crate::scene::{self, IDENTITY};
use rsf_assets::shader::params::{CBuffer, Field, ParamType};
use rsf_assets::shader::{PropKind, Shader};
use rsf_assets::typed::Material;
use std::sync::OnceLock;

/// Color properties uploaded as serialized, not linearised (`--raw-color`; README § Fixed inputs).
static RAW_COLORS: OnceLock<Vec<String>> = OnceLock::new();

/// Set once from the command line, before any run.
pub fn set_raw_colors(names: Vec<String>) {
    let _ = RAW_COLORS.set(names);
}

pub fn is_raw_color(name: &str) -> bool {
    RAW_COLORS
        .get()
        .is_some_and(|l| l.iter().any(|n| n == name))
}

/// Unity's ShaderPropertyFlags.HDR.
const PROP_FLAG_HDR: u32 = 0x10;

/// A Color property the client uploads as serialized. Captures (client 26140533) show `[HDR]`
/// colours unconverted (Core/Foliage `_BaseColor`, `_Translucency`) and the rest linearised
/// (`_TintBase1`, Rust/Standard `_Color`, `_SpecColor`): docs/client/FIDELITY.md § Colour uploads.
pub fn uploads_raw(p: &rsf_assets::shader::Property, name: &str) -> bool {
    p.flags & PROP_FLAG_HDR != 0 || is_raw_color(name)
}

/// Reference-side property values forced by `--set NAME=v,...` (e.g. a factor that turns a
/// feature our side cannot be compared on off).
static FORCED: OnceLock<Vec<(String, f32)>> = OnceLock::new();

pub fn set_forced(spec: &str) -> Result<(), String> {
    let list = spec
        .split(',')
        .filter(|s| !s.is_empty())
        .map(|kv| {
            let (k, v) = kv.split_once('=').ok_or(format!("--set {kv}: want NAME=value"))?;
            let v = v.parse().map_err(|_| format!("--set {kv}: bad number"))?;
            Ok((k.to_string(), v))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let _ = FORCED.set(list);
    Ok(())
}

fn forced(name: &str) -> Option<f32> {
    FORCED.get()?.iter().find(|(n, _)| n == name).map(|(_, v)| *v)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Material,
    /// A Color property uploaded unconverted because of `--raw-color`.
    MaterialRaw,
    Default,
    Texture,
    Global,
    Zero,
}

/// `(field name, source, first 4 values written)`.
pub type Record = (String, Source, [f32; 4]);

pub fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn v(x: f32, y: f32, z: f32, w: f32) -> Vec<[f32; 4]> {
    vec![[x, y, z, w]]
}

/// Columns of a row-major matrix (HLSL column-major registers).
pub fn mat(m: [[f32; 4]; 4]) -> Vec<[f32; 4]> {
    (0..4)
        .map(|c| [m[0][c], m[1][c], m[2][c], m[3][c]])
        .collect()
}

/// The fixed built-in globals (Unity and Rust), by name. README lists them.
pub fn global(name: &str, width: u32, height: u32) -> Option<Vec<[f32; 4]>> {
    let [cx, cy, cz] = scene::CAMERA;
    let (w, h) = (width as f32, height as f32);
    Some(match name {
        "unity_ObjectToWorld" | "unity_WorldToObject" => mat(IDENTITY),
        "unity_MatrixVP" => mat(scene::view_proj()),
        "unity_MatrixV" => mat(scene::view()),
        "_WorldSpaceCameraPos" | "_ActualWorldSpaceCameraPos" => v(cx, cy, cz, 1.0),
        "_ProjectionParams" => v(1.0, 0.1, 1000.0, 0.001),
        "_ScreenParams" => v(w, h, 1.0 + 1.0 / w, 1.0 + 1.0 / h),
        "_ZBufferParams" => v(-9999.0, 10000.0, -9.999, 10.0),
        "unity_WorldTransformParams" => v(0.0, 0.0, 0.0, 1.0),
        "unity_SpecCube0_HDR" | "unity_SpecCube1_HDR" => v(1.0, 1.0, 0.0, 0.0),
        "_WorldSpaceLightPos0" => v(0.0, 1.0, 0.0, 0.0),
        "unity_RenderingLayer" => v(f32::from_bits(1), 0.0, 0.0, 0.0),
        _ => return None,
    })
}

/// Values of a material/shader property for a field of `kind`, or `None` if not a property.
fn property(m: &Material<'_>, sh: &Shader, name: &str) -> Option<(Source, Vec<[f32; 4]>)> {
    if let Some(f) = forced(name) {
        return Some((Source::MaterialRaw, v(f, 0.0, 0.0, 0.0)));
    }
    let p = sh.prop(name);
    if let Some([r, g, b, a]) = m.color(name) {
        let color = p.is_some_and(|p| p.kind == PropKind::Color);
        return Some(if color && p.is_some_and(|p| uploads_raw(p, name)) {
            (Source::MaterialRaw, v(r, g, b, a))
        } else if color {
            let lin = v(srgb_to_linear(r), srgb_to_linear(g), srgb_to_linear(b), a);
            (Source::Material, lin)
        } else {
            (Source::Material, v(r, g, b, a))
        });
    }
    if let Some(f) = m.float(name).or_else(|| m.int(name).map(|i| i as f32)) {
        return Some((Source::Material, v(f, 0.0, 0.0, 0.0)));
    }
    let p = p?;
    let [x, y, z, w] = p.default;
    Some(match p.kind {
        PropKind::Color if uploads_raw(p, name) => (Source::Default, v(x, y, z, w)),
        PropKind::Color => (
            Source::Default,
            v(srgb_to_linear(x), srgb_to_linear(y), srgb_to_linear(z), w),
        ),
        PropKind::Vector => (Source::Default, v(x, y, z, w)),
        PropKind::Texture => return None,
        _ => (Source::Default, v(x, 0.0, 0.0, 0.0)),
    })
}

/// A property's value as the reference side uploads it (zero when unknown).
pub fn material_value(m: &Material<'_>, sh: &Shader, name: &str) -> [f32; 4] {
    property(m, sh, name)
        .and_then(|(_, v)| v.first().copied())
        .or_else(|| texture_derived(m, name, &|_| None).and_then(|v| v.first().copied()))
        .unwrap_or([0.0; 4])
}

/// `_ST`, `_TexelSize`, `_HDR` of a texture property; `size` gives a bound texture's size.
fn texture_derived(
    m: &Material<'_>,
    name: &str,
    size: &dyn Fn(&str) -> Option<(u32, u32)>,
) -> Option<Vec<[f32; 4]>> {
    if let Some(tex) = name.strip_suffix("_ST") {
        let st = m
            .tex_envs
            .iter()
            .rev()
            .find(|(k, _)| k == tex)
            .map_or([1.0, 1.0, 0.0, 0.0], |(_, e)| {
                [e.scale[0], e.scale[1], e.offset[0], e.offset[1]]
            });
        return Some(vec![st]);
    }
    if let Some(tex) = name.strip_suffix("_TexelSize") {
        let (w, h) = size(tex).unwrap_or((1, 1));
        return Some(v(1.0 / w as f32, 1.0 / h as f32, w as f32, h as f32));
    }
    name.strip_suffix("_HDR").map(|_| v(1.0, 1.0, 0.0, 0.0))
}

pub fn put(buf: &mut [u8], f: &Field, values: &[[f32; 4]]) {
    let regs = if f.rows > 1 { f.cols.max(f.rows) } else { 1 } * f.array.max(1);
    for (r, val) in values.iter().take(regs as usize).enumerate() {
        let at = (f.offset + 16 * r as u32) as usize;
        let n = if f.rows > 1 || f.array > 1 {
            4
        } else {
            f.cols as usize
        };
        for (c, x) in val.iter().take(n).enumerate() {
            let bytes = match f.ty {
                ParamType::Int | ParamType::Bool | ParamType::UInt | ParamType::Short => {
                    (*x as i32).to_le_bytes()
                }
                _ => x.to_le_bytes(),
            };
            if let Some(dst) = buf.get_mut(at + 4 * c..at + 4 * c + 4) {
                dst.copy_from_slice(&bytes);
            }
        }
    }
}

/// Global values by name (`None` = zero).
pub type Globals<'a> = &'a dyn Fn(&str) -> Option<Vec<[f32; 4]>>;

/// The bytes of `cb` and where each field's value came from (the fixed globals).
pub fn fill(
    cb: &CBuffer,
    m: &Material<'_>,
    sh: &Shader,
    size: &dyn Fn(&str) -> Option<(u32, u32)>,
    target: (u32, u32),
) -> (Vec<u8>, Vec<Record>) {
    fill_scene(cb, m, sh, size, &|n| global(n, target.0, target.1))
}

/// [`fill`] with the caller's globals in place of the fixed ones (`reference` scenes).
pub fn fill_scene(
    cb: &CBuffer,
    m: &Material<'_>,
    sh: &Shader,
    size: &dyn Fn(&str) -> Option<(u32, u32)>,
    globals: Globals<'_>,
) -> (Vec<u8>, Vec<Record>) {
    let mut buf = vec![0u8; cb.size.max(16) as usize];
    let mut rec = Vec::new();
    for f in &cb.fields {
        let (src, vals) = if let Some((s, v)) = property(m, sh, &f.name) {
            (s, v)
        } else if let Some(v) = texture_derived(m, &f.name, size) {
            (Source::Texture, v)
        } else if let Some(v) = globals(&f.name) {
            (Source::Global, v)
        } else {
            (Source::Zero, v(0.0, 0.0, 0.0, 0.0))
        };
        put(&mut buf, f, &vals);
        rec.push((f.name.clone(), src, vals[0]));
    }
    (buf, rec)
}

/// The bytes of a pass shader's `cb` (no material): every field from `globals`, else zero.
pub fn fill_globals(cb: &CBuffer, globals: Globals<'_>) -> Vec<u8> {
    let mut buf = vec![0u8; cb.size.max(16) as usize];
    for f in &cb.fields {
        if let Some(v) = globals(&f.name) {
            put(&mut buf, f, &v);
        }
    }
    buf
}
