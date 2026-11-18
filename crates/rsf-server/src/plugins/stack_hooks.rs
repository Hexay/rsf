//! OnItemSplit and OnMaxStackable (docs/server/PLUGINS-HOOKS.md). Slots
//! (dotnet/RsfHost/ItemHooks.cs): `value` = item uid, `items` = the items passed and returned.

use bevy_ecs::prelude::*;
use rsf_plugins::{Args, Hook, HookItem, subscribed};

use super::hooks::call_full;
use crate::item::Item;
use crate::item::give::SplitAnswer;

/// OnItemSplit(item, split_Amount) — Item.SplitItem past its amount checks, on `holder`'s item (a
/// player or a loot inventory). A returned `Item` replaces the split (ExitWhenValidType): out
/// `items` = [the source after the call, it], `ints[1]` = 1, `ints[2]` = 1 with its condition in
/// `position`.
pub fn item_split(world: &mut World, holder: Entity, src: &Item, n: i32) -> Option<SplitAnswer> {
    if !subscribed(Hook::OnItemSplit) || n <= 0 || n >= src.amount {
        return None;
    }
    let mut items = [HookItem { item_id: src.itemid, amount: src.amount, skin: src.skin }, HookItem::default()];
    let args = Args { value: src.uid, ints: [n, 0, 0], items: &mut items, ..Args::default() };
    let out = call_full(world, Hook::OnItemSplit, holder, None, args).filter(|o| o.handled && o.ints[1] == 1)?;
    let [after, part] = items;
    Some(SplitAnswer {
        source_amount: after.amount,
        itemid: part.item_id,
        amount: part.amount,
        skin: part.skin,
        condition: (out.ints[2] == 1).then_some((out.position[0], out.position[1])),
    })
}
