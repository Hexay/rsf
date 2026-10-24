//! Material textures uploaded once per scene (whole mip chains, the texture's own sampler
//! settings), and the scene-wide textures a pass binds by global name.

use super::bind::View;
use crate::assets::Res;
use crate::d3d::device::Dx;
use crate::d3d::resources::texture_view;
use crate::scene::Image;
use crate::textures;
use rayon::prelude::*;
use rsf_assets::typed::{TexEnv, TextureSettings};
use rsf_assets::{Resolver, SectionId};
use std::collections::HashMap;

#[derive(Clone)]
pub struct Loaded {
    pub view: View,
    pub settings: Option<TextureSettings>,
    pub size: (u32, u32),
}

#[derive(Default)]
pub struct TexCache {
    by_object: HashMap<(SectionId, i64), Option<Loaded>>,
    /// Global textures by shader name (`global_SkyReflection`, `unity_SpecCube0`, ...).
    pub globals: HashMap<String, Loaded>,
    pub failures: Vec<String>,
}

impl TexCache {
    pub fn material(
        &mut self,
        dx: &Dx,
        res: &Resolver<'_>,
        from: SectionId,
        env: &TexEnv,
    ) -> Option<Loaded> {
        let at = res.resolve(from, env.texture).ok()??;
        let key = (at.section, at.object.path_id);
        if let Some(l) = self.by_object.get(&key) {
            return l.clone();
        }
        let loaded = textures::load_chain(res, from, env)
            .and_then(|img| upload(dx, &img))
            .map_err(|e| e.to_string());
        self.keep(res, key, loaded)
    }

    fn keep(
        &mut self,
        res: &Resolver<'_>,
        key: (SectionId, i64),
        loaded: Result<Loaded, String>,
    ) -> Option<Loaded> {
        let loaded = match loaded {
            Ok(l) => Some(l),
            Err(e) => {
                self.failures
                    .push(format!("{}:{}: {e}", res.name(key.0), key.1));
                None
            }
        };
        self.by_object.insert(key, loaded.clone());
        loaded
    }

    /// Decodes `(material section, slot)` textures in parallel and uploads them, so later
    /// [`Self::material`] calls hit the cache. Batched: only a batch of decoded chains is held at
    /// once.
    pub fn prefetch(&mut self, dx: &Dx, res: &Resolver<'_>, wanted: &[(SectionId, TexEnv)]) {
        const BATCH: usize = 64;
        let mut todo: Vec<((SectionId, i64), SectionId, TexEnv)> = Vec::new();
        for &(from, env) in wanted {
            let Ok(Some(at)) = res.resolve(from, env.texture) else {
                continue;
            };
            let key = (at.section, at.object.path_id);
            if !self.by_object.contains_key(&key) && !todo.iter().any(|t| t.0 == key) {
                todo.push((key, from, env));
            }
        }
        for batch in todo.chunks(BATCH) {
            let decoded: Vec<Result<Image, String>> = batch
                .par_iter()
                .map(|(_, from, env)| textures::load_chain(res, *from, env).map_err(|e| e.to_string()))
                .collect();
            for ((key, _, _), img) in batch.iter().zip(decoded) {
                let loaded = img.and_then(|i| upload(dx, &i).map_err(|e| e.to_string()));
                self.keep(res, *key, loaded);
            }
        }
    }

    pub fn set_global(&mut self, dx: &Dx, name: &str, img: &Image) -> Res<()> {
        self.globals.insert(name.to_string(), upload(dx, img)?);
        Ok(())
    }
}

pub fn upload(dx: &Dx, img: &Image) -> Res<Loaded> {
    Ok(Loaded {
        view: texture_view(&dx.device, img)?,
        settings: img.settings,
        size: (img.width, img.height),
    })
}
