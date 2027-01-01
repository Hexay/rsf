//! The map's static colliders as tile-build sources, indexed once at boot: each placement's kept
//! parts in `GamePhysics.OverlapBounds` mask 1629585665 (`DoInitialWorkOnMainThread`), plus the
//! world-generation meshes and the Prevent_Building monument volumes that force hi-res.

use rsf_nav::build::tile::{Mat4, MeshData, Shape};
use rsf_physics::library::{ColliderLibrary, Part, PartShape, Trs};
use rsf_physics::mesh::TriMesh;

use super::matrix;

/// `BackgroundTileBuilder.DoInitialWorkOnMainThread`'s overlap mask.
pub const OVERLAP_MASK: i32 = 1629585665;
/// Layer 29 (Prevent_Building) is overlapped but never a source.
const SOURCE_MASK: i32 = OVERLAP_MASK & !0x2000_0000;

pub type Aabb = ([f32; 3], [f32; 3]);

/// A collider mesh as `MeshCache` holds it.
pub struct Mesh<'a>(pub &'a TriMesh);

impl MeshData for Mesh<'_> {
    fn vertex_count(&self) -> usize {
        self.0.vertices().len()
    }
    fn vertex(&self, i: usize) -> [f32; 3] {
        let v = self.0.vertices()[i];
        [v.x, v.y, v.z]
    }
    fn triangle_count(&self) -> usize {
        self.0.triangle_count()
    }
    fn triangle(&self, i: usize) -> [u32; 3] {
        self.0.triangle_indices(i as u32)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Mesh(u32),
    Box([f32; 3]),
}

/// A sphere's or capsule's own geometry for the overlap's narrow phase (its source is a box).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Round {
    No,
    /// World segment ends (equal for a sphere) and radius.
    Swept([f32; 3], [f32; 3], f32),
}

/// One collider a tile's overlap can find.
#[derive(Debug, Clone, Copy)]
pub struct Item {
    pub aabb: Aabb,
    pub kind: Kind,
    pub m: Mat4,
    pub round: Round,
    /// A Prevent_Building collider with a monument tag: never a source, the tile builds hi-res.
    pub hi_res: bool,
    /// Under a `RustNavmeshModifierVolume`: its triangles are area 62 (`modvol`).
    pub unwalkable: bool,
}

impl Item {
    /// The shape bounds' centre in `m`'s target space (`modvol`'s key, door collider matching).
    pub fn centre(&self, lib: &ColliderLibrary) -> [f32; 3] {
        let local = match self.kind {
            Kind::Mesh(i) => mesh_bounds(lib, i).map_or([0.0; 3], |(lo, hi)| std::array::from_fn(|k| (lo[k] + hi[k]) * 0.5)),
            Kind::Box(_) => [0.0; 3],
        };
        let p = rsf_nav::build::tile::mul_point(&self.m, local);
        [p.x, p.y, p.z]
    }

    pub fn shape<'a>(&self, meshes: &'a [Mesh<'a>]) -> Option<Shape<'a>> {
        match self.kind {
            Kind::Mesh(i) => meshes.get(i as usize).map(|m| Shape::Mesh(m as &dyn MeshData)),
            Kind::Box(size) => Some(Shape::Box { size }),
        }
    }
}

pub fn overlaps(a: &Aabb, b: &Aabb) -> bool {
    (0..3).all(|i| a.0[i] <= b.1[i] && a.1[i] >= b.0[i])
}

fn mesh_bounds(lib: &ColliderLibrary, i: u32) -> Option<Aabb> {
    let b = lib.meshes().get(i as usize)?.local_bounds();
    Some(([b.min.x, b.min.y, b.min.z], [b.max.x, b.max.y, b.max.z]))
}

/// `part` at `root` as (kind, transform, world AABB); `None` for an unknown mesh.
fn posed(lib: &ColliderLibrary, part: &Part, root: &Trs, hi_res: bool) -> Option<Item> {
    let m = matrix::chain(root, &part.chain);
    let round = matrix::round(&part.shape, &m);
    let (kind, m, local) = match part.shape {
        PartShape::Mesh { mesh, .. } => (Kind::Mesh(mesh), m, mesh_bounds(lib, mesh)?),
        _ => {
            let (size, m) = matrix::primitive(&part.shape, &m)?;
            (Kind::Box(size), m, matrix::half_box(size))
        }
    };
    Some(Item { aabb: matrix::world_aabb(&m, local), kind, m, round, hi_res, unwalkable: false })
}

/// The part as a source item at `root`; `None` off the source mask.
pub fn item(lib: &ColliderLibrary, part: &Part, root: &Trs) -> Option<Item> {
    (SOURCE_MASK & (1 << part.layer) != 0).then(|| posed(lib, part, root, false)).flatten()
}

/// The map's tile-build inputs.
pub struct Index {
    pub items: Vec<Item>,
    /// `RustNavigation.tunnelRegions`: per "Dungeon" placement, its non-Prevent_Building colliders'
    /// bounds (`DungeonNavmesh.RegisterTunnelRegions`).
    pub tunnels: Vec<Aabb>,
    pub vols: super::modvol::ModVols,
}

impl Index {
    /// port: Rust.Ai.Gen2.Nav.RustNavigation.IsInTunnelRegion
    #[crate::probe::hit]
    pub fn in_tunnel(&self, b: &Aabb) -> bool {
        self.tunnels.iter().any(|t| t.0[0] <= b.1[0] && t.1[0] >= b.0[0] && t.0[2] <= b.1[2] && t.1[2] >= b.0[2])
    }
}

pub(super) fn union(a: Aabb, b: Aabb) -> Aabb {
    (std::array::from_fn(|i| a.0[i].min(b.0[i])), std::array::from_fn(|i| a.1[i].max(b.1[i])))
}

fn encapsulate(a: Option<Aabb>, b: Aabb) -> Aabb {
    a.map_or(b, |a| union(a, b))
}

/// Every map static, world-generation mesh and monument Prevent_Building volume. `skip(prefab)`
/// drops a placement's colliders (tree entities: `TreeEntity.IncludeInNavmesh` false).
pub fn index(map: &rsf_map::Map, lib: &ColliderLibrary, vols: super::modvol::ModVols, skip: impl Fn(u32) -> bool) -> Index {
    let (mut out, mut tunnels) = (Vec::new(), Vec::new());
    let (placements, _) = rsf_physics::map_placements(map, lib);
    for (p, src) in placements.iter().zip(&map.world.prefabs) {
        if src.category == "Dungeon" {
            let root = Trs { position: p.position, rotation: p.rotation, scale: p.scale };
            let parts = lib.prefab(p.id).unwrap_or_default().iter().filter(|q| q.layer != 29);
            let foot = parts.filter_map(|q| posed(lib, q, &root, false)).fold(None, |a, i| Some(encapsulate(a, i.aabb)));
            tunnels.extend(foot);
        }
        if skip(p.id) {
            continue;
        }
        let root = Trs { position: p.position, rotation: p.rotation, scale: p.scale };
        let stored = Trs { rotation: rsf_physics::math::unity::normalize_on_store(p.rotation), ..root };
        let mut k = 0;
        for part in lib.prefab(p.id).unwrap_or_default() {
            if lib.place_part(part, &stored, None).is_none() {
                continue;
            }
            let kept = p.keeps(k);
            k += 1;
            out.extend(item(lib, part, &root).filter(|_| kept));
        }
        for (part, _) in lib.variant_parts(p.id, &p.woken) {
            if lib.place_part(part, &stored, None).is_some() {
                out.extend(item(lib, part, &root));
            }
        }
        for (part, _) in lib.prevent(p.id).iter().filter(|(_, monument)| !monument.is_empty()) {
            out.extend(posed(lib, part, &root, true));
        }
    }
    let key = rsf_physics::library::map_key(map);
    for w in lib.world_parts().iter().filter(|w| w.map == key) {
        out.extend(item(lib, &w.part, &w.root));
    }
    for i in out.iter_mut().filter(|i| !i.hi_res) {
        i.unwalkable = vols.static_hit(i.centre(lib));
    }
    Index { items: out, tunnels, vols }
}
