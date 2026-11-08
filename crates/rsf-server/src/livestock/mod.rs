//! Livestock (`Rust.Ai.Gen2.LivestockAnimal`: cows, sheep and their young) beyond what every
//! `BaseNPC2` gets (`animal`): the unseen herd's pinned FSM decisions, overgrazed
//! grass, and the stats panel RPC. What is ported and what pinned: docs/server/ANIMALS.md § Livestock.

pub mod genes;
pub mod herd;
pub mod husbandry;
pub mod overgrazed;
pub mod stats;
