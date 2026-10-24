//! A scene material at its G-buffer pass, ready to draw: the variant for its keywords, its
//! textures, constant buffers filled from the material and the scene globals, cull mode, and
//! the per-object fields patched per draw.

use super::bind::{self, View};
use super::camera::{M4, affine_inverse};
use super::globals::SceneGlobals;
use super::program::{self, PassProgram};
use super::texcache::TexCache;
use crate::assets::{self, FullShader, Res};
use crate::d3d::device::Dx;
use crate::d3d::pipeline::{self, Bindings, Cull};
use crate::values;
use rsf_assets::shader::cull;
use rsf_assets::shader::params::{CBuffer, Field, Layout};
use rsf_assets::shader::program::Blob;
use rsf_assets::{Resolver, SectionId};
use std::collections::HashMap;
use std::rc::Rc;
use windows::Win32::Graphics::Direct3D11::ID3D11Buffer;

/// Opaque/cutout materials end below this queue; transparent ones never reach the G-buffer.
const TRANSPARENT_QUEUE: i32 = 2500;

/// Fields rewritten between draws: per object, and per shadow cascade for casters.
const PATCHED: [&str; 4] = [
    "unity_ObjectToWorld",
    "unity_WorldToObject",
    "unity_MatrixVP",
    "unity_LightShadowBias",
];

/// A constant buffer holding patched fields: its filled bytes and those fields.
struct PatchCb {
    buffer: ID3D11Buffer,
    bytes: Vec<u8>,
    fields: Vec<Field>,
}

/// Which pass of the material to draw.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PassKind {
    GBuffer,
    /// `ShadowCaster` with `SHADOWS_DEPTH`, into the sun's cascades.
    Caster,
}

pub struct GMaterial {
    pub shader: String,
    pub name: String,
    pub pass: PassProgram,
    pub bind: Bindings,
    pub cull: Cull,
    patch_cbs: Vec<PatchCb>,
}

/// Decoded shaders and their decompressed D3D11 programs by object, shared by every material that
/// uses them.
#[derive(Default)]
pub struct Shaders<'a>(HashMap<(SectionId, i64), (Rc<FullShader<'a>>, Rc<Blob>)>);

impl GMaterial {
    /// Writes this draw's object-to-world (and its inverse) into the material's buffers.
    pub fn set_object(&mut self, dx: &Dx, o2w: &M4) {
        let w2o = affine_inverse(o2w);
        self.set_fields(
            dx,
            &[
                ("unity_ObjectToWorld", values::mat(*o2w)),
                ("unity_WorldToObject", values::mat(w2o)),
            ],
        );
    }

    /// Rewrites `PATCHED` fields by name in every buffer that has them.
    pub fn set_fields(&mut self, dx: &Dx, vals: &[(&str, Vec<[f32; 4]>)]) {
        for cb in &mut self.patch_cbs {
            let mut changed = false;
            for f in &cb.fields {
                if let Some((_, v)) = vals.iter().find(|(n, _)| *n == f.name) {
                    values::put(&mut cb.bytes, f, v);
                    changed = true;
                }
            }
            if changed {
                pipeline::update(dx, &cb.buffer, &cb.bytes);
            }
        }
    }
}

pub struct Ctx<'r, 'a> {
    pub dx: &'r Dx,
    pub res: &'a Resolver<'a>,
    pub globals: &'r SceneGlobals,
    pub textures: &'r mut TexCache,
    pub shaders: &'r mut Shaders<'a>,
}

/// The material at `(cab section, path id)` at its `kind` pass, or why it has none.
pub fn load(c: &mut Ctx<'_, '_>, id: SectionId, path_id: i64, kind: PassKind) -> Res<GMaterial> {
    load_without(c, id, path_id, kind, &[])
}

/// [`load`] with the material's keywords in `drop` switched off.
pub fn load_without(
    c: &mut Ctx<'_, '_>,
    id: SectionId,
    path_id: i64,
    kind: PassKind,
    drop: &[&str],
) -> Res<GMaterial> {
    let m = assets::material(c.res, id, path_id)?;
    let sh_at = c
        .res
        .resolve(m.at, m.material.shader)?
        .ok_or("material's shader not found")?;
    let key = (sh_at.section, sh_at.object.path_id);
    let (sh, blob) = match c.shaders.0.get(&key) {
        Some(s) => s.clone(),
        None => {
            let s = Rc::new(assets::material_shader(c.res, &m)?);
            let blob = Rc::new(Blob::d3d11(&s.full)?);
            c.shaders.0.insert(key, (s.clone(), blob.clone()));
            (s, blob)
        }
    };
    let queue = match m.material.custom_render_queue {
        q if q >= 0 => q,
        _ => sh.meta.queue(),
    };
    let mut enabled: Vec<&str> = m
        .material
        .valid_keywords
        .iter()
        .map(|k| k.as_ref())
        .filter(|k| !drop.contains(k))
        .collect();
    let pass = match kind {
        PassKind::GBuffer => {
            if queue >= TRANSPARENT_QUEUE {
                return Err(format!("{}: transparent (queue {queue})", sh.meta.name).into());
            }
            program::find_pass(&sh.meta, "DEFERRED")
                .or_else(|| program::find_pass(&sh.meta, "RustGBuffer"))
                .ok_or_else(|| format!("{}: no G-buffer pass (forward only)", sh.meta.name))?
        }
        PassKind::Caster => {
            enabled.push("SHADOWS_DEPTH");
            program::find_pass(&sh.meta, "ShadowCaster")
                .ok_or_else(|| format!("{}: no ShadowCaster pass", sh.meta.name))?
        }
    };
    let pp = program::load_from(c.dx, &sh.full, &blob, pass, &enabled)?;
    // C#-set terrain globals (`terrain::setup`, from the dump's map): without them Terrain Blend
    // rocks render black, so the draw is left out.
    let l = &pp.ps_layout;
    let terrain = l
        .textures
        .iter()
        .map(|t| t.name.as_str())
        .chain(l.cbuffers.iter().flat_map(|cb| cb.fields.iter().map(|f| f.name.as_str())))
        .any(|n| n.starts_with("Terrain_") || n.starts_with("Splat"));
    if terrain && c.globals.get("Terrain_Size").is_none() {
        return Err(format!("{}: needs terrain globals", sh.meta.name).into());
    }
    let float = |n: &str| m.material.float(n);
    let cull = match sh.meta.sub_shaders[pass.0].passes[pass.1]
        .state
        .cull
        .resolve(float)
    {
        x if x == cull::OFF => Cull::Off,
        x if x == cull::FRONT => Cull::Front,
        _ => Cull::Back,
    };

    // Textures first: `_TexelSize` fields need their sizes.
    let mut views: HashMap<String, (View, Option<rsf_assets::typed::TextureSettings>)> =
        HashMap::new();
    let mut sizes: HashMap<String, (u32, u32)> = HashMap::new();
    for t in pp.vs_layout.textures.iter().chain(&pp.ps_layout.textures) {
        let loaded = match m.material.texture(&t.name) {
            Some(env) => c.textures.material(c.dx, c.res, m.at, env),
            None => c.textures.globals.get(&t.name).cloned(),
        };
        if let Some(l) = loaded {
            sizes.insert(t.name.clone(), l.size);
            views.insert(t.name.clone(), (l.view, l.settings));
        }
    }
    let size_of = |n: &str| sizes.get(n).copied();
    let globals = |n: &str| c.globals.get(n);
    let fill = |cb: &CBuffer| values::fill_scene(cb, &m.material, &sh.meta, &size_of, &globals).0;
    let default_name = |t: &rsf_assets::shader::params::TextureSlot| match sh.meta.prop(&t.name) {
        Some(p) => p.default_texture.clone(),
        None if t.dim == 4 => "black".into(),
        None => "white".into(),
    };
    let stage = |layout: &Layout| {
        bind::stage(
            c.dx,
            layout,
            &fill,
            &|t| views.get(&t.name).cloned(),
            &default_name,
        )
    };
    let bind = Bindings {
        vs: stage(&pp.vs_layout)?,
        ps: stage(&pp.ps_layout)?,
    };
    let mut patch_cbs = Vec::new();
    for (layout, st) in [(&pp.vs_layout, &bind.vs), (&pp.ps_layout, &bind.ps)] {
        for cb in layout.cbuffers.iter().filter(|c| c.slot >= 0) {
            let fields: Vec<Field> = cb
                .fields
                .iter()
                .filter(|f| PATCHED.contains(&f.name.as_str()))
                .cloned()
                .collect();
            if fields.is_empty() {
                continue;
            }
            if let Some((_, buffer)) = st.cb.iter().find(|(s, _)| *s == cb.slot as u32) {
                let mut bytes = fill(cb);
                // UpdateSubresource covers the whole buffer, created at a 16-byte multiple.
                bytes.resize(bytes.len().next_multiple_of(16), 0);
                patch_cbs.push(PatchCb {
                    buffer: buffer.clone(),
                    bytes,
                    fields,
                });
            }
        }
    }
    Ok(GMaterial {
        shader: sh.meta.name.clone(),
        name: m.material.name.to_string(),
        pass: pp,
        bind,
        cull,
        patch_cbs,
    })
}
