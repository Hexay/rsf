//! DropOracle's answers as data (tools/truth/src/DropOracle.cs, DropWorld.cs, DropPile.cs).

use std::collections::BTreeMap;

#[derive(Debug, Default)]
pub struct Answers {
    pub settings: BTreeMap<String, String>,
    pub cases: Vec<Case>,
}

#[derive(Debug, Default)]
pub struct Case {
    pub name: String,
    pub body_spec: String,
    pub ground_spec: String,
    pub prefab: String,
    pub ground: Ground,
    pub body: BodyDump,
    pub colliders: Vec<Collider>,
    pub states: Vec<[f32; 13]>,
    pub sleeping: Vec<bool>,
    /// `world@x,z` cases (DropWorld.cs): the collider under the drop and its dump.
    pub surface: Option<Surface>,
    pub terrain: Option<TerrainDump>,
    pub surface_collider: Option<Collider>,
    /// (type, name, layer, bounds min/max) of every solid collider within 4 m.
    pub near: Vec<(String, String, u32, [f32; 6])>,
    /// The same colliders in full (`ncol`), with the entity that owns each, if any.
    pub ncol: Vec<(Option<Owner>, Collider)>,
    /// Per `ncol`, when dumped (`nrb`): (has an attachedRigidbody, it is kinematic).
    pub ncol_rb: Vec<(bool, bool)>,
    /// The pile's other bodies (DropPile.cs), in spawn-line order.
    pub extras: Vec<Extra>,
    /// DropContacts.cs `ct` lines that involve a case body, unparsed (`contacts::vanilla`).
    pub contacts: Vec<String>,
    /// RSF_DROP_IDS (tools/truth/src/PxIds.cs): vanilla's RigidSim ID per body (0 = the case's,
    /// i = extra i) as it spawned.
    pub rigid_ids: Vec<(usize, u32)>,
    /// As `Extra::gone`, for the case's own body.
    pub gone: Option<usize>,
}

impl Case {
    /// Whether vanilla holds `o`'s colliders on a kinematic Rigidbody (per its `nrb` lines).
    pub fn owner_kinematic(&self, o: &Owner) -> bool {
        self.ncol.iter().zip(&self.ncol_rb).any(|((x, _), rb)| x.as_ref() == Some(o) && rb.0 && rb.1)
    }
}

/// A body spawned after state `at` of the case: `states[0]` is its state `at`.
#[derive(Debug, Default)]
pub struct Extra {
    pub spec: String,
    pub at: usize,
    pub body: BodyDump,
    pub colliders: Vec<Collider>,
    pub states: Vec<[f32; 13]>,
    pub sleeping: Vec<bool>,
    /// The step after which vanilla's body no longer exists (a stack merge killed it): its first
    /// `core step <k> <i>` line without a pose.
    pub gone: Option<usize>,
}

/// An entity owning a collider (SceneDump.Owner): prefab path and transform.
#[derive(Debug, Clone, PartialEq)]
pub struct Owner {
    pub prefab: String,
    pub p: [f32; 3],
    pub q: [f32; 4],
    pub scale: [f32; 3],
}

#[derive(Debug, Default)]
pub struct Surface {
    pub kind: String,
    pub name: String,
    pub layer: u32,
    pub point: [f32; 3],
    pub normal: [f32; 3],
}

#[derive(Debug, Default)]
pub struct TerrainDump {
    pub position: [f32; 3],
    pub size: [f32; 3],
    pub res: u32,
    pub contact_offset: f32,
    pub material: Option<[f32; 5]>,
    /// Sample-index origin and extent of `heights` (row-major in z, values in [0, 1]).
    pub x0: u32,
    pub z0: u32,
    pub w: u32,
    pub h: u32,
    pub heights: Vec<f32>,
    /// Per cell, true = solid (`TerrainData.GetHoles`).
    pub solid: Vec<bool>,
}

#[derive(Debug, Default)]
pub struct Ground {
    pub p: [f32; 3],
    pub q: [f32; 4],
    pub half: [f32; 3],
    pub material: Option<[f32; 5]>,
    pub contact_offset: f32,
}

#[derive(Debug, Default)]
pub struct BodyDump {
    pub mass: f32,
    pub inertia: [f32; 3],
    pub inertia_rot: [f32; 4],
    pub com: [f32; 3],
    pub linear_damping: f32,
    pub angular_damping: f32,
    pub sleep_threshold: f32,
    pub max_angular_velocity: f32,
    pub max_depenetration_velocity: f32,
    pub pos_iters: u32,
    pub vel_iters: u32,
    pub ccd: String,
    pub kinematic: bool,
    pub layer: u32,
    /// `rb.worldCenterOfMass` (answers after 2026-11-10).
    pub world_com: Option<[f32; 3]>,
}

#[derive(Debug, Default)]
pub struct Collider {
    pub kind: String,
    pub trigger: bool,
    pub enabled: bool,
    pub layer: u32,
    pub rel_p: [f32; 3],
    pub rel_q: [f32; 4],
    pub lossy: [f32; 3],
    pub contact_offset: f32,
    pub material: Option<[f32; 5]>,
    pub bounds: [f32; 6],
    /// Box: center3 size3. Sphere: center3 r. Capsule: center3 r h dir. Mesh: raw words.
    pub params: Vec<String>,
}
