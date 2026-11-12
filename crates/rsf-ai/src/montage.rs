//! `RootMotionPlayer.PlayServerState` for a plain clip (animals' idle, sleep and bite montages):
//! no root motion, only the clock that decides `isPlaying`. The player steps it once per server
//! frame with `Time.deltaTime` (`PlayServerTick`, an `InvokeRepeating(…, 0, 0)`), so its end is
//! frame-rate dependent; the host owns the stepping.

/// A clip's server-side data (`AnimationClip.length`; the hash the client is sent is the host's).
#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    pub name: String,
    pub length: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Montage {
    pub length: f32,
    pub speed: f32,
    pub elapsed: f32,
    pub playing: bool,
}

impl Montage {
    /// `PlayServerState.TakeFromPool(clip, …)` + `PlayServer`.
    pub fn start(length: f32, speed: f32) -> Self {
        Self { length, speed: if speed > 0.0 { speed } else { 1.0 }, elapsed: 0.0, playing: true }
    }

    /// port: Rust.Ai.Gen2.RootMotionPlayer+PlayServerState.Step
    /// The clip branch; false = the clip ended (`PlayServerTick` then stops it).
    pub fn step(&mut self, dt: f32) -> bool {
        if self.elapsed >= self.length {
            return false;
        }
        self.elapsed += dt * self.speed;
        f64::from(self.elapsed) < f64::from(self.length) - 0.25 * f64::from(self.speed)
    }

    /// `PlayServerTick`.
    pub fn tick(&mut self, dt: f32) {
        if self.playing && !self.step(dt) {
            self.playing = false;
        }
    }
}
