//! What the work-queue jobs ask of the engine: the sun, line of sight, the shared random stream.
//! The server answers from its world; the vector harness from the recorded statics and callees.

/// `TOD_Sky.Instance` as the solar panels read it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sun {
    pub night: bool,
    pub direction: [f32; 3],
}

pub trait Env {
    /// `Random.Range(min, max)` drawn in vanilla's `site` for `id`; `None`: the graph's own stream.
    fn range(&mut self, _site: &'static str, _id: u64, _min: f32, _max: f32) -> Option<f32> {
        None
    }

    /// `TOD_Sky.Instance` (`None`: no sky, as when TOD is missing: the caller treats it as night).
    fn sun(&mut self) -> Option<Sun>;

    /// `BaseEntity.IsVisible(position, maxDistance)` from entity `id`.
    fn is_visible(&mut self, id: u64, position: [f32; 3], max: f32) -> bool;

    /// `ElectricWaterWheel.GetOceanNoiseSpeed` (Mathf.PerlinNoise over position and time).
    fn ocean_noise_speed(&mut self, id: u64) -> f32;

    /// `HBHFSensor.CountDetectedPlayers`: awake players in its trigger it may count and sees.
    fn count_detected_players(&mut self, id: u64) -> i32;
}

/// No engine: night, nothing visible, calm sea (unit tests, a server without a world).
pub struct NoEnv;

impl Env for NoEnv {
    fn sun(&mut self) -> Option<Sun> {
        None
    }

    fn is_visible(&mut self, _id: u64, _position: [f32; 3], _max: f32) -> bool {
        false
    }

    fn ocean_noise_speed(&mut self, _id: u64) -> f32 {
        0.0
    }

    fn count_detected_players(&mut self, _id: u64) -> i32 {
        0
    }
}

/// The host's random stream for draws deep in the graph (RANDSwitch's roll inside
/// `UpdateFromInput`), lent to the graph for one call ([`Io::draws`]).
pub trait Draws: Send + Sync {
    /// `Random.Range(int min, int max)` drawn in vanilla's `site`.
    fn range_int(&mut self, site: &'static str, min: i32, max: i32) -> i32;

    /// `Random.Range(float min, float max)` drawn in vanilla's `site`.
    fn range(&mut self, site: &'static str, min: f32, max: f32) -> f32;

    /// A repeating invoke's jitter (`InvokeHandlerBase.DoTick`): `(id, invoke name, random)`.
    fn jitter(&mut self, id: u64, name: &str, random: f32) -> f32;

    /// The lender takes its stream back.
    fn into_any(self: Box<Self>) -> Box<dyn std::any::Any>;
}

pub struct HostDraws(pub Box<dyn Draws>);

impl std::fmt::Debug for HostDraws {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("HostDraws")
    }
}

impl crate::graph::Io {
    /// `Random.Range(int, int)` in `site`: [`Io::draws`] when lent, else [`Io::rng`].
    pub fn range_int(&mut self, site: &'static str, min: i32, max: i32) -> i32 {
        match self.draws.as_mut() {
            Some(d) => d.0.range_int(site, min, max),
            None => self.rng.range_int(min, max),
        }
    }

    /// `Random.Range(min, max)` in `site`: the host's stream when it has one, else [`Io::rng`].
    pub fn range(&mut self, env: &mut (impl Env + ?Sized), site: &'static str, id: u64, min: f32, max: f32) -> f32 {
        if let Some(d) = self.draws.as_mut() {
            return d.0.range(site, min, max);
        }
        env.range(site, id, min, max).unwrap_or_else(|| self.rng.range(min, max))
    }
}
