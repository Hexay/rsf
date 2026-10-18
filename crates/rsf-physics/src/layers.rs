//! Unity layer indices and the masks vanilla queries with — `Rust.Layers` (Rust.Global/Rust/Layers.cs).

/// A Unity layer index, 0..=31: a collider's `GameObject.m_Layer`.
pub type Layer = u8;

/// Bit `layer` of a mask. Masks are `i32` because vanilla's constants are (`Physics_Debris` is
/// `int.MinValue`).
pub const fn bit(layer: Layer) -> i32 {
    1i32 << layer
}

pub const fn in_mask(mask: i32, layer: Layer) -> bool {
    mask & bit(layer) != 0
}

/// Unity's `Physics.DefaultRaycastLayers` (`~IgnoreRaycast`), every `GamePhysics` default.
pub const DEFAULT_RAYCAST: i32 = -5;

pub mod layer {
    use super::Layer;
    pub const DEFAULT: Layer = 0;
    pub const TRANSPARENT_FX: Layer = 1;
    pub const IGNORE_RAYCAST: Layer = 2;
    pub const WATER: Layer = 4;
    pub const DEPLOYED: Layer = 8;
    pub const RAGDOLL: Layer = 9;
    pub const INVISIBLE: Layer = 10;
    pub const AI: Layer = 11;
    pub const PLAYER_MOVEMENT: Layer = 12;
    pub const VEHICLE_DETAILED: Layer = 13;
    pub const GAME_TRACE: Layer = 14;
    pub const VEHICLE_WORLD: Layer = 15;
    pub const WORLD: Layer = 16;
    pub const PLAYER_SERVER: Layer = 17;
    pub const TRIGGER: Layer = 18;
    pub const HARVESTABLE: Layer = 19;
    pub const PHYSICS_PROJECTILE: Layer = 20;
    pub const CONSTRUCTION: Layer = 21;
    pub const CONSTRUCTION_SOCKET: Layer = 22;
    pub const TERRAIN: Layer = 23;
    pub const TRANSPARENT: Layer = 24;
    pub const CLUTTER: Layer = 25;
    pub const BUSH: Layer = 26;
    pub const VEHICLE_LARGE: Layer = 27;
    pub const PREVENT_MOVEMENT: Layer = 28;
    pub const PREVENT_BUILDING: Layer = 29;
    pub const TREE: Layer = 30;
    pub const PHYSICS_DEBRIS: Layer = 31;
}

/// `Rust.Layers` composite masks the gather loop and AntiHack use; values verbatim from Layers.cs.
pub mod mask {
    pub const TERRAIN: i32 = 8_388_608;
    pub const WORLD: i32 = 65_536;
    pub const CONSTRUCTION: i32 = 2_097_152;
    pub const SOLID: i32 = 1_218_652_417;
    pub const STATIC_SOLID: i32 = 1_084_293_377;
    pub const MELEE_LINE_OF_SIGHT_CHECK: i32 = 1_075_904_512;
    pub const PROJECTILE_LINE_OF_SIGHT_CHECK: i32 = 1_075_904_512;
    pub const EYE_LINE_OF_SIGHT_CHECK: i32 = 2_162_688;
    pub const ENTITY_LINE_OF_SIGHT_CHECK: i32 = 1_218_519_041;
    pub const DEPLOY: i32 = 1_235_288_065;
    pub const PLAYER_BUILDINGS: i32 = 153_092_352;
    /// `Layers.Server.*`
    pub const SERVER_PLAYER_MOVEMENT: i32 = 1_503_731_969;
    pub const SERVER_PLAYER_GROUNDED: i32 = 1_503_764_737;
    pub const SERVER_GROUND_WATCH: i32 = 161_546_240;
    pub const SERVER_PLAYERS: i32 = 131_072;
    pub const SERVER_BULLET: i32 = 1_220_225_809;
    pub const SERVER_PROJECTILE: i32 = 1_237_003_025;
    pub const SERVER_PROJECTILE_STATIC_SOLID: i32 = 1_084_293_393;
    /// `Layers.Client.Melee` — the mask the client's swing traces with, which the server re-checks.
    pub const CLIENT_MELEE: i32 = 1_270_440_705;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composite_masks_decompose_into_their_layers() {
        assert_eq!(
            mask::STATIC_SOLID,
            bit(layer::DEFAULT)
                | bit(layer::DEPLOYED)
                | bit(layer::WORLD)
                | bit(layer::CONSTRUCTION)
                | bit(layer::TERRAIN)
                | bit(layer::TREE)
        );
        assert!(in_mask(mask::STATIC_SOLID, layer::WORLD));
        assert!(in_mask(mask::STATIC_SOLID, layer::TERRAIN));
        assert!(!in_mask(mask::STATIC_SOLID, layer::PLAYER_SERVER));
        assert!(in_mask(mask::SERVER_PLAYERS, layer::PLAYER_SERVER));
        assert_eq!(mask::TERRAIN, bit(layer::TERRAIN));
        assert_eq!(mask::WORLD, bit(layer::WORLD));
        assert!(!in_mask(DEFAULT_RAYCAST, layer::IGNORE_RAYCAST));
        assert!(in_mask(DEFAULT_RAYCAST, layer::PHYSICS_DEBRIS));
    }
}
