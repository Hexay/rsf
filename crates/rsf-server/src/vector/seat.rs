//! A recorded rider whose seat is outside the vector: its save names the seat (`basePlayer.mounted`), but
//! vanilla's fn never read the seat, so it has no node and `restore_rider` nothing to seat the rider on.
//! The rider is mounted on a stand-in with the seat's net id and nothing else (`isMounted`, the saved uid).

use bevy_ecs::prelude::World;
use rsf_vectors::Vector;

use crate::entity::NetId;

/// `(rider, seat)` net ids of `v.pre`'s riders whose seat isn't a node.
pub fn unbuilt(v: &Vector) -> Vec<(u64, u64)> {
    let node = |id: u64| v.pre.nodes.iter().any(|n| n.id == Some(id));
    let rider = |n: &rsf_vectors::format::Node| {
        let seat = super::scope::decode(n.save.as_deref()?).ok()?.base_player?.mounted.0;
        let rider = n.id?;
        (seat != 0 && !node(seat)).then_some((rider, seat))
    };
    v.pre.nodes.iter().filter_map(rider).collect()
}

/// Seats [`unbuilt`]'s riders. The stand-in stays out of `NetIndex`: an arg naming it still skips.
pub fn mount(world: &mut World, v: &Vector) -> Result<(), String> {
    for (rider, seat) in unbuilt(v) {
        let player = super::net_entity(world, &rider.into())?.ok_or("no rider")?;
        crate::vehicle::mount::seat_on_stand_in(world, player, NetId(seat))?;
    }
    Ok(())
}
