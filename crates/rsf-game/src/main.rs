//! rsf-game: the graphical client. A prefab viewer over the player's own client install and a
//! viewer for a server's entity stream (recorded or live); see README.md.

mod anim;
mod app;
mod assets;
mod autopilot;
mod bench_mode;
mod biome_switch;
mod cli;
mod convert;
mod fidelity_mode;
mod gpu_timings;
mod grass;
mod hud;
mod join;
mod lighting;
mod load;
mod lod;
mod mapfind;
mod mat_xlate;
mod material;
mod mesh;
mod net;
mod perf;
mod physics;
mod play;
mod player;
mod post_xlate;
mod prefab;
#[cfg(feature = "probe")]
mod probe;
mod rrp;
mod screenshot;
mod shader_reload;
mod sky;
mod spawn;
mod stream;
mod terrain;
mod texture;
mod umath;
mod view;
mod water;
mod world;

use assets::AssetDb;
use bevy::asset::Assets;
use bevy::image::Image;
use bevy::mesh::Mesh;
use load::state::{LoadState, Providers};
use material::gpu::RustMaterial;
use prefab::walk::{self, WalkOptions};
use rsf_assets::install;
use std::error::Error;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;
use terrain::binding::TerrainBinding;

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(e) => {
            eprintln!("rsf-game: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<ExitCode, Box<dyn Error>> {
    let start = Instant::now();
    let args = cli::parse(std::env::args().skip(1))?;
    let dir = args
        .bundles
        .clone()
        .or_else(install::client_bundles)
        .ok_or("no Rust client install found (Steam app 252490); pass --bundles <dir>")?;
    let db = AssetDb::open_leaked(&dir)?;
    for s in &db.catalog.skipped {
        eprintln!("skipped {s}");
    }
    eprintln!(
        "{} prefabs in {} ({:.1}s)",
        db.catalog.entries.len(),
        dir.display(),
        start.elapsed().as_secs_f64()
    );

    if args.material_report {
        material::report::print_material_report(db.res, 40);
        return Ok(ExitCode::SUCCESS);
    }
    if let Some(needle) = &args.list {
        for (path, at) in &db.catalog.entries {
            if path.contains(needle.as_str()) {
                println!("{path}\t{}", db.res.name(at.section));
            }
        }
        return Ok(ExitCode::SUCCESS);
    }
    if args.tree {
        print_prefab_tree(db, &args.prefab, args.everything)?;
        return Ok(ExitCode::SUCCESS);
    }

    let replay = args.replay.clone().map(|path| net::replay::ReplayOptions {
        path,
        speed: args.replay_speed,
        conn: args.replay_conn,
    });
    let live = match (&args.connect, &replay) {
        (Some(target), None) => Some(join::start_live_join(
            net::live::LiveOptions {
                target: target.clone(),
                auth: args.auth.clone(),
                name: "rsf-game".into(),
            },
            args.map.clone(),
            Some(dir.as_path()),
        )?),
        _ => None,
    };
    let map_path = live.as_ref().map(|l| l.map.clone()).or(args.map.clone());
    let fidelity = match &args.fidelity {
        Some(_) if map_path.is_none() => return Err("--fidelity needs --map or --connect".into()),
        Some(p) => {
            let perturb = fidelity_mode::perturb::parse_perturb(&args.perturb)?;
            Some(fidelity_mode::load_fidelity(
                p,
                &args.presets,
                perturb,
                args.shot_dir.clone(),
                args.fov_given,
                args.fidelity_outputs.clone(),
            )?)
        }
        None => None,
    };
    let bench = match &args.bench.scene {
        Some(_) if map_path.is_some() || replay.is_some() => {
            return Err("--bench runs its own scene; drop --map/--connect/--replay".into());
        }
        Some(_) => Some(bench_mode::load(&db, &args.bench)?),
        None => None,
    };
    let map = match &bench {
        Some((_, map)) => Some(map.clone()),
        None => map_path.as_deref().map(load_map).transpose()?,
    };
    if let (Some(needle), Some(map)) = (&args.map_prefabs, &map) {
        world::prefabs::print_map_prefabs(map, &db, needle);
        return Ok(ExitCode::SUCCESS);
    }
    if args.placement_check {
        let (Some(map), Some(replay)) = (&map, replay) else {
            return Err("--placement-check needs --map and --replay".into());
        };
        world::placement::print_placement_check(&db, map, replay)?;
        return Ok(ExitCode::SUCCESS);
    }
    let physics = match (&live, &map) {
        (Some(_), Some(map)) => Some(physics::load_physics(map, args.colliders.as_deref())?),
        _ => None,
    };
    let autopilot = args
        .autopilot
        .as_deref()
        .map(|p| -> Result<_, Box<dyn Error>> {
            let text = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
            let steps = autopilot::script::parse_script(&text)?;
            std::fs::create_dir_all(&args.shot_dir)?;
            Ok(autopilot::Autopilot::new(steps, args.shot_dir.clone()))
        })
        .transpose()?;
    let net = match (replay, live) {
        (Some(r), _) => Some(net::Source::Replay(r)),
        (None, Some(l)) => Some(net::Source::Live(l.rx, l.link)),
        (None, None) => None,
    };
    let prefab = (net.is_none() && map.is_none()).then(|| args.prefab.clone());
    if let Some(p) = &prefab
        && db.catalog.find(p).is_none()
    {
        return Err(format!("no prefab {p} (try --list <substr>)").into());
    }
    let title = match (&prefab, &map_path, &net) {
        (Some(p), _, _) => p.clone(),
        (None, Some(m), _) => m.display().to_string(),
        _ => "entity stream".into(),
    };
    let title = bench
        .as_ref()
        .map_or(title, |(b, _)| format!("bench {}", b.scene));
    let world = map
        .map(|map| {
            world::WorldPlugin::new(world::WorldOptions {
                map,
                map_path: map_path.as_ref().map(|p| p.display().to_string()),
                prefab_radius: (!args.no_world).then_some(args.world_radius),
                grass_distance: (args.grass_distance > 0.0).then_some(args.grass_distance),
            })
        })
        .transpose()?;
    let opts = app::Options {
        title: format!("rsf-game - {title}"),
        start,
        db,
        prefab,
        everything: args.everything,
        view: args.view,
        spawn: spawn::SpawnOptions {
            vertex_colors: args.vertex_colors,
            placeholder: args.placeholder,
            lods: !args.everything,
            nested: !args.no_nested,
            animate: !args.no_anim,
        },
        lod: lod::LodSettings::resolve(args.lod, &dir),
        stream: stream::StreamSettings {
            enabled: args.stream,
            start_dim: args.start_dim,
            budget_bytes: args.vram_mb << 20,
        },
        net,
        world,
        physics,
        track_log: args.track_log,
        autopilot,
        screenshot: args.screenshot.map(|path| screenshot::ScreenshotPlan {
            path,
            frames_left: args.frames,
            requested: false,
        }),
        fidelity,
        sky: sky::SkyOptions {
            seed: map_path.as_deref().and_then(sky::map_seed).unwrap_or(0),
            time: args.time,
            clouds: args.clouds,
        },
        lighting: args.lighting,
        effects: args.effects,
        materials: args.materials,
        sun_shadows: args.sun_shadows,
        terrain_gbuffer: args.terrain_gbuffer,
        gpu_timings: args.gpu_timings,
        bench: bench.map(|(b, _)| b),
        anim_script: (args.anim_script.as_deref())
            .map(|s| anim::demo::parse(s, args.shot_dir.clone()))
            .transpose()?,
    };
    Ok(match app::run(opts) {
        bevy::app::AppExit::Success => ExitCode::SUCCESS,
        bevy::app::AppExit::Error(_) => ExitCode::FAILURE,
    })
}

fn load_map(path: &std::path::Path) -> Result<Arc<rsf_map::Map>, Box<dyn Error>> {
    let t = Instant::now();
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let map = rsf_map::parse(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    eprintln!(
        "map {}: size {}, {} layers, {} prefabs, {} paths ({:.2}s)",
        path.display(),
        map.world.size,
        map.world.maps.len(),
        map.world.prefabs.len(),
        map.world.paths.len(),
        t.elapsed().as_secs_f64()
    );
    Ok(Arc::new(map))
}

/// `--tree`: walks the prefab on this thread (no window, nothing decoded) and prints it.
fn print_prefab_tree(db: AssetDb, path: &str, everything: bool) -> Result<(), Box<dyn Error>> {
    let root = db
        .catalog
        .find(path)
        .ok_or_else(|| format!("no prefab {path} (try --list <substr>)"))?;
    let mut images = Assets::<Image>::default();
    let providers = Providers {
        meshes: Assets::<Mesh>::default().get_handle_provider(),
        images: images.get_handle_provider(),
        materials: Assets::<RustMaterial>::default().get_handle_provider(),
    };
    let white = images.reserve_handle();
    let mut buffers = Assets::default();
    let terrain = TerrainBinding::with_placeholders(&mut images, &mut buffers);
    let mut st = LoadState::new(db, providers, white, terrain, u32::MAX);
    let def = walk::build(&mut st, path, root, WalkOptions { everything });
    for w in def.warnings.iter().chain(&st.materials.warnings) {
        eprintln!("warning: {w}");
    }
    prefab::tree::print_tree(&def);
    for (i, m) in st.materials.materials.iter().enumerate() {
        println!("material {i} {}: {}", m.name, m.note);
    }
    for (shader, n) in &st.materials.unmapped {
        eprintln!("fallback material mapping for shader {shader} ({n} materials)");
    }
    let jobs = st.take_jobs();
    eprintln!(
        "{}: {} nodes, {} draws, {} LOD components, {} nested; {} meshes, {} textures to load",
        path,
        def.nodes.len(),
        def.draw_count(),
        def.lods.len(),
        def.nested.len(),
        jobs.meshes.len(),
        jobs.textures.len()
    );
    Ok(())
}
