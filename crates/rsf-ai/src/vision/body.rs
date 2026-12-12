//! What sight reads: the owner ([`Me`]), the entities it looks at ([`Body`]) and its prefab
//! fields ([`Params`]).

use rsf_physics::vanilla::{Bounds, Obb};
use rsf_physics::{quat, v3};

use crate::math::{self, V3};

/// `PlayerEyes.EyeOffset.y`.
pub const EYE_OFFSET_Y: f32 = 1.5;

/// `BaseVehicle.NpcVisibilityCategory` of the vehicle a player is mounted in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vehicle {
    LikeNormalPlayer,
    QuiteObvious,
    VeryObvious,
}

/// A non-NPC player's parts sight reads.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlayerBody {
    pub eyes: V3,
    pub head_forward: V3,
    pub ducked: bool,
    pub running: bool,
    pub aiming: bool,
    /// False when the held item is a `BaseMelee` with `canScareAiWhenAimed` off.
    pub scares_when_aimed: bool,
    pub vehicle: Option<Vehicle>,
}

/// An entity as sight sees it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Body {
    pub position: V3,
    pub rotation: [f32; 4],
    /// `bounds.size.y`.
    pub size_y: f32,
    pub player: Option<PlayerBody>,
}

/// The prefab's sense fields and the AI convars sight reads.
#[derive(Debug, Clone, PartialEq)]
pub struct Params {
    pub long_rect: V3,
    pub cone_half_angle: f32,
    pub cone_range: f32,
    pub touch_distance: f32,
    pub reaction_time: f32,
    pub watched_angle: f32,
    pub aimed_at_angle: f32,
    pub min_refresh: f32,
    pub max_refresh: f32,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            long_rect: [6.0, 30.0, 60.0],
            cone_half_angle: 100.0,
            cone_range: 30.0,
            touch_distance: 6.0,
            reaction_time: 0.65,
            watched_angle: 50.0,
            aimed_at_angle: 10.0,
            min_refresh: 0.2,
            max_refresh: 1.0,
        }
    }
}

/// The owner at this tick.
#[derive(Debug, Clone)]
pub struct Me {
    pub id: u64,
    pub position: V3,
    pub rotation: [f32; 4],
    /// `WorldSpaceBounds()`.
    pub obb: Obb,
    /// `CenterPoint()` (an animal's eye).
    pub center: V3,
    /// `bounds.extents.z`.
    pub extents_z: f32,
    /// port: Rust.Ai.Gen2.SenseComponent.get_IsInCombat
    /// Flag Reserved3, as the host read it before the tick (nothing in the tick sets it).
    pub in_combat: bool,
    /// `Agent.overrideDirectionWS.HasValue`.
    pub override_direction: bool,
    pub day: bool,
    pub now: f64,
}

impl Me {
    /// `new(id, position, rotation, lossyScale, bounds center, bounds extents)`.
    pub fn new(id: u64, position: V3, rotation: [f32; 4], scale: V3, center: V3, extents: V3) -> Me {
        let b = Bounds { center: pv(center), extents: pv(extents) };
        let obb = Obb::new(pv(position), pv(scale), quat(rotation[0], rotation[1], rotation[2], rotation[3]), b);
        let c = obb.position;
        Me { id, position, rotation, obb, center: [c.x, c.y, c.z], extents_z: extents[2], in_combat: false, override_direction: false, day: true, now: 0.0 }
    }

    /// `BaseEntity.Distance(p)`: to the closest point of the bounds.
    pub fn distance(&self, p: V3) -> f32 {
        let c = self.obb.closest_point(pv(p));
        math::magnitude(math::sub([c.x, c.y, c.z], p))
    }
}

fn pv(p: V3) -> rsf_physics::Vec3 {
    v3(p[0], p[1], p[2])
}
