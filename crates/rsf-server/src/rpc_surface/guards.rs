//! The `RPC_Server` conditionals of a declaration, in the generated `OnRpcMessage`'s order
//! (CallsPerSecond first; `rpc_surface::by_id` sorts them).

use bevy_ecs::prelude::*;
use rsf_net::NetReader;

use super::{Guard, Validated};
use crate::entity::guards::{is_visible, is_visible_two_way, max_distance};
use crate::entity::rpc_server::RpcError;
use crate::plugins::guard_hooks::{self, Site};

/// The first guard the call fails, if any. `InputValidation` reads its values outside the
/// handler's try/catch: one past the end is ServerMgr's "Invalid Packet: RPC Message".
pub fn first_failed(
    world: &mut World,
    player: Entity,
    target: Entity,
    id: u32,
    name: &str,
    guards: &[Guard],
    args: &[u8],
) -> Result<Option<Guard>, RpcError> {
    let site = Site { ent: target, player, id, name };
    for &g in guards {
        let ok = match g {
            Guard::InputValidation(values) => input_valid(values, args).ok_or(RpcError::Invalid)?,
            _ => passes(world, site, g),
        };
        if !ok {
            return Ok(Some(g));
        }
    }
    Ok(None)
}

/// port: BaseEntity.RPC_Server.InputValidation.Test(float) — `None` when a read runs past the end; a
/// non-finite float fails before the later values are read.
/// port: BaseEntity.RPC_Server.InputValidation.Test(Vector3)
#[crate::probe::hit]
fn input_valid(values: &[Validated], args: &[u8]) -> Option<bool> {
    let mut r = NetReader::new(args);
    for v in values {
        let finite = match v {
            Validated::Bool => r.take(1).map(|_| true),
            Validated::Int32 => r.take(4).map(|_| true),
            Validated::NetworkableId => r.take(8).map(|_| true),
            Validated::Single => r.f32().map(f32::is_finite),
            Validated::Vector3 => r.vector3().map(|v| v.x.is_finite() && v.y.is_finite() && v.z.is_finite()),
        };
        if !finite.ok()? {
            return Some(false);
        }
    }
    Some(true)
}

/// One conditional a port tests inline, as dispatch runs it (with its plugin hook).
pub fn test(world: &mut World, player: Entity, target: Entity, id: u32, g: Guard) -> bool {
    let name = super::method_name(id).unwrap_or_default();
    passes(world, Site { ent: target, player, id, name }, g)
}

/// [`test`] for the RPC named `method` (its id is the name's `StringPool` hash).
pub fn test_named(world: &mut World, player: Entity, target: Entity, method: &'static str, g: Guard) -> bool {
    let id = world.resource::<crate::truth::StringPool>().get(method);
    passes(world, Site { ent: target, player, id, name: method }, g)
}

fn passes(world: &mut World, s: Site, g: Guard) -> bool {
    let (p, t, name) = (s.player, s.ent, s.name);
    let ok = match g {
        Guard::CallsPerSecond(n) => crate::entity::rpc_server::calls_per_second(world, p, s.id, n),
        Guard::IsVisible(d) => guard_hooks::visibility(world, s, d).unwrap_or_else(|| is_visible(world, t, p, d)),
        Guard::IsVisibleTwoWay(d) => is_visible_two_way(world, t, p, d),
        Guard::MaxDistance { max, check_parent } => guard_hooks::distance(world, s, max, check_parent).unwrap_or_else(|| {
            max_distance(world, t, p, max)
                || check_parent
                    && crate::children::parent_of(world, t).is_some_and(|pe| max_distance(world, pe, p, max))
        }),
        Guard::FromOwner => guard_hooks::from_owner(world, s).unwrap_or_else(|| from_owner(world, p, t)),
        Guard::IsActiveItem => crate::melee::is_active_item(world, p, t),
        Guard::FromMounted => from_mounted(world, p, t),
        Guard::FromOwnerOrMounted => from_owner(world, p, t) || from_mounted(world, p, t),
        Guard::InputValidation(_) => true,
    };
    if !ok {
        tracing::debug!(target: "rsf_server::guard", "{name}: {g:?}, eyes {:?}", crate::entity::bounds::eyes_position(world, p));
    }
    ok
}

/// port: BaseEntity.RPC_Server.FromOwner.Test — the player itself, its child, or its child's child.
#[crate::probe::hit]
pub fn from_owner(world: &World, player: Entity, ent: Entity) -> bool {
    if ent == player {
        return true;
    }
    let parent = |e: Entity| {
        crate::entity::held::owner_player(world, e).or_else(|| crate::children::parent_of(world, e))
    };
    match parent(ent) {
        Some(p) if p == player => true,
        Some(p) => parent(p) == Some(player),
        None => false,
    }
}

/// port: BaseEntity.RPC_Server.FromMounted.Test — the entity, or its parent, is a mountable the
/// player sits on.
#[crate::probe::hit]
fn from_mounted(world: &World, player: Entity, ent: Entity) -> bool {
    let on = |e: Entity| crate::vehicle::mount::mounted_on(world, e) == Some(player);
    on(ent) || crate::children::parent_of(world, ent).is_some_and(on)
}
