//! `IOEntity` and its slot types bound to [`crate::node::Node`]: fields to node fields, virtual calls
//! to `virt` (dispatch by kind), `__nv` (base) calls to `base`.

use super::{H, IoCx};
use crate::emit::traits::*;
use crate::graph::{QueueType, Send};
use crate::{base, conn, virt};

fn queue(q: i32) -> QueueType {
    QueueType::from_i64(q as i64).unwrap_or_else(|| rsf_emit::unbound(&format!("QueueType {q}")))
}

impl T_IOEntity for IoCx<'_> {
    fn IOEntity__currentEnergy(&mut self, this: H) -> i32 {
        self.io.n(self.node(this)).current_energy
    }
    fn set_IOEntity__currentEnergy(&mut self, this: H, v: i32) {
        let id = self.node(this);
        self.io.m(id).current_energy = v;
    }
    fn IOEntity__lastEnergy(&mut self, this: H) -> i32 {
        self.io.n(self.node(this)).last_energy
    }
    fn set_IOEntity__lastEnergy(&mut self, this: H, v: i32) {
        let id = self.node(this);
        self.io.m(id).last_energy = v;
    }
    fn IOEntity__lastPassthroughEnergy(&mut self, this: H) -> i32 {
        self.io.n(self.node(this)).last_passthrough_energy
    }
    fn set_IOEntity__lastPassthroughEnergy(&mut self, this: H, v: i32) {
        let id = self.node(this);
        self.io.m(id).last_passthrough_energy = v;
    }
    fn IOEntity__cachedOutputsUsed(&mut self, this: H) -> i32 {
        self.io.n(self.node(this)).cached_outputs_used
    }
    fn set_IOEntity__cachedOutputsUsed(&mut self, this: H, v: i32) {
        let id = self.node(this);
        self.io.m(id).cached_outputs_used = v;
    }
    fn IOEntity__changedCount(&mut self, this: H) -> i32 {
        self.io.n(self.node(this)).changed_count
    }
    fn set_IOEntity__changedCount(&mut self, this: H, v: i32) {
        let id = self.node(this);
        self.io.m(id).changed_count = v;
    }
    fn IOEntity__lastChangeTime(&mut self, this: H) -> f32 {
        self.io.n(self.node(this)).last_change_time
    }
    fn set_IOEntity__lastChangeTime(&mut self, this: H, v: f32) {
        let id = self.node(this);
        self.io.m(id).last_change_time = v;
    }
    fn IOEntity__lastUpdateTime(&mut self, this: H) -> f32 {
        self.io.n(self.node(this)).last_update_time
    }
    fn set_IOEntity__lastUpdateTime(&mut self, this: H, v: f32) {
        let id = self.node(this);
        self.io.m(id).last_update_time = v;
    }
    fn IOEntity__lastUpdateBlockedFrame(&mut self, this: H) -> i32 {
        self.io.n(self.node(this)).last_update_blocked_frame
    }
    fn set_IOEntity__lastUpdateBlockedFrame(&mut self, this: H, v: i32) {
        let id = self.node(this);
        self.io.m(id).last_update_blocked_frame = v;
    }
    fn IOEntity__ensureOutputsUpdated(&mut self, this: H) -> bool {
        self.io.n(self.node(this)).ensure_outputs_updated
    }
    fn set_IOEntity__ensureOutputsUpdated(&mut self, this: H, v: bool) {
        let id = self.node(this);
        self.io.m(id).ensure_outputs_updated = v;
    }
    fn IOEntity__ioType(&mut self, this: H) -> i32 {
        self.io.n(self.node(this)).io_type as i32
    }
    fn IOEntity__inputs(&mut self, this: H) -> H {
        H::Slots(self.node(this), false)
    }
    fn IOEntity__outputs(&mut self, this: H) -> H {
        H::Slots(self.node(this), true)
    }
    fn IOEntity__responsetime(&mut self) -> f32 {
        self.io.conv.responsetime
    }
    fn IOEntity__backtracking(&mut self) -> i32 {
        self.io.conv.backtracking
    }
    // a debug convar; captures run with its default
    fn IOEntity__debugBudget(&mut self) -> bool {
        false
    }
    fn IOEntity___processQueues(&mut self) -> H {
        H::Queues
    }
    fn IOEntity__get_infiniteIoPower(&mut self) -> bool {
        self.io.conv.infinite_power
    }
    // no class overrides it (base: false)
    fn IOEntity__get_PreventDuplicatesInQueue(&mut self, this: H) -> bool {
        self.node(this);
        false
    }
    fn IOEntity__get_HasBlockedUpdatedOutputsThisFrame(&mut self, this: H) -> bool {
        let frame = self.io.clock.frame;
        self.io.n(self.node(this)).has_blocked_updated_outputs_this_frame(frame)
    }
    fn IOEntity__GetQueueType(&mut self, this: H) -> i32 {
        self.io.n(self.node(this)).queue_type() as i32
    }
    fn IOEntity__ConsumptionAmount(&mut self, this: H) -> i32 {
        self.io.n(self.node(this)).consumption()
    }
    fn IOEntity__frameBudgetElectricLowPriorityMs(&mut self) -> f32 {
        self.io.conv.budgets[0]
    }
    fn IOEntity__frameBudgetElectricHighPriorityMs(&mut self) -> f32 {
        self.io.conv.budgets[1]
    }
    fn IOEntity__frameBudgetFluidMs(&mut self) -> f32 {
        self.io.conv.budgets[2]
    }
    fn IOEntity__frameBudgetKineticMs(&mut self) -> f32 {
        self.io.conv.budgets[3]
    }
    fn IOEntity__frameBudgetGenericMs(&mut self) -> f32 {
        self.io.conv.budgets[4]
    }
    fn IOEntity__frameBudgetIndustrialMs(&mut self) -> f32 {
        self.io.conv.budgets[5]
    }
    fn IOEntity__GetFrameBudgetForQueue(&mut self, ty: i32) -> f32 {
        base::get_frame_budget_for_queue(self.io, queue(ty))
    }

    fn IOEntity__UpdateFromInput(&mut self, this: H, a: i32, s: i32) {
        virt::update_from_input(self.io, self.node(this), a, s)
    }
    fn IOEntity__UpdateFromInput__nv(&mut self, this: H, a: i32, s: i32) {
        base::update_from_input(self.io, self.node(this), a, s)
    }
    fn IOEntity__UpdateOutputs(&mut self, this: H) {
        virt::update_outputs(self.io, self.node(this))
    }
    fn IOEntity__UpdateOutputs__nv(&mut self, this: H) {
        base::update_outputs(self.io, self.node(this))
    }
    fn IOEntity__UpdateHasPower(&mut self, this: H, a: i32, s: i32) {
        virt::update_has_power(self.io, self.node(this), a, s)
    }
    fn IOEntity__UpdateHasPower__nv(&mut self, this: H, a: i32, s: i32) {
        base::update_has_power(self.io, self.node(this), a, s)
    }
    fn IOEntity__GetHasPower(&mut self, this: H, a: i32, s: i32) -> bool {
        virt::get_has_power(self.io, self.node(this), a, s)
    }
    fn IOEntity__GetHasPower__nv(&mut self, this: H, a: i32, s: i32) -> bool {
        base::get_has_power(self.io, self.node(this), a, s)
    }
    fn IOEntity__IOStateChanged(&mut self, this: H, a: i32, s: i32) {
        virt::io_state_changed(self.io, self.node(this), a, s)
    }
    fn IOEntity__IOStateChanged__nv(&mut self, this: H, a: i32, s: i32) {
        base::io_state_changed(self.io, self.node(this), a, s)
    }
    fn IOEntity__GetPassthroughAmount(&mut self, this: H, slot: i32) -> i32 {
        virt::get_passthrough_amount(self.io, self.node(this), slot)
    }
    fn IOEntity__GetPassthroughAmount__nv(&mut self, this: H, slot: i32) -> i32 {
        base::get_passthrough_amount(self.io, self.node(this), slot)
    }
    fn IOEntity__GetCurrentEnergy(&mut self, this: H) -> i32 {
        virt::get_current_energy(self.io, self.node(this))
    }
    fn IOEntity__CalculateCurrentEnergy(&mut self, this: H, a: i32, s: i32) -> i32 {
        virt::calculate_current_energy(self.io, self.node(this), a, s)
    }
    fn IOEntity__CalculateCurrentEnergy__nv(&mut self, this: H, a: i32, s: i32) -> i32 {
        base::calculate_current_energy(self.io, self.node(this), a, s)
    }
    fn IOEntity__DesiredPower(&mut self, this: H, i: i32) -> i32 {
        virt::desired_power(self.io, self.node(this), i)
    }
    fn IOEntity__DesiredPower__nv(&mut self, this: H, i: i32) -> i32 {
        base::desired_power(self.io, self.node(this), i)
    }
    fn IOEntity__WantsPower(&mut self, this: H, i: i32) -> bool {
        virt::wants_power(self.io, self.node(this), i)
    }
    fn IOEntity__WantsPassthroughPower(&mut self, this: H) -> bool {
        virt::wants_passthrough_power(self.io, self.node(this))
    }
    fn IOEntity__ResetIOState(&mut self, this: H) {
        virt::reset_io_state(self.io, self.node(this))
    }
    fn IOEntity__ResetIOState__nv(&mut self, this: H) {
        base::reset_io_state(self.io, self.node(this))
    }
    fn IOEntity__OnCircuitChanged(&mut self, this: H, force: bool) {
        virt::on_circuit_changed(self.io, self.node(this), force)
    }
    fn IOEntity__OnCircuitChanged__nv(&mut self, this: H, force: bool) {
        base::on_circuit_changed(self.io, self.node(this), force)
    }
    fn IOEntity__IsFlickering(&mut self, this: H) -> bool {
        base::is_flickering(self.io, self.node(this))
    }
    fn IOEntity__UpdateUsedOutputs(&mut self, this: H) {
        base::update_used_outputs(self.io, self.node(this))
    }
    fn IOEntity__MarkDirty(&mut self, this: H) {
        base::mark_dirty(self.io, self.node(this))
    }
    fn IOEntity__MarkDirtyForceUpdateOutputs(&mut self, this: H) {
        base::mark_dirty_force_update_outputs(self.io, self.node(this))
    }
    fn IOEntity__TouchIOState(&mut self, this: H) {
        base::touch_io_state(self.io, self.node(this))
    }
    fn IOEntity__TouchInternal(&mut self, this: H) {
        base::touch_internal(self.io, self.node(this))
    }
    fn IOEntity__ShouldUpdateOutputs(&mut self, this: H) -> bool {
        base::should_update_outputs(self.io, self.node(this))
    }
    fn IOEntity__SendChangedToRoot(&mut self, this: H, force: bool) {
        base::send_changed_to_root(self.io, self.node(this), force)
    }
    fn IOEntity__ClearConnections(&mut self, this: H) {
        conn::clear_connections(self.io, self.node(this))
    }
    fn IOEntity__Init__nv(&mut self, this: H) {
        conn::init(self.io, self.node(this))
    }
    fn IOEntity__IsConnectedTo__IOEntity_System_Int32_System_Int32_System_Boolean(&mut self, this: H, e: H, slot: i32, depth: i32, default: bool) -> bool {
        let (id, to) = (self.node(this), self.node(e));
        conn::is_connected_to(self.io, id, to, Some(slot), depth, default)
    }
    fn IOEntity__IsConnectedTo__IOEntity_System_Int32_System_Boolean(&mut self, this: H, e: H, depth: i32, default: bool) -> bool {
        let (id, to) = (self.node(this), self.node(e));
        conn::is_connected_to(self.io, id, to, None, depth, default)
    }
    fn IOEntity__SendIONetworkUpdate(&mut self, this: H) {
        let id = self.node(this);
        self.io.send(id, Send::Flags);
    }
}

