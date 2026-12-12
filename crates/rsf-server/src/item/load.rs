//! `ItemManager.Load`: a saved item, rejected when its definition or blueprint target is gone.

use super::{Item, bp_target};
use crate::truth::ItemDefinitions;
use rsf_proto::generated::protobuf::Item as ProtoItem;

/// port: ItemManager.Load — `created` (a pooled item to load into) is not modelled; Item.Load is
/// `save::load_item`. `blueprint_base` = `blueprintBaseDef`'s itemid.
#[crate::probe::hit]
pub fn item_manager_load(p: &ProtoItem, defs: &ItemDefinitions, blueprint_base: Option<i32>) -> Option<Item> {
    let item = super::save::load_item(p, defs)?;
    if Some(item.itemid) == blueprint_base && defs.get(bp_target(&item)).is_none() {
        return None;
    }
    Some(item)
}
