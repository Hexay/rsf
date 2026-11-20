use std::path::{Path, PathBuf};

use rsf_server::config::ServerConfig;

#[test]
fn data_flags_override_their_defaults() {
    let args = |v: &[&str]| ServerConfig::from_args(v.iter().map(|s| s.to_string()));
    let d = args(&["+rsf.map", "m.map"]).unwrap();
    assert_eq!((d.climate.to_str(), d.combat.as_deref()), (Some(rsf_server::config::DEFAULT_CLIMATE), Some(Path::new(rsf_server::config::DEFAULT_COMBAT))));
    let c = args(&["+rsf.map", "m.map", "+rsf.climate", "out/s/climate.json", "+rsf.combat", "none"]).unwrap();
    assert_eq!((c.climate, c.combat), (PathBuf::from("out/s/climate.json"), None));
}
