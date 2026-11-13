//! What the checks read besides the tick path: the player's cached state (`BasePlayer.CachedState`
//! + model state) and world lookups the physics engine does not cover yet.

use rsf_physics::{Owner, PhysicsWorld, Vec3};

use crate::ignore::Subject;

/// `ModelState.Flag` bits the checks read (ModelState.cs:9).
pub mod model_flags {
    pub const DUCKED: i32 = 1;
    pub const ON_GROUND: i32 = 4;
    pub const SPRINTING: i32 = 0x10;
    pub const FLYING: i32 = 0x40;
    pub const MOUNTED: i32 = 0x200;
}

/// The finalizing player as `ServerCachePlayerInfo` + `CheckModelState` leave it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MoveContext {
    /// `ModelState.flags` of the latest tick.
    pub model_flags: i32,
    /// `ModelState.ducking` (0..1).
    pub ducking: f32,
    pub swimming: bool,
    pub on_ladder: bool,
    /// `BasePlayer.IsCrawling(PlayerFlags)` (wounded).
    pub crawling: bool,
    pub water_factor: f32,
    pub clothing_move_speed_reduction: f32,
    pub clothing_water_speed_bonus: f32,
    pub weapon_move_speed_scale: f32,
    pub modifiers_movement_multiplier: f32,
    /// `MovementModify.drag`.
    pub drag: f32,
    /// `BasePlayer.rawTickCount`: ticks received over the last second.
    pub raw_tick_count: u32,
    pub mounted: bool,
    pub has_parent: bool,
    /// What `AntiHack.ShouldIgnore` reads (admin/dev cheats, spectating, invisible), with
    /// `modelState` as `CheckModelState` left it.
    pub who: Subject,
    pub connected: bool,
}

impl Default for MoveContext {
    fn default() -> Self {
        Self {
            model_flags: model_flags::ON_GROUND,
            ducking: 0.0,
            swimming: false,
            on_ladder: false,
            crawling: false,
            water_factor: 0.0,
            clothing_move_speed_reduction: 0.0,
            clothing_water_speed_bonus: 0.0,
            weapon_move_speed_scale: 1.0,
            modifiers_movement_multiplier: 1.0,
            drag: 0.0,
            raw_tick_count: 0,
            mounted: false,
            has_parent: false,
            who: Subject::default(),
            connected: true,
        }
    }
}

impl MoveContext {
    /// `ModelState.ducked`.
    pub fn ducked(&self) -> bool {
        self.model_flags & model_flags::DUCKED != 0
    }

    /// `BasePlayer.GetHeight()` (BasePlayer.cs:17124).
    pub fn height(&self) -> f32 {
        crate::player_height(self.ducked())
    }
}

/// Another player's collider met by the flyhack ground probe (AntiHack.cs:1603-1622).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerBelow {
    /// The probing player's own collider.
    Itself,
    /// Airborne, on another player, or flagged by AntiHack in the last second: not ground.
    Unsupported,
    Sleeping,
    Standing,
}

/// World state outside `PhysicsWorld`. The defaults model a map with only the ocean at y = 0.
pub trait Env {
    /// `WaterLevel.GetWaterInfo(pos, waves: true, volumes: false).isValid`.
    // TODO: waves and the .map water layer (rivers, lakes); ocean at rest only.
    fn water_valid(&self, world: &PhysicsWorld, pos: Vec3) -> bool {
        pos.y <= 0.0 && pos.y >= world.terrain_height(pos.x, pos.z) - 1.0
    }

    /// `EnvironmentManager.Get(pos) & Elevator` (AntiHack.cs:1559).
    fn in_elevator(&self, _pos: Vec3) -> bool {
        false
    }

    /// `TerrainMeta.Collision.GetIgnore(pos)` (cave/tunnel entrances).
    fn terrain_ignore(&self, _pos: Vec3) -> bool {
        false
    }

    /// `BaseEntity.ShouldUseCastNoClipChecks` for an entity collider's owner.
    fn uses_cast_noclip_checks(&self, _owner: Owner) -> bool {
        false
    }

    /// Whether an entity collider (its owner and layer) has every bit of `layers` in its
    /// `Collider.excludeLayers`.
    fn collider_excludes(&self, _owner: Owner, _layer: rsf_physics::layers::Layer, _layers: i32) -> bool {
        false
    }

    /// A player-layer collider's owner, for the flyhack ground probe.
    fn player_below(&self, _owner: Owner) -> PlayerBelow {
        PlayerBelow::Itself
    }

    /// Oxide's OnPlayerViolation(player, type, amount) at the start of AddViolation: true = a
    /// plugin cancelled the violation.
    fn on_violation(&self, _kind: crate::state::AntiHackType, _amount: f32) -> bool {
        false
    }
}

/// The default `Env`.
pub struct OceanOnly;

impl Env for OceanOnly {}
