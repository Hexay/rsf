//! Per-player AntiHack state: vanilla's four state structs (AntiHack.cs:101-151), the pending tick
//! path and the `TickDeltaTime` accumulator.

use rsf_physics::{ColliderRef, Vec3};

use crate::path::TickPath;

/// Vanilla's `AntiHackType` (AntiHackType.cs) — the discriminants are vanilla's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(i32)]
pub enum AntiHackType {
    #[default]
    None = 0,
    NoClip = 1,
    SpeedHack = 2,
    FlyHack = 3,
    ProjectileHack = 4,
    MeleeHack = 5,
    EyeHack = 6,
    AttackHack = 7,
    ReloadHack = 8,
    CooldownHack = 9,
    InsideTerrain = 10,
    InsideGeometry = 11,
    EffectHack = 12,
    Ticks = 13,
}

impl AntiHackType {
    pub fn from_i32(v: i32) -> AntiHackType {
        use AntiHackType::*;
        [
            None,
            NoClip,
            SpeedHack,
            FlyHack,
            ProjectileHack,
            MeleeHack,
            EyeHack,
            AttackHack,
            ReloadHack,
            CooldownHack,
            InsideTerrain,
            InsideGeometry,
            EffectHack,
            Ticks,
        ]
        .get(v as usize)
        .copied()
        .unwrap_or(None)
    }

    /// The types `AddViolation` stamps `LastMovementViolationTime` for (AntiHack.cs:1792).
    pub fn is_movement(self) -> bool {
        use AntiHackType::*;
        matches!(
            self,
            NoClip | FlyHack | SpeedHack | InsideGeometry | InsideTerrain | Ticks
        )
    }
}

/// Vanilla's `BasePlayer.PositionChange`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PositionChange {
    #[default]
    Same = 0,
    Valid = 1,
    Invalid = 2,
}

/// `AntiHack.PlayerState`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlayerState {
    pub violation_level: f32,
    pub last_violation_time: f32,
    pub last_movement_violation_time: f32,
    pub last_admin_cheat_time: f32,
    pub tick_distance_pausetime: f32,
    pub unparent_time: f32,
    pub last_violation_type: AntiHackType,
}

/// `AntiHack.PlayerNoclipState`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NoclipState {
    pub vehicle_pause_time: f32,
    pub force_cast_time: f32,
}

/// `AntiHack.PlayerSpeedhackState`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SpeedState {
    pub pause_time: f32,
    pub extra_speed_time: f32,
    pub distance: f32,
    pub extra_speed: f32,
}

/// `AntiHack.PlayerFlyhackState`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FlyState {
    pub last_grounded_position: Vec3,
    pub pause_time: f32,
    pub vertical_distance: f32,
    pub horizontal_distance: f32,
    pub last_in_air_time: f32,
    pub is_in_air: bool,
    pub is_on_player: bool,
}

/// One `AntiHack.AddViolation` call.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Violation {
    pub kind: AntiHackType,
    pub amount: f32,
    /// `ViolationLevel` after adding `amount`.
    pub level: f32,
    /// The collider a noclip check stopped on.
    pub collider: Option<ColliderRef>,
}

/// Everything AntiHack keeps for one player. Create on spawn (`OnPlayerAddedToCache`).
#[derive(Clone, Debug, PartialEq)]
pub struct AntiHackState {
    pub player: PlayerState,
    pub noclip: NoclipState,
    pub speed: SpeedState,
    pub fly: FlyState,
    /// `TickInterpolatorCache` entry: the ticks received since the last finalize.
    pub path: TickPath,
    /// `PlayerStates.TickDeltaTime`: server frame time since the last finalize.
    pub dt: f32,
    /// `TickNeedsFinalizing`.
    pub pending: bool,
}

impl AntiHackState {
    /// port: AntiHack.OnPlayerAddedToCache (AntiHack.cs:716); the tick path starts at `pos`.
    pub fn new(pos: Vec3) -> AntiHackState {
        AntiHackState {
            player: PlayerState::default(),
            noclip: NoclipState::default(),
            speed: SpeedState::default(),
            fly: FlyState {
                last_grounded_position: pos,
                ..FlyState::default()
            },
            path: TickPath::new(pos),
            dt: 0.0,
            pending: false,
        }
    }

    /// port: BasePlayer.ResetAntiHack (BasePlayer.cs:4473): all four states cleared.
    pub fn reset(&mut self) {
        self.player = PlayerState::default();
        self.noclip = NoclipState::default();
        self.speed = SpeedState::default();
        self.fly = FlyState::default();
    }

    /// A teleport/respawn: `tickCache.Reset(position)` (BasePlayer.cs:11471).
    pub fn teleport(&mut self, pos: Vec3) {
        self.path.reset(pos);
    }

    /// port: BasePlayer.GatherPlayersToFinalize (BasePlayer.cs:15842) — once per server frame.
    pub fn advance(&mut self, frame_dt: f32) {
        self.dt += frame_dt;
    }

    /// port: AntiHack.ResetTimer (AntiHack.cs:595).
    pub fn reset_timer(&mut self, now: f32) {
        self.player.last_violation_time = now;
        self.player.last_movement_violation_time = now;
    }

    /// port: BasePlayer.RecentlyInAir (BasePlayer.cs:4458), default 1 s.
    pub fn recently_in_air(&self, now: f32) -> bool {
        now - self.fly.last_in_air_time < 1.0
    }

    /// port: BasePlayer.TriggeredAntiHack(ReadOnly,float,float) (BasePlayer.cs:4338) with its defaults.
    pub fn triggered(&self, now: f32) -> bool {
        now - self.player.last_violation_time < 1.0
    }

    /// port: BasePlayer.PauseFlyHackDetection (BasePlayer.cs:4395).
    pub fn pause_flyhack(&mut self, seconds: f32) {
        self.fly.pause_time = self.fly.pause_time.max(seconds);
    }

    /// port: BasePlayer.PauseSpeedHackDetection (BasePlayer.cs:4414).
    pub fn pause_speedhack(&mut self, seconds: f32) {
        self.speed.pause_time = self.speed.pause_time.max(seconds);
    }

    /// port: BasePlayer.ForceCastNoClip (BasePlayer.cs:4432). Counted down by `TickDeltaTime`
    /// only while the player's moves are validated (`noclip_check`).
    pub fn force_cast_noclip(&mut self, seconds: f32) {
        self.noclip.force_cast_time = self.noclip.force_cast_time.max(seconds);
    }

    /// port: BasePlayer.PauseVehicleNoClipDetection (BasePlayer.cs:4386).
    pub fn pause_vehicle_noclip(&mut self, seconds: f32) {
        self.noclip.vehicle_pause_time = self.noclip.vehicle_pause_time.max(seconds);
    }

    /// port: BasePlayer.PauseTickDistanceDetection (BasePlayer.cs:4423).
    pub fn pause_tick_distance(&mut self, seconds: f32) {
        self.player.tick_distance_pausetime = self.player.tick_distance_pausetime.max(seconds);
    }

    /// port: AntiHack.AddViolation (AntiHack.cs:1780), without the logging. None = Oxide's
    /// OnPlayerViolation cancelled it (`Env::on_violation`, at the method's start).
    pub fn add_violation(
        &mut self,
        env: &dyn crate::env::Env,
        kind: AntiHackType,
        amount: f32,
        collider: Option<ColliderRef>,
        now: f32,
    ) -> Option<Violation> {
        if env.on_violation(kind, amount) {
            return None;
        }
        let p = &mut self.player;
        p.last_violation_type = kind;
        p.last_violation_time = now;
        p.violation_level += amount;
        if kind.is_movement() {
            p.last_movement_violation_time = now;
        }
        Some(Violation {
            kind,
            amount,
            level: p.violation_level,
            collider,
        })
    }
}
