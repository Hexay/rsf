//! What a Unity material puts into a variant's constant buffers, by field name: its saved
//! property, else the shader's default; Color properties linearised as Unity does in a linear
//! project unless `[HDR]`; then a texture property's `_ST`, `_TexelSize` and `_HDR`.
//! Evidence for the colour rule: docs/client/FIDELITY.md § Colour uploads.

use rsf_assets::shader::{PropKind, Shader};
use rsf_assets::typed::Material;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum From {
    Material,
    /// A Color uploaded as serialized.
    MaterialRaw,
    Default,
}

/// Unity's ShaderPropertyFlags.HDR.
pub const PROP_FLAG_HDR: u32 = 0x10;

pub fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn linear([r, g, b, a]: [f32; 4]) -> [f32; 4] {
    [srgb_to_linear(r), srgb_to_linear(g), srgb_to_linear(b), a]
}

/// The property `name` as uploaded; `raw` names more Color properties to leave unconverted.
pub fn property(m: &Material<'_>, sh: &Shader, name: &str, raw: &dyn Fn(&str) -> bool) -> Option<(From, [f32; 4])> {
    let p = sh.prop(name);
    let color = p.is_some_and(|p| p.kind == PropKind::Color);
    let keep = p.is_some_and(|p| p.flags & PROP_FLAG_HDR != 0) || raw(name);
    if let Some(c) = m.color(name) {
        return Some(match (color, keep) {
            (true, true) => (From::MaterialRaw, c),
            (true, false) => (From::Material, linear(c)),
            (false, _) => (From::Material, c),
        });
    }
    if let Some(f) = m.float(name).or_else(|| m.int(name).map(|i| i as f32)) {
        return Some((From::Material, [f, 0.0, 0.0, 0.0]));
    }
    let p = p?;
    let [x, y, z, w] = p.default;
    Some((
        From::Default,
        match p.kind {
            PropKind::Color if keep => [x, y, z, w],
            PropKind::Color => linear([x, y, z, w]),
            PropKind::Vector => [x, y, z, w],
            PropKind::Texture => return None,
            _ => [x, 0.0, 0.0, 0.0],
        },
    ))
}

fn texel_size(size: Option<(u32, u32)>) -> [f32; 4] {
    let (w, h) = size.unwrap_or((1, 1));
    [1.0 / w as f32, 1.0 / h as f32, w as f32, h as f32]
}

const NO_ST: [f32; 4] = [1.0, 1.0, 0.0, 0.0];
const HDR: [f32; 4] = [1.0, 1.0, 0.0, 0.0];

/// `_ST`, `_TexelSize`, `_HDR` of a texture property; `size` gives a bound texture's size.
pub fn texture_derived(m: &Material<'_>, name: &str, size: &dyn Fn(&str) -> Option<(u32, u32)>) -> Option<[f32; 4]> {
    if let Some(tex) = name.strip_suffix("_ST") {
        let env = m.tex_envs.iter().rev().find(|(k, _)| k == tex);
        return Some(env.map_or(NO_ST, |(_, e)| [e.scale[0], e.scale[1], e.offset[0], e.offset[1]]));
    }
    if let Some(tex) = name.strip_suffix("_TexelSize") {
        return Some(texel_size(size(tex)));
    }
    name.strip_suffix("_HDR").map(|_| HDR)
}

/// A material's constants, detached from the install's bytes: [`property`] of every property the
/// material saves or the shader declares, and what [`texture_derived`] needs.
#[derive(Clone, Debug, Default)]
pub struct Constants {
    values: HashMap<String, [f32; 4]>,
    st: HashMap<String, [f32; 4]>,
    sizes: HashMap<String, (u32, u32)>,
}

impl Constants {
    pub fn of(m: &Material<'_>, sh: &Shader) -> Self {
        let saved = m.colors.iter().map(|(k, _)| k.as_ref());
        let saved = saved.chain(m.floats.iter().map(|(k, _)| k.as_ref())).chain(m.ints.iter().map(|(k, _)| k.as_ref()));
        let names = saved.chain(sh.props.iter().map(|p| p.name.as_str()));
        let values = names.filter_map(|n| Some((n.to_string(), property(m, sh, n, &|_| false)?.1))).collect();
        let st = m.tex_envs.iter().map(|(k, e)| (k.to_string(), [e.scale[0], e.scale[1], e.offset[0], e.offset[1]]));
        Self {
            values,
            st: st.collect(),
            sizes: HashMap::new(),
        }
    }

    /// The full-resolution size of the texture bound to property `texture`.
    pub fn set_size(&mut self, texture: &str, size: (u32, u32)) {
        self.sizes.insert(texture.to_string(), size);
    }

    pub fn get(&self, name: &str) -> Option<[f32; 4]> {
        if let Some(v) = self.values.get(name) {
            return Some(*v);
        }
        if let Some(tex) = name.strip_suffix("_ST") {
            return Some(self.st.get(tex).copied().unwrap_or(NO_ST));
        }
        if let Some(tex) = name.strip_suffix("_TexelSize") {
            return Some(texel_size(self.sizes.get(tex).copied()));
        }
        name.strip_suffix("_HDR").map(|_| HDR)
    }
}
