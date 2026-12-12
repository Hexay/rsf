//! The client's LOD quality settings and how they move each component's switch distances
//! (vanilla's GetLOD overrides, docs/archive/il2cpp/lod-distance.md). Rust's own components ignore
//! `graphics.lodbias`; only Unity LODGroups use it.

use crate::prefab::Scaling;
use bevy::prelude::Resource;
use std::path::Path;

/// `LODUtil.VerifyDistance`: no threshold lies beyond this.
const MAX_DISTANCE: f32 = 500.0;

#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct LodSettings {
    /// `graphics.lodbias` (Unity `QualitySettings.lodBias`).
    pub bias: f32,
    /// `mesh.quality` / 100.
    pub mesh: f32,
    /// `tree.quality` / 100.
    pub tree: f32,
}

impl Default for LodSettings {
    fn default() -> Self {
        Self {
            bias: 1.0,
            mesh: 1.0,
            tree: 1.0,
        }
    }
}

impl LodSettings {
    /// `flags` (lodbias, mesh.quality, tree.quality) win; otherwise the client's
    /// `cfg/client.cfg` beside `bundles`, else vanilla's defaults.
    pub fn resolve(flags: [Option<f32>; 3], bundles: &Path) -> Self {
        let path = bundles.parent().map(|root| root.join("cfg/client.cfg"));
        let cfg = path
            .as_deref()
            .and_then(|p| fidelity::clientcfg::load(p).ok())
            .unwrap_or_default();
        let from_cfg = |k: &str| cfg.get(k).and_then(|v| v.parse::<f32>().ok());
        let [bias, mesh, tree] = flags;
        let s = Self::from_convars(
            bias.or_else(|| from_cfg("graphics.lodbias")),
            mesh.or_else(|| from_cfg("mesh.quality")),
            tree.or_else(|| from_cfg("tree.quality")),
        );
        eprintln!(
            "lod: lodbias {} mesh.quality {} tree.quality {} (flags, else {})",
            s.bias,
            s.mesh * 100.0,
            s.tree * 100.0,
            path.map_or("no client.cfg".into(), |p| p.display().to_string())
        );
        s
    }

    /// Convar values, clamped as the client's setters do.
    pub fn from_convars(bias: Option<f32>, mesh: Option<f32>, tree: Option<f32>) -> Self {
        Self {
            bias: bias.map_or(1.0, |b| b.clamp(0.5, 5.0)),
            mesh: mesh.map_or(1.0, |q| q.clamp(0.0, 1000.0) / 100.0),
            tree: tree.map_or(1.0, |q| q.max(0.0) / 100.0),
        }
    }

    /// Where level `index` of a distance component starts; `empty` = the level draws nothing.
    /// The deep-sea ×0.25 and far-camera player-distance terms are not modelled.
    pub fn threshold(&self, scaling: Scaling, index: usize, empty: bool, distance: f32) -> f32 {
        let (q, t) = (self.mesh, self.tree);
        let f = match scaling {
            Scaling::Mesh if empty || index >= 2 => q.max(1.0),
            Scaling::Mesh => q,
            Scaling::Renderer(_) if empty => q.max(1.0),
            Scaling::Renderer(floor) => {
                let f = q.max(floor);
                if index >= 2 { f.max(1.0) } else { f }
            }
            // Impostor states (runtime-only flag) would use max(0.5, t) too.
            Scaling::Tree if empty => t.max(0.5),
            Scaling::Tree if index >= 2 => t.max(1.0),
            Scaling::Tree => t,
            Scaling::Grow => q.max(1.0),
            Scaling::Fixed => 1.0,
            Scaling::Bias => return distance,
        };
        (f * distance).min(MAX_DISTANCE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user() -> LodSettings {
        LodSettings::from_convars(Some(1.0), Some(11.0), Some(103.0))
    }

    #[test]
    fn mesh_quality_moves_mesh_lod_one_but_never_shrinks_cull() {
        let s = user();
        // harbor_2 wall MeshLOD {1 m LOD0, 35 m LOD1, 300 m culled}: LOD1 from 3.85 m.
        assert!((s.threshold(Scaling::Mesh, 1, false, 35.0) - 3.85).abs() < 1e-4);
        assert_eq!(s.threshold(Scaling::Mesh, 2, true, 300.0), 300.0);
        assert_eq!(s.threshold(Scaling::Mesh, 2, false, 80.0), 80.0);
        assert_eq!(s.threshold(Scaling::Grow, 1, true, 50.0), 50.0);
        assert_eq!(s.threshold(Scaling::Fixed, 1, true, 50.0), 50.0);
        let high = LodSettings::from_convars(None, Some(200.0), None);
        assert_eq!(high.threshold(Scaling::Mesh, 1, false, 35.0), 70.0);
        assert_eq!(high.threshold(Scaling::Grow, 1, true, 120.0), 240.0);
        assert_eq!(high.threshold(Scaling::Grow, 1, true, 400.0), MAX_DISTANCE);
    }

    #[test]
    fn renderer_and_tree_floors() {
        let s = user();
        assert!((s.threshold(Scaling::Renderer(0.0), 1, false, 20.0) - 2.2).abs() < 1e-4);
        assert_eq!(s.threshold(Scaling::Renderer(0.5), 1, false, 20.0), 10.0);
        assert_eq!(s.threshold(Scaling::Renderer(0.5), 2, false, 20.0), 20.0);
        assert_eq!(s.threshold(Scaling::Renderer(0.0), 1, true, 20.0), 20.0);
        assert!((s.threshold(Scaling::Tree, 1, false, 100.0) - 103.0).abs() < 1e-3);
        let low = LodSettings::from_convars(None, None, Some(20.0));
        assert_eq!(low.threshold(Scaling::Tree, 1, false, 100.0), 20.0);
        assert_eq!(low.threshold(Scaling::Tree, 2, false, 100.0), 100.0);
        assert_eq!(low.threshold(Scaling::Tree, 1, true, 100.0), 50.0);
    }

    #[test]
    fn convars_clamp_like_the_client() {
        let s = LodSettings::from_convars(Some(0.1), Some(5000.0), None);
        assert_eq!((s.bias, s.mesh, s.tree), (0.5, 10.0, 1.0));
        assert_eq!(
            LodSettings::from_convars(None, None, None),
            LodSettings::default()
        );
    }
}
