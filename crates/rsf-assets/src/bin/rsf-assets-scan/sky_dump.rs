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
    println!("{:#?}", data.climate);
    for p in &data.presets {
        println!("{p:#?}");
    }
    for v in &data.volumes {
        println!("{v:#?}");
    }
    Ok(())
}
