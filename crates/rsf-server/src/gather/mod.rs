//! Gathering: what a hit takes out of a tree or ore node (`dispenser`, `resource`, `tree`,
//! `ore`) and how the player receives it (`give`).

mod blocker;
mod bypass;
mod dispense;
pub mod dispenser;
pub mod item_amount_port;
pub mod resource_port;
pub mod dispenser_port;
pub mod give;
pub mod ore;
mod ore_spot;
mod action_pins;
pub mod inventory_pins;
mod pin_records;
pub mod pins;
pub mod stream_pins;
pub mod resource;
pub mod stage;
pub mod standing;
pub mod tree;
pub mod tree_addition;
mod tree_marker;
pub mod yield_bonus;
