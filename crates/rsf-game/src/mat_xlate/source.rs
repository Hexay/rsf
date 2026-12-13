//! Loader side of the translated G-buffer path: a material's DEFERRED pass variant, translated
//! once per shader and keyword set, with the material's constants and the textures its slots
//! read. docs/client/MATERIALS-XLATE.md § Loading.

use super::forward::{ForwardState, LAST_OPAQUE_QUEUE, STAND_INS};
use super::globals;
use super::route::{self, Force};
use super::skin::load::SkinLoads;
use crate::material::surface::Cull;
use bevy::asset::Handle;
use bevy::image::Image;
use rsf_assets::serialized::{CLASS_CUBEMAP, CLASS_TEXTURE2D, CLASS_TEXTURE2DARRAY};
use rsf_assets::shader::Shader;
use rsf_assets::shader::params::TextureSlot;
use rsf_assets::shader::program::Stage;
use rsf_assets::shader::variant;
use rsf_assets::typed::{Cubemap, Material, TexEnv, Texture2D, Texture2DArray, TextureSettings};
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
    /// The material's texture (2D, cube or 2D array) and its own sampler state.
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
    /// Set for a forward pass, drawn into the view's colour target; None: the DEFERRED pass.
    pub forward: Option<ForwardState>,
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
    pub skins: SkinLoads,
    pub warnings: Vec<String>,
    /// Shaders already reported as having a forward pass we cannot draw.
    unfed: std::collections::HashSet<String>,
}

fn translate(tr: &Translator, res: &'static Resolver<'static>, at: Located<'_>, pass: (usize, usize), keywords: &[&str]) -> Result<Pass, String> {
    let io = |e: std::io::Error| e.to_string();
    let full = find::full_at(res, at).map_err(io)?;
    for stage in [Stage::Hull, Stage::Domain, Stage::Geometry] {
        if variant::select_in(&full, pass.0, pass.1, stage, keywords).is_some() {
            return Err(format!("the pass has a {} stage", stage.short()));
        }
    }
    tr.mesh_pass(&find::pass_blobs(&full, pass, keywords).map_err(io)?)
}

/// Size and sampler settings of the texture at `tex` when a slot of dimension `dim` can bind
/// it: a Texture2D (2), a Cubemap (4) or a Texture2DArray (5). A Texture3D has no decoder here.
fn stored(res: &Resolver<'_>, tex: Located<'_>, dim: i32) -> Option<((i32, i32), TextureSettings)> {
    match (tex.object.class_id, dim) {
        (CLASS_TEXTURE2D, 2) => res.typed::<Texture2D>(tex).ok().map(|t| ((t.width, t.height), t.settings)),
        (CLASS_CUBEMAP, 4) => res.typed::<Cubemap>(tex).ok().map(|c| ((c.texture.width, c.texture.height), c.texture.settings)),
        (CLASS_TEXTURE2DARRAY, 5) => res.typed::<Texture2DArray>(tex).ok().map(|a| ((a.width, a.height), a.settings)),
        _ => None,
    }
}

impl Translations {
    fn pass(&mut self, res: &'static Resolver<'static>, at: Located<'_>, (sh, pass): (&Shader, (usize, usize)), keywords: &[&str]) -> Option<Arc<Pass>> {
        let mut sorted: Vec<String> = keywords.iter().map(|k| k.to_string()).collect();
        sorted.sort();
        let key = (at.section, at.object.path_id, sorted);
        if let Some(p) = self.passes.get(&key) {
            return p.clone();
        }
        let pass = match translate(&self.translator, res, at, pass, keywords) {
            Ok(p) => Some(Arc::new(p)),
            Err(e) => {
                self.warnings.push(format!("{} [{}] stays on the fallback: {e}", sh.name, keywords.join(" ")));
                None
            }
        };
        self.passes.insert(key, pass.clone());
        pass
    }

    /// The DEFERRED pass of `sh` for a material of queue `queue`, or the forward pass the
    /// route draws, with its state for material `m`.
    fn routed(&mut self, m: &Material<'_>, sh: &Shader, queue: i32) -> Option<((usize, usize), Option<ForwardState>)> {
        let keywords: Vec<&str> = m.valid_keywords.iter().map(|k| k.as_ref()).collect();
        if route::translated(sh, &keywords, self.force) {
            // Unity draws a DEFERRED pass only up to queue 2500; later queues go forward.
            return (queue <= LAST_OPAQUE_QUEUE).then(|| Some((route::deferred_pass(sh)?, None))).flatten();
        }
        let pass = route::forward(sh, self.force)?;
        let float = |n: &str| m.float(n).or_else(|| sh.prop(n).map(|p| p.default[0]));
        match ForwardState::of(&sh.sub_shaders[pass.0].passes[pass.1].state, &float, queue) {
            Ok(state) => Some((pass, Some(state))),
            Err(e) => {
                self.warnings.push(format!("{} ({}) stays on the fallback: no equivalent of {e}", m.name, sh.name));
                None
            }
        }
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
        (cull, queue): (Cull, i32),
        load: &mut dyn FnMut(&TexEnv) -> Option<Handle<Image>>,
    ) -> Option<Arc<Source>> {
        let (at_pass, forward) = self.routed(m, sh, queue)?;
        let shader_at = res.resolve(at.section, m.shader).ok()??;
        let keywords: Vec<&str> = m.valid_keywords.iter().map(|k| k.as_ref()).collect();
        let pass = self.pass(res, shader_at, (sh, at_pass), &keywords)?;
        let mut constants = Constants::of(m, sh);
        if forward.is_some() {
            let fields = [&pass.vs_layout, &pass.ps_layout].into_iter().flat_map(|l| &l.cbuffers).flat_map(|cb| &cb.fields);
            let unfed = fields.map(|f| f.name.as_str()).find(|n| constants.get(n).is_none() && !globals::fed(n) && !STAND_INS.contains(n));
            // More than one target: a pass some script draws into the G-buffer (deferred decals).
            let why = match (pass.ps.outputs.len(), unfed) {
                (1, None) => None,
                (1, Some(name)) => Some(format!("reads {name}, which has no value")),
                (n, _) => Some(format!("writes {n} targets")),
            };
            if let Some(why) = why {
                if self.unfed.insert(sh.name.clone()) {
                    self.warnings.push(format!("{} stays on the fallback: its forward pass {why}", sh.name));
                }
                return None;
            }
        }
        let mut slots: Vec<Slot> = Vec::new();
        let all = pass.vs_layout.textures.iter().chain(&pass.ps_layout.textures);
        for TextureSlot { name, dim, .. } in all {
            if slots.iter().any(|s| s.name == *name) {
                continue;
            }
            let image = m.texture(name).and_then(|env| {
                let tex = res.resolve(at.section, env.texture).ok()??;
                let (size, s) = stored(res, tex, *dim)?;
                constants.set_size(name, (size.0.max(1) as u32, size.1.max(1) as u32)); // as-ok: texture size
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
            forward,
        }))
    }
}
