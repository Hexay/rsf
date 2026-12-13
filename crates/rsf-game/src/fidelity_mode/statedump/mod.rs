//! `--dump-state <dir>`: with each fidelity frame, our render state at that moment as a
//! `source: "rsf"` state file (docs/client/STATE-DUMP.md) at `<dir>/rsf/<scene>.json`, for
//! `fidelity statediff` against the vanilla producers. Values come from what we upload
//! (`collect`); their vanilla names, sections and types from `names`.

mod collect;
mod names;

use super::Fidelity;
use super::passdump::FrameInputs;
use super::sun::SunClock;
use crate::material::MaterialInfos;
use crate::material::gpu::RustMaterial;
use crate::rrp::RrpInputs;
use crate::view::Sun;
use bevy::camera::visibility::RenderLayers;
use bevy::ecs::system::SystemParam;
use bevy::light::CascadeShadowConfig;
use bevy::prelude::*;
use fidelity::state::{SCHEMA, StateFile};
use names::Source;

type DrawItem = (
    Entity,
    &'static MeshMaterial3d<RustMaterial>,
    &'static InheritedVisibility,
    &'static ViewVisibility,
    Option<&'static RenderLayers>,
);

#[derive(SystemParam)]
pub struct StateDump<'w, 's> {
    fidelity: Res<'w, Fidelity>,
    time: Res<'w, Time<Real>>,
    infos: Res<'w, MaterialInfos>,
    materials: Res<'w, Assets<RustMaterial>>,
    images: Res<'w, Assets<Image>>,
    draws: Query<'w, 's, DrawItem>,
    probe_only: Option<Res<'w, crate::rrp::ProbeOnlyVisible>>,
    ocean: crate::water::dump::OceanScene<'w, 's>,
    rrp: Option<Res<'w, RrpInputs>>,
    sun: Query<'w, 's, (&'static GlobalTransform, &'static DirectionalLight, Option<&'static CascadeShadowConfig>), With<Sun>>,
    camera: Query<'w, 's, (&'static GlobalTransform, &'static Projection), With<Camera3d>>,
}

impl StateDump<'_, '_> {
    /// Writes `<dir>/rsf/<scene>.json` when `--dump-state` is on.
    pub fn write(&self, scene: &str, inputs: &FrameInputs, clock: &SunClock) {
        let Some(root) = &self.fidelity.dump_state else { return };
        let mut f = StateFile {
            schema: SCHEMA,
            source: "rsf".into(),
            build: rsf_assets::install::client_build().unwrap_or_default(),
            scene: scene.into(),
            t_ms: self.time.elapsed().as_millis() as u64,
            ..Default::default()
        };
        let frame = inputs.values(clock).into_iter().map(|(k, v)| (k.to_string(), v)).collect();
        names::place(&mut f, &frame, Source::Frame);
        if let Some(clouds) = inputs.cloud_globals() {
            names::place(&mut f, clouds, Source::Clouds);
            if let Some(blend) = clouds.get("_LerpT") {
                f.objects.insert("Climate".into(), names::objects::climate(blend[0]));
            }
        }
        self.collect_scene(&mut f, inputs, clock);
        f.materials = self.collect_materials();
        // Parsed by tools/client-gate.sh (statediff `fallback_draws`).
        // and by `shader-oracle pass-census --runs` (the per-shader lines).
        let by_shader = self.fallback_draws();
        let [fallback, translated, forward] = by_shader.values().fold([0; 3], |t, c| [t[0] + c[0], t[1] + c[1], t[2] + c[2]]);
        println!("fidelity: {scene}: fallback draws {fallback}, translated draws {translated}, forward draws {forward}");
        for (shader, [fallback, translated, forward]) in &by_shader {
            println!("fidelity: {scene}: shader {shader}: fallback {fallback}, translated {translated}, forward {forward}");
        }
        let path = StateFile::path(root, &f.source, scene);
        match f.write(&path) {
            Ok(()) => println!("fidelity: {}", path.display()),
            Err(e) => warn!("fidelity: {}: {e}", path.display()),
        }
    }
}
