//! `AIDesign` / `AIStateContainer`: the protobuf designs vanilla reads from the install's
//! `cfg/ai/<Filename>` (`AIDesigns.GetByName`), as the brain loads them.

use rsf_proto::generated::protobuf as pb;
use rsf_proto::{Limits, Message};

use crate::event::{Event, EventKind};

/// `AIState`, in vanilla's enum order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AiState {
    None, Idle, Roam, Chase, Cover, Combat, Mounted, Exfil, Patrol, Orbit, Egress, Land, DropCrate,
    MoveTowards, Flee, Attack, Sleep, Reload, TakeCover, Dismounted, FollowPath, NavigateHome,
    CombatStationary, Cooldown, MoveToPoint, MoveToVector3, Blinded, KillSelf, MountAPC,
}

const STATES: [AiState; 29] = {
    use AiState::*;
    [
        None, Idle, Roam, Chase, Cover, Combat, Mounted, Exfil, Patrol, Orbit, Egress, Land, DropCrate,
        MoveTowards, Flee, Attack, Sleep, Reload, TakeCover, Dismounted, FollowPath, NavigateHome,
        CombatStationary, Cooldown, MoveToPoint, MoveToVector3, Blinded, KillSelf, MountAPC,
    ]
};

impl AiState {
    pub fn from_i32(v: i32) -> Option<Self> {
        usize::try_from(v).ok().and_then(|i| STATES.get(i).copied())
    }

    pub fn as_i32(self) -> i32 {
        self as i32
    }
}

/// `AIStateContainer`: a state and the events that may leave it.
#[derive(Debug, Clone)]
pub struct Container {
    pub id: i32,
    pub state: Option<AiState>,
    pub input_memory_slot: i32,
    pub events: Vec<Event>,
}

/// `AIDesign` after `Load`. Containers keep the file's order (vanilla's Dictionary has no removals).
#[derive(Debug, Clone, Default)]
pub struct Design {
    /// `AvailableStates`: the brain's state list (`SetAvailableStates`), not the proto's.
    pub available_states: Vec<AiState>,
    pub scope: i32,
    pub default_container: i32,
    pub containers: Vec<Container>,
}

impl Design {
    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        let d = pb::AIDesign::decode(bytes, Limits::default()).map_err(|e| format!("AIDesign: {e:?}"))?;
        Ok(Self::from_proto(&d))
    }

    /// port: AIDesign.Load
    /// `AIStateContainer.Init` resets every event (a Timer draws its duration): the caller draws
    /// them through [`Design::reset_all`].
    pub fn from_proto(d: &pb::AIDesign) -> Self {
        let containers = d
            .state_containers
            .iter()
            .map(|c| Container {
                id: c.id,
                state: AiState::from_i32(c.state),
                input_memory_slot: c.input_memory_slot,
                events: c.events.iter().filter_map(Event::from_proto).collect(),
            })
            .collect();
        Self { available_states: Vec::new(), scope: d.scope, default_container: d.default_state_container, containers }
    }

    /// port: AIDesign.SetAvailableStates
    pub fn set_available_states(&mut self, states: &[AiState]) {
        self.available_states = Vec::new();
        self.available_states.extend_from_slice(states);
    }

    /// port: AIDesign.GetDefaultStateContainer
    pub fn default_state_container(&self) -> Option<usize> {
        self.container(self.default_container)
    }

    /// The `Reset` of every event in load order (`AIStateContainer.Init`).
    pub fn reset_all(&mut self, time: f32, range: &mut dyn FnMut(f32, f32) -> f32) {
        for c in &mut self.containers {
            for e in &mut c.events {
                e.reset(time, range);
            }
        }
    }

    /// port: AIDesign.GetStateContainerByID
    pub fn container(&self, id: i32) -> Option<usize> {
        self.containers.iter().position(|c| c.id == id)
    }

    /// port: AIDesign.GetFirstStateContainerOfType
    pub fn first_of(&self, state: AiState) -> Option<usize> {
        self.containers.iter().position(|c| c.state == Some(state))
    }

    pub fn has_kind(&self, kind: EventKind) -> bool {
        self.containers.iter().any(|c| c.events.iter().any(|e| e.kind == kind))
    }
}
