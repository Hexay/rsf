//! Player input → `Tick` packets (research/08 §5). Movement is client-authoritative: the tick
//! carries the new position; antihack on the server bounds how far one tick may move.

use std::time::Duration;

use rsf_net::{NetResult, Tick, TickStream, Vector3};
use rsf_proto::generated::global::{InputMessage, ModelState, PlayerTick};

/// `BUTTON` (BUTTON.cs).
pub mod buttons {
    pub const FORWARD: i32 = 2;
    pub const JUMP: i32 = 0x20;
}

/// `ModelState.Flag.OnGround`, the default flag set (ModelState.cs:32).
pub const ON_GROUND: i32 = 4;
/// `PlayerEyes.EyeOffset`.
pub const EYE_HEIGHT: f32 = 1.5;
/// Walking pace well under vanilla's walk speed, so antihack never flags it.
pub const WALK_SPEED: f32 = 2.5;
/// Client tick rate; the server allows 300/s (`maxpacketspersecond_tick`).
pub const TICK_INTERVAL: Duration = Duration::from_millis(50);

pub struct Mover {
    pub pos: Vector3,
    /// Degrees around +Y; 0 faces +Z (Unity).
    pub yaw: f32,
    stream: TickStream,
    sent: u64,
}

impl Mover {
    pub fn new(pos: Vector3, yaw: f32) -> Self {
        Self {
            pos,
            yaw,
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

    pub fn build(&self, buttons: i32, dt: Duration) -> PlayerTick {
        PlayerTick {
            input_state: Some(Box::new(InputMessage {
                buttons,
                aim_angles: Vector3 {
                    x: 0.0,
                    y: self.yaw,
                    z: 0.0,
                },
                mouse_delta: Vector3::default(),
            })),
            position: self.pos.clone(),
            model_state: Some(Box::new(ModelState {
                look_dir: self.forward(),
                flags: ON_GROUND,
                ..ModelState::default()
            })),
            active_item: Default::default(),
            eye_pos: Vector3 {
                x: self.pos.x,
                y: self.pos.y + EYE_HEIGHT,
                z: self.pos.z,
            },
            parent_id: Default::default(),
            delta_ms: dt.as_millis().min(u128::from(u32::MAX)) as u32,
        }
    }

    /// Encodes the next tick against the stream baseline. The first tick also forces position,
    /// eyePos and deltaMs: a reused sleeper keeps the server's old baseline (research/08 §5).
    pub fn tick(&mut self, buttons: i32, dt: Duration) -> NetResult<Vec<u8>> {
        let t = self.build(buttons, dt);
        let packet = if self.sent == 0 {
            let b = Tick::encode(&t, &forced_baseline(&t))?;
            self.stream.baseline = t;
            b
        } else {
            self.stream.encode(&t)?
        };
        self.sent += 1;
        Ok(packet)
    }
}

/// The empty baseline with position, eyePos and deltaMs made to differ from `t`, so the delta
/// writes them (NaN never compares equal).
fn forced_baseline(t: &PlayerTick) -> PlayerTick {
    let nan = Vector3 {
        x: f32::NAN,
        y: f32::NAN,
        z: f32::NAN,
    };
    PlayerTick {
        position: nan.clone(),
        eye_pos: nan,
        delta_ms: !t.delta_ms,
        ..PlayerTick::default()
    }
}

#[cfg(test)]
#[path = "tests/movement.rs"]
mod tests;
