//! `--sky`: the sky/weather settings rsf-game reads (`rsf_assets::sky::load`), as Rust debug text.

use rsf_assets::{Library, Resolver, sky};
use std::error::Error;
use std::path::Path;

pub fn run(dir: &Path) -> Result<(), Box<dyn Error>> {
    let lib = Library::open_dir(dir)?;
    let res = Resolver::new(&lib);
    let data = sky::load(&res)?;
    println!("{:#?}", data.tod);
    println!("day length: {:?} min", data.day_length_minutes);
    if let Some(t) = &data.time {
        println!("{t:?}\ntime curve samples {:?}", t.samples());
    }
    println!("{:#?}", data.climate);
    for p in &data.presets {
        println!("{p:#?}");
    }
    for v in &data.volumes {
        println!("{v:#?}");
    }
    let clouds = sky::clouds::load(&res)?;
    println!("VolumeClouds {:?}", clouds.component);
    for (i, c) in clouds.configs.iter().chain(&clouds.cirrus).enumerate() {
        println!("cloud config {i} {}: {:?}", c.name, c.weather.coverage_base);
    }
    println!("defaults {:?} / {:?}", clouds.default_configs, clouds.default_cirrus);
    for p in &clouds.presets {
        println!("{p:?}");
    }
    for t in [clouds.detail_noise, clouds.blue_noise].into_iter().flatten() {
        match sky::clouds::noise_texture(&res, t) {
            Ok(n) => {
                let m0 = &n.mips[0];
                let mean: Vec<f64> = (0..4)
                    .map(|c| m0.iter().skip(c).step_by(4).map(|&b| f64::from(b)).sum::<f64>() * 4.0 / m0.len() as f64)
                    .collect();
                println!("noise {} {}x{}x{} mips {} mean {mean:.1?}", n.name, n.width, n.height, n.depth, n.mips.len());
            }
            Err(e) => println!("noise {t:?}: {e}"),
        }
    }
    Ok(())
}
