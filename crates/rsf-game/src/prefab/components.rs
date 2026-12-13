//! The non-geometry components a walk records: Rust's LOD scripts, Unity's LODGroup, the
//! scripts that instantiate a nested prefab, and `NPCAnimController`. Fields are read (generic
//! reader) only for those.

use super::Nested;
use super::walk::{FoundLod, Walker};
use rsf_assets::lod;
use rsf_assets::{Located, behaviour};

/// Client scripts that switch a flare's renderer and feed its shader per renderer (coverage
/// queries, distance): not ported, so their draws stay off. docs/client/MATERIALS-XLATE.md § Flares.
const FLARE_SCRIPTS: [&str; 2] = ["CoverageQueryFlare", "DistanceFlareLOD"];
pub(super) const FLARE_SKIP: &str = "flare script not ported";

impl Walker<'_> {
    /// Records a LOD component or a nested-prefab reference; other scripts are ignored.
    pub(super) fn record_behaviour(&mut self, loc: Located<'static>, node: usize) {
        let Some(script) = self.st.script(loc) else {
            return;
        };
        if FLARE_SCRIPTS.contains(&&*script) {
            self.flare_nodes.insert(node);
            return;
        }
        let biome = &*script == "BiomeVisuals";
        let npc = &*script == "Rust.Ai.Gen2.NPCAnimController";
        let wanted = biome
            || npc
            || lod::SCRIPTS.contains(&&*script)
            || lod::NESTED.iter().any(|(s, _)| **s == *script);
        if !wanted {
            return;
        }
        let v = match behaviour::fields(self.st.db.res, loc) {
            Ok(v) => v,
            Err(e) => {
                self.def.warnings.push(format!("{script}: {e}"));
                return;
            }
        };
        if biome {
            self.record_biome_visuals(loc, node, &v);
        } else if npc {
            self.def.npc_anim = Some(super::animator::NpcAnim::read(&v));
        } else if let Some(lod) = lod::read(&script, &v) {
            self.found.push(FoundLod {
                key: (loc.section, loc.object.path_id),
                node,
                section: loc.section,
                lod,
            });
        } else if let Some(guid) = lod::nested_guid(&script, &v) {
            match self.st.db.catalog.guid_path(&guid) {
                Some(path) => self.def.nested.push(Nested { node, path }),
                None => self
                    .def
                    .warnings
                    .push(format!("{script}: guid {guid} names no prefab")),
            }
        }
    }

    pub(super) fn record_lod_group(&mut self, loc: Located<'static>, node: usize) {
        let lod = self
            .st
            .db
            .res
            .section(loc.section)
            .and_then(|s| s.read(loc.object))
            .ok()
            .and_then(|v| lod::read_group(&v));
        if let Some(lod) = lod {
            self.found.push(FoundLod {
                key: (loc.section, loc.object.path_id),
                node,
                section: loc.section,
                lod,
            });
        }
    }
}
