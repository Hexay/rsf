use std::ops::Range;

use crate::error::Result;
use crate::reader::each_field;

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// A byte range into the decompressed payload rather than a copy: layers are ~176 MB on a 4500 map.
#[derive(Debug)]
pub struct MapLayer {
    pub name: String,
    pub range: Range<usize>,
}

#[derive(Debug, Default)]
pub struct Prefab {
    pub category: String,
    pub id: u32,
    pub position: Vec3,
    pub rotation: Vec3,
    pub scale: Vec3,
}

#[derive(Debug, Default)]
pub struct Path {
    pub name: String,
    pub spline: bool,
    pub start: bool,
    pub end: bool,
    pub width: f32,
    pub inner_padding: f32,
    pub outer_padding: f32,
    pub inner_fade: f32,
    pub outer_fade: f32,
    pub random_scale: f32,
    pub mesh_offset: f32,
    pub terrain_offset: f32,
    pub splat: i32,
    pub topology: i32,
    pub hierarchy: i32,
    pub nodes: Vec<Vec3>,
}

#[derive(Debug, Default)]
pub struct WorldData {
    pub size: u32,
    pub maps: Vec<MapLayer>,
    pub prefabs: Vec<Prefab>,
    pub paths: Vec<Path>,
}

fn vec3(buf: &[u8]) -> Result<Vec3> {
    let mut v = Vec3::default();
    each_field(buf, |n, f| {
        match n {
            1 => v.x = f.as_f32(),
            2 => v.y = f.as_f32(),
            3 => v.z = f.as_f32(),
            _ => {}
        }
        Ok(())
    })?;
    Ok(v)
}

fn map_layer(buf: &[u8], payload: &[u8]) -> Result<MapLayer> {
    let mut layer = MapLayer { name: String::new(), range: 0..0 };
    each_field(buf, |n, f| {
        match n {
            1 => layer.name = f.as_string()?,
            2 => {
                // `b` borrows from `payload`, so the pointer difference is its offset.
                let b = f.as_bytes();
                let start = b.as_ptr() as usize - payload.as_ptr() as usize;
                layer.range = start..start + b.len();
            }
            _ => {}
        }
        Ok(())
    })?;
    Ok(layer)
}

fn prefab(buf: &[u8]) -> Result<Prefab> {
    let mut p = Prefab::default();
    each_field(buf, |n, f| {
        match n {
            1 => p.category = f.as_string()?,
            2 => p.id = f.as_u32(),
            3 => p.position = vec3(f.as_bytes())?,
            4 => p.rotation = vec3(f.as_bytes())?,
            5 => p.scale = vec3(f.as_bytes())?,
            _ => {}
        }
        Ok(())
    })?;
    Ok(p)
}

fn path(buf: &[u8]) -> Result<Path> {
    let mut p = Path::default();
    each_field(buf, |n, f| {
        match n {
            1 => p.name = f.as_string()?,
            2 => p.spline = f.as_bool(),
            3 => p.start = f.as_bool(),
            4 => p.end = f.as_bool(),
            5 => p.width = f.as_f32(),
            6 => p.inner_padding = f.as_f32(),
            7 => p.outer_padding = f.as_f32(),
            8 => p.inner_fade = f.as_f32(),
            9 => p.outer_fade = f.as_f32(),
            10 => p.random_scale = f.as_f32(),
            11 => p.mesh_offset = f.as_f32(),
            12 => p.terrain_offset = f.as_f32(),
            13 => p.splat = f.as_i32(),
            14 => p.topology = f.as_i32(),
            15 => p.nodes.push(vec3(f.as_bytes())?),
            16 => p.hierarchy = f.as_i32(),
            _ => {}
        }
        Ok(())
    })?;
    Ok(p)
}

pub(crate) fn parse_world(payload: &[u8]) -> Result<WorldData> {
    let mut w = WorldData::default();
    each_field(payload, |n, f| {
        match n {
            1 => w.size = f.as_u32(),
            2 => w.maps.push(map_layer(f.as_bytes(), payload)?),
            3 => w.prefabs.push(prefab(f.as_bytes())?),
            4 => w.paths.push(path(f.as_bytes())?),
            _ => {}
        }
        Ok(())
    })?;
    Ok(w)
}
