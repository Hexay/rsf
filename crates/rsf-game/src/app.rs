//! The Bevy app: window, fly camera, the loader link, prefab spawning and LODs, texture
//! streaming, optional entity stream and screenshot-and-exit.

use crate::assets::AssetDb;
use crate::autopilot::{Autopilot, AutopilotPlugin};
use crate::hud::{spawn_hud, update_hud};
use crate::load::receive::{LoadStats, PrefabDefs, receive_loaded_assets};
use crate::load::state::Providers;
use crate::load::{LoaderConfig, spawn_loader_thread};
use crate::lod::{LodSettings, select_lods};
use crate::material::gpu::{RustMaterial, insert_rust_surface_shaders};
use crate::net::{EntityStreamPlugin, Source};
use crate::perf::{LoadGate, Perf, track_frames};
use crate::physics::Physics;
use crate::player::{PlayerPlugin, track};
use crate::screenshot::{ScreenshotPlan, capture_screenshot_then_exit};
use crate::spawn::{PendingPrefab, RootPose, SpawnOptions, Tints, spawn_pending_prefabs};
use crate::stream::{Residency, StreamSettings, update_texture_residency};
use crate::texture::white_image;
use crate::view::{View, frame_camera_on_prefab, spawn_camera_and_lights};
use crate::world::WorldPlugin;
use bevy::camera_controller::free_camera::FreeCameraPlugin;
use bevy::prelude::*;
use bevy::render::RenderPlugin;
use bevy::render::renderer::RenderDevice;
use bevy::render::settings::{WgpuFeatures, WgpuSettings};
use bevy::shader::Shader;
use bevy::window::{PresentMode, WindowResolution};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Instant;

pub struct Options {
    pub title: String,
    pub start: Instant,
    pub db: AssetDb,
    /// Prefab to spawn at the origin (the viewer); None with a network source.
    pub prefab: Option<String>,
    pub everything: bool,
    pub view: View,
    pub spawn: SpawnOptions,
    pub lod: LodSettings,
    pub stream: StreamSettings,
    pub net: Option<Source>,
    pub world: Option<WorldPlugin>,
    /// Collision world for the local player (live joins).
    pub physics: Option<Physics>,
    pub track_log: Option<PathBuf>,
    pub autopilot: Option<Autopilot>,
    pub screenshot: Option<ScreenshotPlan>,
}

/// Rust's textures are BC-compressed and uploaded as-is.
const REQUIRED_FEATURES: WgpuFeatures = WgpuFeatures::TEXTURE_COMPRESSION_BC;

pub fn run(opts: Options) -> AppExit {
    let wgpu = WgpuSettings {
        features: WgpuSettings::default().features | REQUIRED_FEATURES,
        ..default()
    };
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: opts.title,
                    resolution: WindowResolution::new(1280, 720),
                    // Frame times measure the work, not the display's refresh.
                    present_mode: PresentMode::AutoNoVsync,
                    ..default()
                }),
                ..default()
            })
            .set(RenderPlugin {
                render_creation: wgpu.into(),
                ..default()
            }),
    )
    .add_plugins(FreeCameraPlugin)
    .add_plugins(MaterialPlugin::<RustMaterial>::default());
    insert_rust_surface_shaders(&mut app.world_mut().resource_mut::<Assets<Shader>>());

    let world = app.world_mut();
    let providers = Providers {
        meshes: world.resource::<Assets<Mesh>>().get_handle_provider(),
        images: world.resource::<Assets<Image>>().get_handle_provider(),
        materials: world
            .resource::<Assets<RustMaterial>>()
            .get_handle_provider(),
    };
    let white = world.resource_mut::<Assets<Image>>().add(white_image());
    let start_dim = if opts.stream.enabled {
        opts.stream.start_dim
    } else {
        u32::MAX
    };
    let cfg = LoaderConfig {
        providers,
        white,
        start_dim,
        everything: opts.everything,
    };
    let link = match spawn_loader_thread(opts.db, cfg) {
        Ok(l) => l,
        Err(e) => {
            error!("loader thread: {e}");
            return AppExit::error();
        }
    };
    let mut view = opts.view;
    view.frame = opts.prefab.clone();
    app.insert_resource(ClearColor(Color::srgb(0.42, 0.52, 0.62)))
        .insert_resource(link)
        .insert_resource(opts.db)
        .insert_resource(view)
        .insert_resource(opts.spawn)
        .insert_resource(opts.lod)
        .insert_resource(Residency::new(opts.stream))
        .insert_resource(Perf::new(opts.start))
        .init_resource::<PrefabDefs>()
        .init_resource::<LoadStats>()
        .init_resource::<Tints>()
        .init_resource::<LoadGate>()
        .add_systems(
            Startup,
            (require_gpu_features, spawn_camera_and_lights).chain(),
        )
        .add_systems(
            Update,
            (
                receive_loaded_assets,
                spawn_pending_prefabs,
                frame_camera_on_prefab,
                select_lods,
                update_texture_residency,
                track_frames,
            )
                .chain(),
        );
    if let Some(path) = opts.prefab {
        app.world_mut().spawn((
            Transform::IDENTITY,
            Visibility::default(),
            PendingPrefab {
                path,
                chain: Vec::new(),
                root: RootPose::Keep,
            },
        ));
    }
    let has_world = opts.world.is_some();
    if let Some(world) = opts.world {
        app.add_plugins(world);
    }
    if let Some(source) = opts.net {
        let live = matches!(source, Source::Live(..));
        app.add_plugins(EntityStreamPlugin::new(source, !has_world));
        if live {
            add_local_player(&mut app, opts.physics, opts.track_log, opts.autopilot);
        }
    }
    if let Some(plan) = opts.screenshot {
        app.insert_resource(plan)
            .add_systems(Update, capture_screenshot_then_exit.after(track_frames));
    }
    app.run()
}

/// A live join's local player: collision world, prediction + camera, HUD, optional autopilot.
fn add_local_player(
    app: &mut App,
    physics: Option<Physics>,
    track_log: Option<PathBuf>,
    autopilot: Option<Autopilot>,
) {
    if let Some(p) = physics {
        app.insert_resource(p);
    }
    app.add_plugins(PlayerPlugin { track_log })
        .add_systems(Startup, spawn_hud)
        .add_systems(Update, update_hud.after(track::record_tracking));
    if let Some(ap) = autopilot {
        app.add_plugins(AutopilotPlugin(Mutex::new(Some(ap))));
    }
}

/// Panics when the device came up without BC support (wgpu normally refuses such a device first).
fn require_gpu_features(device: Res<RenderDevice>) {
    let missing = REQUIRED_FEATURES - device.features();
    assert!(
        missing.is_empty(),
        "GPU lacks {missing:?}; Rust's BC textures can't be uploaded"
    );
}
