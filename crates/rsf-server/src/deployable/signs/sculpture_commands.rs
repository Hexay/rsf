//! `BaseSculpture`'s admin commands: its block written to and read from the server's `sculptures` folder, random shapes, crcs.

use std::path::PathBuf;

use bevy_ecs::prelude::*;
use rsf_deploy::sculpt_shapes::{self, Draws};

use super::sculpture_data as data;
use crate::building::vis;
use crate::config::ServerConfig;
use crate::console::Arg;
use crate::console::text::TextTable;
use crate::deployable::ctx;
use crate::entity::Transform;
use crate::entity::groups::SubscriberIndex;
use crate::entity::player_eyes::head_ray;
use crate::physics::Physics;

const SITE: &str = "BaseSculpture.PopulateWithRandomShapes";
/// `Physics.DefaultRaycastLayers`
const DEFAULT_LAYERS: i32 = -5;
/// The prefab's `PreventBuilding` box is a child's: `Vis.Components` takes the sculpture off its own colliders only.
const PREVENT_BUILDING: u8 = 29;
const MAX_FILE: usize = 16_000_000;

fn caller(world: &World, arg: &Arg) -> Option<Entity> {
    world.resource::<SubscriberIndex>().0.get(&arg.source.connection()?).copied()
}

/// `BaseSculpture.SculpturePath`
fn folder(world: &World) -> Option<PathBuf> {
    world.get_resource::<ServerConfig>()?.folder("sculptures")
}

fn file(world: &World, arg: &Arg) -> Option<PathBuf> {
    Some(folder(world)?.join(arg.args.get(0)).with_extension("sculpt"))
}

fn looked_at(world: &World, player: Entity) -> Option<Entity> {
    let (from, dir) = head_ray(world, player);
    let hit = crate::physics::game_port::trace_realm(world, from, dir, 0.0, f32::INFINITY, DEFAULT_LAYERS, None)?;
    vis::entity_of(world, hit.owner).filter(|&e| data::is_sculpture(world, e))
}

/// The sculptures a command means: those within argument `i`'s radius, else the one looked at.
fn targets(world: &World, arg: &Arg, i: usize) -> Vec<Entity> {
    let Some(player) = caller(world, arg) else { return Vec::new() };
    let radius = arg.args.float(i, -1.0);
    if radius < 0.0 {
        return looked_at(world, player).into_iter().collect();
    }
    let (Some(at), Some(phys)) = (world.get::<Transform>(player), world.get_resource::<Physics>()) else { return Vec::new() };
    let mut found = Vec::new();
    for hit in vis::buffer(phys, at.position.into(), radius, -1).into_iter().filter(|h| h.layer != PREVENT_BUILDING) {
        if let Some(e) = vis::entity_of(world, hit.owner).filter(|e| data::is_sculpture(world, *e) && !found.contains(e)) {
            found.push(e);
        }
    }
    found
}

/// port: BaseSculpture.ListSavedSculptures
#[crate::probe::hit]
pub fn list_saved_sculptures(world: &mut World, _arg: &Arg) -> String {
    let Some(files) = folder(world).and_then(|dir| std::fs::read_dir(dir).ok()) else { return String::new() };
    let mut table = TextTable::new(&["Sculptures"]);
    for f in files.flatten().filter(|f| !f.path().is_dir()) {
        table.add_row(vec![f.file_name().to_string_lossy().into_owned()]);
    }
    table.to_string()
}

/// port: BaseSculpture.SaveSculpture
/// port: BaseSculpture.SaveToFile
#[crate::probe::hit]
pub fn save_sculpture(world: &mut World, arg: &Arg) -> String {
    let (Some(path), Some(dir)) = (file(world, arg), folder(world)) else { return String::new() };
    if let Err(e) = std::fs::create_dir_all(&dir) {
        tracing::warn!("{}: {e}", dir.display());
        return String::new();
    }
    let Some(e) = caller(world, arg).and_then(|p| looked_at(world, p)) else { return String::new() };
    let cells = data::current_cells(world, e);
    let Some(block) = data::storage_block(world, e, cells) else { return String::new() };
    match std::fs::write(&path, block) {
        Ok(()) => format!("[SCULPTING] Saved to {}", path.display().to_string().replace('\\', "/")),
        Err(e) => {
            tracing::warn!("{}: {e}", path.display());
            String::new()
        }
    }
}

/// port: BaseSculpture.LoadSculpture
/// port: BaseSculpture.LoadFromData
#[crate::probe::hit]
pub fn load_sculpture(world: &mut World, arg: &Arg) -> String {
    let Some(path) = file(world, arg).filter(|p| p.is_file()) else { return String::new() };
    let found = targets(world, arg, 1);
    if found.is_empty() {
        return String::new();
    }
    let Some(block) = std::fs::read(&path).ok().filter(|b| b.len() <= MAX_FILE) else { return String::new() };
    let Some(sculpt) = data::load_from_storage(&block) else {
        tracing::warn!("{} is no sculpture", path.display());
        return String::new();
    };
    let cells = sculpt.data.unwrap_or_default();
    for &e in &found {
        data::carve(world, e, cells.clone());
    }
    format!("Sent data to {} sculptures", found.len())
}

struct SiteDraws<'a>(&'a mut World);

impl Draws for SiteDraws<'_> {
    fn value(&mut self) -> f32 {
        crate::rand::value(self.0, SITE)
    }
    fn range(&mut self, min: f32, max: f32) -> f32 {
        crate::rand::range(self.0, SITE, min, max)
    }
    fn range_int(&mut self, min: i32, max: i32) -> i32 {
        crate::rand::range_int(self.0, SITE, min, max)
    }
    fn rotation_uniform(&mut self) -> [f32; 4] {
        crate::rand::rotation_uniform(self.0, SITE)
    }
}

/// port: BaseSculpture.ApplyRandomShapes
#[crate::probe::hit]
pub fn apply_random_shapes(world: &mut World, arg: &Arg) -> String {
    let found = targets(world, arg, 0);
    if found.is_empty() {
        return String::new();
    }
    for &e in &found {
        let mut cells = data::current_cells(world, e);
        let grid = data::grid(world, e).map(usize::from);
        sculpt_shapes::populate_with_random_shapes(&mut cells, grid, &mut SiteDraws(world));
        data::carve(world, e, cells);
    }
    format!("Applied random shapes to {} sculptures", found.len())
}

/// port: BaseSculpture.PrintCrc
#[crate::probe::hit]
pub fn print_crc(world: &mut World, arg: &Arg) -> String {
    let found = targets(world, arg, 0);
    if found.is_empty() {
        return String::new();
    }
    let mut table = TextTable::new(&["netID", "crc", "__sync_crc", "matches"]);
    for e in found {
        let crc = data::crc_of(world, e).to_string();
        table.add_row(vec![ctx::net_id(world, e).to_string(), crc.clone(), crc, "True".into()]);
    }
    table.to_string()
}
