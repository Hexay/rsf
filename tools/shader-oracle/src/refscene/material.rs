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

/// A constant buffer holding per-object matrices: its filled bytes and where they go.
struct ObjectCb {
    buffer: ID3D11Buffer,
    bytes: Vec<u8>,
    o2w: Option<Field>,
    w2o: Option<Field>,
}

pub struct GMaterial {
    pub shader: String,
    pub name: String,
    pub pass: PassProgram,
    pub bind: Bindings,
    pub cull: Cull,
    object_cbs: Vec<ObjectCb>,
}

/// Decoded shaders and their decompressed D3D11 programs by object, shared by every material that
/// uses them.
#[derive(Default)]
pub struct Shaders<'a>(HashMap<(SectionId, i64), (Rc<FullShader<'a>>, Rc<Blob>)>);

fn object_field(cb: &CBuffer, name: &str) -> Option<Field> {
    cb.fields.iter().find(|f| f.name == name).cloned()
}

impl GMaterial {
    /// Writes this draw's object-to-world (and its inverse) into the material's buffers.
    pub fn set_object(&mut self, dx: &Dx, o2w: &M4) {
        let w2o = affine_inverse(o2w);
        for cb in &mut self.object_cbs {
            if let Some(f) = &cb.o2w {
                values::put(&mut cb.bytes, f, &values::mat(*o2w));
            }
            if let Some(f) = &cb.w2o {
                values::put(&mut cb.bytes, f, &values::mat(w2o));
            }
            pipeline::update(dx, &cb.buffer, &cb.bytes);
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

/// The material at `(cab section, path id)`, or why it has no G-buffer draw.
pub fn load(c: &mut Ctx<'_, '_>, id: SectionId, path_id: i64) -> Res<GMaterial> {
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
    if queue >= TRANSPARENT_QUEUE {
        return Err(format!("{}: transparent (queue {queue})", sh.meta.name).into());
    }
    let pass = program::find_pass(&sh.meta, "DEFERRED")
        .or_else(|| program::find_pass(&sh.meta, "RustGBuffer"))
        .ok_or_else(|| format!("{}: no G-buffer pass (forward only)", sh.meta.name))?;
    let enabled: Vec<&str> = m
        .material
        .valid_keywords
        .iter()
        .map(|k| k.as_ref())
        .collect();
    let pp = program::load_from(c.dx, &sh.full, &blob, pass, &enabled)?;
    // C#-set terrain globals (Terrain Blend rocks): unset here they render black, so the draw
    // is left out like terrain itself (README § Reference scenes).
    let l = &pp.ps_layout;
    let terrain = l
        .textures
        .iter()
        .map(|t| t.name.as_str())
        .chain(l.cbuffers.iter().flat_map(|cb| cb.fields.iter().map(|f| f.name.as_str())))
        .any(|n| n.starts_with("Terrain_") || n.starts_with("Splat"));
    if terrain {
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
    let mut object_cbs = Vec::new();
    for (layout, st) in [(&pp.vs_layout, &bind.vs), (&pp.ps_layout, &bind.ps)] {
        for cb in layout.cbuffers.iter().filter(|c| c.slot >= 0) {
            let (o2w, w2o) = (
                object_field(cb, "unity_ObjectToWorld"),
                object_field(cb, "unity_WorldToObject"),
            );
            if o2w.is_none() && w2o.is_none() {
                continue;
            }
            if let Some((_, buffer)) = st.cb.iter().find(|(s, _)| *s == cb.slot as u32) {
                let mut bytes = fill(cb);
                // UpdateSubresource covers the whole buffer, created at a 16-byte multiple.
                bytes.resize(bytes.len().next_multiple_of(16), 0);
                object_cbs.push(ObjectCb {
                    buffer: buffer.clone(),
                    bytes,
                    o2w,
                    w2o,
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
        object_cbs,
    })
}
