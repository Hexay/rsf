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

    /// Unity's `sender != null`: one killed by an invoke of this frame still is (`super::invoke_tick::destroy_object`).
    pub fn alive(self, world: &World) -> bool {
        let destroyed = |e| world.get_resource::<super::invoke_handler::InvokeHandler>().is_some_and(|h| h.destroyed.as_ref().is_some_and(|d| d.contains(&e)));
        self.exists(world)
            || match self {
                Self::Entity(e) | Self::AiPoint { parent: Some(e), .. } => destroyed(e),
                Self::AiPoint { parent: None, .. } => false,
            }
    }

    /// Whether ours still has it: a killed one leaves the world at once.
    pub(super) fn exists(self, world: &World) -> bool {
        match self {
            Self::Entity(e) | Self::AiPoint { parent: Some(e), .. } => world.get_entity(e).is_ok(),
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
