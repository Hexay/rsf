//! Texture streaming: every texture first loads with its top levels capped (`start_dim`), then
//! this keeps each one at the size its closest visible use needs on screen, within a VRAM
//! budget. Need = projected size of the draw's bounds in pixels times [`TEXELS_PER_PIXEL`]
//! (UV density unknown, so a margin for tiling), rounded up to a mip level. Over budget, the
//! textures needed least are dropped a level at a time. Changes go back to the loader as
//! re-decode requests.

use crate::load::jobs::{ImageReady, TextureJob};
use crate::load::{LoaderLink, Request};
use crate::material::TextureRef;
use crate::material::gpu::RustMaterial;
use bevy::asset::AssetId;
use bevy::camera::Projection;
use bevy::camera::primitives::Aabb;
use bevy::prelude::*;
use std::collections::HashMap;

const TEXELS_PER_PIXEL: f32 = 2.0;
/// Re-decode requests per update, so streaming never floods the loader.
const MAX_REQUESTS: usize = 48;
const UPDATE_SECONDS: f32 = 0.25;

#[derive(Clone, Copy)]
pub struct StreamSettings {
    pub enabled: bool,
    pub start_dim: u32,
    pub budget_bytes: u64,
}

struct Resident {
    tex: TextureRef,
    /// Top-level size and level count of the full chain.
    full: (u32, u32, u32),
    skip: u32,
    bytes: u64,
    requested: Option<u32>,
}

impl Resident {
    /// Bytes at another skip, scaled from what is resident (each level is a quarter).
    fn bytes_at(&self, skip: u32) -> u64 {
        let shift = 2 * (self.skip as i32 - skip as i32);
        if shift >= 0 {
            self.bytes << shift
        } else {
            self.bytes >> -shift
        }
    }
}

#[derive(Resource)]
pub struct Residency {
    pub settings: StreamSettings,
    textures: HashMap<AssetId<Image>, Resident>,
    users: HashMap<AssetId<Image>, Vec<Handle<RustMaterial>>>,
    images_of: HashMap<AssetId<RustMaterial>, Vec<AssetId<Image>>>,
    since: f32,
    /// Updates run with a camera and at least one visible draw.
    updates: u32,
    /// Textures whose wanted size differed from the resident one at the last update.
    unmet: usize,
}

impl Residency {
    pub fn new(settings: StreamSettings) -> Self {
        Self {
            settings,
            textures: HashMap::new(),
            users: HashMap::new(),
            images_of: HashMap::new(),
            since: 0.0,
            updates: 0,
            unmet: 0,
        }
    }

    /// Records a decoded image; true when it replaces one already resident.
    pub fn on_image(&mut self, r: &ImageReady) -> bool {
        let id = r.tex.handle.id();
        let replaced = self.textures.contains_key(&id);
        self.textures.insert(
            id,
            Resident {
                tex: r.tex.clone(),
                full: r.full,
                skip: r.skip,
                bytes: r.bytes,
                requested: None,
            },
        );
        replaced
    }

    pub fn add_users(&mut self, images: &[Handle<Image>], material: &Handle<RustMaterial>) {
        for i in images {
            self.users.entry(i.id()).or_default().push(material.clone());
        }
        self.images_of
            .insert(material.id(), images.iter().map(Handle::id).collect());
    }

    pub fn users(&self, image: AssetId<Image>) -> Vec<Handle<RustMaterial>> {
        self.users.get(&image).cloned().unwrap_or_default()
    }

    pub fn resident_bytes(&self) -> u64 {
        self.textures.values().map(|r| r.bytes).sum()
    }

    pub fn resident_count(&self) -> usize {
        self.textures.len()
    }

    /// Streaming has run and every size it asked for has arrived (always, when disabled or
    /// nothing is resident).
    pub fn settled(&self) -> bool {
        !self.settings.enabled
            || self.textures.is_empty()
            || (self.updates > 0
                && self.unmet == 0
                && self.textures.values().all(|r| r.requested.is_none()))
    }
}

/// Levels to skip so the top level is at least `need` texels on its longer side.
fn skip_for_need(full: (u32, u32, u32), need: f32) -> u32 {
    let (w, h, mips) = full;
    let mut skip = 0;
    while skip + 1 < mips && ((w.max(h) >> (skip + 1)) as f32) >= need {
        skip += 1;
    }
    skip.min(rsf_assets::upload::max_skip(w, h, mips))
}

/// Picks every texture's wanted size from the visible draws, fits the budget and asks the
/// loader to re-decode the ones that change.
pub fn update_texture_residency(
    time: Res<Time<Real>>,
    link: Res<LoaderLink>,
    mut res: ResMut<Residency>,
    window: Query<&Window>,
    camera: Query<(&GlobalTransform, &Projection), With<Camera3d>>,
    draws: Query<(
        Entity,
        &MeshMaterial3d<RustMaterial>,
        &GlobalTransform,
        &ViewVisibility,
        &Aabb,
    )>,
    probe_only: Option<Res<crate::rrp::ProbeOnlyVisible>>,
) {
    res.since += time.delta_secs();
    if !res.settings.enabled || res.since < UPDATE_SECONDS {
        return;
    }
    res.since = 0.0;
    let (Ok((cam, proj)), Ok(win)) = (camera.single(), window.single()) else {
        return;
    };
    let fov = match proj {
        Projection::Perspective(p) => p.fov,
        _ => 1.0,
    };
    let px_per_metre_at_1m = win.height() / (2.0 * (fov * 0.5).tan());
    let eye = cam.translation();
    let mut need: HashMap<AssetId<Image>, f32> = HashMap::new();
    for (e, m, t, seen, aabb) in &draws {
        if !seen.get() || crate::rrp::ProbeOnlyVisible::contains(probe_only.as_deref(), e) {
            continue;
        }
        let size = (Vec3::from(aabb.half_extents) * t.scale()).length() * 2.0;
        let d = (t.transform_point(Vec3::from(aabb.center)) - eye)
            .length()
            .max(0.5);
        let px = size / d * px_per_metre_at_1m * TEXELS_PER_PIXEL;
        for img in res.images_of.get(&m.0.id()).into_iter().flatten() {
            let e = need.entry(*img).or_default();
            *e = e.max(px);
        }
    }
    if !need.is_empty() {
        res.updates += 1;
    }
    let mut wanted: Vec<(AssetId<Image>, u32, f32)> = res
        .textures
        .iter()
        .map(|(id, r)| {
            let n = need.get(id).copied().unwrap_or(0.0);
            let skip = if n > 0.0 {
                skip_for_need(r.full, n)
            } else {
                r.skip
            };
            (*id, skip, n)
        })
        .collect();
    fit_budget(&res, &mut wanted);
    let (mut sent, mut unmet) = (0, 0);
    for (id, skip, _) in wanted {
        let Some(r) = res.textures.get_mut(&id) else {
            continue;
        };
        if r.skip == skip {
            continue;
        }
        unmet += 1;
        if r.requested == Some(skip) || sent >= MAX_REQUESTS {
            continue;
        }
        r.requested = Some(skip);
        link.request(Request::Texture(TextureJob {
            tex: r.tex.clone(),
            max_dim: r.full.0.max(r.full.1) >> skip,
        }));
        sent += 1;
    }
    res.unmet = unmet;
}

/// Drops a level from the least-needed textures until the wanted set fits the budget.
fn fit_budget(res: &Residency, wanted: &mut [(AssetId<Image>, u32, f32)]) {
    let budget = res.settings.budget_bytes;
    wanted.sort_by(|a, b| a.2.total_cmp(&b.2));
    let mut total: u64 = wanted
        .iter()
        .filter_map(|(id, s, _)| res.textures.get(id).map(|r| r.bytes_at(*s)))
        .sum();
    for _ in 0..16 {
        for (id, skip, _) in wanted.iter_mut() {
            if total <= budget {
                return;
            }
            let Some(r) = res.textures.get(id) else {
                continue;
            };
            if *skip < rsf_assets::upload::max_skip(r.full.0, r.full.1, r.full.2) {
                total -= r.bytes_at(*skip) - r.bytes_at(*skip + 1);
                *skip += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::skip_for_need;

    #[test]
    fn need_rounds_up_to_a_level() {
        let full = (2048, 2048, 12);
        assert_eq!(skip_for_need(full, 3000.0), 0);
        assert_eq!(skip_for_need(full, 2048.0), 0);
        assert_eq!(skip_for_need(full, 1500.0), 0, "1024 would be too small");
        assert_eq!(skip_for_need(full, 1024.0), 1);
        assert_eq!(skip_for_need(full, 100.0), 4, "128 covers 100");
        assert_eq!(skip_for_need(full, 0.5), 9, "never below one 4x4 block");
    }
}
