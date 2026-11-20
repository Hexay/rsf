use bevy_ecs::prelude::*;
use rsf_server::deployable::media::phone_rpc::*;
use rsf_server::deployable::media::phone::Phone;
use rsf_server::deployable::ctx::Rpc;
use rsf_server::entity::rpc_server::RpcError;

/// A fresh phone (no list) kicks like vanilla's NRE; an empty list does not.
#[test]
fn remove_saved_number_kicks_without_a_list() {
    let mut world = World::new();
    let player = world.spawn_empty().id();
    let target = world.spawn(Phone { current_player: Some(player), ..Default::default() }).id();
    let args = 3u32.to_le_bytes();
    let rpc = Rpc { player, target, key: "Telephone.Server_RemoveSavedNumber", args: &args };
    assert!(matches!(remove_saved_number(&mut world, &rpc), Err(RpcError::InHandler("Server_RemoveSavedNumber"))));
    world.get_mut::<Phone>(target).unwrap().saved_numbers = Some(Vec::new());
    assert!(remove_saved_number(&mut world, &rpc).is_ok());
}
