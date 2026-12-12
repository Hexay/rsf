//! Tier-2 post effects (bloom, FXAA, sharpen, vignette) drawn with vanilla's own shaders,
//! translated at load by `rsf_shader_xlate`: no shader of these effects is ported by hand.
//! Off unless `--effects` names one; with all off the plugin is not added. docs/client/POST.md.
//!
//! No Bevy shader assets or handles here (pipelines are built on the wgpu device), so this
//! module takes no shader-handle UUID range.

pub mod chain;
mod load;
mod render;
mod settings;

use crate::assets::AssetDb;
use crate::lighting::post::RustPost;
use crate::sky::SkyAssets;
use bevy::prelude::*;
use bevy::render::extract_resource::ExtractResourcePlugin;
use bevy::render::settings::WgpuSettings;
use chain::{Chain, Fxaa};
use render::{Passes, PostChain};
use rsf_shader_xlate::gpu::{SamplerSpec, wgpu};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex};

/// Which effects run, named as the client's convars (`effects.bloom`, `effects.sharpen`,
/// `effects.vignet`, `effects.aa`).
#[derive(Resource, Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Effects {
    pub bloom: bool,
    pub sharpen: bool,
    pub vignette: bool,
    pub aa: bool,
}

impl Effects {
    /// `--effects bloom,sharpen,vignet,aa` (any subset; `all`).
    pub fn parse(list: &str) -> Result<Self, String> {
        let mut out = Self::default();
        for name in list.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            match name {
                "bloom" => out.bloom = true,
                "sharpen" => out.sharpen = true,
                "vignet" => out.vignette = true,
                "aa" => out.aa = true,
                "all" => out = Self { bloom: true, sharpen: true, vignette: true, aa: true },
                other => return Err(format!("--effects: unknown effect {other} (bloom, sharpen, vignet, aa, all)")),
            }
        }
        Ok(out)
    }

    pub fn any(self) -> bool {
        self.bloom || self.sharpen || self.vignette || self.aa
    }
}

pub struct PostXlatePlugin(pub Effects);

impl Plugin for PostXlatePlugin {
    fn build(&self, app: &mut App) {
        if !self.0.any() {
            return;
        }
        // What Bevy hands wgpu unless overridden: FXC when no dxcompiler.dll is beside the game.
        let fxc = matches!(WgpuSettings::default().dx12_shader_compiler, wgpu::Dx12Compiler::Fxc);
        app.insert_resource(self.0)
            .init_resource::<PostChain>()
            .add_plugins((ExtractResourcePlugin::<Passes>::default(), ExtractResourcePlugin::<PostChain>::default()))
            .add_systems(PostUpdate, (start_load, finish_load, update_chain).chain());
        render::add_render_systems(app, fxc);
    }
}

/// The chain without the per-frame grading, and the load in flight.
#[derive(Resource)]
struct Base {
    chain: Chain,
    pending: Option<Mutex<Receiver<Result<load::Loaded, String>>>>,
}

fn start_load(
    mut commands: Commands,
    effects: Res<Effects>,
    sky: Option<Res<SkyAssets>>,
    db: Option<Res<AssetDb>>,
    base: Option<Res<Base>>,
) {
    let (Some(sky), Some(db), None) = (sky, db, base) else {
        return;
    };
    let volumes = &sky.0.volumes;
    let sharpen_vignette = settings::sharpen_vignette(sky.0.sharpen_vignette.as_ref(), effects.sharpen, effects.vignette);
    if (effects.sharpen || effects.vignette) && sharpen_vignette.is_none() {
        warn!("post_xlate: the scene has no SharpenAndVignette volume; sharpen and vignette stay off");
    }
    let chain = Chain {
        bloom: effects.bloom.then(|| settings::bloom(volumes, None)),
        fxaa: effects.aa.then(Fxaa::default),
        sharpen_vignette,
        grading: Vec::new(),
    };
    info!("post_xlate: {:?} {:?} {:?}", chain.bloom, chain.fxaa, chain.sharpen_vignette);
    let dirt = effects.bloom.then(|| settings::bloom_dirt(volumes)).flatten();
    let (tx, rx) = channel();
    let (res, job) = (db.res, chain.clone());
    let spawned = std::thread::Builder::new().name("post-xlate".into()).spawn(move || {
        let _ = tx.send(load::load(res, &job, dirt));
    });
    if let Err(e) = &spawned {
        error!("post_xlate: effects off: {e}");
    }
    commands.insert_resource(Base {
        chain,
        pending: spawned.is_ok().then(|| Mutex::new(rx)),
    });
}

fn finish_load(mut commands: Commands, base: Option<ResMut<Base>>, mut images: ResMut<Assets<Image>>) {
    let Some(mut base) = base else { return };
    let got = match base.pending.as_ref().map(|rx| rx.lock().map(|rx| rx.try_recv())) {
        Some(Ok(Err(TryRecvError::Empty))) | None => return,
        Some(Ok(Ok(loaded))) => loaded,
        Some(Ok(Err(TryRecvError::Disconnected)) | Err(_)) => Err("the loader thread died".into()),
    };
    base.pending = None;
    match got {
        Ok(loaded) => {
            let dirt = loaded.dirt.map(|t| {
                let s = &t.settings;
                let spec = SamplerSpec::unity(s.filter_mode, [s.wrap_u, s.wrap_v, s.wrap_w]);
                if let Some(b) = &mut base.chain.bloom {
                    b.dirt_size = Some((t.width, t.height));
                }
                info!("post_xlate: bloom dirt {} {}x{} {:?}", t.name, t.width, t.height, t.format);
                (images.add(crate::texture::to_image(t)), spec)
            });
            info!("post_xlate: {} pass variants translated", loaded.passes.len());
            commands.insert_resource(Passes {
                passes: Arc::new(loaded.passes),
                dirt,
            });
        }
        Err(e) => error!("post_xlate: effects off: {e}"),
    }
}

fn update_chain(
    base: Option<Res<Base>>,
    ready: Option<Res<Passes>>,
    cams: Query<&RustPost, With<Camera3d>>,
    mut out: ResMut<PostChain>,
) {
    let (Some(base), Some(_), Some(p)) = (base, ready, cams.iter().next()) else {
        return;
    };
    let rows = [
        p.exposure, p.wb_lms, p.lift, p.inv_gamma, p.gain, p.curve, p.toe_a, p.toe_b, p.mid_a, p.mid_b,
        p.shoulder_a, p.shoulder_b,
    ]
    .map(|v| v.to_array());
    let mut chain = base.chain.clone();
    chain.grading = chain::grading(&rows);
    out.0 = Some((chain, p.exposure.x));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effects_parse_as_the_convar_names() {
        assert_eq!(Effects::parse(""), Ok(Effects::default()));
        assert!(!Effects::default().any());
        let e = Effects::parse("bloom, vignet");
        assert_eq!(e, Ok(Effects { bloom: true, vignette: true, ..Effects::default() }));
        assert_eq!(Effects::parse("all").map(Effects::any), Ok(true));
        assert!(Effects::parse("vignette").is_err());
    }
}
