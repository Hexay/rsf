//! Who an `InvokeAction` belongs to: an entity, or a map object that is none.

use bevy_ecs::prelude::*;

/// `InvokeAction.sender`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sender {
    Entity(Entity),
    /// An `AIPoint` by its handle (`npc::brain::data::handle`); `parent` is the entity a virtual
    /// zone's points ride on.
    AiPoint { point: u64, parent: Option<Entity> },
}

impl From<Entity> for Sender {
    fn from(e: Entity) -> Self {
        Self::Entity(e)
    }
}

impl Sender {
    pub fn entity(self) -> Option<Entity> {
        match self {
            Self::Entity(e) => Some(e),
            Self::AiPoint { .. } => None,
        }
    }

    /// Unity's `sender != null`.
    pub fn alive(self, world: &World) -> bool {
        match self {
            Self::Entity(e) => world.get_entity(e).is_ok(),
            Self::AiPoint { parent: Some(p), .. } => world.get_entity(p).is_ok(),
            Self::AiPoint { point, parent: None } => crate::npc::brain::point_exists(world, point),
        }
    }

    /// The net id its invokes are logged under (0 for a map object); None for an entity without one.
    pub(super) fn net_id(self, world: &World) -> Option<u64> {
        match self {
            Self::Entity(e) => world.get::<super::Networkable>(e).map(|n| n.id.0),
            Self::AiPoint { .. } => Some(0),
        }
    }
}
