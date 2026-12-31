//! A vending machine's protos: `SellOrder` ↔ the port's, `VendingMachine.Save` (orders the era
//! allows), `vendingMachineStats` (player machines, disk) and `vendingDynamicPricing` (NPC, disk).

use bevy_ecs::prelude::*;
use rsf_deploy::vending::{PurchaseDetails, SalesData, SellOrder};
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, SalesData as ProtoSales, VendingDynamicPricing,
    VendingMachine as VendingProto, VendingMachinePurchaseHistoryEntryMessage as ProtoPurchase,
    VendingMachinePurchaseHistoryEntrySmallMessage as ProtoPurchaseSmall, VendingMachineSellOrder,
    VendingMachineSellOrderContainer, VendingMachineStats};

use super::vending::Vending;
use crate::entity::save::SaveInfo;

pub fn proto_order(o: &SellOrder) -> VendingMachineSellOrder {
    VendingMachineSellOrder {
        item_to_sell_id: o.item_to_sell_id,
        item_to_sell_amount: o.item_to_sell_amount,
        currency_id: o.currency_id,
        currency_amount_per_item: o.currency_amount_per_item,
        in_stock: o.in_stock,
        currency_is_bp: o.currency_is_bp,
        item_to_sell_is_bp: o.item_to_sell_is_bp,
        item_condition: o.item_condition,
        item_condition_max: o.item_condition_max,
        instance_data: o.instance_data,
        attachments_list: o.attachments.clone().unwrap_or_default(),
        total_attachment_slots: o.total_attachment_slots,
        price_multiplier: o.price_multiplier,
        ammo_type: o.ammo_type,
        ammo_count: o.ammo_count,
        received_quantity_multiplier: o.received_quantity_multiplier,
        sell_skin_id: o.sell_skin_id,
        cost_skin_id: o.cost_skin_id,
    }
}

pub fn order_of(o: &VendingMachineSellOrder) -> SellOrder {
    SellOrder {
        item_to_sell_id: o.item_to_sell_id,
        item_to_sell_amount: o.item_to_sell_amount,
        currency_id: o.currency_id,
        currency_amount_per_item: o.currency_amount_per_item,
        in_stock: o.in_stock,
        currency_is_bp: o.currency_is_bp,
        item_to_sell_is_bp: o.item_to_sell_is_bp,
        item_condition: o.item_condition,
        item_condition_max: o.item_condition_max,
        instance_data: o.instance_data,
        attachments: Some(o.attachments_list.clone()),
        total_attachment_slots: o.total_attachment_slots,
        ammo_type: o.ammo_type,
        ammo_count: o.ammo_count,
        price_multiplier: o.price_multiplier,
        received_quantity_multiplier: o.received_quantity_multiplier,
        sell_skin_id: o.sell_skin_id,
        cost_skin_id: o.cost_skin_id,
    }
}

pub fn container(v: &Vending) -> VendingMachineSellOrderContainer {
    VendingMachineSellOrderContainer { sell_orders: v.m.orders.iter().map(proto_order).collect() }
}

pub fn sales_of(s: &ProtoSales) -> SalesData {
    SalesData {
        total_sales: s.total_sales,
        total_intervals: s.total_intervals,
        sold_this_interval: s.sold_this_interval,
        current_multiplier: s.current_multiplier,
        is_for_received_currency: s.is_for_received_quantity,
    }
}

/// port: VendingMachine.GetEntriesProto (GetEntryProto per entry)
#[crate::probe::hit]
pub fn get_entries_proto(details: &[PurchaseDetails]) -> Vec<ProtoPurchase> {
    details
        .iter()
        .map(|p| ProtoPurchase {
            item_id: p.item_id,
            amount: p.amount,
            price_id: p.price_id,
            price: p.price,
            date_time: p.timestamp,
            item_is_bp: p.item_is_bp,
            price_is_bp: p.price_is_bp,
        })
        .collect()
}

/// port: VendingMachine.GetEntriesProtoSmall (GetEntryProtoSmall per entry)
#[crate::probe::hit]
pub fn get_entries_proto_small(details: &[PurchaseDetails]) -> Vec<ProtoPurchaseSmall> {
    details
        .iter()
        .map(|p| ProtoPurchaseSmall {
            item_id: p.item_id,
            amount: p.amount,
            price_id: p.price_id,
            price: p.price,
            item_is_bp: p.item_is_bp,
            price_is_bp: p.price_is_bp,
        })
        .collect()
}

pub fn purchase_of(p: &ProtoPurchase) -> PurchaseDetails {
    PurchaseDetails {
        item_id: p.item_id,
        amount: p.amount,
        price_id: p.price_id,
        price: p.price,
        timestamp: p.date_time,
        item_is_bp: p.item_is_bp,
        price_is_bp: p.price_is_bp,
    }
}

/// port: VendingMachine.Save (+ InvisibleVendingMachine's `vmoIndex`) —
/// `vendingMachine {shopName, sellOrderContainer, translationToken}` over what a restored record
/// carried (deep sea),
/// on disk `nameLastEditedBy`, a player machine's stats and an NPC machine's sales data.
/// port: NPCVendingMachine.Save
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let Some(v) = world.get::<Vending>(e) else { return };
    let vm = msg.vending_machine.get_or_insert_with(|| Box::new(VendingProto::default()));
    vm.shop_name = Some(v.m.shop_name.clone());
    vm.name_last_edited_by = if info.for_disk { v.name_last_edited_by } else { 0 };
    vm.sell_order_container = Some(Box::new(container(v)));
    if let Some(n) = &v.m.npc {
        let def = super::vending_defs::of(world, e);
        vm.translation_token = Some(def.translation_token);
        // `IsInDeepSeaCached`: ServerInit's, but an NPC machine never moves
        vm.in_deep_sea = crate::deep_sea::is_entity_inside_deep_sea(world, e);
        // InvisibleVendingMachine.Save: vmoManifest.GetIndex(vendingOrders)
        if v.m.invisible && !def.manifest.is_empty() {
            let name = n.orders.as_ref().map(|o| o.name.as_str());
            vm.vmo_index = def.manifest.iter().position(|o| o.as_ref().map(|o| o.name.as_str()) == name).map_or(-1, |i| i as i32);
        }
    }
    if !info.for_disk {
        return;
    }
    if let Some((history, customers)) = &v.m.history {
        msg.vending_machine_stats = Some(Box::new(VendingMachineStats {
            purchase_history: get_entries_proto(history),
            customers: customers.iter().map(|c| c.0).collect(),
            customers_visits: customers.iter().map(|c| c.1).collect(),
        }));
    }
    if let Some(n) = &v.m.npc
        && let Some(sales) = &n.sales
    {
        msg.vending_dynamic_pricing = Some(Box::new(VendingDynamicPricing {
            all_sales_data: sales.iter().map(|s| ProtoSales {
                total_sales: s.total_sales,
                total_intervals: s.total_intervals,
                sold_this_interval: s.sold_this_interval,
                current_multiplier: s.current_multiplier,
                is_for_received_quantity: s.is_for_received_currency,
            }).collect(),
            time_to_next_sales_update: n.time_to_next_sales_update,
        }));
    }
}
