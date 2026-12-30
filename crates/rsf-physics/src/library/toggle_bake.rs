//! Bakes the `.togl` sidecar (`toggled_parts`) for an existing library: the targets from truth `components.json`, their
//! hierarchy from the bundles. A prefab whose walk doesn't give the library's own parts, one for one, is refused.

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::PathBuf;

use rsf_assets::builtin::BuiltinMesh;
use rsf_assets::{Library, Value};

use super::codec::bad;
use super::components::{CLASS_RECT_TRANSFORM, CLASS_TRANSFORM, trs};
use super::mesh_cache::MeshCache;
use super::toggled_parts::{ToggledNode, ToggledParts};
use super::walk::{RawKind, RawPart, Site, Skipped, Sources};
use super::{ColliderLibrary, Part, PartShape, Trs};

pub struct ToggleInput<'a> {
    pub library: &'a ColliderLibrary,
    pub bundles: &'a [PathBuf],
    pub builtin_meshes: &'a [BuiltinMesh],
    /// Truth `components.json`.
    pub components: &'a str,
}

/// Per prefab id, its path and the GameObjects its root's server-side toggles `SetActive`.
fn targets(text: &str) -> io::Result<Vec<(u32, String, Vec<String>)>> {
    let v: serde_json::Value = serde_json::from_str(text).map_err(|e| bad(&format!("components.json: {e}")))?;
    let mut out = Vec::new();
    for p in v["prefabs"].as_array().ok_or_else(|| bad("components.json: no prefabs"))? {
        let mut paths: Vec<String> = Vec::new();
        // SendOnSendNetworkUpdate reaches the root's components only
        let toggles = p["components"].as_array().into_iter().flatten().filter(|c| {
            c["$type"].as_str().is_some_and(|t| t.starts_with("EntityFlag_")) && c["runServerside"] == true && c["$path"] == ""
        });
        for call in toggles.flat_map(|c| ["$onFlagEnabled", "$onFlagDisabled"].map(|k| &c[k])).filter_map(|l| l.as_array()).flatten() {
            if call["type"] == "GameObject"
                && call["method"] == "SetActive"
                && let Some(path) = call["path"].as_str().filter(|path| !path.is_empty() && !paths.iter().any(|x| x == path))
            {
                paths.push(path.to_owned());
            }
        }
        if let (Some(id), Some(path), false) = (p["prefabID"].as_u64(), p["path"].as_str(), paths.is_empty()) {
            out.push((id as u32, path.to_lowercase(), paths));
        }
    }
    Ok(out)
}

/// The GameObject at `path` below `root`, the local TRS chain down to it, and whether all of it is active.
fn find(sources: &Sources<'_>, root: Site, path: &str) -> Option<(Site, Vec<Trs>, bool)> {
    let transform = |go: Site| {
        let (_, v) = sources.read(go)?;
        v.get("m_Component").and_then(Value::as_array)?.iter().find_map(|c| match c.get("component") {
            Some(Value::Pptr(0, id)) => sources.read(root.with_path_id(*id)).filter(|(class, _)| matches!(*class, CLASS_TRANSFORM | CLASS_RECT_TRANSFORM)),
            _ => None,
        })
    };
    let (mut at, mut chain, mut active) = (root, Vec::new(), true);
    for name in path.split('/') {
        let (_, t) = transform(at)?;
        let mut named = t.get("m_Children").and_then(Value::as_array)?.iter().filter_map(|c| {
            let Value::Pptr(0, id) = c else { return None };
            match sources.read(root.with_path_id(*id))?.1.get("m_GameObject") {
                Some(Value::Pptr(0, go)) => Some(root.with_path_id(*go)).filter(|&go| sources.name(go) == name),
                _ => None,
            }
        });
        at = named.next()?;
        if named.next().is_some() {
            return None;
        }
        chain.push(trs(&transform(at)?.1));
        active &= sources.read(at)?.1.get("m_IsActive").and_then(Value::as_i64).unwrap_or(1) != 0;
    }
    Some((at, chain, active))
}

/// Whether a walked solid is this library part, but for its mesh's index.
fn same(raw: &RawPart, part: &Part) -> bool {
    let shape = match (&raw.shape, &part.shape) {
        (PartShape::Mesh { convex: a, .. }, PartShape::Mesh { convex: b, .. }) => a == b,
        (a, b) => a == b,
    };
    shape && raw.layer == part.layer && raw.exclude_layers == part.exclude_layers && raw.chain == part.chain
}

struct Bake<'a> {
    sources: Sources<'a>,
    index: HashMap<Site, Option<u32>>,
    meshes: Vec<std::sync::Arc<crate::mesh::TriMesh>>,
}

impl Bake<'_> {
    /// The solids under `root`, itself taken as active.
    fn solids(&self, root: Site) -> Vec<RawPart> {
        let (parts, _, _) = self.sources.walk(root, &mut Skipped::default());
        parts.into_iter().filter(|p| p.kind == RawKind::Solid).collect()
    }

    fn part(&mut self, chain: &[Trs], raw: RawPart) -> Option<Part> {
        let shape = match (raw.shape, raw.mesh) {
            (PartShape::Mesh { convex, .. }, Some(site)) => {
                let mesh = MeshCache { index: &mut self.index, meshes: &mut self.meshes }.get(&self.sources, site)?;
                PartShape::Mesh { mesh, convex }
            }
            (shape, _) => shape,
        };
        Some(Part { layer: raw.layer, exclude_layers: raw.exclude_layers, chain: chain.iter().copied().chain(raw.chain).collect(), shape })
    }

    fn node(&mut self, root: Site, solids: &[RawPart], path: &str) -> Result<ToggledNode, String> {
        let (site, chain, active) = find(&self.sources, root, path).ok_or_else(|| format!("{path}: not one GameObject"))?;
        let under = |raw: &RawPart| {
            let names: Vec<&str> = raw.key.0.iter().map(|l| l.0.as_str()).collect();
            names.join("/").strip_prefix(path).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        };
        let parts = solids.iter().enumerate().filter(|(_, r)| under(r)).map(|(i, _)| i as u32).collect();
        let asleep = if active { Vec::new() } else { self.solids(site) };
        let asleep = asleep.into_iter().map(|raw| self.part(&chain, raw).ok_or_else(|| format!("{path}: a broken mesh"))).collect::<Result<_, _>>()?;
        Ok(ToggledNode { path: path.to_owned(), active, parts, asleep })
    }
}

/// The sidecar, and a line per prefab: what it holds, or why it is refused.
pub fn bake_toggles(input: &ToggleInput) -> io::Result<(ToggledParts, Vec<String>)> {
    let targets = targets(input.components)?;
    let wanted: HashSet<String> = targets.iter().map(|t| t.1.clone()).collect();
    let lib = Library::open_files(input.bundles)?;
    let sources = Sources::parse_all(&lib, input.builtin_meshes);
    let by_name = sources.index_names(&wanted);
    let mut bake = Bake { sources, index: HashMap::new(), meshes: Vec::new() };
    let (mut nodes, mut lines) = (HashMap::new(), Vec::new());
    for (id, name, paths) in targets {
        let Some(parts) = input.library.prefab(id) else { continue };
        let site = by_name.get(&name).into_iter().flatten().find_map(|&site| {
            let solids = bake.solids(site);
            (solids.len() == parts.len() && solids.iter().zip(parts).all(|(r, p)| same(r, p))).then_some((site, solids))
        });
        let Some((site, solids)) = site else {
            lines.push(format!("{id} {name}: REFUSED, the bundles' parts are not the library's"));
            continue;
        };
        let found: Result<Vec<ToggledNode>, String> = paths.iter().map(|p| bake.node(site, &solids, p)).collect();
        let list = found.map(|l| l.into_iter().filter(|n| !n.parts.is_empty() || !n.asleep.is_empty()).collect::<Vec<_>>());
        match list {
            Err(e) => lines.push(format!("{id} {name}: REFUSED, {e}")),
            Ok(l) if l.is_empty() => {}
            Ok(l) if l.iter().any(|a| l.iter().any(|b| b.path.strip_prefix(&a.path).is_some_and(|r| r.starts_with('/')))) => {
                lines.push(format!("{id} {name}: REFUSED, one target inside another"));
            }
            Ok(l) => {
                let each: Vec<String> = l.iter().map(|n| format!("{} ({}) {:?} +{}", n.path, if n.active { "on" } else { "off" }, n.parts, n.asleep.len())).collect();
                lines.push(format!("{id} {name}: {}", each.join("; ")));
                nodes.insert(id, l);
            }
        }
    }
    Ok((ToggledParts { nodes, meshes: bake.meshes }, lines))
}
