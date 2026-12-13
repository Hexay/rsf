//! The Bevy app: window, fly camera, the loader link, prefab spawning and LODs, texture
//! streaming, optional entity stream and screenshot-and-exit.

use crate::assets::AssetDb;
use crate::autopilot::{Autopilot, AutopilotPlugin};
use crate::fidelity_mode::{Fidelity, FidelityPlugin};
use crate::hud::{spawn_hud, update_hud};
use crate::load::receive::{LoadStats, PrefabDefs, receive_loaded_assets};
use crate::load::state::Providers;
use crate::load::{LoaderConfig, spawn_loader_thread};
use crate::lod::{LodSettings, select_lods};
use crate::material::gpu::{RustMaterial, insert_rust_surface_shaders};
use crate::net::{EntityStreamPlugin, Source};
use crate::perf::{LoadGate, Perf, track_frames};
use crate::physics::Physics;
use crate::play::PlayPlugin;
use crate::player::{PlayerPlugin, track};
use crate::screenshot::{ScreenshotPlan, capture_screenshot_then_exit};
use crate::spawn::{PendingPrefab, RootPose, SpawnOptions, Tints, spawn_pending_prefabs};
use crate::stream::{Residency, StreamSettings, update_texture_residency};
use crate::terrain::binding::TerrainBinding;
use crate::texture::white_image;
use crate::view::{View, frame_camera_on_prefab, spawn_camera_and_lights};
use crate::world::WorldPlugin;
use bevy::camera_controller::free_camera::FreeCameraPlugin;
use bevy::prelude::*;
use bevy::render::RenderPlugin;
use bevy::render::renderer::RenderDevice;
use bevy::render::settings::{WgpuFeatures, WgpuSettings};
use bevy::render::storage::ShaderBuffer;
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
    /// `--fidelity`: the scene run (window size, render settings, captures).
    pub fidelity: Option<Fidelity>,
    pub sky: crate::sky::SkyOptions,
    pub lighting: crate::rrp::RenderPath,
    pub effects: crate::post_xlate::Effects,
    pub materials: crate::mat_xlate::route::Force,
    pub sun_shadows: bool,
    pub terrain_gbuffer: bool,
    pub gpu_timings: bool,
    /// `--bench`: the benchmark scene run (`crate::bench_mode`).
    pub bench: Option<crate::bench_mode::Bench>,
    pub anim_script: Option<crate::anim::demo::Script>,
}

/// Rust's textures are BC-compressed and uploaded as-is.
const REQUIRED_FEATURES: WgpuFeatures = WgpuFeatures::TEXTURE_COMPRESSION_BC;

pub fn run(opts: Options) -> AppExit {
    let timing_features = if opts.gpu_timings {
        crate::gpu_timings::FEATURES
    } else {
        WgpuFeatures::empty()
    };
    let wgpu = WgpuSettings {
        features: WgpuSettings::default().features | REQUIRED_FEATURES | timing_features,
        ..default()
    };
    // Fidelity frames must be exactly the scene file's size, whatever the display scale.
    let resolution = match &opts.fidelity {
        Some(f) => WindowResolution::new(f.run.width, f.run.height).with_scale_factor_override(1.0),
        None => WindowResolution::new(1280, 720),
    };
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: opts.title,
                    resolution,
                    resizable: opts.fidelity.is_none(),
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
    if opts.gpu_timings {
        app.add_plugins(crate::gpu_timings::GpuTimingsPlugin);
    }
    insert_rust_surface_shaders(&mut app.world_mut().resource_mut::<Assets<Shader>>());
    crate::rrp::insert_rrp_shaders(&mut app.world_mut().resource_mut::<Assets<Shader>>());
    let deferred = opts.lighting == crate::rrp::RenderPath::Rrp;
    if deferred {
        app.add_plugins(crate::rrp::RrpPlugin {
            sun_shadows: opts.sun_shadows,
            terrain: opts.terrain_gbuffer,
        });
        app.add_plugins(crate::mat_xlate::MatXlatePlugin);
    }

    let world = app.world_mut();
    let providers = Providers {
        meshes: world.resource::<Assets<Mesh>>().get_handle_provider(),
        images: world.resource::<Assets<Image>>().get_handle_provider(),
        materials: world
            .resource::<Assets<RustMaterial>>()
            .get_handle_provider(),
    };
    let white = world.resource_mut::<Assets<Image>>().add(white_image());
    let terrain = world.resource_scope(|world, mut images: Mut<Assets<Image>>| {
        let mut buffers = world.resource_mut::<Assets<ShaderBuffer>>();
        TerrainBinding::with_placeholders(&mut images, &mut buffers)
    });
    world.insert_resource(terrain.clone());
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
        grey: opts.fidelity.as_ref().and_then(|f| f.perturb.grey.clone()),
        deferred,
        materials: opts.materials,
        terrain,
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
        .init_resource::<crate::material::MaterialInfos>()
        .init_resource::<crate::mat_xlate::Twins>()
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
    app.add_plugins((
        crate::sky::SkyPlugin(opts.sky),
        crate::lighting::LightingPlugin,
        crate::post_xlate::PostXlatePlugin(opts.effects),
        crate::biome_switch::BiomeSwitchPlugin,
        crate::anim::AnimPlugin,
    ));
    #[cfg(feature = "probe")]
    if deferred {
        app.add_plugins(crate::probe::ProbePlugin {
            every_frame: opts.fidelity.is_some(),
        });
    }
    let has_world = opts.world.is_some();
    if let Some(world) = opts.world {
        app.add_plugins(world);
    }
    let live = matches!(opts.net, Some(Source::Live(..)));
    let hud = opts.fidelity.is_none();
    if let Some(f) = opts.fidelity {
        app.add_plugins(FidelityPlugin::new(f, live));
    }
    if let Some(source) = opts.net {
        app.add_plugins(EntityStreamPlugin::new(source, !has_world));
        if live {
            add_local_player(&mut app, opts.physics, opts.track_log, opts.autopilot, hud);
        }
    }
    if let Some(bench) = opts.bench {
        app.add_plugins(crate::bench_mode::BenchPlugin::new(bench));
    }
    if let Some(script) = opts.anim_script {
        app.insert_resource(script).add_systems(
            Update,
            crate::anim::demo::run_script.before(crate::anim::AnimSet::Drive),
        );
    }
    if let Some(plan) = opts.screenshot {
        app.insert_resource(plan)
            .add_systems(Update, capture_screenshot_then_exit.after(track_frames));
    }
    app.run()
}

/// A live join's local player: collision world, prediction + camera, actions, HUD and play UI
/// (unless capturing fidelity frames), optional autopilot.
fn add_local_player(
    app: &mut App,
    physics: Option<Physics>,
    track_log: Option<PathBuf>,
    autopilot: Option<Autopilot>,
    hud: bool,
) {
    if let Some(p) = physics {
        app.insert_resource(p);
    }
    app.add_plugins((PlayerPlugin { track_log }, PlayPlugin { ui: hud }));
    if hud {
        app.add_systems(Startup, spawn_hud)
            .add_systems(Update, update_hud.after(track::record_tracking));
    }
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
