//! `--terrain <scene>`: a scene's Rust terrain (TerrainMeta textures + TerrainData) as `.map` layers.

use rsf_assets::{Library, Resolver, terrain_meta};
use std::error::Error;
use std::path::Path;

pub fn run(dir: &Path, scene: &str) -> Result<(), Box<dyn Error>> {
    let lib = Library::open_dir(dir)?;
    let res = Resolver::new(&lib);
    let cab = format!("BuildPlayer-{scene}");
    let id = res.cab(&cab).ok_or_else(|| format!("no {cab}"))?;
    let t = terrain_meta::load(&res, id)?;
    println!(
        "{cab}: TerrainData {:?} position {:?} size {:?} heightmap {} alphamap {}",
        t.data_name, t.position, t.size, t.heightmap_res, t.alphamap_res
    );
    for (name, bytes) in &t.layers {
        println!("  {name:<9} {:>11} bytes", bytes.len());
    }
    Ok(())
}
