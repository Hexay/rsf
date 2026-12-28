//! Vending: `VendingMachine` stock levels, pricing, the pending order and `DoTransaction`;
//! `NPCVendingMachine` order install, refill and dynamic pricing; the map marker's decisions;
//! `ShopFront`'s two-party trade. Item mechanics (create, stack, split, give) are the engine's
//! ([`VendingEnv`]); the port decides what moves (docs/server/DEPLOYABLES.md § Vending).

pub mod entity;
pub mod history;
mod marker;
mod npc;
mod pending;
mod pricing;
pub mod shopfront;
mod stock;
mod transaction;

pub use marker::{Marker, MarkerEnv, is_broadcasting, marker_sell_orders, set_vending_machine, try_update_position,
    update_map_marker};
pub use npc::{Entry, EntryRandom, Npc, VendingOrders, add_item_for_sale, get_bp_state, get_max_stock, get_random_entries,
    get_random_price, install_from_vending_orders, refill};
pub use pending::{buy_duration, clear_pending_order, complete_pending_order, install_default_sell_orders, set_pending_item_id, set_pending_order};
pub use pricing::{PricingConfig, SalesData, check_sales_data_length, get_discount_for_slot, get_received_quantity_multiplier,
    hour_check, interval_seconds, record_sale};
pub use stock::{add_sell_order, can_sell_or_buy_item, full_update, get_items_to_sell, on_inventory_dirty, get_total_price_for_order,
    get_total_received_merchandise_for_order, out_of_stock, refresh_sell_order_stock_level, update_empty_flag};
pub use transaction::{PurchaseDetails, do_transaction};

/// `purchaseHistory` and `uniqueCustomers` (user id, purchase count).
pub type History = (Vec<PurchaseDetails>, Vec<(u64, i32)>);

use crate::env::Env;

pub const SCRAP: i32 = -932_201_673;
pub const BLUEPRINT_BASE: i32 = -996_920_608;

/// `BaseEntity.Flags` the vending ports set.
pub mod flags {
    /// `IsInventoryEmpty`
    pub const RESERVED1: i32 = 0x80;
    /// `IsBroadcasting`
    pub const RESERVED4: i32 = 0x400;
    /// "has stock" (`OutOfStock` is true while any order is in stock)
    pub const RESERVED5: i32 = 0x800;
    pub const BUSY: i32 = 0x2000;
    /// `IsVending`
    pub const RESERVED10: i32 = 0x40000;
}

/// `EraRestriction` bits: a player machine sells under `Vending | Loot | Craft`, an NPC one `Vending`.
pub mod era {
    pub const LOOT: i32 = 1;
    pub const CRAFT: i32 = 2;
    pub const VENDING: i32 = 4;
    pub const PLAYER: i32 = VENDING | LOOT | CRAFT;
}

/// `ProtoBuf.VendingMachine.SellOrder`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SellOrder {
    pub item_to_sell_id: i32,
    pub item_to_sell_amount: i32,
    pub currency_id: i32,
    pub currency_amount_per_item: i32,
    pub in_stock: i32,
    pub currency_is_bp: bool,
    pub item_to_sell_is_bp: bool,
    pub item_condition: f32,
    pub item_condition_max: f32,
    pub instance_data: i32,
    /// `attachmentsList`: null until the first refresh.
    pub attachments: Option<Vec<i32>>,
    pub total_attachment_slots: i32,
    pub ammo_type: i32,
    pub ammo_count: i32,
    pub price_multiplier: f32,
    pub received_quantity_multiplier: f32,
    pub sell_skin_id: u64,
    pub cost_skin_id: u64,
}

/// `Item.condition` / `maxCondition` and `info.condition.max` of an item with condition.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Condition {
    pub condition: f32,
    pub max: f32,
    pub def_max: f32,
}

/// One `Item` of a container, as the ports read it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Stack {
    pub uid: u64,
    pub itemid: i32,
    pub amount: i32,
    pub position: i32,
    pub skin: u64,
    pub blueprint_target: i32,
    pub condition: Option<Condition>,
    /// `info.stackable`
    pub stackable: i32,
    /// `GetItemVolume()`
    pub volume: i32,
    /// `instanceData.dataInt` of a Genetics / NucleusGrades item.
    pub genetics: Option<i32>,
    /// A `ShowSlotsOnIcon` contents: its item ids and capacity.
    pub attachments: Option<(Vec<i32>, i32)>,
    /// A `BaseProjectile` held entity's `primaryMagazine` (contents, ammo type item id).
    pub magazine: Option<(i32, i32)>,
}

/// `vend_Player`, `vend_sellOrderID`, `vend_numberOfTransactions`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pending {
    pub player: Option<u64>,
    pub sell_order_id: i32,
    pub transactions: i32,
}

impl Default for Pending {
    fn default() -> Self {
        Self { player: None, sell_order_id: -1, transactions: -1 }
    }
}

/// A vending machine's server state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Machine {
    pub id: u64,
    pub flags: i32,
    pub orders: Vec<SellOrder>,
    /// `CurrentEraRestriction` ([`era`]).
    pub restriction: i32,
    pub shop_name: String,
    pub pending: Pending,
    /// `PendingItemId` (sync var 0).
    pub pending_item_id: i32,
    pub transaction_active: bool,
    pub industrial_incoming: bool,
    /// `purchasingPlayers`
    pub purchasing: Vec<u64>,
    /// `ShouldRecordStats`: the purchase history and customers.
    pub history: Option<History>,
    /// `myMarker`
    pub marker: Option<u64>,
    /// `mapMarkerPrefab.isValid`
    pub has_marker_prefab: bool,
    /// `IsInUnopenedDeepSea()`
    pub unopened_deep_sea: bool,
    /// An `InvisibleVendingMachine` (shopkeeper): no vending sounds, 0.5 s buys.
    pub invisible: bool,
    /// `maxCurrencyVolume`
    pub max_currency_volume: i32,
    pub npc: Option<Npc>,
    /// The market terminal whose inventory a running drone order fills (`DoTransaction`'s `targetContainer`).
    pub target: Option<u64>,
}

impl Machine {
    pub fn has(&self, flag: i32) -> bool {
        self.flags & flag != 0
    }

    /// The `SetFlag` of a `FlagsUpdateScope` (the engine sends the update).
    pub fn set(&mut self, flag: i32, on: bool) {
        if on {
            self.flags |= flag;
        } else {
            self.flags &= !flag;
        }
    }

    /// The class name probed overrides are traced under.
    pub fn class(&self) -> &'static str {
        if self.npc.is_some() { "NPCVendingMachine" } else { "VendingMachine" }
    }
}

/// What the vending ports ask the engine besides [`Env`].
pub trait VendingEnv: Env {
    /// `ItemManager.FindItemDefinition(id)`: its `stackable`, `None` when there is no such item.
    fn stackable(&mut self, itemid: i32) -> Option<i32>;
    /// `ItemDefinition.IsAllowed(restriction)` (game mode, server era).
    fn item_allowed(&mut self, itemid: i32, restriction: i32) -> bool;
    /// `inventory.itemList` of machine `m`, in list order.
    fn stock(&mut self, m: u64) -> Vec<Stack>;
    fn invoke(&mut self, ent: u64, method: &'static str, delay: f32);
    fn cancel_invoke(&mut self, ent: u64, method: &'static str);
    fn is_invoking(&mut self, ent: u64, method: &'static str) -> bool;
    /// `InvokeRandomized(method, delay, repeat, variance)` (its draw is the engine's).
    fn invoke_randomized(&mut self, ent: u64, method: &'static str, delay: f32, repeat: f32, variance: f32);
    /// `Time.realtimeSinceStartup`
    fn realtime(&mut self) -> f32;
    /// `Random.value`, `Random.Range(float, float)`, `Random.Range(int, int)`.
    fn random_value(&mut self) -> f32;
    fn random_range(&mut self, min: f32, max: f32) -> f32;
    fn random_range_int(&mut self, min: i32, max: i32) -> i32;
    fn send_network_update(&mut self, _ent: u64) {}
    /// `ClientRPC(NetworkGroup(name), arg)`.
    fn client_rpc(&mut self, _ent: u64, _name: &'static str, _arg: Option<i32>) {}
    /// `SV_SyncVarSend(PendingItemId)`: the new value to the network group now.
    fn send_pending_item_id(&mut self, _ent: u64, _value: i32) {}
    /// `ItemManager.Create(item, amount)` (a blueprint of `bp_target` when not 0) moved into `m`'s
    /// inventory, removed when it does not fit.
    fn create_into(&mut self, m: u64, itemid: i32, amount: i32, bp_target: i32);
    /// `CreateByItemID(itemid, 1)` + `inventory.Insert` (a blueprint of `bp_target` when not 0).
    fn insert_new(&mut self, m: u64, itemid: i32, bp_target: i32);
    /// `inventory.AddItem(def, amount)` (`LimitStack.Existing`).
    fn add_item(&mut self, m: u64, itemid: i32, amount: i32);
    /// `inventory.Clear()` + `ItemManager.DoRemoves()`.
    fn clear_inventory(&mut self, m: u64);
    /// `buyer.inventory.FindItemsByItemID(itemid)`.
    fn buyer_items(&mut self, buyer: u64, itemid: i32) -> Vec<Stack>;
    /// `Vector3.Distance` of two entities' positions.
    fn distance(&mut self, a: u64, b: u64) -> f32;
    /// The `OnVendingTransaction(m, buyer, sellOrderId, n, null)` plugin hook: a `bool` is returned.
    fn on_transaction(&mut self, _m: u64, _buyer: u64, _index: i32, _n: i32) -> Option<bool> {
        None
    }
    /// `n` of the buyer's stack `uid` (all of it when `whole`, else `SplitItem(n)`) to
    /// `TakeCurrencyItem` (an NPC machine destroys it).
    fn take_currency(&mut self, m: &Machine, buyer: u64, uid: u64, n: i32, whole: bool);
    /// `n` of the machine's stack `uid` (all of it when `whole`, else `SplitItem(n)`) to
    /// `GiveSoldItem` (max-stack splits into the buyer's inventory).
    fn give_sold(&mut self, m: &Machine, buyer: u64, uid: u64, n: i32, whole: bool);
    /// The `CanPurchaseItem(buyer, item, null, m, null)` plugin hook on the sold part (`uid` when
    /// `whole`, else split off here; `give_sold` then gives that part): non-null returns its `bool`
    /// (else false) from DoTransaction, the split part left loose.
    fn can_purchase(&mut self, _m: &Machine, _buyer: u64, _uid: u64, _n: i32, _whole: bool) -> Option<bool> {
        None
    }
    /// `Epoch.Current`
    fn epoch(&mut self) -> i32 {
        0
    }
    /// `buyer.userID`
    fn userid(&mut self, _player: u64) -> u64 {
        0
    }
    /// `Decay.RadialDecayTouch(position, 40, mask)` after a purchase.
    fn decay_touch(&mut self, _m: u64) {}
    /// The marker entity's side of `UpdateMapMarker`.
    fn marker(&mut self) -> &mut dyn MarkerEnv;
}
