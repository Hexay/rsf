//! ANDSwitch / ORSwitch / XORSwitch fields bound to `Kind::{And, Or, Xor}`, plus FacepunchBehaviour invokes.

use super::{H, IoCx};
use crate::emit::traits::*;
use crate::gates;
use crate::kind::{Kind, Pair, Xor};

impl IoCx<'_> {
    fn pair(&mut self, this: H) -> &mut Pair {
        let id = self.node(this);
        match &mut self.io.m(id).kind {
            Kind::And(p) | Kind::Or(p) => p,
            k => rsf_emit::unbound(&format!("gate fields on {k:?}")),
        }
    }

    fn xor(&mut self, this: H) -> &mut Xor {
        let id = self.node(this);
        match &mut self.io.m(id).kind {
            Kind::Xor(x) => x,
            k => rsf_emit::unbound(&format!("XORSwitch fields on {k:?}")),
        }
    }

    fn action(&self, h: H) -> (u64, &'static str) {
        match h {
            H::Delegate(id, name) => (id, name),
            _ => rsf_emit::unbound(&format!("Action {h:?}")),
        }
    }
}

// spelled out, not a macro: `rsre emit --bind` finds bound members by scanning for `impl T_X for` / `fn`
impl T_ANDSwitch for IoCx<'_> {
    fn ANDSwitch__input1Amount(&mut self, this: H) -> i32 {
        self.pair(this).input1_amount
    }
    fn set_ANDSwitch__input1Amount(&mut self, this: H, v: i32) {
        self.pair(this).input1_amount = v;
    }
    fn ANDSwitch__input2Amount(&mut self, this: H) -> i32 {
        self.pair(this).input2_amount
    }
    fn set_ANDSwitch__input2Amount(&mut self, this: H, v: i32) {
        self.pair(this).input2_amount = v;
    }
}

impl T_ORSwitch for IoCx<'_> {
    fn ORSwitch__input1Amount(&mut self, this: H) -> i32 {
        self.pair(this).input1_amount
    }
    fn set_ORSwitch__input1Amount(&mut self, this: H, v: i32) {
        self.pair(this).input1_amount = v;
    }
    fn ORSwitch__input2Amount(&mut self, this: H) -> i32 {
        self.pair(this).input2_amount
    }
    fn set_ORSwitch__input2Amount(&mut self, this: H, v: i32) {
        self.pair(this).input2_amount = v;
    }
}

impl T_XORSwitch for IoCx<'_> {
    fn XORSwitch__input1Amount(&mut self, this: H) -> i32 {
        self.xor(this).input1_amount
    }
    fn set_XORSwitch__input1Amount(&mut self, this: H, v: i32) {
        self.xor(this).input1_amount = v;
    }
    fn XORSwitch__input2Amount(&mut self, this: H) -> i32 {
        self.xor(this).input2_amount
    }
    fn set_XORSwitch__input2Amount(&mut self, this: H, v: i32) {
        self.xor(this).input2_amount = v;
    }
    fn XORSwitch__input1Set(&mut self, this: H) -> bool {
        self.xor(this).input1_set
    }
    fn set_XORSwitch__input1Set(&mut self, this: H, v: bool) {
        self.xor(this).input1_set = v;
    }
    fn XORSwitch__input2Set(&mut self, this: H) -> bool {
        self.xor(this).input2_set
    }
    fn set_XORSwitch__input2Set(&mut self, this: H, v: bool) {
        self.xor(this).input2_set = v;
    }
    fn XORSwitch__firstRun(&mut self, this: H) -> bool {
        self.xor(this).first_run
    }
    fn set_XORSwitch__firstRun(&mut self, this: H, v: bool) {
        self.xor(this).first_run = v;
    }
    fn XORSwitch__get_actionUpdateFlagsDelayed(&mut self, this: H) -> H {
        H::Delegate(self.node(this), gates::UPDATE_FLAGS_DELAYED)
    }
    fn XORSwitch__UpdateFlags(&mut self, this: H, network: bool) {
        gates::xor_update_flags(self.io, self.node(this), network)
    }
}

impl T_FacepunchBehaviour for IoCx<'_> {
    fn FacepunchBehaviour__Invoke__System_Action_System_Single(&mut self, _this: H, a: H, time: f32) {
        let (id, name) = self.action(a);
        self.io.invoke_in(id, name, time);
    }
    fn FacepunchBehaviour__InvokeRepeating(&mut self, _this: H, a: H, time: f32, repeat: f32) {
        let (id, name) = self.action(a);
        self.io.invoke_repeating(id, name, time, repeat);
    }
    fn FacepunchBehaviour__InvokeRandomized(&mut self, _this: H, a: H, time: f32, repeat: f32, random: f32) {
        let (id, name) = self.action(a);
        self.io.invoke_randomized(id, name, time, repeat, random);
    }
    fn FacepunchBehaviour__CancelInvoke(&mut self, _this: H, a: H) {
        let (id, name) = self.action(a);
        self.io.cancel_invoke(id, name);
    }
    fn FacepunchBehaviour__IsInvoking(&mut self, _this: H, a: H) -> bool {
        let (id, name) = self.action(a);
        self.io.is_invoking(id, name)
    }
}
