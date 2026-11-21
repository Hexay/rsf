use rsf_farm::climate_state::{Climate, WeatherParameters};
use rsf_server::world::weather_convars as wc;
use rsf_server::world::weather_convars_fog as wf;
use rsf_server::world::world_port::{self as w, WorldStatics};

#[test]
fn procedural_names_strip_spaces_and_lowercase() {
    let s = WorldStatics { size: 4500, seed: 12345, loaded_level_name: "Procedural Map".into(), ..Default::default() };
    assert_eq!(w::map_file_name(&s), "proceduralmap.4500.12345.289.map");
    assert_eq!(w::save_file_name(&s), "proceduralmap.4500.12345.289.sav");
    assert_eq!(w::server_browser_map_name(&s), "Procedural Map");
}

#[test]
fn url_maps_take_the_unescaped_file_stem() {
    let s = WorldStatics { url: "https://x.test/maps/proceduralmap%2E1.map".into(), ..Default::default() };
    assert_eq!(w::name(&s), "proceduralmap.1");
    assert_eq!(w::save_file_name(&s), "proceduralmap.1.289.sav");
    assert_eq!(w::server_browser_map_name(&s), "Procedural Map");
    assert!(w::map_file_name(&s).starts_with("proceduralmap.1_"));
}

#[test]
fn weather_getters_default_without_climate_and_read_reset_overrides() {
    assert_eq!((wc::clear_chance(None), wc::rain_chance(None), wc::fog(None), wc::cloud_config(None)), (1.0, 0.0, -1.0, -1));
    let mut c = Climate::awake(WeatherParameters { rain_chance: 0.25, ..Default::default() }, Vec::new());
    assert_eq!(wc::rain_chance(Some(&c)), 0.25);
    assert_eq!(wf::jungle_fog_ramp_end(Some(&c)), -1.0);
    c.weather_overrides_mut().atmosphere.fogginess = 0.5;
    c.weather_overrides_mut().tundra_fog_mults.light_boost_mult = 2.0;
    assert_eq!((wc::fog(Some(&c)), wf::tundra_fog_light_boost_mult(Some(&c))), (0.5, 2.0));
}
