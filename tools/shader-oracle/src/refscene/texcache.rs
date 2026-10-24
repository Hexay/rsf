//! Material textures uploaded once per scene (whole mip chains, the texture's own sampler
//! settings), and the scene-wide textures a pass binds by global name.

use super::bind::View;
use crate::assets::Res;
use crate::d3d::device::Dx;
use crate::d3d::resources::texture_view;
use crate::scene::Image;
use crate::textures;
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
        let loaded = textures::load_chain(res, from, env).and_then(|img| upload(dx, &img));
        let loaded = match loaded {
            Ok(l) => Some(l),
            Err(e) => {
                self.failures
                    .push(format!("{}:{}: {e}", res.name(at.section), key.1));
                None
            }
        };
        self.by_object.insert(key, loaded.clone());
        loaded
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
