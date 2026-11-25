//! `NpcNoiseManager`: noises NPCs can hear (a 32 m grid, aged out after 10 s) and who spoke on
//! voice chat in the last second.

use crate::math::{self, V3};
use crate::spatial::Grid;

/// `NpcNoiseIntensity`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Intensity {
    None,
    Low,
    Medium,
    High,
}

/// `NpcNoiseEvent` (equality is every field's, as vanilla's `Equals`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NoiseEvent {
    pub id: i32,
    pub initiator: Option<u64>,
    pub position: V3,
    pub guessed_initiator_position: V3,
    pub intensity: Intensity,
    pub event_time: f64,
}

/// `hit.Weapon` as OnProjectileHit tests it: a BaseProjectile (`bow`: a BowWeapon; `silenced`:
/// `IsSilenced()`), a BaseMelee, or anything else (null included).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitWeapon {
    Projectile { bow: bool, silenced: bool },
    Melee,
    Other,
}

/// What the manager reads of the world.
pub trait NoiseEnv {
    /// `Time.timeAsDouble`.
    fn now(&self) -> f64;
    /// `Random.Range(min, max)` at `site`.
    fn draw_range(&mut self, site: &'static str, min: f32, max: f32) -> f32;
    /// `BaseNetworkable.IsValid()`.
    fn is_valid(&mut self, id: u64) -> bool;
    fn position(&mut self, id: u64) -> V3;
}

pub struct NoiseManager {
    /// `recentVoiceChatEvents` (player → time).
    // TODO(exact): a ConcurrentDictionary; its enumeration order isn't .NET Dictionary's (only Tick's removal set reads it).
    pub recent_voice: Vec<(u64, f64)>,
    pub grid: Grid<NoiseEvent>,
    pub noises: std::collections::VecDeque<NoiseEvent>,
    pub next_tick_time: f64,
    pub next_noise_id: i32,
}

impl Default for NoiseManager {
    fn default() -> Self {
        Self {
            recent_voice: Vec::new(),
            grid: Grid::new(32, 8096.0),
            noises: Default::default(),
            next_tick_time: 0.0,
            next_noise_id: 1,
        }
    }
}

impl NoiseManager {
    /// port: Rust.Ai.Gen2.NpcNoiseManager.AddNoise
    /// The host keeps `RemoveOldNoises` invoking every frame (`InvokeRepeating(…, 0, 0)`) once a noise exists.
    pub fn add_noise(&mut self, env: &mut impl NoiseEnv, initiator: u64, position: V3, intensity: Intensity, guess_initiator_position: bool) {
        let id = self.next_noise_id;
        self.next_noise_id += 1;
        let guessed = if guess_initiator_position { env.position(initiator) } else { position };
        let e = NoiseEvent { id, initiator: Some(initiator), position, guessed_initiator_position: guessed, intensity, event_time: env.now() };
        self.grid.add(e, e.position[0], e.position[2]);
        self.noises.push_back(e);
    }

    /// port: Rust.Ai.Gen2.NpcNoiseManager.RemoveOldNoises
    pub fn remove_old_noises(&mut self, now: f64) {
        while let Some(&e) = self.noises.front() {
            if now - e.event_time <= 10.0 {
                break;
            }
            self.noises.pop_front();
            self.grid.remove(&e);
        }
    }

    /// port: Rust.Ai.Gen2.NpcNoiseManager.GetNoisesAround
    pub fn get_noises_around(&self, position: V3, range: f32, results: &mut Vec<NoiseEvent>) {
        self.grid.query(position[0], position[2], range, results);
    }

    /// port: Rust.Ai.Gen2.NpcNoiseManager.OnServerProjectileHit
    /// `at` = the projectile's position.
    pub fn on_server_projectile_hit(&mut self, env: &mut impl NoiseEnv, entity: u64, at: V3) {
        self.add_noise(env, entity, at, Intensity::High, false);
    }

    /// port: Rust.Ai.Gen2.NpcNoiseManager.OnProjectileHit
    /// `at` = `hit.HitPositionWorld`.
    pub fn on_projectile_hit(&mut self, env: &mut impl NoiseEnv, entity: u64, at: V3, weapon: HitWeapon) {
        match weapon {
            HitWeapon::Projectile { bow: false, silenced } => {
                self.add_noise(env, entity, at, if silenced { Intensity::Medium } else { Intensity::High }, true);
            }
            HitWeapon::Projectile { bow: true, .. } | HitWeapon::Melee => self.add_noise(env, entity, at, Intensity::Low, false),
            HitWeapon::Other => {}
        }
    }

    /// port: Rust.Ai.Gen2.NpcNoiseManager.OnNpcWeaponShot
    pub fn on_npc_weapon_shot(&mut self, env: &mut impl NoiseEnv, target: u64, impact: V3) {
        self.add_noise(env, target, impact, Intensity::High, true);
    }

    /// port: Rust.Ai.Gen2.NpcNoiseManager.OnWeaponThrown
    pub fn on_weapon_thrown(&mut self, env: &mut impl NoiseEnv, player: u64, can_ai_hear_it: bool) {
        if can_ai_hear_it {
            let at = env.position(player);
            self.add_noise(env, player, at, Intensity::Low, false);
        }
    }

    /// port: Rust.Ai.Gen2.NpcNoiseManager.OnMeleeHit
    /// `owner` = the weapon's `GetOwnerPlayer()`.
    pub fn on_melee_hit(&mut self, env: &mut impl NoiseEnv, owner: Option<u64>) {
        if let Some(p) = owner {
            let at = env.position(p);
            self.add_noise(env, p, at, Intensity::Low, false);
        }
    }

    /// port: Rust.Ai.Gen2.NpcNoiseManager.OnWeaponShot
    /// `bow` = a `BowWeapon`; `silenced` = `IsSilenced()`.
    pub fn on_weapon_shot(&mut self, env: &mut impl NoiseEnv, player: u64, bow: bool, silenced: bool) {
        let intensity = if bow {
            Intensity::Low
        } else if silenced {
            Intensity::Medium
        } else {
            Intensity::High
        };
        let at = env.position(player);
        self.add_noise(env, player, at, intensity, false);
    }

    /// port: Rust.Ai.Gen2.NpcNoiseManager.OnExplosion
    /// `at` = the explosive's position.
    pub fn on_explosion(&mut self, env: &mut impl NoiseEnv, creator: u64, at: V3) {
        if env.is_valid(creator) {
            self.add_noise(env, creator, at, Intensity::High, true);
        }
    }

    /// port: Rust.Ai.Gen2.NpcNoiseManager.OnVoiceChat
    pub fn on_voice_chat(&mut self, env: &mut impl NoiseEnv, player: u64) {
        let now = env.now();
        match self.recent_voice.iter_mut().find(|v| v.0 == player) {
            Some(v) => v.1 = now,
            None => self.recent_voice.push((player, now)),
        }
        let p = env.position(player);
        self.add_noise(env, player, p, Intensity::Low, false);
    }

    /// port: Rust.Ai.Gen2.NpcNoiseManager.HasPlayerSpokenNear
    /// Default `max_distance` 16.
    pub fn has_player_spoken_near(&self, env: &mut impl NoiseEnv, querier: u64, target: u64, max_distance: f32) -> bool {
        self.recent_voice.iter().any(|v| v.0 == target) && math::distance(env.position(querier), env.position(target)) <= max_distance
    }

    /// port: Rust.Ai.Gen2.NpcNoiseManager.Tick
    pub fn tick(&mut self, env: &mut impl NoiseEnv) {
        if env.now() < self.next_tick_time {
            return;
        }
        self.next_tick_time = env.now() + f64::from(env.draw_range("NpcNoiseManager.Tick",4.0, 6.0));
        let now = env.now();
        let stale: Vec<u64> =
            self.recent_voice.iter().filter(|v| !env.is_valid(v.0) || now - v.1 > 1.0).map(|v| v.0).collect();
        self.recent_voice.retain(|v| !stale.contains(&v.0));
    }
}
