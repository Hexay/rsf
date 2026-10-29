//! `RSF_PROBE_DUMP=<dir>`: every `DUMP_EVERY` frames the six face images are read back raw
//! (Rgba16Float, rows top-first, camera-mirrored as rendered) into
//! `<dir>/<x>_<y>_<z>/face<f>.bin`, named by the Bevy eye position, for comparing against
//! vanilla's captured probe.

use super::{MainCamera, ProbeTargets};
use bevy::prelude::*;
use bevy::render::gpu_readback::{ReadbackComplete, ReadbackOnce};
use std::path::PathBuf;

const DUMP_EVERY: u32 = 30;

pub fn dump_faces(
    mut commands: Commands,
    targets: Res<ProbeTargets>,
    main: Query<&Transform, MainCamera>,
    mut frame: Local<u32>,
) {
    let Ok(dir) = std::env::var("RSF_PROBE_DUMP") else {
        return;
    };
    *frame += 1;
    let Ok(eye) = main.single().map(|t| t.translation.round()) else {
        return;
    };
    if !frame.is_multiple_of(DUMP_EVERY) {
        return;
    }
    let dir = PathBuf::from(dir).join(format!("{}_{}_{}", eye.x, eye.y, eye.z));
    let _ = std::fs::create_dir_all(&dir);
    for (f, handle) in targets.faces.iter().enumerate() {
        let path = dir.join(format!("face{f}.bin"));
        commands
            .spawn(ReadbackOnce::texture(handle.clone()))
            .observe(move |ev: On<ReadbackComplete>| {
                if let Err(e) = std::fs::write(&path, &ev.data) {
                    warn!("probe: {}: {e}", path.display());
                }
            });
    }
}
