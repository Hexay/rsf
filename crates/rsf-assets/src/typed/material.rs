//! Material (class 21). Property maps keep file order and duplicates; look-ups take the last.

use super::Decode;
use super::cursor::Cursor;
use crate::object::AssetRef;
use crate::serialized::CLASS_MATERIAL;
use std::borrow::Cow;
use std::io;

/// A texture slot plus its UV transform. `texture` is null for most declared slots.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TexEnv {
    pub texture: AssetRef,
    pub scale: [f32; 2],
    pub offset: [f32; 2],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Material<'a> {
    pub name: Cow<'a, str>,
    pub shader: AssetRef,
    pub valid_keywords: Vec<Cow<'a, str>>,
    pub invalid_keywords: Vec<Cow<'a, str>>,
    pub lightmap_flags: u32,
    pub enable_instancing_variants: bool,
    pub double_sided_gi: bool,
    /// -1 means the shader's queue.
    pub custom_render_queue: i32,
    pub string_tag_map: Vec<(Cow<'a, str>, Cow<'a, str>)>,
    pub disabled_shader_passes: Vec<Cow<'a, str>>,
    pub tex_envs: Vec<(Cow<'a, str>, TexEnv)>,
    pub ints: Vec<(Cow<'a, str>, i32)>,
    pub floats: Vec<(Cow<'a, str>, f32)>,
    pub colors: Vec<(Cow<'a, str>, [f32; 4])>,
    /// (groupName, itemName).
    pub build_texture_stacks: Vec<(Cow<'a, str>, Cow<'a, str>)>,
}

fn last<'s, T>(list: &'s [(Cow<'_, str>, T)], key: &str) -> Option<&'s T> {
    list.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v)
}

impl Material<'_> {
    /// A bound (non-null) texture slot.
    pub fn texture(&self, slot: &str) -> Option<&TexEnv> {
        last(&self.tex_envs, slot).filter(|t| !t.texture.is_null())
    }
    pub fn float(&self, name: &str) -> Option<f32> {
        last(&self.floats, name).copied()
    }
    pub fn int(&self, name: &str) -> Option<i32> {
        last(&self.ints, name).copied()
    }
    pub fn color(&self, name: &str) -> Option<[f32; 4]> {
        last(&self.colors, name).copied()
    }
    pub fn tag(&self, name: &str) -> Option<&str> {
        last(&self.string_tag_map, name).map(|v| v.as_ref())
    }
}

/// A `map<string, T>`; its Array node doesn't align, and every `T` here ends 4-aligned.
fn map<'a, T>(
    c: &mut Cursor<'a>,
    mut value: impl FnMut(&mut Cursor<'a>) -> io::Result<T>,
) -> io::Result<Vec<(Cow<'a, str>, T)>> {
    c.vec(8, |c| Ok((c.string()?, value(c)?)))
}

impl<'a> Decode<'a> for Material<'a> {
    const CLASS_ID: i32 = CLASS_MATERIAL;
    const NAME: &'static str = "Material";
    const HASHES: &'static [u64] = &[0x6099_7566_78be_d8a5];

    fn decode(c: &mut Cursor<'a>) -> io::Result<Self> {
        let name = c.string()?;
        let shader = c.pptr()?;
        let valid_keywords = c.strings()?;
        let invalid_keywords = c.strings()?;
        let lightmap_flags = c.u32()?;
        let enable_instancing_variants = c.bool()?;
        let double_sided_gi = c.bool()?;
        c.align()?;
        let custom_render_queue = c.i32()?;
        let string_tag_map = map(c, Cursor::string)?;
        let disabled_shader_passes = c.strings()?;
        let tex_envs = map(c, |c| {
            Ok(TexEnv {
                texture: c.pptr()?,
                scale: c.floats()?,
                offset: c.floats()?,
            })
        })?;
        let ints = map(c, Cursor::i32)?;
        let floats = map(c, Cursor::f32)?;
        let colors = map(c, Cursor::floats::<4>)?;
        let build_texture_stacks = c.vec(8, |c| Ok((c.string()?, c.string()?)))?;
        c.align()?;
        Ok(Self {
            name,
            shader,
            valid_keywords,
            invalid_keywords,
            lightmap_flags,
            enable_instancing_variants,
            double_sided_gi,
            custom_render_queue,
            string_tag_map,
            disabled_shader_passes,
            tex_envs,
            ints,
            floats,
            colors,
            build_texture_stacks,
        })
    }
}
