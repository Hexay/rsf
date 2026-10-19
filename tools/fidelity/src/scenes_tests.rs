use super::*;

const FILE: &str = r#"
[run]
map = "m.map"
preset = "tier1"
fov = 75
width = 1280
height = 720
signal_file = "out/fidelity/signal.jsonl"

[defaults]
time = 10.5
weather = { rain = 0, fog = 0 }
masks = [[0.0, 0.9, 1.0, 0.1]]
pass = { ssim = 0.8 }

[[scene]]
name = "a"
pos = [1, 2]
yaw = 90

[[scene]]
name = "b"
pos = [1, 5, 2]
yaw = 0
pitch = 10
time = 18
weather = { fog = 0.5 }
masks = [[0.45, 0.45, 0.1, 0.1]]
pass = { de_mean = 3 }
"#;

#[test]
fn resolves_defaults_and_overrides() -> Result<(), String> {
    let f = SceneFile::parse(FILE)?;
    let s = f.resolve();
    assert_eq!(f.run.start_delay_ms, 20_000);
    assert!(s[0].pos[1].is_nan() && s[0].pos[2] == 2.0);
    assert_eq!(
        (s[0].time, s[0].pass.ssim, s[0].pass.de_mean),
        (10.5, 0.8, 6.0)
    );
    assert_eq!(s[1].pos, [1.0, 5.0, 2.0]);
    assert_eq!(
        (s[1].time, s[1].pass.ssim, s[1].pass.de_mean),
        (18.0, 0.8, 3.0)
    );
    assert_eq!(s[1].weather.get("fog"), Some(&0.5));
    assert_eq!(s[1].weather.get("rain"), Some(&0.0));
    assert_eq!((s[0].masks.len(), s[1].masks.len()), (1, 2));
    Ok(())
}

#[test]
fn rejects_bad_files() {
    assert!(SceneFile::parse(&FILE.replace("name = \"b\"", "name = \"a\"")).is_err());
    assert!(SceneFile::parse(&FILE.replace("pos = [1, 2]", "pos = [1]")).is_err());
    assert!(SceneFile::parse(&FILE.replace("time = 18", "time = 25")).is_err());
    assert!(SceneFile::parse(&FILE.replace("0.45, 0.45", "0.95, 0.45")).is_err());
    assert!(SceneFile::parse(&FILE.replace("yaw = 90", "yaw = 90\nbogus = 1")).is_err());
}

#[test]
fn checked_in_scene_files_parse() -> Result<(), String> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/fidelity");
    for name in ["tier1.toml", "selftest.toml"] {
        SceneFile::load(&dir.join(name))?;
    }
    Ok(())
}
