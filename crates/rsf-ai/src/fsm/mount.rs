//! `FSMComponent`'s mounting and debug-move sub-graphs, and `TickFSMWorkQueue`'s job.

use super::{Fsm, Host, StateId, TransId, TransKind};

/// The mounting states and their two `Trans_Triggerable`s (`RegisterMounting`).
#[derive(Debug, Clone, Copy)]
pub struct Mounting {
    pub mount: StateId,
    pub mounted: StateId,
    pub dismount: StateId,
    pub mount_trans: TransId,
    pub dismount_trans: TransId,
}

/// The debug move state and its trigger (`RegisterDebugMoveTo`), and the state it returns to.
#[derive(Debug, Clone, Copy)]
pub struct DebugMove {
    pub state: StateId,
    pub trans: TransId,
    pub return_to: Option<StateId>,
}

fn triggerable<H: Host>(f: &mut Fsm<H>) -> TransId {
    f.guard(TransKind::Triggerable { triggered: false, param: None })
}

impl<H: Host> Fsm<H> {
    /// port: Rust.Ai.Gen2.FSMComponent.RegisterMounting
    /// `states` = (mountVehicle, mounted, dismountVehicle), already built.
    pub fn register_mounting(&mut self, attach: StateId, ret: StateId, states: (StateId, StateId, StateId)) -> Mounting {
        let (mount, mounted, dismount) = states;
        let mount_trans = triggerable(self);
        let dismount_trans = triggerable(self);
        self.children(attach, &[mount, mounted, dismount]);
        self.tick_to(attach, mount, mount_trans);
        self.fail_to(mount, ret, None);
        self.end_to(mount, mounted, None);
        self.tick_to(mounted, dismount, dismount_trans);
        self.end_to(mounted, ret, None);
        self.fail_to(dismount, mounted, None);
        self.end_to(dismount, ret, None);
        Mounting { mount, mounted, dismount, mount_trans, dismount_trans }
    }

    /// port: Rust.Ai.Gen2.FSMComponent.StartMount
    pub fn start_mount(&mut self, m: Option<&Mounting>, now: f64) -> bool {
        let Some(m) = m.filter(|_| self.current.is_some() && self.running) else { return false };
        self.trigger(now, m.mount_trans, None);
        self.force_tick();
        true
    }

    /// port: Rust.Ai.Gen2.FSMComponent.StartDismount
    pub fn start_dismount(&mut self, m: Option<&Mounting>, now: f64) -> bool {
        let Some(m) = m.filter(|m| self.current == Some(m.mounted)) else { return false };
        self.trigger(now, m.dismount_trans, None);
        self.force_tick();
        true
    }

    /// port: Rust.Ai.Gen2.FSMComponent.ResumeMounted
    pub fn resume_mounted(&mut self, host: &mut H, m: Option<&Mounting>) -> bool {
        let Some(m) = m else { return false };
        self.set_state(host, m.mounted, H::Payload::default(), None);
        true
    }

    /// port: Rust.Ai.Gen2.FSMComponent.RegisterDebugMoveTo
    /// `state` = a `State_DebugMoveToPosition` named "DebugMoveTo".
    pub fn register_debug_move_to(&mut self, attach: StateId, state: StateId) -> DebugMove {
        let trans = triggerable(self);
        self.child(attach, state);
        self.tick_to(attach, state, trans);
        DebugMove { state, trans, return_to: None }
    }

    /// port: Rust.Ai.Gen2.FSMComponent.DebugRelease
    pub fn debug_release(&mut self, host: &mut H, d: Option<&DebugMove>) -> bool {
        let Some(d) = d.filter(|d| self.current == Some(d.state)) else { return false };
        let Some(r) = d.return_to else { return false };
        self.set_state(host, r, H::Payload::default(), None);
        true
    }
}

/// The components `TickFSMWorkQueue.RunJob` ticks around the FSM.
pub trait JobHost {
    /// `baseEntity.IsValid()` (`ShouldAdd`, after the base queue's own check).
    fn valid(&self) -> bool;
    fn senses_tick(&mut self);
    /// `NPCEncounterTimer.Tick`, `NpcBarkComponent.Tick`, `NPCNetworking.Tick` when present.
    fn encounter_tick(&mut self) {}
    fn bark_tick(&mut self) {}
    fn networking_tick(&mut self) {}
}

/// port: Rust.Ai.Gen2.FSMComponent+TickFSMWorkQueue.RunJob
pub fn run_job<H: Host + JobHost>(fsm: &mut Fsm<H>, host: &mut H) {
    if !should_add(host) || !fsm.running {
        return;
    }
    host.senses_tick();
    host.encounter_tick();
    fsm.tick(host);
    host.bark_tick();
    host.networking_tick();
}

/// port: Rust.Ai.Gen2.FSMComponent+TickFSMWorkQueue.ShouldAdd
// TODO(exact): base.ShouldAdd (PersistentObjectWorkQueue: component non-null) is the caller's.
pub fn should_add(host: &impl JobHost) -> bool {
    host.valid()
}
