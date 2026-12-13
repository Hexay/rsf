//! RPCs about items: a player's containers, the loot session, dropped items, building costs.

use rsf_proto::Limits;
use rsf_proto::generated::protobuf::{ItemAmountList, PlayerUpdateLoot, UpdateItem, UpdateItemContainer};

use super::RpcDef;

#[derive(Debug, Clone, PartialEq)]
pub enum ItemEvent {
    /// One `PlayerInventory.Type` container of the player the RPC is on. Belt and wear go to the
    /// whole group, main to the owner only.
    Container(Box<UpdateItemContainer>),
    /// The loot session's containers; no entity and no item source = closed.
    Loot(Box<PlayerUpdateLoot>),
    /// The panel prefab name, after the first `Loot`.
    OpenLootPanel(String),
    LootCorpse,
    /// A dropped item's stack changed.
    WorldItem(Box<UpdateItem>),
    PickupSound,
    /// A market terminal's gain or loss line.
    Notice { item: i32, amount: i32, gained: bool },
    /// What a repair or a build lacked.
    RepairFailedResources(Box<ItemAmountList>),
    /// An industrial crafter's job: `finishes` in server time.
    CraftTimeRemaining { finishes: f32, duration: f32 },
    /// The workbench the player stands at changed its tech tree price.
    TechTreeMultiplier(f32),
    PrototypeFailed,
}

pub(super) const RPCS: &[RpcDef] = &[
    rpc!("UpdatedItemContainer", "PlayerInventory.SendUpdatedInventoryInternal", proto ItemEvent::Container),
    rpc!("UpdateLoot", "PlayerLoot.SendUpdate", proto ItemEvent::Loot),
    rpc!("RPC_OpenLootPanel", "BasePlayer.RPC_LootPlayer", |r| ItemEvent::OpenLootPanel(r.string()?)),
    rpc!("RPC_ClientLootCorpse", "LootableCorpse.RPC_LootCorpse", ItemEvent::LootCorpse),
    rpc!("UpdateItem", "WorldItem.SendItemUpdate", proto ItemEvent::WorldItem),
    rpc!("PickupSound", "WorldItem.Pickup", ItemEvent::PickupSound),
    rpc!("Client_ShowItemNotice", "MarketTerminal.OnItemPurchased", |r| ItemEvent::Notice {
        item: r.i32()?,
        amount: r.i32()?,
        gained: r.bool()?,
    }),
    rpc!("Client_OnRepairFailedResources", "BaseCombatEntity.OnRepairFailedResources", proto ItemEvent::RepairFailedResources),
    rpc!("ClientUpdateCraftTimeRemaining", "IndustrialCrafter.RunJob", |r| ItemEvent::CraftTimeRemaining {
        finishes: r.f32()?,
        duration: r.f32()?,
    }),
    rpc!("RPC_TechTreeMultiplier", "Workbench.RPC_SendTechTreeMultiplier", |r| ItemEvent::TechTreeMultiplier(r.f32()?)),
    rpc!("RPC_PrototypeFailed", "Workbench.RPC_TechTreeUnlock", ItemEvent::PrototypeFailed),
];
