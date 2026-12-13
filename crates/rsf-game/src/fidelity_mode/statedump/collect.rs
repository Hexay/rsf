//! Reads our render state out of the ECS (the values, in our terms) and hands it to `names`.

use super::StateDump;
use super::names::{self, Source, objects};
use crate::convert;
use crate::fidelity_mode::passdump::FrameInputs;
use crate::fidelity_mode::sun::SunClock;
use crate::material::ext::flag::{XLATE_DRAWN, XLATE_FORWARD_DRAWN};
use crate::material::gpu::RustMaterial;
use crate::material::surface::Family;
use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;
use fidelity::state::{Material, StateFile, Texture};
use std::collections::HashMap;

impl StateDump<'_, '_> {
    /// Ocean and RRP globals, the sun light, RenderSettings and the C# objects.
    pub(super) fn collect_scene(&self, f: &mut StateFile, inputs: &FrameInputs, clock: &SunClock) {
        if let Some(o) = self.ocean.describe() {
            names::place(f, &o.globals, Source::Frame);
        }
        if let Some(r) = &self.rrp {
            let p = &r.params;
            let a = |v: Vec4| v.to_array();
            names::rrp(f, a(p.sun_dir), a(p.sun_color), a(p.misc), a(p.shadow_fade));
        }
        let mut quality = objects::QualityState {
            shadow_distance: None,
            shadow_cascades: None,
            msaa: self.fidelity.game.msaa,
        };
        let sun = self.sun.single().ok();
        if let Some((_, _, Some(cascades))) = sun {
            quality.shadow_distance = cascades.bounds.last().copied();
            quality.shadow_cascades = Some(cascades.bounds.len());
        }
        f.objects.insert("QualitySettings".into(), objects::quality(&quality));
        if let Ok((t, Projection::Perspective(p))) = self.camera.single() {
            let (_, rot, pos) = t.to_scale_rotation_translation();
            let run = &self.fidelity.run;
            let cam = objects::CameraState {
                fov_v: p.fov.to_degrees(),
                near: p.near,
                far: p.far,
                aspect: p.aspect_ratio,
                size: [run.width, run.height],
                position: convert::position(pos.to_array()),
                rotation: convert::rotation(rot.to_array()).to_array(),
            };
            f.objects.insert("Camera".into(), objects::camera(&cam));
            names::xlate(f, (run.width as f32, run.height as f32)); // as-ok: render size
        }
        let Some(now) = inputs.sky() else { return };
        let frame = &now.frame;
        f.objects.insert("TOD_Sky".into(), objects::tod_sky(frame, clock));
        f.render_settings = objects::render_settings(frame);
        if let Some((t, light, _)) = sun {
            let (_, rot, _) = t.to_scale_rotation_translation();
            let rotation = convert::rotation(rot.to_array()).to_array();
            f.lights.push(objects::sun_light(frame, rotation, light.illuminance));
        }
    }

    /// The material of every camera-visible draw.
    fn visible_draws(&self) -> impl Iterator<Item = AssetId<RustMaterial>> + '_ {
        let probe_only = self.probe_only.as_deref();
        self.draws.iter().filter_map(move |(e, m, inherited, view, layers)| {
            let camera_layer = layers.is_none_or(|l| l.intersects(&RenderLayers::layer(0)));
            let visible = view.get() && !crate::rrp::ProbeOnlyVisible::contains(probe_only, e);
            (inherited.get() && visible && camera_layer).then(|| m.0.id())
        })
    }

    /// Camera-visible draws of fallback-mapped materials per shader: drawn by our fallback
    /// mapping, by the shader's translated DEFERRED pass, by its translated forward pass.
    pub(super) fn fallback_draws(&self) -> std::collections::BTreeMap<String, [usize; 3]> {
        let mut by_shader = std::collections::BTreeMap::new();
        for id in self.visible_draws() {
            let (Some(info), Some(mat)) = (self.infos.0.get(&id), self.materials.get(id)) else {
                continue;
            };
            if info.family != Family::Fallback {
                continue;
            }
            let flags = mat.extension.params.flags2;
            let count: &mut [usize; 3] = by_shader.entry(info.shader.clone()).or_default();
            count[if flags & XLATE_DRAWN != 0 { 1 } else if flags & XLATE_FORWARD_DRAWN != 0 { 2 } else { 0 }] += 1;
        }
        by_shader
    }

    /// Every material a camera-visible draw renders, once, sorted by name.
    pub(super) fn collect_materials(&self) -> Vec<Material> {
        let mut seen = HashMap::new();
        for id in self.visible_draws() {
            if seen.contains_key(&id) {
                continue;
            }
            let (Some(info), Some(mat)) = (self.infos.0.get(&id), self.materials.get(id)) else {
                continue;
            };
            seen.insert(id, names::material::material(info, mat, &|h| self.texture(h)));
        }
        // Distinct materials can share (name, shader) (LOD variants): their full text breaks the
        // tie, else HashMap order makes the file and statediff's pairing vary run to run.
        let mut out: Vec<(String, Material)> =
            seen.into_values().map(|m| (serde_json::to_string(&m).unwrap_or_default(), m)).collect();
        out.sort_by(|(ta, a), (tb, b)| (&a.name, &a.shader, ta).cmp(&(&b.name, &b.shader, tb)));
        out.into_iter().map(|(_, m)| m).collect()
    }

    fn texture(&self, h: &Handle<Image>) -> Option<Texture> {
        let img = self.images.get(h)?;
        let layers = img.texture_descriptor.size.depth_or_array_layers;
        Some(Texture {
            name: None,
            width: img.width(),
            height: img.height(),
            format: Some(format!("{:?}", img.texture_descriptor.format)),
            dim: Some(if layers > 1 { "2d_array" } else { "2d" }.into()),
        })
    }
}
