//! `BaseNetworkable.net` as [`H::Net`], its `group` as [`H::Group`], the group's `subscribers` as
//! [`H::Subs`] and `net.connection` as [`H::Conn`]: fields, read without a probe record.

use bevy_ecs::prelude::{Entity, World};

use super::{EcsCx, H};
use crate::emit::traits::*;
use crate::entity::Networkable;
use crate::entity::groups::Groups;
use crate::entity::player::Player;
use crate::net::ConnId;

/// `transfer_port::get_subscribers`'s value without its record (`Ret for H` encodes it as that port's).
pub fn subscribers(world: &World, e: Entity) -> Option<Vec<ConnId>> {
    let g = world.get::<Networkable>(e)?.group?;
    Some(world.resource::<Groups>().subscribers(g).to_vec())
}

impl EcsCx<'_> {
    fn net_of(&self, h: H) -> Entity {
        match h {
            H::Net(e) | H::Group(e) => self.e(H::Ent(e)),
            _ => rsf_emit::unbound(&format!("networkable handle {h:?}")),
        }
    }
}

impl T_Network_Networkable for EcsCx<'_> {
    T_Network_Networkable_generated!();
    /// The id as the entity it names (`msg.rs`'s `NetworkableId` slot reads it back the same way).
    fn Network_Networkable__ID(&mut self, this: H) -> H {
        H::Ent(self.net_of(this))
    }

    fn Network_Networkable__group(&mut self, this: H) -> H {
        let e = self.net_of(this);
        if self.world.get::<Networkable>(e).is_some_and(|n| n.group.is_some()) { H::Group(e) } else { H::Null }
    }

    /// A player's owner; every other entity's is null.
    fn Network_Networkable__get_connection(&mut self, this: H) -> H {
        let e = self.net_of(this);
        self.world.get::<Player>(e).and_then(|p| p.owner).map_or(H::Null, H::Conn)
    }
}

impl T_Visibility_Group for EcsCx<'_> {
    T_Visibility_Group_generated!();
    fn Visibility_Group__ID(&mut self, this: H) -> u32 {
        let e = self.net_of(this);
        self.world.get::<Networkable>(e).and_then(|n| n.group).unwrap_or_else(|| rsf_emit::unbound("group of an ungrouped entity"))
    }

    fn Visibility_Group__subscribers(&mut self, this: H) -> H {
        match this {
            H::Group(e) => H::Subs(e),
            _ => rsf_emit::unbound(&format!("group handle {this:?}")),
        }
    }
}
