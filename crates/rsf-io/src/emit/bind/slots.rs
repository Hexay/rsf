//! `IOEntity.IOSlot[]`, `IOSlot` and its `IORef` bound to [`crate::node::Slot`].

use rsf_physics::{Vec3, v3};

use super::{H, IoCx};
use crate::emit::traits::*;

impl T_Arr_IOEntity_IOSlot for IoCx<'_> {
    fn Arr_IOEntity_IOSlot__get(&mut self, a: H, i: i32) -> H {
        let H::Slots(id, out) = a else { rsf_emit::unbound(&format!("IOSlot[] {a:?}")) };
        let n = self.io.n(id);
        let len = if out { n.outputs.len() } else { n.inputs.len() };
        assert!((0..len as i32).contains(&i), "vanilla throws: IndexOutOfRangeException");
        H::Slot(id, out, i)
    }
}

impl T_IOEntity_IOSlot for IoCx<'_> {
    fn IOEntity_IOSlot__connectedTo(&mut self, this: H) -> H {
        let H::Slot(id, out, i) = this else { rsf_emit::unbound(&format!("IOSlot {this:?}")) };
        H::SlotRef(id, out, i)
    }
    fn IOEntity_IOSlot__connectedToSlot(&mut self, this: H) -> i32 {
        self.slot(this).connected_to_slot
    }
    fn set_IOEntity_IOSlot__connectedToSlot(&mut self, this: H, v: i32) {
        self.slot_mut(this).connected_to_slot = v;
    }
    fn IOEntity_IOSlot__type(&mut self, this: H) -> i32 {
        self.slot(this).ty as i32
    }
    fn IOEntity_IOSlot__mainPowerSlot(&mut self, this: H) -> bool {
        self.slot(this).main_power_slot
    }
    fn IOEntity_IOSlot__handlePosition(&mut self, this: H) -> Vec3 {
        let [x, y, z] = self.slot(this).handle;
        v3(x, y, z)
    }
    fn IOEntity_IOSlot__Clear(&mut self, this: H) {
        self.slot_mut(this).clear();
    }
}

impl T_IOEntity_IORef for IoCx<'_> {
    fn IOEntity_IORef__Get(&mut self, this: H, _server: bool) -> H {
        let H::SlotRef(id, out, i) = this else { rsf_emit::unbound(&format!("IORef {this:?}")) };
        self.io.connected(id, i as usize, !out).map_or(H::Null, H::Node)
    }
    fn IOEntity_IORef__Set(&mut self, this: H, e: H) {
        let to = self.node(e);
        self.slot_mut(this).set(to);
    }
    fn IOEntity_IORef__Clear(&mut self, this: H) {
        self.slot_mut(this).clear_ref();
    }
}
