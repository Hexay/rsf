//! Vanilla's Gen1 AI decision layer for player-type NPCs (`BaseAIBrain` with `UseAIDesign`:
//! scientists, scarecrows, tunnel/underwater dwellers, bandit guards), engine-free. The design
//! (`cfg/ai/<name>` protobuf) drives state changes through `AIEvents`; the host answers clock,
//! Random, entity facts, senses and attack queries through [`host::Host`]. Checked against
//! trace-oracle vectors (docs/server/AI.md § Gen1 NPC brains).

pub mod ai_point;
pub mod agent_host;
pub mod base_states;
pub mod brain_grid;
pub mod brain;
pub mod brain_group;
pub mod brain_life;
pub mod design;
pub mod designs;
pub mod draws;
pub mod event;
mod event_exec;
mod event_input;
pub mod events;
pub mod host;
pub mod human;
pub mod math;
pub mod memory;
pub mod nav;
pub mod npc_player;
mod npc_rules;
pub mod navigator;
pub mod move_host;
mod nav_aim;
mod nav_astar;
pub mod nav_move;
pub mod path_finder;
pub mod prefab;
pub mod reload;
pub mod roam_point;
pub mod scarecrow;
pub mod scientist;
pub mod sense_memory;
pub mod sense_query;
pub mod senses;
mod scientist_move;
pub mod think;
pub mod thrown;
pub mod vector;
pub mod weapons;
pub mod zone;
pub mod zone_grid;
pub mod zone_life;
