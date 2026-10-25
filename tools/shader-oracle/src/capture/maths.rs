//! Captured inputs -> the per-material comparison: the material's own constants replaced by the
//! captured values (by the variant layout's names), then `run::run_material` runs vanilla's
//! DXBC and our WGSL on them. Its per-term diff isolates our maths from our reconstruction of
//! the material's constants; the texture check says whether both sides also sampled exactly the
//! captured texels.

use super::model::DrawDir;
use crate::assets::{FoundMaterial, Res};
use crate::textures;
use rsf_assets::Resolver;
use rsf_assets::shader::params::Layout;
use rsf_assets::shader::{PropKind, Shader};
use rsf_assets::typed::TexEnv;
use rsf_assets::upload::Role;

fn to_srgb(c: f32) -> f32 {
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

fn set<T: Clone>(list: &mut Vec<(std::borrow::Cow<'_, str>, T)>, name: &str, v: T) {
    match list.iter_mut().find(|(k, _)| k == name) {
        Some(e) => e.1 = v,
        None => list.push((name.to_string().into(), v)),
    }
}

/// The material with every captured property value written back in its serialized form
/// (Color properties de-linearised, as Unity linearises them on upload). Returns the names set.
pub fn with_captured(
    m: &mut FoundMaterial<'_>,
    sh: &Shader,
    values: &[(String, [f32; 4])],
) -> Vec<String> {
    let mut set_names = Vec::new();
    for (name, v) in values {
        if name.ends_with("[0]") {
            continue;
        }
        if let Some(tex) = name.strip_suffix("_ST") {
            if let Some(e) = m.material.tex_envs.iter_mut().find(|(k, _)| k == tex) {
                e.1.scale = [v[0], v[1]];
                e.1.offset = [v[2], v[3]];
                set_names.push(name.clone());
            }
            continue;
        }
        let Some(p) = sh.prop(name) else { continue };
        match p.kind {
            PropKind::Color if crate::values::uploads_raw(p, name) => {
                set(&mut m.material.colors, name, *v);
            }
            PropKind::Color => {
                let c = [to_srgb(v[0]), to_srgb(v[1]), to_srgb(v[2]), v[3]];
                set(&mut m.material.colors, name, c);
            }
            PropKind::Vector => {
                let v = v.map(|x| if x.is_nan() { 0.0 } else { x });
                set(&mut m.material.colors, name, v);
            }
            PropKind::Texture => continue,
            _ => set(&mut m.material.floats, name, v[0]),
        }
        set_names.push(name.clone());
    }
    set_names
}

/// Per captured PS texture: does the oracle's load of the material's texture at that slot give
/// exactly the captured top-mip bytes?
pub fn texture_check(
    res: &Resolver<'_>,
    m: &FoundMaterial<'_>,
    layout: &Layout,
    dd: &DrawDir,
) -> Vec<String> {
    let Some(ps) = dd.draw.stages.get("ps") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for t in &ps.textures {
        let name = layout
            .textures
            .iter()
            .find(|x| x.slot == t.slot as i32)
            .map(|x| x.name.clone());
        let Some(name) = name else {
            out.push(format!("t{}: no layout slot", t.slot));
            continue;
        };
        let captured = t
            .files
            .iter()
            .find(|f| f.mip == t.first_mip && f.slice == t.first_slice)
            .and_then(|f| dd.bytes(&f.file).ok());
        let ours = m
            .material
            .texture(&name)
            .map(|env: &TexEnv| textures::load(res, m.at, env, Role::Color));
        let verdict = match (captured, ours) {
            (Some(c), Some(Ok(img))) if img.data.starts_with(&c) || c.starts_with(&img.data) => {
                "identical texels".to_string()
            }
            (Some(c), Some(Ok(img))) => format!(
                "DIFFERENT ({} vs {} bytes, {:?})",
                c.len(),
                img.data.len(),
                img.format
            ),
            (_, Some(Err(e))) => format!("load failed: {e}"),
            (_, None) => "material has no such texture (shader default)".into(),
            (None, _) => "no captured file".into(),
        };
        out.push(format!(
            "t{} {name} ({} {}x{}): {verdict}",
            t.slot, t.view_format, t.width, t.height
        ));
    }
    out
}

pub fn captured_values(
    layout: Option<&Layout>,
    cbuffers: &[(u32, Vec<u8>)],
) -> Res<Vec<(String, [f32; 4])>> {
    Ok(layout
        .map(|l| super::identify::named_values(l, cbuffers))
        .unwrap_or_default())
}
