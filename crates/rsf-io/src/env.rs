//! What the work-queue jobs ask of the engine: the sun, line of sight, the shared random stream.
//! The server answers from its world; the vector harness from the recorded statics and callees.

pub use crate::host::Host;

/// `TOD_Sky.Instance` as the solar panels read it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sun {
    pub night: bool,
    pub direction: [f32; 3],
}

/// The host's plugin hooks inside the graph, lent to [`crate::graph::Io::hooks`] while plugins
/// subscribe. `true` = a plugin returned non-null.
pub trait HostHooks: std::fmt::Debug + Send + Sync {
    /// `OnInputUpdate(entity, inputAmount, inputSlot)`, top of IOEntity.UpdateFromInput: it returns.
    fn on_input_update(&mut self, _id: u64, _amount: i32, _slot: i32) -> bool {
        false
    }
    /// `OnTurretToggle(turret)`, AutoTurret.SetIsOnline once `online != IsOn()`: no toggle.
    fn on_turret_toggle(&mut self, _id: u64) -> bool {
        false
    }
}

/// The engine's answers; the vanilla callees outside the graph are [`Host`]'s.
pub trait Env: Host {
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

    /// LaserDetector `id`'s VisibilityCheck: whether it `CanSee` any of its trigger's entities;
    /// `None` when the trigger holds none.
    fn laser_sees(&mut self, _id: u64) -> Option<bool> {
        None
    }

    /// FogMachine `id`'s CheckTrigger loop: an awake, living player in its motion trigger, not
    /// authed on its cupboard, who `CanSee` it.
    fn fog_motion_sees(&mut self, _id: u64) -> bool {
        false
    }

    /// WaterWheelMountable `id`'s `(AnyMounted(), HasFlag(Reserved11))`; `None`: no such entity.
    fn wheel_mountable(&mut self, _id: u64) -> Option<(bool, bool)> {
        None
    }

    /// `Climate.GetFog` / `GetRain` / `GetSnow` at `pos`.
    fn climate(&mut self, _what: Climate, _pos: [f32; 3]) -> f32 {
        0.0
    }

    /// `WaterCatcher.TestIsOutside(transform, offset, size, distance)` for catcher `id`.
    fn is_outside(&mut self, _id: u64, _offset: [f32; 3], _size: f32, _distance: f32) -> bool {
        false
    }

    /// `WaterResource.SV_GetAtPoint(WaterResourceLocation.position)` under pump `id` (a shortname).
    fn water_at(&mut self, _id: u64) -> Option<String> {
        None
    }

    /// Sprinkler `id`'s cache refresh up to the line-of-sight test: the grid query, the trigger
    /// OBB and `CanEverSplashEntity` (`players`: a player may be splashed).
    fn splash_candidates(&mut self, _id: u64, _eyes: [f32; 3], _up: [f32; 3], _players: bool) -> Vec<Splashable> {
        Vec::new()
    }

    /// `ISplashable.WantsSplash(def, amount)`.
    fn wants_splash(&mut self, _target: Splashable, _liquid: &str, _amount: i32) -> bool {
        false
    }

    /// `ISplashable.DoSplash(def, amount)`: the amount taken.
    fn do_splash(&mut self, _target: Splashable, _liquid: &str, _amount: i32) -> i32 {
        0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Climate {
    Fog,
    Rain,
    Snow,
}

/// A splash target: the entity and its ISplashable class (the traced `Class.WantsSplash`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Splashable {
    pub id: u64,
    pub class: &'static str,
}

/// No engine: night, nothing visible, calm sea (unit tests, a server without a world).
pub struct NoEnv;

impl Host for NoEnv {}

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

    /// Whether the lent stream is lockstep's one `UnityEngine.Random` (`IOEntity.Init`'s draw: see rsf-server io::force_update).
    fn lockstep(&self) -> bool {
        false
    }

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

    /// `Random.Range(min, max)` in `site`: the lent stream when it is lockstep's, else [`Io::rng`].
    pub fn range_lockstep(&mut self, site: &'static str, min: f32, max: f32) -> f32 {
        match self.draws.as_mut() {
            Some(d) if d.0.lockstep() => d.0.range(site, min, max),
            _ => self.rng.range(min, max),
        }
    }

    /// `Random.Range(min, max)` in `site`: the host's stream when it has one, else [`Io::rng`].
    pub fn range(&mut self, env: &mut (impl Env + ?Sized), site: &'static str, id: u64, min: f32, max: f32) -> f32 {
        if let Some(d) = self.draws.as_mut() {
            return d.0.range(site, min, max);
        }
        env.range(site, id, min, max).unwrap_or_else(|| self.rng.range(min, max))
    }

    /// `Random.value` in `site` (bit-equal to `Range(1, 0)`: `(1 - t)·0 + t·1`).
    pub fn value(&mut self, env: &mut (impl Env + ?Sized), site: &'static str, id: u64) -> f32 {
        self.range(env, site, id, 1.0, 0.0)
    }
}
