//! Unity materials -> bring-up Bevy materials (CLIENT.md step 5). Each material is read with its
//! shader's metadata, mapped by family onto a Bevy-free [`Surface`] (`family`, `standard`,
//! `blend`, `fallback`), and turned into a Bevy material by `gpu`. Each material, shader and
//! (texture, role) is loaded once.

mod blend;
pub(crate) mod ext;
mod fallback;
pub mod family;
mod foliage;
pub mod gpu;
mod props;
pub mod report;
pub(crate) mod standard;
mod state;
pub mod surface;
mod terrain_layer;
pub mod vertex;

pub use foliage::base_color_multiplier;
pub use standard::srgb_to_linear;

use bevy::asset::{AssetHandleProvider, Handle};
use bevy::image::Image;
use rsf_assets::serialized::{CLASS_CUBEMAP, CLASS_MATERIAL, CLASS_TEXTURE2D, CLASS_TEXTURE2DARRAY};
use rsf_assets::shader::{self, Shader};
use rsf_assets::typed::{Material, TexEnv};
use rsf_assets::upload::Role;
use rsf_assets::{AssetRef, Located, Resolver, SectionId};
use std::collections::{BTreeMap, HashMap};
use std::io;
use std::sync::Arc;
use surface::{Family, Surface};

pub struct SceneMaterial {
    pub name: String,
    pub shader: String,
    /// The material's enabled keywords as serialized.
    pub keywords: Vec<String>,
    pub surface: Surface,
    /// What `--tree` prints: family, unconsumed properties/keywords.
    pub note: String,
}

/// What a loaded Bevy material stands for in the install (the fidelity state dump names it so).
#[derive(Debug, Clone)]
pub struct MaterialInfo {
    pub name: String,
    pub shader: String,
    pub keywords: Vec<String>,
    pub family: Family,
    pub queue: i32,
    pub emission_raw: bool,
}

impl MaterialInfo {
    pub fn of(m: &SceneMaterial) -> Self {
        Self {
            name: m.name.clone(),
            shader: m.shader.clone(),
            keywords: m.keywords.clone(),
            family: m.surface.family,
            queue: m.surface.queue,
            emission_raw: m.surface.emission_raw,
        }
    }
}

/// [`MaterialInfo`] by the Bevy material it was loaded into.
#[derive(bevy::prelude::Resource, Default)]
pub struct MaterialInfos(pub HashMap<bevy::asset::AssetId<gpu::RustMaterial>, Arc<MaterialInfo>>);

/// A Texture2D a material samples, with the handle its image will be inserted under once
/// decoded (`load::jobs`).
#[derive(Clone)]
pub struct TextureRef {
    pub section: SectionId,
    pub path_id: i64,
    pub role: Role,
    pub handle: Handle<Image>,
}

/// Every material and texture the loaded prefabs use, each once. Textures are only named
/// here; decoding them is a separate job.
pub struct Library {
    pub materials: Vec<SceneMaterial>,
    pub textures: Vec<TextureRef>,
    pub warnings: Vec<String>,
    /// Fallback shader name -> materials that used it.
    pub unmapped: BTreeMap<String, usize>,
    by_material: HashMap<(SectionId, i64), Option<usize>>,
    by_texture: HashMap<(SectionId, i64, Role), Option<usize>>,
    shaders: ShaderCache,
    images: AssetHandleProvider,
}

/// Shader metadata by (section, path id); `None` when it didn't read.
#[derive(Default)]
pub struct ShaderCache(HashMap<(SectionId, i64), Option<Arc<Shader>>>);

impl ShaderCache {
    /// The material's shader, read on first use.
    pub fn get(&mut self, res: &Resolver<'_>, from: SectionId, r: AssetRef) -> Option<Arc<Shader>> {
        let at = res.resolve(from, r).ok()??;
        self.0
            .entry((at.section, at.object.path_id))
            .or_insert_with(|| {
                let s = res.section(at.section).ok()?;
                shader::read(s, at.object).ok().map(Arc::new)
            })
            .clone()
    }
}

impl Library {
    /// `images` reserves the handle of each texture as it is first named.
    pub fn new(images: AssetHandleProvider) -> Self {
        Self {
            materials: Vec::new(),
            textures: Vec::new(),
            warnings: Vec::new(),
            unmapped: BTreeMap::new(),
            by_material: HashMap::new(),
            by_texture: HashMap::new(),
            shaders: ShaderCache::default(),
            images,
        }
    }

    /// The scene material for a renderer's material slot, loading it (and its textures) once.
    pub fn material(&mut self, res: &Resolver<'_>, from: SectionId, r: AssetRef) -> Option<usize> {
        let at = res.resolve(from, r).ok()??;
        let key = (at.section, at.object.path_id);
        if let Some(&i) = self.by_material.get(&key) {
            return i;
        }
        let i = match self.load_material(res, at) {
            Ok(m) => {
                self.materials.push(m);
                Some(self.materials.len() - 1)
            }
            Err(e) => {
                self.warnings.push(format!("material {key:?}: {e}"));
                None
            }
        };
        self.by_material.insert(key, i);
        i
    }

    /// The shader `r` names from `from`, metadata only.
    pub fn shader(&mut self, res: &Resolver<'_>, from: SectionId, r: AssetRef) -> Option<Arc<Shader>> {
        self.shaders.get(res, from, r)
    }

    /// The image handle of a texture slot decoded as stored, naming it on first use; cubemaps
    /// and 2D arrays too (`load::jobs::run_texture` decodes by class).
    pub fn stored_texture_handle(&mut self, res: &Resolver<'_>, from: SectionId, env: &TexEnv) -> Option<Handle<Image>> {
        let i = self.texture_of(res, from, env, Role::Color, &[CLASS_TEXTURE2D, CLASS_CUBEMAP, CLASS_TEXTURE2DARRAY])?;
        Some(self.textures[i].handle.clone())
    }

    fn load_material(&mut self, res: &Resolver<'_>, at: Located<'_>) -> io::Result<SceneMaterial> {
        if at.object.class_id != CLASS_MATERIAL {
            return Err(io::Error::other(format!("class {}", at.object.class_id)));
        }
        let m: Material = res.typed(at).map_err(io::Error::other)?;
        let sh = self.shaders.get(res, at.section, m.shader);
        let shader_name = sh
            .as_ref()
            .map_or("<unresolved>".into(), |s| s.name.clone());
        let mapped = {
            let mut load = |env: &TexEnv, role| self.texture(res, at.section, env, role);
            family::map(&m, sh.as_deref(), &mut load)
        };
        if mapped.surface.family == Family::Fallback {
            *self.unmapped.entry(shader_name.clone()).or_default() += 1;
        }
        Ok(SceneMaterial {
            name: m.name.to_string(),
            keywords: m.valid_keywords.iter().map(|k| k.to_string()).collect(),
            note: format!(
                "{} ({}); keywords [{}]; unconsumed [{}]",
                shader_name,
                mapped.surface.family.label(),
                m.valid_keywords.join(" "),
                mapped.unconsumed.join(" ")
            ),
            surface: mapped.surface,
            shader: shader_name,
        })
    }

    fn texture(
        &mut self,
        res: &Resolver<'_>,
        from: SectionId,
        env: &TexEnv,
        role: Role,
    ) -> Option<usize> {
        self.texture_of(res, from, env, role, &[CLASS_TEXTURE2D])
    }

    /// [`Self::texture`] for a slot that takes any of `classes`.
    fn texture_of(&mut self, res: &Resolver<'_>, from: SectionId, env: &TexEnv, role: Role, classes: &[i32]) -> Option<usize> {
        let at = res.resolve(from, env.texture).ok()??;
        let key = (at.section, at.object.path_id, role);
        let allowed = classes.contains(&at.object.class_id);
        match self.by_texture.get(&key) {
            Some(&Some(i)) => return allowed.then_some(i),
            Some(None) if !allowed => return None,
            _ => {}
        }
        let i = if allowed {
            self.textures.push(TextureRef {
                section: at.section,
                path_id: at.object.path_id,
                role,
                handle: self.images.reserve_handle().typed::<Image>(),
            });
            Some(self.textures.len() - 1)
        } else {
            self.warnings.push(format!(
                "texture {key:?}: class {} is not a Texture2D",
                at.object.class_id
            ));
            None
        };
        self.by_texture.insert(key, i);
        i
    }
}
