//! Gathering: what a hit takes out of a tree or ore node (`dispenser`, `resource`, `tree`,
//! `ore`), how the player receives it (`give`), and the delayed calls those run (`invoke`).

pub mod dispenser;
pub mod give;
pub mod invoke;
pub mod ore;
mod ore_spot;
pub mod pins;
pub mod resource;
pub mod stage;
pub mod tree;
mod tree_marker;
