//! An AnimatorController's `StateMachineConstant`s: states, transitions, blend trees.

use super::cursor::Cursor;
use std::io;

#[derive(Debug, Clone, PartialEq)]
pub struct StateMachine {
    pub states: Vec<State>,
    pub any_state_transitions: Vec<Transition>,
    pub selectors: Vec<SelectorState>,
    /// Index into `states`.
    pub default_state: u32,
    pub synchronized_layer_count: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct State {
    pub transitions: Vec<Transition>,
    /// Per synchronized layer, the index into `blend_trees` (or -1).
    pub blend_tree_index: Vec<i32>,
    /// Each tree's nodes; node 0 is the root.
    pub blend_trees: Vec<Vec<BlendNode>>,
    /// CRC32s of the state's name, path and full path, tag; `tos` names them.
    pub name_id: u32,
    pub path_id: u32,
    pub full_path_id: u32,
    pub tag_id: u32,
    /// Parameter ids (0 = none).
    pub speed_param: u32,
    pub mirror_param: u32,
    pub cycle_offset_param: u32,
    pub time_param: u32,
    pub speed: f32,
    pub cycle_offset: f32,
    pub ik_on_feet: bool,
    pub write_default_values: bool,
    pub is_loop: bool,
    pub mirror: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Transition {
    pub conditions: Vec<Condition>,
    // TODO: trace how selector (sub-machine entry/exit) destinations are encoded.
    /// Index into the machine's states.
    pub destination: u32,
    pub full_path_id: u32,
    pub id: u32,
    pub user_id: u32,
    pub duration: f32,
    pub offset: f32,
    pub exit_time: f32,
    pub has_exit_time: bool,
    pub has_fixed_duration: bool,
    pub interruption_source: i32,
    pub ordered_interruption: bool,
    pub can_transition_to_self: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Condition {
    /// Unity `AnimatorConditionMode`: 1 if, 2 if not, 3 greater, 4 less, 6 equals, 7 not equal.
    pub mode: u32,
    /// Parameter id.
    pub event: u32,
    pub threshold: f32,
    pub exit_time: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SelectorState {
    /// (destination, conditions).
    pub transitions: Vec<(u32, Vec<Condition>)>,
    pub full_path_id: u32,
    pub is_entry: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BlendNode {
    /// 0 1D, 1 2D simple directional, 2 2D freeform directional, 3 2D freeform cartesian,
    /// 4 direct.
    pub blend_type: u32,
    /// Parameter ids of the blend axes.
    pub event: u32,
    pub event_y: u32,
    /// Node indices; empty for a leaf.
    pub children: Vec<u32>,
    pub thresholds: Vec<f32>,
    pub blend_2d: Blend2d,
    pub direct_events: Vec<u32>,
    pub direct_normalized: bool,
    /// A leaf's index into the controller's clips.
    pub clip: u32,
    pub duration: f32,
    pub cycle_offset: f32,
    pub mirror: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Blend2d {
    pub positions: Vec<[f32; 2]>,
    pub magnitudes: Vec<f32>,
    pub pair_vectors: Vec<[f32; 2]>,
    pub pair_avg_mag_inv: Vec<f32>,
    pub neighbors: Vec<Vec<u32>>,
}

fn conditions(c: &mut Cursor<'_>) -> io::Result<Vec<Condition>> {
    c.vec(16, |c| {
        Ok(Condition {
            mode: c.u32()?,
            event: c.u32()?,
            threshold: c.f32()?,
            exit_time: c.f32()?,
        })
    })
}

impl StateMachine {
    pub(crate) fn read(c: &mut Cursor<'_>) -> io::Result<Self> {
        Ok(Self {
            states: c.vec(56, State::read)?,
            any_state_transitions: c.vec(44, Transition::read)?,
            selectors: c.vec(12, |c| {
                let transitions = c.vec(8, |c| Ok((c.u32()?, conditions(c)?)))?;
                let full_path_id = c.u32()?;
                let is_entry = c.bool()?;
                c.align()?;
                Ok(SelectorState {
                    transitions,
                    full_path_id,
                    is_entry,
                })
            })?,
            default_state: c.u32()?,
            synchronized_layer_count: c.u32()?,
        })
    }
}

impl State {
    fn read(c: &mut Cursor<'_>) -> io::Result<Self> {
        let transitions = c.vec(44, Transition::read)?;
        let blend_tree_index = c.i32s()?;
        let blend_trees = c.vec(4, |c| c.vec(52, BlendNode::read))?;
        let mut ids = [0u32; 8];
        for v in &mut ids {
            *v = c.u32()?;
        }
        let (speed, cycle_offset) = (c.f32()?, c.f32()?);
        let flags = [c.bool()?, c.bool()?, c.bool()?, c.bool()?];
        c.align()?;
        let [name_id, path_id, full_path_id, tag_id, sp, mp, cp, tp] = ids;
        Ok(Self {
            transitions,
            blend_tree_index,
            blend_trees,
            name_id,
            path_id,
            full_path_id,
            tag_id,
            speed_param: sp,
            mirror_param: mp,
            cycle_offset_param: cp,
            time_param: tp,
            speed,
            cycle_offset,
            ik_on_feet: flags[0],
            write_default_values: flags[1],
            is_loop: flags[2],
            mirror: flags[3],
        })
    }
}

impl Transition {
    fn read(c: &mut Cursor<'_>) -> io::Result<Self> {
        let conditions = conditions(c)?;
        let [destination, full_path_id, id, user_id] = [c.u32()?, c.u32()?, c.u32()?, c.u32()?];
        let [duration, offset, exit_time] = c.floats()?;
        let (has_exit_time, has_fixed_duration) = (c.bool()?, c.bool()?);
        c.align()?;
        let interruption_source = c.i32()?;
        let (ordered_interruption, can_transition_to_self) = (c.bool()?, c.bool()?);
        c.align()?;
        Ok(Self {
            conditions,
            destination,
            full_path_id,
            id,
            user_id,
            duration,
            offset,
            exit_time,
            has_exit_time,
            has_fixed_duration,
            interruption_source,
            ordered_interruption,
            can_transition_to_self,
        })
    }
}

impl BlendNode {
    fn read(c: &mut Cursor<'_>) -> io::Result<Self> {
        let [blend_type, event, event_y] = [c.u32()?, c.u32()?, c.u32()?];
        let children = c.u32s()?;
        let thresholds = c.f32s()?;
        let blend_2d = Blend2d {
            positions: c.vec(8, Cursor::floats::<2>)?,
            magnitudes: c.f32s()?,
            pair_vectors: c.vec(8, Cursor::floats::<2>)?,
            pair_avg_mag_inv: c.f32s()?,
            neighbors: c.vec(4, Cursor::u32s)?,
        };
        let direct_events = c.u32s()?;
        let direct_normalized = c.bool()?;
        c.align()?;
        let clip = c.u32()?;
        let (duration, cycle_offset) = (c.f32()?, c.f32()?);
        let mirror = c.bool()?;
        c.align()?;
        Ok(Self {
            blend_type,
            event,
            event_y,
            children,
            thresholds,
            blend_2d,
            direct_events,
            direct_normalized,
            clip,
            duration,
            cycle_offset,
            mirror,
        })
    }
}
