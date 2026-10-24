//! `--watch`: rsf-game's shader modules are embedded at compile time (`embedded://rsf_game/<file>`
//! under fixed handles). This re-reads a module from `assets/shaders/<file>` when the file changes
//! and re-inserts it under the same handle; Bevy then recompiles every pipeline using it, so a
//! shader edit needs neither a rebuild nor a restart.

use bevy::asset::AssetId;
use bevy::prelude::*;
use bevy::shader::Shader;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const PREFIX: &str = "embedded://rsf_game/";
/// The source tree's copy: the watch is a development mode run from this checkout.
const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/shaders");
const POLL_SECS: f32 = 0.2;

struct Watched {
    id: AssetId<Shader>,
    name: String,
    path: PathBuf,
    modified: Option<SystemTime>,
}

#[derive(Resource, Default)]
struct ShaderReload {
    files: Vec<Watched>,
    seen_assets: usize,
    next_poll: f32,
}

pub struct ShaderReloadPlugin;

impl Plugin for ShaderReloadPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ShaderReload>()
            .add_systems(Update, reload_changed_shaders);
    }
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

fn reload_changed_shaders(
    time: Res<Time<Real>>,
    mut st: ResMut<ShaderReload>,
    mut shaders: ResMut<Assets<Shader>>,
) {
    let now = time.elapsed_secs();
    if now < st.next_poll {
        return;
    }
    st.next_poll = now + POLL_SECS;
    // Plugins register their modules at different times: rescan whenever the set grows.
    if shaders.len() != st.seen_assets {
        st.seen_assets = shaders.len();
        let known: Vec<AssetId<Shader>> = st.files.iter().map(|w| w.id).collect();
        let new: Vec<Watched> = shaders
            .iter()
            .filter(|(id, _)| !known.contains(id))
            .filter_map(|(id, s)| {
                let name = s.path.strip_prefix(PREFIX)?.to_string();
                let path = Path::new(DIR).join(&name);
                let modified = modified(&path);
                modified.is_some().then_some(Watched { id, name, path, modified })
            })
            .collect();
        if !new.is_empty() {
            st.files.extend(new);
            info!("watch: {} shader modules in {DIR}", st.files.len());
        }
    }
    for w in &mut st.files {
        let m = modified(&w.path);
        if m == w.modified {
            continue;
        }
        w.modified = m;
        let source = match std::fs::read_to_string(&w.path) {
            Ok(s) => s,
            Err(e) => {
                warn!("watch: {}: {e}", w.path.display());
                continue;
            }
        };
        let path = format!("{PREFIX}{}", w.name);
        let shader = if w.name.ends_with(".wgsl") {
            Shader::from_wgsl(source, path)
        } else {
            Shader::from_wesl(source, path)
        };
        if shaders.insert(w.id, shader).is_ok() {
            info!("watch: reloaded {}", w.name);
        }
    }
}
