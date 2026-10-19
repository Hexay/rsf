//! Reads a Unity material through its shader's schema and records every property and keyword a
//! family mapping consumes; `report` diffs that record against what the material sets.

use super::surface::Tex;
use rsf_assets::shader::Shader;
use rsf_assets::typed::{Material, TexEnv};
use rsf_assets::upload::Role;
use std::collections::BTreeSet;

/// Loads (or, for the report, pretends to load) a texture slot; `None` when it fails.
pub type LoadTexture<'t> = dyn FnMut(&TexEnv, Role) -> Option<usize> + 't;

pub struct Props<'a, 'm, 't> {
    pub m: &'a Material<'m>,
    pub sh: Option<&'a Shader>,
    load: &'a mut LoadTexture<'t>,
    pub consumed: BTreeSet<String>,
}

impl<'a, 'm, 't> Props<'a, 'm, 't> {
    pub fn new(m: &'a Material<'m>, sh: Option<&'a Shader>, load: &'a mut LoadTexture<'t>) -> Self {
        Self {
            m,
            sh,
            load,
            consumed: BTreeSet::new(),
        }
    }

    pub fn mark(&mut self, names: &[&str]) {
        self.consumed.extend(names.iter().map(|n| n.to_string()));
    }

    /// Marks every declared property starting with `prefix`: inputs of a feature whose keyword
    /// is off, which the shader variant never reads.
    pub fn mark_inert_prefix(&mut self, prefix: &str) {
        let names: Vec<String> = self
            .sh
            .iter()
            .flat_map(|s| &s.props)
            .filter(|p| p.name.starts_with(prefix))
            .map(|p| p.name.clone())
            .collect();
        self.consumed.extend(names);
    }

    fn default(&self, name: &str) -> Option<[f32; 4]> {
        self.sh.and_then(|s| s.prop(name)).map(|p| p.default)
    }

    /// The value without consuming it: material, else shader default, else 0.
    pub fn peek_float(&self, name: &str) -> f32 {
        self.m
            .float(name)
            .or_else(|| self.m.int(name).map(|i| i as f32))
            .or_else(|| self.default(name).map(|d| d[0]))
            .unwrap_or(0.0)
    }

    pub fn float(&mut self, name: &str) -> f32 {
        self.mark(&[name]);
        self.peek_float(name)
    }

    /// A float toggle (`[Toggle]`, `[MaterialToggle]`) read as on/off.
    pub fn flag(&mut self, name: &str) -> bool {
        self.float(name) > 0.5
    }

    /// Material colour, else shader default, else opaque white.
    pub fn color(&mut self, name: &str) -> [f32; 4] {
        self.mark(&[name]);
        self.m
            .color(name)
            .or_else(|| self.default(name))
            .unwrap_or([1.0; 4])
    }

    /// An enabled keyword; consumed whether on or off, since the mapping branched on it.
    pub fn keyword(&mut self, kw: &str) -> bool {
        self.mark(&[kw]);
        self.m.valid_keywords.iter().any(|k| k == kw)
    }

    pub fn has_texture(&self, name: &str) -> bool {
        self.m.texture(name).is_some()
    }

    pub fn texture(&mut self, name: &str, role: Role) -> Option<Tex> {
        self.mark(&[name]);
        let env = *self.m.texture(name)?;
        let image = (self.load)(&env, role)?;
        Some(Tex {
            image,
            st: [env.scale[0], env.scale[1], env.offset[0], env.offset[1]],
        })
    }

    /// A texture slot's `_ST` (scale xy, offset zw), bound or not; identity without the slot.
    pub fn st(&mut self, name: &str) -> [f32; 4] {
        self.mark(&[name]);
        // `Material::texture` skips null slots, whose `_ST` the shader still reads.
        self.m
            .tex_envs
            .iter()
            .rev()
            .find(|(k, _)| k == name)
            .map_or([1.0, 1.0, 0.0, 0.0], |(_, e)| {
                [e.scale[0], e.scale[1], e.offset[0], e.offset[1]]
            })
    }

    /// Whether the shader declares the property (true without a shader).
    pub fn declared(&self, name: &str) -> bool {
        self.sh.is_none_or(|s| s.prop(name).is_some())
    }

    /// The first declared, bound slot of `names`; consumes the one it picks.
    pub fn first_texture(&mut self, names: &[&str], role: Role) -> Option<Tex> {
        let name = names
            .iter()
            .find(|n| self.declared(n) && self.has_texture(n))?;
        self.texture(name, role)
    }
}
