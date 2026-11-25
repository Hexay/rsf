//! BaseEntity/BaseNetworkable flags and sends, Unity's null and clock, the static process queues.

use super::{H, IoCx};
use crate::emit::traits::*;
use crate::graph::{BUSY, ON, OPEN, QUEUE_ORDER, Send};
use crate::virt;

const LOCKED: i32 = 0x10;

impl IoCx<'_> {
    /// `FlagsUpdateScope.Dispose` / `HandleFlagsUpdateMode`: OnFlagsChanged, then the mode's send.
    fn flags_changed(&mut self, id: u64, old: i32, mode: i32) {
        if self.io.n(id).flags == old {
            return;
        }
        virt::on_flags_changed(self.io, id, old);
        match mode {
            0 => {}
            1 => self.io.send(id, Send::Flags),
            2 => self.io.send(id, Send::Update),
            3 => self.io.send(id, Send::Immediate),
            _ => rsf_emit::unbound(&format!("FlagsUpdateMode {mode}")),
        }
    }
}

impl T_BaseEntity for IoCx<'_> {
    fn BaseEntity__flags(&mut self, this: H) -> i32 {
        self.io.n(self.node(this)).flags
    }
    fn set_BaseEntity__flags(&mut self, this: H, v: i32) {
        let id = self.node(this);
        self.io.m(id).flags = v;
    }
    fn BaseEntity__HasFlag(&mut self, this: H, f: i32) -> bool {
        self.io.n(self.node(this)).has(f)
    }
    fn BaseEntity__IsOn(&mut self, this: H) -> bool {
        self.io.n(self.node(this)).has(ON)
    }
    fn BaseEntity__IsOpen(&mut self, this: H) -> bool {
        self.io.n(self.node(this)).has(OPEN)
    }
    fn BaseEntity__IsBusy(&mut self, this: H) -> bool {
        self.io.n(self.node(this)).has(BUSY)
    }
    fn BaseEntity__IsLocked(&mut self, this: H) -> bool {
        self.io.n(self.node(this)).has(LOCKED)
    }
    fn BaseEntity__SetFlagLocal(&mut self, this: H, f: i32, b: bool, recursive: bool) {
        let id = self.node(this);
        if recursive {
            rsf_emit::unbound("BaseEntity.SetFlag recursive (children)");
        }
        let old = self.io.n(id).flags;
        self.io.m(id).set(f, b);
        self.flags_changed(id, old, 0);
    }
    fn BaseEntity__StartSetFlags(&mut self, this: H, mode: i32) -> H {
        let id = self.node(this);
        H::FlagScope(id, self.io.n(id).flags, mode)
    }
    fn BaseEntity__OnFlagsChanged(&mut self, this: H, old: i32, _next: i32) {
        virt::on_flags_changed(self.io, self.node(this), old)
    }
    fn BaseEntity__SendNetworkUpdate_Flags(&mut self, this: H) {
        let id = self.node(this);
        self.io.send(id, Send::Flags);
    }
}

impl T_BaseEntity_FlagsUpdateScope for IoCx<'_> {
    fn BaseEntity_FlagsUpdateScope__Set(&mut self, this: H, f: i32, b: bool, recursive: bool) {
        let H::FlagScope(id, _, _) = this else { rsf_emit::unbound(&format!("FlagsUpdateScope {this:?}")) };
        if recursive {
            rsf_emit::unbound("FlagsUpdateScope.Set recursive (children)");
        }
        self.io.m(id).set(f, b);
    }
    fn BaseEntity_FlagsUpdateScope__System_IDisposable_Dispose(&mut self, this: H) {
        let H::FlagScope(id, old, mode) = this else { rsf_emit::unbound(&format!("FlagsUpdateScope {this:?}")) };
        self.flags_changed(id, old, mode);
    }
}

impl T_BaseNetworkable for IoCx<'_> {
    fn BaseNetworkable__get_isClient(&mut self, this: H) -> bool {
        self.node(this);
        false
    }
    fn BaseNetworkable__get_isServer(&mut self, this: H) -> bool {
        self.node(this);
        true
    }
    fn BaseNetworkable__get_IsDestroyed(&mut self, this: H) -> bool {
        self.io.n(self.node(this)).destroyed
    }
    fn BaseNetworkable__SendNetworkUpdate(&mut self, this: H, _queue: i32) {
        let id = self.node(this);
        self.io.send(id, Send::Update);
    }
    fn BaseNetworkable__SendNetworkUpdateImmediate(&mut self, this: H) {
        let id = self.node(this);
        self.io.send(id, Send::Immediate);
    }
    fn BaseNetworkable__InvalidateNetworkCache(&mut self, this: H) {
        self.node(this);
    }
}

impl T_BaseNetworkableEx for IoCx<'_> {
    // `ent != null && ent.net != null`: a destroyed entity is Unity-null, and every node has a net id
    fn BaseNetworkableEx__IsValid(&mut self, ent: H) -> bool {
        self.alive(ent)
    }
}

impl T_UnityEngine_Object for IoCx<'_> {
    fn UnityEngine_Object__op_Equality(&mut self, x: H, y: H) -> bool {
        match (self.alive(x), self.alive(y)) {
            (false, false) => true,
            (true, true) => x == y,
            _ => false,
        }
    }
    fn UnityEngine_Object__op_Inequality(&mut self, x: H, y: H) -> bool {
        !self.UnityEngine_Object__op_Equality(x, y)
    }
    fn UnityEngine_Object__op_Implicit(&mut self, x: H) -> bool {
        self.alive(x)
    }
}

impl T_UnityEngine_Time for IoCx<'_> {
    fn UnityEngine_Time__get_realtimeSinceStartup(&mut self) -> f32 {
        self.io.clock.realtime
    }
    // the clock is frozen within a call (as base::process_queue assumes): budgets never run out
    fn UnityEngine_Time__get_realtimeSinceStartupAsDouble(&mut self) -> f64 {
        self.io.clock.realtime as f64
    }
    fn UnityEngine_Time__get_time(&mut self) -> f32 {
        self.io.clock.time
    }
    fn UnityEngine_Time__get_frameCount(&mut self) -> i32 {
        self.io.clock.frame
    }
    fn UnityEngine_Time__get_deltaTime(&mut self) -> f32 {
        self.io.clock.delta
    }
}

// the server build's TimeWarning is a stub: New returns null
impl T_TimeWarning for IoCx<'_> {
    fn TimeWarning__New(&mut self, _name: H, _ms: i32) -> H {
        H::Null
    }
    fn TimeWarning__Dispose(&mut self, _this: H) {}
}

impl T_Generic_Dictionary_IOEntity_QueueType_Generic_Queue_IOEntity for IoCx<'_> {
    fn Generic_Dictionary_IOEntity_QueueType_Generic_Queue_IOEntity__get_Item(&mut self, this: H, key: i32) -> H {
        assert_eq!(this, H::Queues, "binding: only IOEntity._processQueues");
        H::Queue(key)
    }
    fn Generic_Dictionary_IOEntity_QueueType_Generic_Queue_IOEntity__GetEnumerator(&mut self, this: H) -> H {
        assert_eq!(this, H::Queues, "binding: only IOEntity._processQueues");
        self.cursors.push(-1);
        H::QueuesEnum(self.cursors.len() - 1)
    }
}

impl IoCx<'_> {
    fn cursor(&mut self, h: H) -> &mut i32 {
        let H::QueuesEnum(i) = h else { rsf_emit::unbound(&format!("Dictionary enumerator {h:?}")) };
        &mut self.cursors[i]
    }
}

impl T_Generic_Dictionary_Enumerator_IOEntity_QueueType_Generic_Queue_IOEntity for IoCx<'_> {
    fn Generic_Dictionary_Enumerator_IOEntity_QueueType_Generic_Queue_IOEntity__MoveNext(&mut self, this: H) -> bool {
        let c = self.cursor(this);
        *c = (*c + 1).min(QUEUE_ORDER.len() as i32);
        (*c as usize) < QUEUE_ORDER.len()
    }
    fn Generic_Dictionary_Enumerator_IOEntity_QueueType_Generic_Queue_IOEntity__get_Current(&mut self, this: H) -> H {
        let c = *self.cursor(this);
        H::QueueEntry(QUEUE_ORDER[c as usize] as i32)
    }
}

impl T_Generic_KeyValuePair_IOEntity_QueueType_Generic_Queue_IOEntity for IoCx<'_> {
    fn Generic_KeyValuePair_IOEntity_QueueType_Generic_Queue_IOEntity__get_Key(&mut self, this: H) -> i32 {
        let H::QueueEntry(q) = this else { rsf_emit::unbound(&format!("KeyValuePair {this:?}")) };
        q
    }
    fn Generic_KeyValuePair_IOEntity_QueueType_Generic_Queue_IOEntity__get_Value(&mut self, this: H) -> H {
        let H::QueueEntry(q) = this else { rsf_emit::unbound(&format!("KeyValuePair {this:?}")) };
        H::Queue(q)
    }
}

impl IoCx<'_> {
    fn queue(&mut self, h: H) -> &mut std::collections::VecDeque<u64> {
        match h {
            H::Queue(q @ 0..=5) => &mut self.io.queues[q as usize],
            _ => rsf_emit::unbound(&format!("Queue {h:?}")),
        }
    }
}

impl T_Generic_Queue_IOEntity for IoCx<'_> {
    fn Generic_Queue_IOEntity__Enqueue(&mut self, this: H, item: H) {
        let id = self.node(item);
        self.queue(this).push_back(id);
    }
    fn Generic_Queue_IOEntity__Contains(&mut self, this: H, item: H) -> bool {
        let id = self.node(item);
        self.queue(this).contains(&id)
    }
    fn Generic_Queue_IOEntity__get_Count(&mut self, this: H) -> i32 {
        self.queue(this).len() as i32
    }
    fn Generic_Queue_IOEntity__Dequeue(&mut self, this: H) -> H {
        // vanilla throws InvalidOperationException on an empty queue
        H::Node(self.queue(this).pop_front().expect("vanilla throws: InvalidOperationException"))
    }
    fn Generic_Queue_IOEntity__Peek(&mut self, this: H) -> H {
        H::Node(*self.queue(this).front().expect("vanilla throws: InvalidOperationException"))
    }
}
