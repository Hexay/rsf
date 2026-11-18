//! NeonSign power: input 0 powers the sign (R8) and, while powered, cycles its frames every
//! `animationSpeed` s; inputs 1.. pick a frame (the strongest, ties to the latest powered) and
//! are aux power (R9) at `powerConsumption`. Frame, speed and which frames have a texture are the
//! host's sign state, mirrored here; frame changes go back through `Io::neon_frames`.

use crate::base;
use crate::graph::{Io, RESERVED8, RESERVED9, Send};
use crate::kind::Kind;
use crate::trace::{int, traced};

/// The frame loop invoke (`animationLoopAction`).
pub const SWITCH_TO_NEXT_FRAME: &str = "NeonSign.SwitchToNextFrame";

#[derive(Debug, Clone, PartialEq)]
pub struct Neon {
    pub power_consumption: i32,
    pub cached_inputs: Vec<i32>,
    pub input_frame_history: Vec<i32>,
    pub is_animating: bool,
    pub current_frame: i32,
    pub animation_speed: f32,
    /// `textureIDs[i] != 0` per `paintableSources` entry.
    pub textured: Vec<bool>,
}

impl Default for Neon {
    fn default() -> Self {
        Self { power_consumption: 10, cached_inputs: Vec::new(), input_frame_history: Vec::new(), is_animating: false, current_frame: 0, animation_speed: 1.0, textured: Vec::new() }
    }
}

fn neon(io: &mut Io, id: u64) -> &mut Neon {
    let inputs = io.n(id).inputs.len();
    match &mut io.m(id).kind {
        Kind::Neon(x) => {
            // ServerInit's `cachedInputs = new int[inputs.Length]`
            if x.cached_inputs.len() != inputs {
                x.cached_inputs.resize(inputs, 0);
            }
            x
        }
        _ => unreachable!("neon node {id}"),
    }
}

/// port: NeonSign.UpdateHasPower
pub fn update_has_power(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "NeonSign.UpdateHasPower", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        if slot == 0 {
            return base::update_has_power(io, id, amount, slot);
        }
        if slot < 0 {
            return;
        }
        let x = neon(io, id);
        let aux = x.cached_inputs.iter().skip(1).any(|&a| a >= x.power_consumption);
        io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(RESERVED9, aux));
    })
}

/// The frame input 1.. pick: the strongest, a tie to the one powered latest (-1: none).
fn pick(x: &Neon) -> i32 {
    let (mut best, mut frame) = (0, -1);
    let at = |s: i32| x.input_frame_history.iter().position(|&h| h == s).map_or(-1, |p| p as i32);
    for (i, &a) in x.cached_inputs.iter().enumerate().skip(1) {
        let i = i as i32;
        if a > best {
            (best, frame) = (a, i - 1);
        } else if a == best && a > 0 && at(i) > at(frame + 1) {
            frame = i - 1;
        }
    }
    frame
}

fn restart_loop(io: &mut Io, id: u64) {
    let speed = neon(io, id).animation_speed;
    io.cancel_invoke(id, SWITCH_TO_NEXT_FRAME);
    io.invoke_repeating(id, SWITCH_TO_NEXT_FRAME, speed, speed);
}

fn set_frame_rpc(io: &mut Io, id: u64, frame: i32) {
    neon(io, id).current_frame = frame;
    io.neon_frames.push((id, frame, true));
}

/// port: NeonSign.UpdateFromInput
pub fn update_from_input(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "NeonSign.UpdateFromInput", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        if let Some(c) = usize::try_from(slot).ok().and_then(|k| neon(io, id).cached_inputs.get_mut(k)) {
            *c = amount;
        }
        base::update_from_input(io, id, amount, slot);
        let x = neon(io, id);
        if slot > 0 {
            x.input_frame_history.retain(|&h| h != slot);
            if amount > 0 {
                x.input_frame_history.push(slot);
            }
        }
        let aux = io.n(id).has(RESERVED9);
        let frame = if aux { pick(neon(io, id)) } else { -1 };
        let powered = io.n(id).has(RESERVED8);
        if powered && slot == 0 {
            if !neon(io, id).is_animating {
                let speed = neon(io, id).animation_speed;
                io.invoke_repeating(id, SWITCH_TO_NEXT_FRAME, speed, speed);
                neon(io, id).is_animating = true;
            }
            if frame >= 0 {
                set_frame_rpc(io, id, frame);
            }
        }
        if aux {
            let current = neon(io, id).current_frame;
            let picked = slot > 0 && slot - 1 == frame;
            if (!powered && slot == 0) || picked || (amount == 0 && frame != current && !powered) {
                let animating = neon(io, id).is_animating;
                if animating && powered {
                    restart_loop(io, id);
                }
                set_frame_rpc(io, id, frame);
                if animating && !powered {
                    io.cancel_invoke(id, SWITCH_TO_NEXT_FRAME);
                    neon(io, id).is_animating = false;
                }
            }
        }
        if neon(io, id).is_animating && !powered {
            io.cancel_invoke(id, SWITCH_TO_NEXT_FRAME);
            neon(io, id).is_animating = false;
            base::mark_dirty(io, id);
        }
    })
}

/// port: NeonSign.DesiredPower
pub fn desired_power(io: &mut Io, id: u64, input: i32) -> i32 {
    traced(io, "NeonSign.DesiredPower", Some(id), || vec![("inputIndex", int(input))], |io| {
        let c = neon(io, id).power_consumption;
        if input == 0 || !io.n(id).has(RESERVED8) { c } else { 0 }
    })
}

/// port: NeonSign.SwitchToNextFrame (+ SwitchToFrame) — the invoke.
pub fn switch_to_next_frame(io: &mut Io, id: u64) {
    traced(io, "NeonSign.SwitchToNextFrame", Some(id), Vec::new, |io| {
        let x = neon(io, id);
        let len = x.textured.len() as i32;
        if len == 0 {
            return;
        }
        let index = (x.current_frame + 1) % len;
        let old = x.current_frame;
        x.current_frame = index;
        if index != old {
            let send = x.textured[index as usize];
            io.neon_frames.push((id, index, send));
        }
    })
}

/// port: NeonSign.SetAnimationSpeed's loop restart (the host clamps and stores the speed).
pub fn set_animation_speed(io: &mut Io, id: u64, speed: f32) {
    neon(io, id).animation_speed = speed;
    if neon(io, id).is_animating {
        restart_loop(io, id);
    }
}

/// The host's sign state, polled: the textured frames; frame and speed on the first look only
/// (spawn or load; afterwards the graph moves the frame, SetAnimationSpeed the speed).
pub fn sync_sign(io: &mut Io, id: u64, frame: i32, speed: f32, textured: Vec<bool>) {
    let x = neon(io, id);
    if x.textured.is_empty() {
        (x.current_frame, x.animation_speed) = (frame, speed);
    }
    x.textured = textured;
}
