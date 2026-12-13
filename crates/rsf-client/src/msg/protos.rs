//! The protobuf messages client-bound RPCs carry, by the census's type name, so a layout read
//! can prove a body it does not otherwise interpret.

use rsf_net::{NetReader, NetResult};
use rsf_proto::Limits;
use rsf_proto::generated::{global, protobuf as pb};

macro_rules! protos {
    ($($name:literal => $ty:ty,)*) => {
        /// `None`: no codec under that name.
        pub fn check(name: &str, body: &[u8]) -> Option<NetResult<()>> {
            Some(match name {
                $($name => NetReader::new(body).proto::<$ty>(Limits::NONE).map(drop),)*
                _ => return None,
            })
        }

        pub const NAMES: &[&str] = &[$($name),*];
    };
}

protos! {
    "AIDesign" => pb::AIDesign,
    "ApartmentTerminalData" => pb::ApartmentTerminalData,
    "ArcadeGame" => pb::ArcadeGame,
    "CardGame.CardList" => pb::CardGameCardList,
    "CardGame.RoundResults" => pb::CardGameRoundResults,
    "ChickenCoopStatusUpdate" => pb::ChickenCoopStatusUpdate,
    "ClanActionResult" => pb::ClanActionResult,
    "ClanInvitations" => pb::ClanInvitations,
    "ClanLeaderboard" => pb::ClanLeaderboard,
    "ClanLog" => pb::ClanLog,
    "ClanScoreEvents" => pb::ClanScoreEvents,
    "CommunityEntity_DestroyUIs" => pb::CommunityEntityDestroyUIs,
    "ConversationResponseStatesList" => pb::ConversationResponseStatesList,
    "CopyPasteEntityInfo" => pb::CopyPasteEntityInfo,
    "CustomPie" => pb::CustomPie,
    "CustomVitals" => pb::CustomVitals,
    "DisplayingBoxStorage" => pb::DisplayingBoxStorage,
    "EntityIdList" => pb::EntityIdList,
    "GlobalEntityCollection" => pb::GlobalEntityCollection,
    "GrowableEntity" => pb::GrowableEntity,
    "IndustrialConveyor.ItemFilterList" => pb::IndustrialConveyorItemFilterList,
    "IndustrialConveyorTransfer" => pb::IndustrialConveyorTransfer,
    "ItemAmountList" => pb::ItemAmountList,
    "LivestockAnimal" => pb::LivestockAnimal,
    "MapNote" => pb::MapNote,
    "MapNoteList" => pb::MapNoteList,
    "MissionAcceptStatesList" => pb::MissionAcceptStatesList,
    "ModelState" => global::ModelState,
    "OceanPaths" => pb::OceanPaths,
    "PhoneDirectory" => pb::PhoneDirectory,
    "PlayerMetabolism" => pb::PlayerMetabolism,
    "PlayerModifiers" => pb::PlayerModifiers,
    "PlayerTeam" => pb::PlayerTeam,
    "PlayerUpdateLoot" => pb::PlayerUpdateLoot,
    "Ragdoll" => pb::Ragdoll,
    "RelationshipManager.PlayerRelationships" => pb::RelationshipManagerPlayerRelationships,
    "RespawnInformation" => pb::RespawnInformation,
    "SpectateTeamInfo" => pb::SpectateTeamInfo,
    "Tree" => pb::Tree,
    "TreeList" => pb::TreeList,
    "UpdateItem" => pb::UpdateItem,
    "UpdateItemContainer" => pb::UpdateItemContainer,
    "VendingMachine.SellOrderContainer" => pb::VendingMachineSellOrderContainer,
    "VendingMachineLongTermStats" => pb::VendingMachineLongTermStats,
    "VendingMachinePurchaseHistoryMessage" => pb::VendingMachinePurchaseHistoryMessage,
    "WireReconnectMessage" => pb::WireReconnectMessage,
}
