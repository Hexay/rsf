//! The camera-centred chunk grid: chunks within the fade distance are placed on rayon threads
//! and become one `GrassDraw` per non-empty placement; far chunks are dropped. Each frame picks
//! the LOD mesh by chunk distance and culls chunks against the view frustum.

use super::place::{CHUNK, GrassInstance, place_chunk};
use super::render::GrassDraw;
use super::{GrassSet, GrassSettings};
use crate::perf::LoadGate;
use bevy::camera::primitives::{Aabb, Frustum};
use bevy::prelude::*;
use crossbeam_channel::{Receiver, Sender, unbounded};
use std::collections::HashMap;
use std::sync::Arc;

/// LOD 0 inside this fraction of the fade distance, LOD 1 inside twice it, LOD 2 beyond.
const LOD_STEP: f32 = 0.3;
/// Chunks are dropped this far past the fade distance (hysteresis).
const DROP_MARGIN: f32 = CHUNK as f32;

type Placed = ((i32, i32), Vec<Vec<GrassInstance>>);

enum Chunk {
    Pending,
    Ready {
        /// (entity, placement)
        draws: Vec<(Entity, usize)>,
        aabb: Aabb,
    },
}

#[derive(Resource)]
pub struct GrassField {
    chunks: HashMap<(i32, i32), Chunk>,
    tx: Sender<Placed>,
    rx: Receiver<Placed>,
    in_flight: usize,
    gate_held: bool,
    instances: usize,
}

impl Default for GrassField {
    fn default() -> Self {
        let (tx, rx) = unbounded();
        Self {
            chunks: HashMap::new(),
            tx,
            rx,
            in_flight: 0,
            gate_held: false,
            instances: 0,
        }
    }
}

/// Unity xz of the camera.
fn camera_xz(t: &GlobalTransform) -> Vec2 {
    let p = t.translation();
    Vec2::new(p.x, -p.z)
}

/// Distance from `p` to chunk `k`'s square (Unity xz).
fn chunk_distance(k: (i32, i32), p: Vec2) -> f32 {
    let min = Vec2::new((k.0 * CHUNK) as f32, (k.1 * CHUNK) as f32);
    let max = min + Vec2::splat(CHUNK as f32);
    (p.clamp(min, max) - p).length()
}

fn lod_for(distance: f32, fade: f32) -> usize {
    ((distance / (fade * LOD_STEP)) as usize).min(2)
}

/// Bevy-space bounds of a chunk's instances, padded for plant height.
fn bounds(lists: &[Vec<GrassInstance>]) -> Option<Aabb> {
    let mut it = lists.iter().flatten().map(|i| Vec3::from_array(i.pos));
    let first = it.next()?;
    let (lo, hi) = it.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p)));
    Some(Aabb::from_min_max(lo - Vec3::splat(2.0), hi + Vec3::splat(3.0)))
}

pub fn stream_grass_chunks(
    mut commands: Commands,
    set: Option<Res<GrassSet>>,
    settings: Res<GrassSettings>,
    mut field: ResMut<GrassField>,
    mut gate: ResMut<LoadGate>,
    camera: Query<&GlobalTransform, With<Camera3d>>,
) {
    let (Some(set), Ok(cam)) = (set, camera.single()) else {
        return;
    };
    let p = camera_xz(cam);
    let r = settings.distance;
    let (k0, k1) = (
        ((p - r) / CHUNK as f32).floor().as_ivec2(),
        ((p + r) / CHUNK as f32).floor().as_ivec2(),
    );
    for kz in k0.y..=k1.y {
        for kx in k0.x..=k1.x {
            let k = (kx, kz);
            if chunk_distance(k, p) > r || field.chunks.contains_key(&k) {
                continue;
            }
            field.chunks.insert(k, Chunk::Pending);
            field.in_flight += 1;
            let (rules, layers, tx) = (set.rules.clone(), set.layers.clone(), field.tx.clone());
            rayon::spawn(move || {
                _ = tx.send((k, place_chunk(&rules, &layers, kx * CHUNK, kz * CHUNK)));
            });
        }
    }
    while let Ok((k, lists)) = field.rx.try_recv() {
        field.in_flight -= 1;
        let Some(aabb) = bounds(&lists) else {
            let empty = Chunk::Ready {
                draws: Vec::new(),
                aabb: Aabb::default(),
            };
            field.chunks.insert(k, empty);
            continue;
        };
        let lod = lod_for(chunk_distance(k, p), r);
        let center = Vec3::from(aabb.center);
        let mut draws = Vec::new();
        for (i, list) in lists.into_iter().enumerate().filter(|(_, l)| !l.is_empty()) {
            field.instances += list.len();
            let e = commands
                .spawn(GrassDraw {
                    mesh: set.lods[i][lod].id(),
                    material: set.material[i],
                    placement: i as u32,
                    instances: Arc::from(list),
                    center,
                    visible: true,
                })
                .id();
            draws.push((e, i));
        }
        field.chunks.insert(k, Chunk::Ready { draws, aabb });
    }
    let field = &mut *field;
    field.chunks.retain(|&k, c| {
        let keep = matches!(c, Chunk::Pending) || chunk_distance(k, p) <= r + DROP_MARGIN;
        if !keep && let Chunk::Ready { draws, .. } = c {
            for (e, _) in draws.drain(..) {
                commands.entity(e).despawn();
            }
        }
        keep
    });
    let busy = field.in_flight > 0;
    if busy != field.gate_held {
        if busy {
            gate.pending += 1;
        } else {
            gate.pending -= 1;
            info!(
                "grass: {} chunks, {} instances placed so far",
                field.chunks.len(),
                field.instances
            );
        }
        field.gate_held = busy;
    }
}

pub fn update_grass_chunks(
    set: Option<Res<GrassSet>>,
    settings: Res<GrassSettings>,
    field: Res<GrassField>,
    camera: Query<(&GlobalTransform, &Frustum), With<Camera3d>>,
    mut draws: Query<&mut GrassDraw>,
) {
    let (Some(set), Ok((cam, frustum))) = (set, camera.single()) else {
        return;
    };
    let p = camera_xz(cam);
    for (k, c) in &field.chunks {
        let Chunk::Ready { draws: list, aabb } = c else { continue };
        let lod = lod_for(chunk_distance(*k, p), settings.distance);
        let visible = frustum.intersects_obb_identity(aabb);
        for &(e, i) in list {
            let Ok(mut d) = draws.get_mut(e) else { continue };
            let mesh = set.lods[i][lod].id();
            if d.mesh != mesh || d.visible != visible {
                d.mesh = mesh;
                d.visible = visible;
            }
        }
    }
}
