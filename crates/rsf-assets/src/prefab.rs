//! Walking a prefab's GameObject hierarchy to the meshes it draws. Geometry hangs off child
//! GameObjects (one subtree per LOD level), so this is a traversal composing Transforms.
//! Mesh PPtrs usually point into another file (non-zero fileID) and are returned unresolved.

use crate::object::{self, AssetRef, Value};
use crate::serialized::{
    CLASS_MESHCOLLIDER, CLASS_MESHFILTER, CLASS_MESHRENDERER, CLASS_TRANSFORM, Object,
    SerializedFile,
};
use crate::transform::{IDENTITY, multiply, trs, xyz, xyzw};
use std::collections::{BTreeMap, BTreeSet};

/// Which component's `m_Mesh` a walk collects: the render LOD ladder or the physics hull.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Harvest {
    Meshes,
    Colliders,
}

impl Harvest {
    fn class(self) -> i32 {
        match self {
            Harvest::Meshes => CLASS_MESHFILTER,
            Harvest::Colliders => CLASS_MESHCOLLIDER,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Part {
    pub name: String,
    pub mesh: AssetRef,
    /// The owning GameObject's `m_Layer`.
    pub layer: i32,
    /// One per submesh; empty on collision-only parts.
    pub materials: Vec<AssetRef>,
    /// Depth below the prefab root.
    pub depth: usize,
    /// Root-relative, column-major, Unity coordinates; the full parent chain is composed in
    /// (a TRS triple can't express shear under non-uniform parent scale).
    pub matrix: [f32; 16],
}

/// Path id -> position in `sf.objects`.
pub fn index(sf: &SerializedFile) -> BTreeMap<i64, usize> {
    sf.objects
        .iter()
        .enumerate()
        .map(|(i, o)| (o.path_id, i))
        .collect()
}

#[derive(Debug, Default)]
pub struct Trace {
    pub visited: usize,
    pub classes: BTreeMap<i32, usize>,
    pub children_seen: usize,
}

struct Walk<'a> {
    data: &'a [u8],
    sf: &'a SerializedFile,
    by_id: &'a BTreeMap<i64, usize>,
}

impl<'a> Walk<'a> {
    fn at(&self, id: i64) -> Option<&'a Object> {
        self.sf.objects.get(*self.by_id.get(&id)?)
    }

    fn read(&self, o: &Object) -> Option<Value<'a>> {
        object::read(self.data, self.sf, o).ok()
    }

    /// A GameObject's local components, as (class id, object).
    fn components(&self, go: &Value<'_>) -> Vec<(i32, &'a Object)> {
        let list = go
            .get("m_Component")
            .and_then(Value::as_array)
            .unwrap_or(&[]);
        list.iter()
            .filter_map(|e| match e.get("component") {
                Some(Value::Pptr(0, id)) => self.at(*id).map(|o| (o.class_id, o)),
                _ => None,
            })
            .collect()
    }

    fn child_gameobject(&self, transform: i64) -> Option<i64> {
        match self.read(self.at(transform)?)?.get("m_GameObject") {
            Some(Value::Pptr(0, id)) => Some(*id),
            _ => None,
        }
    }
}

/// Every mesh under `root` (a GameObject path id in `sf`); `data` is the serialized file.
pub fn collect(
    data: &[u8],
    sf: &SerializedFile,
    by_id: &BTreeMap<i64, usize>,
    root: i64,
    max_depth: usize,
    trace: &mut Trace,
    harvest: Harvest,
) -> Vec<Part> {
    let w = Walk { data, sf, by_id };
    let mut out = Vec::new();
    let mut stack = vec![(root, 0usize, IDENTITY)];
    let mut seen = BTreeSet::new();

    while let Some((id, depth, inherited)) = stack.pop() {
        if depth > max_depth || !seen.insert(id) {
            continue;
        }
        let Some(v) = w.at(id).and_then(|go| w.read(go)) else {
            continue;
        };
        let name = v
            .get("m_Name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let layer = v.get("m_Layer").and_then(Value::as_i64).unwrap_or(0) as i32;
        let parts = w.components(&v);
        trace.visited += 1;
        for (class, _) in &parts {
            *trace.classes.entry(*class).or_default() += 1;
        }
        let (wr, list) = (&w, &parts);
        let of_class = move |class: i32| {
            list.iter()
                .filter(move |(c, _)| *c == class)
                .filter_map(move |(_, o)| wr.read(o))
        };

        let mut matrix = inherited;
        for t in of_class(CLASS_TRANSFORM) {
            let local = trs(
                xyz(t.get("m_LocalPosition")),
                xyzw(t.get("m_LocalRotation")),
                xyz(t.get("m_LocalScale")),
            );
            matrix = multiply(&inherited, &local);
            let kids = t.get("m_Children").and_then(Value::as_array).unwrap_or(&[]);
            trace.children_seen += kids.len();
            for child in kids {
                let Value::Pptr(0, child_id) = child else {
                    continue;
                };
                if let Some(go) = w.child_gameobject(*child_id) {
                    stack.push((go, depth + 1, matrix));
                }
            }
        }

        // `m_Enabled` is ignored: Rust ships LOD renderers disabled and enables one at runtime.
        let materials: Vec<AssetRef> = of_class(CLASS_MESHRENDERER)
            .flat_map(|r| {
                let list = r
                    .get("m_Materials")
                    .and_then(Value::as_array)
                    .unwrap_or(&[]);
                list.iter()
                    .filter_map(Value::as_asset_ref)
                    .collect::<Vec<_>>()
            })
            .collect();

        for c in of_class(harvest.class()) {
            // Triggers aren't surfaces for physics queries.
            if harvest == Harvest::Colliders
                && c.get("m_IsTrigger").and_then(Value::as_i64).unwrap_or(0) != 0
            {
                continue;
            }
            if let Some(mesh) = c.get("m_Mesh").and_then(Value::as_asset_ref) {
                out.push(Part {
                    name: name.clone(),
                    mesh,
                    layer,
                    materials: materials.clone(),
                    depth,
                    matrix,
                });
            }
        }
    }
    out
}
