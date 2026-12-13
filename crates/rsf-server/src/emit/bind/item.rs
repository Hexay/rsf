//! Items (`vector::items`): an `Item` the vector recorded by value is [`H::Item`], its fields in
//! `EcsCx::items` (read and written as [`H::Obj`]'s are); its `info` is [`H::Def`], the truth
//! ItemDefinition of that itemid, and the definition's `condition` [`H::DefCond`].

use rsf_emit::unbound;

use super::{EcsCx, H};
use crate::emit::traits::*;
use crate::truth::{ItemDefinition, ItemDefinitions};

impl EcsCx<'_> {
    fn item_def(&self, h: H) -> &ItemDefinition {
        let (H::Def(id) | H::DefCond(id)) = h else { unbound(&format!("ItemDefinition handle {h:?}")) };
        self.world.resource::<ItemDefinitions>().get(id).unwrap_or_else(|| unbound(&format!("ItemDefinition {id}: not in truth")))
    }
}

impl T_Item for EcsCx<'_> {
    T_Item_generated!();

    fn Item__info(&mut self, this: H) -> H {
        H::Def(self.obj_get(this, "info"))
    }

    fn set_Item__info(&mut self, this: H, v: H) {
        let H::Def(id) = v else { unbound(&format!("Item.info = {v:?}")) };
        self.obj_set(this, "info", id);
    }
}

impl T_ItemDefinition for EcsCx<'_> {
    T_ItemDefinition_generated!();

    fn ItemDefinition__condition(&mut self, this: H) -> H {
        let H::Def(id) = this else { unbound(&format!("ItemDefinition.condition of {this:?}")) };
        H::DefCond(id)
    }

    fn ItemDefinition__itemid(&mut self, this: H) -> i32 {
        self.item_def(this).itemid
    }

    fn ItemDefinition__stackable(&mut self, this: H) -> i32 {
        self.item_def(this).stackable
    }
}

impl T_ItemDefinition_Condition for EcsCx<'_> {
    T_ItemDefinition_Condition_generated!();

    fn ItemDefinition_Condition__enabled(&mut self, this: H) -> bool {
        self.item_def(this).max_condition.is_some()
    }

    fn ItemDefinition_Condition__max(&mut self, this: H) -> f32 {
        self.item_def(this).condition_max
    }
}
