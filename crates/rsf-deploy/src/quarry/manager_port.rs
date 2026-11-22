//! `ResourceDepositManager`'s deposit table (ResourceDepositManager.cs:85-185): one deposit per
//! 20 m cell, created on first ask. Breadth pass: unwired.

use std::collections::HashMap;

use super::{Deposit, DepositEnv, create_from_position, index_from};

/// `ResourceDepositManager._deposits`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DepositManager {
    pub deposits: HashMap<(i32, i32), Deposit>,
}

/// port: ResourceDepositManager.Get — the singleton (`None` before one exists).
pub fn get(manager: Option<&DepositManager>) -> Option<&DepositManager> {
    manager
}

impl DepositManager {
    /// port: ResourceDepositManager.GetFromPosition — the cell's deposit if created.
    pub fn get_from_position(&self, pos: [f32; 3]) -> Option<&Deposit> {
        self.deposits.get(&index_from(pos[0], pos[2]))
    }

    /// port: ResourceDepositManager.GetOrCreate — `CreateFromPosition` files it under its cell.
    pub fn get_or_create(&mut self, env: &dyn DepositEnv, pos: [f32; 3], world_seed: u32, salt: u32) -> &Deposit {
        let cell = index_from(pos[0], pos[2]);
        self.deposits.entry(cell).or_insert_with(|| create_from_position(env, pos, world_seed, salt))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_from_position_finds_its_cell() {
        let mut m = DepositManager::default();
        m.deposits.insert((1, 0), Deposit { origin: [20.0, 0.0, 0.0], ..Deposit::default() });
        assert!(m.get_from_position([25.0, 3.0, 5.0]).is_some());
        assert!(m.get_from_position([-25.0, 0.0, 0.0]).is_none());
        assert!(get(Some(&m)).is_some());
    }
}
