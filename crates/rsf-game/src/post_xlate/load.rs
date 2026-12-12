//! Off-thread load: every pass variant the enabled effects can draw, translated from the
//! install's shaders (`rsf_shader_xlate`, cached per user), and the bloom dirt texture.

use super::chain::{self, Chain, PassRef, Step};
use rsf_assets::Resolver;
use rsf_assets::shader::program::Blob;
use rsf_assets::sky::post::TextureAt;
use rsf_assets::upload::GpuTexture;
use rsf_shader_xlate::{Pass, Translator, find};
use std::collections::HashMap;

/// What selects a compiled variant: [`Step::key`].
pub type Key = (usize, PassRef, Vec<&'static str>);

pub struct Loaded {
    pub passes: HashMap<Key, Pass>,
    pub dirt: Option<GpuTexture>,
}

/// The variants `steps` use, translated.
fn passes(res: &Resolver<'_>, steps: &[Step]) -> Result<HashMap<Key, Pass>, String> {
    let io = |e: std::io::Error| e.to_string();
    let files = find::loose_files().map_err(io)?;
    let shaders = find::loose_named(res, &files, &chain::SHADERS).map_err(io)?;
    let mut blobs: HashMap<usize, Blob> = HashMap::new();
    let translator = Translator::default();
    let mut out = HashMap::new();
    for step in steps {
        if out.contains_key(&step.key()) {
            continue;
        }
        let sh = &shaders[step.shader];
        let at = match step.pass {
            PassRef::Name(n) => find::find_pass(&sh.meta, n),
            PassRef::Index(i) => find::pass_index(&sh.meta, i),
        }
        .ok_or_else(|| format!("{}: no pass {:?}", sh.meta.name, step.pass))?;
        let blob = match blobs.entry(step.shader) {
            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::hash_map::Entry::Vacant(e) => e.insert(Blob::d3d11(&sh.full).map_err(io)?),
        };
        let found = find::pass_blobs_from(&sh.full, blob, at, &step.keywords).map_err(io)?;
        let pass = translator.pass(&found).map_err(|e| format!("{} ({}): {e}", sh.meta.name, step.label))?;
        out.insert(step.key(), pass);
    }
    Ok(out)
}

/// Everything `chain` needs; the screen size only sets how many times a variant repeats.
pub fn load(res: &Resolver<'_>, chain: &Chain, dirt: Option<TextureAt>) -> Result<Loaded, String> {
    let dirt = match dirt.map(|at| rsf_assets::sky::post::load_texture(res, at)) {
        Some(Ok(t)) => Some(t),
        Some(Err(e)) => return Err(format!("bloom dirt texture: {e}")),
        None => None,
    };
    Ok(Loaded {
        passes: passes(res, &chain.steps((1920, 1080)))?,
        dirt,
    })
}
