//! Loader side of the translated G-buffer path: a material's DEFERRED pass variant, translated
//! once per shader and keyword set, with the material's constants and the textures its slots
//! read. docs/client/MATERIALS-XLATE.md § Loading.

use super::route::{self, Force};
use crate::material::surface::Cull;
use bevy::asset::Handle;
use bevy::image::Image;
use rsf_assets::serialized::CLASS_TEXTURE2D;
use rsf_assets::shader::Shader;
use rsf_assets::shader::params::TextureSlot;
use rsf_assets::shader::program::Stage;
use rsf_assets::shader::variant;
use rsf_assets::typed::{Material, TexEnv, Texture2D};
use rsf_assets::{Located, Resolver, SectionId};
use rsf_shader_xlate::gpu::SamplerSpec;
use rsf_shader_xlate::material::Constants;
use rsf_shader_xlate::{Pass, Translator, find};
use std::collections::HashMap;
use std::sync::Arc;

pub struct Slot {
    pub name: String,
    /// Unity `TextureDimension` (2 = 2D, 3 = 3D, 4 = cube, 5 = 2D array).
    pub dim: i32,
    /// The material's texture (2D only) and its own sampler state.
    pub image: Option<(Handle<Image>, SamplerSpec)>,
    /// Unity's built-in texture bound when the material has none (`white`, `black`, `bump`, ...).
    pub default: String,
}

/// Everything a translated draw of one material needs besides the mesh and the view.
pub struct Source {
    pub label: String,
    pub pass: Arc<Pass>,
    pub constants: Constants,
    pub slots: Vec<Slot>,
    pub cull: Cull,
}

impl Source {
    /// Identity of this source in the render world's caches.
    pub fn key(self: &Arc<Self>) -> usize {
        Arc::as_ptr(self) as usize // as-ok: pointer identity
    }
}

type PassKey = (SectionId, i64, Vec<String>);

/// Translated passes by shader and keyword set; a variant that fails is tried once.
#[derive(Default)]
pub struct Translations {
    pub force: Force,
    translator: Translator,
    passes: HashMap<PassKey, Option<Arc<Pass>>>,
    pub warnings: Vec<String>,
}

fn translate(tr: &Translator, res: &'static Resolver<'static>, at: Located<'_>, sh: &Shader, keywords: &[&str]) -> Result<Pass, String> {
    let io = |e: std::io::Error| e.to_string();
    let pass = route::deferred_pass(sh).ok_or("no DEFERRED pass")?;
    let full = find::full_at(res, at).map_err(io)?;
    for stage in [Stage::Hull, Stage::Domain, Stage::Geometry] {
        if variant::select_in(&full, pass.0, pass.1, stage, keywords).is_some() {
            return Err(format!("the pass has a {} stage", stage.short()));
        }
    }
    tr.pass(&find::pass_blobs(&full, pass, keywords).map_err(io)?)
}

impl Translations {
    fn pass(&mut self, res: &'static Resolver<'static>, at: Located<'_>, sh: &Shader, keywords: &[&str]) -> Option<Arc<Pass>> {
        let mut sorted: Vec<String> = keywords.iter().map(|k| k.to_string()).collect();
        sorted.sort();
        let key = (at.section, at.object.path_id, sorted);
        if let Some(p) = self.passes.get(&key) {
            return p.clone();
        }
        let pass = match translate(&self.translator, res, at, sh, keywords) {
            Ok(p) => Some(Arc::new(p)),
            Err(e) => {
                self.warnings.push(format!("{} [{}] stays on the fallback: {e}", sh.name, keywords.join(" ")));
                None
            }
        };
        self.passes.insert(key, pass.clone());
        pass
    }

    /// The translated draw of material `m` (at `at`) on shader `sh`, or None when the shader
    /// stays on the hand-ported path or its variant did not translate. `load` names a 2D
    /// texture for decoding as stored (no role conversion).
    pub fn source(
        &mut self,
        res: &'static Resolver<'static>,
        at: Located<'_>,
        m: &Material<'_>,
        sh: &Shader,
        cull: Cull,
        load: &mut dyn FnMut(&TexEnv) -> Option<Handle<Image>>,
    ) -> Option<Arc<Source>> {
        if !route::translated(sh, self.force) {
            return None;
        }
        let shader_at = res.resolve(at.section, m.shader).ok()??;
        let keywords: Vec<&str> = m.valid_keywords.iter().map(|k| k.as_ref()).collect();
        let pass = self.pass(res, shader_at, sh, &keywords)?;
        let mut constants = Constants::of(m, sh);
        let mut slots: Vec<Slot> = Vec::new();
        let all = pass.vs_layout.textures.iter().chain(&pass.ps_layout.textures);
        for TextureSlot { name, dim, .. } in all {
            if slots.iter().any(|s| s.name == *name) {
                continue;
            }
            let image = m.texture(name).and_then(|env| {
                let tex = res.resolve(at.section, env.texture).ok()??;
                if tex.object.class_id != CLASS_TEXTURE2D || *dim != 2 {
                    return None;
                }
                let t: Texture2D = res.typed(tex).ok()?;
                let s = &t.settings;
                constants.set_size(name, (t.width.max(1) as u32, t.height.max(1) as u32)); // as-ok: texture size
                Some((load(env)?, SamplerSpec::unity(s.filter_mode, [s.wrap_u, s.wrap_v, s.wrap_w])))
            });
            let default = match sh.prop(name) {
                Some(p) => p.default_texture.clone(),
                None if *dim == 4 => "black".into(),
                None => "white".into(),
            };
            slots.push(Slot {
                name: name.clone(),
                dim: *dim,
                image,
                default,
            });
        }
        Some(Arc::new(Source {
            label: format!("{} ({})", m.name, sh.name),
            pass,
            constants,
            slots,
            cull,
        }))
    }
}
