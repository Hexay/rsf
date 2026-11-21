//! `RustNavDoorGates`' registry: the gate doors (`allDoors`) with their cached bake volumes, and
//! the doors whose flag writes waited out a navmesh save (`saveDeferred`). `D` names a `Door`.

use super::doors::{Gate, bake_volumes};
use super::params::BuildVolume;
use super::tile::Mat4;
use crate::dict::Dict;

/// `BakeCache`.
#[derive(Debug, Clone, Default)]
pub struct BakeCache {
    pub volumes: Vec<BuildVolume>,
    pub matrix: Mat4,
    pub agent_radius: f32,
    pub leaf_count: usize,
    pub count: usize,
    pub cached: bool,
}

/// `DoorEntry` (the fields ported so far).
#[derive(Debug, Clone, Default)]
pub struct DoorEntry {
    pub bake_hi_res: BakeCache,
    pub bake_lo_res: BakeCache,
}

/// `RustNavDoorGates.BakeVolumes`: leaf slabs first, then the doorway when `count > leaf_count`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BakeVolumes {
    pub volumes: Vec<BuildVolume>,
    pub leaf_count: usize,
    pub count: usize,
}

pub struct DoorGates<D> {
    /// `RustNavDoorGates.gatesEnabled`.
    pub gates_enabled: bool,
    pub all_doors: Dict<D, DoorEntry>,
    /// `saveDeferred` (a `HashSet<Door>`).
    pub save_deferred: Dict<D, ()>,
}

impl<D> Default for DoorGates<D> {
    fn default() -> Self {
        Self { gates_enabled: true, all_doors: Dict::default(), save_deferred: Dict::default() }
    }
}

/// Unity's `Matrix4x4 ==`: each column's `Vector4 ==` (squared distance < 1e-10).
fn matrix_eq(a: &Mat4, b: &Mat4) -> bool {
    a.iter().zip(b).all(|(c, d)| {
        let s = (0..4).map(|k| c[k] - d[k]);
        let n: f32 = s.map(|x| x * x).sum();
        n < 9.999_999_4e-11
    })
}

// TODO(exact): BuildBakeVolumes' empty case (no slabs and !navGateIsGate → 0 volumes) isn't modelled; doors.rs bake_volumes always adds the doorway.
fn build(g: &Gate, m: &Mat4, agent_radius: f32) -> (Vec<BuildVolume>, usize, usize) {
    let (v, leaves) = bake_volumes(g, m, agent_radius);
    let n = v.len();
    (v, leaves, n)
}

impl<D: PartialEq + Clone> DoorGates<D> {
    /// port: Rust.Ai.Gen2.Nav.RustNavDoorGates.get_HasGateDoors
    pub fn has_gate_doors(&self) -> bool {
        self.gates_enabled && !self.all_doors.is_empty()
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavDoorGates.GetBakeVolumes
    /// `local_to_world` is `door.transform.localToWorldMatrix`; `gate` the door's nav-gate state.
    pub fn get_bake_volumes(&mut self, door: &D, gate: &Gate, local_to_world: &Mat4, hi_res: bool, agent_radius: f32) -> BakeVolumes {
        let Some(e) = self.all_doors.get_mut(door) else {
            let (volumes, leaf_count, count) = build(gate, local_to_world, agent_radius);
            return BakeVolumes { volumes, leaf_count, count };
        };
        let c = if hi_res { &mut e.bake_hi_res } else { &mut e.bake_lo_res };
        if !c.cached || !matrix_eq(&c.matrix, local_to_world) || c.agent_radius != agent_radius {
            (c.volumes, c.leaf_count, c.count) = build(gate, local_to_world, agent_radius);
            c.matrix = *local_to_world;
            c.agent_radius = agent_radius;
            c.cached = true;
        }
        BakeVolumes { volumes: c.volumes.clone(), leaf_count: c.leaf_count, count: c.count }
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavDoorGates.FlushSaveDeferredDoors
    /// The doors to hand `ApplyDoors` (not ported yet), in set order; `None` when none were deferred.
    pub fn flush_save_deferred_doors(&mut self) -> Option<Vec<D>> {
        if self.save_deferred.is_empty() {
            return None;
        }
        let doors = self.save_deferred.iter().map(|(d, _)| d.clone()).collect();
        self.save_deferred.clear();
        Some(doors)
    }
}
