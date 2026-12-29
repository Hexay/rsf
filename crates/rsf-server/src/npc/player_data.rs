//! The `basePlayer` of an NPC spawned while the server runs, in the record a loaded one has (`Restored`, and `DiskOnly`
//! for the types that are saved): its bot id, name, flags and model state. Belt, wear and held item are its live
//! `PlayerInventory`'s, read at each save.

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::ItemId;
use rsf_proto::generated::global::ModelState;
use rsf_proto::generated::protobuf::{BasePlayer, Entity as ProtoEntity, ItemCrafter};

use crate::entity::inventory::PlayerInventory;
use crate::entity::player::{flags, model_flags};
use crate::entity::save::SaveInfo;
use crate::entity::saved::Restored;
use crate::persist::disk::DiskOnly;

/// The `displayName` overrides (English `Translate.Phrase`s).
const NAMES: [(&str, &str); 3] = [("ScientistNPC", "Scientist"), ("TunnelDweller", "Tunnel Dweller"), ("UnderwaterDweller", "Underwater Dweller")];

/// port: BasePlayer.ServerInit's `userID` and `displayName` of an NPC spawned without one.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let userid = crate::entity::bot_ids::take(world);
    let name = NAMES.iter().find(|(t, _)| crate::deployable::ctx::is(world, e, t)).map_or_else(|| userid.to_string(), |n| n.1.to_owned());
    let bp = BasePlayer {
        userid,
        name: Some(name),
        model_state: Some(Box::new(ModelState { flags: model_flags::ON_GROUND, ..Default::default() })),
        skin_col: -1.0,
        skin_tex: -1.0,
        skin_mesh: -1.0,
        ..Default::default()
    };
    if let Some(mut r) = world.get_mut::<Restored>(e) {
        r.0.base_player = Some(Box::new(BasePlayer { respawn_id: Some(String::new()), ..bp.clone() }));
    }
    if crate::persist::held_saving::saves(world, e) {
        world.entity_mut(e).insert(DiskOnly(Box::new(ProtoEntity { base_player: Some(Box::new(bp)), ..Default::default() })));
    }
}

/// port: PlayerMetabolism.Reset, of a spawned NPC: only a saved one's is kept.
#[crate::probe::hit]
pub fn metabolism_reset(world: &mut World, e: Entity) {
    let m = crate::metabolism::reset_rolls(world);
    if let Some(bp) = world.get_mut::<DiskOnly>(e).and_then(|d| d.into_inner().0.base_player.as_mut()) {
        bp.metabolism = Some(Box::new(crate::metabolism::send::save_of(&m, 0.0)));
        bp.item_crafter = Some(Box::<ItemCrafter>::default());
    }
}

/// `BasePlayer.Save`'s parts that aren't in the record: a spawned NPC's inventory and active item, and what a viewer who
/// is no admin doesn't get.
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let Some(bp) = msg.base_player.as_mut() else { return };
    if let Some(inv) = world.get::<PlayerInventory>(e) {
        bp.inventory = Some(Box::new(inv.save(info.for_disk)));
        bp.held_entity = ItemId(inv.active_item);
    }
    if info.for_disk {
        return;
    }
    bp.player_flags &= !(flags::IS_ADMIN | flags::IS_DEVELOPER);
    if let Some(c) = msg.base_combat.as_mut().filter(|_| !crate::entity::save_player::viewer_admin(world, info)) {
        c.health = 100.0;
        bp.player_flags &= !flags::SPECTATING;
    }
}
