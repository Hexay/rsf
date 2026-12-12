//! Vanilla's Gen2 AI decision layer (`Rust.Ai.Gen2`), engine-free: the hierarchical FSM
//! (`FSMComponent`, `FSMStateBase`, `FSMTransitionBase` and the generic guards), the blackboard and
//! the encounter timer. The host (the server, or the vector harness) owns entities, time, Random,
//! senses and navmesh, and answers them through [`fsm::Host`]. Checked against trace-oracle vectors
//! and unit tests built from the decompile's semantics (docs/server/AI.md).

pub mod agent;
pub mod animal;
pub mod bark;
pub mod blackboard;
pub mod component;
pub mod cover;
pub mod encounter;
pub mod fsm;
pub mod guards;
pub mod hazards;
pub mod life;
pub mod livestock;
pub mod livestock_fsm;
pub mod math;
pub mod montage;
pub mod motion_curves;
pub mod networking;
pub mod noise;
pub mod pet;
pub mod prefab;
pub mod predator;
pub mod resettable;
pub mod rng;
pub mod root_motion;
pub mod scientist;
pub mod sense;
pub mod senses;
pub mod spatial;
pub mod timer;
pub mod vision;
