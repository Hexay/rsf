//! `--dump-passes`: with each fidelity frame, our equivalents of the vanilla pass targets that
//! `fidelity passes` compares (docs/client/FIDELITY.md § Per-pass diff), as float EXR in
//! `<shot-dir>/passes/<scene>/`: `hdr_prepost.exr` (the HDR scene colour before our post chain =
//! vanilla's colour attachment before Post FX), `depth.exr` (device depth, reversed-Z, in RGB),
//! plus `inputs.json` (the lighting/sky inputs we fed that frame, under vanilla's global names)
//! and `drawlist.json` (camera and draws with their install sources, `drawlist`).
//! The final frame is the scene PNG itself. On the RRP path (`crate::rrp`) also
//! `gbuffer0..3.exr` (vanilla's G-buffer encoding), `light_accum.exr` and `class.exr`.

mod drawlist;
mod gbuffer_copy;
mod inputs;
mod render;

use bevy::camera::{Camera3d, CameraMainTextureUsages};
use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::render::render_resource::TextureUsages;
use crossbeam_channel::{Receiver, Sender};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

pub use drawlist::SceneDraws;
pub use inputs::{FrameInputs, write_inputs};

/// A target the render world reads back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Target {
    HdrPrePost,
    Depth,
    /// RRP path: the HDR target right after our deferred lighting (vanilla's RT3 after
    /// "Deferred Lighting").
    LightAccum,
    /// RRP path: vanilla's RT0..RT3 in their formats' readback values (`crate::rrp::gbuffer`).
    GBuffer(u8),
    /// RRP path: each G-buffer pixel's class id in R (`fidelity::attrib::classes` `ID_*`; 0 = no write).
    Class,
}

impl Target {
    pub const GBUFFER: [Target; 4] = [
        Target::GBuffer(0),
        Target::GBuffer(1),
        Target::GBuffer(2),
        Target::GBuffer(3),
    ];

    pub fn file(self) -> &'static str {
        match self {
            Target::HdrPrePost => "hdr_prepost.exr",
            Target::Depth => "depth.exr",
            Target::LightAccum => "light_accum.exr",
            Target::Class => "class.exr",
            Target::GBuffer(0) => "gbuffer0.exr",
            Target::GBuffer(1) => "gbuffer1.exr",
            Target::GBuffer(2) => "gbuffer2.exr",
            Target::GBuffer(_) => "gbuffer3.exr",
        }
    }
}

/// One target's pixels as RGBA f32, tagged with its request.
pub struct Readback {
    pub seq: u64,
    pub total: usize,
    pub target: Target,
    pub width: u32,
    pub height: u32,
    pub px: Vec<[f32; 4]>,
}

/// Shared by both worlds: the newest requested dump, and the readbacks coming back.
#[derive(Resource, Clone)]
pub struct PassDump {
    requested: Arc<AtomicU64>,
    done: Arc<AtomicU64>,
    dirs: Arc<Mutex<BTreeMap<u64, PathBuf>>>,
    tx: Sender<Readback>,
    rx: Receiver<Readback>,
}

impl PassDump {
    fn new() -> Self {
        let (tx, rx) = crossbeam_channel::unbounded();
        Self {
            requested: Arc::default(),
            done: Arc::default(),
            dirs: Arc::default(),
            tx,
            rx,
        }
    }

    /// Asks for the current frame's targets in `dir`.
    pub fn request(&self, dir: PathBuf) {
        let seq = self.requested.load(Ordering::SeqCst) + 1;
        if let Ok(mut d) = self.dirs.lock() {
            d.insert(seq, dir);
        }
        self.requested.store(seq, Ordering::SeqCst);
    }

    /// True while a requested dump is not yet on disk.
    pub fn busy(&self) -> bool {
        self.done.load(Ordering::SeqCst) < self.requested.load(Ordering::SeqCst)
    }
}

pub struct PassDumpPlugin;

impl Plugin for PassDumpPlugin {
    fn build(&self, app: &mut App) {
        let dump = PassDump::new();
        app.insert_resource(dump.clone())
            .add_systems(Update, (allow_target_copies, write_readbacks));
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render::add_render_systems(render_app, dump);
        }
    }
}

/// Our main colour and depth textures must allow copies out.
fn allow_target_copies(
    mut commands: Commands,
    mut cams: Query<(Entity, &mut Camera3d, Option<&CameraMainTextureUsages>), Added<Camera3d>>,
) {
    for (e, mut cam, usages) in &mut cams {
        let depth: TextureUsages = cam.depth_texture_usages.into();
        cam.depth_texture_usages = (depth | TextureUsages::COPY_SRC).into();
        let main = usages.copied().unwrap_or_default().0 | TextureUsages::COPY_SRC;
        commands.entity(e).insert(CameraMainTextureUsages(main));
    }
}

/// Writes each request's EXRs once all its targets are back.
fn write_readbacks(dump: Res<PassDump>, mut got: Local<BTreeMap<u64, Vec<Readback>>>) {
    for r in dump.rx.try_iter() {
        got.entry(r.seq).or_default().push(r);
    }
    let complete: Vec<u64> = got
        .iter()
        .filter(|(_, v)| v.first().is_some_and(|r| v.len() >= r.total))
        .map(|(s, _)| *s)
        .collect();
    for seq in complete {
        let Some(rbs) = got.remove(&seq) else {
            continue;
        };
        let dir = dump.dirs.lock().ok().and_then(|mut d| d.remove(&seq));
        let Some(dir) = dir else { continue };
        for r in &rbs {
            let path = dir.join(r.target.file());
            match fidelity::exr::write_rgba(&path, r.width, r.height, &r.px) {
                Ok(()) => println!("fidelity: {}", path.display()),
                Err(e) => warn!("fidelity: {}: {e}", path.display()),
            }
        }
        dump.done.fetch_max(seq, Ordering::SeqCst);
    }
}
