//! Our own inventory as the server last sent it (own snapshot `basePlayer.inventory`, RPC
//! UpdatedItemContainer), and the item RPCs/ticks a script uses: move, hold, request trees.

use std::time::Duration;

use rsf_proto::generated::protobuf::{Item, ItemContainer, PlayerInventory, UpdateItemContainer};
use rsf_proto::{Limits, Message};

use crate::action::Action;
use crate::client::Client;
use crate::error::{ClientError, Result};

pub mod ids {
    pub const UPDATED_ITEM_CONTAINER: u32 = 1_571_447_769;
    pub const MOVE_ITEM: u32 = 3_041_092_525;
    pub const SERVER_REQUEST_TREES: u32 = 1_907_121_457;
    pub const CLIENT_RECEIVE_TREES: u32 = 2_644_606_552;
    /// `assets/bundled/prefabs/system/tree_manager.prefab`.
    pub const TREE_MANAGER_PREFAB: u32 = 1_308_421_945;
}

/// `PlayerInventory.Type`: main, belt, wear.
pub const MAIN: usize = 0;
pub const BELT: usize = 1;
pub const WEAR: usize = 2;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Inventory {
    /// Last known state per `PlayerInventory.Type`.
    pub containers: [Option<ItemContainer>; 3],
    /// CLIENT_ReceiveTrees cells received.
    pub tree_cells: u64,
}

impl Inventory {
    pub fn apply_snapshot(&mut self, inv: &PlayerInventory) {
        for (i, c) in [&inv.inv_main, &inv.inv_belt, &inv.inv_wear]
            .into_iter()
            .enumerate()
        {
            if let Some(c) = c {
                self.containers[i] = Some((**c).clone());
            }
        }
    }

    /// RPC UpdatedItemContainer: replaces the container of that type.
    pub fn apply_update(&mut self, args: &[u8]) {
        let Ok(u) = UpdateItemContainer::decode(args, Limits::NONE) else {
            return;
        };
        if let (Some(slot), Some(c)) = (
            self.containers.get_mut(u.r#type as usize),
            u.container.first(),
        ) {
            *slot = Some(c.clone());
        }
    }

    /// (item uid, itemid, slot) of a container's contents.
    pub fn items(&self, ty: usize) -> Vec<(u64, i32, i32)> {
        self.containers[ty]
            .iter()
            .flat_map(|c| c.contents.iter().map(|i| (i.uid.0, i.itemid, i.slot)))
            .collect()
    }

    pub fn container_uid(&self, ty: usize) -> Option<u64> {
        self.containers[ty].as_ref().map(|c| c.uid.0)
    }

    /// A top-level item of any of our containers.
    pub fn find(&self, item_uid: u64) -> Option<&Item> {
        self.containers
            .iter()
            .flatten()
            .flat_map(|c| &c.contents)
            .find(|i| i.uid.0 == item_uid)
    }

    /// The held entity (net id) of an item, e.g. the active one.
    pub fn held_entity(&self, item_uid: u64) -> Option<u64> {
        self.find(item_uid)
            .map(|i| i.held_entity.0)
            .filter(|h| *h != 0)
    }
}

impl Client {
    pub fn inventory(&self) -> &Inventory {
        &self.state.inventory
    }

    /// [`Action::MoveItem`].
    pub fn move_item(&mut self, item: u64, container: u64, slot: i8, amount: u32) -> Result<()> {
        self.act(Action::MoveItem {
            item,
            container,
            slot,
            amount,
        })
    }

    /// The real client's `SERVER_RequestTrees` to the tree manager, once it is known.
    pub(crate) fn request_trees_once(&mut self) -> Result<()> {
        if self.trees_requested {
            return Ok(());
        }
        let Some(tm) = self.cache.find_prefab(ids::TREE_MANAGER_PREFAB) else {
            return Ok(());
        };
        self.trees_requested = true;
        self.rpc(tm, ids::SERVER_REQUEST_TREES, Vec::new())
    }

    /// Holds `item` (0: nothing) for `d`: the active item travels in every tick.
    pub async fn hold(&mut self, item: u64, d: Duration) -> Result<()> {
        self.act(Action::Hold(item))?;
        self.idle(d).await
    }

    /// The scripted item session: hold the first belt item, move the second to main slot 0,
    /// holster.
    pub async fn exercise_items(&mut self) -> Result<()> {
        let belt = self.state.inventory.items(BELT);
        let main = self.state.inventory.container_uid(MAIN);
        let (Some(&(first, ..)), Some(&(second, ..)), Some(main)) =
            (belt.first(), belt.get(1), main)
        else {
            return Err(ClientError::Protocol(format!(
                "no default loadout to exercise: {belt:?}"
            )));
        };
        self.hold(first, Duration::from_secs(1)).await?;
        self.move_item(second, main, 0, 0)?;
        self.hold(0, Duration::from_secs(1)).await
    }
}
