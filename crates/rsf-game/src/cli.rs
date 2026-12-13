//! Command line; see [`USAGE`].

use crate::view::View;
use std::path::PathBuf;

/// A recognisable prop: one mesh, one material.
pub const DEFAULT_PREFAB: &str = "assets/prefabs/deployable/woodenbox/woodbox_deployed.prefab";

pub const USAGE: &str = "usage: rsf-game [--prefab <path>] [--list <substr>] [--tree] [--all] \
                         [--no-nested] [--material-report] [--vertex-colors] [--placeholder] \
                         [--screenshot <out.png> [--frames <n>]] \
                         [--yaw <deg>] [--pitch <deg>] [--zoom <f>] [--aim <0..1>] \
                         [--distance <m>] [--fov <deg>] [--time <hours>] \
                         [--lod-bias <f>] [--mesh-quality <0..1000>] [--tree-quality <n>] \
                         [--start-dim <px>] [--vram-mb <n>] [--no-stream] \
                         [--replay <tap.jsonl> [--replay-speed <f>] [--replay-conn <id>]] \
                         [--connect <127.0.0.1:port> [--auth steam|dev] [--colliders <bin|none>] \
                         [--autopilot <script> [--shot-dir <dir>]] [--track-log <csv>]] \
                         [--bundles <dir>] [--map <file.map> [--world-radius <m>] [--no-world] \
                         [--grass-distance <m>] [--no-grass] \
                         [--placement-check] [--map-prefabs <substr>]] \
                         [--eye <x,z|x,y,z>] [--look <x,z|x,y,z>] \
                         [--fidelity <scenes.toml> [--perturb <spec>] [--presets <toml>] \
                         [--dump-passes] [--dump-state <dir>] [--signals] [--scenes <a,b>] \
                         [--settle-ms <n>] [--watch]] \
                         [--replay-capture <vanilla run>[/<scene>]] \
                         [--lighting rrp|pbr] [--no-sun-shadows] [--terrain-forward] [--gpu-timings] \
                         [--no-clouds] [--effects bloom,sharpen,vignet,aa|all] [--materials auto|ported|xlate] \
                         [--bench monument [--bench-secs <s>] [--bench-only <substr>] \
                         [--bench-points <a,b>] [--bench-out <report.json>]]";

pub struct Args {
    pub prefab: String,
    pub list: Option<String>,
    pub tree: bool,
    /// Map every material in the install and print coverage per family.
    pub material_report: bool,
    /// Draw everything: no LOD components, inactive and disabled renderers included.
    pub everything: bool,
    /// Don't spawn the prefabs components nest (TreeEntity models, ...).
    pub no_nested: bool,
    pub no_anim: bool,
    /// `--anim-script` text (`anim::demo`).
    pub anim_script: Option<String>,
    pub vertex_colors: bool,
    /// Hashed flat tints instead of textures.
    pub placeholder: bool,
    pub screenshot: Option<PathBuf>,
    pub frames: u32,
    pub view: View,
    /// `graphics.lodbias`, `mesh.quality`, `tree.quality`; unset = the client's cfg.
    pub lod: [Option<f32>; 3],
    /// Streaming: initial texture size cap and VRAM budget; off loads full chains.
    pub stream: bool,
    pub start_dim: u32,
    pub vram_mb: u64,
    pub replay: Option<PathBuf>,
    pub replay_speed: f32,
    pub replay_conn: Option<u64>,
    pub connect: Option<String>,
    pub auth: String,
    pub bundles: Option<PathBuf>,
    pub map: Option<PathBuf>,
    /// Map prefabs within this many metres of the camera are loaded.
    pub world_radius: f32,
    pub no_world: bool,
    /// Grass/foliage fade-out distance in metres; 0 = no grass (`--no-grass`).
    pub grass_distance: f32,
    pub placement_check: bool,
    /// Print the map's placements whose prefab path contains this.
    pub map_prefabs: Option<String>,
    /// Collider library for local collision; None = terrain only.
    pub colliders: Option<PathBuf>,
    pub autopilot: Option<PathBuf>,
    pub shot_dir: PathBuf,
    pub track_log: Option<PathBuf>,
    /// Scene file to render (`crate::fidelity_mode`), frames into `shot_dir`.
    pub fidelity: Option<PathBuf>,
    /// `--fov` as given (fidelity: overrides the scene file's).
    pub fov_given: Option<f32>,
    pub perturb: String,
    pub presets: PathBuf,
    pub fidelity_outputs: crate::fidelity_mode::Outputs,
    /// Hour of day for the sky until a server clock arrives.
    pub time: Option<f32>,
    pub lighting: crate::rrp::RenderPath,
    /// Off: no sun shadow map (`--no-sun-shadows`, for the shadowless reference renderer).
    pub sun_shadows: bool,
    /// Off: RRP draws the terrain forward (`--terrain-forward`, for reference comparisons).
    pub terrain_gbuffer: bool,
    /// GPU time per render span on each offline scene line (`--gpu-timings`).
    pub gpu_timings: bool,
    pub bench: crate::bench_mode::BenchArgs,
    /// Off: no volumetric clouds (`--no-clouds`, A/B).
    pub clouds: bool,
    pub effects: crate::post_xlate::Effects,
    /// `--materials auto|ported|xlate`: which shaders draw through their translated vanilla pass.
    pub materials: crate::mat_xlate::route::Force,
}

/// `x,z` (y = NaN: on the ground) or `x,y,z`, Unity world coordinates.
fn point(flag: &str, v: &str) -> Result<[f32; 3], String> {
    let n: Vec<f32> = v
        .split(',')
        .map(|s| number(flag, s.trim()))
        .collect::<Result<_, _>>()?;
    match n[..] {
        [x, z] => Ok([x, f32::NAN, z]),
        [x, y, z] => Ok([x, y, z]),
        _ => Err(format!("{flag}: want x,z or x,y,z, got {v}")),
    }
}

pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Args, String> {
    let mut out = Args {
        prefab: DEFAULT_PREFAB.to_string(),
        list: None,
        tree: false,
        material_report: false,
        everything: false,
        no_nested: false,
        no_anim: false,
        anim_script: None,
        vertex_colors: false,
        placeholder: false,
        screenshot: None,
        frames: 90,
        view: View::default(),
        lod: [None; 3],
        stream: true,
        start_dim: 256,
        vram_mb: 1024,
        replay: None,
        replay_speed: 0.0,
        replay_conn: None,
        connect: None,
        auth: "steam".into(),
        bundles: None,
        map: None,
        world_radius: 600.0,
        no_world: false,
        grass_distance: 50.0,
        placement_check: false,
        map_prefabs: None,
        colliders: Some(PathBuf::from(crate::physics::DEFAULT_COLLIDERS)),
        autopilot: None,
        shot_dir: PathBuf::from("out/client"),
        track_log: None,
        fidelity: None,
        fov_given: None,
        perturb: String::new(),
        presets: PathBuf::from("data/fidelity/presets.toml"),
        fidelity_outputs: Default::default(),
        time: None,
        lighting: Default::default(),
        sun_shadows: true,
        terrain_gbuffer: true,
        gpu_timings: false,
        bench: Default::default(),
        clouds: true,
        effects: Default::default(),
        materials: Default::default(),
    };
    let mut it = args.into_iter();
    while let Some(flag) = it.next() {
        let mut value = || it.next().ok_or_else(|| format!("{flag} needs a value"));
        match flag.as_str() {
            "--prefab" => out.prefab = value()?.to_ascii_lowercase().replace('\\', "/"),
            "--list" => out.list = Some(value()?.to_ascii_lowercase()),
            "--tree" => out.tree = true,
            "--material-report" => out.material_report = true,
            "--all" => out.everything = true,
            "--no-nested" => out.no_nested = true,
            "--no-anim" => out.no_anim = true,
            "--anim-script" => out.anim_script = Some(value()?),
            "--vertex-colors" => out.vertex_colors = true,
            "--placeholder" => out.placeholder = true,
            "--screenshot" => out.screenshot = Some(PathBuf::from(value()?)),
            "--frames" => out.frames = number(&flag, &value()?)?,
            "--yaw" => out.view.yaw = number(&flag, &value()?)?,
            "--pitch" => out.view.pitch = number(&flag, &value()?)?,
            "--zoom" => out.view.zoom = number(&flag, &value()?)?,
            "--aim" => out.view.aim = number(&flag, &value()?)?,
            "--distance" => out.view.distance = Some(number(&flag, &value()?)?),
            "--fov" => {
                out.view.fov = number(&flag, &value()?)?;
                out.fov_given = Some(out.view.fov);
            }
            "--lod-bias" => out.lod[0] = Some(number(&flag, &value()?)?),
            "--mesh-quality" => out.lod[1] = Some(number(&flag, &value()?)?),
            "--tree-quality" => out.lod[2] = Some(number(&flag, &value()?)?),
            "--time" => out.time = Some(number(&flag, &value()?)?),
            "--start-dim" => out.start_dim = number(&flag, &value()?)?,
            "--vram-mb" => out.vram_mb = number(&flag, &value()?)?,
            "--no-stream" => out.stream = false,
            "--replay" => out.replay = Some(PathBuf::from(value()?)),
            "--replay-speed" => out.replay_speed = number(&flag, &value()?)?,
            "--replay-conn" => out.replay_conn = Some(number(&flag, &value()?)?),
            "--connect" => out.connect = Some(value()?),
            "--auth" => out.auth = value()?,
            "--bundles" => out.bundles = Some(PathBuf::from(value()?)),
            "--map" => out.map = Some(PathBuf::from(value()?)),
            "--world-radius" => out.world_radius = number(&flag, &value()?)?,
            "--no-world" => out.no_world = true,
            "--grass-distance" => out.grass_distance = number(&flag, &value()?)?,
            "--no-grass" => out.grass_distance = 0.0,
            "--placement-check" => out.placement_check = true,
            "--map-prefabs" => out.map_prefabs = Some(value()?.to_ascii_lowercase()),
            "--colliders" => {
                let v = value()?;
                out.colliders = (v != "none").then(|| PathBuf::from(v));
            }
            "--autopilot" => out.autopilot = Some(PathBuf::from(value()?)),
            "--shot-dir" => out.shot_dir = PathBuf::from(value()?),
            "--track-log" => out.track_log = Some(PathBuf::from(value()?)),
            "--eye" => out.view.eye = Some(point(&flag, &value()?)?),
            "--look" => out.view.look = Some(point(&flag, &value()?)?),
            "--fidelity" => out.fidelity = Some(PathBuf::from(value()?)),
            "--perturb" => out.perturb = value()?,
            "--presets" => out.presets = PathBuf::from(value()?),
            "--dump-passes" => out.fidelity_outputs.dump_passes = true,
            "--dump-state" => out.fidelity_outputs.dump_state = Some(PathBuf::from(value()?)),
            "--signals" => out.fidelity_outputs.signals = true,
            "--scenes" => out.fidelity_outputs.only = Some(value()?),
            "--settle-ms" => out.fidelity_outputs.settle_ms = Some(number(&flag, &value()?)?),
            "--watch" => out.fidelity_outputs.watch = true,
            "--replay-capture" => crate::fidelity_mode::capture_replay::set_cli(&value()?, &mut out.fidelity_outputs, &mut out.fidelity)?,
            "--lighting" => out.lighting = crate::rrp::RenderPath::parse(&value()?)?,
            "--no-sun-shadows" => out.sun_shadows = false,
            "--terrain-forward" => out.terrain_gbuffer = false,
            "--gpu-timings" => out.gpu_timings = true,
            "--no-clouds" => out.clouds = false,
            "--effects" => out.effects = crate::post_xlate::Effects::parse(&value()?)?,
            "--materials" => out.materials = crate::mat_xlate::route::Force::parse(&value()?)?,
            "--bench" => out.bench.scene = Some(value()?),
            "--bench-secs" => out.bench.secs = Some(number(&flag, &value()?)?),
            "--bench-only" => out.bench.only = Some(value()?.to_ascii_lowercase()),
            "--bench-points" => out.bench.points = Some(value()?),
            "--bench-out" => out.bench.out = Some(PathBuf::from(value()?)),
            "-h" | "--help" => return Err(USAGE.to_string()),
            other => return Err(format!("unknown argument {other}\n{USAGE}")),
        }
    }
    Ok(out)
}

fn number<T: std::str::FromStr>(flag: &str, v: &str) -> Result<T, String> {
    v.parse().map_err(|_| format!("{flag}: not a number: {v}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Result<Args, String> {
        parse(v.iter().map(|s| s.to_string()))
    }

    #[test]
    fn defaults_and_flags() -> Result<(), String> {
        let a = args(&[])?;
        assert_eq!(a.prefab, DEFAULT_PREFAB);
        assert!(a.screenshot.is_none() && !a.tree && !a.everything && !a.vertex_colors);
        assert!(!a.placeholder && a.stream && a.replay.is_none() && a.connect.is_none());
        assert_eq!(a.view, View::default());
        assert!(args(&["--placeholder"])?.placeholder);
        assert!(args(&["--material-report"])?.material_report);
        assert!(!args(&["--no-stream"])?.stream);
        let a = args(&[
            "--prefab", "Assets\\Prefabs\\X.prefab", "--screenshot", "o.png", "--frames", "5",
            "--yaw", "-90", "--zoom", "0.5", "--distance", "120", "--replay", "cap.jsonl",
            "--replay-conn", "7",
        ])?;
        assert_eq!(a.prefab, "assets/prefabs/x.prefab");
        assert_eq!(a.frames, 5);
        assert_eq!((a.view.yaw, a.view.zoom), (-90.0, 0.5));
        assert_eq!(a.view.distance, Some(120.0));
        assert_eq!(a.replay_conn, Some(7));
        let a = args(&["--map", "m.map", "--eye", "10,-20", "--look", "1,2,3"])?;
        assert_eq!(a.map, Some(PathBuf::from("m.map")));
        let eye = a.view.eye.unwrap_or_default();
        assert!(eye[0] == 10.0 && eye[1].is_nan() && eye[2] == -20.0);
        assert_eq!(a.view.look, Some([1.0, 2.0, 3.0]));
        assert!(args(&["--eye", "1"]).is_err());
        let a = args(&["--connect", "127.0.0.1:1", "--colliders", "none", "--autopilot", "s.txt"])?;
        assert!(a.colliders.is_none() && a.autopilot.is_some());
        assert!(args(&[])?.colliders.is_some());
        let a = args(&["--fidelity", "s.toml", "--perturb", "fov=2"])?;
        assert_eq!(a.fidelity, Some(PathBuf::from("s.toml")));
        assert_eq!((a.perturb.as_str(), a.fov_given), ("fov=2", None));
        assert_eq!(args(&["--fov", "90"])?.fov_given, Some(90.0));
        let dump = args(&["--dump-state", "out/state/b/l"])?.fidelity_outputs.dump_state;
        assert_eq!(dump, Some(PathBuf::from("out/state/b/l")));
        assert_eq!(args(&["--settle-ms", "2000"])?.fidelity_outputs.settle_ms, Some(2000));
        Ok(())
    }

    #[test]
    fn rejects_unknown_and_missing_values() {
        assert!(args(&["--bogus"]).is_err());
        assert!(args(&["--frames"]).is_err());
        assert!(args(&["--frames", "x"]).is_err());
    }
}
