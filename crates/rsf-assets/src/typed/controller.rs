//! AnimatorController (91): the compiled `ControllerConstant` (layers, state machines, parameter
//! table, defaults), `m_TOS` and the clip list states index into. State machines:
//! `controller_states`.

use super::Decode;
use super::common::read_tos;
use super::controller_states::StateMachine;
use super::cursor::Cursor;
use crate::object::AssetRef;
use crate::serialized::CLASS_ANIMATORCONTROLLER;
use std::borrow::Cow;
use std::io;

#[derive(Debug, Clone, PartialEq)]
pub struct AnimatorController<'a> {
    pub name: Cow<'a, str>,
    pub controller_size: u32,
    pub layers: Vec<Layer>,
    pub state_machines: Vec<StateMachine>,
    /// The parameters; `index` addresses `defaults` by `kind`.
    pub values: Vec<ValueConstant>,
    pub defaults: DefaultValues,
    pub tos: Vec<(u32, Cow<'a, str>)>,
    /// What blend tree leaves' `clip` indexes.
    pub clips: Vec<AssetRef>,
    /// ((state id, layer), (start, count)) into `behaviour_indices`.
    pub behaviour_ranges: Vec<((u32, i32), (u32, u32))>,
    pub behaviour_indices: Vec<u32>,
    pub behaviours: Vec<AssetRef>,
    pub multithreaded_state_machine: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    pub state_machine: u32,
    pub synchronized_layer: u32,
    /// HumanPoseMask words 0-2.
    pub body_mask: [u32; 3],
    /// (path CRC32, weight).
    pub skeleton_mask: Vec<(u32, f32)>,
    pub binding: u32,
    /// 0 override, 1 additive.
    pub blending_mode: i32,
    pub default_weight: f32,
    pub ik_pass: bool,
    pub synced_layer_affects_timing: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ValueConstant {
    /// CRC32 of the parameter name (`tos`).
    pub id: u32,
    /// 1 float, 3 int, 4 bool, 9 trigger.
    pub kind: u32,
    pub index: u32,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct DefaultValues {
    pub positions: Vec<[f32; 3]>,
    pub quaternions: Vec<[f32; 4]>,
    pub scales: Vec<[f32; 3]>,
    pub floats: Vec<f32>,
    pub ints: Vec<i32>,
    pub bools: Vec<bool>,
    pub entity_ids: Vec<u32>,
}

impl AnimatorController<'_> {
    /// The name `m_TOS` gives a CRC32 (state, parameter or path).
    pub fn name_of(&self, id: u32) -> Option<&str> {
        self.tos.iter().find(|(k, _)| *k == id).map(|(_, v)| v.as_ref())
    }

    /// A float parameter's default.
    pub fn default_float(&self, id: u32) -> Option<f32> {
        let v = self.values.iter().find(|v| v.id == id && v.kind == 1)?;
        self.defaults.floats.get(v.index as usize).copied()
    }
}

impl<'a> Decode<'a> for AnimatorController<'a> {
    const CLASS_ID: i32 = CLASS_ANIMATORCONTROLLER;
    const NAME: &'static str = "AnimatorController";
    const HASHES: &'static [u64] = &[0xe560_3bc4_2536_2af6];

    fn decode(c: &mut Cursor<'a>) -> io::Result<Self> {
        let name = c.string()?;
        let controller_size = c.u32()?;
        let layers = c.vec(40, Layer::read)?;
        let state_machines = c.vec(20, StateMachine::read)?;
        let values = c.vec(12, |c| {
            Ok(ValueConstant {
                id: c.u32()?,
                kind: c.u32()?,
                index: c.u32()?,
            })
        })?;
        let defaults = DefaultValues::read(c)?;
        let tos = read_tos(c)?;
        let clips = c.pptrs()?;
        let behaviour_ranges = c.vec(16, |c| Ok(((c.u32()?, c.i32()?), (c.u32()?, c.u32()?))))?;
        let behaviour_indices = c.u32s()?;
        let behaviours = c.pptrs()?;
        let multithreaded_state_machine = c.bool()?;
        c.align()?;
        Ok(Self {
            name,
            controller_size,
            layers,
            state_machines,
            values,
            defaults,
            tos,
            clips,
            behaviour_ranges,
            behaviour_indices,
            behaviours,
            multithreaded_state_machine,
        })
    }
}

impl Layer {
    fn read(c: &mut Cursor<'_>) -> io::Result<Self> {
        let state_machine = c.u32()?;
        let synchronized_layer = c.u32()?;
        let body_mask = [c.u32()?, c.u32()?, c.u32()?];
        let skeleton_mask = c.vec(8, |c| Ok((c.u32()?, c.f32()?)))?;
        let binding = c.u32()?;
        let blending_mode = c.i32()?;
        let default_weight = c.f32()?;
        let (ik_pass, synced_layer_affects_timing) = (c.bool()?, c.bool()?);
        c.align()?;
        Ok(Self {
            state_machine,
            synchronized_layer,
            body_mask,
            skeleton_mask,
            binding,
            blending_mode,
            default_weight,
            ik_pass,
            synced_layer_affects_timing,
        })
    }
}

impl DefaultValues {
    fn read(c: &mut Cursor<'_>) -> io::Result<Self> {
        let positions = c.vec(12, Cursor::floats::<3>)?;
        let quaternions = c.vec(16, Cursor::floats::<4>)?;
        let scales = c.vec(12, Cursor::floats::<3>)?;
        let floats = c.f32s()?;
        let ints = c.i32s()?;
        let bools = c.vec(1, Cursor::bool)?;
        c.align()?;
        // Gotcha: this element's tree node has an empty type name; it is 4 bytes, not a map.
        let entity_ids = c.u32s()?;
        Ok(Self {
            positions,
            quaternions,
            scales,
            floats,
            ints,
            bools,
            entity_ids,
        })
    }
}
