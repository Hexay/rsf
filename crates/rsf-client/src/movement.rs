//! Player input → `Tick` packets (research/08 §5). Movement is client-authoritative: the tick
//! carries the new position; antihack on the server bounds how far one tick may move.

use std::time::Duration;

use rsf_net::{NetResult, TickStream, Vector3};
use rsf_proto::generated::global::{InputMessage, ModelState, PlayerTick};

/// `BUTTON` (BUTTON.cs).
pub mod buttons {
    pub const FORWARD: i32 = 2;
    pub const BACKWARD: i32 = 4;
    pub const LEFT: i32 = 8;
    pub const RIGHT: i32 = 0x10;
    pub const JUMP: i32 = 0x20;
    pub const DUCK: i32 = 0x40;
    pub const SPRINT: i32 = 0x80;
    pub const FIRE_PRIMARY: i32 = 0x400;
}

/// `ModelState.Flag` (ModelState.cs:9).
pub mod model_flags {
    pub const DUCKED: i32 = 1;
    pub const JUMPED: i32 = 2;
    pub const ON_GROUND: i32 = 4;
    pub const SPRINTING: i32 = 0x10;
}

/// `ModelState.Flag.OnGround`, the default flag set (ModelState.cs:32).
pub const ON_GROUND: i32 = 4;
/// `PlayerEyes.EyeOffset`.
pub const EYE_HEIGHT: f32 = 1.5;
/// `PlayerEyes.DuckOffset.y`, lerped in by `ModelState.ducking`.
pub const DUCK_EYE_OFFSET: f32 = -0.6;
/// Walking pace well under vanilla's walk speed, so antihack never flags it.
pub const WALK_SPEED: f32 = 2.5;
/// `player.tickrate_cl` 32 (replicated); the server allows 300/s (`maxpacketspersecond_tick`).
pub const TICK_INTERVAL: Duration = Duration::from_micros(31_250);

/// The view direction `Quaternion.Euler(pitch, yaw, 0) * forward`, in degrees; positive pitch
/// looks down (Unity).
pub fn look_dir(yaw: f32, pitch: f32) -> Vector3 {
    let (p, y) = (pitch.to_radians(), yaw.to_radians());
    Vector3 {
        x: y.sin() * p.cos(),
        y: -p.sin(),
        z: y.cos() * p.cos(),
    }
}

pub struct Mover {
    pub pos: Vector3,
    /// Degrees around +Y; 0 faces +Z (Unity).
    pub yaw: f32,
    /// Degrees around +X; positive looks down (Unity).
    pub pitch: f32,
    /// `PlayerTick.activeItem`: the belt item uid we hold, 0 for none.
    pub active_item: u64,
    /// `ModelState.flags`; [`ON_GROUND`] unless a driver sets it.
    pub flags: i32,
    /// `ModelState.ducking` (0 standing .. 1 crouched); lowers the eyes.
    pub ducking: f32,
    /// `InputMessage.mouseDelta`, sent with every tick until reset (mounted guns aim with it).
    pub mouse_delta: Vector3,
    /// `PlayerTick.parentID`: the entity whose space `pos` is in, 0 for the world.
    /// TODO(exact): `eye_pos` is built in the same space; not checked against a real client's tick
    pub parent: u64,
    stream: TickStream,
    sent: u64,
}

impl Mover {
    pub fn new(pos: Vector3, yaw: f32) -> Self {
        Self {
            pos,
            yaw,
            pitch: 0.0,
            active_item: 0,
            flags: ON_GROUND,
            ducking: 0.0,
            mouse_delta: Vector3::default(),
            parent: 0,
            stream: TickStream::default(),
            sent: 0,
        }
    }

    pub fn ticks_sent(&self) -> u64 {
        self.sent
    }

    pub fn forward(&self) -> Vector3 {
        let r = self.yaw.to_radians();
        Vector3 {
            x: r.sin(),
            y: 0.0,
            z: r.cos(),
        }
    }

    pub fn look(&self) -> Vector3 {
        look_dir(self.yaw, self.pitch)
    }

    /// Looks from the eyes at `target`.
    pub fn look_at(&mut self, target: &Vector3) {
        let (dx, dy, dz) = (
            target.x - self.pos.x,
            target.y - (self.pos.y + EYE_HEIGHT),
            target.z - self.pos.z,
        );
        self.yaw = dx.atan2(dz).to_degrees();
        self.pitch = (-dy).atan2(dx.hypot(dz)).to_degrees();
    }

    /// Faces along `dir` (e.g. RPC ForceViewAnglesTo's forward vector).
    pub fn face(&mut self, dir: Vector3) {
        if dir.x != 0.0 || dir.z != 0.0 {
            self.yaw = dir.x.atan2(dir.z).to_degrees();
        }
    }

    /// Advances `metres` along the facing direction, keeping height (no terrain model yet).
    pub fn step(&mut self, metres: f32) {
        let f = self.forward();
        self.pos.x += f.x * metres;
        self.pos.z += f.z * metres;
    }

    /// Eye height above the feet: `PlayerEyes.EyeOffset` + `DuckOffset` x ducking.
    pub fn eye_height(&self) -> f32 {
        EYE_HEIGHT + DUCK_EYE_OFFSET * self.ducking
    }

    pub fn build(&self, buttons: i32, dt: Duration) -> PlayerTick {
        PlayerTick {
            input_state: Some(Box::new(InputMessage {
                buttons,
                aim_angles: Vector3 {
                    x: self.pitch,
                    y: self.yaw,
                    z: 0.0,
                },
                mouse_delta: self.mouse_delta.clone(),
            })),
            position: self.pos.clone(),
            model_state: Some(Box::new(ModelState {
                look_dir: self.look(),
                flags: self.flags,
                ducking: self.ducking,
                ..ModelState::default()
            })),
            active_item: rsf_proto::generated::global::ItemId(self.active_item),
            eye_pos: Vector3 {
                x: self.pos.x,
                y: self.pos.y + self.eye_height(),
                z: self.pos.z,
            },
            parent_id: rsf_proto::generated::global::NetworkableId(self.parent),
            delta_ms: dt.as_millis().min(u128::from(u32::MAX)) as u32,
        }
    }

    /// Encodes the next tick against the previous one; the first is a full `Serialize`, as the
    /// real client's, so it lands on a stale sleeper baseline too (research/08 §5).
    pub fn tick(&mut self, buttons: i32, dt: Duration) -> NetResult<Vec<u8>> {
        let packet = self.stream.encode(&self.build(buttons, dt))?;
        self.sent += 1;
        Ok(packet)
    }

    /// An extra tick `t` (a caller-edited [`Mover::build`]), encoded in the stream so the next
    /// regular tick deltas against it as the server's baseline does.
    pub fn tick_with(&mut self, t: &PlayerTick) -> NetResult<Vec<u8>> {
        let packet = self.stream.encode(t)?;
        self.sent += 1;
        Ok(packet)
    }
}

#[cfg(test)]
#[path = "tests/movement.rs"]
mod tests;
