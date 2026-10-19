//! What a material actually changes about its shader: declared properties whose value differs
//! from the shader default (textures: bound), and enabled keywords the shader declares. Values a
//! material carries for undeclared properties are left over from an earlier shader and inert.

use super::{PropKind, Shader};
use crate::typed::Material;

const EPS: f32 = 1e-5;

fn differs(a: &[f32], b: &[f32]) -> bool {
    a.iter().zip(b).any(|(x, y)| (x - y).abs() > EPS)
}

/// Declared properties the material sets away from the shader default, in schema order.
pub fn active_properties<'s>(m: &Material<'_>, sh: &'s Shader) -> Vec<(&'s str, PropKind)> {
    sh.props
        .iter()
        .filter(|p| match p.kind {
            PropKind::Texture => m.texture(&p.name).is_some(),
            PropKind::Color | PropKind::Vector => {
                m.color(&p.name).is_some_and(|c| differs(&c, &p.default))
            }
            PropKind::Float | PropKind::Range => m
                .float(&p.name)
                .is_some_and(|f| differs(&[f], &p.default[..1])),
            PropKind::Int => m
                .int(&p.name)
                .map(|i| i as f32)
                .or_else(|| m.float(&p.name))
                .is_some_and(|f| differs(&[f], &p.default[..1])),
            PropKind::Other(_) => false,
        })
        .map(|p| (p.name.as_str(), p.kind))
        .collect()
}

/// Enabled keywords the shader declares, in material order.
pub fn active_keywords<'m>(m: &'m Material<'_>, sh: &Shader) -> Vec<&'m str> {
    m.valid_keywords
        .iter()
        .map(|k| k.as_ref())
        .filter(|k| sh.keywords.iter().any(|d| d == k))
        .collect()
}

/// A material float, else the shader default (Unity's lookup order for unset values).
pub fn float_or_default(m: &Material<'_>, sh: &Shader, name: &str) -> Option<f32> {
    m.float(name)
        .or_else(|| m.int(name).map(|i| i as f32))
        .or_else(|| sh.prop(name).map(|p| p.default[0]))
}
