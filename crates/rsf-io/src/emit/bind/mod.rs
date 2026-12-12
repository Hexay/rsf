//! The hand-written binding: vanilla objects as [`H`] handles over an [`Io`]; each `impl T_X` binds
//! one vanilla type once (`rsre emit --bind` gives the rest empty impls: unbound). Calls route to
//! the hand ports (`virt`, `base`), so a vector run checks one emitted body at a time.

mod engine;
mod gates;
mod ioentity;
mod slots;

use rsf_emit::{Core, unbound};

use crate::graph::Io;
use crate::node::Slot;

/// A vanilla reference as the emitted code holds it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum H {
    Null,
    /// An IOEntity (net id).
    Node(u64),
    /// `inputs` (`false`) / `outputs` (`true`) of a node.
    Slots(u64, bool),
    /// One `IOSlot` (node, outputs?, index).
    Slot(u64, bool, i32),
    /// That slot's `connectedTo` (`IOEntity.IORef`).
    SlotRef(u64, bool, i32),
    /// `IOEntity._processQueues`.
    Queues,
    /// One of its queues (`QueueType`).
    Queue(i32),
    /// An enumerator over `_processQueues`: its index in [`IoCx::cursors`] (a struct, so it can't hold its position).
    QueuesEnum(usize),
    /// `KeyValuePair<QueueType, Queue<IOEntity>>`.
    QueueEntry(i32),
    /// `StartSetFlags(mode)`: (node, flags at the start, `FlagsUpdateMode`).
    FlagScope(u64, i32, i32),
    Str(&'static str),
    Delegate(u64, &'static str),
}

pub struct IoCx<'a> {
    pub io: &'a mut Io,
    /// Enumerator positions (-1 = before the first `MoveNext`).
    pub cursors: Vec<i32>,
}

/// Vanilla types every IO node is an instance of (`isinst` without a class table).
const BASES: &[&str] = &["IOEntity", "BaseEntity", "BaseNetworkable", "BaseMonoBehaviour", "FacepunchBehaviour", "UnityEngine.MonoBehaviour", "UnityEngine.Component", "UnityEngine.Object", "System.Object"];

impl<'a> IoCx<'a> {
    pub fn new(io: &'a mut Io) -> Self {
        Self { io, cursors: Vec::new() }
    }
}

impl IoCx<'_> {
    /// The live node a handle names; anything else is a binding gap.
    pub fn node(&self, h: H) -> u64 {
        match h {
            H::Node(id) if self.io.nodes.contains_key(&id) => id,
            _ => unbound(&format!("entity handle {h:?}")),
        }
    }

    /// Unity's `obj != null`: a destroyed entity compares equal to null.
    pub fn alive(&self, h: H) -> bool {
        match h {
            H::Null => false,
            H::Node(id) => self.io.nodes.get(&id).is_some_and(|n| !n.destroyed),
            _ => true,
        }
    }

    pub fn slot(&self, h: H) -> &Slot {
        match h {
            H::Slot(id, out, i) | H::SlotRef(id, out, i) => {
                let n = self.io.n(id);
                &(if out { &n.outputs } else { &n.inputs })[i as usize]
            }
            _ => unbound(&format!("slot handle {h:?}")),
        }
    }

    pub fn slot_mut(&mut self, h: H) -> &mut Slot {
        match h {
            H::Slot(id, out, i) | H::SlotRef(id, out, i) => {
                let n = self.io.m(id);
                &mut (if out { &mut n.outputs } else { &mut n.inputs })[i as usize]
            }
            _ => unbound(&format!("slot handle {h:?}")),
        }
    }
}

impl Core for IoCx<'_> {
    type R = H;

    fn null() -> H {
        H::Null
    }

    fn isinst(&mut self, x: H, ty: &'static str) -> H {
        match x {
            H::Null => H::Null,
            H::Node(id) if BASES.contains(&ty) || self.io.n(id).ty == ty => x,
            _ => unbound(&format!("isinst {ty} ({x:?})")),
        }
    }

    fn len(&mut self, a: H) -> i32 {
        match a {
            H::Slots(id, out) => {
                let n = self.io.n(id);
                (if out { n.outputs.len() } else { n.inputs.len() }) as i32
            }
            _ => unbound(&format!("len ({a:?})")),
        }
    }

    fn str(&mut self, s: &'static str) -> H {
        H::Str(s)
    }

    fn delegate(&mut self, target: H, method: &'static str) -> H {
        let id = self.node(target);
        H::Delegate(id, method.rsplit('.').next().unwrap_or(method))
    }
}
